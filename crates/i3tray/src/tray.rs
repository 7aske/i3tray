//! XEmbed `_NET_SYSTEM_TRAY` host + floating popup.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use i3tray_config::{parse_color, Config};
use i3tray_ipc::{Anchor, IconInfo, TrayEvent};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;

use crate::backend::{TrayBackend, TrayCounts};
use crate::layout::layout_slots;
use crate::place::{bar_clearance, clamp_with_bar_margin, place_near_anchor, BarGeom, Rect};

/// Ignore outside-click dismiss for this long after show (bar click / grab race).
const DISMISS_GRACE: Duration = Duration::from_millis(400);

const SYSTEM_TRAY_REQUEST_DOCK: u32 = 0;
const XEMBED_EMBEDDED_NOTIFY: u32 = 0;
const XEMBED_VERSION: u32 = 0;

struct Icon {
    window: Window,
    class: String,
    title: String,
    attention: bool,
}

impl Icon {
    fn info(&self) -> IconInfo {
        IconInfo {
            window: self.window,
            class: self.class.clone(),
            title: self.title.clone(),
            attention: self.attention,
        }
    }

    fn dock_event(&self) -> TrayEvent {
        TrayEvent::Dock {
            window: self.window,
            class: self.class.clone(),
            title: self.title.clone(),
            attention: self.attention,
        }
    }

    fn undock_event(&self) -> TrayEvent {
        TrayEvent::Undock {
            window: self.window,
            class: self.class.clone(),
            title: self.title.clone(),
        }
    }
}

pub struct XembedTrayBackend {
    conn: RustConnection,
    screen_num: usize,
    root: Window,
    panel: Window,
    /// Fullscreen input-only window under the panel; clicks here dismiss without stealing icon clicks.
    catcher: Window,
    atoms: Atoms,
    config: Config,
    /// Dock order (stable). Ghost/destroyed windows are pruned before layout.
    icons: Vec<Icon>,
    pending_events: Vec<TrayEvent>,
    visible: bool,
    shown_at: Option<Instant>,
    bg_pixel: u32,
    border_pixel: u32,
}

struct Atoms {
    net_system_tray_s: Atom,
    net_system_tray_opcode: Atom,
    net_system_tray_orientation: Atom,
    net_wm_state: Atom,
    net_wm_state_skip_taskbar: Atom,
    net_wm_state_sticky: Atom,
    net_wm_state_demands_attention: Atom,
    net_wm_name: Atom,
    wm_class: Atom,
    wm_name: Atom,
    utf8_string: Atom,
    manager: Atom,
    xembed: Atom,
}

impl Atoms {
    fn intern(conn: &RustConnection) -> Result<Self, String> {
        let screen = 0u8; // selection for screen 0; typical single logical screen
        let tray_sel = format!("_NET_SYSTEM_TRAY_S{screen}");
        Ok(Self {
            net_system_tray_s: intern(conn, &tray_sel)?,
            net_system_tray_opcode: intern(conn, "_NET_SYSTEM_TRAY_OPCODE")?,
            net_system_tray_orientation: intern(conn, "_NET_SYSTEM_TRAY_ORIENTATION")?,
            net_wm_state: intern(conn, "_NET_WM_STATE")?,
            net_wm_state_skip_taskbar: intern(conn, "_NET_WM_STATE_SKIP_TASKBAR")?,
            net_wm_state_sticky: intern(conn, "_NET_WM_STATE_STICKY")?,
            net_wm_state_demands_attention: intern(conn, "_NET_WM_STATE_DEMANDS_ATTENTION")?,
            net_wm_name: intern(conn, "_NET_WM_NAME")?,
            wm_class: intern(conn, "WM_CLASS")?,
            wm_name: intern(conn, "WM_NAME")?,
            utf8_string: intern(conn, "UTF8_STRING")?,
            manager: intern(conn, "MANAGER")?,
            xembed: intern(conn, "_XEMBED")?,
        })
    }
}

fn intern(conn: &RustConnection, name: &str) -> Result<Atom, String> {
    Ok(conn
        .intern_atom(false, name.as_bytes())
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?
        .atom)
}

