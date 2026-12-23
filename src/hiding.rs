//! Hiding fences and loose icons, Peek (fences above open windows for a
//! moment), hiding an unused desktop, and noticing when another app is in
//! front.
use super::*;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{Registry::*, SystemInformation::GetTickCount};
use work::HIDDEN;

thread_local! {
    static ICONS_HIDDEN: Cell<bool> = const { Cell::new(false) };
    static PEEK: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The window that was in front before peeking.
    static BEFORE: Cell<HWND> = const { Cell::new(null_mut()) };
    static AWAY: Cell<bool> = const { Cell::new(false) };
    /// The desktop was last used at this time, with this input event.
    static USED: Cell<Option<(Instant, u32)>> = const { Cell::new(None) };
    static IDLE: Cell<bool> = const { Cell::new(false) };
}

/// Explorer's own "Show desktop icons" is off.
unsafe fn user_hides_icons() -> bool {
    let (mut value, mut n) = (0u32, 4u32);
    RegGetValueW(
        HKEY_CURRENT_USER,
        w(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced").as_ptr(),
        w("HideIcons").as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        &mut value as *mut _ as _,
        &mut n,
    );
    value != 0
}

/// Show or hide the icons Explorer draws on the desktop.
unsafe fn icons(show: bool) {
    if cfg!(test) {
        return;
    }
    let host = actions::desktop_host();
    let view = FindWindowExW(host, null_mut(), w("SHELLDLL_DefView").as_ptr(), null());
    let list = FindWindowExW(view, null_mut(), w("SysListView32").as_ptr(), null());
    ICONS_HIDDEN.set(!show);
    if !list.is_null() && (!show || !user_hides_icons()) {
        ShowWindowAsync(list, if show { SW_SHOWNA } else { SW_HIDE });
    }
}

/// Never leave the icons hidden behind: on exit, and at the start in case the
/// app was stopped while they were.
pub unsafe fn restore_icons() {
    icons(true);
}

/// The fences are hidden, not only the icons.
pub fn gone() -> bool {
    HIDDEN.get() && options::get().hide != 1
}
/// Whether a fence is meant to be on screen.
pub fn shows(g: &Group) -> bool {
    !g.extra.behind && (!gone() || g.extra.keep)
}

/// Bring every fence and the icons in line with HIDDEN and the options.
pub unsafe fn apply() {
    let what = options::get().hide;
    let hidden = HIDDEN.get();
    if PEEK.get().is_none() {
        for p in PANELS.with_borrow(|v| v.clone()) {
            let show = shows(&p.g);
            if (IsWindowVisible(p.hw) != 0) != show {
                ShowWindow(p.hw, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
    let hide = hidden && what != 0;
    if hide != ICONS_HIDDEN.get() {
        icons(!hide);
    }
}

pub unsafe fn set(hide: bool) {
    end_peek();
    IDLE.set(false);
    // Asking for the fences counts as using the desktop.
    USED.set(None);
    HIDDEN.set(hide);
    apply();
    let saved = work::BOOK.with_borrow_mut(|b| std::mem::replace(&mut b.hidden, hide) == hide);
    if !saved {
        work::flush();
    }
    chip::update();
}

/// Fences above everything until you pick something, press Esc or go to
/// another window.
pub unsafe fn peek() {
    if PEEK.get().is_some() {
        return end_peek();
    }
    chameleon::clear();
    PEEK.set(Some(Instant::now()));
    BEFORE.set(GetForegroundWindow());
    let all = PANELS.with_borrow(|v| {
        v.iter()
            .filter(|p| !p.g.extra.behind)
            .map(|p| p.hw)
            .collect::<Vec<_>>()
    });
    for &h in &all {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, flags);
        fade::start(h);
    }
    if let Some(&h) = all.first() {
        SetForegroundWindow(h);
    }
}
pub fn peeking() -> bool {
    PEEK.get().is_some()
}
pub unsafe fn end_peek() {
    if PEEK.take().is_none() {
        return;
    }
    for p in PANELS.with_borrow(|v| v.clone()) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(p.hw, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
    }
    apply();
    actions::lower();
    USED.set(None);
    let front = GetForegroundWindow();
    if PANELS.with_borrow(|v| v.iter().any(|p| p.hw == front)) && IsWindow(BEFORE.get()) != 0 {
        SetForegroundWindow(BEFORE.get());
    }
    for h in PANELS.with_borrow(|v| v.iter().map(|p| p.hw).collect::<Vec<_>>()) {
        fade::start(h);
    }
}

unsafe fn ours(h: HWND) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    pid == std::process::id()
}
/// The desktop, something that covers it, or one of our windows.
unsafe fn desktop(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    let mut buf = [0; 16];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 16);
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    matches!(class.as_str(), "WorkerW" | "Progman" | "Shell_TrayWnd")
        || ours(h)
        || actions::desktop_layer(h)
}

/// Visibility in percent while another app is in front, if that is the case.
pub fn away() -> Option<u8> {
    (AWAY.get() && PEEK.get().is_none()).then(|| options::get().away)
}

pub unsafe fn tick() {
    let front = GetForegroundWindow();
    if let Some(since) = PEEK.get()
        && since.elapsed() > Duration::from_millis(700)
        && !ours(front)
    {
        end_peek();
    }
    // Between two windows there may be none in front; wait for the next one.
    if !front.is_null() {
        let away = !desktop(front);
        if away != AWAY.get() {
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor) != 0 {
                fade::moved(cursor);
            }
        }
        if AWAY.replace(away) != away && (options::get().away < 100 || options::get().chameleon) {
            for h in PANELS.with_borrow(|v| v.iter().map(|p| p.hw).collect::<Vec<_>>()) {
                fade::start(h);
            }
        }
    }
    let minutes = options::get().idle;
    if minutes == 0 && !IDLE.get() {
        USED.set(None);
        return;
    }
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as _,
        dwTime: GetTickCount(),
    };
    GetLastInputInfo(&mut input);
    let mut at = POINT::default();
    GetCursorPos(&mut at);
    let (since, seen) = USED.get().unwrap_or((Instant::now(), input.dwTime));
    let used = input.dwTime != seen && desktop(GetAncestor(WindowFromPoint(at), GA_ROOT));
    USED.set(Some((
        if used { Instant::now() } else { since },
        input.dwTime,
    )));
    let peek = PEEK.get().is_some();
    match idle(
        used,
        since.elapsed(),
        minutes,
        HIDDEN.get() || peek,
        IDLE.get(),
    ) {
        Some(true) => {
            HIDDEN.set(true);
            IDLE.set(true);
            apply();
            chip::update();
        }
        Some(false) => set(false),
        None => {}
    }
}

/// Hide the unused desktop (true), bring it back (false), or leave it.
/// `unused` is how long ago it was last used, `by_us` that it was hidden here.
fn idle(used: bool, unused: Duration, minutes: u16, hidden: bool, by_us: bool) -> Option<bool> {
    if used {
        return by_us.then_some(false);
    }
    let limit = Duration::from_secs(60 * minutes as u64);
    (!hidden && minutes > 0 && unused > limit).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_when_unused() {
        let after = |s| Duration::from_secs(s);
        assert_eq!(idle(false, after(59), 1, false, false), None);
        assert_eq!(idle(false, after(61), 1, false, false), Some(true));
        // Off, already hidden, or in use.
        assert_eq!(idle(false, after(9999), 0, false, false), None);
        assert_eq!(idle(false, after(61), 1, true, false), None);
        assert_eq!(idle(true, after(61), 1, false, false), None);
        // Used again: only what was hidden for this reason comes back.
        assert_eq!(idle(true, after(61), 1, true, true), Some(false));
        assert_eq!(idle(true, after(61), 1, true, false), None);
    }
}
