//! The wallpaper's color behind a fence. A fading fence cannot be real glass,
//! so it is painted in the color its glass has over that part of the picture.
use super::*;
use std::time::SystemTime;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// A small copy of the wallpaper: pixels as 0xRRGGBB, row by row.
struct Thumb {
    key: (String, Option<SystemTime>),
    size: [i32; 2],
    pixels: Vec<u32>,
}
thread_local! {
    static THUMB: RefCell<Option<Thumb>> = const { RefCell::new(None) };
}
const WIDTH: i32 = 96;

unsafe fn load(path: &str) -> Option<([i32; 2], Vec<u32>)> {
    let (mut image, mut small, mut g) = (null_mut(), null_mut(), null_mut());
    if GdipCreateBitmapFromFile(w(path).as_ptr(), &mut image) != 0 {
        return None;
    }
    let (mut width, mut height) = (0u32, 0u32);
    GdipGetImageWidth(image.cast(), &mut width);
    GdipGetImageHeight(image.cast(), &mut height);
    let size = [
        WIDTH,
        (WIDTH as u64 * height as u64 / width.max(1) as u64).clamp(1, 400) as i32,
    ];
    let mut pixels = vec![];
    // 0x26200a: 32 bits with alpha.
    if GdipCreateBitmapFromScan0(size[0], size[1], 0, 0x26200a, null(), &mut small) == 0 {
        if GdipGetImageGraphicsContext(small.cast(), &mut g) == 0 {
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
            if GdipDrawImageRectI(g, image.cast(), 0, 0, size[0], size[1]) == 0 {
                for y in 0..size[1] {
                    for x in 0..size[0] {
                        let mut c = 0;
                        GdipBitmapGetPixel(small, x, y, &mut c);
                        pixels.push(c & 0xff_ffff);
                    }
                }
            }
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(small.cast());
    }
    GdipDisposeImage(image.cast());
    (!pixels.is_empty()).then_some((size, pixels))
}

/// The part of a picture of `size` that shows in `r` on `monitor`, when the
/// picture fills the monitor: scaled to cover it and centred.
fn part(size: [i32; 2], r: [i32; 4], monitor: [i32; 4]) -> [i32; 4] {
    let screen = [monitor[2] - monitor[0], monitor[3] - monitor[1]];
    let scale = (screen[0] as f64 / size[0] as f64)
        .max(screen[1] as f64 / size[1] as f64)
        .max(1e-6);
    let mut out = [0; 4];
    for axis in 0..2 {
        let cut = (size[axis] as f64 * scale - screen[axis] as f64) / 2.;
        let at = |v: i32| ((v - monitor[axis]) as f64 + cut) / scale;
        out[axis] = (at(r[axis]).floor() as i32).clamp(0, size[axis] - 1);
        out[axis + 2] = (at(r[axis + 2]).ceil() as i32).clamp(out[axis] + 1, size[axis]);
    }
    out
}

fn average(size: [i32; 2], pixels: &[u32], [left, top, right, bottom]: [i32; 4]) -> u32 {
    let (mut sum, mut n) = ([0u32; 3], 0);
    for y in top..bottom {
        for x in left..right {
            let c = pixels[(y * size[0] + x) as usize];
            for (i, s) in sum.iter_mut().enumerate() {
                *s += c >> (16 - 8 * i) & 255;
            }
            n += 1;
        }
    }
    let n = n.max(1);
    let [r, g, b] = sum.map(|s| s / n);
    r << 16 | g << 8 | b
}

/// The average wallpaper color behind `h`, as 0xRRGGBB.
pub unsafe fn behind(h: HWND) -> u32 {
    let mut buf = [0u16; 520];
    SystemParametersInfoW(SPI_GETDESKWALLPAPER, 520, buf.as_mut_ptr().cast(), 0);
    let path = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]);
    let time = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let key = (path, time);
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
    let m = info.rcMonitor;
    THUMB.with_borrow_mut(|slot| {
        if slot.as_ref().is_none_or(|t| t.key != key) {
            let (size, pixels) = load(&key.0).unwrap_or_else(|| {
                // No picture: the plain desktop color.
                ([1, 1], vec![GetSysColor(COLOR_DESKTOP).swap_bytes() >> 8])
            });
            *slot = Some(Thumb { key, size, pixels });
        }
        let t = slot.as_ref().unwrap();
        let area = part(
            t.size,
            [r.left, r.top, r.right, r.bottom],
            [m.left, m.top, m.right, m.bottom],
        );
        average(t.size, &t.pixels, area)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_right_part_of_the_picture() {
        // Same shape: straight scaling.
        let m = [0, 0, 1920, 1080];
        assert_eq!(part([96, 54], [960, 540, 1920, 1080], m), [48, 27, 96, 54]);
        // A square picture on a wide screen loses its top and bottom.
        assert_eq!(part([96, 96], [0, 0, 1920, 1080], m), [0, 21, 96, 75]);
        // A second monitor counts from its own corner.
        assert_eq!(
            part([96, 54], [1920, 0, 2880, 540], [1920, 0, 3840, 1080]),
            [0, 0, 48, 27]
        );
        assert_eq!(
            average([2, 1], &[0x000000, 0x204060], [0, 0, 2, 1]),
            0x102030
        );
    }
}
