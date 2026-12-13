use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use i3tray_config::Config;
use i3tray_ipc::{
    decode_request, encode_response, BadgeSnapshot, QueryResponse, Request, Response,
};

use crate::backend::TrayBackend;
use crate::lock::InstanceLock;

pub struct DaemonState {
    pub config: Config,
    pub backend: Box<dyn TrayBackend>,
}

impl DaemonState {
    pub fn query(&self) -> QueryResponse {
        let c = self.backend.counts();
        let value = self
            .config
            .badge
            .value(c.icon_count, c.attention_count, c.notification_sum);
        QueryResponse {
            visible: self.backend.visible(),
            icon_count: c.icon_count,
            attention_count: c.attention_count,
            notification_sum: c.notification_sum,
            badge: BadgeSnapshot {
                metric: self.config.badge.metric_name().into(),
                value,
                attention: c.attention_count > 0,
                show_zero: self.config.badge.show_zero,
            },
            pid: std::process::id(),
        }
    }

    pub fn handle(&mut self, req: Request) -> Response {
        match req {
            Request::Ping => Response::pong(),
            Request::Show { anchor } => match self.backend.show(anchor) {
                Ok(()) => Response::ok(),
                Err(e) => Response::err(e),
            },
            Request::Hide => match self.backend.hide() {
                Ok(()) => Response::ok(),
                Err(e) => Response::err(e),
            },
            Request::Toggle { anchor } => {
                let res = if self.backend.visible() {
                    self.backend.hide()
                } else {
                    self.backend.show(anchor)
                };
                match res {
                    Ok(()) => Response::ok(),
                    Err(e) => Response::err(e),
                }
            }
            Request::Query => Response::query(self.query()),
            Request::Reload => {
                let path = Config::default_path();
                match Config::load(Some(&path)).or_else(|_| Config::load(None)) {
                    Ok(cfg) => match self.backend.reload(&cfg) {
                        Ok(()) => {
                            self.config = cfg;
                            Response::ok()
                        }
                        Err(e) => Response::err(e),
                    },
                    Err(e) => Response::err(e.to_string()),
                }
            }
        }
    }
}

pub fn run_daemon(
    config_path: Option<&Path>,
    socket_override: Option<&Path>,
    mut backend: Box<dyn TrayBackend>,
) -> Result<()> {
    let config = Config::load(config_path)?;
    let socket_path = socket_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| config.ipc.socket_path());
    let mut lock_path = socket_path.clone();
    lock_path.set_extension("lock");

    let _lock = match InstanceLock::acquire(&lock_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("i3tray: {e}");
            std::process::exit(3);
        }
    };

    if socket_path.exists() {
        std::fs::remove_file(&socket_path).ok();
    }
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    backend.reload(&config).map_err(|e| anyhow::anyhow!(e))?;

    let listener = UnixListener::bind(&socket_path)
        .with_context(|| format!("bind {}", socket_path.display()))?;
    listener.set_nonblocking(true)?;

    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;

    let mut state = DaemonState { config, backend };
    eprintln!("i3tray daemon listening on {}", socket_path.display());

    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(e) = handle_client(stream, &mut state) {
                    eprintln!("i3tray: client error: {e:#}");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => eprintln!("i3tray: accept error: {e}"),
        }
        if let Err(e) = state.backend.poll() {
            eprintln!("i3tray: poll error: {e}");
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    let _ = state.backend.shutdown();
    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}

fn handle_client(stream: UnixStream, state: &mut DaemonState) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let req = decode_request(&line)?;
    let resp = state.handle(req);
    let out = encode_response(&resp)?;
    let mut stream = reader.into_inner();
    stream.write_all(out.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    Ok(())
}
