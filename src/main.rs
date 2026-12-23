#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod actions;
mod browse;
mod chameleon;
mod chip;
mod desktop;
mod draw;
mod fade;
mod fluent;
mod hiding;
mod hub;
mod list;
mod options;
mod overview;
mod popup;
mod privacy;
mod remote;
mod roll;
mod scroll;
mod select;
mod snap;
mod stack;
mod store;
mod style;
mod tools;
mod update;
mod wallpaper;
mod work;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    fs,
    mem::size_of,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn yes() -> bool {
    true
}
fn opacity() -> u8 {
    75
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Group {
    #[serde(default)]
    extra: work::Extra,
    name: String,
    bounds: [i32; 4],
    items: Vec<String>,
    #[serde(default)]
    collapsed: bool,
    #[serde(default = "yes")]
    hide: bool,
    #[serde(default = "yes")]
    blur: bool,
    #[serde(default)]
    strength: u8,
    #[serde(default = "opacity")]
    opacity: u8,
    #[serde(default)]
    tint: u8,
    #[serde(default)]
    size: u8,
}
impl Group {
    fn new(n: i32) -> Self {
        let mut g = Self::plain(n);
        if let Some(l) = work::look() {
            l.put(&mut g)
        }
        g
    }
    fn plain(n: i32) -> Self {
        Self {
            extra: work::Extra {
                material: work::GLASS,
                id: work::new_id(),
                ..Default::default()
            },
            name: format!("Card {}", n + 1),
            bounds: [80 + n % 6 * 45, 80 + n % 6 * 45, 380, 288],
            items: vec![],
            collapsed: false,
            hide: true,
            blur: true,
            strength: 0,
            opacity: 75,
            tint: 0,
            size: 0,
        }
    }
    fn add(&mut self, p: String) {
        if !self.items.contains(&p) {
            self.items.push(p)
        }
    }
}
#[cfg(test)]
fn layout() -> PathBuf {
    std::env::temp_dir().join(format!("fences-ui-{}.json", std::process::id()))
}
#[cfg(not(test))]
fn layout() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("MyFences/layout.json")
}
fn read(path: &Path) -> std::io::Result<Vec<Group>> {
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![Group::new(0)]),
        Err(e) => return Err(e),
    };
    let groups: Vec<Group> = serde_json::from_slice(&data)?;
    if groups.is_empty() {
        return Err(std::io::Error::other("Empty layout"));
    }
    Ok(groups)
}
fn write(path: &Path, groups: &[Group]) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(groups)?)?;
    fs::rename(tmp, path)
}
#[derive(Clone)]
struct Panel {
    hw: HWND,
    list: HWND,
    edit: HWND,
    g: Group,
    /// Shared, because panels are copied for every message.
    shown: std::rc::Rc<Vec<String>>,
}
thread_local! {static HOVER: std::cell::Cell<(HWND, u8)> = const { std::cell::Cell::new((null_mut(), 0)) };}
thread_local! {static PANELS:RefCell<Vec<Panel>>=const{RefCell::new(Vec::new())};}
fn get(h: HWND) -> Option<Panel> {
    PANELS.with_borrow(|v| v.iter().find(|p| p.hw == h).cloned())
}
fn change(h: HWND, f: impl FnOnce(&mut Group)) {
    PANELS.with_borrow_mut(|v| {
        if let Some(p) = v.iter_mut().find(|p| p.hw == h) {
            f(&mut p.g)
        }
    });
    save()
}
fn save() {
    stack::sync();
    work::record(&work::groups())
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn alert(s: &str) {
    unsafe { hub::notice(s) }
}
const TRAY: u32 = WM_APP + 1;
/// Timer: the screens changed a moment ago.
const SCREENS: usize = 9;
/// The pointer is on one of these title buttons: search, back.
const SEARCH: u8 = 3;
const BACK: u8 = 4;
thread_local! {static SIZED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };}
/// Height of the part of a fence that works as its title bar.
fn grip(p: &Panel) -> i32 {
    if roll::rolled(p.hw, &p.g) {
        46
    } else {
        tools::header(&p.g) - 2
    }
}
/// The title button at `x`, `y`: 2 menu, 3 search, 4 back, 0 none.
fn button(p: &Panel, width: i32, x: i32, y: i32) -> u8 {
    if grip(p) != 46 || !(0..46).contains(&y) {
        return 0;
    }
    let rolled = roll::rolled(p.hw, &p.g);
    match () {
        _ if x > width - 42 => 2,
        _ if !rolled && x > width - 70 && p.g.extra.widget == 0 && work::tab(&p.g).is_some() => {
            SEARCH
        }
        _ if !rolled && x < 38 && browse::inside(p.hw) => BACK,
        _ => stack::hit(p, width, x),
    }
}
/// The app's own icon (resource 1), at `size` pixels or the default size.
pub(crate) unsafe fn app_icon(size: i32) -> HICON {
    LoadImageW(
        GetModuleHandleW(null()),
        1 as _,
        IMAGE_ICON,
        size,
        size,
        if size == 0 { LR_DEFAULTSIZE } else { 0 },
    ) as HICON
}
unsafe fn tray(h: HWND, action: u32) {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: app_icon(GetSystemMetrics(SM_CXSMICON)),
        ..Default::default()
    };
    let tip = w("Desktop Cards");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(action, &n);
    // Windows keeps its own copy.
    DestroyIcon(n.hIcon);
}
unsafe fn select_all(list: HWND) {
    let item = LVITEMW {
        stateMask: LVIS_SELECTED,
        state: LVIS_SELECTED,
        ..Default::default()
    };
    SendMessageW(list, LVM_SETITEMSTATE, usize::MAX, &item as *const _ as _);
}
unsafe fn refresh(h: HWND) {
    let Some(p) = get(h) else { return };
    let shown = std::rc::Rc::new(browse::shown(h, &p.g));
    PANELS.with_borrow_mut(|v| {
        if let Some(x) = v.iter_mut().find(|x| x.hw == h) {
            x.shown = shown.clone()
        }
    });
    tools::arrange(&p);
    SendMessageW(p.list, WM_SETREDRAW, 0, 0);
    SendMessageW(p.list, LVM_DELETEALLITEMS, 0, 0);
    list::view(&p);
    chameleon::reset(h);
    let icons = style::images(p.list, &p.g);
    // Pictures for remote files, by type; asking for each file would be slow.
    let mut kinds = std::collections::HashMap::new();
    for (i, path) in shown.iter().enumerate() {
        let mut info = SHFILEINFOW::default();
        let mut label = w(&list::label(path));
        let image = if remote::is(path) {
            *kinds.entry(remote::kind(path)).or_insert_with_key(|kind| {
                let images = remote::icon(kind, &mut info);
                style::icon(icons, images, info.iIcon, p.g.extra.hue)
            })
        } else {
            let images = SHGetFileInfoW(
                w(path).as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as _,
                SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
            );
            style::icon(icons, images, info.iIcon, p.g.extra.hue)
        };
        let item = LVITEMW {
            mask: LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM,
            iItem: i as _,
            pszText: label.as_mut_ptr(),
            iImage: image,
            // Kept here for when privacy mode covers the picture.
            lParam: image as _,
            ..Default::default()
        };
        SendMessageW(p.list, LVM_INSERTITEMW, 0, &item as *const _ as _);
        list::details(&p, i, path);
    }
    let p = get(h).unwrap();
    chameleon::prepare(&p);
    privacy::update(&p);
    SendMessageW(p.list, WM_SETREDRAW, 1, 0);
    scroll::clip(&p);
    ShowWindow(
        p.list,
        if shown.is_empty() || roll::rolled(h, &p.g) || p.g.extra.widget != 0 {
            SW_HIDE
        } else {
            SW_SHOWNA
        },
    );
    style::update(&get(h).unwrap());
}
unsafe fn create(mut g: Group) {
    let behind = g.extra.behind;
    g.bounds = work::monitor_bounds(g.bounds);
    let [x, y, width, height] = roll::frame(null_mut(), &g);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_ACCEPTFILES | WS_EX_LAYERED,
        w("MyFencesPanel").as_ptr(),
        w(&g.name).as_ptr(),
        WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN,
        x,
        y,
        width,
        height,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        alert("Unable to create window");
        return;
    }
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let list = CreateWindowExW(
        0,
        WC_LISTVIEWW,
        null(),
        WS_CHILD | WS_TABSTOP | LVS_AUTOARRANGE | LVS_SHAREIMAGELISTS | LVS_SHOWSELALWAYS,
        8,
        48,
        r.right - 16,
        (r.bottom - 56).max(1),
        h,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    scroll::watch(list);
    for (m, c) in [
        (LVM_SETBKCOLOR, 0x1c1c1c),
        (LVM_SETTEXTBKCOLOR, CLR_NONE as isize),
        (LVM_SETTEXTCOLOR, 0xffffff),
    ] {
        SendMessageW(list, m, 0, c);
    }
    let edit = CreateWindowExW(
        0,
        w("EDIT").as_ptr(),
        null(),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        10,
        9,
        r.right - 96,
        29,
        h,
        10 as _,
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(edit, EM_SETLIMITTEXT, 48, 0);
    let first = PANELS.with_borrow_mut(|v| {
        v.push(Panel {
            hw: h,
            list,
            edit,
            g,
            shown: Default::default(),
        });
        v.len() == 1
    });
    if first {
        tray(h, NIM_ADD);
    }
    refresh(h);
    if behind {
        // A tab that is not in front stays off screen.
    } else if cfg!(test)
        || work::BUSY.get()
        || !work::BOOK.with_borrow(|b| b.motion)
        || AnimateWindow(h, 120, AW_BLEND) == 0
    {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    // AnimateWindow drops the layered style, which opacity depends on.
    let p = get(h).unwrap();
    tools::material(&p);
    style::update(&p);
    if !cfg!(test) {
        actions::tick();
    }
}
unsafe fn new_group() {
    let n = PANELS.with_borrow(|v| v.len());
    let mut g = Group::new(n as i32);
    work::place(&mut g);
    create(g);
    save();
    if let Some(h) = PANELS.with_borrow(|v| v.last().map(|p| p.hw)) {
        SetForegroundWindow(h);
        rename(h)
    }
}
unsafe fn rename(h: HWND) {
    if let Some(p) = get(h) {
        SetWindowTextW(p.edit, w(&p.g.name).as_ptr());
        ShowWindow(p.edit, SW_SHOW);
        SetFocus(p.edit);
        SendMessageW(p.edit, EM_SETSEL, 0, -1);
    }
}
unsafe fn finish(p: &Panel, commit: bool) {
    if IsWindowVisible(p.edit) == 0 {
        return;
    }
    if browse::finding(p.hw) {
        browse::found(p, commit);
        return roll::hover(p.hw);
    }
    let mut buf = [0; 100];
    let n = GetWindowTextW(p.edit, buf.as_mut_ptr(), 100);
    let name = String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .to_string();
    if commit && !name.is_empty() {
        change(p.hw, |g| g.name = name.clone());
        SetWindowTextW(p.hw, w(&name).as_ptr());
    }
    ShowWindow(p.edit, SW_HIDE);
    InvalidateRect(p.hw, null(), 1);
    roll::hover(p.hw);
}
unsafe fn show_all() {
    hiding::set(false);
    let wins = PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| !p.g.extra.behind)
            .map(|p| p.hw)
            .collect::<Vec<_>>()
    });
    for h in wins {
        ShowWindow(h, SW_RESTORE);
        BringWindowToTop(h);
    }
}
/// Menu ids from 400 up belong to tools.rs, the rest to actions.rs.
unsafe fn route(h: HWND, id: i32) {
    if id >= 400 {
        tools::execute(h, id)
    } else {
        actions::execute(h, id)
    }
}
unsafe fn menu(h: HWND, index: Option<usize>) {
    let m = CreatePopupMenu();
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let indices = match (index, get(h)) {
        (Some(i), Some(p)) if work::tab(&p.g).is_none() => actions::selection(p.list, i),
        _ => Vec::new(),
    };
    if !indices.is_empty() {
        let label = if indices.len() == 1 {
            "Remove from card".to_string()
        } else {
            format!("Remove {} from card", indices.len())
        };
        AppendMenuW(m, MF_STRING, 6, w(&label).as_ptr());
    }
    let item = |id, label: &str| {
        AppendMenuW(m, MF_STRING, id, w(label).as_ptr());
    };
    item(2, "Rename card");
    item(1, "New card");
    if let Some(p) = get(h) {
        if stack::stacked(&p.g) {
            item(stack::TAKE_OUT as _, "Take tab out");
        }
        actions::options(m, &p.g);
        tools::options(m, &p.g);
    }
    item(4, "Remove card");
    item(5, "Exit Desktop Cards");
    SetForegroundWindow(h);
    fade::hold(h);
    let cmd = popup::track(m, h, pt);
    fade::hold(null_mut());
    DestroyMenu(m);
    match cmd {
        1 => new_group(),
        2 => rename(h),
        3 => show_all(),
        4 => {
            // No question: the files stay where they are, and Undo brings
            // the group back.
            {
                stack::leave(h);
                tray(h, NIM_DELETE);
                if PANELS.with_borrow(|v| v.len() == 1) {
                    create(Group::new(0));
                    if PANELS.with_borrow(|v| v.len() == 1) {
                        tray(h, NIM_ADD);
                        return;
                    }
                }
                let list = get(h).map(|p| p.list);
                let owner = PANELS.with_borrow_mut(|v| {
                    v.retain(|p| p.hw != h);
                    v[0].hw
                });
                if let Some(list) = list {
                    let icons = SendMessageW(list, LVM_SETIMAGELIST, 0, 0);
                    if icons != 0 {
                        ImageList_Destroy(icons);
                    }
                }
                DestroyWindow(h);
                tray(owner, NIM_ADD);
                save();
            }
        }
        5 => PostQuitMessage(0),
        6 => {
            change(h, |g| {
                actions::take_items(g, &indices);
            });
            refresh(h)
        }
        0 => {}
        stack::TAKE_OUT => stack::take_out(h),
        id => route(h, id),
    }
}
/// One icon wide and one row high; widgets keep room for their content.
unsafe fn minimum(p: &Panel) -> POINT {
    let rolled = roll::rolled(p.hw, &p.g);
    if p.g.extra.widget != 0 {
        return POINT {
            x: 260,
            y: if rolled { roll::BAR } else { 180 },
        };
    }
    // Icon cell size: low word width, high word height.
    let spacing = SendMessageW(p.list, LVM_GETITEMSPACING, 0, 0) as u32;
    let (cell_x, cell_y) = ((spacing & 0xffff) as i32, (spacing >> 16) as i32);
    let bar = GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(p.hw)) as i32;
    let header = tools::header(&p.g);
    if p.g.extra.view != 0 && !rolled {
        return POINT {
            x: fluent::scale(180),
            y: header + list::row(p) + 8,
        };
    }
    POINT {
        x: (cell_x.max(64) + bar + 16).max(work::MIN[0]),
        y: if rolled {
            roll::BAR
        } else {
            header + cell_y.max(48) + 8
        },
    }
}
unsafe fn paint(h: HWND, p: &Panel) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    // Paint off screen so clocks and meters update without flicker.
    let dc = CreateCompatibleDC(screen);
    let buffer = CreateCompatibleBitmap(screen, r.right.max(1), r.bottom.max(1));
    let previous = SelectObject(dc, buffer);
    style::background(h, dc, r, &p.g);
    SetBkMode(dc, TRANSPARENT as _);
    let g = &p.g;
    let ink = fluent::ink(tools::light(g));
    let face = tools::font(g);
    let title = fluent::font(14, 600, face);
    let small = fluent::font(12, 400, face);
    let icons = fluent::font(12, 400, fluent::icon_font());
    let old = SelectObject(dc, title);
    let rolled = roll::rolled(h, g);
    let hot = fade::hot(h);
    let titled = rolled || g.extra.title == 0 || (g.extra.title == 1 && hot);
    let inside = titled && !rolled && browse::inside(h);
    let folder = titled && !rolled && g.extra.widget == 0 && work::tab(g).is_some();
    let name = match () {
        _ if !titled => String::new(),
        _ if privacy::covered(h)[2] => privacy::COVER.into(),
        _ if folder => g.name.clone() + &browse::trail(h),
        _ => g.name.clone(),
    };
    // Name, then the item count in a fainter, smaller type.
    let left = if inside { 40 } else { fluent::scale(16) };
    let limit = r.right - if folder && hot { 78 } else { 48 };
    let tabbed = titled && stack::paint(dc, h, p, r.right, &ink);
    let name = if tabbed { String::new() } else { name };
    let used = fluent::width(dc, &name).min(limit - left);
    fluent::text(
        dc,
        &name,
        ink.text,
        RECT {
            left,
            top: 0,
            right: limit,
            bottom: 46,
        },
        DT_LEFT,
    );
    if g.extra.widget == 0 && titled && !tabbed {
        SelectObject(dc, small);
        let count = RECT {
            left: left + used + fluent::scale(8),
            top: 1,
            right: limit,
            bottom: 46,
        };
        let more = p.shown.len() == remote::MOST && browse::far(h, g);
        let n = format!("{}{}", p.shown.len(), if more { "+" } else { "" });
        fluent::text(dc, &n, ink.tertiary, count, DT_LEFT);
    }
    // Line icons with a rounded highlight under the pointer.
    SelectObject(dc, icons);
    let hovered = HOVER.get();
    // The menu button shows only while the group is active.
    let buttons = [
        (2, fluent::MORE, r.right - 21, hot && titled),
        (3, fluent::SEARCH, r.right - 51, hot && folder),
        (4, fluent::BACK, 21, inside),
    ];
    for (i, glyph, centre, _) in buttons.into_iter().filter(|b| b.3) {
        let pill = RECT {
            left: centre - 14,
            top: 9,
            right: centre + 14,
            bottom: 37,
        };
        let on = hovered == (h, i);
        if on {
            fluent::round_rect(dc, pill, 6, Some(ink.hover), None);
        }
        fluent::text(
            dc,
            glyph,
            if on { ink.text } else { ink.secondary },
            pill,
            DT_CENTER,
        );
    }
    if !rolled {
        let body = fluent::font(13, 400, face);
        SelectObject(dc, body);
        tools::body(dc, r, p);
        SelectObject(dc, old);
        DeleteObject(body);
    }
    SelectObject(dc, old);
    for f in [title, small, icons] {
        DeleteObject(f);
    }
    // A hairline edge, as on rustyfiles' cards. Hidden when the panel is clear.
    if tools::native(h) || fade::flat(h).is_some() {
        if !g.extra.no_outline {
            fluent::glass(dc, r, 8);
        }
    } else if !g.extra.no_outline {
        fluent::round_rect(dc, r, 8, None, Some(ink.line));
    }
    if select::picked(h) || stack::target(h) {
        let edge = Some(fluent::argb(255, 0x60a5fa));
        fluent::round_rect(dc, r, 8, None, edge);
        InflateRect(&mut r, -1, -1);
        fluent::round_rect(dc, r, 7, None, edge);
        InflateRect(&mut r, 1, 1);
    }
    scroll::paint(p, dc);
    BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    DeleteObject(buffer);
    DeleteDC(dc);
    EndPaint(h, &ps);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    if msg == WM_APP + 2 {
        hub::open(h);
        return 0;
    }
    if msg == WM_DESTROY {
        roll::forget(h);
        browse::forget(h);
        let f = RemovePropW(h, w("MyFencesFont").as_ptr());
        if !f.is_null() {
            DeleteObject(f);
        }
    }
    if msg >= 0xc000
        && msg == RegisterWindowMessageW(w("TaskbarCreated").as_ptr())
        && PANELS.with_borrow(|v| v.first().is_some_and(|p| p.hw == h))
    {
        tray(h, NIM_ADD);
        return 0;
    }
    // The sizing frame exists only for resizing. Stop Windows painting it over
    // the panel when focus changes. Material panels also stay drawn as active,
    // because system backdrops turn solid on inactive windows.
    if msg == WM_NCACTIVATE {
        let active = if tools::native(h) { 1 } else { a };
        return DefWindowProcW(h, msg, active, -1);
    }
    if msg == WM_NCPAINT {
        return 0;
    }
    if msg == WM_CTLCOLOREDIT {
        let dc = a as HDC;
        SetTextColor(dc, 0xffffff);
        SetBkColor(dc, 0x2b2b2b);
        SetDCBrushColor(dc, 0x2b2b2b);
        return GetStockObject(DC_BRUSH) as isize;
    }
    if msg == WM_MEASUREITEM && a == 0 {
        return popup::measure(b);
    }
    if msg == WM_DRAWITEM && a == 0 {
        return popup::draw(b);
    }
    if msg == WM_NCCALCSIZE {
        return 0;
    }
    if msg == WM_NCHITTEST
        && let Some(p) = get(h)
    {
        return if p.g.extra.locked || roll::rolled(h, &p.g) {
            HTCLIENT as _
        } else {
            actions::hit(h, b)
        };
    }
    if !matches!(
        msg,
        WM_PAINT
            | WM_GETMINMAXINFO
            | WM_SIZE
            | WM_ENTERSIZEMOVE
            | WM_EXITSIZEMOVE
            | WM_COMMAND
            | list::ZOOM
            | list::BACK
            | WM_MOVING
            | WM_SIZING
            | WM_LBUTTONDOWN
            | WM_CONTEXTMENU
            | WM_DROPFILES
            | WM_NOTIFY
            | WM_ACTIVATE
            | TRAY
            | WM_CLOSE
            | WM_LBUTTONDBLCLK
            | WM_LBUTTONUP
            | WM_MOUSEMOVE
            | fade::HOVER
            | scroll::CLIP
            | WM_TIMER
            | WM_MOUSELEAVE
            | WM_CAPTURECHANGED
            | WM_ENDSESSION
            | WM_SETTINGCHANGE
            | WM_DISPLAYCHANGE
    ) {
        return DefWindowProcW(h, msg, a, b);
    }
    let Some(p) = get(h) else {
        return DefWindowProcW(h, msg, a, b);
    };
    match msg {
        WM_PAINT => paint(h, &p),
        WM_ENDSESSION if a != 0 => ending(b),
        // Keep groups on screen when a monitor is unplugged or resized. The
        // saved position is left alone, so plugging it back restores it.
        WM_DISPLAYCHANGE => {
            let mut moved = p.clone();
            moved.g.bounds = work::monitor_bounds(p.g.bounds);
            tools::position(&moved);
            chameleon::repaint(&p);
            // Once the screens have settled, use the places for this setup.
            if work::first() == Some(h) {
                SetTimer(h, SCREENS, 1500, None);
            }
        }
        WM_SETTINGCHANGE => {
            refresh(h);
        }
        WM_LBUTTONUP => {
            scroll::end(&p);
            actions::end()
        }
        fade::HOVER => {
            fade::start(h);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let header = RECT { bottom: 46, ..r };
            InvalidateRect(h, &header, 0);
            scroll::invalidate(&p);
            roll::hover(h);
            if options::get().privacy {
                privacy::update(&p);
            }
        }
        WM_COMMAND if b as HWND == p.edit && (a >> 16) as u32 == EN_CHANGE => browse::typed(&p),
        list::ZOOM => list::zoom(h, a != 0),
        list::BACK => browse::up(h),
        WM_TIMER if a == roll::TIMER => roll::timer(h),
        WM_TIMER if a == SCREENS => {
            KillTimer(h, SCREENS);
            work::screens_changed()
        }
        scroll::CLIP => scroll::clip(&p),
        WM_TIMER if a == fade::TIMER => fade::step(&p),
        WM_CAPTURECHANGED => {
            scroll::end(&p);
            actions::cancel()
        }
        WM_MOUSEMOVE if scroll::dragging(h) => scroll::drag(&p, (b >> 16) as i16 as i32),
        WM_MOUSEMOVE if actions::dragging() => {}
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let (x, y) = ((b & 0xffff) as i16 as i32, (b >> 16) as i16 as i32);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let button = if msg == WM_MOUSELEAVE {
                0
            } else {
                button(&p, r.right, x, y)
            };
            if HOVER.get() != (h, button) {
                HOVER.set(if button == 0 {
                    (null_mut(), 0)
                } else {
                    (h, button)
                });
                let header = RECT { bottom: 46, ..r };
                InvalidateRect(h, &header, 0);
            }
            if msg == WM_MOUSEMOVE {
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut leave);
            }
        }
        WM_LBUTTONDBLCLK if ((b >> 16) as i32) < grip(&p) => {
            if options::get().roll_click {
                roll::toggle(h)
            }
        }
        WM_ENTERSIZEMOVE => {
            SIZED.set(false);
            select::begin();
        }
        WM_MOVING => {
            snap::moving(h, &mut *(b as *mut RECT));
            select::follow(h, &*(b as *const RECT));
            stack::moving(h);
            return 1;
        }
        WM_SIZING => {
            SIZED.set(true);
            snap::sizing(&p, a as u32, &mut *(b as *mut RECT));
            return 1;
        }
        WM_GETMINMAXINFO => {
            (*(b as *mut MINMAXINFO)).ptMinTrackSize = minimum(&p);
        }
        WM_SIZE if a != SIZE_MINIMIZED as usize => {
            let width = (b & 65535) as i32;
            tools::arrange(&p);
            MoveWindow(p.edit, 10, 9, width - 96, 29, 1);
            InvalidateRect(h, null(), 0);
        }
        WM_EXITSIZEMOVE => {
            select::end(h);
            if !stack::dropped(h) {
                roll::dropped(h, SIZED.get());
            }
            if options::get().chameleon
                && let Some(now) = get(h)
            {
                chameleon::repaint(&now);
            }
        }
        WM_LBUTTONDOWN => {
            finish(&p, true);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let (x, y) = ((b & 65535) as i32, (b >> 16) as i16 as i32);
            if scroll::press(&p, x, y) {
            } else if y >= grip(&p) {
                tools::body_click(&p, y);
            } else {
                match button(&p, r.right, x, y) {
                    k if k >= stack::TAB && stack::press(h, r.right, (k - stack::TAB) as usize) => {
                    }
                    2 => menu(h, None),
                    SEARCH => browse::find(h),
                    BACK => browse::up(h),
                    _ => {
                        let mut pt = POINT::default();
                        GetCursorPos(&mut pt);
                        if !p.g.extra.locked && DragDetect(h, pt) != 0 {
                            SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as _, b);
                        } else if options::get().open == 2 {
                            roll::open(h);
                        }
                    }
                }
            }
        }
        WM_CONTEXTMENU => menu(h, None),
        WM_DROPFILES => {
            let d = a as HDROP;
            let mut paths = vec![];
            for i in 0..DragQueryFileW(d, u32::MAX, null_mut(), 0) {
                let len = DragQueryFileW(d, i, null_mut(), 0);
                let mut buf = vec![0; len as usize + 1];
                DragQueryFileW(d, i, buf.as_mut_ptr(), len + 1);
                paths.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
            DragFinish(d);
            // A folder fence shows its folder; nothing is moved into it.
            if work::tab(&p.g).is_some() {
                return 0;
            }
            change(h, |g| {
                g.extra.widget = 0;
                for path in paths {
                    g.add(path)
                }
            });
            refresh(h);
        }
        WM_NOTIFY => {
            let hdr = &*(b as *const NMHDR);
            if hdr.hwndFrom == p.list && hdr.code == NM_CUSTOMDRAW {
                return list::custom_draw(&p, &mut *(b as *mut NMLVCUSTOMDRAW));
            }
            if hdr.hwndFrom == p.list && hdr.code == LVN_ENDSCROLL {
                scroll::clip(&p);
                scroll::invalidate(&p);
            }
            if hdr.hwndFrom == p.list && hdr.code == LVN_BEGINDRAG {
                let i = (*(b as *const NMLISTVIEW)).iItem as usize;
                if i < p.shown.len() {
                    actions::start(h, i)
                }
                return 0;
            }
            if hdr.hwndFrom == p.list
                && matches!(hdr.code, NM_DBLCLK | NM_RCLICK | LVN_ITEMACTIVATE)
            {
                let i = (*(b as *const NMITEMACTIVATE)).iItem as usize;
                if hdr.code == NM_RCLICK {
                    menu(h, (i < p.shown.len()).then_some(i));
                    return 1;
                }
                if hdr.code == LVN_ITEMACTIVATE
                    && let Some(path) = p.shown.get(i)
                {
                    browse::open(h, path)
                }
            }
        }
        WM_ACTIVATE if a & 65535 == 0 => {
            finish(&p, true);
        }
        TRAY => match b as u32 {
            WM_LBUTTONUP => show_all(),
            WM_RBUTTONUP => menu(h, None),
            _ => {}
        },
        WM_CLOSE => {
            roll::toggle(h);
        }
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}
/// Windows is signing out, or closing this app for an update or its removal. It
/// tells the chip's window but not the cards, which belong to the desktop.
unsafe fn ending(why: isize) {
    desktop::sync(&[]);
    // Only this app has to close: exit as the tray menu does, which puts every
    // icon back. Otherwise Windows ends it after 30 seconds, with files left hidden.
    if why as u32 & ENDSESSION_CLOSEAPP != 0 {
        PostQuitMessage(0);
    }
}
/// `--quit`: ask the running copy to exit, as its tray menu does, and wait for
/// it. 0 when none is running any more.
unsafe fn quit_running() -> i32 {
    use windows_sys::Win32::System::Threading::*;
    let h = FindWindowW(w("MyFencesPanel").as_ptr(), null());
    if h.is_null() {
        return 0;
    }
    let mut pid = 0;
    let thread = GetWindowThreadProcessId(h, &mut pid);
    let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
    if process.is_null() {
        return 1;
    }
    PostThreadMessageW(thread, WM_QUIT, 0, 0);
    // It may be waiting for Windows' administrator prompt.
    let done = WaitForSingleObject(process, 40_000) == WAIT_OBJECT_0;
    CloseHandle(process);
    !done as i32
}
fn main() {
    // The administrator copy that hides Public Desktop shortcuts: it does that
    // one job and exits, before the one-copy-only check.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(desktop::HELPER) {
        std::process::exit(desktop::helper(&args[1..]));
    }
    if args.iter().any(|a| a == "--quit") {
        std::process::exit(unsafe { quit_running() });
    }
    if let [flag, file] = &args[..]
        && flag == "--verify"
    {
        std::process::exit(update::verify_command(file));
    }
    unsafe {
        // A debug build can run beside an installed copy for tests: MF_TEST_INSTANCE names its own lock.
        let lock = match std::env::var("MF_TEST_INSTANCE") {
            Result::Ok(id) if cfg!(debug_assertions) => format!("Local\\MyFencesDesktop-{id}"),
            _ => "Local\\MyFencesDesktop".to_string(),
        };
        let mutex = CreateMutexW(null(), 0, w(&lock).as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(w("MyFencesPanel").as_ptr(), null());
            if std::env::args().any(|s| s == "--settings") {
                PostMessageW(h, WM_APP + 2, 0, 0);
            } else {
                PostMessageW(h, TRAY, 0, WM_LBUTTONUP as _);
            }
            return;
        }
        // A signed update downloaded last time installs now, before anything is shown.
        if let Some(mut start) = update::install_waiting(args.iter().any(|a| a == "--updated")) {
            CloseHandle(mutex);
            let _ = start.spawn();
            return;
        }
        let preview = cfg!(debug_assertions) && args.iter().any(|a| a == "--preview-dashboard");
        if cfg!(debug_assertions) && std::env::var_os("MF_TEST_STOP").is_some() && !preview {
            return; // tests of the step above, without touching the real desktop
        }
        if update::installed() {
            tools::new_name();
        }
        store::restart_after_update();
        desktop::sync(&[]);
        // Before loading, which compares the screens with last time's.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let groups = match work::load() {
            Result::Ok(mut g) => {
                stack::tidy(&mut g);
                g
            }
            Err(e) => {
                alert(&format!("Cannot load layout: {e}"));
                return;
            }
        };
        use windows_sys::Win32::{Graphics::GdiPlus::*, System::Com::*};

        let mut token = 0;
        let startup = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        GdiplusStartup(&mut token, &startup, null_mut());
        InitCommonControls();
        // Debug builds only: the dashboard on its own, for screenshots. No fences, nothing hidden.
        if preview {
            let at = args
                .iter()
                .position(|a| a == "--preview-dashboard")
                .unwrap_or(0);
            hub::preview(args.get(at + 1).and_then(|p| p.parse().ok()).unwrap_or(0));
            SetTimer(null_mut(), 0, 250, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER && msg.hwnd.is_null() {
                    update::tick();
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            return;
        }
        let class = w("MyFencesPanel");
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        popup::init();
        tools::init();
        for g in groups {
            create(g)
        }
        if PANELS.with_borrow(|v| v.is_empty()) {
            return;
        }
        desktop::sync(&PANELS.with_borrow(|v| v.iter().map(|p| p.g.clone()).collect::<Vec<_>>()));
        chip::init();
        hiding::restore_icons();
        hiding::set(work::BOOK.with_borrow(|b| b.hidden && !b.opt.start));
        if std::env::args().any(|s| s == "--settings") {
            hub::open(work::first().unwrap())
        }
        let timer = SetTimer(null_mut(), 0, 250, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if tools::message(&msg) {
                continue;
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam == 65
                && GetKeyState(VK_CONTROL as i32) < 0
                && PANELS.with_borrow(|v| v.iter().any(|p| p.list == msg.hwnd))
            {
                select_all(msg.hwnd);
                continue;
            }
            if msg.message == WM_TIMER && msg.hwnd.is_null() && msg.wParam == timer {
                tools::tick();
                continue;
            }
            if msg.message == WM_KEYDOWN && matches!(msg.wParam, 13 | 27) {
                let panel = PANELS.with_borrow(|v| v.iter().find(|p| p.edit == msg.hwnd).cloned());
                if let Some(p) = panel {
                    finish(&p, msg.wParam == 13);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let h = PANELS.with_borrow(|v| v[0].hw);
        tray(h, NIM_DELETE);
        hiding::restore_icons();
        desktop::sync(&[]);
        desktop::sync_public(None);
        chameleon::clear();
        KillTimer(null_mut(), timer);
        CoUninitialize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_layout() {
        let groups: Vec<Group> =
            serde_json::from_str(r#"[{"name":"Old","bounds":[90,40,300,300],"items":["abc"]}]"#)
                .unwrap();
        assert_eq!(groups[0].items, ["abc"]);
        assert!(!groups[0].collapsed && groups[0].hide);
    }
    #[test]
    fn layout_round_trip() {
        let path = std::env::temp_dir().join(format!("my-fences-{}.json", std::process::id()));
        let mut groups = read(&path).unwrap();
        write(&path, &groups).unwrap();
        groups.push(Group::new(1));
        groups[1].name = "Design 🎨".into();
        for _ in 0..2 {
            groups[1].add(r"C:\New Folder\ملف.txt".into());
        }
        assert_eq!(groups[1].items.len(), 1);
        write(&path, &groups).unwrap();
        assert_eq!(read(&path).unwrap(), groups);
        fs::write(&path, b"{broken").unwrap();
        assert!(read(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn native_windows() {
        unsafe {
            InitCommonControls();
            let class = w("MyFencesPanel");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let mut g = Group::new(0);
            g.add(std::env::current_exe().unwrap().display().to_string());
            create(g);
            create(Group::new(1));
            let panels = PANELS.with_borrow(|v| v.clone());
            assert_eq!(panels.len(), 2);
            let p = &panels[0];
            assert_eq!(SendMessageW(p.list, LVM_GETITEMCOUNT, 0, 0), 1);
            assert_ne!(SendMessageW(p.list, LVM_GETIMAGELIST, 0, 0), 0);
            assert_eq!(IsWindowVisible(panels[1].list), 0);
            work::BOOK.with_borrow_mut(|b| {
                b.opt.chameleon = true;
                b.opt.reveal_desktop = false;
            });
            chameleon::repaint(p);
            assert_eq!(chameleon::offset(p), 1);
            let icon_index = || {
                let mut item = LVITEMW {
                    mask: LVIF_IMAGE,
                    ..Default::default()
                };
                SendMessageW(p.list, LVM_GETITEMW, 0, &mut item as *mut _ as _);
                item.iImage
            };
            assert_eq!(icon_index(), 2);
            fade::hold(p.hw);
            privacy::update(p);
            assert_eq!(icon_index(), 1);
            fade::hold(null_mut());
            work::BOOK.with_borrow_mut(|b| b.opt = options::Options::default());
            chameleon::repaint(p);
            assert_eq!(icon_index(), 1);
            rename(p.hw);
            assert_ne!(IsWindowVisible(p.edit), 0);
            SetWindowTextW(p.edit, w("Projects").as_ptr());
            finish(p, true);
            assert_eq!(read(&layout()).unwrap()[0].name, "Projects");
            use windows_sys::Win32::System::Memory::*;
            let mut data = w(&std::env::current_dir().unwrap().display().to_string());
            data.push(0);
            let header = [20u32, 0, 0, 0, 1];
            let block = GlobalAlloc(GMEM_MOVEABLE, 20 + data.len() * 2);
            let ptr = GlobalLock(block) as *mut u8;
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(header.as_ptr().cast::<u8>(), ptr, 20);
            std::ptr::copy_nonoverlapping(data.as_ptr().cast::<u8>(), ptr.add(20), data.len() * 2);
            GlobalUnlock(block);
            SendMessageW(panels[1].hw, WM_DROPFILES, block as usize, 0);
            assert_eq!(read(&layout()).unwrap()[1].items.len(), 1);
            assert_ne!(IsWindowVisible(panels[1].list), 0);
            roll::toggle(p.hw);
            let mut rect = RECT::default();
            GetWindowRect(p.hw, &mut rect);
            assert_eq!(rect.bottom - rect.top, 48);
            assert_eq!(IsWindowVisible(p.list), 0);
            roll::toggle(p.hw);
            GetWindowRect(p.hw, &mut rect);
            assert_eq!(rect.bottom - rect.top, p.g.bounds[3]);
            actions::transfer(p.hw, panels[1].hw, 0);
            assert_eq!(SendMessageW(p.list, LVM_GETITEMCOUNT, 0, 0), 0);
            assert_eq!(SendMessageW(panels[1].list, LVM_GETITEMCOUNT, 0, 0), 2);
            // Through the same routing as a menu click.
            for id in [8, 22, 112, 121, 372, 12] {
                route(panels[1].hw, id);
            }
            let result = read(&layout()).unwrap();
            assert_eq!(result[1].size, 72);
            assert_eq!(result[1].tint, 2);
            assert_eq!(result[1].extra.brightness, Some(35));
            assert_eq!(result[1].extra.frost, Some(1));
            assert!(!result[1].hide);
            let dst = panels[1].list;
            assert_eq!(GetWindowLongPtrW(dst, GWL_STYLE) as u32 & LVS_SINGLESEL, 0);
            select_all(dst);
            assert_eq!(actions::selection(dst, 1), vec![0, 1]);
            actions::transfer(panels[1].hw, p.hw, 1);
            assert_eq!(get(p.hw).unwrap().g.items, result[1].items);
            assert!(get(panels[1].hw).unwrap().g.items.is_empty());
            select_all(p.list);
            let mut g = get(p.hw).unwrap().g;
            assert_eq!(
                actions::take_items(&mut g, &actions::selection(p.list, 0)).len(),
                2
            );
            assert!(g.items.is_empty());
            let m = CreatePopupMenu();
            actions::options(m, &p.g);
            let mut text = [0; 64];
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as _,
                fMask: MIIM_STRING,
                dwTypeData: text.as_mut_ptr(),
                cch: 63,
                ..Default::default()
            };
            GetMenuItemInfoW(m, 0, 1, &mut info);
            assert_eq!(
                String::from_utf16_lossy(&text[..info.cch as usize]),
                "Roll up card"
            );
            DestroyMenu(m);
            // A share on a slow server: nothing here waits for it.
            use remote::{Status, tests as far};
            let quick = |what: &str, f: &dyn Fn()| {
                let start = std::time::Instant::now();
                f();
                let took = start.elapsed().as_millis();
                assert!(took < 350, "{what} waited {took} ms");
            };
            let nas = r"\\mf-slow\media";
            let count = || get(p.hw).unwrap().shown.len();
            quick("opening", &|| tools::set_folder(p.hw, Some(nas.into())));
            assert_eq!((remote::status(nas), count()), (Status::Connecting, 0));
            for _ in 0..20 {
                quick("a look", &|| {
                    drop(browse::shown(p.hw, &get(p.hw).unwrap().g))
                });
            }
            // However often it is asked for, one thread reads it.
            assert_eq!(far::READS.load(std::sync::atomic::Ordering::Relaxed), 1);
            far::wait(|| remote::status(nas) == Status::Ready);
            for (view, sort) in [(2, 13), (2, 14), (0, 8)] {
                change(p.hw, |g| {
                    g.extra.view = view;
                    g.extra.sort = sort;
                });
                quick("filling", &|| refresh(p.hw));
                assert_eq!(count(), 3);
            }
            // A subfolder opens in place, and going up shows the old list at once.
            quick("a subfolder", &|| {
                browse::open(p.hw, r"\\mf-slow\media\Films")
            });
            assert!(browse::inside(p.hw) && count() == 0);
            quick("going up", &|| browse::up(p.hw));
            assert_eq!(count(), 3);
            // The server goes away: the files stay, and the title says so.
            far::DOWN.store(true, std::sync::atomic::Ordering::Relaxed);
            remote::retry(nas);
            far::wait(|| remote::status(nas) == Status::Offline);
            quick("offline", &|| refresh(p.hw));
            assert_eq!(count(), 3);
            assert!(browse::trail(p.hw).contains("offline"));
            far::DOWN.store(false, std::sync::atomic::Ordering::Relaxed);
            remote::retry(nas);
            far::wait(|| remote::status(nas) == Status::Ready);
            assert!(!browse::trail(p.hw).contains("offline"));
            // One that never was there, and one with thousands of files.
            let dead = r"\\mf-dead\x";
            quick("a dead server", &|| {
                tools::set_folder(p.hw, Some(dead.into()))
            });
            far::wait(|| remote::status(dead) == Status::Offline);
            let big = r"\\mf-big\x";
            quick("a big folder", &|| {
                tools::set_folder(p.hw, Some(big.into()))
            });
            far::wait(|| remote::status(big) == Status::Ready);
            let start = std::time::Instant::now();
            refresh(p.hw);
            assert!(start.elapsed().as_millis() < 1000, "filling is slow");
            assert_eq!(count(), remote::MOST);
            tools::set_folder(p.hw, None);

            // Stack the two, change tab, and take one out again.
            let (one, two) = (p.hw, panels[1].hw);
            let up = |h: HWND| IsWindowVisible(h) != 0;
            // Dropping on the body does nothing; on the title it stacks.
            let mut r = RECT::default();
            GetWindowRect(two, &mut r);
            for (y, joins) in [(r.top + 100, false), (r.top + 20, true)] {
                stack::aim(one, POINT { x: r.left + 60, y });
                assert_eq!(stack::target(two), joins);
                assert_eq!(stack::dropped(one), joins);
            }
            assert!(up(one) && !up(two));
            let bounds = get(two).unwrap().g.bounds;
            assert_eq!(get(one).unwrap().g.bounds, bounds);
            let mut r = RECT::default();
            GetClientRect(one, &mut r);
            let tabs = stack::tabs(&get(one).unwrap(), r.right);
            assert_eq!(tabs.len(), 2);
            for (k, t) in tabs.iter().enumerate() {
                let hit = button(&get(one).unwrap(), r.right, t.1 + 5, 20);
                assert_eq!(hit, stack::TAB + k as u8);
            }
            stack::switch(one, two);
            assert!(!up(one) && up(two));
            // The hidden tab moves along, and stays hidden through a sweep.
            change(two, |g| g.bounds[0] += 40);
            assert_eq!(get(one).unwrap().g.bounds[0], bounds[0] + 40);
            hiding::apply();
            assert!(!up(one) && up(two));
            let saved = read(&layout()).unwrap();
            assert!(saved[0].extra.behind && !saved[1].extra.behind);
            assert_eq!(saved[0].extra.stack, saved[1].extra.stack);
            stack::take_out(two);
            assert!(up(one) && up(two));
            assert!(!stack::stacked(&get(one).unwrap().g));
            assert!(!stack::stacked(&get(two).unwrap().g));
            fs::remove_file(layout()).unwrap();

            hub::exercise();
            overview::exercise();
            tray(p.hw, NIM_DELETE);
            PANELS.with_borrow_mut(|v| v.clear());
            for p in panels {
                DestroyWindow(p.hw);
            }
        }
    }
}
