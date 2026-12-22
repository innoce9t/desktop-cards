//! Choices that apply to every fence, and the table the dashboard shows them
//! from: a row without choices is a switch.
use super::*;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Options {
    pub native_anchor: bool,
    pub auto_download: bool,
    pub chameleon: bool,
    /// 0 all, 1 fences only, 2 loose icons only.
    pub blend_scope: u8,
    pub blend_opacity: u8,
    pub reveal_hover: bool,
    pub reveal_desktop: bool,
    /// Fences can roll up to their title.
    pub roll: bool,
    /// Double-clicking the title rolls it up or down.
    pub roll_click: bool,
    /// Dropping a fence flush on the top or bottom edge rolls it up there.
    pub dock: bool,
    /// How a rolled-up fence opens: 0 after a pause, 1 at once, 2 on a
    /// click, 3 only for good.
    pub open: u8,
    /// Open items with one click.
    pub single: bool,
    /// Open subfolders inside a folder fence.
    pub browse: bool,
    /// What hiding hides: 0 fences, 1 loose desktop icons, 2 both.
    pub hide: u8,
    /// Show everything when the app starts, even if it was hidden before.
    pub start: bool,
    /// Minutes without using the desktop before it hides itself; 0 is never.
    pub idle: u16,
    /// Visibility in percent while another app is in front.
    pub away: u8,
    pub privacy: bool,
    pub mask_names: bool,
    pub mask_icons: bool,
    pub mask_titles: bool,
    /// Save a copy of everything each day.
    pub backups: bool,
    /// A screen setup not seen before: 0 keeps positions, 1 scales them.
    pub screens: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            native_anchor: true,
            auto_download: true,
            chameleon: false,
            blend_scope: 0,
            blend_opacity: 40,
            reveal_hover: true,
            reveal_desktop: true,
            roll: true,
            roll_click: true,
            dock: true,
            open: 0,
            single: false,
            browse: true,
            hide: 0,
            start: true,
            idle: 0,
            away: 100,
            privacy: false,
            mask_names: true,
            mask_icons: true,
            mask_titles: true,
            backups: true,
            screens: 0,
        }
    }
}

pub fn get() -> Options {
    work::BOOK.with_borrow(|b| b.opt.clone())
}

pub const BEHAVIOR: u8 = 3;
pub const HIDING: u8 = 4;
pub const PRIVACY: u8 = 5;
pub const BACKUPS: u8 = 6;

pub struct Row {
    /// The dashboard page it is on.
    pub page: u8,
    pub label: &'static str,
    pub choices: &'static [(&'static str, i32)],
    pub get: fn(&Options) -> i32,
    pub set: fn(&mut Options, i32),
}

macro_rules! row {
    ($page:expr, $label:expr, $field:ident) => {
        Row {
            page: $page,
            label: $label,
            choices: &[],
            get: |o| o.$field as i32,
            set: |o, v| o.$field = v != 0,
        }
    };
    ($page:expr, $label:expr, $field:ident as $t:ty, $choices:expr) => {
        Row {
            page: $page,
            label: $label,
            choices: $choices,
            get: |o| o.$field as i32,
            set: |o, v| o.$field = v as $t,
        }
    };
}

pub const ROWS: [Row; 16] = [
    row!(BEHAVIOR, "Fences can roll up to their title", roll),
    row!(
        BEHAVIOR,
        "Double-click a title to roll it up or down",
        roll_click
    ),
    row!(
        BEHAVIOR,
        "Roll up when dropped on the top or bottom edge",
        dock
    ),
    row!(
        BEHAVIOR,
        "A rolled-up fence opens",
        open as u8,
        &[
            ("After a short pause on it", 0),
            ("As soon as you point at it", 1),
            ("When you click it", 2),
            ("Only by double-click", 3),
        ]
    ),
    row!(BEHAVIOR, "Open items with a single click", single),
    row!(BEHAVIOR, "Open subfolders inside folder fences", browse),
    row!(
        HIDING,
        "Double-click on the desktop hides",
        hide as u8,
        &[
            ("Fences", 0),
            ("Loose icons", 1),
            ("Fences and loose icons", 2),
        ]
    ),
    row!(HIDING, "Show everything when My Fences starts", start),
    row!(
        HIDING,
        "Hide when the desktop is not used",
        idle as u16,
        &[
            ("Never", 0),
            ("After 1 minute", 1),
            ("After 5 minutes", 5),
            ("After 10 minutes", 10),
            ("After 30 minutes", 30),
        ]
    ),
    row!(
        HIDING,
        "While another app is in front, fences are",
        away as u8,
        &[
            ("As usual", 100),
            ("70% visible", 70),
            ("50% visible", 50),
            ("30% visible", 30),
            ("10% visible", 10),
            ("Invisible", 0),
        ]
    ),
    row!(PRIVACY, "Privacy mode", privacy),
    row!(PRIVACY, "Cover names, notes and tasks", mask_names),
    row!(PRIVACY, "Cover icons", mask_icons),
    row!(PRIVACY, "Cover fence titles", mask_titles),
    row!(
        BACKUPS,
        "Back up every day (the last 7 days are kept)",
        backups
    ),
    row!(
        BACKUPS,
        "On a screen setup not used before",
        screens as u8,
        &[("Keep positions", 0), ("Scale to the new screen", 1),]
    ),
];

/// Change row `i` and bring everything on screen in line with it.
pub unsafe fn set(i: usize, value: i32) {
    work::BOOK.with_borrow_mut(|b| (ROWS[i].set)(&mut b.opt, value));
    work::flush();
    applied();
}

pub unsafe fn applied() {
    hiding::apply();
    for p in PANELS.with_borrow(|v| v.clone()) {
        privacy::update(&p);
        list::clicks(&p);
        fade::start(p.hw);
        if p.g.collapsed && !get().roll {
            roll::toggle(p.hw);
        }
    }
}

pub unsafe fn toggle_privacy() {
    work::BOOK.with_borrow_mut(|b| b.opt.privacy = !b.opt.privacy);
    work::flush();
    applied();
    hub::reload();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_row_reads_back_what_it_sets() {
        for r in &ROWS {
            let mut o = Options::default();
            let values: Vec<i32> = if r.choices.is_empty() {
                vec![0, 1]
            } else {
                r.choices.iter().map(|c| c.1).collect()
            };
            assert!(values.contains(&(r.get)(&o)), "{}", r.label);
            for v in values {
                (r.set)(&mut o, v);
                assert_eq!((r.get)(&o), v, "{}", r.label);
            }
        }
    }
}
