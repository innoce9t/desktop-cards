//! Blend the desktop without changing Explorer's icon settings or files.
use super::*;
use options::Options;
use std::cell::Cell;
thread_local! {
    static VEIL: Cell<HWND> = const {Cell::new(null_mut())};
}
fn level(o: &Options, fence: bool, excluded: bool, hover: bool, active: bool) -> u8 {
    if !o.chameleon
        || excluded
        || (o.reveal_desktop && active)
        || (fence && (o.blend_scope == 2 || (o.reveal_hover && hover)))
        || (!fence && o.blend_scope == 1)
    {
        100
    } else {
        o.blend_opacity.min(100)
    }
}
pub unsafe fn visibility(p: &Panel) -> u8 {
    if hiding::peeking() || fade::held(p.hw) || IsWindowVisible(p.edit) != 0 {
        return 100;
    }
    level(
        &options::get(),
        true,
        p.g.extra.skip_chameleon,
        fade::hot(p.hw),
        hiding::away().is_none(),
    )
}
/// Cache a second set in the same image list. The original indexes and any
/// privacy covers remain valid when the pointer crosses a fence.
const OFFSET: &str = "MyFencesTintOffset";
pub unsafe fn reset(h: HWND) {
    RemovePropW(h, w(OFFSET).as_ptr());
}
pub unsafe fn prepare(p: &Panel) {
    let key = w(OFFSET);
    let images = SendMessageW(p.list, LVM_GETIMAGELIST, LVSIL_NORMAL as _, 0);
    if images == 0 {
        return;
    }
    let old = RemovePropW(p.hw, key.as_ptr()) as i32;
    if old > 0 {
        ImageList_SetImageCount(images, (old + 1) as u32);
    }
    let o = options::get();
    if !o.chameleon || o.blend_scope == 2 || p.g.extra.skip_chameleon || o.blend_opacity >= 100 {
        return;
    }
    let count = ImageList_GetImageCount(images) - 1;
    if count <= 0 {
        return;
    }
    let mut size = 0;
    let mut height = 0;
    ImageList_GetIconSize(images, &mut size, &mut height);
    let rgb = wallpaper::behind(p.hw);
    // Lift dark samples so the icon silhouette stays readable.
    let channel = |shift: u32| 112 + ((rgb >> shift) & 255) * 143 / 255;
    let tint = channel(16) << 16 | channel(8) << 8 | channel(0);
    for i in 1..=count {
        let source = ImageList_GetIcon(images, i, ILD_TRANSPARENT);
        if source.is_null() {
            break;
        }
        let icon = style::recolor(source, size, tint);
        DestroyIcon(source);
        if icon.is_null() {
            break;
        }
        let index = ImageList_ReplaceIcon(images, -1, icon);
        DestroyIcon(icon);
        if index != i + count {
            break;
        }
    }
    if ImageList_GetImageCount(images) == 2 * count + 1 {
        SetPropW(p.hw, key.as_ptr(), count as usize as _);
    } else {
        ImageList_SetImageCount(images, (count + 1) as _);
    }
}
pub unsafe fn offset(p: &Panel) -> i32 {
    if visibility(p) < 100 {
        GetPropW(p.hw, w(OFFSET).as_ptr()) as i32
    } else {
        0
    }
}
pub unsafe fn repaint(p: &Panel) {
    prepare(p);
    privacy::update(p);
    style::update(p);
    InvalidateRect(p.hw, null(), 1);
}
/// Place a click-through copy of the Windows wallpaper immediately above
/// Explorer, below every fence and ordinary application. No Explorer mutation.
unsafe extern "system" fn paint(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if PaintDesktop(dc) == 0 {
                ShowWindow(h, SW_HIDE);
            }
            EndPaint(h, &ps);
            0
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            InvalidateRect(h, null(), 1);
            0
        }
        WM_DESTROY => {
            VEIL.set(null_mut());
            0
        }
        _ => DefWindowProcW(h, msg, a, b),
    }
}
pub unsafe fn clear() {
    let h = VEIL.replace(null_mut());
    if !h.is_null() {
        DestroyWindow(h);
    }
}
pub unsafe fn tick(host: HWND) {
    let level = level(
        &options::get(),
        false,
        false,
        false,
        hiding::away().is_none(),
    );
    if level == 100
        || hiding::peeking()
        || host.is_null()
        || IsWindowVisible(host) == 0
        || FindWindowExW(host, null_mut(), w("SHELLDLL_DefView").as_ptr(), null()).is_null()
    {
        clear();
        return;
    }
    let mut h = VEIL.get();
    let mut rect = RECT::default();
    if GetWindowRect(host, &mut rect) == 0 {
        clear();
        return;
    }
    if h.is_null() {
        let class = w("MyFencesWallpaper");
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(paint),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        h = CreateWindowExW(
            WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            null(),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        VEIL.set(h);
    }
    let above = GetWindow(host, GW_HWNDPREV);
    // Never join the topmost band, even when there are no ordinary windows.
    let after = if GetWindowLongPtrW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
        HWND_TOP
    } else {
        above
    };
    let mut current = RECT::default();
    GetWindowRect(h, &mut current);
    let changed = (current.left, current.top, current.right, current.bottom)
        != (rect.left, rect.top, rect.right, rect.bottom);
    let alpha = ((100 - level) as u32 * 255 / 100) as u8;
    let mut existing = 0;
    if GetLayeredWindowAttributes(h, null_mut(), &mut existing, null_mut()) == 0
        || existing != alpha
    {
        SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA);
    }
    if above != h || changed || IsWindowVisible(h) == 0 {
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | if above == h { SWP_NOZORDER } else { 0 };
        if SetWindowPos(
            h,
            after,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            flags,
        ) == 0
        {
            clear();
        } else if changed {
            InvalidateRect(h, null(), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_and_reveals() {
        let mut o = Options {
            chameleon: true,
            ..Default::default()
        };
        assert_eq!(level(&o, true, false, false, false), 40);
        assert_eq!(level(&o, true, true, false, false), 100);
        assert_eq!(level(&o, true, false, true, false), 100);
        assert_eq!(level(&o, false, false, false, true), 100);
        o.reveal_hover = false;
        o.reveal_desktop = false;
        assert_eq!(level(&o, true, false, true, true), 40);
        o.blend_scope = 1;
        assert_eq!(level(&o, false, false, false, false), 100);
        o.blend_scope = 2;
        assert_eq!(level(&o, true, false, false, false), 100);
        assert_eq!(level(&o, false, false, false, false), 40);
    }
}
