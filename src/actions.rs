use super::*;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
thread_local! {
    static DRAG: Cell<Option<(HWND, usize)>> = const { Cell::new(None) };
    /// The fence whose style was copied.
    static STYLE: RefCell<Option<Group>> = const { RefCell::new(None) };
}
pub unsafe fn start(h: HWND, i: usize) {
    SetCapture(h);
    DRAG.set(Some((h, i)));
    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
}
pub fn cancel() {
    DRAG.set(None)
}
pub unsafe fn dragging() -> bool {
    if DRAG.get().is_some() {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
        true
    } else {
        false
    }
}
pub unsafe fn end() {
    let Some((from, i)) = DRAG.take() else { return };
    ReleaseCapture();
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    transfer(from, GetAncestor(WindowFromPoint(pt), GA_ROOT), i)
}
pub unsafe fn selection(list: HWND, clicked: usize) -> Vec<usize> {
    let mut indices = Vec::new();
    let mut last = -1isize;
    loop {
        last = SendMessageW(list, LVM_GETNEXTITEM, last as usize, LVNI_SELECTED as _);
        if last < 0 {
            break;
        }
        indices.push(last as usize);
    }
    if indices.contains(&clicked) {
        indices
    } else {
        vec![clicked]
    }
}
pub fn take_items(g: &mut Group, indices: &[usize]) -> Vec<String> {
    let mut moved = Vec::new();
    for &i in indices.iter().rev() {
        if i < g.items.len() {
            moved.push(g.items.remove(i));
        }
    }
    moved.reverse();
    moved
}
pub unsafe fn transfer(from: HWND, to: HWND, i: usize) {
    if from == to || get(to).is_none() {
        return;
    }
    let Some(panel) = get(from) else { return };
    let indices = selection(panel.list, i);
    PANELS.with_borrow_mut(|v| {
        let Some(source) = v.iter_mut().find(|p| p.hw == from) else {
            return;
        };
        if i >= source.shown.len() {
            return;
        }
        let items = if work::tab(&source.g).is_some() {
            indices
                .iter()
                .filter_map(|&i| source.shown.get(i).cloned())
                .collect()
        } else {
            take_items(&mut source.g, &indices)
        };
        let dst = &mut v.iter_mut().find(|p| p.hw == to).unwrap().g;
        dst.extra.active = 0;
        dst.extra.widget = 0;
        for item in items {
            dst.add(item);
        }
    });
    save();
    refresh(from);
    refresh(to);
}
pub unsafe fn hit(h: HWND, b: isize) -> isize {
    let mut pt = POINT {
        x: b as i16 as i32,
        y: (b >> 16) as i16 as i32,
    };
    ScreenToClient(h, &mut pt);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let at = match (
        pt.x < 6,
        pt.x >= r.right - 6,
        pt.y < 5,
        pt.y >= r.bottom - 6,
    ) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, _, _, _) => HTLEFT,
        (_, true, _, _) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (_, _, _, true) => HTBOTTOM,
        _ => HTCLIENT,
    };
    at as _
}
// Locate the shell's icon host, including the WorkerW layout used by Explorer.
pub unsafe fn desktop_host() -> HWND {
    let shell = GetShellWindow();
    let view = w("SHELLDLL_DefView");
    if !shell.is_null() && !FindWindowExW(shell, null_mut(), view.as_ptr(), null()).is_null() {
        return shell;
    }
    let worker = w("WorkerW");
    let mut host = null_mut();
    loop {
        host = FindWindowExW(null_mut(), host, worker.as_ptr(), null());
        if host.is_null() {
            return shell;
        }
        if !FindWindowExW(host, null_mut(), view.as_ptr(), null()).is_null() {
            return host;
        }
    }
}
/// Desktop replacements (rustyfiles, wallpaper and widget hosts) keep a
/// full-screen tool window just above Explorer. It is part of the desktop.
pub unsafe fn desktop_layer(h: HWND) -> bool {
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if IsWindowVisible(h) == 0 || ex & WS_EX_TOOLWINDOW == 0 || ex & WS_EX_TOPMOST != 0 {
        return false;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, &mut cloaked as *mut _ as _, 4);
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    if cloaked != 0
        || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0
    {
        return false;
    }
    let m = monitor.rcWork;
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}
// The predecessor of the desktop is the bottommost ordinary application.
// Place panels below it, but above Explorer and any desktop layers.
pub unsafe fn anchor(host: HWND, windows: &[HWND]) {
    anchor_over(host, windows, |h| desktop_layer(h))
}
unsafe fn anchor_over(host: HWND, windows: &[HWND], layer: impl Fn(HWND) -> bool) {
    if host.is_null() || windows.is_empty() {
        return;
    }
    let mut above: HWND = null_mut();
    let mut placed = Vec::new();
    let mut next = GetWindow(host, GW_HWNDPREV);
    while !next.is_null() {
        if windows.contains(&next) {
            if above.is_null() {
                placed.push(next);
            }
        } else if layer(next) {
            above = null_mut();
            placed.clear();
        } else {
            if above.is_null() {
                above = next;
            }
            // Hidden windows may separate the desktop from a layer above it.
            if IsWindowVisible(next) != 0 {
                break;
            }
        }
        next = GetWindow(next, GW_HWNDPREV);
    }
    if above.is_null() || GetWindowLongPtrW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
        above = HWND_TOP
    }
    for &h in windows {
        if placed.contains(&h) {
            continue;
        }
        SetWindowPos(
            h,
            above,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
        );
    }
}
/// The windows that belong on the desktop now.
unsafe fn shown() -> Vec<HWND> {
    let mut wins = PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| hiding::shows(&p.g))
            .map(|p| p.hw)
            .collect::<Vec<_>>()
    });
    // The workspace chip sits at the same level as the groups.
    let chip = crate::chip::window();
    if !chip.is_null() && IsWindowVisible(chip) != 0 {
        wins.push(chip);
    }
    wins
}
/// Use the shell icon host as the Win32 owner. Keep WS_POPUP: child windows
/// would inherit Explorer's coordinate system and lose top-level DWM effects,
/// shell broadcasts, Peek, and FindWindow-based single-instance activation.
unsafe fn own(h: HWND, host: HWND) {
    if GetWindow(h, GW_OWNER) != host {
        SetWindowLongPtrW(h, GWLP_HWNDPARENT, host as isize);
    }
}
unsafe fn attach(host: HWND) {
    let shell = GetShellWindow();
    let mut pid = 0;
    let mut shell_pid = 0;
    GetWindowThreadProcessId(host, &mut pid);
    GetWindowThreadProcessId(shell, &mut shell_pid);
    let owner = if options::get().native_anchor
        && pid != 0
        && pid == shell_pid
        && !FindWindowExW(host, null_mut(), w("SHELLDLL_DefView").as_ptr(), null()).is_null()
    {
        host
    } else {
        null_mut()
    };
    for h in PANELS.with_borrow(|v| v.iter().map(|p| p.hw).collect::<Vec<_>>()) {
        own(h, owner);
    }
}
/// Put every fence back on the desktop, also one that has the focus.
pub unsafe fn lower() {
    anchor(desktop_host(), &shown());
}
pub unsafe fn tick() {
    if work::BUSY.get() || hiding::peeking() {
        return;
    }
    let host = desktop_host();
    if host.is_null() {
        chameleon::clear();
        return;
    }
    chameleon::tick(host);
    if PANELS.with_borrow(|v| v.iter().any(|p| IsWindow(p.hw) == 0)) {
        let hidden = work::HIDDEN.get();
        work::rebuild(work::groups());
        hiding::set(hidden);
        return;
    }
    attach(host);
    let wins = shown();
    let fg = GetForegroundWindow();
    if wins.contains(&fg) || !GetCapture().is_null() {
        return;
    }
    for &h in &wins {
        if IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
    }
    anchor(host, &wins);
}
pub unsafe fn entry(m: HMENU, id: usize, text: &str, checked: bool) {
    AppendMenuW(
        m,
        if checked { MF_CHECKED } else { MF_STRING },
        id,
        w(text).as_ptr(),
    );
}
pub unsafe fn submenu(m: HMENU, text: &str) -> HMENU {
    let sub = CreatePopupMenu();
    AppendMenuW(m, MF_POPUP, sub as _, w(text).as_ptr());
    sub
}
pub unsafe fn line(m: HMENU) {
    AppendMenuW(m, MF_SEPARATOR, 0, null());
}
pub unsafe fn options(m: HMENU, g: &Group) {
    if g.collapsed || options::get().roll {
        let label = if g.collapsed {
            "Roll down card"
        } else {
            "Roll up card"
        };
        entry(m, 7, label, false);
    }
    let view = submenu(m, "View");
    for (i, label) in ["Icons", "List", "Details"].iter().enumerate() {
        entry(view, 150 + i, label, g.extra.view as usize == i)
    }
    let sort = submenu(m, "Sort by");
    for (id, label) in [
        (8, "Name   A to Z"),
        (9, "Name   Z to A"),
        (10, "File type"),
        (13, "Newest first"),
        (14, "Largest first"),
        (15, "Most opened"),
    ] {
        entry(sort, id, label, false)
    }
    let style = submenu(m, "Appearance");
    tools::appearance(style, g);
    // Glass is dark only; the light theme is a solid surface.
    let glass = !tools::light(g);
    let idle = submenu(style, "When not hovered");
    for i in 0..=10 {
        let value = 100 - i * 10;
        let label = match value {
            100 => "100%  (always fully visible)".to_string(),
            0 => "0%  (only visible on hover)".to_string(),
            v => format!("{v}%"),
        };
        entry(
            idle,
            130 + i as usize,
            &label,
            crate::fade::idle(g) == value,
        );
    }
    line(idle);
    entry(idle, 141, "Use this for all cards", false);
    let brightness = submenu(style, "Brightness");
    for (i, (value, label)) in style::BRIGHTNESS.iter().enumerate() {
        entry(brightness, 110 + i, label, style::brightness(g) == *value)
    }
    let frost = submenu(style, "Frost");
    for (i, label) in style::FROST.iter().enumerate() {
        entry(frost, 120 + i, label, style::frost(g) as usize == i)
    }
    if !glass {
        let count = GetMenuItemCount(style) as u32;
        for at in [count - 2, count - 1] {
            EnableMenuItem(style, at, MF_BYPOSITION | MF_GRAYED);
        }
    }
    let tint = submenu(style, "Color");
    for (i, label) in [
        "Charcoal", "Lagoon", "Plum", "Graphite", "Midnight", "Black",
    ]
    .iter()
    .enumerate()
    {
        entry(tint, 20 + i, label, g.tint as usize == i)
    }
    let size = submenu(style, "Icon size");
    for (value, label) in [
        (0, "Match desktop"),
        (32, "Small"),
        (48, "Medium"),
        (72, "Large"),
    ] {
        entry(size, 300 + value, label, g.size as usize == value)
    }
    let hue = submenu(style, "Icon tint");
    for (i, (label, _)) in style::TINTS.iter().enumerate() {
        entry(hue, 155 + i, label, g.extra.hue as usize == i)
    }
    let title = submenu(style, "Title");
    for (i, label) in ["Always shown", "Shown on hover", "Hidden"]
        .iter()
        .enumerate()
    {
        entry(title, 147 + i, label, g.extra.title as usize == i)
    }
    line(style);
    entry(style, 142, "Copy style", false);
    if STYLE.with_borrow(|s| s.is_some()) {
        entry(style, 143, "Paste style", false);
    }
    entry(style, 144, "Reset to the default look", false);
    entry(m, 145, "Lock position and size", g.extra.locked);
    entry(m, 146, "Stay visible when hiding", g.extra.keep);
    entry(
        m,
        12,
        "Hide the Desktop originals of files on cards",
        g.hide,
    );
    line(m);
}
/// Give `g` everything about the look of `from`, and nothing else.
fn dress(g: &mut Group, from: &Group) {
    work::Look::of(from).put(g);
    let (x, y) = (&mut g.extra, &from.extra);
    x.no_outline = y.no_outline;
    x.shadow = y.shadow;
    x.title = y.title;
    x.hue = y.hue;
}
pub unsafe fn execute(h: HWND, id: i32) {
    if id == 7 {
        return roll::toggle(h);
    }
    if id == 142 {
        STYLE.replace(get(h).map(|p| p.g));
        return;
    }
    if id == 143 || id == 144 {
        let from = if id == 143 {
            STYLE.with_borrow(|s| s.clone())
        } else {
            Some(Group::new(0))
        };
        if let Some(from) = from {
            change(h, |g| dress(g, &from));
            refresh(h);
        }
        return;
    }
    if id == 141 {
        let value = get(h).map(|p| p.g.extra.idle);
        for p in PANELS.with_borrow(|v| v.clone()) {
            change(p.hw, |g| g.extra.idle = value.flatten());
            if let Some(p) = get(p.hw) {
                crate::fade::settle(&p)
            }
        }
        return;
    }
    change(h, |g| match id {
        8..=10 | 13..=15 => {
            g.extra.sort = id;
            if work::tab(g).is_none() {
                work::sort(&mut g.items, id)
            }
        }
        130..=140 => g.extra.idle = Some(100 - 10 * (id - 130) as u8),
        110..=115 => g.extra.brightness = Some(style::BRIGHTNESS[(id - 110) as usize].0),
        120..=122 => g.extra.frost = Some((id - 120) as u8),
        12 => g.hide = !g.hide,
        145 => g.extra.locked = !g.extra.locked,
        146 => g.extra.keep = !g.extra.keep,
        147..=149 => g.extra.title = (id - 147) as u8,
        150..=152 => g.extra.view = (id - 150) as u8,
        155..=162 => g.extra.hue = (id - 155) as u8,
        20..=25 => g.tint = (id - 20) as u8,
        300..=372 => g.size = (id - 300) as u8,
        _ => {}
    });
    refresh(h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_style_is_only_the_look() {
        let mut from = Group::new(0);
        from.name = "A".into();
        from.tint = 3;
        from.items = vec!["x".into()];
        from.extra.hue = 2;
        from.extra.brightness = Some(70);
        from.extra.locked = true;
        let mut to = Group::new(1);
        let before = to.clone();
        dress(&mut to, &from);
        assert_eq!(
            (to.tint, to.extra.hue, to.extra.brightness),
            (3, 2, Some(70))
        );
        assert_eq!(
            (&to.name, &to.items, to.bounds),
            (&before.name, &before.items, before.bounds)
        );
        assert!(!to.extra.locked && to.extra.id == before.extra.id);
    }
    #[test]
    fn restore_panel_between_desktop_and_app() {
        unsafe {
            // Use sibling controls in a private window to avoid disturbing the real desktop.
            let window = |parent: HWND| {
                CreateWindowExW(
                    0,
                    w("STATIC").as_ptr(),
                    null(),
                    if parent.is_null() { WS_POPUP } else { WS_CHILD },
                    0,
                    0,
                    100,
                    100,
                    parent,
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                )
            };
            let owner = window(null_mut());
            let pop = window(null_mut());
            own(pop, owner);
            assert_eq!(GetWindow(pop, GW_OWNER), owner);
            assert_eq!(GetAncestor(pop, GA_ROOT), pop);
            own(pop, null_mut());
            assert!(GetWindow(pop, GW_OWNER).is_null());
            DestroyWindow(pop);
            DestroyWindow(owner);
            let parent = window(null_mut());
            let host = window(parent);
            let app = window(parent);
            let panel = window(parent);
            assert!(!panel.is_null() && !app.is_null() && !host.is_null());
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(app, HWND_TOP, 0, 0, 0, 0, flags);
            SetWindowPos(panel, host, 0, 0, 0, 0, flags);
            assert_eq!(GetWindow(host, GW_HWNDNEXT), panel);
            anchor(host, &[panel]);
            assert_eq!(GetWindow(host, GW_HWNDPREV), panel);
            assert_eq!(GetWindow(panel, GW_HWNDPREV), app);
            SetWindowPos(panel, HWND_TOP, 0, 0, 0, 0, flags);
            anchor(host, &[panel]);
            assert_eq!(GetWindow(panel, GW_HWNDPREV), app);
            // A desktop replacement's layer sits on Explorer: go above it.
            let layer = window(null_mut());
            DestroyWindow(layer);
            let layer = window(parent);
            SetWindowPos(layer, app, 0, 0, 0, 0, flags);
            SetWindowPos(panel, layer, 0, 0, 0, 0, flags);
            assert_eq!(GetWindow(panel, GW_HWNDPREV), layer);
            anchor_over(host, &[panel], |h| h == layer);
            assert_eq!(GetWindow(panel, GW_HWNDNEXT), layer);
            assert_eq!(GetWindow(panel, GW_HWNDPREV), app);
            DestroyWindow(parent);
        }
    }
}
