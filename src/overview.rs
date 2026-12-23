//! Ctrl+Alt+Up: every workspace side by side on a glass strip, each card a
//! small map of where its groups sit on the screen. Pick one with the arrow
//! keys or the mouse; Enter or a click switches, Esc or a click away closes.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    /// The highlighted card; `count()` is the "New workspace" card.
    static PICK: Cell<usize> = const { Cell::new(0) };
}

// Sizes in 96-dpi units.
const CARD_W: i32 = 236;
const CARD_H: i32 = 176;
const GAP: i32 = 12;
const PAD: i32 = 16;
const TITLE: i32 = 40;
/// Selection outline, like Windows' Alt+Tab.
const ACCENT: u32 = 0xff8ec8f0;

fn cards() -> usize {
    work::count() + 1
}

/// Card width after shrinking to fit many workspaces on the screen.
unsafe fn card_width(area: &RECT) -> i32 {
    let n = cards() as i32;
    let room = area.right - area.left - fluent::scale(80) - fluent::scale(2 * PAD);
    let wanted = fluent::scale(CARD_W);
    ((room - (n - 1) * fluent::scale(GAP)) / n).clamp(fluent::scale(120), wanted)
}

unsafe fn card(i: usize, width: i32) -> RECT {
    let left = fluent::scale(PAD) + i as i32 * (width + fluent::scale(GAP));
    RECT {
        left,
        top: fluent::scale(PAD),
        right: left + width,
        bottom: fluent::scale(PAD) + fluent::scale(CARD_H),
    }
}

/// Show the strip, or close it if it is open.
pub unsafe fn toggle() {
    if !WINDOW.get().is_null() {
        return close();
    }
    let class = w("MyFencesOverview");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: GetModuleHandleW(null()),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    let width = card_width(&area);
    let n = cards() as i32;
    let total = 2 * fluent::scale(PAD) + n * width + (n - 1) * fluent::scale(GAP);
    let height = 2 * fluent::scale(PAD) + fluent::scale(CARD_H);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.as_ptr(),
        w("Workspaces").as_ptr(),
        WS_POPUP,
        (area.left + area.right - total) / 2,
        (area.top + area.bottom - height) / 2,
        total,
        height,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        return;
    }
    let mut look = work::groups()
        .first()
        .cloned()
        .unwrap_or_else(|| Group::new(0));
    look.extra.theme = 0;
    look.extra.frost = Some(2);
    look.extra.brightness = Some(20);
    tools::accent(h, &look, true);
    for (attribute, value) in [(33u32, 2u32), (34, 0xFFFF_FFFE)] {
        DwmSetWindowAttribute(h, attribute, &value as *const _ as _, 4);
    }
    WINDOW.set(h);
    PICK.set(work::active());
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(h);
}

unsafe fn close() {
    let h = WINDOW.replace(null_mut());
    if !h.is_null() {
        DestroyWindow(h);
    }
}

unsafe fn choose(i: usize) {
    close();
    if i < work::count() {
        work::switch(i);
    } else {
        let suggestion = format!("Workspace {}", work::count() + 1);
        if let Some(name) = hub::ask("New workspace", "Name", &suggestion) {
            work::new_space(&name)
        }
    }
}

/// The groups a workspace shows: its own, plus those shown everywhere.
fn groups(i: usize) -> Vec<Group> {
    let current = work::groups();
    if i == work::active() {
        return current;
    }
    let mut list = work::BOOK.with_borrow(|b| b.spaces[i].groups.clone());
    list.extend(current.into_iter().filter(|g| g.extra.everywhere));
    list
}

unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let dc = CreateCompatibleDC(screen);
    let buffer = CreateCompatibleBitmap(screen, r.right, r.bottom);
    let previous = SelectObject(dc, buffer);
    // Black shows the glass.
    FillRect(dc, &r, GetStockObject(BLACK_BRUSH) as _);
    SetBkMode(dc, TRANSPARENT as _);
    let ink = fluent::ink(false);
    fluent::round_rect(dc, r, 8, None, Some(ink.line));
    let title = fluent::font(13, 600, fluent::system_font());
    let small = fluent::font(12, 400, fluent::system_font());
    let tiny = fluent::font(10, 400, fluent::system_font());
    let icons = fluent::font(20, 400, fluent::icon_font());
    let old = SelectObject(dc, title);
    // The screen the maps are drawn from.
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(
        MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY),
        &mut monitor,
    );
    let display = monitor.rcMonitor;
    let width = card_width(&monitor.rcWork);
    let active = work::active();
    for i in 0..cards() {
        let c = card(i, width);
        let picked = PICK.get() == i;
        fluent::round_rect(
            dc,
            c,
            8,
            Some(fluent::argb(if picked { 34 } else { 16 }, 0xffffff)),
            Some(if picked { ACCENT } else { ink.line }),
        );
        if picked {
            let inner = RECT {
                left: c.left + 1,
                top: c.top + 1,
                right: c.right - 1,
                bottom: c.bottom - 1,
            };
            fluent::round_rect(dc, inner, 7, None, Some(ACCENT));
        }
        let pad = fluent::scale(12);
        let head = RECT {
            left: c.left + pad,
            top: c.top,
            right: c.right - pad,
            bottom: c.top + fluent::scale(TITLE),
        };
        // The map area below the title.
        let frame = RECT {
            left: c.left + pad,
            top: head.bottom,
            right: c.right - pad,
            bottom: c.bottom - pad,
        };
        if i == work::count() {
            SelectObject(dc, title);
            fluent::text(dc, "New workspace", ink.secondary, head, DT_LEFT);
            fluent::round_rect(dc, frame, 6, Some(fluent::argb(90, 0)), Some(ink.line));
            SelectObject(dc, icons);
            fluent::text(dc, "\u{E710}", ink.secondary, frame, DT_CENTER);
            continue;
        }
        let list = groups(i);
        SelectObject(dc, small);
        let n = list.len();
        let count = format!(
            "{}{n} card{}",
            if i == active { "Current \u{00B7} " } else { "" },
            if n == 1 { "" } else { "s" }
        );
        let count_w = fluent::width(dc, &count);
        fluent::text(dc, &count, ink.tertiary, head, DT_RIGHT);
        SelectObject(dc, title);
        let name = RECT {
            right: head.right - count_w - fluent::scale(8),
            ..head
        };
        fluent::text(
            dc,
            &work::name(i),
            ink.text,
            name,
            DT_LEFT | DT_END_ELLIPSIS,
        );
        // Fit the screen's shape into the frame.
        let (sw, sh) = (
            (display.right - display.left).max(1),
            (display.bottom - display.top).max(1),
        );
        let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
        let (mw, mh) = if fw * sh > fh * sw {
            (fh * sw / sh, fh)
        } else {
            (fw, fw * sh / sw)
        };
        let map = RECT {
            left: frame.left + (fw - mw) / 2,
            top: frame.top + (fh - mh) / 2,
            right: frame.left + (fw - mw) / 2 + mw,
            bottom: frame.top + (fh - mh) / 2 + mh,
        };
        fluent::round_rect(dc, map, 6, Some(fluent::argb(110, 0)), Some(ink.line));
        SelectObject(dc, tiny);
        for g in list.iter().filter(|g| !g.extra.behind) {
            let [x, y, gw, gh] = roll::frame(null_mut(), g);
            let place = |v: i32, origin: i32, size: i32, span: i32, base: i32| {
                base + (v - origin) * span / size
            };
            let left = place(x, display.left, sw, mw, map.left).clamp(map.left, map.right - 3);
            let top = place(y, display.top, sh, mh, map.top).clamp(map.top, map.bottom - 3);
            let right = place(x + gw, display.left, sw, mw, map.left).clamp(left + 3, map.right);
            let bottom = place(y + gh, display.top, sh, mh, map.top).clamp(top + 3, map.bottom);
            let shape = RECT {
                left,
                top,
                right,
                bottom,
            };
            let color = style::glass_color(g);
            let rgb = (color & 0xff) << 16 | (color & 0xff00) | (color >> 16 & 0xff);
            fluent::round_rect(
                dc,
                shape,
                3,
                Some(fluent::argb(235, rgb)),
                Some(fluent::argb(70, 0xffffff)),
            );
            if right - left > fluent::scale(28) && bottom - top > fluent::scale(12) {
                let text = RECT {
                    left: left + 3,
                    top: top + 1,
                    right: right - 2,
                    bottom: top + fluent::scale(13),
                };
                let o = options::get();
                let name = if o.privacy && o.mask_titles {
                    privacy::COVER
                } else {
                    &g.name
                };
                fluent::text(dc, name, ink.secondary, text, DT_LEFT | DT_END_ELLIPSIS);
            }
        }
    }
    SelectObject(dc, old);
    for f in [title, small, tiny, icons] {
        DeleteObject(f);
    }
    BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    DeleteObject(buffer);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

unsafe fn hit(x: i32, y: i32) -> Option<usize> {
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    let width = card_width(&area);
    (0..cards()).find(|&i| PtInRect(&card(i, width), POINT { x, y }) != 0)
}

unsafe fn pick(i: usize) {
    if PICK.get() != i {
        PICK.set(i);
        InvalidateRect(WINDOW.get(), null(), 0);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let (x, y) = ((b & 0xffff) as i16 as i32, (b >> 16 & 0xffff) as i16 as i32);
    match msg {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            if let Some(i) = hit(x, y) {
                pick(i)
            }
        }
        WM_LBUTTONUP => match hit(x, y) {
            Some(i) => choose(i),
            None => close(),
        },
        WM_RBUTTONUP => close(),
        WM_KEYDOWN => {
            let n = cards();
            match a as u16 {
                VK_LEFT => pick((PICK.get() + n - 1) % n),
                VK_RIGHT | VK_TAB => pick((PICK.get() + 1) % n),
                VK_HOME => pick(0),
                VK_END => pick(n - 1),
                VK_RETURN | VK_SPACE | VK_DOWN => choose(PICK.get()),
                VK_ESCAPE | VK_UP => close(),
                key @ 0x31..=0x39 if ((key - 0x31) as usize) < n - 1 => {
                    choose((key - 0x31) as usize)
                }
                _ => {}
            }
        }
        WM_ACTIVATE if a & 0xffff == 0 => {
            // Clicked somewhere else.
            if WINDOW.get() == h {
                WINDOW.set(null_mut());
                DestroyWindow(h);
            }
        }
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}

#[cfg(test)]
pub(super) unsafe fn exercise() {
    toggle();
    assert!(!WINDOW.get().is_null());
    let n = cards();
    SendMessageW(WINDOW.get(), WM_KEYDOWN, VK_RIGHT as usize, 0);
    assert_eq!(PICK.get(), (work::active() + 1) % n);
    SendMessageW(WINDOW.get(), WM_KEYDOWN, VK_ESCAPE as usize, 0);
    assert!(WINDOW.get().is_null());
}
