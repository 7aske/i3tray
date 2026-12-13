use i3tray_ipc::QueryResponse;
use serde::Serialize;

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

pub fn format_status(q: &QueryResponse, opts: &StatusOpts) -> StatusJson {
    let text = if q.badge.value == 0 && !q.badge.show_zero {
        String::new()
    } else {
        q.badge.value.to_string()
    };
    let (icon, state) = if q.badge.attention {
        (opts.icon_attention.clone(), "Warning".into())
    } else if q.visible {
        (opts.icon.clone(), "Info".into())
    } else {
        (opts.icon.clone(), "Idle".into())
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
    fn visible_info() {
        let s = format_status(&q(false, 0, false, true), &StatusOpts::default());
        assert_eq!(s.state, "Info");
    }

    #[test]
    fn down() {
        let s = daemon_down(&StatusOpts::default());
        assert_eq!(s.state, "Critical");
        assert_eq!(s.text, "!");
    }
}
