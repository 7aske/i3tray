# i3tray

Toggleable floating system tray for **i3** — keep icons off the bar until you need them.

i3 has no hideable tray. Putting every applet on i3bar wastes space; running a permanent stalonetray window is always visible. **i3tray** is a small Rust daemon that owns the XEmbed `_NET_SYSTEM_TRAY` selection, hosts icons in a themed popup, and exposes show/hide/query over a Unix socket so one **i3status-rs** block can toggle it.

```
i3status-rs  ──click──►  i3tray toggle --pointer
     ▲                         │
     │ status --watch          ▼
     └──────────────  floating XEmbed popup (+ snixembed for SNI apps)
```

## Features

- Floating popup tray (toggle, click-outside, Escape)
- Anchors near the pointer (works around i3status-rs not forwarding click geometry)
- Themed layout: icon size, padding, rows/cols, nord-ish colors
- IPC: `show` / `hide` / `toggle` / `query` / `ping` / `reload` / `events` / `status`
- Status block: Idle by default; brief Info + icon count on dock/undock; Warning on attention
- Ordered icon list on `query` (`window`, `class`, `title`, `attention`)
- X11 / i3 only (not Wayland)

## Requirements

| Need | Package / note |
|------|----------------|
| Build | Rust + Cargo (`rustup` or distro `rust`) |
| WM | i3 (X11) |
| Status bar | [i3status-rust](https://github.com/greshake/i3status-rust) (optional but intended) |
| SNI apps | **[snixembed](https://git.sr.ht/~steef/snixembed)** — Arch: `pacman -S snixembed` |

Without snixembed you only get classic XEmbed trays (e.g. `nm-applet`, birdtray). Blueman, Bitwarden, Telegram, Viber, many Electron apps need snixembed as `org.kde.StatusNotifierWatcher`.

Do **not** use Plasma `xembedsniproxy` here — that is the opposite direction.

## Build & install

```bash
git clone https://github.com/7aske/i3tray.git
cd i3tray
cargo build --release -p i3tray

install -Dm755 target/release/i3tray ~/.local/bin/i3tray
install -Dm755 contrib/i3tray-daemon ~/.local/bin/i3tray-daemon
```

Ensure `~/.local/bin` is on your `PATH`.

## Configuration

### 1. Disable i3bar’s tray

In your i3 config (`bar { ... }`):

```
tray_output none
```

Only one `_NET_SYSTEM_TRAY` owner can exist. i3tray must own it.

### 2. Start the daemon

```
exec_always --no-startup-id i3tray-daemon
```

`contrib/i3tray-daemon` clears a stale socket/lock, starts `i3tray daemon`, then starts **snixembed** only after `i3tray ping` succeeds.

### 3. Optional daemon config

```bash
mkdir -p ~/.config/i3tray
cp config.example.toml ~/.config/i3tray/config.toml
```

Highlights:

- `[layout]` — `icon_size`, `padding`, `rows` / `cols`
- `[theme]` — colors, `border_width`, `transparency`
- `[badge]` — `attention_count` (default) \| `icon_count` \| `notification_sum`
- `[popup]` — dismiss behavior, anchor offsets
- `[ipc]` — socket path (default `$XDG_RUNTIME_DIR/i3tray.sock`)

### 4. i3status-rs block

See [`contrib/i3status-rust.example.toml`](contrib/i3status-rust.example.toml):

```toml
[[block]]
block = "custom"
command = "i3tray status --watch --icon tray --icon-attention tray"
persistent = true
json = true
format = " $icon $text "
[[block.click]]
button = "left"
cmd = "i3tray toggle --pointer"
update = true
[[block.click]]
button = "middle"
cmd = "i3tray hide"
update = true
```

`persistent` + `status --watch` refreshes on dock/undock/attention instead of a timed poll. Opening the popup alone does **not** change the block state.

## CLI

```bash
i3tray daemon              # foreground daemon (prefer i3tray-daemon from i3)
i3tray toggle --pointer    # show/hide; anchor under the cursor
i3tray show | hide
i3tray query               # JSON: visibility, counts, icons[]
i3tray ping
i3tray reload              # reload ~/.config/i3tray/config.toml
i3tray events              # NDJSON dock / undock / attention stream
i3tray status              # one-shot JSON for i3status-rs
i3tray status --watch      # stream status lines (for persistent blocks)
```

Global flags: `--config <path>`, `--socket <path>`.

## How icons get there

1. **XEmbed** apps dock directly via `_NET_SYSTEM_TRAY`.
2. **StatusNotifierItem (SNI)** apps register on D-Bus. **snixembed** claims the watcher name and re-embeds them as XEmbed windows into i3tray.

SNI-only apps that autostart **before** snixembed may never show a tray icon until restarted (they often do not retry). Delay those apps until after `i3tray ping` succeeds — see notes in [`docs/unread-and-icon-events.md`](docs/unread-and-icon-events.md).

## Status & badges

| State | When |
|-------|------|
| Idle | Default; no attention |
| Info | Briefly after dock/undock (shows icon count) |
| Warning | One or more icons want attention (`_NET_WM_STATE_DEMANDS_ATTENTION`) |
| Critical | Daemon unreachable (`!`) |

There is **no** standard unread-count field on XEmbed or SNI. Apps like birdtray paint counts onto the pixmap. Aggregate unread needs app-specific sources (future work); details in [`docs/unread-and-icon-events.md`](docs/unread-and-icon-events.md).

## Project layout

```
crates/i3tray/          daemon, XEmbed host, CLI
crates/i3tray-config/   TOML config
crates/i3tray-ipc/      NDJSON request/response types
contrib/                i3tray-daemon helper, i3status-rs snippet
docs/                   design / investigation notes
```

## Troubleshooting

| Symptom | Likely fix |
|---------|------------|
| No icons at all | `tray_output none`; only one tray host; restart `i3tray-daemon` |
| Missing blueman / Bitwarden / Telegram / Viber | Install and run `snixembed`; ensure nothing else owns `org.kde.StatusNotifierWatcher` |
| Icon missing after login | App raced ahead of snixembed — restart the app, or delay its autostart |
| Popup overlaps the bar | Clearance is `bar_height + 2×border_width`; check `[theme] border_width` |
| Menus / tooltips broken | Don’t grab the keyboard on show (i3tray only grabs Escape); report if a regression returns full grab |
| Blank slots in the popup | Ghost icons — current builds prune dead children; restart daemon if you hit an old binary |

## License

MIT (see repository; personal utility — use and fork freely).
