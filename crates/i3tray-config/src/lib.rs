mod badge;
mod error;
mod ipc;
mod layout;
mod popup;
mod theme;

pub use badge::{Badge, BadgeMetric};
pub use error::ConfigError;
pub use ipc::Ipc;
pub use layout::{Gravity, Layout, SlotSize};
pub use popup::{Popup, PopupAnchor};
pub use theme::{parse_color, Theme};

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub layout: Layout,
    pub theme: Theme,
    pub badge: Badge,
    pub popup: Popup,
    pub ipc: Ipc,
}

impl Config {
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("i3tray")
            .join("config.toml")
    }

    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => {
                let p = Self::default_path();
                if !p.exists() {
                    let cfg = Self::default();
                    cfg.validate()?;
                    return Ok(cfg);
                }
                p
            }
        };
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
            path: path.clone(),
            source,
        })?;
        let cfg: Config = toml::from_str(&text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        self.layout.validate()?;
        self.theme.validate()?;
        self.badge.validate()?;
        self.popup.validate()?;
        self.ipc.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_validates() {
        Config::default().validate().unwrap();
    }

    #[test]
    fn example_toml_parses() {
        let text = include_str!("../../../config.example.toml");
        let cfg: Config = toml::from_str(text).unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.layout.icon_size, 24);
        assert_eq!(cfg.badge.metric, BadgeMetric::AttentionCount);
    }

    #[test]
    fn unknown_key_errors() {
        let err = toml::from_str::<Config>("weird = 1").unwrap_err();
        assert!(err.to_string().contains("weird") || err.to_string().contains("unknown"));
    }

    #[test]
    fn icon_size_zero_rejected() {
        let text = r#"
            [layout]
            icon_size = 0
        "#;
        let cfg: Config = toml::from_str(text).unwrap();
        let err = cfg.validate().unwrap_err();
        assert!(err.to_string().contains("icon_size"));
    }

    #[test]
    fn badge_metric_values() {
        for (toml_val, expected) in [
            ("attention_count", BadgeMetric::AttentionCount),
            ("icon_count", BadgeMetric::IconCount),
            ("notification_sum", BadgeMetric::NotificationSum),
        ] {
            let text = format!("[badge]\nmetric = \"{toml_val}\"\n");
            let cfg: Config = toml::from_str(&text).unwrap();
            assert_eq!(cfg.badge.metric, expected);
        }
    }

    #[test]
    fn invalid_badge_metric_rejected() {
        let text = r#"
            [badge]
            metric = "nope"
        "#;
        assert!(toml::from_str::<Config>(text).is_err());
    }

    #[test]
    fn color_parse() {
        assert_eq!(parse_color("#2e3440").unwrap(), (0x2e, 0x34, 0x40, 255));
        assert_eq!(
            parse_color("#2e344080").unwrap(),
            (0x2e, 0x34, 0x40, 0x80)
        );
    }

    #[test]
    fn socket_expands_runtime_dir() {
        std::env::set_var("XDG_RUNTIME_DIR", "/run/user/1000");
        let ipc = Ipc::default();
        assert_eq!(
            ipc.socket_path(),
            PathBuf::from("/run/user/1000/i3tray.sock")
        );
        assert_eq!(
            ipc.lock_path(),
            PathBuf::from("/run/user/1000/i3tray.lock")
        );
    }
}
