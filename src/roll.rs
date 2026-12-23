//! Rolling up: a fence shrunk to its title. It opens while it is pointed at
//! (or clicked) and closes after the pointer leaves. Dropped flush on the top
//! or bottom edge of the screen it rolls up there; from the bottom it opens
//! upwards.
use super::*;
use std::cell::Cell;

pub const TIMER: usize = 8;
/// Height of a rolled-up fence.
pub const BAR: i32 = 48;
/// Values of Extra::dock. `UP` is not on an edge, but so low that it opens
/// upwards.
pub const TOP: u8 = 1;
pub const BOTTOM: u8 = 2;
pub const UP: u8 = 3;

thread_local! {
    /// The rolled-up fence that is open for now.
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Shown as just its title right now.
pub fn rolled(h: HWND, g: &Group) -> bool {
    g.collapsed && (h.is_null() || OPEN.get() != h)
}
pub fn opened() -> HWND {
    OPEN.get()
}
/// Forget a window that is going away.
pub fn forget(h: HWND) {
    if OPEN.get() == h {
        OPEN.set(null_mut())
    }
}

/// Where the window goes for saved `bounds`, rolled up or not.
fn frame_of(bounds: [i32; 4], dock: u8, rolled: bool) -> [i32; 4] {
    let [x, y, width, height] = bounds;
    if !rolled {
        return bounds;
    }
    let y = if matches!(dock, BOTTOM | UP) {
        y + height - BAR
    } else {
        y
    };
    [x, y, width, BAR]
}
pub fn frame(h: HWND, g: &Group) -> [i32; 4] {
    frame_of(g.bounds, g.extra.dock, rolled(h, g))
}

/// Bring the window to its frame, in small steps when animations are on.
unsafe fn settle(h: HWND) {
    let Some(p) = get(h) else { return };
    let to = frame(h, &p.g);
    let shut = rolled(h, &p.g);
    if !shut && p.g.extra.widget == 0 && !p.shown.is_empty() {
        ShowWindow(p.list, SW_SHOWNA);
    }
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    let from = [r.left, r.top, r.right - r.left, r.bottom - r.top];
    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
    if !cfg!(test) && from != to && work::BOOK.with_borrow(|b| b.motion) {
        for i in 1..9 {
            let t = 1. - (1. - i as f32 / 9.).powi(3);
            let at = |k: usize| from[k] + ((to[k] - from[k]) as f32 * t) as i32;
            SetWindowPos(h, null_mut(), at(0), at(1), at(2), at(3), flags);
            UpdateWindow(h);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    SetWindowPos(h, null_mut(), to[0], to[1], to[2], to[3], flags);
    if shut {
        ShowWindow(p.list, SW_HIDE);
    } else if !tools::native(h) {
        // The list's picture background needs the new size.
        style::update(&p);
    }
    InvalidateRect(h, null(), 1);
}

/// Open a rolled-up fence until the pointer leaves it.
pub unsafe fn open(h: HWND) {
    let old = OPEN.get();
    if old == h {
        return;
    }
    if !old.is_null() {
        close(old);
    }
    let Some(p) = get(h) else { return };
    if !p.g.collapsed {
        return;
    }
    OPEN.set(h);
    // In front of the other fences, but not of anything else.
    let front = PANELS.with_borrow(|v| v.iter().map(|p| p.hw).collect::<Vec<_>>());
    let mut next = h;
    let mut top = h;
    while !next.is_null() {
        if front.contains(&next) {
            top = next;
        }
        next = GetWindow(next, GW_HWNDPREV);
    }
    if top != h {
        let above = GetWindow(top, GW_HWNDPREV);
        let above = if above.is_null() { HWND_TOP } else { above };
        SetWindowPos(
            h,
            above,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    if browse::shown(h, &p.g) != *p.shown {
        refresh(h);
    }
    settle(h);
}

unsafe fn close(h: HWND) {
    if OPEN.get() == h {
        OPEN.set(null_mut());
        settle(h);
    }
}

/// Roll up for good, or back down (double-click, menu).
pub unsafe fn toggle(h: HWND) {
    let Some(p) = get(h) else { return };
    if !p.g.collapsed && !options::get().roll {
        return;
    }
    change(h, |g| {
        g.collapsed = !g.collapsed;
        if !g.collapsed && g.extra.dock == UP {
            g.extra.dock = 0;
        }
    });
    OPEN.set(null_mut());
    // `p` is from before: it was rolled up, so its list may be old.
    if p.g.collapsed && browse::shown(h, &p.g) != *p.shown {
        refresh(h);
    }
    settle(h);
}

/// The pointer came over the fence or left it.
pub unsafe fn hover(h: HWND) {
    let Some(p) = get(h) else { return };
    if !p.g.collapsed {
        return;
    }
    if !fade::hot(h) {
        if OPEN.get() == h {
            SetTimer(h, TIMER, 250, None);
        } else {
            KillTimer(h, TIMER);
        }
        return;
    }
    // Something dragged over a title opens it whatever the setting.
    let carrying = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
    let wait = match options::get().open {
        _ if carrying => 400,
        0 => 300,
        1 => 10,
        _ => return,
    };
    SetTimer(h, TIMER, wait, None);
}

pub unsafe fn timer(h: HWND) {
    KillTimer(h, TIMER);
    let Some(p) = get(h) else { return };
    if !GetCapture().is_null() && !actions::dragging() {
        // A fence is being moved or resized; look again when that is over.
        SetTimer(h, TIMER, 250, None);
    } else if fade::hot(h) {
        // Not through a window that covers the fence.
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        if GetAncestor(WindowFromPoint(at), GA_ROOT) == h {
            open(h)
        }
    } else if OPEN.get() == h && IsWindowVisible(p.edit) == 0 {
        close(h)
    }
}

/// What dropping a fence does: (rolled up, dock, top of its full size).
/// `at` and `old` say whether it touches the top and bottom edge now and did
/// before the move. `top`/`bottom` are the window's, `full` its open height.
#[allow(clippy::too_many_arguments)]
fn drop(
    g: (bool, u8),
    shut: bool,
    on: bool,
    at: [bool; 2],
    old: [bool; 2],
    span: [i32; 2],
    full: i32,
    floor: i32,
) -> (bool, u8, i32) {
    let (mut collapsed, mut dock) = g;
    if on && at != [true, true] {
        if at[0] {
            if !old[0] {
                (collapsed, dock) = (true, TOP);
            }
        } else if at[1] {
            if !old[1] {
                (collapsed, dock) = (true, BOTTOM);
            }
        } else if matches!(dock, TOP | BOTTOM) {
            // Pulled off its edge: a normal fence again.
            return (false, 0, span[0]);
        }
    }
    let [top, bottom] = span;
    match dock {
        TOP => (collapsed, dock, top),
        BOTTOM => (collapsed, dock, bottom - full),
        _ if collapsed && shut && top + full > floor => (collapsed, UP, bottom - full),
        _ => (collapsed, 0, top),
    }
}

/// A move or resize of `h` ended.
pub unsafe fn dropped(h: HWND, sized: bool) {
    let Some(p) = get(h) else { return };
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
    let area = info.rcWork;
    let shut = rolled(h, &p.g);
    let full = if shut {
        p.g.bounds[3]
    } else {
        r.bottom - r.top
    };
    let state = (p.g.collapsed, p.g.extra.dock);
    let (collapsed, dock, y) = if sized {
        (state.0, state.1, r.top)
    } else {
        let before = frame(h, &p.g);
        let o = options::get();
        drop(
            state,
            shut,
            o.roll && o.dock,
            [r.top <= area.top, r.bottom >= area.bottom],
            [before[1] <= area.top, before[1] + before[3] >= area.bottom],
            [r.top, r.bottom],
            full,
            area.bottom,
        )
    };
    let bounds = work::monitor_bounds([r.left, y, r.right - r.left, full]);
    if collapsed != state.0 {
        OPEN.set(null_mut());
    }
    change(h, |g| {
        g.collapsed = collapsed;
        g.extra.dock = dock;
        g.bounds = bounds;
    });
    settle(h);
    if let Some(p) = get(h) {
        style::update(&p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_up_from_the_bottom() {
        let b = [10, 500, 300, 300];
        assert_eq!(frame_of(b, 0, true), [10, 500, 300, BAR]);
        assert_eq!(frame_of(b, BOTTOM, true), [10, 752, 300, BAR]);
        assert_eq!(frame_of(b, BOTTOM, false), b);
    }
    #[test]
    fn docking() {
        let (no, top, bottom) = ([false; 2], [true, false], [false, true]);
        // Dropped on an edge: rolls up there.
        let open = (false, 0);
        assert_eq!(
            drop(open, false, true, top, no, [0, 300], 300, 800),
            (true, TOP, 0)
        );
        assert_eq!(
            drop(open, false, true, bottom, no, [500, 800], 300, 800),
            (true, BOTTOM, 500)
        );
        // Switched off: stays as it is.
        assert_eq!(
            drop(open, false, false, top, no, [0, 300], 300, 800),
            (false, 0, 0)
        );
        // Opened for good on its edge, then moved along it: stays open.
        assert_eq!(
            drop((false, TOP), false, true, top, top, [0, 300], 300, 800),
            (false, TOP, 0)
        );
        // Pulled away: opens again.
        assert_eq!(
            drop((true, TOP), true, true, no, top, [200, 248], 300, 800),
            (false, 0, 200)
        );
        // Rolled up by hand and dropped low: opens upwards.
        assert_eq!(
            drop((true, 0), true, true, no, no, [700, 748], 300, 800),
            (true, UP, 448)
        );
        assert_eq!(
            drop((true, UP), true, true, no, no, [100, 148], 300, 800),
            (true, 0, 100)
        );
    }
}
