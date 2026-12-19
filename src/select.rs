//! Several fences at once: drag a rectangle over them on the desktop, then
//! move one to move them all. A click on the desktop lets go of them.
use super::*;

/// The windows picked, and where each was when a move began.
type Picked = Vec<(HWND, [i32; 4])>;
thread_local! {
    static PICKED: RefCell<Picked> = const { RefCell::new(Vec::new()) };
}

pub fn picked(h: HWND) -> bool {
    PICKED.with_borrow(|v| v.len() > 1 && v.iter().any(|p| p.0 == h))
}
pub fn any() -> bool {
    PICKED.with_borrow(|v| !v.is_empty())
}

unsafe fn rect(h: HWND) -> [i32; 4] {
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    [r.left, r.top, r.right, r.bottom]
}

/// Pick the fences `area` (x, y, width, height) touches.
pub unsafe fn pick(area: [i32; 4]) {
    let [x, y, width, height] = area;
    let found: Picked = PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| IsWindowVisible(p.hw) != 0 && !p.g.extra.locked)
            .map(|p| (p.hw, rect(p.hw)))
            .filter(|(_, r)| r[0] < x + width && r[2] > x && r[1] < y + height && r[3] > y)
            .collect()
    });
    let old = PICKED.replace(if found.len() > 1 { found } else { vec![] });
    PICKED.with_borrow(|v| {
        for (h, _) in old.iter().chain(v) {
            InvalidateRect(*h, null(), 0);
        }
    });
}
pub unsafe fn clear() {
    for (h, _) in PICKED.take() {
        InvalidateRect(h, null(), 0);
    }
}

pub unsafe fn begin() {
    PICKED.with_borrow_mut(|v| v.iter_mut().for_each(|p| p.1 = rect(p.0)));
}
/// `h` is at `now`: move the other picked fences by as much.
pub unsafe fn follow(h: HWND, now: &RECT) {
    if !picked(h) {
        return;
    }
    let all = PICKED.with_borrow(|v| v.clone());
    let start = all.iter().find(|p| p.0 == h).unwrap().1;
    let (dx, dy) = (now.left - start[0], now.top - start[1]);
    for (other, r) in all.iter().filter(|p| p.0 != h) {
        SetWindowPos(
            *other,
            null_mut(),
            r[0] + dx,
            r[1] + dy,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
/// The move is over: save where the other picked fences are, as one step.
pub unsafe fn end(h: HWND) {
    if !picked(h) {
        return;
    }
    let all = PICKED.with_borrow(|v| v.clone());
    PANELS.with_borrow_mut(|v| {
        for p in v.iter_mut() {
            if let Some((_, start)) = all.iter().find(|a| a.0 == p.hw && a.0 != h) {
                let now = rect(p.hw);
                let b = p.g.bounds;
                p.g.bounds = work::monitor_bounds([
                    b[0] + now[0] - start[0],
                    b[1] + now[1] - start[1],
                    b[2],
                    b[3],
                ]);
                if now[1] != start[1] {
                    p.g.extra.dock = match p.g.extra.dock {
                        roll::BOTTOM | roll::UP => roll::UP,
                        _ => 0,
                    };
                }
            }
        }
    });
    for (other, _) in all.iter().filter(|a| a.0 != h) {
        if let Some(p) = get(*other) {
            tools::position(&p);
            style::update(&p);
        }
    }
    begin();
}
