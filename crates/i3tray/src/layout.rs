use i3tray_config::Layout;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPlan {
    pub window_w: u32,
    pub window_h: u32,
    pub slots: Vec<SlotRect>,
}

/// Compute popup size and icon slot positions for `icon_count` icons.
pub fn layout_slots(layout: &Layout, icon_count: usize) -> LayoutPlan {
    let (slot_w, slot_h) = layout.slot_wh().unwrap_or((layout.icon_size, layout.icon_size));
    let pad = layout.padding;
    let border = 0u32; // theme border applied by window chrome outside

    let max = layout.max_slots().ok().flatten();
    let mut cols = if layout.cols == 0 {
        if layout.rows > 0 && icon_count > 0 {
            icon_count.div_ceil(layout.rows as usize) as u32
        } else {
            icon_count.max(1) as u32
        }
    } else {
        layout.cols
    };
    let mut rows = if layout.rows == 0 {
        if cols > 0 {
            icon_count.div_ceil(cols as usize) as u32
        } else {
            1
        }
    } else {
        layout.rows
    };

    if let Some((max_c, max_r)) = max {
        cols = cols.min(max_c).max(1);
        rows = rows.min(max_r).max(1);
    }
    cols = cols.max(1);
    rows = rows.max(1);

    let n = icon_count.min((cols * rows) as usize);
    let mut slots = Vec::with_capacity(n);
    for i in 0..n {
        let c = (i as u32) % cols;
        let r = (i as u32) / cols;
        let x = (pad + c * (slot_w + pad)) as i32;
        let y = (pad + r * (slot_h + pad)) as i32;
        slots.push(SlotRect {
            x,
            y,
            w: slot_w,
            h: slot_h,
        });
    }

    // Size to occupied slots only (not empty trailing cells when icon_count < cols*rows).
    let used_cols = if n == 0 {
        1
    } else if rows <= 1 {
        n as u32
    } else {
        cols.min(n as u32)
    };
    let used_rows = if n == 0 {
        1
    } else {
        (n as u32).div_ceil(cols).min(rows).max(1)
    };

    let mut window_w = pad + used_cols * (slot_w + pad) + border;
    let mut window_h = pad + used_rows * (slot_h + pad) + border;
    if layout.window_width > 0 {
        window_w = layout.window_width;
    }
    if layout.window_height > 0 {
        window_h = layout.window_height;
    }

    LayoutPlan {
        window_w,
        window_h,
        slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i3tray_config::Layout;

    #[test]
    fn three_icons_one_row() {
        let layout = Layout {
            rows: 1,
            cols: 0,
            icon_size: 24,
            padding: 4,
            ..Default::default()
        };
        let plan = layout_slots(&layout, 3);
        assert_eq!(plan.slots.len(), 3);
        assert_eq!(plan.window_w, 4 + 3 * (24 + 4));
        assert_eq!(plan.window_h, 4 + 24 + 4);
    }

    #[test]
    fn respects_max_geometry() {
        let layout = Layout {
            rows: 1,
            cols: 0,
            max_geometry: Some("2x2".into()),
            ..Default::default()
        };
        let plan = layout_slots(&layout, 5);
        assert!(plan.slots.len() <= 4);
    }
}
