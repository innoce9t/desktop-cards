//! The workspace chip: a small glass pill at the top of the desktop that names
//! the shown workspace and opens the workspace menu. Also the label that shows
//! for a moment after a switch.
use super::*;
use actions::{entry, line, submenu};
use std::cell::Cell;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use work::BOOK;

thread_local! {
    static CHIP: Cell<HWND> = const { Cell::new(null_mut()) };
    static TOAST: Cell<HWND> = const { Cell::new(null_mut()) };
    static HOVER: Cell<bool> = const { Cell::new(false) };
    static ALPHA: Cell<u8> = const { Cell::new(0) };
}

const CHEVRON_DOWN: &str = "\u{E70D}";
const SWITCH: usize = 1000;
const NEW: usize = 1100;
const RENAME: usize = 1101;
const DELETE: usize = 1102;
const HIDE: usize = 1103;
const SAVE: usize = 1104;
const RESTORE: usize = 1110;
const APP: usize = 1200;

pub fn window() -> HWND {
    CHIP.get()
}

unsafe fn class(name: &str, proc: WNDPROC, cursor: windows_sys::core::PCWSTR) {
    let name = w(name);
    let wc = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: GetModuleHandleW(null()),
        hCursor: LoadCursorW(null_mut(), cursor),
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
}

pub unsafe fn init() {
    class("MyFencesChip", Some(chip_proc), IDC_HAND);
    class("MyFencesToast", Some(toast_proc), IDC_ARROW);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        w("MyFencesChip").as_ptr(),
        w("Workspace").as_ptr(),
        WS_POPUP,
        0,
        0,
        10,
        10,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        return;
    }
    // The chip wears the same glass as the first group, always dark.
    let mut look = work::groups()
        .first()
        .cloned()
        .unwrap_or_else(|| Group::new(0));
    look.extra.theme = 0;
    tools::accent(h, &look, true);
    for (attribute, value) in [(33u32, 2u32), (34, 0xFFFF_FFFE)] {
        DwmSetWindowAttribute(h, attribute, &value as *const _ as _, 4);
    }
    CHIP.set(h);
    update();
}

fn label() -> String {
    work::name(work::active())
}

/// Fit the chip to the workspace name, centred at the top of the primary
/// screen, and show it unless it is turned off or the groups are hidden.
pub unsafe fn update() {
    let h = CHIP.get();
    if h.is_null() {
        return;
    }
    let show = BOOK.with_borrow(|b| b.chip) && !hiding::gone();
    let dc = GetDC(h);
    let font = fluent::font(13, 600, fluent::system_font());
    let old = SelectObject(dc, font);
    let text = fluent::width(dc, &label());
    SelectObject(dc, old);
    DeleteObject(font);
    ReleaseDC(h, dc);
    let width = text + fluent::scale(48);
    let height = fluent::scale(32);
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    SetWindowPos(
        h,
        null_mut(),
        (area.left + area.right - width) / 2,
        area.top + fluent::scale(10),
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
    );
    InvalidateRect(h, null(), 0);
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
    let ink = fluent::ink(false);
    if HOVER.get() {
        fluent::round_rect(dc, r, 8, Some(ink.hover), None);
    }
    fluent::round_rect(dc, r, 8, None, Some(ink.line));
    SetBkMode(dc, TRANSPARENT as _);
    let pad = fluent::scale(14);
    let font = fluent::font(13, 600, fluent::system_font());
    let icons = fluent::font(10, 400, fluent::icon_font());
    let old = SelectObject(dc, font);
    let text = RECT {
        left: pad,
        right: r.right - fluent::scale(28),
        ..r
    };
    fluent::text(dc, &label(), ink.text, text, DT_LEFT);
    SelectObject(dc, icons);
    let chevron = RECT {
        left: r.right - fluent::scale(28),
        right: r.right - fluent::scale(10),
        ..r
    };
    fluent::text(dc, CHEVRON_DOWN, ink.secondary, chevron, DT_CENTER);
    SelectObject(dc, old);
    DeleteObject(font);
    DeleteObject(icons);
    BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    DeleteObject(buffer);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

/// The workspace menu, below the chip.
unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let current = work::active();
    for i in 0..work::count() {
        let n = work::group_count(i);
        let groups = if n == 1 {
            "1 card".to_string()
        } else {
            format!("{n} cards")
        };
        entry(
            m,
            SWITCH + i,
            &format!("{}\t{groups}", work::name(i)),
            i == current,
        );
    }
    line(m);
    entry(m, NEW, "New workspace...", false);
    let name = work::name(current);
    entry(
        m,
        RENAME,
        &format!("Rename \u{201C}{name}\u{201D}..."),
        false,
    );
    if work::count() > 1 {
        entry(m, DELETE, &format!("Delete \u{201C}{name}\u{201D}"), false);
    }
    line(m);
    let apps = hub::running_apps();
    let open = submenu(m, &format!("Open \u{201C}{name}\u{201D} when..."));
    if apps.is_empty() {
        AppendMenuW(open, MF_GRAYED, 0, w("No apps with windows").as_ptr());
    }
    for (i, app) in apps.iter().enumerate().take(60) {
        let linked = work::linked(app) == Some(current);
        entry(open, APP + i, &format!("{app} is in front"), linked);
    }
    let saved = submenu(m, "Saved layouts");
    entry(saved, SAVE, "Save current layout", false);
    let layouts = work::layouts();
    if !layouts.is_empty() {
        line(saved);
    }
    for (i, (when, n)) in layouts.iter().enumerate() {
        entry(saved, RESTORE + i, &format!("{when}\t{n} cards"), false);
    }
    line(m);
    entry(m, HIDE, "Hide this chip", false);
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    SetForegroundWindow(h);
    let id = popup::track(
        m,
        h,
        POINT {
            x: r.left,
            y: r.bottom + fluent::scale(4),
        },
    ) as usize;
    DestroyMenu(m);
    match id {
        0 => {}
        NEW => {
            let suggestion = format!("Workspace {}", work::count() + 1);
            if let Some(name) = hub::ask("New workspace", "Name", &suggestion) {
                work::new_space(&name)
            }
        }
        RENAME => {
            if let Some(name) = hub::ask("Rename workspace", "Name", &name) {
                work::rename_space(current, &name)
            }
        }
        DELETE => {
            let question = format!(
                "Delete the workspace \u{201C}{name}\u{201D} and its cards?\n\nYour files stay where they are."
            );
            if hub::confirm("Delete workspace", &question, "Delete") {
                work::delete_space(current)
            }
        }
        HIDE => {
            BOOK.with_borrow_mut(|b| b.chip = false);
            work::flush();
            update();
        }
        SAVE => work::snapshot(),
        _ if id >= APP && id < APP + apps.len() => work::toggle_app(current, &apps[id - APP]),
        _ if id >= RESTORE && id < RESTORE + layouts.len() => work::restore(id - RESTORE),
        _ if id >= SWITCH && id < SWITCH + work::count() => work::switch(id - SWITCH),
        _ => {}
    }
}

