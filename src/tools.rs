use super::*;
use actions::{entry, line, submenu};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Graphics::Dwm::*,
    System::{Com::CoTaskMemFree, Registry::*, SystemInformation::*, Threading::*},
};
use work::BOOK;
pub(crate) const FONTS: [&str; 5] = ["System", "Calibri", "Consolas", "Georgia", "Tahoma"];
pub const WIDGETS: [&str; 6] = [
    "Icons",
    "Clock and calendar",
    "Note",
    "Tasks",
    "System resources",
    "Quick actions",
];
const ICONS: [&str; 8] = [
    "\u{2B50}",
    "\u{1F4C1}",
    "\u{1F4BC}",
    "\u{1F3E0}",
    "\u{1F3AE}",
    "\u{1F3A8}",
    "\u{1F4CC}",
    "\u{1F4F7}",
];
/// Replace a title's icon prefix. `None` removes it.
fn with_icon(name: &str, icon: Option<&str>) -> String {
    let bare = ICONS
        .iter()
        .find_map(|i| name.strip_prefix(i))
        .unwrap_or(name)
        .trim_start();
    match icon {
        Some(i) => format!("{i} {bare}"),
        None => bare.into(),
    }
}
pub unsafe fn options(m: HMENU, g: &Group) {
    let wid = submenu(m, "Widget");
    for (i, s) in WIDGETS.iter().enumerate() {
        entry(wid, 480 + i, s, g.extra.widget == i as u8)
    }
    // A fence shows either the files added to it or one folder's contents.
    let shows = submenu(m, "Shows");
    let folder = work::tab(g);
    entry(shows, 430, "Files I add to it", folder.is_none());
    let label = match folder {
        Some(t) => format!("Folder: {}  (change...)", work::folder_name(t)),
        None => "A folder's contents...".into(),
    };
    entry(shows, 470, &label, folder.is_some());
    entry(shows, 472, "Network folder...", false);
    entry(shows, 471, "My Downloads folder", false);
    if folder.is_some() {
        line(shows);
        entry(shows, 408, "Search this folder\tCtrl+F", false);
        entry(shows, 409, "Open in File Explorer", false);
    }
    line(m);
    let space = submenu(m, "Workspace");
    let current = work::active();
    for i in 0..work::count().min(40) {
        let key = if i < 9 {
            format!("\tCtrl+Alt+{}", i + 1)
        } else {
            String::new()
        };
        entry(
            space,
            900 + i,
            &format!("{}{key}", work::name(i)),
            i == current,
        )
    }
    line(space);
    entry(
        space,
        960,
        "Show this card in all workspaces",
        g.extra.everywhere,
    );
    line(space);
    for (id, label) in [
        (401, "Undo\tCtrl+Z"),
        (402, "Redo\tCtrl+Y"),
        (404, "Hide\tCtrl+Alt+H"),
        (406, "Show on top of windows\tCtrl+Alt+Down"),
        (407, "Privacy mode\tCtrl+Alt+P"),
        (3, "Show all cards"),
        (405, "Draw a card"),
    ] {
        entry(space, id, label, id == 407 && options::get().privacy)
    }
    entry(space, 800, "New from two-card template", false);
    let opt = options::get();
    let blend = submenu(m, "Chameleon");
    entry(blend, 801, "Enable Chameleon", opt.chameleon);
    let level = submenu(blend, "Icon opacity");
    for i in 0..=10 {
        entry(
            level,
            810 + i,
            &format!("{}%", 10 * i),
            opt.blend_opacity as usize == 10 * i,
        )
    }
    for (i, name) in [
        "All desktop icons and cards",
        "Cards only",
        "Loose icons only",
    ]
    .iter()
    .enumerate()
    {
        entry(blend, 821 + i, name, opt.blend_scope as usize == i)
    }
    line(blend);
    entry(blend, 802, "Full color on card hover", opt.reveal_hover);
    entry(
        blend,
        803,
        "Full color while using the desktop",
        opt.reveal_desktop,
    );
    entry(blend, 804, "Exclude this card", g.extra.skip_chameleon);
    update::menu(m);
    entry(m, 805, "Native desktop anchoring", opt.native_anchor);
    entry(m, 400, "Dashboard\tCtrl+Alt+F", false);
    line(m);
}
pub unsafe fn appearance(m: HMENU, g: &Group) {
    let icon = submenu(m, "Title icon");
    entry(icon, 560, "None", false);
    for (i, s) in ICONS.iter().enumerate() {
        entry(icon, 561 + i, s, g.name.starts_with(s))
    }
    let style = submenu(m, "Theme");
    for (i, s) in ["Dark", "Light", "Follow Windows"].iter().enumerate() {
        entry(style, 500 + i, s, g.extra.theme == i as u8)
    }
    let shape = submenu(m, "Frame");
    for (id, s) in [(0, "Rounded"), (1, "Square"), (3, "Small corners")] {
        entry(shape, 520 + id, s, g.extra.corners == id as u32)
    }
    entry(shape, 524, "Outline", !g.extra.no_outline);
    entry(shape, 525, "Shadow", g.extra.shadow);
    let layout = submenu(m, "Layout");
    entry(layout, 530, "Rows", g.extra.axis == 0);
    entry(layout, 531, "Columns", g.extra.axis == 1);
    for (i, s) in ["Compact", "Standard", "Spacious"].iter().enumerate() {
        entry(layout, 540 + i, s, g.extra.spacing == [-10, 0, 18][i])
    }
    let f = submenu(m, "Font");
    for (i, s) in FONTS.iter().enumerate() {
        let current = if i == 0 {
            g.extra.font.is_empty()
        } else {
            g.extra.font == *s
        };
        entry(f, 550 + i, s, current)
    }
}
pub unsafe fn execute(h: HWND, id: i32) {
    match id {
        830 => {
            BOOK.with_borrow_mut(|b| b.opt.auto_download = !b.opt.auto_download);
            work::flush();
            return;
        }
        831 => return update::check(true),
        832 => return update::open(h),
        800 => {
            work::starter_space();
            hub::reload();
            return;
        }
        801..=805 | 810..=823 => {
            if id == 804 {
                change(h, |g| g.extra.skip_chameleon = !g.extra.skip_chameleon);
            } else {
                BOOK.with_borrow_mut(|b| {
                    let o = &mut b.opt;
                    match id {
                        801 => o.chameleon = !o.chameleon,
                        802 => o.reveal_hover = !o.reveal_hover,
                        803 => o.reveal_desktop = !o.reveal_desktop,
                        805 => o.native_anchor = !o.native_anchor,
                        810..=820 => o.blend_opacity = (id - 810) as u8 * 10,
                        _ => o.blend_scope = (id - 821) as u8,
                    }
                });
                work::flush();
            }
            for p in PANELS.with_borrow(|v| v.clone()) {
                chameleon::repaint(&p);
            }
            actions::tick();
            return;
        }
        400 => return hub::open(h),
        401 | 402 => return work::history(id == 402),
        404 => return work::hide(),
        405 => return crate::draw::begin(),
        406 => return hiding::peek(),
        407 => return options::toggle_privacy(),
        408 => return browse::find(h),
        409 => {
            if let Some(path) = get(h).and_then(|p| browse::folder(h, &p.g)) {
                launch(h, &path)
            }
            return;
        }
        900..=939 => return work::switch((id - 900) as usize),
        470 => {
            if let Some(path) = pick(h) {
                set_folder(h, Some(path))
            }
            return;
        }
        471 => {
            if let Some(path) = known(&FOLDERID_Downloads) {
                set_folder(h, Some(path))
            }
            return;
        }
        472 => {
            if let Some(path) = network(h) {
                set_folder(h, Some(path))
            }
            return;
        }
        430 => return set_folder(h, None),
        _ => {}
    }
    change(h, |g| {
        let x = &mut g.extra;
        match id {
            480..=485 => x.widget = (id - 480) as u8,
            500..=502 => x.theme = (id - 500) as u8,
            520..=523 => x.corners = (id - 520) as u32,
            524 => x.no_outline = !x.no_outline,
            960 => x.everywhere = !x.everywhere,
            525 => x.shadow = !x.shadow,
            530..=531 => x.axis = (id - 530) as u8,
            540..=542 => x.spacing = [-10, 0, 18][(id - 540) as usize],
            550..=554 => {
                x.font = match id - 550 {
                    0 => String::new(),
                    i => FONTS[i as usize].into(),
                }
            }
            _ => {}
        }
        if (560..=568).contains(&id) {
            g.name = with_icon(&g.name, ICONS.get((id - 561) as usize).copied())
        }
    });
    if let Some(p) = get(h) {
        SetWindowTextW(h, w(&p.g.name).as_ptr());
    }
    refresh(h);
}
/// Make the fence show a folder's contents, or (None) the files added to it.
/// A fence still on its default name takes the folder's.
pub unsafe fn set_folder(h: HWND, path: Option<String>) {
    browse::forget(h);
    change(h, |g| {
        let x = &mut g.extra;
        x.widget = 0;
        match path {
            Some(path) => {
                let t = work::Tab {
                    path,
                    filter: String::new(),
                };
                let default = ["Card ", "Fence ", "Group "].iter().any(|p| {
                    g.name
                        .strip_prefix(p)
                        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
                });
                if default {
                    g.name = work::folder_name(&t);
                }
                x.tabs = vec![t];
                x.active = 1;
            }
            None => {
                x.tabs.clear();
                x.active = 0;
            }
        }
    });
    if let Some(p) = get(h) {
        SetWindowTextW(h, w(&p.g.name).as_ptr());
    }
    refresh(h);
}
pub unsafe fn known(id: &windows_sys::core::GUID) -> Option<String> {
    let mut ptr = null_mut();
    if SHGetKnownFolderPath(id, 0, null_mut(), &mut ptr) != 0 {
        return None;
    }
    let mut n = 0;
    while *ptr.add(n) != 0 {
        n += 1
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n));
    CoTaskMemFree(ptr.cast());
    Some(s)
}
pub unsafe fn pick(h: HWND) -> Option<String> {
    let title = w("Choose a folder to show in Desktop Cards");
    let b = BROWSEINFOW {
        hwndOwner: h,
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    let pidl = SHBrowseForFolderW(&b);
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0; 260];
    let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
    CoTaskMemFree(pidl.cast());
    (ok != 0)
        .then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]))
}
pub unsafe fn launch(h: HWND, path: &str) {
    if remote::is(path) {
        work::opened(path);
        return remote::open(path);
    }
    if ShellExecuteW(h, null(), w(path).as_ptr(), null(), null(), SW_SHOWNORMAL) as usize <= 32 {
        alert("Windows could not open this item. Check the original location.")
    } else {
        work::opened(path)
    }
}
/// Room above the icons: the title, or a strip to hold the fence by.
pub fn header(g: &Group) -> i32 {
    if g.extra.title == 2 { 16 } else { 48 }
}
pub unsafe fn position(p: &Panel) {
    let [x, y, width, height] = roll::frame(p.hw, &p.g);
    SetWindowPos(
        p.hw,
        null_mut(),
        x,
        y,
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}
pub fn font(g: &Group) -> &str {
    if g.extra.font.is_empty() {
        fluent::system_font()
    } else {
        &g.extra.font
    }
}
pub fn light(g: &Group) -> bool {
    if g.extra.theme != 2 {
        return g.extra.theme == 1;
    }
    let mut value = 0u32;
    let mut len = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            w("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut _ as _,
            &mut len,
        );
    }
    value != 0
}
pub fn ink(g: &Group) -> u32 {
    fluent::ink(light(g)).text
}
pub unsafe fn native(h: HWND) -> bool {
    !GetPropW(h, w("MyFencesMaterial").as_ptr()).is_null()
}
#[repr(C)]
struct Composition {
    attribute: u32,
    data: *mut std::ffi::c_void,
    size: usize,
}
/// Undocumented but stable since Windows 10; not in the import library.
unsafe fn set_composition(h: HWND, data: *mut Composition) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let user32 = GetModuleHandleW(w("user32.dll").as_ptr());
    let Some(f) = GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr().cast()) else {
        return false;
    };
    let f: unsafe extern "system" fn(HWND, *mut Composition) -> i32 = std::mem::transmute(f);
    f(h, data) != 0
}
pub unsafe fn material(p: &Panel) {
    let h = p.hw;
    // GDI draws dark text as transparent on glass, so glass is dark only.
    let glass = !light(&p.g);
    let key = w("MyFencesMaterial");
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    if glass {
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
    }
    RemovePropW(h, w(crate::fade::FLAT).as_ptr());
    let ok = accent(h, &p.g, glass);
    // With the accent policy, black pixels already show the glass; extending
    // the frame would paint the accent color over it.
    let margin = if p.g.extra.shadow { 1 } else { 0 };
    let margins = MARGINS {
        cxLeftWidth: margin,
        cxRightWidth: margin,
        cyTopHeight: margin,
        cyBottomHeight: margin,
    };
    DwmExtendFrameIntoClientArea(h, &margins);
    finish_material(p, ok, ex, key);
}
/// Glass in the group's color, brightness and frost, or none.
pub unsafe fn accent(h: HWND, g: &Group, glass: bool) -> bool {
    let dark = glass as u32;
    DwmSetWindowAttribute(
        h,
        DWMWA_USE_IMMERSIVE_DARK_MODE as _,
        &dark as *const _ as _,
        4,
    );
    // No system backdrop: the accent policy draws the glass, and unlike the
    // backdrop it takes a tint and stays glass when the group is not focused.
    let none = 1u32;
    DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as _, &none as *const _ as _, 4);
    // 2: tint only, 3: blur, 4: Acrylic (blur, luminosity and grain).
    let (state, color) = if glass {
        (2 + style::frost(g) as u32, style::glass_color(g))
    } else {
        (0, 0)
    };
    // Flag 2 makes the clear state use our color, not the Windows accent
    // color; the blurred states take the color without it.
    let flags = if state == 2 { 2 } else { 0 };
    let mut policy = [state, flags, color, 0u32];
    let mut data = Composition {
        attribute: 19,
        data: policy.as_mut_ptr().cast(),
        size: size_of_val(&policy),
    };
    set_composition(h, &mut data) && glass
}
unsafe fn finish_material(p: &Panel, ok: bool, ex: isize, key: Vec<u16>) {
    let h = p.hw;
    if ok {
        SetPropW(h, key.as_ptr(), 1usize as _);
        // Drawn as active, the window would otherwise get the accent caption.
        let none = 0xFFFF_FFFEu32;
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as _, &none as *const _ as _, 4);
        SendMessageW(h, WM_NCACTIVATE, 1, 0);
    } else {
        RemovePropW(h, key.as_ptr());
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
    }
    SendMessageW(p.list, LVM_SETTEXTCOLOR, 0, ink(&p.g) as _);
    let old = GetPropW(h, w("MyFencesFont").as_ptr());
    let f = fluent::font(12, 400, font(&p.g));
    // Explorer's own item highlight: a neutral grey, rounded on Windows 11.
    let theme = if light(&p.g) {
        "Explorer"
    } else {
        "DarkMode_Explorer"
    };
    // It also draws lines between columns, so the views that have columns go
    // without it and list.rs draws their highlight.
    if p.g.extra.view == 0 {
        SetWindowTheme(p.list, w(theme).as_ptr(), null());
    } else {
        SetWindowTheme(p.list, null(), null());
    }
    SendMessageW(p.list, WM_SETFONT, f as _, 1);
    SetPropW(h, w("MyFencesFont").as_ptr(), f);
    if !old.is_null() {
        DeleteObject(old);
    }
}
pub unsafe fn arrange(p: &Panel) {
    let mut r = RECT::default();
    GetClientRect(p.hw, &mut r);
    let y = header(&p.g);
    let flags = GetWindowLongPtrW(p.list, GWL_STYLE);
    let next = flags & !(LVS_ALIGNMASK as isize)
        | if p.g.extra.axis == 1 {
            LVS_ALIGNLEFT as isize
        } else {
            0
        };
    if flags != next {
        SetWindowLongPtrW(p.list, GWL_STYLE, next);
    }
    let (width, height) = (r.right - 16, (r.bottom - y - 8).max(1));
    MoveWindow(p.list, 8, y, width, height, 1);
    list::columns(p);
    crate::scroll::clip(p);
}
pub unsafe fn body(dc: HDC, r: RECT, p: &Panel) {
    let g = &p.g;
    SetTextColor(dc, ink(g));
    let mut area = RECT {
        left: 14,
        top: header(g) + 2,
        right: r.right - 14,
        bottom: r.bottom - 8,
    };
    if g.extra.widget == 1 {
        return calendar(dc, area, g);
    }
    if g.extra.widget != 0 {
        let text = match g.extra.widget {
            2 | 3 if privacy::covered(p.hw)[0] => privacy::COVER.into(),
            2 | 3 if g.extra.text.is_empty() => "Click to add a note or tasks".into(),
            3 => g
                .extra
                .text
                .lines()
                .map(|s| {
                    if s.starts_with("[x]") {
                        s.to_owned()
                    } else {
                        format!("[ ] {s}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\r\n"),
            4 => {
                let mut m = MEMORYSTATUSEX {
                    dwLength: size_of::<MEMORYSTATUSEX>() as _,
                    ..Default::default()
                };
                GlobalMemoryStatusEx(&mut m);
                format!(
                    "Processor   {}%\r\nMemory   {}%\r\n{:.1} GB free of {:.1} GB\r\nUptime   {} h",
                    CPU.get(),
                    m.dwMemoryLoad,
                    m.ullAvailPhys as f64 / 1073741824.,
                    m.ullTotalPhys as f64 / 1073741824.,
                    GetTickCount64() / 3600000
                )
            }
            5 => "Dashboard\r\nNew card\r\nSave layout\r\nHide all cards".into(),
            _ => g.extra.text.clone(),
        };
        DrawTextW(
            dc,
            w(&text).as_ptr(),
            -1,
            &mut area,
            DT_LEFT
                | DT_NOPREFIX
                | if matches!(g.extra.widget, 3 | 5) {
                    0
                } else {
                    DT_WORDBREAK
                },
        );
        return;
    }
    if p.shown.is_empty() {
        SetTextColor(dc, ink(g));
        let text = match browse::folder(p.hw, g).map(|f| (remote::status(&f), f)) {
            None => "Drop files or folders here",
            Some((remote::Status::Connecting, _)) => "Connecting\u{2026}",
            Some((remote::Status::SignIn, _)) => {
                "This folder needs a sign-in.\r\nClick to open it in File Explorer."
            }
            Some((remote::Status::Offline, _)) => {
                "Can\u{2019}t reach this folder.\r\nTrying again by itself. Click to try now."
            }
            Some((_, f)) if remote::is(&f) => "Nothing here",
            Some(_) => "No matches or folder unavailable",
        };
        // In the middle; DT_VCENTER only does that for a single line.
        let mut need = area;
        DrawTextW(
            dc,
            w(text).as_ptr(),
            -1,
            &mut need,
            DT_CENTER | DT_WORDBREAK | DT_CALCRECT,
        );
        area.top += ((area.bottom - area.top) - (need.bottom - need.top)).max(0) / 2;
        DrawTextW(
            dc,
            w(text).as_ptr(),
            -1,
            &mut area,
            DT_CENTER | DT_WORDBREAK,
        );
    }
}
pub unsafe fn body_click(p: &Panel, y: i32) {
    let h = p.hw;
    let g = &p.g;
    if g.extra.widget != 0 {
        let dc = GetDC(h);
        let mut m = TEXTMETRICW::default();
        // The font the body is painted in.
        let f = fluent::font(13, 400, font(g));
        let old = SelectObject(dc, f);
        GetTextMetricsW(dc, &mut m);
        SelectObject(dc, old);
        DeleteObject(f);
        ReleaseDC(h, dc);
        let row = ((y - header(g) - 2) / m.tmHeight.max(1)).max(0) as usize;
        match g.extra.widget {
            1 | 4 => {}
            5 => match row {
                0 => hub::open(h),
                1 => new_group(),
                2 => work::snapshot(),
                3 => work::hide(),
                _ => {}
            },
            3 if g.extra.text.lines().nth(row).is_some() => {
                change(h, |g| {
                    let mut lines = g.extra.text.lines().map(String::from).collect::<Vec<_>>();
                    let old = &lines[row];
                    lines[row] = old
                        .strip_prefix("[x] ")
                        .map(String::from)
                        .unwrap_or_else(|| format!("[x] {old}"));
                    g.extra.text = lines.join("\r\n")
                });
                InvalidateRect(h, null(), 1);
            }
            2 | 3 => edit_note(h, g),
            _ => hub::open(h),
        }
    } else if p.shown.is_empty()
        && let Some(folder) = browse::folder(h, g)
    {
        match remote::status(&folder) {
            // Explorer shows Windows' own sign-in window.
            remote::Status::SignIn => remote::open(&folder),
            remote::Status::Offline => remote::retry(&folder),
            _ => {}
        }
    }
}
/// Ask for the address of a folder on another computer.
unsafe fn network(h: HWND) -> Option<String> {
    let now = get(h)
        .and_then(|p| work::tab(&p.g).map(|t| t.path.clone()))
        .filter(|p| remote::is(p));
    let mut text = now.unwrap_or_else(|| r"\\".into());
    loop {
        text = hub::ask(
            "Network folder",
            "Address of the shared folder, such as \\\\nas\\media or Z:\\",
            &text,
        )?;
        if let Some(path) = remote::address(&text) {
            return Some(path);
        }
        alert(
            r"Type the computer and the shared folder, such as \\nas\media, or a drive such as Z:\",
        );
    }
}

/// Edit a note, or a task list one task per line, in a small window.
unsafe fn edit_note(h: HWND, g: &Group) {
    let (title, label) = if g.extra.widget == 3 {
        (
            "Tasks",
            "One task per line. Click a task in the card to tick it.",
        )
    } else {
        ("Note", "Note text")
    };
    if let Some(text) = hub::write(title, label, &g.extra.text) {
        change(h, |g| {
            g.extra.text = text.replace("\r\n", "\n").replace('\n', "\r\n")
        });
        InvalidateRect(h, null(), 1);
    }
}
pub unsafe fn process_name(h: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if ph.is_null() {
        return None;
    }
    let mut buf = [0; 1024];
    let mut n = 1024;
    let ok = QueryFullProcessImageNameW(ph, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(ph);
    if ok == 0 {
        return None;
    }
    Path::new(&String::from_utf16_lossy(&buf[..n as usize]))
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
}
thread_local! {
 /// How each folder fence's server was when it was last drawn.
 static STATUS:RefCell<std::collections::HashMap<isize,remote::Status>>=RefCell::new(Default::default());
 static LAST:Cell<Option<Instant>>=const{Cell::new(None)};
 static APP:RefCell<String>=const{RefCell::new(String::new())};
}
thread_local! {
    static TIMES: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    static CPU: Cell<u32> = const { Cell::new(0) };
    static MINUTE: Cell<u16> = const { Cell::new(60) };
}
unsafe fn sample_cpu() {
    let value = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    let (mut idle, mut kernel, mut user) = Default::default();
    if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
        return;
    }
    // Kernel time includes idle time.
    let now = (value(idle), value(kernel) + value(user));
    let (idle, total) = TIMES.replace(now);
    let elapsed = now.1.saturating_sub(total);
    if total != 0 && elapsed != 0 {
        CPU.set(100 - (now.0.saturating_sub(idle) * 100 / elapsed).min(100) as u32);
    }
}
/// Day of week (Sunday = 0) of the first of the month, and its length.
fn month(year: u16, month: u16, day: u16, weekday: u16) -> (u16, u16) {
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let days = match month {
        2 => 28 + leap as u16,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    ((weekday + 35 - (day - 1)) % 7, days)
}
unsafe fn calendar(dc: HDC, area: RECT, g: &Group) {
    let mut now = SYSTEMTIME::default();
    GetLocalTime(&mut now);
    let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let row = ((area.bottom - area.top) / 8).clamp(14, 28);
    let width = (area.right - area.left) / 7;
    let cell = |column: i32, line: i32| RECT {
        left: area.left + column * width,
        top: area.top + line * row,
        right: area.left + (column + 1) * width,
        bottom: area.top + (line + 1) * row,
    };
    let text = |s: &str, mut r: RECT| {
        DrawTextW(dc, w(s).as_ptr(), -1, &mut r, flags);
    };
    let title = format!(
        "{:02}:{:02}    {} {} {} {}",
        now.wHour,
        now.wMinute,
        weekdays[now.wDayOfWeek as usize],
        now.wDay,
        months[now.wMonth as usize - 1],
        now.wYear
    );
    text(
        &title,
        RECT {
            right: area.right,
            ..cell(0, 0)
        },
    );
    SetTextColor(dc, fluent::ink(light(g)).tertiary);
    for (i, day) in weekdays.iter().enumerate() {
        text(&day[..2], cell(i as i32, 1));
    }
    SetTextColor(dc, ink(g));
    let (first, days) = month(now.wYear, now.wMonth, now.wDay, now.wDayOfWeek);
    for day in 1..=days {
        let slot = (first + day - 1) as i32;
        let r = cell(slot % 7, 2 + slot / 7);
        if day == now.wDay {
            let side = (r.bottom - r.top).min(r.right - r.left) - 2;
            let (x, y) = ((r.left + r.right - side) / 2, (r.top + r.bottom - side) / 2);
            let pill = RECT {
                left: x,
                top: y,
                right: x + side,
                bottom: y + side,
            };
            fluent::round_rect(dc, pill, 6, Some(fluent::ink(light(g)).selected), None);
        }
        text(&day.to_string(), r);
        SetTextColor(dc, ink(g));
    }
}
pub unsafe fn tick() {
    actions::tick();
    if work::BUSY.get() {
        return;
    }
    hiding::tick();
    update::tick();
    if remote::unopened() {
        alert(
            "Windows could not open this item. Check that the server is on and that you can sign in to it.",
        );
    }
    // A server answered: show it now rather than at the next turn.
    if !(remote::news() && !hiding::gone())
        && LAST
            .get()
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    {
        return;
    }
    LAST.set(Some(Instant::now()));
    work::back_up();
    if BOOK.with_borrow(|b| b.auto)
        && !hub::visible()
        && let Some(app) = process_name(GetForegroundWindow())
        && APP.replace(app.clone()) != app
        && let Some(i) = work::linked(&app)
    {
        work::switch(i);
    }
    if hiding::gone() || !GetCapture().is_null() {
        return;
    }
    work::apply_rules();
    sample_cpu();
    let mut now = SYSTEMTIME::default();
    GetLocalTime(&mut now);
    let new_minute = MINUTE.replace(now.wMinute) != now.wMinute;
    let news = remote::take_news();
    for p in PANELS.with_borrow(|v| v.clone()) {
        if news && work::tab(&p.g).is_none() && p.g.items.iter().any(|i| remote::is(i)) {
            // The types of these files may have become known.
            refresh(p.hw);
        }
        if roll::rolled(p.hw, &p.g) || p.g.extra.behind {
            continue;
        }
        if p.g.extra.widget == 4 || (p.g.extra.widget == 1 && new_minute) {
            InvalidateRect(p.hw, null(), 1);
        }
        if work::tab(&p.g).is_some()
            && p.g.extra.widget == 0
            && browse::shown(p.hw, &p.g) != *p.shown
        {
            refresh(p.hw)
        } else if browse::folder(p.hw, &p.g).is_some_and(|f| {
            let now = remote::status(&f);
            STATUS.with_borrow_mut(|s| s.insert(p.hw as isize, now)) != Some(now)
        }) {
            InvalidateRect(p.hw, null(), 0);
        }
    }
}
pub unsafe fn init() {
    // F, H, D; then 1 to 9 for workspaces (110..), Left / Right (120, 121)
    // and Up for the overview (122); Down peeks and P is privacy mode.
    let keys = [
        (100, 70),
        (101, 72),
        (102, 68),
        (120, 0x25),
        (121, 0x27),
        (122, 0x26),
        (123, 0x28),
        (124, 80),
    ]
    .into_iter()
    .chain((0..9).map(|i| (110 + i, 0x31 + i as u32)));
    for (id, key) in keys {
        RegisterHotKey(null_mut(), id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key);
    }
    crate::draw::init()
}
/// `h` itself if it is a fence's rename or search box, else null.
fn edit_of(h: HWND) -> HWND {
    if PANELS.with_borrow(|v| v.iter().any(|p| p.edit == h)) {
        h
    } else {
        null_mut()
    }
}
pub unsafe fn message(msg: &MSG) -> bool {
    if msg.hwnd.is_null() && msg.message == crate::draw::MESSAGE {
        crate::draw::handle(msg.wParam);
        return true;
    }
    if hub::message(msg) {
        return true;
    }
    if msg.message == WM_HOTKEY {
        match msg.wParam {
            100 => {
                if let Some(h) = work::first() {
                    hub::open(h)
                }
            }
            101 => work::hide(),
            102 => crate::draw::begin(),
            110..=118 => work::switch(msg.wParam - 110),
            120 | 121 => work::cycle(msg.wParam == 121),
            122 => crate::overview::toggle(),
            123 => hiding::peek(),
            124 => options::toggle_privacy(),
            _ => return false,
        }
        return true;
    }
    if msg.message == WM_KEYDOWN
        && msg.wParam == VK_ESCAPE as usize
        && hiding::peeking()
        && GetFocus() != edit_of(msg.hwnd)
    {
        hiding::end_peek();
        return true;
    }
    if msg.message == WM_KEYDOWN
        && GetKeyState(VK_CONTROL as i32) < 0
        && PANELS.with_borrow(|v| v.iter().any(|p| p.hw == msg.hwnd || p.list == msg.hwnd))
    {
        match msg.wParam {
            90 | 89 => work::history(msg.wParam == 89),
            70 => {
                // Search a folder fence; elsewhere, the dashboard.
                let here = PANELS.with_borrow(|v| {
                    v.iter()
                        .find(|p| p.list == msg.hwnd || p.hw == msg.hwnd)
                        .filter(|p| work::tab(&p.g).is_some())
                        .map(|p| p.hw)
                });
                if let Some(h) = here {
                    browse::find(h)
                } else if let Some(h) = work::first() {
                    hub::open(h)
                }
            }
            _ => return false,
        }
        return true;
    }
    false
}
pub unsafe fn system_option(menu: bool, set: bool) -> Result<bool, String> {
    if store::ON {
        if set && !menu {
            store::startup_settings(null_mut());
        }
        return Ok(!menu && store::starts());
    }
    let (key, value) = if menu {
        (
            r"Software\Classes\DesktopBackground\Shell\MyFencesV1\command",
            "",
        )
    } else {
        (
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "MyFencesV1",
        )
    };
    let mut n = 0;
    let enabled = RegGetValueW(
        HKEY_CURRENT_USER,
        w(key).as_ptr(),
        w(value).as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        null_mut(),
        &mut n,
    ) == 0;
    if !set {
        return Ok(enabled);
    }
    let write = |path: &str, val: &str, text: &str| {
        let buf = w(text);
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w(path).as_ptr(),
            w(val).as_ptr(),
            REG_SZ,
            buf.as_ptr().cast(),
            (buf.len() * 2) as u32,
        )
    };
    let root = r"Software\Classes\DesktopBackground\Shell\MyFencesV1";
    let status = if enabled {
        if menu {
            RegDeleteTreeW(HKEY_CURRENT_USER, w(root).as_ptr())
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(value).as_ptr())
        }
    } else {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if menu && write(root, "", "Desktop Cards dashboard") != 0 {
            return Err("Cannot register Desktop menu".into());
        }
        write(
            key,
            value,
            &format!(
                "\"{}\"{}",
                exe.display(),
                if menu { " --settings" } else { "" }
            ),
        )
    };
    if status != 0 {
        Err(format!("Windows error {status}"))
    } else {
        Ok(!enabled)
    }
}

fn rename_shortcut(folder: &Path) {
    let (old, new) = (
        folder.join("My Fences.lnk"),
        folder.join("Desktop Cards.lnk"),
    );
    if old.exists() && !new.exists() {
        let _ = fs::rename(old, new);
    }
}
/// Once called My Fences. A copy installed then has a Start menu shortcut and
/// perhaps a desktop menu entry with the old name; give them the new one.
pub unsafe fn new_name() {
    if let Some(folder) = known(&FOLDERID_Programs) {
        rename_shortcut(Path::new(&folder));
    }
    if let Ok(true) = system_option(true, false) {
        let label = w("Desktop Cards dashboard");
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w(r"Software\Classes\DesktopBackground\Shell\MyFencesV1").as_ptr(),
            null(),
            REG_SZ,
            label.as_ptr().cast(),
            (label.len() * 2) as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_shortcut_gets_the_new_name() {
        let dir = std::env::temp_dir().join(format!("cards-link-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        rename_shortcut(&dir);
        fs::write(dir.join("My Fences.lnk"), "x").unwrap();
        rename_shortcut(&dir);
        assert!(dir.join("Desktop Cards.lnk").exists() && !dir.join("My Fences.lnk").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn calendar_month() {
        // 17 December 2026 is a Thursday, so the month starts on a Tuesday.
        assert_eq!(month(2026, 12, 17, 4), (2, 31));
        assert_eq!(month(2028, 2, 1, 2), (2, 29));
    }
    #[test]
    fn title_icons() {
        let starred = with_icon("Work", Some(ICONS[0]));
        assert_eq!(
            with_icon(&starred, Some(ICONS[1])),
            format!("{} Work", ICONS[1])
        );
        assert_eq!(with_icon(&starred, None), "Work");
    }
}
