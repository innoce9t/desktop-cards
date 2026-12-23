//! Stacks: drop a fence on another fence's title and they become tabs of one
//! fence. Each tab stays a whole fence (its own name, files or folder, look);
//! only the one in front is on screen, and every tab shares its place.
use super::*;
use std::{cell::Cell, collections::BTreeMap};

/// Hover ids for tabs start here; tab k is TAB + k.
pub const TAB: u8 = 16;
/// Menu command: take this tab out of its stack. (900 to 939 are workspaces.)
pub const TAKE_OUT: i32 = 950;

thread_local! {
    /// The fence whose title the dragged fence would join if dropped now.
    static TARGET: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// The fences in `g`'s stack, in order, `g` included; empty when not stacked.
fn members(g: &Group) -> Vec<Panel> {
    if g.extra.stack == 0 {
        return vec![];
    }
    PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| p.g.extra.stack == g.extra.stack)
            .cloned()
            .collect()
    })
}
pub fn stacked(g: &Group) -> bool {
    g.extra.stack != 0
}

/// Tabs share one place on the desktop, and what goes with it.
fn share(from: &Group, to: &mut Group) {
    to.bounds = from.bounds;
    to.collapsed = from.collapsed;
    to.extra.dock = from.extra.dock;
    to.extra.locked = from.extra.locked;
    to.extra.everywhere = from.extra.everywhere;
    to.extra.keep = from.extra.keep;
}
/// Tidy the fences on screen; part of every save.
pub fn sync() {
    if PANELS.with_borrow(|v| v.iter().all(|p| !stacked(&p.g))) {
        return;
    }
    let mut all = work::groups();
    tidy(&mut all);
    PANELS.with_borrow_mut(|v| v.iter_mut().zip(all).for_each(|(p, g)| p.g = g));
}
/// Make every stack whole: exactly one tab in front, every tab in its place,
/// and no stack of one.
pub fn tidy(groups: &mut [Group]) {
    let mut stacks: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (i, g) in groups.iter_mut().enumerate() {
        if g.extra.stack == 0 {
            g.extra.behind = false;
        } else {
            stacks.entry(g.extra.stack).or_default().push(i);
        }
    }
    for list in stacks.into_values() {
        if list.len() < 2 {
            for i in list {
                groups[i].extra.stack = 0;
                groups[i].extra.behind = false;
            }
            continue;
        }
        let front = list
            .iter()
            .copied()
            .find(|&i| !groups[i].extra.behind)
            .unwrap_or(list[0]);
        let first = groups[front].clone();
        for i in list {
            let g = &mut groups[i];
            g.extra.behind = i != front;
            share(&first, g);
        }
    }
}

/// Each tab's fence and its left and right edge in the title row.
pub fn tabs(p: &Panel, width: i32) -> Vec<(HWND, i32, i32)> {
    let all = members(&p.g);
    if all.len() < 2 {
        return vec![];
    }
    let left = if browse::inside(p.hw) { 40 } else { 8 };
    // Room for the menu button, and the magnifier on folder fences.
    let right = width - if work::tab(&p.g).is_some() { 78 } else { 46 };
    let each = ((right - left) / all.len() as i32).max(1);
    all.iter()
        .enumerate()
        .map(|(k, q)| (q.hw, left + k as i32 * each, left + (k as i32 + 1) * each))
        .collect()
}

/// Draw the tabs in place of the name. The one in front is on a pill.
pub unsafe fn paint(dc: HDC, h: HWND, p: &Panel, width: i32, ink: &fluent::Ink) -> bool {
    let tabs = tabs(p, width);
    if tabs.is_empty() {
        return false;
    }
    let covered = privacy::covered(h)[2];
    let hovered = HOVER.get();
    for (k, (tab, left, right)) in tabs.into_iter().enumerate() {
        let pill = RECT {
            left: left + 2,
            top: 9,
            right: right - 2,
            bottom: 37,
        };
        let front = tab == h;
        let hot = hovered == (h, TAB + k as u8);
        if front {
            fluent::round_rect(dc, pill, 6, Some(ink.selected), None);
        }
        let name = match get(tab) {
            _ if covered => privacy::COVER.to_string(),
            Some(q) => q.g.name,
            None => String::new(),
        };
        let text = RECT {
            left: pill.left + 8,
            right: pill.right - 6,
            ..pill
        };
        let color = if front || hot {
            ink.text
        } else {
            ink.secondary
        };
        fluent::text(dc, &name, color, text, DT_LEFT);
    }
    true
}

/// The tab under `x`, as a hover id, or 0.
pub fn hit(p: &Panel, width: i32, x: i32) -> u8 {
    tabs(p, width)
        .iter()
        .position(|&(_, l, r)| (l..r).contains(&x))
        .map_or(0, |k| TAB + k as u8)
}

