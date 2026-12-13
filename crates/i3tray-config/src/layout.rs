use serde::Deserialize;

use crate::ConfigError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Gravity {
    #[default]
    Nw,
    Ne,
    Sw,
    Se,
    N,
    S,
    W,
    E,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum SlotSize {
    Square(u32),
    Wh(String),
}

impl Default for SlotSize {
    fn default() -> Self {
        Self::Square(0) // 0 means "use icon_size"
    }
}

impl SlotSize {
    pub fn wh(&self, icon_size: u32) -> Result<(u32, u32), ConfigError> {
        match self {
            Self::Square(0) => Ok((icon_size, icon_size)),
            Self::Square(n) => Ok((*n, *n)),
            Self::Wh(s) => parse_wh(s),
        }
    }
}

fn parse_wh(s: &str) -> Result<(u32, u32), ConfigError> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| ConfigError::Validation(format!("slot_size/max_geometry expected WxH, got {s}")))?;
    let w: u32 = w
        .parse()
        .map_err(|_| ConfigError::Validation(format!("invalid width in {s}")))?;
    let h: u32 = h
        .parse()
        .map_err(|_| ConfigError::Validation(format!("invalid height in {s}")))?;
    if w == 0 || h == 0 {
        return Err(ConfigError::Validation(
            "geometry dimensions must be > 0".into(),
        ));
    }
    Ok((w, h))
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Layout {
    pub icon_size: u32,
    pub slot_size: SlotSize,
    pub padding: u32,
    pub rows: u32,
    pub cols: u32,
    pub max_geometry: Option<String>,
    pub icon_gravity: Gravity,
    pub grow_gravity: Gravity,
    pub window_width: u32,
    pub window_height: u32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            icon_size: 24,
            slot_size: SlotSize::default(),
            padding: 4,
            rows: 1,
            cols: 0,
            max_geometry: None,
            icon_gravity: Gravity::Nw,
            grow_gravity: Gravity::Ne,
            window_width: 0,
            window_height: 0,
        }
    }
}

impl Layout {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.icon_size == 0 {
            return Err(ConfigError::Validation("layout.icon_size must be > 0".into()));
        }
        let (sw, sh) = self.slot_size.wh(self.icon_size)?;
        if sw == 0 || sh == 0 {
            return Err(ConfigError::Validation("layout.slot_size must be > 0".into()));
        }
        if let Some(ref g) = self.max_geometry {
            let _ = parse_wh(g)?;
        }
        Ok(())
    }

    pub fn slot_wh(&self) -> Result<(u32, u32), ConfigError> {
        self.slot_size.wh(self.icon_size)
    }

    pub fn max_slots(&self) -> Result<Option<(u32, u32)>, ConfigError> {
        self.max_geometry.as_ref().map(|g| parse_wh(g)).transpose()
    }
}
