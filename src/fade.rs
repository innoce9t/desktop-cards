//! Active and inactive groups. A group is fully visible while the pointer is
//! over it (or its menu or rename box is open) and fades to its inactive
//! visibility, 0 to 100%, when the pointer leaves.
use super::*;
use std::cell::Cell;

/// Posted to a group when the pointer enters or leaves it.
pub const HOVER: u32 = WM_APP + 3;
pub const TIMER: usize = 7;

thread_local! {
    static HOT: Cell<HWND> = const { Cell::new(null_mut()) };
    static HELD: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Inactive visibility in percent.
pub fn idle(g: &Group) -> u8 {
    g.extra.idle.unwrap_or(100).min(100)
}

/// From the mouse hook, on every move: a rectangle test, and a message only
/// when the group under the pointer changes.
pub unsafe fn moved(p: POINT) {
    let hit = GetAncestor(WindowFromPoint(p), GA_ROOT);
    let found = PANELS
        .with(|v| {
            v.try_borrow().ok().and_then(|v| {
                let over = |h: HWND| {
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r);
                    IsWindowVisible(h) != 0
                        && PtInRect(&r, p) != 0
                        && (hit == h || (current(h) == 0 && hit == actions::desktop_host()))
                };
                // An open rolled-up fence may cover others.
                let open = roll::opened();
                if !open.is_null() && over(open) {
                    return Some(open);
                }
                v.iter().map(|x| x.hw).find(|h| over(*h))
            })
        })
        .unwrap_or(null_mut());
    let old = HOT.replace(found);
    if old != found {
        notify(old);
        notify(found);
    }
}

unsafe fn notify(h: HWND) {
    if !h.is_null() {
        PostMessageW(h, HOVER, 0, 0);
    }
}

/// Keep `h` active while its menu is open; null releases it.
pub unsafe fn hold(h: HWND) {
    let old = HELD.replace(h);
    notify(old);
    notify(h);
}

/// The pointer is over the group, or its menu is open.
pub fn hot(h: HWND) -> bool {
    !h.is_null() && (HOT.get() == h || HELD.get() == h)
}

pub fn held(h: HWND) -> bool {
    HELD.get() == h
}

unsafe fn target(p: &Panel) -> u8 {
    let blend = chameleon::visibility(p);
    let ordinary = if hot(p.hw) || IsWindowVisible(p.edit) != 0 || hiding::peeking() {
        100
    } else {
        let away = hiding::away().unwrap_or(100);
        idle(&p.g).min(away)
    };
    (ordinary.min(blend) as u32 * 255 / 100) as u8
}

unsafe fn current(h: HWND) -> u8 {
    let mut alpha = 255u8;
    let mut flags = 0;
    if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 {
        GetLayeredWindowAttributes(h, null_mut(), &mut alpha, &mut flags);
        if flags & LWA_ALPHA == 0 {
            alpha = 255;
        }
    }
    alpha
}

/// Glass only draws on a window that is not layered, and fading needs a
/// layered one. So a glass group that fades is drawn flat in its glass color,
/// and turns back into glass once it is fully visible again.
unsafe fn apply(p: &Panel, alpha: u8) {
    let h = p.hw;
    let glass = !tools::light(&p.g);
    let flat = !GetPropW(h, w(FLAT).as_ptr()).is_null();
    if glass && alpha == 255 {
        if flat {
            RemovePropW(h, w(FLAT).as_ptr());
            style::update(p);
        }
        return;
    }
    if glass && tools::native(h) {
        tools::accent(h, &p.g, false);
        RemovePropW(h, w("MyFencesMaterial").as_ptr());
        let color = style::over(&p.g, wallpaper::behind(h));
        SetPropW(h, w(FLAT).as_ptr(), (color as usize + 1) as _);
        SendMessageW(p.list, LVM_SETBKCOLOR, 0, color as isize);
        RedrawWindow(
            h,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    let fresh = ex as u32 & WS_EX_LAYERED == 0;
    if fresh {
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
    }
    SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA);
    if fresh {
        // A window that just became layered starts out blank.
        RedrawWindow(
            h,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}

/// Set on a glass group while it is drawn flat for fading: its color plus one.
pub const FLAT: &str = "MyFencesFlat";
/// The color (COLORREF) a fading glass group is drawn in.
pub unsafe fn flat(h: HWND) -> Option<u32> {
    (GetPropW(h, w(FLAT).as_ptr()) as usize)
        .checked_sub(1)
        .map(|c| c as u32)
}

/// Jump straight to the right visibility, after the look was (re)applied.
pub unsafe fn settle(p: &Panel) {
    KillTimer(p.hw, TIMER);
    apply(p, target(p));
}

/// Start fading towards the right visibility.
pub unsafe fn start(h: HWND) {
    if options::get().chameleon
        && let Some(p) = get(h)
    {
        privacy::update(&p);
    }
    SetTimer(h, TIMER, 15, None);
}

/// One frame of the fade: about 120 ms from 0 to 100%.
pub unsafe fn step(p: &Panel) {
    let goal = target(p) as i32;
    let now = current(p.hw) as i32;
    let next = if goal > now {
        (now + 32).min(goal)
    } else {
        (now - 32).max(goal)
    };
    apply(p, next as u8);
    if next == goal {
        KillTimer(p.hw, TIMER);
    }
}
