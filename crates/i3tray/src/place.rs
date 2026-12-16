//! Popup placement: follow the pointer, but never enter the bar clearance zones.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarGeom {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Clearance: bar height + 2× tray border width.
pub fn bar_clearance(bar_height: i32, border_width: i32) -> i32 {
    bar_height.max(0) + 2 * border_width.max(0)
}

/// Vertical band where the tray top-left `y` is allowed.
/// Both top and bottom keep a margin of `bar_height + 2*border`.
pub fn vertical_safe_band(
    mon: Rect,
    outer_h: i32,
    bar_height: i32,
    border_width: i32,
) -> (i32, i32) {
    let clear = bar_clearance(bar_height, border_width);
    let min_y = mon.y + clear;
    let max_y = (mon.y + mon.h - outer_h - clear).max(min_y);
    (min_y, max_y)
}

/// Clamp fully inside `mon`, with top/bottom margins of `bar_height + 2*border`.
pub fn clamp_with_bar_margin(
    x: i32,
    y: i32,
    outer_w: i32,
    outer_h: i32,
    mon: Rect,
    bar_height: i32,
    border_width: i32,
) -> (i32, i32) {
    let max_x = (mon.x + mon.w - outer_w).max(mon.x);
    let (min_y, max_y) = vertical_safe_band(mon, outer_h, bar_height, border_width);
    (x.clamp(mon.x, max_x), y.clamp(min_y, max_y))
}

/// Follow the pointer/anchor, then clamp so the tray cannot sit closer to the
/// top or bottom than `bar_height + 2 * border_width`.
#[allow(clippy::too_many_arguments)]
pub fn place_near_anchor(
    anchor_x: i32,
    anchor_y: i32,
    anchor_w: i32,
    anchor_h: i32,
    outer_w: i32,
    outer_h: i32,
    offset_x: i32,
    offset_y: i32,
    mon: Rect,
    bar: Option<BarGeom>,
    border_width: i32,
) -> (i32, i32) {
    let bar_height = bar.map(|b| b.h).unwrap_or(24);

    // Preferred: horizontally centered on pointer; vertically just below it.
    let x = anchor_x + anchor_w / 2 - outer_w / 2 + offset_x;
    let y = anchor_y + anchor_h + offset_y;

    clamp_with_bar_margin(x, y, outer_w, outer_h, mon, bar_height, border_width)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary() -> Rect {
        Rect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1440,
        }
    }

    #[test]
    fn clearance_formula() {
        assert_eq!(bar_clearance(24, 2), 28);
    }

    #[test]
    fn mouse_near_top_clamped_below_clearance() {
        let mon = primary();
        // Pointer on the bar
        let (_x, y) = place_near_anchor(
            3000,
            10,
            1,
            1,
            200,
            40,
            0,
            0,
            mon,
            Some(BarGeom {
                x: 1920,
                y: 0,
                w: 2560,
                h: 24,
            }),
            2,
        );
        assert!(y >= 28, "y={y} must be >= bar_h+2*border");
    }

    #[test]
    fn mouse_near_bottom_clamped_above_clearance() {
        let mon = primary();
        let outer_h = 40;
        let (_x, y) = place_near_anchor(
            3000,
            1430,
            1,
            1,
            200,
            outer_h,
            0,
            0,
            mon,
            Some(BarGeom {
                x: 1920,
                y: 0,
                w: 2560,
                h: 24,
            }),
            2,
        );
        let max_y = 1440 - outer_h - 28;
        assert!(y <= max_y, "y={y} must be <= {max_y}");
        assert!(y + outer_h <= 1440 - 28);
    }

    #[test]
    fn mid_screen_follows_mouse() {
        let mon = primary();
        let (_x, y) = place_near_anchor(
            3000,
            700,
            1,
            1,
            200,
            40,
            0,
            0,
            mon,
            Some(BarGeom {
                x: 1920,
                y: 0,
                w: 2560,
                h: 24,
            }),
            2,
        );
        assert_eq!(y, 701); // just below pointer, inside safe band
    }
}
