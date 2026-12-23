//! The dashboard: rules, workspaces, group contents and settings,
//! drawn in rustyfiles' dark style: a sidebar of pills, rounded cards for
//! inputs and lists, and switches for settings.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::UI::Shell::FOLDERID_Downloads;
use work::BOOK;

const PAGES: [&str; 9] = [
    "Rules",
    "Workspaces",
    "Appearance",
    "Behavior",
    "Hiding",
    "Privacy",
    "Backups",
    "Settings",
    "About",
];
const SETTINGS: u8 = 7;
const ABOUT: u8 = 8;
const WEBSITE_URL: &str = "https://ahsan.live";
const COFFEE_URL: &str = "https://ahsan.live/coffee";
const SOURCE_URL: &str = "https://github.com/innoce9t/desktop-cards";
const RELEASES_URL: &str = "https://github.com/innoce9t/desktop-cards/releases";
const SLOTS: usize = 140;
const SWITCHES: usize = 8;

// Neutral greys (the same in RGB and in GDI's BGR order).
const BACKGROUND: u32 = 0x202020;
const SIDEBAR: u32 = 0x1b1b1b;
const CARD: u32 = 0x2b2b2b;
const BUTTON: u32 = 0x2d2d2d;
const PRESSED: u32 = 0x3a3a3a;
const PILL: u32 = 0x2f2f2f;
const INK: u32 = 0xf0f0f0;
const SECONDARY: u32 = 0xb3b3b3;
const TERTIARY: u32 = 0x7a7a7a;
const EDGE: u32 = fluent::argb(22, 0xffffff);
const SIDEBAR_WIDTH: i32 = 144;

// Control ids. Page buttons are NAV..NAV+9, settings switches CHECK..CHECK+SWITCHES.
const NAV: usize = 1;
const RULES: usize = 30;
const FOLDER: usize = 31;
const BROWSE: usize = 32;
const FILTER: usize = 33;
const TARGET: usize = 34;
const EXISTING: usize = 35;
const ADD_RULE: usize = 36;
const DROP_RULE: usize = 37;
const SPACE: usize = 40;
const SWITCH: usize = 41;
const SNAPSHOTS: usize = 42;
const SAVE_SNAPSHOT: usize = 43;
const RESTORE: usize = 44;
const APP: usize = 45;
const BIND: usize = 47;
const BINDINGS: usize = 48;
const UNBIND: usize = 49;
const RENAME_SPACE: usize = 50;
const DELETE_SPACE: usize = 51;
const NEW_SPACE: usize = 52;
const CHECK: usize = 58;
const GAP: usize = 67;
/// Appearance page: one drop-down per choice, then the apply button.
const LOOK: usize = 80;
const LOOKS: usize = 10;
const APPLY_LOOK: usize = 92;
/// One control per row of options::ROWS.
const OPT: usize = 100;
const TEST: usize = 120;
const TEST_TEXT: usize = 121;
const RULE_UP: usize = 122;
const RULE_DOWN: usize = 123;
const RUN_RULES: usize = 124;
const BACKUPS: usize = 125;
const RESTORE_BACKUP: usize = 126;
// The About page.
const AUTO_UPDATE: usize = 127;
const CHECK_UPDATE: usize = 128;
const UPDATE_STATUS: usize = 129;
const RELEASES: usize = 130;
const WEBSITE: usize = 131;
const COFFEE: usize = 132;
const SOURCE: usize = 133;
// The name prompt's controls.
const PROMPT_EDIT: usize = 70;
const PROMPT_OK: usize = 71;
const PROMPT_CANCEL: usize = 72;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static CONTROLS: Cell<[HWND; SLOTS]> = const { Cell::new([null_mut(); SLOTS]) };
    static PAGE_OF: Cell<[u8; SLOTS]> = const { Cell::new([255; SLOTS]) };
    static PAGE: Cell<u8> = const { Cell::new(0) };
    static FONT: Cell<HFONT> = const { Cell::new(null_mut()) };
    static TITLE_FONT: Cell<HFONT> = const { Cell::new(null_mut()) };
    static BRUSHES: Cell<[HBRUSH; 2]> = const { Cell::new([null_mut(); 2]) };
    /// The rounded card painted behind each input and list, per page.
    static CARDS: RefCell<Vec<(u8, [i32; 4])>> = const { RefCell::new(Vec::new()) };
    static ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn control(id: usize) -> HWND {
    CONTROLS.get()[id]
}

fn scale(v: i32) -> i32 {
    v * unsafe { GetDpiForSystem() } as i32 / 96
}

/// The dashboard font and brushes live as long as the app.
unsafe fn font() -> HFONT {
    if FONT.get().is_null() {
        FONT.set(fluent::font(13, 400, fluent::system_font()));
    }
    FONT.get()
}

unsafe fn brushes() -> [HBRUSH; 2] {
    if BRUSHES.get()[0].is_null() {
        BRUSHES.set([CreateSolidBrush(BACKGROUND), CreateSolidBrush(CARD)]);
    }
    BRUSHES.get()
}

fn toggle(id: usize) -> bool {
    id == EXISTING
        || id == AUTO_UPDATE
        || (CHECK..CHECK + SWITCHES).contains(&id)
        || option(id).is_some_and(|i| options::ROWS[i].choices.is_empty())
}

/// The row of options::ROWS a control belongs to.
fn option(id: usize) -> Option<usize> {
    id.checked_sub(OPT).filter(|i| *i < options::ROWS.len())
}

unsafe fn text(id: usize) -> String {
    window_text(control(id))
}

unsafe fn window_text(h: HWND) -> String {
    let n = GetWindowTextLengthW(h);
    let mut buf = vec![0; n as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), n + 1);
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe fn set_text(id: usize, s: &str) {
    SetWindowTextW(control(id), w(s).as_ptr());
}

unsafe fn fill(id: usize, items: &[String], combo: bool) {
    let h = control(id);
    let (reset, add) = if combo {
        (CB_RESETCONTENT, CB_ADDSTRING)
    } else {
        (LB_RESETCONTENT, LB_ADDSTRING)
    };
    SendMessageW(h, reset, 0, 0);
    for s in items {
        SendMessageW(h, add, 0, w(s).as_ptr() as isize);
    }
}

unsafe fn selected(id: usize, combo: bool) -> Option<usize> {
    let message = if combo { CB_GETCURSEL } else { LB_GETCURSEL };
    usize::try_from(SendMessageW(control(id), message, 0, 0)).ok()
}

/// Switches are owner-drawn buttons; their state is a window property.
unsafe fn checked(id: usize) -> bool {
    !GetPropW(control(id), w("MyFencesOn").as_ptr()).is_null()
}

