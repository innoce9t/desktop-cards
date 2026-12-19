//! Context menus in the compact rustyfiles style: a #2C2C2C card with a
//! hairline edge and rounded corners, 24-pixel rows, a rounded neutral
//! highlight, ticks at the leading edge and the system font.
use super::*;
use fluent::{CHECK, CHEVRON, argb, scale};
use windows_sys::Win32::{
    Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    },
    System::{LibraryLoader::*, Threading::GetCurrentThreadId},
};

const CARD: u32 = 0x2c2c2c;
const DIVIDER: u32 = 0x3b3b3b;
const EDGE: u32 = 0x3d3d3d;
const DANGER: u32 = 0xa499ff; // #FF99A4
const ROW: i32 = 24;
const SEPARATOR: i32 = 7;
const PAD: i32 = 4;
const LEAD: i32 = 28;

struct Row {
    label: String,
    keys: String,
    sub: bool,
    danger: bool,
    separator: bool,
}

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
    static FONTS: Cell<[HFONT; 2]> = const { Cell::new([null_mut(); 2]) };
}
use std::cell::Cell;

/// Ask Windows for dark menu frames. uxtheme exports this only by number
/// (135 sets the mode, 136 applies it); if either is missing, frames stay light.
pub unsafe fn init() {
    let lib = LoadLibraryExW(
        w("uxtheme.dll").as_ptr(),
        null_mut(),
        LOAD_LIBRARY_SEARCH_SYSTEM32,
    );
    if lib.is_null() {
        return;
    }
    if let Some(set) = GetProcAddress(lib, 135 as *const u8) {
        let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set);
        set(2);
    }
    if let Some(flush) = GetProcAddress(lib, 136 as *const u8) {
        flush();
    }
}

/// Round and edge each menu window as it is created.
unsafe extern "system" fn style_window(code: i32, a: WPARAM, b: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND as i32 {
        let mut class = [0; 8];
        let n = GetClassNameW(a as HWND, class.as_mut_ptr(), 8);
        if String::from_utf16_lossy(&class[..n as usize]) == "#32768" {
            let h = a as HWND;
            let corner = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE as _,
                &corner as *const _ as _,
                4,
            );
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as _, &EDGE as *const _ as _, 4);
        }
    }
    CallNextHookEx(null_mut(), code, a, b)
}

/// Make every item owner-drawn and remember what it shows.
unsafe fn prepare(m: HMENU, brush: HBRUSH) {
    let info = MENUINFO {
        cbSize: size_of::<MENUINFO>() as _,
        fMask: MIM_BACKGROUND,
        hbrBack: brush,
        ..Default::default()
    };
    SetMenuInfo(m, &info);
    for i in 0..GetMenuItemCount(m) {
        let mut text = [0u16; 128];
        let mut item = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as _,
            fMask: MIIM_FTYPE | MIIM_STRING | MIIM_ID | MIIM_SUBMENU,
            dwTypeData: text.as_mut_ptr(),
            cch: 127,
            ..Default::default()
        };
        if GetMenuItemInfoW(m, i as _, 1, &mut item) == 0 {
            continue;
        }
        if !item.hSubMenu.is_null() {
            prepare(item.hSubMenu, brush);
        }
        let full = String::from_utf16_lossy(&text[..item.cch as usize]);
        let (label, keys) = full.split_once('\t').unwrap_or((&full, ""));
        let separator = item.fType & MFT_SEPARATOR != 0;
        let index = ROWS.with_borrow_mut(|rows| {
            rows.push(Row {
                label: label.into(),
                keys: keys.into(),
                sub: !item.hSubMenu.is_null(),
                danger: matches!(item.wID, 4 | 6),
                separator,
            });
            rows.len()
        });
        let owner = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as _,
            fMask: MIIM_FTYPE | MIIM_DATA,
            fType: item.fType | MFT_OWNERDRAW,
            dwItemData: index,
            ..Default::default()
        };
        SetMenuItemInfoW(m, i as _, 1, &owner);
    }
}