impl XembedTrayBackend {
    pub fn new(config: Config) -> Result<Self, String> {
        let (conn, screen_num) = RustConnection::connect(None).map_err(|e| e.to_string())?;
        let root = conn.setup().roots[screen_num].root;
        let atoms = Atoms::intern(&conn)?;

        // Fail if selection already owned by a live owner
        let owner = conn
            .get_selection_owner(atoms.net_system_tray_s)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?
            .owner;
        if owner != x11rb::NONE {
            return Err(format!(
                "system tray selection already owned (window {owner:#x}); set i3bar tray_output none"
            ));
        }

        let (br, bg, bb, _) =
            parse_color(&config.theme.background).unwrap_or((0x2e, 0x34, 0x40, 255));
        let (rr, rg, rb, _) =
            parse_color(&config.theme.border).unwrap_or((0x4c, 0x56, 0x6a, 255));
        let bg_pixel = pack_rgb(br, bg, bb);
        let border_pixel = pack_rgb(rr, rg, rb);

        let screen = &conn.setup().roots[screen_num];
        let sw = screen.width_in_pixels;
        let sh = screen.height_in_pixels;

        let win_id = conn.generate_id().map_err(|e| e.to_string())?;
        let border = config.theme.border_width;
        // Do NOT select SUBSTRUCTURE_REDIRECT — that is a WM role and breaks icon input.
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win_id,
            root,
            0,
            0,
            200,
            40,
            border as u16,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(bg_pixel)
                .border_pixel(border_pixel)
                .override_redirect(1)
                .event_mask(
                    EventMask::STRUCTURE_NOTIFY
                        | EventMask::PROPERTY_CHANGE
                        | EventMask::SUBSTRUCTURE_NOTIFY
                        | EventMask::KEY_PRESS
                        | EventMask::FOCUS_CHANGE,
                ),
        )
        .map_err(|e| e.to_string())?;