unsafe fn set_checked(id: usize, on: bool) {
    let h = control(id);
    if on {
        SetPropW(h, w("MyFencesOn").as_ptr(), 1usize as _);
    } else {
        RemovePropW(h, w("MyFencesOn").as_ptr());
    }
    InvalidateRect(h, null(), 0);
}

/// Create one child control. `area` is in 96-dpi units. Inputs and lists sit
/// inside a rounded card that the window paints.
unsafe fn add(page: u8, id: usize, class: &str, label: &str, style: u32, area: [i32; 4]) {
    let [x, y, width, height] = area;
    let inner = match class {
        "EDIT" if style & ES_MULTILINE as u32 == 0 => {
            [x + 10, y + (height - 18) / 2, width - 20, 18]
        }
        "EDIT" | "LISTBOX" => [x + 6, y + 6, width - 12, height - 12],
        _ => area,
    };
    if matches!(class, "EDIT" | "LISTBOX") {
        CARDS.with_borrow_mut(|v| v.push((page, area)));
    }
    let style = if class == "BUTTON" {
        BS_OWNERDRAW as u32 | style & WS_VISIBLE
    } else {
        style
    };
    let [x, y, width, height] = inner.map(scale);
    let h = CreateWindowExW(
        0,
        w(class).as_ptr(),
        w(label).as_ptr(),
        WS_CHILD | style | if class == "STATIC" { 0 } else { WS_TABSTOP },
        x,
        y,
        width,
        height,
        WINDOW.get(),
        id as _,
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(h, WM_SETFONT, font() as usize, 1);
    match class {
        "COMBOBOX" => SetWindowTheme(h, w("DarkMode_CFD").as_ptr(), null()),
        "LISTBOX" | "EDIT" => SetWindowTheme(h, w("DarkMode_Explorer").as_ptr(), null()),
        _ => 0,
    };
    if id != 0 {
        let mut all = CONTROLS.get();
        all[id] = h;
        CONTROLS.set(all);
        let mut pages = PAGE_OF.get();
        pages[id] = page;
        PAGE_OF.set(pages);
    } else {
        // Labels have no id; remember their page as a window property.
        SetPropW(h, w("MyFencesPage").as_ptr(), (page as usize + 1) as _);
    }
}

unsafe fn show_page(page: u8) {
    unsafe extern "system" fn each(h: HWND, page: isize) -> i32 {
        let id = GetDlgCtrlID(h) as usize;
        let own = if id == 0 {
            GetPropW(h, w("MyFencesPage").as_ptr()) as isize - 1
        } else if id < SLOTS && PAGE_OF.get()[id] != 255 {
            PAGE_OF.get()[id] as isize
        } else {
            return 1;
        };
        // Combo boxes have internal children that must be left alone.
        if GetParent(h) == WINDOW.get() {
            ShowWindow(h, if own == page { SW_SHOW } else { SW_HIDE });
        }
        1
    }
    PAGE.set(page);
    EnumChildWindows(WINDOW.get(), Some(each), page as isize);
    RedrawWindow(
        WINDOW.get(),
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
    match page {
        0 => show_rules(),
        1 => show_workspaces(),
        2 => show_look(),
        SETTINGS => show_settings(),
        ABOUT => show_about(),
        _ => show_options(page),
    }
}

/// Show the current page again, if a setting on it changed elsewhere.
pub unsafe fn reload() {
    if !WINDOW.get().is_null() {
        show_page(PAGE.get());
    }
}

unsafe fn show_options(page: u8) {
    let now = options::get();
    for (i, row) in options::ROWS.iter().enumerate() {
        if row.page != page {
            continue;
        }
        let value = (row.get)(&now);
        if row.choices.is_empty() {
            set_checked(OPT + i, value != 0);
            continue;
        }
        let labels: Vec<_> = row.choices.iter().map(|c| c.0.to_string()).collect();
        fill(OPT + i, &labels, true);
        let at = row.choices.iter().position(|c| c.1 == value);
        SendMessageW(control(OPT + i), CB_SETCURSEL, at.unwrap_or(0), 0);
    }
    if page == options::BACKUPS {
        let rows: Vec<_> = work::backups().into_iter().map(|b| b.0).collect();
        fill(BACKUPS, &rows, false);
    }
}

unsafe fn build() {
    let edit = ES_AUTOHSCROLL as u32;
    let list = LBS_NOTIFY as u32
        | LBS_NOINTEGRALHEIGHT as u32
        | LBS_OWNERDRAWFIXED as u32
        | LBS_HASSTRINGS as u32
        | WS_VSCROLL;
    let button = 0;
    let check = 0;
    for (i, name) in PAGES.iter().enumerate() {
        add(
            255,
            NAV + i,
            "BUTTON",
            name,
            WS_VISIBLE,
            [10, 12 + i as i32 * 36, 124, 32],
        );
    }
    let label = |page, s: &str, area| add(page, 0, "STATIC", s, 0, area);

    label(
        0,
        "New files go to the card of the first rule they match. Files are never moved.",
        [160, 16, 490, 20],
    );
    add(0, RULES, "LISTBOX", "", list, [160, 40, 490, 160]);
    for (id, name, x, width) in [
        (DROP_RULE, "Remove rule", 160, 110),
        (RULE_UP, "Move up", 278, 88),
        (RULE_DOWN, "Move down", 374, 96),
        (RUN_RULES, "Run on existing files", 490, 160),
    ] {
        add(0, id, "BUTTON", name, button, [x, 208, width, 30]);
    }
    label(0, "Watch folder", [160, 256, 90, 20]);
    add(0, FOLDER, "EDIT", "", edit, [256, 250, 296, 32]);
    add(0, BROWSE, "BUTTON", "Browse...", button, [560, 250, 90, 32]);
    label(0, "File types", [160, 294, 90, 20]);
    add(0, FILTER, "EDIT", "", edit, [256, 288, 394, 32]);
    label(
        0,
        "e.g. pdf,docx or ~invoice (in the name). Blank = all.",
        [256, 322, 394, 20],
    );
    label(0, "Only if", [160, 352, 90, 20]);
    add(
        0,
        TEST,
        "COMBOBOX",
        "",
        CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
        [256, 348, 210, 300],
    );
    add(0, TEST_TEXT, "EDIT", "", edit, [474, 346, 176, 32]);
    label(0, "Card name", [160, 392, 90, 20]);
    add(0, TARGET, "EDIT", "", edit, [256, 386, 394, 32]);
    add(
        0,
        EXISTING,
        "BUTTON",
        "Include files already there",
        check,
        [256, 436, 250, 32],
    );
    add(
        0,
        ADD_RULE,
        "BUTTON",
        "Add rule",
        button,
        [530, 436, 120, 32],
    );
    let names: Vec<_> = work::TESTS.iter().map(|s| s.to_string()).collect();
    fill(TEST, &names, true);
    SendMessageW(control(TEST), CB_SETCURSEL, 0, 0);

    label(
        1,
        "Your workspaces. Double-click one to switch to it.",
        [160, 16, 490, 20],
    );
    add(1, SPACE, "LISTBOX", "", list, [160, 40, 370, 150]);
    add(1, SWITCH, "BUTTON", "Switch", button, [538, 40, 112, 30]);
    add(1, NEW_SPACE, "BUTTON", "New...", button, [538, 76, 112, 30]);
    add(
        1,
        RENAME_SPACE,
        "BUTTON",
        "Rename...",
        button,
        [538, 112, 112, 30],
    );
    add(
        1,
        DELETE_SPACE,
        "BUTTON",
        "Delete",
        button,
        [538, 148, 112, 30],
    );
    label(
        1,
        "Open the selected workspace when this app is in front",
        [160, 204, 490, 20],
    );
    add(
        1,
        APP,
        "COMBOBOX",
        "",
        CBS_DROPDOWN as u32 | WS_VSCROLL,
        [160, 228, 250, 240],
    );
    add(1, BIND, "BUTTON", "Link", button, [418, 226, 112, 30]);
    add(1, BINDINGS, "LISTBOX", "", list, [160, 266, 370, 74]);
    add(1, UNBIND, "BUTTON", "Unlink", button, [538, 266, 112, 30]);
    label(
        1,
        "Saved layouts of the workspace you are in",
        [160, 350, 490, 20],
    );
    add(1, SNAPSHOTS, "LISTBOX", "", list, [160, 374, 370, 90]);
    add(
        1,
        SAVE_SNAPSHOT,
        "BUTTON",
        "Save current",
        button,
        [538, 374, 112, 30],
    );
    add(1, RESTORE, "BUTTON", "Restore", button, [538, 410, 112, 30]);

    label(
        2,
        "The look new cards get. Each card can still be changed from its ··· menu.",
        [160, 16, 490, 20],
    );
    for (i, name) in [
        "Theme",
        "Color",
        "Glass brightness",
        "Glass frost",
        "When not hovered",
        "Corners",
        "Icons in",
        "Spacing",
        "Icon size",
        "Font",
    ]
    .iter()
    .enumerate()
    {
        let y = 46 + i as i32 * 36;
        label(2, name, [160, y + 6, 150, 20]);
        add(
            2,
            LOOK + i,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
            [320, y, 220, 300],
        );
    }
    add(
        2,
        APPLY_LOOK,
        "BUTTON",
        "Apply to all cards",
        button,
        [320, 420, 220, 32],
    );
    for (i, s) in [
        "Snap cards to screen edges and to each other",
        "Animations",
        "Desktop gestures: right-drag draws a card, double-click hides all",
        "Switch workspaces automatically by app",
        "Start with Windows",
        "Add \"Desktop Cards dashboard\" to the desktop right-click menu",
        "Show the workspace chip at the top of the desktop",
        "Resize cards in whole icons",
    ]
    .iter()
    .enumerate()
    {
        // The Store version cannot add a desktop menu entry, so that row closes up.
        if store::ON && i == 5 {
            continue;
        }
        let row = i as i32 - (store::ON && i > 5) as i32;
        add(
            SETTINGS,
            CHECK + i,
            "BUTTON",
            s,
            check,
            [160, 12 + row * 36, 490, 32],
        );
    }
    let up = if store::ON { 36 } else { 0 };
    label(
        SETTINGS,
        "Space between snapped cards",
        [160, 310 - up, 230, 20],
    );
    add(
        SETTINGS,
        GAP,
        "COMBOBOX",
        "",
        CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
        [400, 302 - up, 140, 300],
    );
    label(
        SETTINGS,
        "Ctrl+Alt+F  dashboard\nCtrl+Alt+H  hide or show\nCtrl+Alt+Down  show the cards on top of open windows\nCtrl+Alt+P  privacy mode\nCtrl+Alt+D  draw a card with the left button\nCtrl+Alt+1 to 9  switch to a workspace\nCtrl+Alt+Left / Right  previous or next workspace\nCtrl+Z / Ctrl+Y  undo and redo, with a card focused",
        [160, 338 - up, 490, 140],
    );

    // About: the name, icon and version are painted above these (see paint).
    label(
        ABOUT,
        "A free desktop icon organizer for Windows 11. It works offline and never moves or deletes your files.",
        [160, 96, 490, 40],
    );
    if store::ON {
        label(
            ABOUT,
            "The Microsoft Store keeps this app up to date.",
            [160, 156, 490, 20],
        );
    } else {
        add(
            ABOUT,
            AUTO_UPDATE,
            "BUTTON",
            "Download and install updates automatically",
            check,
            [160, 150, 490, 32],
        );
        add(ABOUT, UPDATE_STATUS, "STATIC", "", 0, [160, 190, 490, 20]);
        add(
            ABOUT,
            CHECK_UPDATE,
            "BUTTON",
            "Check for updates",
            button,
            [160, 218, 170, 32],
        );
    }
    add(
        ABOUT,
        RELEASES,
        "BUTTON",
        "What's new",
        button,
        if store::ON {
            [160, 184, 120, 32]
        } else {
            [338, 218, 120, 32]
        },
    );
    label(ABOUT, "Made by Ahsan Nawazish", [160, 286, 490, 20]);
    label(
        ABOUT,
        "If Desktop Cards saves you time, a coffee helps keep it going.",
        [160, 308, 490, 20],
    );
    add(
        ABOUT,
        COFFEE,
        "BUTTON",
        "Buy me a coffee",
        button,
        [160, 336, 170, 32],
    );
    add(
        ABOUT,
        WEBSITE,
        "BUTTON",
        "ahsan.live",
        button,
        [338, 336, 120, 32],
    );
    add(
        ABOUT,
        SOURCE,
        "BUTTON",
        "Source on GitHub",
        button,
        [466, 336, 150, 32],
    );
    label(
        ABOUT,
        "\u{a9} 2026 Ahsan Nawazish. MIT licence.",
        [160, 440, 490, 20],
    );

    // The pages that come from the options table.
    let mut next = [16; PAGES.len()];
    for (i, row) in options::ROWS.iter().enumerate() {
        let y = next[row.page as usize];
        next[row.page as usize] += 38;
        if row.choices.is_empty() {
            let area = [160, y, 490, 32];
            add(row.page, OPT + i, "BUTTON", row.label, check, area);
        } else {
            label(row.page, row.label, [160, y + 6, 260, 20]);
            add(
                row.page,
                OPT + i,
                "COMBOBOX",
                "",
                CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
                [430, y, 220, 300],
            );
        }
    }
    for (page, height, text) in [
        (
            options::BEHAVIOR,
            120,
            "A card rolled up at the bottom edge opens upwards. Pull it off the edge to get the whole card back.\n\nCtrl+mouse wheel changes the size of a card's icons. In a subfolder, Backspace goes up and Ctrl+F searches.",
        ),
        (
            options::HIDING,
            140,
            "Ctrl+Alt+H hides and shows as well. \u{201C}Stay visible when hiding\u{201D} in a card's menu keeps that card.\n\nCtrl+Alt+Down shows the cards on top of your windows. They go back when you open something, press Esc or click another window.",
        ),
        (
            options::PRIVACY,
            100,
            "What is covered shows while the pointer is on the card. Ctrl+Alt+P turns privacy mode on and off.\n\nOnly cards are covered, not loose icons on the desktop.",
        ),
    ] {
        label(page, text, [160, next[page as usize] + 14, 490, height]);
    }
    let y = next[options::BACKUPS as usize] + 10;
    label(
        options::BACKUPS,
        "Cards keep a place for every screen setup, and go back to it when you plug the screen in again.",
        [160, y, 490, 40],
    );
    label(
        options::BACKUPS,
        "Daily backups of all workspaces, rules and settings",
        [160, y + 54, 490, 20],
    );
    add(
        options::BACKUPS,
        BACKUPS,
        "LISTBOX",
        "",
        list,
        [160, y + 78, 370, 240],
    );
    add(
        options::BACKUPS,
        RESTORE_BACKUP,
        "BUTTON",
        "Restore...",
        button,
        [538, y + 78, 112, 30],
    );
}

unsafe fn show_rules() {
    let rows: Vec<_> = BOOK.with_borrow(|b| {
        b.rules
            .iter()
            .map(|r| {
                let only = match r.test {
                    0 => String::new(),
                    n => format!(
                        " ({} {})",
                        work::TESTS[n as usize % work::TESTS.len()].to_lowercase(),
                        r.text
                    ),
                };
                format!(
                    "{}: {}{only} from {}  \u{2192}  {}",
                    b.spaces.get(r.space).map_or("", |s| s.name.as_str()),
                    if r.filter.is_empty() {
                        "everything"
                    } else {
                        &r.filter
                    },
                    if remote::is(&r.folder) {
                        r.folder.clone()
                    } else {
                        Path::new(&r.folder)
                            .file_name()
                            .map_or(r.folder.clone(), |n| n.to_string_lossy().into())
                    },
                    r.group
                )
            })
            .collect()
    });
    fill(RULES, &rows, false);
    if text(FOLDER).is_empty()
        && let Some(path) = tools::known(&FOLDERID_Downloads)
    {
        set_text(FOLDER, &path);
    }
}

unsafe fn add_rule() {
    let folder = text(FOLDER).trim().to_string();
    let group = text(TARGET).trim().to_string();
    // Asking a server could take a minute; the rule waits for it instead.
    if !(remote::is(&folder) || Path::new(&folder).is_dir()) || group.is_empty() {
        alert("Choose an existing folder and name the card.");
        return;
    }
    let test = selected(TEST, true).unwrap_or(0) as u8;
    let want = text(TEST_TEXT).trim().to_string();
    if test > 0 && want.is_empty() || test > 5 && want.parse::<f64>().is_err() {
        alert("Fill in the condition next to \u{201C}Only if\u{201D}; sizes and days are numbers.");
        return;
    }
    let rule = work::Rule {
        folder,
        filter: text(FILTER).trim().to_string(),
        group,
        test,
        text: if test == 0 { String::new() } else { want },
        ..Default::default()
    };
    work::add_rule(rule, checked(EXISTING));
    show_rules();
}

unsafe fn show_workspaces() {
    let active = work::active();
    let rows: Vec<_> = (0..work::count())
        .map(|i| {
            let n = work::group_count(i);
            let shown = if i == active {
                "   \u{00B7}  shown"
            } else {
                ""
            };
            format!(
                "{}   \u{00B7}  {n} card{}{shown}",
                work::name(i),
                if n == 1 { "" } else { "s" }
            )
        })
        .collect();
    fill(SPACE, &rows, false);
    SendMessageW(control(SPACE), LB_SETCURSEL, active, 0);
    let layouts: Vec<_> = work::layouts()
        .into_iter()
        .map(|(when, n)| format!("{when}   \u{00B7}  {n} cards"))
        .collect();
    fill(SNAPSHOTS, &layouts, false);
    fill(APP, &running_apps(), true);
    show_links();
}

/// The workspace picked in the list, else the shown one.
unsafe fn picked() -> usize {
    selected(SPACE, false)
        .filter(|i| *i < work::count())
        .unwrap_or_else(work::active)
}

unsafe fn links() -> Vec<String> {
    let i = picked();
    BOOK.with_borrow(|b| b.spaces[i].apps.clone())
}

unsafe fn show_links() {
    fill(BINDINGS, &links(), false);
    EnableWindow(control(DELETE_SPACE), (work::count() > 1) as i32);
}

/// Executable names of programs with a visible window.
pub unsafe fn running_apps() -> Vec<String> {
    unsafe extern "system" fn each(h: HWND, out: isize) -> i32 {
        let out = &mut *(out as *mut Vec<String>);
        if IsWindowVisible(h) != 0
            && GetWindowTextLengthW(h) > 0
            && let Some(app) = tools::process_name(h)
        {
            out.push(app);
        }
        1
    }
    let mut apps = Vec::new();
    EnumWindows(Some(each), &mut apps as *mut _ as isize);
    apps.sort();
    apps.dedup();
    apps
}

/// The choices of each appearance drop-down, as (label, value).
fn look_choices(i: usize) -> Vec<(String, i32)> {
    let named = |v: &[(&str, i32)]| v.iter().map(|(s, n)| (s.to_string(), *n)).collect();
    match i {
        0 => named(&[("Dark", 0), ("Light", 1), ("Follow Windows", 2)]),
        1 => [
            "Charcoal", "Lagoon", "Plum", "Graphite", "Midnight", "Black",
        ]
        .iter()
        .enumerate()
        .map(|(n, s)| (s.to_string(), n as i32))
        .collect(),
        2 => style::BRIGHTNESS
            .iter()
            .map(|(v, s)| (s.to_string(), *v as i32))
            .collect(),
        3 => style::FROST
            .iter()
            .enumerate()
            .map(|(n, s)| (s.to_string(), n as i32))
            .collect(),
        4 => (0..=10)
            .map(|n| {
                let v = 100 - n * 10;
                let s = match v {
                    100 => "100%  (always fully visible)".into(),
                    0 => "0%  (only on hover)".into(),
                    v => format!("{v}%"),
                };
                (s, v)
            })
            .collect(),
        5 => named(&[("Rounded", 0), ("Small corners", 3), ("Square", 1)]),
        6 => named(&[("Rows", 0), ("Columns", 1)]),
        7 => named(&[("Compact", -10), ("Standard", 0), ("Spacious", 18)]),
        8 => named(&[
            ("Match desktop", 0),
            ("Small", 32),
            ("Medium", 48),
            ("Large", 72),
        ]),
        _ => tools::FONTS
            .iter()
            .enumerate()
            .map(|(n, s)| (s.to_string(), n as i32))
            .collect(),
    }
}

fn look_values(l: &work::Look) -> [i32; LOOKS] {
    [
        l.theme as i32,
        l.tint as i32,
        l.brightness.unwrap_or(35) as i32,
        l.frost.unwrap_or(2).min(2) as i32,
        l.idle.unwrap_or(100) as i32,
        l.corners as i32,
        l.axis as i32,
        l.spacing,
        l.size as i32,
        tools::FONTS
            .iter()
            .position(|f| *f == l.font)
            .filter(|_| !l.font.is_empty())
            .unwrap_or(0) as i32,
    ]
}

unsafe fn show_look() {
    let l = work::look().unwrap_or_else(|| work::Look::of(&Group::new(0)));
    for (i, v) in look_values(&l).into_iter().enumerate() {
        let choices = look_choices(i);
        let names: Vec<String> = choices.iter().map(|c| c.0.clone()).collect();
        fill(LOOK + i, &names, true);
        let at = choices.iter().position(|c| c.1 == v).unwrap_or(0);
        SendMessageW(control(LOOK + i), CB_SETCURSEL, at, 0);
    }
}

/// The look the drop-downs show.
unsafe fn picked_look() -> work::Look {
    let v: Vec<i32> = (0..LOOKS)
        .map(|i| {
            let at = selected(LOOK + i, true).unwrap_or(0);
            look_choices(i).get(at).map_or(0, |c| c.1)
        })
        .collect();
    work::Look {
        theme: v[0] as u8,
        tint: v[1] as u8,
        brightness: Some(v[2] as u8),
        frost: Some(v[3] as u8),
        idle: Some(v[4] as u8),
        corners: v[5] as u32,
        axis: v[6] as u8,
        spacing: v[7],
        size: v[8] as u8,
        font: match v[9] {
            0 => String::new(),
            n => tools::FONTS[n as usize].into(),
        },
    }
}

unsafe fn show_settings() {
    let (snap, motion, gestures, auto, chip, steps, gap) =
        BOOK.with_borrow(|b| (b.snap, b.motion, b.gestures, b.auto, b.chip, b.steps, b.gap));
    for (i, on) in [
        snap,
        motion,
        gestures,
        auto,
        tools::system_option(false, false).unwrap_or(false),
        tools::system_option(true, false).unwrap_or(false),
        chip,
        steps,
    ]
    .into_iter()
    .enumerate()
    {
        set_checked(CHECK + i, on);
    }
    let gaps: Vec<String> = snap::GAPS
        .iter()
        .map(|g| {
            if *g == 0 {
                "None".into()
            } else {
                format!("{g} px")
            }
        })
        .collect();
    fill(GAP, &gaps, true);
    let at = snap::GAPS.iter().position(|g| *g == gap).unwrap_or(4);
    SendMessageW(control(GAP), CB_SETCURSEL, at, 0);
}

unsafe fn show_about() {
    if store::ON {
        return;
    }
    set_checked(AUTO_UPDATE, options::get().auto_download);
    set_text(UPDATE_STATUS, &update::status());
    set_text(
        CHECK_UPDATE,
        if update::checking() {
            "Checking..."
        } else {
            "Check for updates"
        },
    );
}
/// The About page shows the update check's latest news, if it is open.
pub unsafe fn refresh_about() {
    if !WINDOW.get().is_null() && PAGE.get() == ABOUT {
        show_about();
    }
}
unsafe fn web(url: &str) {
    ShellExecuteW(
        WINDOW.get(),
        null(),
        w(url).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}

unsafe fn setting(i: usize) {
    let on = checked(CHECK + i);
    if i == 4 || i == 5 {
        if let Err(e) = tools::system_option(i == 5, true) {
            alert(&e);
        }
        return show_settings();
    }
    BOOK.with_borrow_mut(|b| match i {
        0 => b.snap = on,
        1 => b.motion = on,
        2 => b.gestures = on,
        3 => b.auto = on,
        6 => b.chip = on,
        _ => b.steps = on,
    });
    work::flush();
    crate::chip::update();
}

unsafe fn command(id: usize, code: u32) {
    let clicked = code == BN_CLICKED;
    if toggle(id) && clicked {
        set_checked(id, !checked(id));
    }
    match id {
        _ if (NAV..NAV + PAGES.len()).contains(&id) && clicked => show_page((id - NAV) as u8),
        BROWSE if clicked => {
            if let Some(path) = tools::pick(WINDOW.get()) {
                set_text(FOLDER, &path)
            }
        }
        ADD_RULE if clicked => add_rule(),
        GAP if code == CBN_SELCHANGE => {
            let at = selected(GAP, true).unwrap_or(4);
            BOOK.with_borrow_mut(|b| b.gap = snap::GAPS.get(at).copied().unwrap_or(16));
            work::flush();
        }
        _ if (LOOK..LOOK + LOOKS).contains(&id) && code == CBN_SELCHANGE => {
            work::set_look(picked_look())
        }
        APPLY_LOOK if clicked => {
            let l = picked_look();
            work::set_look(l.clone());
            for p in PANELS.with_borrow(|v| v.clone()) {
                change(p.hw, |g| l.put(g));
                refresh(p.hw);
                if let Some(p) = get(p.hw) {
                    crate::fade::settle(&p)
                }
            }
            work::look_everywhere(&l);
        }
        DROP_RULE if clicked => {
            if let Some(i) = selected(RULES, false) {
                work::remove_rule(i);
                show_rules();
            }
        }
        RULE_UP | RULE_DOWN if clicked => {
            if let Some(i) = selected(RULES, false) {
                let to = work::move_rule(i, id == RULE_UP);
                show_rules();
                SendMessageW(control(RULES), LB_SETCURSEL, to, 0);
            }
        }
        RUN_RULES if clicked => work::run_rules(),
        RESTORE_BACKUP if clicked => {
            let file = selected(BACKUPS, false).and_then(|i| work::backups().into_iter().nth(i));
            if let Some((name, path)) = file
                && confirm(
                    "Restore a backup",
                    &format!(
                        "Go back to {name}?\n\nWhat you have now is kept as a backup of its own."
                    ),
                    "Restore",
                )
            {
                if let Err(e) = work::restore_backup(&path) {
                    alert(&format!("Cannot restore this backup: {e}"));
                }
                reload();
            }
        }
        _ if option(id).is_some() => {
            let i = id - OPT;
            let choices = options::ROWS[i].choices;
            if choices.is_empty() && clicked {
                options::set(i, checked(id) as i32);
            } else if code == CBN_SELCHANGE
                && let Some(c) = selected(id, true).and_then(|n| choices.get(n))
            {
                options::set(i, c.1);
            }
        }
        SPACE if code == LBN_SELCHANGE => show_links(),
        SPACE if code == LBN_DBLCLK => {
            work::switch(picked());
            show_workspaces();
        }
        SWITCH if clicked => {
            work::switch(picked());
            show_workspaces();
        }
        NEW_SPACE if clicked => {
            let suggestion = format!("Workspace {}", work::count() + 1);
            if let Some(name) = ask("New workspace", "Name", &suggestion) {
                work::new_space(&name);
                show_workspaces();
            }
        }
        RENAME_SPACE if clicked => {
            let i = picked();
            if let Some(name) = ask("Rename workspace", "Name", &work::name(i)) {
                work::rename_space(i, &name);
                show_workspaces();
            }
        }
        DELETE_SPACE if clicked => {
            let i = picked();
            let question = format!(
                "Delete the workspace \u{201C}{}\u{201D} and its cards?\n\nYour files stay where they are.",
                work::name(i)
            );
            if confirm("Delete workspace", &question, "Delete") {
                work::delete_space(i);
                show_workspaces();
            }
        }
        SAVE_SNAPSHOT if clicked => {
            work::snapshot();
            show_workspaces();
        }
        RESTORE if clicked => {
            if let Some(i) = selected(SNAPSHOTS, false) {
                work::restore(i);
                show_workspaces();
            }
        }
        BIND if clicked => {
            let app = text(APP).trim().to_lowercase();
            let i = picked();
            if !app.is_empty() && work::linked(&app) != Some(i) {
                work::toggle_app(i, &app);
                show_links();
            }
        }
        UNBIND if clicked => {
            if let Some(app) = selected(BINDINGS, false).and_then(|k| links().get(k).cloned()) {
                work::toggle_app(picked(), &app);
                show_links();
            }
        }
        _ if (CHECK..CHECK + SWITCHES).contains(&id) && clicked => setting(id - CHECK),
        AUTO_UPDATE if clicked => {
            let on = checked(AUTO_UPDATE);
            BOOK.with_borrow_mut(|b| b.opt.auto_download = on);
            work::flush();
            if on {
                update::check(false);
            }
            show_about();
        }
        CHECK_UPDATE if clicked => {
            update::check(false); // the result shows on this page
            show_about();
        }
        RELEASES if clicked => web(RELEASES_URL),
        WEBSITE if clicked => web(WEBSITE_URL),
        COFFEE if clicked => web(COFFEE_URL),
        SOURCE if clicked => web(SOURCE_URL),
        _ => {}
    }
}

/// Owner-drawn sidebar pills, buttons, switches and list rows.
unsafe fn draw(d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let r = d.rcItem;
    let id = d.CtlID as usize;
    let old = SelectObject(dc, font());
    SetBkMode(dc, TRANSPARENT as _);
    let solid = |color: u32, r: &RECT| {
        let brush = CreateSolidBrush(color);
        FillRect(dc, r, brush);
        DeleteObject(brush);
    };
    let pad = scale(12);
    if d.CtlType == ODT_LISTBOX {
        solid(CARD, &r);
        if d.itemID != u32::MAX {
            if d.itemState & ODS_SELECTED != 0 {
                let pill = RECT {
                    left: r.left + 1,
                    right: r.right - 1,
                    ..r
                };
                fluent::round_rect(dc, pill, 4, Some(fluent::argb(255, PRESSED)), None);
            }
            let n = SendMessageW(d.hwndItem, LB_GETTEXTLEN, d.itemID as usize, 0).max(0);
            let mut buf = vec![0u16; n as usize + 1];
            SendMessageW(
                d.hwndItem,
                LB_GETTEXT,
                d.itemID as usize,
                buf.as_mut_ptr() as isize,
            );
            let s = String::from_utf16_lossy(&buf[..n as usize]);
            let row = RECT {
                left: r.left + scale(8),
                right: r.right - scale(8),
                ..r
            };
            fluent::text(dc, &s, INK, row, DT_LEFT);
        }
    } else if (NAV..NAV + PAGES.len()).contains(&id) {
        solid(SIDEBAR, &r);
        let on = PAGE.get() as usize == id - NAV;
        if on || d.itemState & ODS_SELECTED != 0 {
            fluent::round_rect(dc, r, 6, Some(fluent::argb(255, PILL)), None);
        }
        if on {
            // rustyfiles' selection mark: a short bar at the leading edge.
            let h = scale(16);
            let bar = RECT {
                left: r.left,
                top: (r.top + r.bottom - h) / 2,
                right: r.left + scale(3),
                bottom: (r.top + r.bottom + h) / 2,
            };
            fluent::round_rect(dc, bar, 2, Some(fluent::argb(255, INK)), None);
        }
        let label = RECT {
            left: r.left + pad,
            ..r
        };
        fluent::text(
            dc,
            &window_text(d.hwndItem),
            if on { INK } else { SECONDARY },
            label,
            DT_LEFT,
        );
    } else if toggle(id) {
        solid(BACKGROUND, &r);
        let on = checked(id);
        let (tw, th) = (scale(40), scale(20));
        let track = RECT {
            left: r.right - tw - scale(2),
            top: (r.top + r.bottom - th) / 2,
            right: r.right - scale(2),
            bottom: (r.top + r.bottom + th) / 2,
        };
        let label = RECT {
            right: track.left - pad,
            ..r
        };
        fluent::text(dc, &window_text(d.hwndItem), INK, label, DT_LEFT);
        if on {
            fluent::round_rect(dc, track, 10, Some(fluent::argb(255, INK)), None);
        } else {
            fluent::round_rect(dc, track, 10, None, Some(fluent::argb(255, SECONDARY)));
        }
        let k = if on { scale(14) } else { scale(12) };
        let cx = if on {
            track.right - th / 2
        } else {
            track.left + th / 2
        };
        let cy = (track.top + track.bottom) / 2;
        let knob = RECT {
            left: cx - k / 2,
            top: cy - k / 2,
            right: cx + k / 2,
            bottom: cy + k / 2,
        };
        let color = if on { BACKGROUND } else { SECONDARY };
        fluent::round_rect(dc, knob, k, Some(fluent::argb(255, color)), None);
    } else {
        solid(BACKGROUND, &r);
        let fill = if d.itemState & ODS_SELECTED != 0 {
            PRESSED
        } else {
            BUTTON
        };
        fluent::round_rect(dc, r, 6, Some(fluent::argb(255, fill)), Some(EDGE));
        let color = if d.itemState & ODS_DISABLED != 0 {
            TERTIARY
        } else {
            INK
        };
        fluent::text(dc, &window_text(d.hwndItem), color, r, DT_CENTER);
    }
    SelectObject(dc, old);
}

unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let side = RECT {
        right: scale(SIDEBAR_WIDTH),
        ..r
    };
    let brush = CreateSolidBrush(SIDEBAR);
    FillRect(dc, &side, brush);
    DeleteObject(brush);
    let page = PAGE.get();
    let old = SelectObject(dc, font());
    SetBkMode(dc, TRANSPARENT as _);
    // The version, at the foot of the sidebar.
    let foot = RECT {
        left: scale(22),
        top: r.bottom - scale(36),
        right: side.right - scale(10),
        bottom: r.bottom - scale(12),
    };
    fluent::text(
        dc,
        concat!("v", env!("CARGO_PKG_VERSION")),
        TERTIARY,
        foot,
        DT_LEFT,
    );
    if page == ABOUT {
        let icon = crate::app_icon(scale(64));
        DrawIconEx(
            dc,
            scale(160),
            scale(16),
            icon,
            scale(64),
            scale(64),
            0,
            null_mut(),
            DI_NORMAL,
        );
        DestroyIcon(icon);
        if TITLE_FONT.get().is_null() {
            TITLE_FONT.set(fluent::font(26, 600, fluent::system_font()));
        }
        SelectObject(dc, TITLE_FONT.get());
        let title = RECT {
            left: scale(240),
            top: scale(18),
            right: scale(650),
            bottom: scale(52),
        };
        fluent::text(dc, "Desktop Cards", INK, title, DT_LEFT);
        SelectObject(dc, font());
        let line = RECT {
            left: scale(240),
            top: scale(52),
            right: scale(650),
            bottom: scale(76),
        };
        fluent::text(
            dc,
            concat!(
                "Version ",
                env!("CARGO_PKG_VERSION"),
                " \u{b7} Windows 11, 64-bit"
            ),
            SECONDARY,
            line,
            DT_LEFT,
        );
    }
    SelectObject(dc, old);
    CARDS.with_borrow(|cards| {
        for (_, area) in cards.iter().filter(|(p, _)| *p == page) {
            let [x, y, width, height] = area.map(scale);
            let card = RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            fluent::round_rect(dc, card, 6, Some(fluent::argb(255, CARD)), Some(EDGE));
        }
    });
    EndPaint(h, &ps);
}

unsafe extern "system" fn proc(h: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let [background, card] = brushes();
    match msg {
        // Back from Windows' own page for start-up apps: show the new choice.
        WM_ACTIVATE
            if store::ON && a & 0xffff != 0 && h == WINDOW.get() && PAGE.get() == SETTINGS =>
        {
            show_settings();
            DefWindowProcW(h, msg, a, b)
        }
        WM_COMMAND if h == WINDOW.get() => {
            command(a & 0xffff, (a >> 16) as u32);
            0
        }
        WM_MEASUREITEM => {
            let m = &mut *(b as *mut MEASUREITEMSTRUCT);
            if m.CtlType == ODT_LISTBOX {
                m.itemHeight = scale(28) as u32;
            }
            1
        }
        WM_DRAWITEM => {
            draw(&*(b as *const DRAWITEMSTRUCT));
            1
        }
        WM_PAINT => {
            paint(h);
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            SetTextColor(a as HDC, INK);
            SetBkColor(a as HDC, CARD);
            card as isize
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(a as HDC, SECONDARY);
            SetBkMode(a as HDC, TRANSPARENT as _);
            background as isize
        }
        WM_CTLCOLORBTN => background as isize,
        WM_DESTROY => {
            WINDOW.set(null_mut());
            CONTROLS.set([null_mut(); SLOTS]);
            PAGE_OF.set([255; SLOTS]);
            CARDS.take();
            0
        }
        _ => DefWindowProcW(h, msg, a, b),
    }
}

/// Show the dashboard.
pub unsafe fn open(_from: HWND) {
    if WINDOW.get().is_null() {
        brushes();
        let class = w("MyFencesHub");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: crate::app_icon(0),
            hbrBackground: BRUSHES.get()[0],
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: scale(668),
            bottom: scale(484),
        };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let h = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            w("Desktop Cards").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            r.right - r.left,
            r.bottom - r.top,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if h.is_null() {
            return;
        }
        // Dark title bar in the window's own color, rounded corners.
        for (attribute, value) in [(20u32, 1u32), (33, 2), (35, BACKGROUND), (34, 0x2e2e2e)] {
            DwmSetWindowAttribute(h, attribute, &value as *const _ as _, 4);
        }
        WINDOW.set(h);
        font();
        build();
        show_page(0);
    }
    ShowWindow(WINDOW.get(), SW_SHOWNORMAL);
    SetForegroundWindow(WINDOW.get());
}

/// Debug builds: open the dashboard on one page.
pub unsafe fn preview(page: u8) {
    open(null_mut());
    show_page(page.min(PAGES.len() as u8 - 1));
}

/// The rounded card behind the prompt's text box, in 96-dpi units.
const PROMPT_CARD: [i32; 4] = [20, 44, 320, 36];

unsafe extern "system" fn prompt_proc(h: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let [background, card] = brushes();
    match msg {
        WM_DRAWITEM => {
            draw(&*(b as *const DRAWITEMSTRUCT));
            1
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let [x, y, mut width, mut height] = PROMPT_CARD;
            if !GetPropW(h, w("MyFencesLines").as_ptr()).is_null() {
                (width, height) = (width + 100, height + 192);
            }
            let [x, y, width, height] = [x, y, width, height].map(scale);
            let r = RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            // The card behind the text box; a question has none.
            if !GetDlgItem(h, PROMPT_EDIT as i32).is_null() {
                fluent::round_rect(dc, r, 6, Some(fluent::argb(255, CARD)), Some(EDGE));
            }
            EndPaint(h, &ps);
            0
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(a as HDC, INK);
            SetBkColor(a as HDC, CARD);
            card as isize
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(a as HDC, SECONDARY);
            SetBkMode(a as HDC, TRANSPARENT as _);
            background as isize
        }
        WM_CTLCOLORBTN => background as isize,
        WM_COMMAND => {
            match a & 0xffff {
                PROMPT_OK => {
                    let edit = GetDlgItem(h, PROMPT_EDIT as i32);
                    let text = window_text(edit);
                    if !GetPropW(h, w("MyFencesLines").as_ptr()).is_null() {
                        ANSWER.set(Some(text.trim_end().chars().take(4000).collect()));
                    } else {
                        let text: String = text.trim().chars().take(40).collect();
                        if edit.is_null() || !text.is_empty() {
                            ANSWER.set(Some(text));
                        }
                    }
                    DestroyWindow(h);
                }
                PROMPT_CANCEL => {
                    DestroyWindow(h);
                }
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(h, msg, a, b),
    }
}

/// Ask for a short name in a small dark window. None if cancelled or empty.
pub unsafe fn ask(title: &str, label: &str, initial: &str) -> Option<String> {
    dialog(title, label, Some(initial), "Save", true, false)
}

/// Edit several lines of text, for a note or task fence. None if cancelled.
pub unsafe fn write(title: &str, label: &str, initial: &str) -> Option<String> {
    dialog(title, label, Some(initial), "Save", true, true)
}

/// A message with one OK button, in the app's dark style.
pub unsafe fn notice(message: &str) {
    dialog("Desktop Cards", message, None, "OK", false, false);
}

/// Ask a yes-or-no question in the same dark window. True if `yes` was chosen.
pub unsafe fn confirm(title: &str, question: &str, yes: &str) -> bool {
    dialog(title, question, None, yes, true, false).is_some()
}

/// The dark prompt: a message, a text box when `initial` is given, and
/// Cancel and `ok` buttons. Enter chooses `ok`, Esc cancels.
unsafe fn dialog(
    title: &str,
    label: &str,
    initial: Option<&str>,
    ok: &str,
    cancel: bool,
    lines: bool,
) -> Option<String> {
    // A note editor is larger, with the buttons pushed down.
    let (wide, tall) = if lines { (460, 340) } else { (360, 148) };
    let shift = tall - 148;
    let grow = wide - 360;
    let class = w("MyFencesPrompt");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(prompt_proc),
        hInstance: GetModuleHandleW(null()),
        hIcon: crate::app_icon(0),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: brushes()[0],
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let mut r = RECT {
        left: 0,
        top: 0,
        right: scale(wide),
        bottom: scale(tall),
    };
    AdjustWindowRectEx(&mut r, style, 0, 0);
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as _, 0);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let h = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_CONTROLPARENT,
        class.as_ptr(),
        w(title).as_ptr(),
        style,
        (area.left + area.right - width) / 2,
        (area.top + area.bottom - height) / 2,
        width,
        height,
        WINDOW.get(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        return None;
    }
    for (attribute, value) in [(20u32, 1u32), (33, 2), (35, BACKGROUND), (34, 0x2e2e2e)] {
        DwmSetWindowAttribute(h, attribute, &value as *const _ as _, 4);
    }
    let child = |class: &str, text: &str, id: usize, style: u32, area: [i32; 4]| {
        // Visible unless it is the hidden Cancel of a notice.
        let style = if id == PROMPT_CANCEL {
            style
        } else {
            style | WS_VISIBLE
        };
        let [x, y, width, height] = area.map(scale);
        let c = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(text).as_ptr(),
            WS_CHILD | style,
            x,
            y,
            width,
            height,
            h,
            id as _,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(c, WM_SETFONT, font() as usize, 1);
        c
    };
    let edit = match initial {
        Some(initial) => {
            child("STATIC", label, 0, 0, [20, 16, 320 + grow, 20]);
            let style = if lines {
                ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32 | WS_VSCROLL
            } else {
                ES_AUTOHSCROLL as u32
            };
            let edit = child(
                "EDIT",
                &initial.replace("\r\n", "\n").replace('\n', "\r\n"),
                PROMPT_EDIT,
                WS_TABSTOP | style,
                [30, 53, 300 + grow, 18 + shift],
            );
            SetWindowTheme(edit, w("DarkMode_Explorer").as_ptr(), null());
            edit
        }
        None => {
            child("STATIC", label, 0, 0, [20, 16, 320, 66]);
            null_mut()
        }
    };
    let cancel = if cancel { WS_VISIBLE } else { 0 };
    child(
        "BUTTON",
        "Cancel",
        PROMPT_CANCEL,
        WS_TABSTOP | BS_OWNERDRAW as u32 | cancel,
        [154 + grow, 96 + shift, 90, 32],
    );
    child(
        "BUTTON",
        ok,
        PROMPT_OK,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [250 + grow, 96 + shift, 90, 32],
    );
    if lines {
        SetPropW(h, w("MyFencesLines").as_ptr(), 1usize as _);
        // Start at the end of the text, ready to add a line.
        SendMessageW(edit, EM_SETSEL, usize::MAX, -1);
    } else if !edit.is_null() {
        SendMessageW(edit, EM_SETSEL, 0, -1);
    }
    ANSWER.set(None);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(if edit.is_null() {
        GetDlgItem(h, PROMPT_OK as i32)
    } else {
        edit
    });
    let mut msg = MSG::default();
    while IsWindow(h) != 0 {
        if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        if msg.message == WM_KEYDOWN && (msg.hwnd == h || IsChild(h, msg.hwnd) != 0) {
            match msg.wParam as u16 {
                // In a note, Enter starts a new line and Ctrl+Enter saves.
                VK_RETURN if !lines || GetKeyState(VK_CONTROL as i32) < 0 => {
                    SendMessageW(h, WM_COMMAND, PROMPT_OK, 0);
                    continue;
                }
                VK_ESCAPE => {
                    DestroyWindow(h);
                    continue;
                }
                _ => {}
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    ANSWER.take()
}

pub unsafe fn visible() -> bool {
    !WINDOW.get().is_null() && GetForegroundWindow() == WINDOW.get()
}

/// Keyboard navigation between controls. Returns true if consumed.
pub unsafe fn message(msg: &MSG) -> bool {
    let h = WINDOW.get();
    if h.is_null() || (msg.hwnd != h && IsChild(h, msg.hwnd) == 0) {
        return false;
    }
    if msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE as usize {
        DestroyWindow(h);
        return true;
    }
    IsDialogMessageW(h, msg) != 0
}

#[cfg(test)]
pub(super) unsafe fn exercise() {
    open(null_mut());
    assert!(!WINDOW.get().is_null());
    for page in 0..PAGES.len() as u8 {
        show_page(page);
        for id in 1..SLOTS {
            let own = PAGE_OF.get()[id];
            if own != 255 {
                let style = GetWindowLongPtrW(control(id), GWL_STYLE) as u32;
                assert_eq!(style & WS_VISIBLE != 0, own == page, "control {id}");
            }
        }
    }
    // The appearance page shows the default look and reads it back.
    let look = work::Look {
        theme: 1,
        tint: 4,
        brightness: Some(70),
        frost: Some(1),
        idle: Some(30),
        corners: 3,
        axis: 1,
        spacing: 18,
        size: 48,
        font: "Georgia".into(),
    };
    work::set_look(look.clone());
    show_page(2);
    assert_eq!(picked_look(), look);
    assert_eq!(Group::new(5).extra.font, "Georgia");
    show_page(3);
    let snap = checked(CHECK);
    command(CHECK, BN_CLICKED);
    assert_eq!(checked(CHECK), !snap);
    command(CHECK, BN_CLICKED);
    assert_eq!(checked(CHECK), snap);
    DestroyWindow(WINDOW.get());
    assert!(WINDOW.get().is_null());
}
