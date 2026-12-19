//! The icon list: its icon, list and details views, Ctrl+wheel sizes, and
//! one-click opening.
use super::*;

/// Posted to a fence by its list: Ctrl+wheel (up or down), and Backspace.
pub const ZOOM: u32 = WM_APP + 5;
pub const BACK: u32 = WM_APP + 6;
const SIZES: [u8; 8] = [24, 32, 40, 48, 56, 64, 72, 96];

pub fn label(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path);
    name.strip_suffix(".lnk").unwrap_or(name).to_string()
}

/// The next icon size up or down from `now`.
fn next_size(now: i32, up: bool) -> u8 {
    if up {
        *SIZES.iter().find(|s| **s as i32 > now).unwrap_or(&96)
    } else {
        *SIZES
            .iter()
            .rev()
            .find(|s| (**s as i32) < now)
            .unwrap_or(&24)
    }
}
pub unsafe fn zoom(h: HWND, up: bool) {
    let Some(p) = get(h) else { return };
    let now = style::icon_size(&p.g) * 96 / GetDpiForSystem() as i32;
    let size = next_size(now, up);
    if size as i32 != now {
        change(h, |g| g.size = size);
        refresh(h);
    }
}

/// One click or two to open an item.
pub unsafe fn clicks(p: &Panel) {
    let one = if options::get().single {
        LVS_EX_ONECLICKACTIVATE
    } else {
        0
    };
    SendMessageW(
        p.list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        (LVS_EX_ONECLICKACTIVATE | LVS_EX_FULLROWSELECT) as usize,
        (one | LVS_EX_FULLROWSELECT) as isize,
    );
}

const DATE: i32 = 130;
const KIND: i32 = 64;
const LENGTH: i32 = 76;

/// Switch the list to the fence's view. Run before it is filled.
pub unsafe fn view(p: &Panel) {
    clicks(p);
    let details = p.g.extra.view != 0;
    let style = GetWindowLongPtrW(p.list, GWL_STYLE);
    SetWindowLongPtrW(p.list, GWL_STYLE, style | LVS_NOCOLUMNHEADER as isize);
    SendMessageW(
        p.list,
        LVM_SETVIEW,
        if details {
            LV_VIEW_DETAILS
        } else {
            LV_VIEW_ICON
        } as usize,
        0,
    );
    while SendMessageW(p.list, LVM_DELETECOLUMN, 0, 0) != 0 {}
    if !details {
        return;
    }
    let count = if p.g.extra.view == 2 { 4 } else { 1 };
    for i in 0..count {
        let c = LVCOLUMNW {
            mask: LVCF_FMT | LVCF_WIDTH | LVCF_SUBITEM,
            fmt: if i == 3 { LVCFMT_RIGHT } else { LVCFMT_LEFT },
            cx: fluent::scale([100, DATE, KIND, LENGTH][i as usize]),
            iSubItem: i,
            ..Default::default()
        };
        SendMessageW(
            p.list,
            LVM_INSERTCOLUMNW,
            i as usize,
            &c as *const _ as isize,
        );
    }
    columns(p);
}

/// Give the name column what the others leave.
pub unsafe fn columns(p: &Panel) {
    if p.g.extra.view == 0 {
        return;
    }
    let mut r = RECT::default();
    GetWindowRect(p.list, &mut r);
    let bar = GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(p.hw)) as i32;
    let rest = if p.g.extra.view == 2 {
        fluent::scale(DATE + KIND + LENGTH)
    } else {
        0
    };
    let width = (r.right - r.left - bar - rest).max(fluent::scale(110));
    SendMessageW(p.list, LVM_SETCOLUMNWIDTH, 0, width as isize);
}

fn length(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{} KB", n / 1024),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.),
        _ => format!("{:.1} GB", n as f64 / 1_073_741_824.),
    }
}
/// Draw the highlight of a row in the list and details views, in place of the
/// system's blue bar.
pub unsafe fn custom_draw(p: &Panel, d: &mut NMLVCUSTOMDRAW) -> isize {
    match d.nmcd.dwDrawStage {
        _ if p.g.extra.view == 0 => CDRF_DODEFAULT as isize,
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as isize,
        CDDS_ITEMPREPAINT => {
            let i = d.nmcd.dwItemSpec;
            let state = SendMessageW(p.list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize);
            let mut r = RECT::default();
            let chosen = state as u32 & LVIS_SELECTED != 0;
            if (chosen || d.nmcd.uItemState & CDIS_HOT != 0)
                && SendMessageW(p.list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) != 0
            {
                let ink = if tools::light(&p.g) { 0 } else { 0xffffff };
                let fill = fluent::argb(if chosen { 46 } else { 20 }, ink);
                r.left += 1;
                fluent::round_rect(d.nmcd.hdc, r, 4, Some(fill), None);
            }
            d.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_HOT | CDIS_FOCUS);
            CDRF_DODEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}
/// Fill the date, type and size of row `i`.
pub unsafe fn details(p: &Panel, i: usize, path: &str) {
    if p.g.extra.view != 2 {
        return;
    }
    let Ok(m) = fs::metadata(path) else { return };
    let secs = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let (kind, size) = if m.is_dir() {
        ("Folder".to_string(), String::new())
    } else {
        let ext = Path::new(path).extension().unwrap_or_default();
        (ext.to_string_lossy().to_uppercase(), length(m.len()))
    };
    for (column, text) in [(1, work::when(secs)), (2, kind), (3, size)] {
        set_text(p.list, i, column, &text);
    }
}
pub unsafe fn set_text(list: HWND, i: usize, column: i32, text: &str) {
    let mut text = w(text);
    let item = LVITEMW {
        iSubItem: column,
        pszText: text.as_mut_ptr(),
        ..Default::default()
    };
    SendMessageW(list, LVM_SETITEMTEXTW, i, &item as *const _ as isize);
}
/// Height of a row in the list and details views.
pub unsafe fn row(p: &Panel) -> i32 {
    let mut r = RECT::default();
    if SendMessageW(p.list, LVM_GETITEMRECT, 0, &mut r as *mut _ as isize) == 0 {
        return fluent::scale(24);
    }
    (r.bottom - r.top).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_and_labels() {
        assert_eq!(next_size(48, true), 56);
        assert_eq!(next_size(48, false), 40);
        assert_eq!(next_size(96, true), 96);
        assert_eq!(next_size(50, false), 48);
        assert_eq!(label(r"C:\a\Steam.lnk"), "Steam");
        assert_eq!(length(1536), "1 KB");
        assert_eq!(length(3 * 1_048_576 / 2), "1.5 MB");
    }
}
