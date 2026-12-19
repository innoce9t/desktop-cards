//! Design tokens and drawing helpers, after rustyfiles (MIT licence,
//! github.com/gelenmedya/rustyfiles): near-black surfaces, white hairlines,
//! neutral rounded highlights and the system font.
use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// Text and line colors for one theme. Text colors are GDI COLORREFs; the
/// others are GDI+ ARGB, drawn over whatever is underneath.
pub struct Ink {
    pub text: u32,
    pub secondary: u32,
    pub tertiary: u32,
    pub line: u32,
    pub hover: u32,
    pub selected: u32,
}

pub const fn argb(alpha: u32, rgb: u32) -> u32 {
    (alpha << 24) | rgb
}

pub fn ink(light: bool) -> Ink {
    if light {
        Ink {
            text: 0x1a1a1a,
            secondary: 0x5f5f5f,
            tertiary: 0x8c8c8c,
            line: argb(20, 0),
            hover: argb(13, 0),
            selected: argb(20, 0),
        }
    } else {
        Ink {
            text: 0xf0f0f0,
            secondary: 0xb3b3b3,
            tertiary: 0x757575,
            line: argb(26, 0xffffff),
            hover: argb(20, 0xffffff),
            selected: argb(30, 0xffffff),
        }
    }
}

pub fn scale(v: i32) -> i32 {
    v * unsafe { GetDpiForSystem() } as i32 / 96
}

/// The first installed font from a list, so Windows 10 gets a fallback.
fn installed(faces: &[&'static str]) -> &'static str {
    unsafe {
        let screen = GetDC(null_mut());
        for &face in faces {
            let f = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr());
            let old = SelectObject(screen, f);
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(screen, 64, buf.as_mut_ptr());
            SelectObject(screen, old);
            DeleteObject(f);
            let got = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]);
            if got.eq_ignore_ascii_case(face) {
                ReleaseDC(null_mut(), screen);
                return face;
            }
        }
        ReleaseDC(null_mut(), screen);
        faces[faces.len() - 1]
    }
}

/// The Windows 11 interface font.
pub fn system_font() -> &'static str {
    static FACE: OnceLock<&str> = OnceLock::new();
    FACE.get_or_init(|| installed(&["Segoe UI Variable Text", "Segoe UI"]))
}

/// The Windows line icons.
pub fn icon_font() -> &'static str {
    static FACE: OnceLock<&str> = OnceLock::new();
    FACE.get_or_init(|| installed(&["Segoe Fluent Icons", "Segoe MDL2 Assets"]))
}

pub const MORE: &str = "\u{E712}";
pub const BACK: &str = "\u{E72B}";
pub const SEARCH: &str = "\u{E721}";
pub const CHECK: &str = "\u{E73E}";
pub const CHEVRON: &str = "\u{E76C}";

/// A font of `size` pixels at 96 dpi.
pub unsafe fn font(size: i32, weight: i32, face: &str) -> HFONT {
    CreateFontW(
        -scale(size),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w(face).as_ptr(),
    )
}

/// A rounded rectangle path, inset by `inset` pixels.
unsafe fn rounded(r: RECT, radius: i32, inset: f32) -> *mut GpPath {
    let (x, y) = (r.left as f32 + inset, r.top as f32 + inset);
    let width = (r.right - r.left) as f32 - 2.0 * inset;
    let height = (r.bottom - r.top) as f32 - 2.0 * inset;
    let d = ((2 * scale(radius)) as f32).min(width).min(height).max(1.0);
    let mut path = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + width - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + width - d, y + height - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + height - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

unsafe fn graphics(dc: HDC) -> Option<*mut GpGraphics> {
    let mut g = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 {
        return None;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    Some(g)
}

/// An antialiased rounded rectangle, filled and/or outlined with ARGB colors.
pub unsafe fn round_rect(dc: HDC, r: RECT, radius: i32, fill: Option<u32>, line: Option<u32>) {
    let Some(g) = graphics(dc) else { return };
    // A hairline sits on pixel centres, so inset it by half a pixel.
    let path = rounded(r, radius, if line.is_some() { 0.5 } else { 0.0 });
    if let Some(color) = fill {
        let mut brush = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        GdipFillPath(g, brush.cast(), path);
        GdipDeleteBrush(brush.cast());
    }
    if let Some(color) = line {
        let mut pen = null_mut();
        GdipCreatePen1(color, 1.0, UnitPixel, &mut pen);
        GdipDrawPath(g, pen, path);
        GdipDeletePen(pen);
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

/// The light on a pane of glass, after rustyfiles' HyperGlass: a rim lit
/// from the top left that fades towards the bottom right, and a soft sheen
/// across the top. On a system backdrop these pixels add light to the blur.
pub unsafe fn glass(dc: HDC, r: RECT, radius: i32) {
    let Some(g) = graphics(dc) else { return };
    let point = |x: i32, y: i32| PointF {
        X: x as f32,
        Y: y as f32,
    };
    let (top_left, bottom_right) = (point(r.left, r.top), point(r.right, r.bottom));
    let mut light = null_mut();
    GdipCreateLineBrush(
        &top_left,
        &bottom_right,
        argb(120, 0xffffff),
        argb(16, 0xffffff),
        WrapModeTileFlipXY,
        &mut light,
    );
    let mut pen = null_mut();
    GdipCreatePen2(light.cast(), 1.0, UnitPixel, &mut pen);
    let rim = rounded(r, radius, 0.5);
    GdipDrawPath(g, pen, rim);
    GdipDeletePen(pen);
    GdipDeleteBrush(light.cast());
    GdipDeletePath(rim);
    let height = (r.bottom - r.top) as f32;
    let mut sheen = null_mut();
    GdipCreateLineBrush(
        &point(r.left, r.top),
        &PointF {
            X: r.left as f32,
            Y: r.top as f32 + height * 0.45,
        },
        argb(22, 0xffffff),
        argb(0, 0xffffff),
        WrapModeTileFlipXY,
        &mut sheen,
    );
    let face = rounded(
        RECT {
            bottom: r.top + (height * 0.45) as i32,
            ..r
        },
        radius,
        1.0,
    );
    GdipFillPath(g, sheen.cast(), face);
    GdipDeleteBrush(sheen.cast());
    GdipDeletePath(face);
    GdipDeleteGraphics(g);
}

/// Draw one line of text in `r`, vertically centred.
pub unsafe fn text(dc: HDC, s: &str, color: u32, mut r: RECT, align: u32) {
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut r,
        align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
}

/// Width of `s` in the font selected into `dc`.
pub unsafe fn width(dc: HDC, s: &str) -> i32 {
    let mut size = SIZE::default();
    let t: Vec<u16> = s.encode_utf16().collect();
    GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
    size.cx
}
