use super::*;
use windows_sys::Win32::{Graphics::Dwm::*, System::Registry::*};

/// Brightness steps for glass, darkest first.
pub const BRIGHTNESS: [(u8, &str); 6] = [
    (0, "Darkest"),
    (20, "Darker"),
    (35, "Dark"),
    (50, "Medium"),
    (70, "Light"),
    (90, "Lightest"),
];
/// Frost steps for glass: no blur, Windows' blur, and Acrylic (blur and grain).
pub const FROST: [&str; 3] = ["Clear", "Soft blur", "Frosted"];
pub fn brightness(g: &Group) -> u8 {
    g.extra.brightness.unwrap_or(35)
}
pub fn frost(g: &Group) -> u8 {
    g.extra.frost.unwrap_or(2).min(2)
}
/// The group's color as 0xRRGGBB.
pub fn tint(g: &Group) -> u32 {
    if tools::light(g) {
        return 0xf4f4f4;
    }
    match g.tint {
        1 => 0x143a3c,
        2 => 0x35264f,
        3 => 0x2b2b2b,
        4 => 0x181f2c,
        5 => 0x000000,
        _ => 0x202020,
    }
}
/// The glass tint as 0xAABBGGRR: the group's color, lifted towards white and
/// laid on more thinly as brightness goes up.
pub fn glass_color(g: &Group) -> u32 {
    let b = brightness(g).min(100) as u32;
    let t = tint(g);
    let lift = |c: u32| c + (255 - c) * b * 2 / 500;
    let (r, gr, bl) = (lift(t >> 16 & 255), lift(t >> 8 & 255), lift(t & 255));
    let alpha = 240 - b * 190 / 100;
    alpha << 24 | bl << 16 | gr << 8 | r
}
/// The color glass has over `behind` (0xRRGGBB), as a COLORREF (0xBBGGRR).
pub fn over(g: &Group, behind: u32) -> u32 {
    let glass = glass_color(g);
    // Windows' soft blur shows the blurred wallpaper without our tint.
    let alpha = if frost(g) == 1 { 0 } else { glass >> 24 };
    let mix = |top: u32, under: u32| (top * alpha + under * (255 - alpha)) / 255;
    mix(glass >> 16 & 255, behind & 255) << 16
        | mix(glass >> 8 & 255, behind >> 8 & 255) << 8
        | mix(glass & 255, behind >> 16 & 255)
}
pub unsafe fn background(h: HWND, dc: HDC, rect: RECT, g: &Group) {
    if tools::native(h) {
        let brush = GetStockObject(BLACK_BRUSH);
        FillRect(dc, &rect, brush);
        return;
    }
    // A glass group that is fading is drawn flat in the color of its glass; without
    // glass (light theme), a solid surface.
    let owner = if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CHILD == 0 {
        h
    } else {
        GetParent(h)
    };
    let color = crate::fade::flat(owner).unwrap_or(tint(g).swap_bytes() >> 8);
    let brush = CreateSolidBrush(color);
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
}
pub unsafe fn update(p: &Panel) {
    tools::material(p);
    // The hairline is painted by the panel itself; no system border.
    let border = 0xfffffffeu32;
    let corner = match p.g.extra.corners {
        0 => 2,
        other => other,
    };
    for (attr, val) in [
        (DWMWA_BORDER_COLOR, border),
        (DWMWA_WINDOW_CORNER_PREFERENCE, corner),
    ] {
        DwmSetWindowAttribute(p.hw, attr as _, &val as *const _ as _, 4);
    }
    SetLayeredWindowAttributes(p.hw, 0, 255, LWA_ALPHA);
    crate::fade::settle(p);
    let mut r = RECT::default();
    GetClientRect(p.list, &mut r);
    let glass = tools::native(p.hw);
    SendMessageW(p.list, LVM_SETBKCOLOR, 0, if glass { 0 } else { 0x1c1c1c });
    if glass {
        // Black is transparent on glass, so the material shows behind icons.
        let none = LVBKIMAGEW {
            ulFlags: LVBKIF_SOURCE_NONE,
            ..Default::default()
        };
        SendMessageW(p.list, LVM_SETBKIMAGEW, 0, &none as *const _ as _);
    } else if !roll::rolled(p.hw, &p.g) && !p.shown.is_empty() && r.right > 0 && r.bottom > 0 {
        let screen = GetDC(p.list);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, r.right, r.bottom);
        let old = SelectObject(dc, bmp);
        background(p.list, dc, r, &p.g);
        SelectObject(dc, old);
        DeleteDC(dc);
        ReleaseDC(p.list, screen);
        let image = LVBKIMAGEW {
            ulFlags: LVBKIF_SOURCE_HBITMAP,
            hbm: bmp,
            ..Default::default()
        };
        if SendMessageW(p.list, LVM_SETBKIMAGEW, 0, &image as *const _ as _) == 0 {
            DeleteObject(bmp);
        }
    }
    InvalidateRect(p.hw, null(), 1);
}
pub unsafe fn icon_size(g: &Group) -> i32 {
    let mut size = 48u32;
    if g.size != 0 {
        size = g.size as u32
    } else {
        let mut bytes = 4;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(r"Software\Microsoft\Windows\Shell\Bags\1\Desktop").as_ptr(),
            w("IconSize").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut size as *mut _ as _,
            &mut bytes,
        );
    }
    (size.clamp(24, 128) * GetDpiForSystem() / 96) as i32
}
pub unsafe fn images(list: HWND, g: &Group) -> HIMAGELIST {
    let size = if g.extra.view == 0 {
        icon_size(g)
    } else {
        fluent::scale(20)
    };
    let icons = ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, 4, 8);
    let old = SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as _, icons);
    // The list and details views take the small list; it is the same one.
    SendMessageW(list, LVM_SETIMAGELIST, LVSIL_SMALL as _, icons);
    if old != 0 {
        ImageList_Destroy(old);
    }
    // Picture 0 covers an icon in privacy mode.
    let cover = picture(size, |x, y| {
        let edge = size as f32 * 0.14;
        let round = size as f32 * 0.2;
        let far = |v: i32| {
            let v = v as f32 + 0.5;
            (edge + round - v)
                .max(v - (size as f32 - edge - round))
                .max(0.)
        };
        let d = (far(x).powi(2) + far(y).powi(2)).sqrt();
        let alpha = ((round - d + 0.5).clamp(0., 1.) * 120.) as u32;
        alpha << 24 | 0x909090
    });
    ImageList_ReplaceIcon(icons, -1, cover);
    DestroyIcon(cover);
    let gap = g.extra.spacing.clamp(-12, 32);
    let spacing = (size + 44).max(92) + gap;
    SendMessageW(
        list,
        LVM_SETICONSPACING,
        0,
        (spacing | ((size + 52 + gap) << 16)) as _,
    );
    icons
}
/// An icon of `size` pixels; `f` gives each pixel as 0xAARRGGBB.
unsafe fn picture(size: i32, f: impl Fn(i32, i32) -> u32) -> HICON {
    let info = BITMAPINFO {
        bmiHeader: header(size),
        ..Default::default()
    };
    let mut bits = null_mut();
    let color = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mask = CreateBitmap(size, size, 1, 1, null());
    if !bits.is_null() {
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        for (i, p) in pixels.iter_mut().enumerate() {
            *p = f(i as i32 % size, i as i32 / size);
        }
    }
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color,
    });
    DeleteObject(color);
    DeleteObject(mask);
    icon
}
fn header(size: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as _,
        biWidth: size,
        biHeight: -size,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    }
}
/// Icon tints: the icon's light and dark in one color.
pub const TINTS: [(&str, u32); 8] = [
    ("Original colors", 0),
    ("Grey", 0xd8d8d8),
    ("Blue", 0x7ab8ff),
    ("Teal", 0x5fd9cf),
    ("Green", 0x8fdc8a),
    ("Violet", 0xb9a2ff),
    ("Amber", 0xffc766),
    ("Rose", 0xff9db5),
];
/// One pixel (premultiplied 0xAARRGGBB, as drawn) in `color`, straight alpha.
fn tinted(p: u32, color: u32) -> u32 {
    let alpha = p >> 24;
    if alpha == 0 {
        return 0;
    }
    let [r, g, b] = [p >> 16 & 255, p >> 8 & 255, p & 255];
    let light = ((r * 54 + g * 183 + b * 19) / alpha).min(256);
    // Keep dark parts readable on dark glass.
    let light = 70 + light * 186 / 256;
    let mix = |c: u32| (c * light / 256).min(255);
    alpha << 24 | mix(color >> 16 & 255) << 16 | mix(color >> 8 & 255) << 8 | mix(color & 255)
}
pub unsafe fn recolor(icon: HICON, size: i32, color: u32) -> HICON {
    let info = BITMAPINFO {
        bmiHeader: header(size),
        ..Default::default()
    };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        return null_mut();
    }
    let dc = CreateCompatibleDC(null_mut());
    let old = SelectObject(dc, bmp);
    DrawIconEx(dc, 0, 0, icon, size, size, 0, null_mut(), DI_NORMAL);
    GdiFlush();
    let pixels = std::slice::from_raw_parts(bits as *const u32, (size * size) as usize).to_vec();
    SelectObject(dc, old);
    DeleteDC(dc);
    DeleteObject(bmp);
    // Very old icons have no alpha to work with; they stay as they are.
    if pixels.iter().all(|p| p >> 24 == 0) {
        return null_mut();
    }
    picture(size, |x, y| tinted(pixels[(y * size + x) as usize], color))
}
pub unsafe fn icon(icons: HIMAGELIST, system: usize, index: i32, hue: u8) -> i32 {
    if system == 0 {
        return -2;
    }
    let iid = windows_sys::core::GUID::from_u128(0x46eb5926_582e_4017_9fdf_e8998daa0950);
    let mut big = null_mut();
    let mut cx = 0;
    let mut cy = 0;
    ImageList_GetIconSize(icons, &mut cx, &mut cy);
    let mut icon = null_mut();
    if cx > 32 && SHGetImageList(if cx > 48 { 4 } else { 2 }, &iid, &mut big) >= 0 && !big.is_null()
    {
        icon = ImageList_GetIcon(big as _, index, ILD_TRANSPARENT);
        // Release the IImageList reference acquired by SHGetImageList.
        let vtable = *(big as *const *const usize);
        let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
            std::mem::transmute(*vtable.add(2));
        release(big);
    }
    if icon.is_null() {
        icon = ImageList_GetIcon(system as _, index, ILD_TRANSPARENT)
    }
    if icon.is_null() {
        return -2;
    }
    let color = TINTS.get(hue as usize).map_or(0, |t| t.1);
    if color != 0 {
        let other = recolor(icon, cx, color);
        if !other.is_null() {
            DestroyIcon(icon);
            icon = other;
        }
    }
    let i = ImageList_ReplaceIcon(icons, -1, icon);
    DestroyIcon(icon);
    i
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tint_keeps_shape_and_light() {
        assert_eq!(tinted(0, 0xff0000), 0);
        let (white, black) = (tinted(0xffffffff, 0x7ab8ff), tinted(0xff000000, 0x7ab8ff));
        assert_eq!(white, 0xff7ab8ff);
        assert!(black & 255 > 60 && black & 255 < 80);
        // Half see-through white, premultiplied: same color, half alpha.
        assert_eq!(tinted(0x80808080, 0x7ab8ff) >> 24, 0x80);
    }
}
