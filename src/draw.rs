//! Desktop gestures: right-drag to draw a group, left-drag over groups to
//! pick them, double-click to hide all.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::System::{
    Diagnostics::Debug::WriteProcessMemory,
    Memory::*,
    Threading::{GetCurrentThreadId, OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_WRITE},
};

pub const MESSAGE: u32 = WM_APP + 20;
const CREATE: usize = 1;
const CLICK: usize = 2;
const HIDE: usize = 3;
const PICK: usize = 4;
const UNPICK: usize = 5;
/// Marks the right click we replay, so the hook lets it through.
const REPLAY: usize = 0x4D_46_45_4E;

#[derive(Clone, Copy, PartialEq)]
enum Press {
    None,
    Right(i32, i32, bool),
    Manual(i32, i32, bool),
    /// Explorer draws its own rectangle; only its corners matter here.
    Pick(i32, i32),
}

thread_local! {
    static PRESS: Cell<Press> = const { Cell::new(Press::None) };
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static LAST_CLICK: Cell<(u32, i32, i32)> = const { Cell::new((0, 0, 0)) };
    static RECTANGLE: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    static OVERLAY: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub unsafe fn init() {
    let class = w("MyFencesOverlay");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: GetModuleHandleW(null()),
        hbrBackground: CreateSolidBrush(0xa8a8a8),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
    SetWindowsHookExW(WH_MOUSE_LL, Some(hook), GetModuleHandleW(null()), 0);
}

/// Arm a one-off draw with the left button (menu item and Ctrl+Alt+D).
pub fn begin() {
    ARMED.set(true)
}

unsafe fn class_of(h: HWND) -> String {
    let mut buf = [0; 64];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 64);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// True when the point is on the desktop background, not on an icon or a window.
unsafe fn empty_desktop(point: POINT) -> bool {
    let h = WindowFromPoint(point);
    match class_of(h).as_str() {
        "WorkerW" | "Progman" | "SHELLDLL_DefView" => true,
        "SysListView32" if class_of(GetParent(h)) == "SHELLDLL_DefView" => !on_icon(h, point),
        // A desktop replacement covers Explorer. Ask Explorer's icons underneath.
        _ if actions::desktop_layer(GetAncestor(h, GA_ROOT)) => {
            let view = FindWindowExW(
                actions::desktop_host(),
                null_mut(),
                w("SHELLDLL_DefView").as_ptr(),
                null(),
            );
            let list = FindWindowExW(view, null_mut(), w("SysListView32").as_ptr(), null());
            IsWindowVisible(list) == 0 || !on_icon(list, point)
        }
        _ => false,
    }
}

/// The desktop list view lives in Explorer, so the hit-test struct must too.
/// Any failure reports "on an icon", which leaves the click to Explorer.
unsafe fn on_icon(list: HWND, mut point: POINT) -> bool {
    ScreenToClient(list, &mut point);
    let mut pid = 0;
    GetWindowThreadProcessId(list, &mut pid);
    let process = OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_WRITE, 0, pid);
    if process.is_null() {
        return true;
    }
    let info = LVHITTESTINFO {
        pt: point,
        ..Default::default()
    };
    let size = size_of::<LVHITTESTINFO>();
    let remote = VirtualAllocEx(
        process,
        null(),
        size,
        MEM_COMMIT | MEM_RESERVE,
        PAGE_READWRITE,
    );
    let mut hit = true;
    if !remote.is_null() {
        let mut result = 0usize;
        if WriteProcessMemory(process, remote, &info as *const _ as _, size, null_mut()) != 0
            && SendMessageTimeoutW(
                list,
                LVM_HITTEST,
                0,
                remote as isize,
                SMTO_ABORTIFHUNG,
                100,
                &mut result,
            ) != 0
        {
            hit = result as i32 >= 0;
        }
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
    }
    CloseHandle(process);
    hit
}

fn rectangle(x: i32, y: i32, to: POINT) -> [i32; 4] {
    [x.min(to.x), y.min(to.y), (to.x - x).abs(), (to.y - y).abs()]
}

