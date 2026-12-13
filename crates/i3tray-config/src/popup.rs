use serde::Deserialize;

use crate::ConfigError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PopupAnchor {
    #[default]
    BarButton,
    Primary,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Popup {
    pub dismiss_on_focus_loss: bool,
    pub dismiss_on_escape: bool,
    pub anchor: PopupAnchor,
    pub offset_x: i32,
    pub offset_y: i32,
}

impl Default for Popup {
    fn default() -> Self {
        Self {
            dismiss_on_focus_loss: true,
            dismiss_on_escape: true,
            anchor: PopupAnchor::BarButton,
            offset_x: 0,
            offset_y: 0,
        }
    }
}

impl Popup {
    pub fn validate(&self) -> Result<(), ConfigError> {
        Ok(())
    }
}
