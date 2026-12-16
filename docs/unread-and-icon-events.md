# Tray icon events & unread counts

Investigation notes for i3tray (2026-12-13).

## Can we know when a tray icon is created?

**Yes — for both protocols we care about.**

| Path | Event | What we get today |
|---|---|---|
| XEmbed `_NET_SYSTEM_TRAY` | `SYSTEM_TRAY_REQUEST_DOCK` client message | Window id; then `WM_CLASS` / `_NET_WM_NAME` |
| XEmbed | `DestroyNotify` / `ReparentNotify` | Icon gone |
| StatusNotifierItem (SNI) | `StatusNotifierItemRegistered` on the watcher | Bus name + object path |

Today i3tray is an **XEmbed host** only. Icons that arrive via **snixembed** show up as ordinary XEmbed docks (often `WM_NAME=snixembed`), so we see create/destroy, but lose most SNI metadata.

To convey richer “icon created” info to the status block / scripts:

1. Emit an IPC event / signal on dock (and undock), e.g. NDJSON on a subscribe socket or `i3tray events` stream:
   `{ "event":"dock", "window":123, "class":"birdtray", "title":"…" }`
2. Optionally become (or talk to) a **StatusNotifierWatcher** ourselves and forward SNI `Id` / `Title` / `Status` / `ToolTip` without relying on snixembed’s stripped XEmbed windows.

## Can we read an unread count?

**There is no standard numeric unread field on classic XEmbed tray icons.**

### StatusNotifierItem (best generic signal)

Freedesktop SNI has **no `UnreadCount` property**. Apps convey urgency like this:

| Property / signal | Useful for |
|---|---|
| `Status` = `NeedsAttention` | Attention flag (already planned / partial via X urgency) |
| `ToolTip` `(icon, title, description)` | Free text — some apps put `"3 unread"` here |
| `Title` | Sometimes includes a count |
| `OverlayIcon*` | Visual badge only; snixembed does **not** forward these |
| `AttentionIcon*` | Visual only; snixembed does **not** forward these |
| `NewIcon` / painted pixmap | Count drawn *into* the icon image (birdtray) |

So a generic SNI watcher can:

- Set `attention` from `Status == NeedsAttention`
- Best-effort parse digits from `ToolTip` title/description / `Title` (fragile, app-specific)
- **Not** reliably get birdtray’s number without reading pixels or using an app API — birdtray **draws the count on the icon**

### App-specific (reliable counts)

| App | Realistic approach |
|---|---|
| **birdtray** | Reads Thunderbird `.msf` (mork) itself; no D-Bus unread API found. Options: parse the same mork files birdtray monitors, or OCR/icon differencing (bad). |
| **Telegram Desktop** | Session bus name `org.telegram.desktop` exists; no obvious unread property on the introspected root. May need Telegram’s own API / flatpak portal / parsing window title when not behind snixembed. |
| **Bitwarden / Electron** | Usually SNI; count rarely exposed as a number — more often badge via overlay icon or title. |
| **nm-applet** | `_NET_WM_NAME` can describe connection state (not a count). |

### What XEmbed alone gives us today

From live docked windows on this machine:

- Create/destroy: yes  
- `WM_CLASS`: yes (`birdtray`, `TelegramDesktop`, `nm-applet`, …)  
- `_NET_WM_NAME`: sometimes useful (`nm-applet`); snixembed proxies often just `"snixembed"`  
- Urgency (`_NET_WM_STATE_DEMANDS_ATTENTION`): usable for attention, not a count  
- Unread integer: **not available** in the protocol

## Recommended direction for i3tray

**Phase A — convey create/remove (done)**  
- Ordered icon list in `query` with `class` + `title`  
- `events` stream: `dock` / `undock` / `attention` (`i3tray events`)  
- Status block can show attention + icon count with real names

**Phase B — attention from SNI (medium)**  
- Either embed a minimal StatusNotifierWatcher next to XEmbed, or subscribe alongside snixembed if possible  
- Map `NeedsAttention` → per-icon attention (better than X urgency alone)

**Phase C — unread numbers (app plugins, not protocol)**  
- Pluggable `UnreadSource` per app id, e.g.:
  - `birdtray`: optional mork path list (same as birdtray settings)
  - `telegram`: TBD if a stable local API appears
  - generic: regex on SNI `ToolTip` when we host SNI
- Sum those into `notification_sum` / configurable badge metric (already in config)

**Not recommended:** OCR of icon pixmaps for counts.

## Bottom line

- **Icon created/removed:** yes, we can and should expose that over IPC.  
- **Unread count:** not from XEmbed/SNI as a standard field; only via **app-specific sources** or fragile tooltip parsing once we see real SNI properties (ideally by hosting SNI ourselves rather than only snixembed→XEmbed).
