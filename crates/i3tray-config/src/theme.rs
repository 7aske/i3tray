use serde::Deserialize;

use crate::ConfigError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Theme {
    pub background: String,
    pub border: String,
    pub border_width: u32,
    /// 0 = opaque, 100 = fully transparent intent
    pub transparency: u8,
    pub urgent: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: "#2e3440".into(),
            border: "#4c566a".into(),
            border_width: 2,
            transparency: 0,
            urgent: "#bf616a".into(),
        }
    }
}

impl Theme {
    pub fn validate(&self) -> Result<(), ConfigError> {
        parse_color(&self.background)?;
        parse_color(&self.border)?;
        parse_color(&self.urgent)?;
        if self.transparency > 100 {
            return Err(ConfigError::Validation(
                "theme.transparency must be 0..=100".into(),
            ));
        }
        Ok(())
    }
}

/// Returns (r,g,b,a) with a in 0..=255
pub fn parse_color(s: &str) -> Result<(u8, u8, u8, u8), ConfigError> {
    let s = s.trim();
    if !s.starts_with('#') {
        return Err(ConfigError::Validation(format!(
            "color must be #RRGGBB or #RRGGBBAA, got {s}"
        )));
    }
    let hex = &s[1..];
    match hex.len() {
        6 => {
            let n = u32::from_str_radix(hex, 16).map_err(|_| {
                ConfigError::Validation(format!("invalid color {s}"))
            })?;
            Ok((
                ((n >> 16) & 0xff) as u8,
                ((n >> 8) & 0xff) as u8,
                (n & 0xff) as u8,
                255,
            ))
        }
        8 => {
            let n = u32::from_str_radix(hex, 16).map_err(|_| {
                ConfigError::Validation(format!("invalid color {s}"))
            })?;
            Ok((
                ((n >> 24) & 0xff) as u8,
                ((n >> 16) & 0xff) as u8,
                ((n >> 8) & 0xff) as u8,
                (n & 0xff) as u8,
            ))
        }
        _ => Err(ConfigError::Validation(format!(
            "color must be #RRGGBB or #RRGGBBAA, got {s}"
        ))),
    }
}
