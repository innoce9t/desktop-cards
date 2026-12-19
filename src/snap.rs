//! Snapping while a fence is moved or resized: onto the screen's working area
//! (first at the gap, then flush when pushed further), onto other fences
//! (side by side at the gap, or lined up with their edges), and resizing in
//! whole icon rows and columns.
use super::*;

/// How far, in 96-dpi pixels, an edge is pulled onto a target.
const REACH: i32 = 12;
/// Gap choices offered in the dashboard, in 96-dpi pixels.
pub const GAPS: [u8; 7] = [0, 4, 8, 12, 16, 24, 32];

/// A rectangle as [left, top, right, bottom].
type Rect = [i32; 4];

fn rect(r: &RECT) -> Rect {
    [r.left, r.top, r.right, r.bottom]
}

fn put(r: &mut RECT, v: Rect) {
    [r.left, r.top, r.right, r.bottom] = v;
}

/// The smallest pull among `pulls` within `reach`, if any.
fn nearest(pulls: impl Iterator<Item = i32>, reach: i32) -> Option<i32> {
    pulls.filter(|d| d.abs() <= reach).min_by_key(|d| d.abs())
}

/// Where each edge of `r` may go: per axis, the lines for its low edge and
/// for its high edge. The screen's edge comes twice, at the gap and flush,
/// so a fence first stops at the gap and, pushed on, sits on the edge.
/// Other fences count only where they are level with `r`.
fn lines(r: Rect, area: Rect, others: &[Rect], gap: i32, reach: i32) -> [[Vec<i32>; 2]; 2] {
    let mut out = [[vec![], vec![]], [vec![], vec![]]];
    #[allow(clippy::needless_range_loop)]
    for axis in 0..2 {
        let (lo, hi) = (axis, axis + 2);
        out[axis][0].extend([area[lo], area[lo] + gap]);
        out[axis][1].extend([area[hi], area[hi] - gap]);
        let (c_lo, c_hi) = (1 - axis, 3 - axis);
        for o in others {
            let level = o[c_lo] < r[c_hi] + gap + reach && o[c_hi] > r[c_lo] - gap - reach;
            if !level {
                continue;
            }
            // Beside it, at the gap; or lined up with it.
            out[axis][0].extend([o[hi] + gap, o[lo]]);
            out[axis][1].extend([o[lo] - gap, o[hi]]);
        }
    }
    out
}

/// Snap a fence being moved: the whole rectangle shifts, and stays inside
/// the working area.
fn place(r: Rect, area: Rect, others: &[Rect], gap: i32, reach: i32) -> Rect {
    let lines = lines(r, area, others, gap, reach);
    let mut out = r;
    #[allow(clippy::needless_range_loop)]
    for axis in 0..2 {
        let (lo, hi) = (axis, axis + 2);
        let pulls = lines[axis][0]
            .iter()
            .map(|l| l - r[lo])
            .chain(lines[axis][1].iter().map(|l| l - r[hi]));
        let shift = nearest(pulls, reach).unwrap_or(0);
        let size = r[hi] - r[lo];
        let start = (r[lo] + shift).clamp(area[lo], (area[hi] - size).max(area[lo]));
        out[lo] = start;
        out[hi] = start + size;
    }
    out
}

/// Snap the edges being dragged in a resize; `moving` says which ones
/// (left, top, right, bottom). The other edges stay where they are.
fn stretch(r: Rect, moving: [bool; 4], area: Rect, others: &[Rect], gap: i32, reach: i32) -> Rect {
    let lines = lines(r, area, others, gap, reach);
    let mut out = r;
    for (edge, on) in moving.into_iter().enumerate() {
        if !on {
            continue;
        }
        let (axis, side) = (edge % 2, edge / 2);
        let pull = nearest(lines[axis][side].iter().map(|l| l - r[edge]), reach);
        out[edge] = (r[edge] + pull.unwrap_or(0)).clamp(area[axis], area[axis + 2]);
    }
    out
}

/// Size `length` to whole cells: `fixed` is the room that is not icons.
fn whole(length: i32, fixed: i32, cell: i32) -> i32 {
    let n = ((length - fixed) as f64 / cell as f64).round().max(1.) as i32;
    fixed + n * cell
}

fn scaled(h: HWND, v: i32) -> i32 {
    v * unsafe { GetDpiForWindow(h) } as i32 / 96
}

