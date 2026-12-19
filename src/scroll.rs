//! A thin pill in place of the icon list's scrollbar. The list's region cuts
//! the system scrollbar off; the group paints the pill in the strip it
//! leaves, and handles dragging and clicks there.
use super::*;
use std::cell::Cell;

thread_local! {
    /// The group being dragged and where on the pill it was grabbed.
    static DRAG: Cell<(HWND, i32)> = const { Cell::new((null_mut(), 0)) };
}

/// Posted to a fence when its list's frame changed, so the clip can follow.
pub const CLIP: u32 = WM_APP + 4;

/// The list decides on its scrollbar only when it lays itself out, after the
/// fence has filled it. Its frame changes then, so redo the clip from there.
pub unsafe fn watch(list: HWND) {
    unsafe extern "system" fn proc(
        h: HWND,
        msg: u32,
        a: WPARAM,
        b: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        // The wheel also reaches a fence without the focus, whose own idea of
        // the keys is out of date; hence the async state.
        if msg == WM_MOUSEWHEEL && GetAsyncKeyState(VK_CONTROL as i32) < 0 {
            let up = (a >> 16) as i16 > 0;
            PostMessageW(GetParent(h), list::ZOOM, up as usize, 0);
            return 0;
        }
        if msg == WM_KEYDOWN && a == VK_BACK as usize {
            PostMessageW(GetParent(h), list::BACK, 0, 0);
            return 0;
        }
        let result = DefSubclassProc(h, msg, a, b);
        if msg == WM_NCCALCSIZE || msg == WM_STYLECHANGED {
            PostMessageW(GetParent(h), CLIP, 0, 0);
        }
        result
    }
    SetWindowSubclass(list, Some(proc), 1, 0);
}

struct Bar {
    /// The strip, in the group's client coordinates.
    track: RECT,
    /// The pill inside it.
    thumb: RECT,
    info: SCROLLINFO,
}

unsafe fn bar(p: &Panel) -> Option<Bar> {
    if GetWindowLongPtrW(p.list, GWL_STYLE) as u32 & WS_VSCROLL == 0 || IsWindowVisible(p.list) == 0
    {
        return None;
    }
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as _,
        fMask: SIF_ALL,
        ..Default::default()
    };
    GetScrollInfo(p.list, SB_VERT as _, &mut info);
    let range = (info.nMax - info.nMin + 1).max(1);
    if info.nPage as i32 >= range {
        return None;
    }
    let mut window = RECT::default();
    let mut client = RECT::default();
    GetWindowRect(p.list, &mut window);
    GetClientRect(p.list, &mut client);
    let mut origin = POINT {
        x: window.left,
        y: window.top,
    };
    ScreenToClient(p.hw, &mut origin);
    let pad = fluent::scale(4);
    let track = RECT {
        left: origin.x + client.right,
        top: origin.y + pad,
        right: origin.x + window.right - window.left,
        bottom: origin.y + window.bottom - window.top - pad,
    };
    let length = track.bottom - track.top;
    let size = (length * info.nPage as i32 / range)
        .max(fluent::scale(28))
        .min(length);
    let travel = (range - info.nPage as i32).max(1);
    let top = track.top + (length - size) * (info.nPos - info.nMin) / travel;
    let width = fluent::scale(4);
    let centre = (track.left + track.right) / 2 + fluent::scale(2);
    let thumb = RECT {
        left: centre - width / 2,
        top,
        right: centre - width / 2 + width,
        bottom: top + size,
    };
    Some(Bar { track, thumb, info })
}

/// Cut the system scrollbar off the list, or give its room back.
pub unsafe fn clip(p: &Panel) {
    let mut window = RECT::default();
    let mut client = RECT::default();
    GetWindowRect(p.list, &mut window);
    GetClientRect(p.list, &mut client);
    let height = window.bottom - window.top;
    // The list view leaves its first column unpainted by the background
    // image, so that column is cut off as well.
    let right = if GetWindowLongPtrW(p.list, GWL_STYLE) as u32 & WS_VSCROLL != 0 {
        client.right
    } else {
        window.right - window.left
    };
    // A narrow group can get a sideways scrollbar too; it goes the same way.
    let bottom = if GetWindowLongPtrW(p.list, GWL_STYLE) as u32 & WS_HSCROLL != 0 {
        client.bottom
    } else {
        height
    };
    let mut current = RECT::default();
    if GetWindowRgnBox(p.list, &mut current) != 0
        && current.left == 1
        && current.right == right
        && current.bottom == bottom
    {
        return;
    }
    SetWindowRgn(p.list, CreateRectRgn(1, 0, right, bottom), 1);
    invalidate(p);
}

/// Repaint the strip, after the list scrolled or changed.
pub unsafe fn invalidate(p: &Panel) {
    let mut window = RECT::default();
    GetWindowRect(p.list, &mut window);
    let mut strip = RECT {
        left: window.right - fluent::scale(24),
        top: window.top,
        right: window.right,
        bottom: window.bottom,
    };
    MapWindowPoints(null_mut(), p.hw, &mut strip as *mut _ as *mut POINT, 2);
    InvalidateRect(p.hw, &strip, 0);
}

/// Paint the pill, from the group's own painting.
pub unsafe fn paint(p: &Panel, dc: HDC) {
    let Some(b) = bar(p) else { return };
    let light = tools::light(&p.g);
    let strong = DRAG.get().0 == p.hw || crate::fade::hot(p.hw);
    let alpha = if strong { 150 } else { 70 };
    let color = if light { 0 } else { 0xffffff };
    let radius = (b.thumb.right - b.thumb.left) / 2;
    fluent::round_rect(dc, b.thumb, radius, Some(fluent::argb(alpha, color)), None);
}

/// A press in the strip: grab the pill, or page towards the press.
pub unsafe fn press(p: &Panel, x: i32, y: i32) -> bool {
    let Some(b) = bar(p) else { return false };
    if x < b.track.left || x >= b.track.right || y < b.track.top - 4 || y >= b.track.bottom + 4 {
        return false;
    }
    if y >= b.thumb.top && y < b.thumb.bottom {
        DRAG.set((p.hw, y - b.thumb.top));
        SetCapture(p.hw);
        invalidate(p);
    } else {
        let page = if y < b.thumb.top {
            SB_PAGEUP
        } else {
            SB_PAGEDOWN
        };
        SendMessageW(p.list, WM_VSCROLL, page as usize, 0);
        invalidate(p);
    }
    true
}

pub fn dragging(h: HWND) -> bool {
    DRAG.get().0 == h
}

/// Follow the pointer while the pill is held.
pub unsafe fn drag(p: &Panel, y: i32) {
    let Some(b) = bar(p) else { return };
    let size = b.thumb.bottom - b.thumb.top;
    let length = b.track.bottom - b.track.top - size;
    if length <= 0 {
        return;
    }
    let top = (y - DRAG.get().1 - b.track.top).clamp(0, length);
    let range = b.info.nMax - b.info.nMin + 1 - b.info.nPage as i32;
    let goal = b.info.nMin + range * top / length;
    let mut dy = goal - b.info.nPos;
    // The details view counts its range in rows but scrolls in pixels.
    if p.g.extra.view != 0 {
        dy *= list::row(p);
    }
    if dy != 0 {
        SendMessageW(p.list, LVM_SCROLL, 0, dy as isize);
        invalidate(p);
    }
}

pub unsafe fn end(p: &Panel) {
    if DRAG.get().0 == p.hw {
        DRAG.set((null_mut(), 0));
        ReleaseCapture();
        invalidate(p);
    }
}
