use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Anchor {
    pub output: Option<String>,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Show { #[serde(default)] anchor: Option<Anchor> },
    Hide,
    Toggle { #[serde(default)] anchor: Option<Anchor> },
    Query,
    Reload,
    /// Subscribe to a long-lived NDJSON event stream (dock/undock/attention).
    Events,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BadgeSnapshot {
    pub metric: String,
    pub value: u32,
    pub attention: bool,
    pub show_zero: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IconInfo {
    pub window: u32,
    pub class: String,
    pub title: String,
    pub attention: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum TrayEvent {
    Dock {
        window: u32,
        class: String,
        title: String,
        attention: bool,
    },
    Undock {
        window: u32,
        class: String,
        title: String,
    },
    Attention {
        window: u32,
        attention: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueryResponse {
    pub visible: bool,
    pub icon_count: u32,
    pub attention_count: u32,
    pub notification_sum: u32,
    pub badge: BadgeSnapshot,
    pub pid: u32,
    #[serde(default)]
    pub icons: Vec<IconInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Response {
    Ok {
        v: u32,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        query: Option<QueryResponse>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

impl Response {
    pub fn pong() -> Self {
        Self::Ok {
            v: PROTOCOL_VERSION,
            ok: true,
            query: None,
            error: None,
        }
    }

    pub fn query(q: QueryResponse) -> Self {
        Self::Ok {
            v: PROTOCOL_VERSION,
            ok: true,
            query: Some(q),
            error: None,
        }
    }

    pub fn ok() -> Self {
        Self::pong()
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self::Ok {
            v: PROTOCOL_VERSION,
            ok: false,
            query: None,
            error: Some(msg.into()),
        }
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok { ok: true, .. })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("empty request")]
    Empty,
}

pub fn encode_request(req: &Request) -> Result<String, IpcError> {
    Ok(serde_json::to_string(req)?)
}

pub fn decode_request(line: &str) -> Result<Request, IpcError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(IpcError::Empty);
    }
    Ok(serde_json::from_str(line)?)
}

pub fn encode_response(resp: &Response) -> Result<String, IpcError> {
    Ok(serde_json::to_string(resp)?)
}

pub fn decode_response(line: &str) -> Result<Response, IpcError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(IpcError::Empty);
    }
    Ok(serde_json::from_str(line)?)
}

pub fn encode_event(ev: &TrayEvent) -> Result<String, IpcError> {
    Ok(serde_json::to_string(ev)?)
}

pub fn decode_event(line: &str) -> Result<TrayEvent, IpcError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(IpcError::Empty);
    }
    Ok(serde_json::from_str(line)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_toggle_with_anchor() {
        let req = Request::Toggle {
            anchor: Some(Anchor {
                output: Some("DP-1".into()),
                x: 10,
                y: 20,
                w: 30,
                h: 40,
            }),
        };
        let s = encode_request(&req).unwrap();
        let back = decode_request(&s).unwrap();
        assert_eq!(req, back);
    }

    #[test]
    fn query_response_json() {
        let resp = Response::query(QueryResponse {
            visible: true,
            icon_count: 2,
            attention_count: 1,
            notification_sum: 0,
            badge: BadgeSnapshot {
                metric: "attention_count".into(),
                value: 1,
                attention: true,
                show_zero: false,
            },
            pid: 123,
            icons: vec![IconInfo {
                window: 42,
                class: "birdtray".into(),
                title: "Mail".into(),
                attention: true,
            }],
        });
        let s = encode_response(&resp).unwrap();
        assert!(s.contains("\"v\":1"));
        assert!(s.contains("birdtray"));
        let back = decode_response(&s).unwrap();
        assert!(back.is_ok());
    }

    #[test]
    fn tray_event_roundtrip() {
        let ev = TrayEvent::Dock {
            window: 9,
            class: "nm-applet".into(),
            title: "Network".into(),
            attention: false,
        };
        let s = encode_event(&ev).unwrap();
        assert_eq!(decode_event(&s).unwrap(), ev);
        let s2 = encode_request(&Request::Events).unwrap();
        assert_eq!(decode_request(&s2).unwrap(), Request::Events);
    }
}