/// The working area (screen less the taskbar) of the monitor under the pointer.
unsafe fn area() -> Rect {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
    rect(&info.rcWork)
}

/// The other fences on screen.
unsafe fn others(h: HWND) -> Vec<Rect> {
    PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| p.hw != h && IsWindowVisible(p.hw) != 0 && !select::picked(p.hw))
            .map(|p| {
                let mut r = RECT::default();
                GetWindowRect(p.hw, &mut r);
                rect(&r)
            })
            .collect()
    })
}

fn settings() -> (bool, i32, bool) {
    work::BOOK.with_borrow(|b| (b.snap, b.gap as i32, b.steps))
}

/// WM_MOVING: snap the proposed position.
pub unsafe fn moving(h: HWND, r: &mut RECT) {
    let (on, gap, _) = settings();
    let area = area();
    let next = if on {
        place(rect(r), area, &others(h), scaled(h, gap), scaled(h, REACH))
    } else {
        place(rect(r), area, &[], 0, 0)
    };
    put(r, next);
}

/// WM_SIZING: whole icons first, then snapping for the edges being dragged.
pub unsafe fn sizing(p: &Panel, edge: u32, r: &mut RECT) {
    let (on, gap, steps) = settings();
    let moving = [
        matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT),
        matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT),
        matches!(edge, WMSZ_RIGHT | WMSZ_TOPRIGHT | WMSZ_BOTTOMRIGHT),
        matches!(edge, WMSZ_BOTTOM | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT),
    ];
    let mut v = rect(r);
    if steps && p.g.extra.widget == 0 && p.g.extra.view == 0 && !roll::rolled(p.hw, &p.g) {
        let spacing = SendMessageW(p.list, LVM_GETITEMSPACING, 0, 0) as u32;
        let cell = [(spacing & 0xffff) as i32, (spacing >> 16) as i32];
        let bar = GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(p.hw)) as i32;
        // The same room as the smallest size: padding and the scrollbar
        // across, the title and padding down.
        let fixed = [bar + 16, tools::header(&p.g) + 8];
        for axis in 0..2 {
            if cell[axis] <= 0 {
                continue;
            }
            let size = whole(v[axis + 2] - v[axis], fixed[axis], cell[axis]);
            if moving[axis] {
                v[axis] = v[axis + 2] - size;
            } else if moving[axis + 2] {
                v[axis + 2] = v[axis] + size;
            }
        }
    } else if on {
        let reach = scaled(p.hw, REACH);
        v = stretch(v, moving, area(), &others(p.hw), scaled(p.hw, gap), reach);
    }
    put(r, v);
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rect = [0, 0, 1000, 800];

    #[test]
    fn edges_snap_to_the_gap_then_flush() {
        let at = |left| place([left, 300, left + 200, 500], AREA, &[], 16, 12)[0];
        assert_eq!(at(60), 60, "far away: left alone");
        assert_eq!(at(26), 16, "near: stops at the gap");
        assert_eq!(at(10), 16);
        assert_eq!(at(6), 0, "pushed on: flush");
        assert_eq!(at(-40), 0, "never off screen");
        // The right and bottom edges as well.
        assert_eq!(place([790, 300, 990, 500], AREA, &[], 16, 12)[2], 984);
        assert_eq!(place([300, 590, 500, 797], AREA, &[], 16, 12)[3], 800);
    }

    #[test]
    fn fences_line_up_with_each_other() {
        let other = [[400, 100, 600, 300]];
        // Beside it, at the gap.
        assert_eq!(place([610, 120, 800, 280], AREA, &other, 16, 12)[0], 616);
        assert_eq!(place([200, 120, 390, 280], AREA, &other, 16, 12)[2], 384);
        // Below it, lined up on the left.
        let r = place([406, 312, 606, 500], AREA, &other, 16, 12);
        assert_eq!([r[0], r[1]], [400, 316]);
        // Far below, not level: only lines up nothing.
        assert_eq!(place([610, 600, 800, 700], AREA, &other, 16, 12)[0], 610);
    }

    #[test]
    fn resizing_moves_only_the_dragged_edge() {
        let r = stretch(
            [100, 100, 391, 300],
            [false, false, true, false],
            AREA,
            &[[400, 100, 600, 300]],
            16,
            12,
        );
        assert_eq!(r, [100, 100, 384, 300]);
        assert_eq!(whole(250, 33, 75), 258);
        assert_eq!(whole(20, 33, 75), 108, "at least one icon");
    }
}