/// A press on tab `k`. False when it is the tab in front, which works like
/// any title: drag to move the stack.
pub unsafe fn press(h: HWND, width: i32, k: usize) -> bool {
    let Some(p) = get(h) else { return false };
    let Some(&(tab, ..)) = tabs(&p, width).get(k) else {
        return false;
    };
    if tab == h {
        return false;
    }
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    if !p.g.extra.locked && DragDetect(h, pt) != 0 {
        pull(tab);
    } else {
        switch(h, tab);
    }
    true
}

/// Bring tab `to` to the front of the stack in place of `from`.
pub unsafe fn switch(from: HWND, to: HWND) {
    let Some(a) = get(from) else { return };
    PANELS.with_borrow_mut(|v| {
        for p in v.iter_mut() {
            if p.hw == to {
                p.g.extra.behind = false;
                share(&a.g, &mut p.g);
            } else if p.hw == from {
                p.g.extra.behind = true;
            }
        }
    });
    save();
    refresh(to);
    let Some(b) = get(to) else { return };
    tools::position(&b);
    // In the same place in the stacking order, then the old tab goes.
    SetWindowPos(
        to,
        from,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    if hiding::shows(&b.g) {
        ShowWindow(to, SW_SHOWNOACTIVATE);
        fade::start(to);
    }
    ShowWindow(from, SW_HIDE);
    if options::get().chameleon {
        chameleon::repaint(&b);
    }
    InvalidateRect(to, null(), 0);
}

/// Take `h` out of its stack. If it was in front, the next tab takes its
/// place. It is left hidden; the caller puts it somewhere.
pub unsafe fn leave(h: HWND) {
    let Some(p) = get(h) else { return };
    let id = p.g.extra.stack;
    if id == 0 {
        return;
    }
    if !p.g.extra.behind
        && let Some(next) = members(&p.g).iter().find(|q| q.hw != h)
    {
        switch(h, next.hw);
    }
    let rest = members(&p.g);
    // Saving also ends a stack of one.
    change(h, |g| {
        g.extra.stack = 0;
        g.extra.behind = false;
    });
    for q in rest {
        InvalidateRect(q.hw, null(), 0);
    }
}

/// Show `h`, out of a stack, at `bounds`.
unsafe fn place(h: HWND, bounds: [i32; 4]) {
    change(h, |g| g.bounds = work::monitor_bounds(bounds));
    let Some(p) = get(h) else { return };
    tools::position(&p);
    if hiding::shows(&p.g) {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    refresh(h);
}

/// A tab dragged off the title: it leaves the stack and follows the pointer.
unsafe fn pull(h: HWND) {
    leave(h);
    let Some(p) = get(h) else { return };
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let [_, _, width, height] = p.g.bounds;
    let x = pt.x - fluent::scale(40).min(width / 2);
    place(h, [x, pt.y - 22, width, height]);
    SetForegroundWindow(h);
    let at = ((pt.y as u16 as isize) << 16) | pt.x as u16 as isize;
    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as _, at);
}

/// The menu's Take out of stack: the tab lands beside the stack.
pub unsafe fn take_out(h: HWND) {
    let Some(p) = get(h) else { return };
    let [x, y, width, height] = p.g.bounds;
    leave(h);
    place(h, [x + 32, y + 32, width, height]);
}

/// Put `h` (and the stack it is in front of) into `target`'s stack, in front.
pub unsafe fn join(h: HWND, target: HWND) {
    let (Some(a), Some(b)) = (get(h), get(target)) else {
        return;
    };
    if h == target || (stacked(&a.g) && a.g.extra.stack == b.g.extra.stack) {
        return;
    }
    let id = if stacked(&b.g) {
        b.g.extra.stack
    } else {
        work::new_id()
    };
    let (old, theirs) = (a.g.extra.stack, b.g.extra.stack);
    let hide = PANELS.with_borrow_mut(|v| {
        let mut hide = vec![];
        for p in v.iter_mut() {
            let mine = p.hw == h || (old != 0 && p.g.extra.stack == old);
            let joined = p.hw == target || (theirs != 0 && p.g.extra.stack == theirs);
            if mine || joined {
                p.g.extra.stack = id;
                p.g.extra.behind = p.hw != h;
                share(&b.g, &mut p.g);
                // The tabs are in the title, so a stack always has one.
                if p.g.extra.title == 2 {
                    p.g.extra.title = 0;
                }
                if p.hw != h {
                    hide.push(p.hw);
                }
            }
        }
        hide
    });
    save();
    if let Some(p) = get(h) {
        tools::position(&p);
        SetWindowPos(
            h,
            target,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        if options::get().chameleon {
            chameleon::repaint(&p);
        }
    }
    for other in hide {
        ShowWindow(other, SW_HIDE);
    }
    InvalidateRect(h, null(), 0);
}

/// While `h` is dragged: the fence whose title is under the pointer lights up.
pub unsafe fn moving(h: HWND) {
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    aim(h, pt);
}
pub unsafe fn aim(h: HWND, pt: POINT) {
    let found = if select::picked(h) {
        null_mut()
    } else {
        let id = get(h).map_or(0, |p| p.g.extra.stack);
        PANELS.with_borrow(|v| {
            v.iter()
                .filter(|p| p.hw != h && (id == 0 || p.g.extra.stack != id))
                .filter(|p| IsWindowVisible(p.hw) != 0)
                .find(|p| {
                    let mut r = RECT::default();
                    GetWindowRect(p.hw, &mut r);
                    (r.left..r.right).contains(&pt.x) && (r.top..r.top + 46).contains(&pt.y)
                })
                .map_or(null_mut(), |p| p.hw)
        })
    };
    let old = TARGET.replace(found);
    if old != found {
        for w in [old, found] {
            if !w.is_null() {
                InvalidateRect(w, null(), 0);
            }
        }
    }
}
/// The drag of `h` ended: join the fence it was dropped on, if any.
pub unsafe fn dropped(h: HWND) -> bool {
    let target = TARGET.replace(null_mut());
    if target.is_null() {
        return false;
    }
    InvalidateRect(target, null(), 0);
    join(h, target);
    true
}
/// Whether `h` is the fence a drop would join, to show it.
pub fn target(h: HWND) -> bool {
    !h.is_null() && TARGET.get() == h
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Saves what a stack looks like: MF_PICTURE is the .bmp to write.
    #[test]
    #[ignore]
    fn picture() {
        unsafe {
            let Some(out) = std::env::var_os("MF_PICTURE") else {
                return;
            };
            use windows_sys::Win32::Graphics::GdiPlus::*;
            let mut token = 0;
            let startup = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            GdiplusStartup(&mut token, &startup, null_mut());
            InitCommonControls();
            let class = w("MyFencesPanel");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: class.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            for name in ["Projects", "Invoices", "Screenshots"] {
                let mut g = Group::plain(0);
                g.name = name.into();
                g.add(r"C:\Windows\notepad.exe".into());
                create(g);
            }
            let all = PANELS.with_borrow(|v| v.iter().map(|p| p.hw).collect::<Vec<_>>());
            join(all[1], all[0]);
            join(all[2], all[1]);
            switch(all[2], all[1]);
            HOVER.set((all[1], TAB + 2));
            fade::hold(all[1]);
            if let Some(folder) = std::env::var_os("MF_FOLDER").and_then(|f| f.into_string().ok()) {
                tools::set_folder(all[1], Some(folder.clone()));
                remote::tests::wait(|| remote::status(&folder) != remote::Status::Connecting);
                refresh(all[1]);
            }
            let mut r = RECT::default();
            GetClientRect(all[1], &mut r);
            let (wide, high) = (r.right, r.bottom);
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: wide,
                biHeight: -high,
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bmp);
            InvalidateRect(all[1], null(), 0);
            UpdateWindow(all[1]);
            let from = GetDC(all[1]);
            BitBlt(dc, 0, 0, wide, high, from, 0, 0, SRCCOPY);
            ReleaseDC(all[1], from);
            GdiFlush();
            let size = (wide * high * 4) as usize;
            let mut file = b"BM".to_vec();
            file.extend((54 + size as u32).to_le_bytes());
            file.extend([0; 4]);
            file.extend(54u32.to_le_bytes());
            let head = &info.bmiHeader as *const _ as *const u8;
            file.extend(std::slice::from_raw_parts(head, 40));
            file.extend(std::slice::from_raw_parts(bits as *const u8, size));
            fs::write(out, file).unwrap();
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            fade::hold(null_mut());
            tray(all[0], NIM_DELETE);
            PANELS.with_borrow_mut(|v| v.clear());
            for h in all {
                DestroyWindow(h);
            }
            let _ = fs::remove_file(layout());
        }
    }
    #[test]
    fn tidy_stacks() {
        let mut gs: Vec<Group> = (0..5).map(Group::plain).collect();
        for g in &mut gs[0..3] {
            g.extra.stack = 7;
            g.extra.behind = true;
        }
        gs[1].bounds = [5, 5, 300, 200];
        gs[3].extra.stack = 9;
        gs[4].extra.behind = true;
        tidy(&mut gs);
        // All behind: the first comes to the front, and the others share its place.
        assert!(!gs[0].extra.behind && gs[1].extra.behind && gs[2].extra.behind);
        assert_eq!(gs[1].bounds, gs[0].bounds);
        // A stack of one is no stack; outside a stack nothing is behind.
        assert_eq!(gs[3].extra.stack, 0);
        assert!(!gs[4].extra.behind);
        gs[2].extra.behind = false;
        gs[0].extra.behind = true;
        tidy(&mut gs);
        assert!(gs[0].extra.behind && !gs[2].extra.behind);
    }
}
