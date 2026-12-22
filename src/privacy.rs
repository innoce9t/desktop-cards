//! Privacy mode: names, icons and titles are covered until the pointer is on
//! the fence, so a shared screen does not give them away.
use super::*;

pub const COVER: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// What is covered on a fence now: names, icons, title.
pub fn covered(h: HWND) -> [bool; 3] {
    let o = options::get();
    let on = o.privacy && !fade::hot(h);
    [on && o.mask_names, on && o.mask_icons, on && o.mask_titles]
}

/// Cover or uncover what the fence shows. Each item's own picture is kept in
/// its lParam; picture 0 is the cover.
pub unsafe fn update(p: &Panel) {
    let [names, icons, _] = covered(p.hw);
    let offset = chameleon::offset(p);
    for (i, path) in p.shown.iter().enumerate() {
        let mut item = LVITEMW {
            mask: LVIF_IMAGE | LVIF_PARAM,
            iItem: i as i32,
            ..Default::default()
        };
        if SendMessageW(p.list, LVM_GETITEMW, 0, &mut item as *mut _ as isize) == 0 {
            break;
        }
        let image = if icons {
            0
        } else if item.lParam > 0 {
            item.lParam as i32 + offset
        } else {
            item.lParam as i32
        };
        if item.iImage != image {
            item.mask = LVIF_IMAGE;
            item.iImage = image;
            SendMessageW(p.list, LVM_SETITEMW, 0, &item as *const _ as isize);
        }
        let mut buf = [0u16; 8];
        let mut text = LVITEMW {
            pszText: buf.as_mut_ptr(),
            cchTextMax: 8,
            ..Default::default()
        };
        SendMessageW(p.list, LVM_GETITEMTEXTW, i, &mut text as *mut _ as isize);
        let now = String::from_utf16_lossy(&buf[..6]) == COVER;
        if now != names {
            let text = if names {
                COVER.into()
            } else {
                list::label(path)
            };
            list::set_text(p.list, i, 0, &text);
        }
    }
    InvalidateRect(p.hw, null(), 0);
}
