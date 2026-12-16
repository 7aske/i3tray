use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use i3tray_ipc::{
    decode_event, decode_response, encode_request, QueryResponse, Request, Response, TrayEvent,
};
use serde::Serialize;

/// How long dock/undock keeps the block in Info with an icon-count hint.
const ACTIVITY_FLASH: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StatusJson {
    pub icon: String,
    pub state: String,
    pub text: String,
    pub short_text: String,
}

#[derive(Debug, Clone)]
pub struct StatusOpts {
    pub icon: String,
    pub icon_attention: String,
}

impl Default for StatusOpts {
    fn default() -> Self {
        Self {
            icon: "bell".into(),
            icon_attention: "bell".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Activity {
    #[default]
    None,
    /// Recent dock/undock — surface icon_count so the bar reacts.
    IconsChanged,
}

pub fn format_status(q: &QueryResponse, opts: &StatusOpts) -> StatusJson {
    format_status_activity(q, opts, Activity::None)
}

pub fn format_status_activity(
    q: &QueryResponse,
    opts: &StatusOpts,
    activity: Activity,
) -> StatusJson {
    let attention = q.badge.attention || q.attention_count > 0;

    let (icon, state, text) = if attention {
        let text = if q.badge.value == 0 && !q.badge.show_zero {
            // Still show attention_count when urgency is on but badge metric hid zero.
            if q.attention_count > 0 {
                q.attention_count.to_string()
            } else {
                String::new()
            }
        } else {
            q.badge.value.to_string()
        };
        (opts.icon_attention.clone(), "Warning".into(), text)
    } else if activity == Activity::IconsChanged {
        // Popup visibility must not drive state; dock/undock does.
        (
            opts.icon.clone(),
            "Info".into(),
            q.icon_count.to_string(),
        )
    } else {
        let text = if q.badge.value == 0 && !q.badge.show_zero {
            String::new()
        } else {
            q.badge.value.to_string()
        };
        (opts.icon.clone(), "Idle".into(), text)
    };

    StatusJson {
        icon,
        state,
        short_text: text.clone(),
        text,
    }
}

pub fn daemon_down(_opts: &StatusOpts) -> StatusJson {
    StatusJson {
        icon: "bell-slash".into(),
        state: "Critical".into(),
        text: "!".into(),
        short_text: "!".into(),
    }
}

fn emit(status: &StatusJson) -> Result<()> {
    println!("{}", serde_json::to_string(status)?);
    let _ = std::io::stdout().flush();
    Ok(())
}

fn query_once(socket: &Path) -> Result<QueryResponse> {
    match crate::client::send(socket, &Request::Query)? {
        Response::Ok {
            ok: true,
            query: Some(q),
            ..
        } => Ok(q),
        Response::Ok {
            ok: false, error, ..
        } => bail!("{}", error.unwrap_or_else(|| "query failed".into())),
        _ => bail!("query failed"),
    }
}

/// Stream status JSON lines for i3status-rs `persistent = true`.
///
/// Re-emits on dock/undock/attention. Brief Info+icon_count flash after icon
/// changes; Warning when attention is set. Popup open/close alone does nothing.
pub fn watch_status(socket: &Path, opts: &StatusOpts) -> Result<()> {
    let q = match query_once(socket) {
        Ok(q) => q,
        Err(_) => {
            emit(&daemon_down(opts))?;
            bail!("daemon not reachable");
        }
    };
    emit(&format_status(&q, opts))?;

    let (tx, rx) = mpsc::channel::<TrayEvent>();
    let sock = socket.to_path_buf();
    thread::spawn(move || {
        if let Err(e) = event_reader(&sock, tx) {
            eprintln!("i3tray status --watch: {e:#}");
        }
    });

    let mut flash_until: Option<Instant> = None;

    loop {
        let timeout = flash_until
            .map(|until| until.saturating_duration_since(Instant::now()))
            .filter(|d| !d.is_zero());

        let event = match timeout {
            Some(d) => match rx.recv_timeout(d) {
                Ok(ev) => Some(ev),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(ev) => Some(ev),
                Err(_) => break,
            },
        };

        if let Some(ev) = event {
            match ev {
                TrayEvent::Dock { .. } | TrayEvent::Undock { .. } => {
                    flash_until = Some(Instant::now() + ACTIVITY_FLASH);
                }
                TrayEvent::Attention { attention, .. } => {
                    if attention {
                        flash_until = None;
                    }
                }
            }
        } else {
            // Flash expired.
            flash_until = None;
        }

        let activity = if flash_until.is_some_and(|t| Instant::now() < t) {
            Activity::IconsChanged
        } else {
            Activity::None
        };

        match query_once(socket) {
            Ok(q) => emit(&format_status_activity(&q, opts, activity))?,
            Err(_) => emit(&daemon_down(opts))?,
        }
    }

    Ok(())
}

fn event_reader(socket: &Path, tx: mpsc::Sender<TrayEvent>) -> Result<()> {
    let stream = UnixStream::connect(socket)
        .with_context(|| format!("connect to {}", socket.display()))?;
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut stream = stream;
    let line = encode_request(&Request::Events)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .context("read events ack")?;
    let resp = decode_response(&resp_line)?;
    if !resp.is_ok() {
        bail!("events subscribe failed");
    }

    // Skip the initial dock snapshot — we already queried once.
    // Still forward later docks; the snapshot arrives immediately, then quiet.
    // Drain snapshot by reading until we'd block? We can't know. Instead treat
    // snapshot docks as activity too (harmless Info flash on watch start) OR
    // skip first N by querying icon_count. Simplest: skip events for 100ms.
    let start = Instant::now();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        if start.elapsed() < Duration::from_millis(150) {
            // Initial catch-up docks from subscribe — ignore.
            continue;
        }
        match decode_event(&line) {
            Ok(ev) => {
                if tx.send(ev).is_err() {
                    break;
                }
            }
            Err(e) => eprintln!("i3tray status --watch: bad event: {e}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use i3tray_ipc::{BadgeSnapshot, QueryResponse};

    fn q(attention: bool, value: u32, show_zero: bool, visible: bool) -> QueryResponse {
        QueryResponse {
            visible,
            icon_count: 3,
            attention_count: if attention { 1 } else { 0 },
            notification_sum: 0,
            badge: BadgeSnapshot {
                metric: "attention_count".into(),
                value,
                attention,
                show_zero,
            },
            pid: 1,
            icons: Vec::new(),
        }
    }

    #[test]
    fn attention_warning() {
        let s = format_status(&q(true, 2, false, false), &StatusOpts::default());
        assert_eq!(s.state, "Warning");
        assert_eq!(s.text, "2");
    }

    #[test]
    fn hide_zero() {
        let s = format_status(&q(false, 0, false, false), &StatusOpts::default());
        assert_eq!(s.text, "");
        assert_eq!(s.state, "Idle");
    }

    #[test]
    fn show_zero() {
        let s = format_status(&q(false, 0, true, false), &StatusOpts::default());
        assert_eq!(s.text, "0");
    }

    #[test]
    fn visible_does_not_force_info() {
        let s = format_status(&q(false, 0, false, true), &StatusOpts::default());
        assert_eq!(s.state, "Idle");
        assert_eq!(s.text, "");
    }

    #[test]
    fn dock_activity_shows_icon_count() {
        let s = format_status_activity(
            &q(false, 0, false, false),
            &StatusOpts::default(),
            Activity::IconsChanged,
        );
        assert_eq!(s.state, "Info");
        assert_eq!(s.text, "3");
    }

    #[test]
    fn down() {
        let s = daemon_down(&StatusOpts::default());
        assert_eq!(s.state, "Critical");
        assert_eq!(s.text, "!");
    }
}
