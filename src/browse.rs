//! Looking around in a folder fence: subfolders open inside it, and a search
//! box narrows what it shows. Neither is saved.
use super::*;
use std::collections::HashMap;

#[derive(Default, Clone)]
struct Place {
    /// The subfolder shown instead of the fence's own folder.
    sub: Option<String>,
    find: String,
}
thread_local! {
    static PLACES: RefCell<HashMap<isize, Place>> = RefCell::new(HashMap::new());
}
const FINDING: &str = "MyFencesFind";

fn place(h: HWND) -> Place {
    PLACES.with_borrow(|m| m.get(&(h as isize)).cloned().unwrap_or_default())
}
fn edit(h: HWND, f: impl FnOnce(&mut Place)) {
    PLACES.with_borrow_mut(|m| f(m.entry(h as isize).or_default()))
}
pub fn forget(h: HWND) {
    PLACES.with_borrow_mut(|m| m.remove(&(h as isize)));
}

/// The paths a fence shows now.
pub fn shown(h: HWND, g: &Group) -> Vec<String> {
    let at = place(h);
    let mut items = match at.sub {
        Some(path) if work::tab(g).is_some() => {
            let mut v = work::contents(&work::Tab {
                path,
                filter: String::new(),
            })
            .unwrap_or_default();
            work::sort(&mut v, g.extra.sort);
            v
        }
        _ => work::visible(g),
    };
    let find = at.find.to_lowercase();
    if !find.is_empty() {
        items.retain(|p| list::label(p).to_lowercase().contains(&find));
    }
    // Filling a list takes a moment per item, so a huge share is cut short.
    if items.len() > remote::MOST && far(h, g) {
        items.truncate(remote::MOST);
    }
    items
}

/// What follows the fence's name in its title: the subfolder and the search.
pub fn trail(h: HWND) -> String {
    let at = place(h);
    let mut s = String::new();
    if let Some(sub) = &at.sub {
        let name = Path::new(sub).file_name().unwrap_or_default();
        s.push_str(&format!("  \u{203A}  {}", name.to_string_lossy()));
    }
    if !at.find.is_empty() {
        s.push_str(&format!("  \u{201C}{}\u{201D}", at.find));
    }
    let away = |p: Panel| {
        !p.shown.is_empty()
            && folder(h, &p.g).is_some_and(|f| {
                matches!(
                    remote::status(&f),
                    remote::Status::Offline | remote::Status::SignIn
                )
            })
    };
    if get(h).is_some_and(away) {
        s.push_str("  \u{00B7}  offline");
    }
    s
}
pub fn inside(h: HWND) -> bool {
    place(h).sub.is_some()
}

/// Open an item: a folder in a folder fence opens right there.
pub unsafe fn open(h: HWND, path: &str) {
    let here = get(h).is_some_and(|p| work::tab(&p.g).is_some());
    if here && options::get().browse && remote::meta(path).is_some_and(|m| m.dir) {
        edit(h, |p| {
            p.sub = Some(path.into());
            p.find.clear();
        });
        return refresh(h);
    }
    tools::launch(h, path);
    hiding::end_peek();
}

/// The folder above `sub`, or None when that is the fence's own.
fn above(root: &str, sub: &str) -> Option<String> {
    let up = Path::new(sub).parent()?;
    (up != Path::new(root) && up.starts_with(root)).then(|| up.to_string_lossy().into())
}
/// One folder up, or all the way back with Shift held.
pub unsafe fn up(h: HWND) {
    let Some(p) = get(h) else { return };
    let (Some(root), Some(sub)) = (work::tab(&p.g), place(h).sub) else {
        return;
    };
    let next = if GetKeyState(VK_SHIFT as i32) < 0 {
        None
    } else {
        above(&root.path, &sub)
    };
    edit(h, |p| {
        p.sub = next;
        p.find.clear();
    });
    refresh(h);
}

/// The folder a folder fence shows now.
pub fn folder(h: HWND, g: &Group) -> Option<String> {
    place(h)
        .sub
        .or_else(|| work::tab(g).map(|t| t.path.clone()))
}

/// Whether the fence shows a folder on another computer.
pub fn far(h: HWND, g: &Group) -> bool {
    folder(h, g).is_some_and(|f| remote::is(&f))
}

// The search box is the rename box in another role.
pub unsafe fn finding(h: HWND) -> bool {
    !GetPropW(h, w(FINDING).as_ptr()).is_null()
}
pub unsafe fn find(h: HWND) {
    let Some(p) = get(h) else { return };
    if work::tab(&p.g).is_none() {
        return;
    }
    SetWindowTextW(p.edit, w(&place(h).find).as_ptr());
    SetPropW(h, w(FINDING).as_ptr(), 1usize as _);
    SetWindowPos(
        p.edit,
        HWND_TOP,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    SetForegroundWindow(h);
    SetFocus(p.edit);
    SendMessageW(p.edit, EM_SETSEL, 0, -1);
}
/// The text in the box changed.
pub unsafe fn typed(p: &Panel) {
    if !finding(p.hw) {
        return;
    }
    let mut buf = [0; 100];
    let n = GetWindowTextW(p.edit, buf.as_mut_ptr(), 100);
    let text = String::from_utf16_lossy(&buf[..n.max(0) as usize])
        .trim()
        .to_string();
    if text != place(p.hw).find {
        edit(p.hw, |x| x.find = text);
        refresh(p.hw);
    }
}
/// Leave the box: Enter keeps the search, Esc clears it.
pub unsafe fn found(p: &Panel, keep: bool) {
    RemovePropW(p.hw, w(FINDING).as_ptr());
    ShowWindow(p.edit, SW_HIDE);
    if !keep {
        edit(p.hw, |x| x.find.clear());
    }
    refresh(p.hw);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_folder_up() {
        assert_eq!(above(r"C:\A", r"C:\A\B\C").as_deref(), Some(r"C:\A\B"));
        assert_eq!(above(r"C:\A", r"C:\A\B"), None);
        assert_eq!(above(r"C:\A", r"C:\Other\B"), None);
    }
}