pub unsafe fn track(menu: HMENU, owner: HWND, at: POINT) -> i32 {
    let brush = CreateSolidBrush(CARD);
    ROWS.take();
    let face = fluent::system_font();
    FONTS.set([
        fluent::font(12, 400, face),
        fluent::font(10, 400, fluent::icon_font()),
    ]);
    prepare(menu, brush);
    let hook = SetWindowsHookExW(WH_CBT, Some(style_window), null_mut(), GetCurrentThreadId());
    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        at.x,
        at.y,
        0,
        owner,
        null(),
    );
    UnhookWindowsHookEx(hook);
    for f in FONTS.replace([null_mut(); 2]) {
        DeleteObject(f);
    }
    DeleteObject(brush);
    command
}

fn row<T>(data: usize, f: impl FnOnce(&Row) -> T) -> Option<T> {
    ROWS.with_borrow(|rows| rows.get(data.checked_sub(1)?).map(f))
}

pub unsafe fn measure(b: isize) -> isize {
    let item = &mut *(b as *mut MEASUREITEMSTRUCT);
    if item.CtlType != ODT_MENU {
        return 0;
    }
    let Some((separator, label, keys)) = row(item.itemData, |r| {
        (r.separator, r.label.clone(), r.keys.clone())
    }) else {
        return 0;
    };
    if separator {
        item.itemHeight = scale(SEPARATOR) as u32;
        item.itemWidth = 0;
        return 1;
    }
    let screen = GetDC(null_mut());
    let old = SelectObject(screen, FONTS.get()[0]);
    let mut width = scale(LEAD) + fluent::width(screen, &label) + scale(36);
    if !keys.is_empty() {
        width += scale(28) + fluent::width(screen, &keys);
    }
    SelectObject(screen, old);
    ReleaseDC(null_mut(), screen);
    // Windows adds room for its own check mark to owner-drawn items.
    let added = GetSystemMetrics(SM_CXMENUCHECK) - 1;
    item.itemWidth = (width.max(scale(160)) - added).max(1) as u32;
    item.itemHeight = scale(ROW) as u32;
    1
}

pub unsafe fn draw(b: isize) -> isize {
    let item = &*(b as *const DRAWITEMSTRUCT);
    if item.CtlType != ODT_MENU {
        return 0;
    }
    let dc = item.hDC;
    let r = item.rcItem;
    let brush = CreateSolidBrush(CARD);
    FillRect(dc, &r, brush);
    DeleteObject(brush);
    let ink = fluent::ink(false);
    let drawn = row(item.itemData, |row| {
        if row.separator {
            let middle = (r.top + r.bottom) / 2;
            let line = RECT {
                left: r.left + scale(PAD),
                top: middle,
                right: r.right - scale(PAD),
                bottom: middle + 1,
            };
            let brush = CreateSolidBrush(DIVIDER);
            FillRect(dc, &line, brush);
            DeleteObject(brush);
            return;
        }
        let grayed = item.itemState & ODS_GRAYED != 0;
        if item.itemState & ODS_SELECTED != 0 && !grayed {
            let pill = RECT {
                left: r.left + scale(PAD),
                top: r.top + 1,
                right: r.right - scale(PAD),
                bottom: r.bottom - 1,
            };
            fluent::round_rect(dc, pill, 4, Some(argb(20, 0xffffff)), None);
        }
        SetBkMode(dc, TRANSPARENT as _);
        let [font, icons] = FONTS.get();
        let color = if grayed {
            ink.tertiary
        } else if row.danger {
            DANGER
        } else {
            ink.text
        };
        let old = SelectObject(dc, icons);
        if item.itemState & ODS_CHECKED != 0 {
            let mark = RECT {
                left: r.left + scale(10),
                right: r.left + scale(LEAD),
                ..r
            };
            fluent::text(dc, CHECK, color, mark, DT_LEFT);
        }
        if row.sub {
            let arrow = RECT {
                left: r.right - scale(26),
                right: r.right - scale(10),
                ..r
            };
            fluent::text(dc, CHEVRON, ink.secondary, arrow, DT_RIGHT);
        }
        SelectObject(dc, font);
        let mut label = RECT {
            left: r.left + scale(LEAD),
            right: r.right - scale(28),
            ..r
        };
        if !row.keys.is_empty() {
            fluent::text(dc, &row.keys, ink.secondary, label, DT_RIGHT);
            label.right -= fluent::width(dc, &row.keys) + scale(16);
        }
        fluent::text(dc, &row.label, color, label, DT_LEFT);
        SelectObject(dc, old);
    });
    // Stop Windows drawing its own submenu arrow over ours.
    ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
    drawn.is_some() as isize
}