        let catcher = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            catcher,
            root,
            0,
            0,
            sw,
            sh,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::BUTTON_PRESS),
        )
        .map_err(|e| e.to_string())?;

        conn.change_property32(
            PropMode::REPLACE,
            win_id,
            atoms.net_wm_state,
            AtomEnum::ATOM,
            &[
                atoms.net_wm_state_skip_taskbar,
                atoms.net_wm_state_sticky,
            ],
        )
        .map_err(|e| e.to_string())?;

        conn.change_property32(
            PropMode::REPLACE,
            win_id,
            atoms.net_system_tray_orientation,
            AtomEnum::CARDINAL,
            &[0],
        )
        .map_err(|e| e.to_string())?;

        conn.set_selection_owner(win_id, atoms.net_system_tray_s, x11rb::CURRENT_TIME)
            .map_err(|e| e.to_string())?;
        let owner = conn
            .get_selection_owner(atoms.net_system_tray_s)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?
            .owner;
        if owner != win_id {
            return Err("failed to acquire system tray selection".into());
        }

        let event = ClientMessageEvent::new(
            32,
            root,
            atoms.manager,
            [
                x11rb::CURRENT_TIME,
                atoms.net_system_tray_s,
                win_id,
                0,
                0,
            ],
        );
        conn.send_event(false, root, EventMask::STRUCTURE_NOTIFY, event)
            .map_err(|e| e.to_string())?;
        conn.flush().map_err(|e| e.to_string())?;

        Ok(Self {
            conn,
            screen_num,
            root,
            panel: win_id,
            catcher,
            atoms,
            config,
            icons: Vec::new(),
            pending_events: Vec::new(),
            visible: false,
            shown_at: None,
            bg_pixel,
            border_pixel,
        })
    }

    fn in_dismiss_grace(&self) -> bool {
        self.shown_at
            .map(|t| t.elapsed() < DISMISS_GRACE)
            .unwrap_or(false)
    }

    fn has_icon(&self, window: Window) -> bool {
        self.icons.iter().any(|i| i.window == window)
    }

    fn remove_icon(&mut self, window: Window) -> bool {
        if let Some(pos) = self.icons.iter().position(|i| i.window == window) {
            let icon = self.icons.remove(pos);
            self.pending_events.push(icon.undock_event());
            true
        } else {
            false
        }
    }

    /// Drop icons that are no longer children of the panel (destroyed / reparented away).
    /// Those otherwise leave blank slots in the layout.
    fn prune_dead_icons(&mut self) -> bool {
        let live: HashSet<Window> = match self.conn.query_tree(self.panel) {
            Ok(cookie) => match cookie.reply() {
                Ok(tree) => tree.children.into_iter().collect(),
                Err(_) => return false,
            },
            Err(_) => return false,
        };
        let mut removed = false;
        let mut keep = Vec::with_capacity(self.icons.len());
        for icon in self.icons.drain(..) {
            if live.contains(&icon.window) {
                keep.push(icon);
            } else {
                self.pending_events.push(icon.undock_event());
                removed = true;
            }
        }
        self.icons = keep;
        removed
    }

    fn read_wm_class(&self, win: Window) -> String {
        let Ok(cookie) = self
            .conn
            .get_property(false, win, self.atoms.wm_class, 0u32, 0, 256)
        else {
            return String::new();
        };
        let Ok(reply) = cookie.reply() else {
            return String::new();
        };
        // WM_CLASS is two null-terminated strings: instance\0class\0
        let raw = String::from_utf8_lossy(&reply.value);
        let parts: Vec<&str> = raw.split('\0').filter(|s| !s.is_empty()).collect();
        match parts.as_slice() {
            [instance, ..] if !instance.is_empty() => (*instance).to_string(),
            _ => String::new(),
        }
    }

    fn read_window_title(&self, win: Window) -> String {
        if let Some(t) = self.read_string_prop(win, self.atoms.net_wm_name, self.atoms.utf8_string)
        {
            if !t.is_empty() {
                return t;
            }
        }
        self.read_string_prop(win, self.atoms.wm_name, 0u32)
            .unwrap_or_default()
    }

    fn read_string_prop(&self, win: Window, atom: Atom, type_: Atom) -> Option<String> {
        let cookie = self.conn.get_property(false, win, atom, type_, 0, 256).ok()?;
        let reply = cookie.reply().ok()?;
        if reply.value.is_empty() {
            return None;
        }
        let s = String::from_utf8_lossy(&reply.value)
            .trim_end_matches('\0')
            .to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn relayout(&mut self) -> Result<(), String> {
        self.prune_dead_icons();
        let n = self.icons.len();
        let plan = layout_slots(&self.config.layout, n);
        self.conn
            .configure_window(
                self.panel,
                &ConfigureWindowAux::new()
                    .width(plan.window_w)
                    .height(plan.window_h),
            )
            .map_err(|e| e.to_string())?;

        for (i, icon) in self.icons.iter().enumerate() {
            if let Some(slot) = plan.slots.get(i) {
                // Ignore errors on a racing destroy — prune next time.
                let _ = self.conn.configure_window(
                    icon.window,
                    &ConfigureWindowAux::new()
                        .x(slot.x)
                        .y(slot.y)
                        .width(slot.w)
                        .height(slot.h),
                );
            }
        }
        self.conn.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn monitor_at(&self, px: i32, py: i32) -> Rect {
        let screen = &self.conn.setup().roots[self.screen_num];
        let fallback = Rect {
            x: 0,
            y: 0,
            w: i32::from(screen.width_in_pixels),
            h: i32::from(screen.height_in_pixels),
        };
        match self.randr_monitor_at(px, py) {
            Some(r) => r,
            None => fallback,
        }
    }

    fn randr_monitor_at(&self, px: i32, py: i32) -> Option<Rect> {
        use x11rb::protocol::randr::ConnectionExt as _;

        let resources = self
            .conn
            .randr_get_screen_resources_current(self.root)
            .ok()?
            .reply()
            .ok()?;
        let mut fallback = None;
        for output in resources.outputs {
            let info = self
                .conn
                .randr_get_output_info(output, resources.config_timestamp)
                .ok()?
                .reply()
                .ok()?;
            if info.crtc == 0 {
                continue;
            }
            let crtc = self
                .conn
                .randr_get_crtc_info(info.crtc, resources.config_timestamp)
                .ok()?
                .reply()
                .ok()?;
            if crtc.width == 0 || crtc.height == 0 {
                continue;
            }
            let r = Rect {
                x: i32::from(crtc.x),
                y: i32::from(crtc.y),
                w: i32::from(crtc.width),
                h: i32::from(crtc.height),
            };
            if fallback.is_none() {
                fallback = Some(r);
            }
            if r.contains(px, py) {
                return Some(r);
            }
        }
        fallback
    }

    fn outer_size(&self, plan_w: u32, plan_h: u32) -> (i32, i32) {
        let b = self.config.theme.border_width as i32;
        (plan_w as i32 + 2 * b, plan_h as i32 + 2 * b)
    }

    /// Find a top-level i3bar window on `mon` (WM_CLASS contains "i3bar").
    fn i3bar_on_monitor(&self, mon: Rect) -> Option<BarGeom> {
        let tree = self.conn.query_tree(self.root).ok()?.reply().ok()?;
        for &win in &tree.children {
            if let Some(b) = self.bar_geom_if_i3bar(win, mon) {
                return Some(b);
            }
        }
        None
    }

    fn bar_geom_if_i3bar(&self, win: Window, mon: Rect) -> Option<BarGeom> {
        let class_atom = intern(&self.conn, "WM_CLASS").ok()?;
        let name_atom = intern(&self.conn, "WM_NAME").ok()?;
        // type=0 → AnyPropertyType (WM_CLASS is STRING / STRING_UTF8 depending on client)
        let class = self
            .conn
            .get_property(false, win, class_atom, 0u32, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|p| String::from_utf8_lossy(&p.value).to_ascii_lowercase())
            .unwrap_or_default();
        let name = self
            .conn
            .get_property(false, win, name_atom, 0u32, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|p| String::from_utf8_lossy(&p.value).to_ascii_lowercase())
            .unwrap_or_default();
        if !class.contains("i3bar") && !name.contains("i3bar") {
            return None;
        }
        let geom = self.conn.get_geometry(win).ok()?.reply().ok()?;
        let trans = self
            .conn
            .translate_coordinates(win, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let b = BarGeom {
            x: i32::from(trans.dst_x),
            y: i32::from(trans.dst_y),
            w: i32::from(geom.width),
            h: i32::from(geom.height).max(1),
        };
        // Same vertical band and overlapping horizontally with this monitor.
        let vert_ok = b.y + b.h > mon.y && b.y < mon.y + mon.h;
        let horiz_overlap = b.x < mon.x + mon.w && b.x + b.w > mon.x;
        if vert_ok && horiz_overlap {
            Some(b)
        } else {
            None
        }
    }

    fn place(&mut self, anchor: Option<&Anchor>) -> Result<(), String> {
        let plan = layout_slots(&self.config.layout, self.icons.len());
        let (outer_w, outer_h) = self.outer_size(plan.window_w, plan.window_h);
        let border = self.config.theme.border_width as i32;
        let screen = &self.conn.setup().roots[self.screen_num];

        let (x, y) = match anchor {
            Some(a) => {
                let mon = self.monitor_at(a.x, a.y);
                let bar = self.i3bar_on_monitor(mon);
                place_near_anchor(
                    a.x,
                    a.y,
                    a.w.max(1) as i32,
                    a.h.max(1) as i32,
                    outer_w,
                    outer_h,
                    self.config.popup.offset_x,
                    self.config.popup.offset_y,
                    mon,
                    bar,
                    border,
                )
            }
            None => {
                let mon = self.monitor_at(i32::from(screen.width_in_pixels) / 2, 0);
                let bar_h = self
                    .i3bar_on_monitor(mon)
                    .map(|b| b.h)
                    .unwrap_or(24);
                let clear = bar_clearance(bar_h, border);
                let x = mon.x + mon.w - outer_w - 8 + self.config.popup.offset_x;
                // Default: just under the top clearance band (mouse-less show).
                let y = mon.y + clear + self.config.popup.offset_y;
                clamp_with_bar_margin(x, y, outer_w, outer_h, mon, bar_h, border)
            }
        };

        self.conn
            .configure_window(
                self.panel,
                &ConfigureWindowAux::new()
                    .x(x)
                    .y(y)
                    .width(plan.window_w)
                    .height(plan.window_h),
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn grab_escape_key(&self) -> Result<(), String> {
        // Passive Escape (keycode 9 on typical PC layouts) without a full keyboard grab,
        // so tray icon menus can grab the keyboard themselves.
        self.conn
            .grab_key(
                true,
                self.root,
                ModMask::ANY,
                9u8,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn ungrab_escape_key(&self) {
        let _ = self
            .conn
            .ungrab_key(9u8, self.root, ModMask::ANY);
    }

    fn dock(&mut self, icon: Window) -> Result<(), String> {
        if self.has_icon(icon) {
            return Ok(());
        }
        self.conn
            .change_window_attributes(
                icon,
                &ChangeWindowAttributesAux::new().event_mask(
                    EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE,
                ),
            )
            .map_err(|e| e.to_string())?;

        self.conn
            .reparent_window(icon, self.panel, 0, 0)
            .map_err(|e| e.to_string())?;

        // XEMBED_EMBEDDED_NOTIFY
        let msg = ClientMessageEvent::new(
            32,
            icon,
            self.atoms.xembed,
            [
                x11rb::CURRENT_TIME,
                XEMBED_EMBEDDED_NOTIFY,
                0,
                self.panel,
                XEMBED_VERSION,
            ],
        );
        self.conn
            .send_event(false, icon, EventMask::NO_EVENT, msg)
            .map_err(|e| e.to_string())?;

        self.conn.map_window(icon).map_err(|e| e.to_string())?;
        let attention = self.icon_wants_attention(icon);
        let class = self.read_wm_class(icon);
        let title = self.read_window_title(icon);
        let entry = Icon {
            window: icon,
            class,
            title,
            attention,
        };
        self.pending_events.push(entry.dock_event());
        self.icons.push(entry);
        self.relayout()?;
        Ok(())
    }

    fn icon_wants_attention(&self, icon: Window) -> bool {
        let Ok(cookie) = self.conn.get_property(
            false,
            icon,
            self.atoms.net_wm_state,
            AtomEnum::ATOM,
            0,
            64,
        ) else {
            return false;
        };
        let Ok(reply) = cookie.reply() else {
            return false;
        };
        let wants = reply
            .value32()
            .into_iter()
            .flatten()
            .any(|a| a == self.atoms.net_wm_state_demands_attention);
        wants
    }

    fn refresh_attention(&mut self) {
        let wins: Vec<Window> = self.icons.iter().map(|i| i.window).collect();
        let atts: Vec<bool> = wins
            .iter()
            .map(|w| self.icon_wants_attention(*w))
            .collect();
        for (icon, att) in self.icons.iter_mut().zip(atts) {
            if icon.attention != att {
                icon.attention = att;
                self.pending_events.push(TrayEvent::Attention {
                    window: icon.window,
                    attention: att,
                });
            }
        }
    }

    fn handle_event(&mut self, event: Event) -> Result<bool, String> {
        let mut changed = false;
        match event {
            Event::ClientMessage(ev) => {
                if ev.type_ == self.atoms.net_system_tray_opcode {
                    let data = ev.data.as_data32();
                    let opcode = data[1];
                    if opcode == SYSTEM_TRAY_REQUEST_DOCK {
                        let icon = data[2];
                        self.dock(icon)?;
                        changed = true;
                    }
                }
            }
            Event::DestroyNotify(ev) => {
                if self.remove_icon(ev.window) {
                    self.relayout()?;
                    changed = true;
                }
            }
            Event::ReparentNotify(ev) => {
                // Icon moved out of our panel (or never ours) — drop ghost slots.
                if self.has_icon(ev.window) && ev.parent != self.panel {
                    self.remove_icon(ev.window);
                    self.relayout()?;
                    changed = true;
                }
            }
            Event::UnmapNotify(ev) => {
                // snixembed sometimes destroys via unmap+reparent; prune if no longer a child.
                if self.has_icon(ev.window) && self.prune_dead_icons() {
                    self.relayout()?;
                    changed = true;
                }
            }
            Event::PropertyNotify(ev) => {
                if self.has_icon(ev.window) && ev.atom == self.atoms.net_wm_state {
                    self.refresh_attention();
                    changed = true;
                }
            }
            Event::KeyPress(ev)
                if self.visible && self.config.popup.dismiss_on_escape && ev.detail == 9 =>
            {
                self.hide()?;
                changed = true;
            }
            _ => {}
        }
        Ok(changed)
    }
}

fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    // Common TrueColor 24-bit packing (may be wrong on exotic visuals; fine for nord i3)
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

impl TrayBackend for XembedTrayBackend {
    fn show(&mut self, anchor: Option<Anchor>) -> Result<(), String> {
        self.place(anchor.as_ref())?;
        self.relayout()?;

        // Resize catcher to current screen (multi-monitor / hotplug).
        let screen = &self.conn.setup().roots[self.screen_num];
        if self.config.popup.dismiss_on_focus_loss {
            self.conn
                .configure_window(
                    self.catcher,
                    &ConfigureWindowAux::new()
                        .x(0)
                        .y(0)
                        .width(u32::from(screen.width_in_pixels))
                        .height(u32::from(screen.height_in_pixels))
                        .stack_mode(StackMode::BELOW),
                )
                .map_err(|e| e.to_string())?;
            self.conn
                .map_window(self.catcher)
                .map_err(|e| e.to_string())?;
        }

        self.conn
            .map_window(self.panel)
            .map_err(|e| e.to_string())?;
        self.conn
            .configure_window(
                self.panel,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )
            .map_err(|e| e.to_string())?;

        // Drain queued events from the activating click (hits catcher otherwise).
        while let Ok(Some(_)) = self.conn.poll_for_event() {}

        if self.config.popup.dismiss_on_escape {
            let _ = self.grab_escape_key();
        }
        self.conn.flush().map_err(|e| e.to_string())?;
        self.visible = true;
        self.shown_at = Some(Instant::now());
        Ok(())
    }

    fn hide(&mut self) -> Result<(), String> {
        self.ungrab_escape_key();
        let _ = self.conn.unmap_window(self.catcher);
        self.conn
            .unmap_window(self.panel)
            .map_err(|e| e.to_string())?;
        self.conn.flush().map_err(|e| e.to_string())?;
        self.visible = false;
        self.shown_at = None;
        Ok(())
    }

    fn reload(&mut self, cfg: &Config) -> Result<(), String> {
        self.config = cfg.clone();
        let (br, bg, bb, _) =
            parse_color(&cfg.theme.background).unwrap_or((0x2e, 0x34, 0x40, 255));
        let (rr, rg, rb, _) =
            parse_color(&cfg.theme.border).unwrap_or((0x4c, 0x56, 0x6a, 255));
        self.bg_pixel = pack_rgb(br, bg, bb);
        self.border_pixel = pack_rgb(rr, rg, rb);
        self.conn
            .change_window_attributes(
                self.panel,
                &ChangeWindowAttributesAux::new()
                    .background_pixel(self.bg_pixel)
                    .border_pixel(self.border_pixel),
            )
            .map_err(|e| e.to_string())?;
        self.relayout()?;
        Ok(())
    }

    fn counts(&self) -> TrayCounts {
        TrayCounts {
            icon_count: self.icons.len() as u32,
            attention_count: self.icons.iter().filter(|i| i.attention).count() as u32,
            notification_sum: 0,
        }
    }

    fn visible(&self) -> bool {
        self.visible
    }

    fn icons(&self) -> Vec<IconInfo> {
        self.icons.iter().map(Icon::info).collect()
    }

    fn drain_events(&mut self) -> Vec<TrayEvent> {
        std::mem::take(&mut self.pending_events)
    }

    fn poll(&mut self) -> Result<bool, String> {
        let mut changed = false;
        loop {
            let event = match self.conn.poll_for_event() {
                Ok(Some(e)) => e,
                Ok(None) => break,
                // Transient X errors (e.g. GetProperty on a just-destroyed icon) — keep going.
                Err(e) => {
                    eprintln!("i3tray: x11 poll: {e}");
                    break;
                }
            };
            if let Event::ButtonPress(ev) = &event {
                let on_catcher = ev.event == self.catcher || ev.child == self.catcher;
                if self.visible && on_catcher {
                    if self.in_dismiss_grace() {
                        continue;
                    }
                    self.hide()?;
                    return Ok(true);
                }
            }
            if self.handle_event(event)? {
                changed = true;
            }
        }
        // Opportunistic ghost cleanup (destroyed icons we missed).
        if self.prune_dead_icons() {
            let _ = self.relayout();
            changed = true;
        }
        Ok(changed)
    }

    fn shutdown(&mut self) -> Result<(), String> {
        let _ = self.hide();
        // Release selection
        self.conn
            .set_selection_owner(x11rb::NONE, self.atoms.net_system_tray_s, x11rb::CURRENT_TIME)
            .map_err(|e| e.to_string())?;
        for icon in self.icons.iter().map(|i| i.window).collect::<Vec<_>>() {
            let _ = self.conn.reparent_window(icon, self.root, 0, 0);
        }
        self.icons.clear();
        let _ = self.conn.destroy_window(self.catcher);
        self.conn
            .destroy_window(self.panel)
            .map_err(|e| e.to_string())?;
        self.conn.flush().map_err(|e| e.to_string())?;
        Ok(())
    }
}
