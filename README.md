# i3tray

Toggleable floating XEmbed system tray for i3, controlled from i3status-rs.

## Build

```bash
cargo build --release -p i3tray
```

## Run

1. Disable i3bar tray: `tray_output none`
2. Install `snixembed` (proxies StatusNotifierItem apps like blueman / Bitwarden into XEmbed)
3. Start via: `exec_always --no-startup-id i3tray-daemon` (starts `i3tray` + `snixembed`)
4. Add the block from `contrib/i3status-rust.example.toml`
5. Optional config: copy `config.example.toml` → `~/.config/i3tray/config.toml`

## CLI

```bash
i3tray daemon
i3tray toggle --pointer
i3tray show | hide | query | ping | reload
i3tray status   # JSON for i3status-rs
```