unsafe fn outline(r: [i32; 4]) {
    let mut h = OVERLAY.get();
    if h.is_null() {
        h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w("MyFencesOverlay").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        SetLayeredWindowAttributes(h, 0, 90, LWA_ALPHA);
        OVERLAY.set(h);
    }
    SetWindowPos(
        h,
        HWND_TOPMOST,
        r[0],
        r[1],
        r[2],
        r[3],
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

unsafe fn post(kind: usize) {
    PostThreadMessageW(GetCurrentThreadId(), MESSAGE, kind, 0);
}

unsafe fn moved(x: i32, y: i32, to: POINT) -> bool {
    (to.x - x).abs() > GetSystemMetrics(SM_CXDRAG) * 3
        || (to.y - y).abs() > GetSystemMetrics(SM_CYDRAG) * 3
}

/// Returns true when the event must not reach the desktop.
unsafe fn mouse(msg: u32, data: &MSLLHOOKSTRUCT) -> bool {
    let p = data.pt;
    let gestures = work::BOOK.with_borrow(|b| b.gestures);
    if msg == WM_MOUSEMOVE {
        crate::fade::moved(p);
    }
    match msg {
        WM_RBUTTONDOWN if gestures && empty_desktop(p) => {
            PRESS.set(Press::Right(p.x, p.y, false));
            return true;
        }
        WM_LBUTTONDOWN if ARMED.get() => {
            PRESS.set(Press::Manual(p.x, p.y, false));
            return true;
        }
        WM_LBUTTONDOWN if gestures && empty_desktop(p) => {
            PRESS.set(Press::Pick(p.x, p.y));
            let (time, x, y) = LAST_CLICK.get();
            if data.time.wrapping_sub(time) <= GetDoubleClickTime()
                && (p.x - x).abs() <= GetSystemMetrics(SM_CXDOUBLECLK)
                && (p.y - y).abs() <= GetSystemMetrics(SM_CYDOUBLECLK)
            {
                LAST_CLICK.set((0, 0, 0));
                post(HIDE);
            } else {
                LAST_CLICK.set((data.time, p.x, p.y));
            }
        }
        WM_MOUSEMOVE => match PRESS.get() {
            Press::Right(x, y, drawn) if drawn || moved(x, y, p) => {
                PRESS.set(Press::Right(x, y, true));
                outline(rectangle(x, y, p));
            }
            Press::Manual(x, y, drawn) if drawn || moved(x, y, p) => {
                PRESS.set(Press::Manual(x, y, true));
                outline(rectangle(x, y, p));
            }
            _ => {}
        },
        WM_RBUTTONUP | WM_LBUTTONUP => {
            let (x, y, drawn, right) = match PRESS.get() {
                Press::Right(x, y, d) if msg == WM_RBUTTONUP => (x, y, d, true),
                Press::Manual(x, y, d) if msg == WM_LBUTTONUP => (x, y, d, false),
                Press::Pick(x, y) if msg == WM_LBUTTONUP => {
                    PRESS.set(Press::None);
                    if moved(x, y, p) {
                        RECTANGLE.set(rectangle(x, y, p));
                        post(PICK);
                    } else if select::any() {
                        post(UNPICK);
                    }
                    return false;
                }
                _ => return false,
            };
            PRESS.set(Press::None);
            ARMED.set(false);
            if !OVERLAY.get().is_null() {
                ShowWindow(OVERLAY.get(), SW_HIDE);
            }
            if drawn {
                RECTANGLE.set(rectangle(x, y, p));
                post(CREATE);
            } else if right {
                post(CLICK);
            }
            return true;
        }
        _ => {}
    }
    false
}

unsafe extern "system" fn hook(code: i32, a: WPARAM, b: LPARAM) -> LRESULT {
    if code >= 0 {
        let data = &*(b as *const MSLLHOOKSTRUCT);
        if data.dwExtraInfo != REPLAY {
            // Hook coordinates are physical; match them while hit testing.
            let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let swallow = mouse(a as u32, data);
            SetThreadDpiAwarenessContext(old);
            if swallow {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, a, b)
}

/// Runs on the message loop, outside the time-limited hook.
pub unsafe fn handle(kind: usize) {
    match kind {
        CREATE => {
            let [x, y, width, height] = RECTANGLE.get();
            let mut g = Group::new(PANELS.with_borrow(|v| v.len()) as i32);
            g.bounds = work::monitor_bounds([x, y, width, height]);
            if hiding::gone() {
                work::hide();
            }
            create(g);
            save();
            if let Some(h) = PANELS.with_borrow(|v| v.last().map(|p| p.hw)) {
                SetForegroundWindow(h);
                rename(h);
            }
        }
        CLICK => {
            let button = |flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: flags,
                        dwExtraInfo: REPLAY,
                        ..Default::default()
                    },
                },
            };
            // With swapped buttons the logical right click is the physical left one.
            let flags = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]
            } else {
                [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP]
            };
            let events = flags.map(button);
            SendInput(2, events.as_ptr(), size_of::<INPUT>() as _);
        }
        HIDE => work::hide(),
        PICK => select::pick(RECTANGLE.get()),
        UNPICK => select::clear(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Read-only hit tests against the real desktop. Needs visible icons.
    #[test]
    #[ignore]
    fn live_desktop_icons() {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut list = null_mut();
            let mut host = FindWindowW(w("Progman").as_ptr(), null());
            loop {
                let view = FindWindowExW(host, null_mut(), w("SHELLDLL_DefView").as_ptr(), null());
                if !view.is_null() {
                    list = FindWindowExW(view, null_mut(), w("SysListView32").as_ptr(), null());
                    break;
                }
                host = FindWindowExW(null_mut(), host, w("WorkerW").as_ptr(), null());
                if host.is_null() {
                    break;
                }
            }
            assert!(!list.is_null(), "no desktop list view");
            let mut r = RECT::default();
            GetWindowRect(list, &mut r);
            let (mut icons, mut empty) = (0, 0);
            for y in (r.top..r.bottom).step_by(40) {
                for x in (r.left..r.right).step_by(40) {
                    if on_icon(list, POINT { x, y }) {
                        icons += 1
                    } else {
                        empty += 1
                    }
                }
            }
            println!("{icons} points on icons, {empty} on empty desktop");
            assert!(icons > 0 && empty > 0);
        }
    }
    #[test]
    fn drag_in_any_direction() {
        assert_eq!(
            rectangle(100, 100, POINT { x: 40, y: 160 }),
            [40, 100, 60, 60]
        );
    }
}
