use i3tray_config::Config;
use i3tray_ipc::{Anchor, IconInfo, TrayEvent};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrayCounts {
    pub icon_count: u32,
    pub attention_count: u32,
    pub notification_sum: u32,
}

pub trait TrayBackend {
    fn show(&mut self, anchor: Option<Anchor>) -> Result<(), String>;
    fn hide(&mut self) -> Result<(), String>;
    fn reload(&mut self, cfg: &Config) -> Result<(), String>;
    fn counts(&self) -> TrayCounts;
    fn visible(&self) -> bool;
    /// Ordered docked icons (same order as the popup layout).
    fn icons(&self) -> Vec<IconInfo> {
        Vec::new()
    }
    /// Drain queued dock/undock/attention events since the last call.
    fn drain_events(&mut self) -> Vec<TrayEvent> {
        Vec::new()
    }
    /// Pump X11 (or other) events; return true if visibility/counts may have changed.
    fn poll(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    fn shutdown(&mut self) -> Result<(), String> {
        self.hide()
    }
}

#[derive(Debug, Default)]
pub struct NullBackend {
    visible: bool,
    counts: TrayCounts,
}

impl NullBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TrayBackend for NullBackend {
    fn show(&mut self, _anchor: Option<Anchor>) -> Result<(), String> {
        self.visible = true;
        Ok(())
    }

    fn hide(&mut self) -> Result<(), String> {
        self.visible = false;
        Ok(())
    }

    fn reload(&mut self, _cfg: &Config) -> Result<(), String> {
        Ok(())
    }

    fn counts(&self) -> TrayCounts {
        self.counts
    }

    fn visible(&self) -> bool {
        self.visible
    }
}
