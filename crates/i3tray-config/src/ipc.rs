use std::path::PathBuf;

use serde::Deserialize;

use crate::ConfigError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Ipc {
    /// May contain `$XDG_RUNTIME_DIR`; expanded by [`Ipc::socket_path`].
    pub socket: String,
}

impl Default for Ipc {
    fn default() -> Self {
        Self {
            socket: "$XDG_RUNTIME_DIR/i3tray.sock".into(),
        }
    }
}

impl Ipc {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.socket.trim().is_empty() {
            return Err(ConfigError::Validation("ipc.socket must not be empty".into()));
        }
        Ok(())
    }

    pub fn socket_path(&self) -> PathBuf {
        expand_path(&self.socket)
    }

    pub fn lock_path(&self) -> PathBuf {
        let mut p = self.socket_path();
        p.set_extension("lock");
        p
    }
}

fn expand_path(s: &str) -> PathBuf {
    let mut out = s.to_string();
    if out.contains("$XDG_RUNTIME_DIR") {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("TMPDIR")
                    .map(PathBuf::from)
                    .or_else(|| Some(std::env::temp_dir()))
            })
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        out = out.replace(
            "$XDG_RUNTIME_DIR",
            runtime.to_string_lossy().as_ref(),
        );
    }
    if let Some(rest) = out.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(out)
}
