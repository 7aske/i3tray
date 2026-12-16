mod backend;
mod client;
mod daemon;
mod layout;
mod lock;
mod place;
mod pointer;
mod status;

#[cfg(feature = "x11")]
mod tray;

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use i3tray_config::Config;
use i3tray_ipc::{Request, Response};

use crate::backend::NullBackend;
use crate::status::{daemon_down, format_status, StatusOpts};

#[derive(Parser, Debug)]
#[command(name = "i3tray", version, about = "Toggleable floating tray for i3")]
struct Cli {
    /// Config file (default: $XDG_CONFIG_HOME/i3tray/config.toml)
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Override IPC socket path
    #[arg(long, global = true)]
    socket: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the tray daemon (foreground)
    Daemon {
        /// Use null backend (no X11) for testing
        #[arg(long)]
        null: bool,
    },
    Show {
        #[arg(long)]
        pointer: bool,
    },
    Hide,
    Toggle {
        #[arg(long)]
        pointer: bool,
    },
    Query,
    Ping,
    Reload,
    /// Stream dock/undock/attention events (NDJSON)
    Events,
    /// JSON for i3status-rs custom block
    Status {
        #[arg(long, default_value = "bell")]
        icon: String,
        #[arg(long, default_value = "bell")]
        icon_attention: String,
        /// Stream status lines on dock/undock/attention (for i3status-rs persistent)
        #[arg(long)]
        watch: bool,
    },
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("i3tray: {e:#}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let cli = Cli::parse();
    let config = cli.config.clone();
    let socket = cli.socket.clone();

    match cli.cmd {
        Command::Daemon { null } => {
            let backend: Box<dyn crate::backend::TrayBackend> = if null {
                Box::new(NullBackend::new())
            } else {
                #[cfg(feature = "x11")]
                {
                    let cfg = Config::load(config.as_deref())?;
                    Box::new(tray::XembedTrayBackend::new(cfg).map_err(|e| anyhow::anyhow!(e))?)
                }
                #[cfg(not(feature = "x11"))]
                {
                    bail!("built without x11 feature; pass --null");
                }
            };
            daemon::run_daemon(config.as_deref(), socket.as_deref(), backend)?;
        }
        Command::Status {
            icon,
            icon_attention,
            watch,
        } => {
            let opts = StatusOpts {
                icon,
                icon_attention,
            };
            let sock = resolve_socket(config.as_deref(), socket.as_deref())?;
            if watch {
                crate::status::watch_status(&sock, &opts)?;
            } else {
                match client::send(&sock, &Request::Query) {
                    Ok(Response::Ok {
                        ok: true,
                        query: Some(q),
                        ..
                    }) => {
                        println!("{}", serde_json::to_string(&format_status(&q, &opts))?);
                    }
                    _ => {
                        println!("{}", serde_json::to_string(&daemon_down(&opts))?);
                    }
                }
            }
        }
        Command::Show { pointer } => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Show {
                anchor: pointer_anchor(pointer)?,
            })?;
        }
        Command::Hide => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Hide)?;
        }
        Command::Toggle { pointer } => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Toggle {
                anchor: pointer_anchor(pointer)?,
            })?;
        }
        Command::Query => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Query)?;
        }
        Command::Ping => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Ping)?;
        }
        Command::Reload => {
            client_cmd(config.as_deref(), socket.as_deref(), Request::Reload)?;
        }
        Command::Events => {
            let sock = resolve_socket(config.as_deref(), socket.as_deref())?;
            client::stream_events(&sock)?;
        }
    }
    Ok(())
}

fn pointer_anchor(pointer: bool) -> Result<Option<i3tray_ipc::Anchor>> {
    if pointer {
        Ok(Some(
            pointer::pointer_anchor().map_err(|e| anyhow::anyhow!(e))?,
        ))
    } else {
        Ok(None)
    }
}

fn client_cmd(
    config: Option<&std::path::Path>,
    socket: Option<&std::path::Path>,
    req: Request,
) -> Result<()> {
    let sock = resolve_socket(config, socket)?;
    let resp = client::send(&sock, &req)?;
    match resp {
        Response::Ok {
            ok: true,
            query: Some(q),
            ..
        } => {
            println!("{}", serde_json::to_string_pretty(&q)?);
        }
        Response::Ok { ok: true, .. } => {}
        Response::Ok {
            ok: false, error, ..
        } => {
            bail!("{}", error.unwrap_or_else(|| "command failed".into()));
        }
    }
    Ok(())
}

fn resolve_socket(
    config: Option<&std::path::Path>,
    socket: Option<&std::path::Path>,
) -> Result<PathBuf> {
    if let Some(s) = socket {
        return Ok(s.to_path_buf());
    }
    let cfg = Config::load(config)?;
    Ok(cfg.ipc.socket_path())
}