unsafe extern "system" fn chip_proc(h: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match msg {
        WM_ENDSESSION if a != 0 => ending(b),
        WM_PAINT => paint(h),
        WM_MOUSEMOVE if !HOVER.get() => {
            HOVER.set(true);
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            InvalidateRect(h, null(), 0);
        }
        WM_MOUSELEAVE => {
            HOVER.set(false);
            InvalidateRect(h, null(), 0);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => menu(h),
        WM_MEASUREITEM if a == 0 => return popup::measure(b),
        WM_DRAWITEM if a == 0 => return popup::draw(b),
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}

/// Show `name` in the middle of the screen for a moment.
pub unsafe fn toast(name: &str) {
    let mut h = TOAST.get();
    if h.is_null() {
        h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            w("MyFencesToast").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if h.is_null() {
            return;
        }
        let round = 2u32;
        DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
        TOAST.set(h);
    }
    SetWindowTextW(h, w(name).as_ptr());
    let dc = GetDC(h);
    let font = fluent::font(20, 600, fluent::system_font());
    let old = SelectObject(dc, font);
    let text = fluent::width(dc, name);
    SelectObject(dc, old);
    DeleteObject(font);
    ReleaseDC(h, dc);
    let width = (text + fluent::scale(64)).max(fluent::scale(200));
    let height = fluent::scale(76);
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    ALPHA.set(240);
    SetLayeredWindowAttributes(h, 0, 240, LWA_ALPHA);
    SetWindowPos(
        h,
        HWND_TOPMOST,
        (area.left + area.right - width) / 2,
        (area.top + area.bottom - height) / 2,
        width,
        height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(h, null(), 1);
    KillTimer(h, 2);
    SetTimer(h, 1, 700, None);
}

unsafe extern "system" fn toast_proc(h: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let brush = CreateSolidBrush(0x202020);
            FillRect(dc, &r, brush);
            DeleteObject(brush);
            SetBkMode(dc, TRANSPARENT as _);
            let ink = fluent::ink(false);
            let small = fluent::font(12, 400, fluent::system_font());
            let big = fluent::font(20, 600, fluent::system_font());
            let old = SelectObject(dc, small);
            let top = RECT {
                bottom: r.top + fluent::scale(30),
                top: r.top + fluent::scale(8),
                ..r
            };
            fluent::text(dc, "Workspace", ink.secondary, top, DT_CENTER);
            SelectObject(dc, big);
            let name = RECT {
                top: r.top + fluent::scale(26),
                bottom: r.bottom - fluent::scale(8),
                ..r
            };
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 128);
            fluent::text(
                dc,
                &String::from_utf16_lossy(&buf[..n as usize]),
                ink.text,
                name,
                DT_CENTER,
            );
            SelectObject(dc, old);
            DeleteObject(small);
            DeleteObject(big);
            EndPaint(h, &ps);
        }
        WM_TIMER if a == 1 => {
            KillTimer(h, 1);
            SetTimer(h, 2, 16, None);
        }
        WM_TIMER if a == 2 => {
            let next = ALPHA.get().saturating_sub(24);
            ALPHA.set(next);
            if next == 0 {
                KillTimer(h, 2);
                ShowWindow(h, SW_HIDE);
            } else {
                SetLayeredWindowAttributes(h, 0, next, LWA_ALPHA);
            }
        }
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}

/// Windows closes a packaged app through this window: it has to end the message loop.
#[test]
fn closes_for_an_update() {
    unsafe {
        let mut msg = MSG::default();
        let mut told = |a, why: u32| {
            chip_proc(null_mut(), WM_ENDSESSION, a, why as isize);
            PeekMessageW(&mut msg, null_mut(), WM_QUIT, WM_QUIT, PM_REMOVE) != 0
        };
        assert!(!told(0, ENDSESSION_CLOSEAPP), "the close was called off");
        assert!(!told(1, 0), "signing out");
        assert!(told(1, ENDSESSION_CLOSEAPP));
    }
}
