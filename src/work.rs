use super::*;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    io,
};
/// The glass material: a system Acrylic backdrop.
pub const GLASS: u32 = 3;
/// Names of the four fixed workspaces of earlier versions.
const OLD_NAMES: [&str; 4] = ["Work", "Personal", "Gaming", "Design"];
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Tab {
    pub path: String,
    pub filter: String,
}
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Extra {
    pub skip_chameleon: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Fences stacked as tabs share this number; 0 is on its own.
    pub stack: u64,
    /// In a stack, but not the tab in front.
    pub behind: bool,
    pub sort: i32,
    pub spacing: i32,
    pub axis: u8,
    pub font: String,
    pub corners: u32,
    pub border: bool,
    pub no_outline: bool,
    pub shadow: bool,
    pub material: u32,
    /// Glass brightness, 0 to 100; None is the default.
    pub brightness: Option<u8>,
    /// Glass frost: 0 clear, 1 soft blur, 2 frosted; None is frosted.
    pub frost: Option<u8>,
    pub theme: u8,
    /// Shown in every workspace: carried along on each switch.
    pub everywhere: bool,
    /// Visibility in percent while the pointer is elsewhere; None is 100.
    pub idle: Option<u8>,
    pub widget: u8,
    pub text: String,
    /// Tells fences apart when positions are kept per screen setup.
    pub id: u64,
    /// The screen edge it is rolled up on; see roll.rs.
    pub dock: u8,
    /// Stays when everything is hidden.
    pub keep: bool,
    /// Cannot be moved or resized.
    pub locked: bool,
    /// Title: 0 always shown, 1 on hover, 2 hidden.
    pub title: u8,
    /// 0 icons, 1 list, 2 details.
    pub view: u8,
    /// Icon tint, an index into style::TINTS.
    pub hue: u8,
}
/// A number no other fence has.
pub fn new_id() -> u64 {
    static LAST: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_micros() as u64);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    *last = now.max(*last + 1);
    *last
}
/// New files in `folder` that match `filter` are added to the named group.
/// `seen` remembers handled files, so removing one from a group sticks.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Rule {
    /// A further condition on `text`; see TESTS.
    pub test: u8,
    pub text: String,
    pub space: usize,
    pub group: String,
    pub folder: String,
    pub filter: String,
    pub seen: BTreeSet<String>,
    /// The files already there are to be left alone, but the folder's server
    /// has not told us what they are yet.
    pub fresh: bool,
}
/// What a .lnk file opens.
unsafe fn shortcut(path: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::{Win32::System::Com::*, core::GUID};
    if !path.to_lowercase().ends_with(".lnk") {
        return None;
    }
    // Method `i` of a COM object; only the first few are needed.
    unsafe fn method(object: *mut c_void, i: usize) -> *const c_void {
        *(*(object as *const *const *const c_void)).add(i)
    }
    type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    type Load = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
    type GetPath = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32;
    let class = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    let link_id = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    let file_id = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    let mut link = null_mut();
    if CoCreateInstance(
        &class,
        null_mut(),
        CLSCTX_INPROC_SERVER,
        &link_id,
        &mut link,
    ) < 0
    {
        return None;
    }
    let mut result = None;
    let mut file = null_mut();
    let query: Query = std::mem::transmute(method(link, 0));
    if query(link, &file_id, &mut file) >= 0 {
        let load: Load = std::mem::transmute(method(file, 5));
        if load(file, w(path).as_ptr(), 0) >= 0 {
            let mut buf = [0u16; 1024];
            let get_path: GetPath = std::mem::transmute(method(link, 3));
            if get_path(link, buf.as_mut_ptr(), 1024, null_mut(), 0) >= 0 {
                let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
                result = (n > 0).then(|| String::from_utf16_lossy(&buf[..n]));
            }
        }
        let release: Release = std::mem::transmute(method(file, 2));
        release(file);
    }
    let release: Release = std::mem::transmute(method(link, 2));
    release(link);
    result
}
/// Further conditions a rule can have, by index.
pub const TESTS: [&str; 9] = [
    "Any file",
    "Name contains",
    "Name starts with",
    "Name ends with",
    "Name is exactly",
    "Shortcut opens (path contains)",
    "Larger than (MB)",
    "Newer than (days)",
    "Older than (days)",
];
/// A saved copy of a workspace's groups; `saved` is seconds since 1970.
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Layout {
    pub saved: u64,
    pub groups: Vec<Group>,
}
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Space {
    pub name: String,
    /// Groups of this workspace, without the shared ones while it is not shown.
    pub groups: Vec<Group>,
    pub layouts: Vec<Layout>,
    /// Programs (exe names, lower case) that bring this workspace up.
    pub apps: Vec<String>,
}
impl Space {
    fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            groups: vec![Group::new(0)],
            ..Default::default()
        }
    }
}
/// The default appearance: new fences get it, and the dashboard can put it
/// on every fence.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Look {
    pub theme: u8,
    pub tint: u8,
    pub brightness: Option<u8>,
    pub frost: Option<u8>,
    pub idle: Option<u8>,
    pub corners: u32,
    pub axis: u8,
    pub spacing: i32,
    pub size: u8,
    pub font: String,
}
impl Look {
    pub fn of(g: &Group) -> Self {
        let x = &g.extra;
        Self {
            theme: x.theme,
            tint: g.tint,
            brightness: x.brightness,
            frost: x.frost,
            idle: x.idle,
            corners: x.corners,
            axis: x.axis,
            spacing: x.spacing,
            size: g.size,
            font: x.font.clone(),
        }
    }
    pub fn put(&self, g: &mut Group) {
        let x = &mut g.extra;
        x.theme = self.theme;
        x.brightness = self.brightness;
        x.frost = self.frost;
        x.idle = self.idle;
        x.corners = self.corners;
        x.axis = self.axis;
        x.spacing = self.spacing;
        x.font = self.font.clone();
        g.tint = self.tint;
        g.size = self.size;
    }
}
thread_local! {
    /// A copy of the book's default look, readable while the book is borrowed.
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}
/// The default look, if one was set.
pub fn look() -> Option<Look> {
    LOOK.with_borrow(|l| l.clone())
}
/// Set the default look (new fences get it) and save it.
pub fn set_look(l: Look) {
    LOOK.replace(Some(l.clone()));
    BOOK.with_borrow_mut(|b| b.look = Some(l));
    flush();
}
/// Put `l` on the fences of the other workspaces; the shown ones are the
/// caller's.
pub fn look_everywhere(l: &Look) {
    BOOK.with_borrow_mut(|b| {
        let active = b.active;
        for (i, s) in b.spaces.iter_mut().enumerate() {
            if i != active {
                s.groups.iter_mut().for_each(|g| l.put(g));
            }
        }
    });
    flush();
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Book {
    pub rules: Vec<Rule>,
    pub active: usize,
    pub spaces: Vec<Space>,
    pub snap: bool,
    pub motion: bool,
    pub gestures: bool,
    pub auto: bool,
    pub usage: BTreeMap<String, u64>,
    /// Set once groups made before glass became the default are moved to it.
    pub glass: bool,
    /// Show the workspace chip at the top of the desktop.
    pub chip: bool,
    /// The default appearance for new fences.
    pub look: Option<Look>,
    /// Space kept between snapped fences and from the screen edge, in
    /// 96-dpi pixels.
    pub gap: u8,
    /// Resize fences in whole icon rows and columns.
    pub steps: bool,
    pub opt: options::Options,
    /// Everything was hidden when the app closed.
    pub hidden: bool,
    /// The screen setup the fences are placed for, and where each fence was
    /// on other setups, by id.
    pub screen: String,
    pub screens: BTreeMap<String, BTreeMap<u64, [i32; 4]>>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            active: 0,
            spaces: vec![Space::new("Main")],
            snap: true,
            motion: true,
            auto: false,
            gestures: true,
            usage: BTreeMap::new(),
            glass: true,
            chip: true,
            look: None,
            gap: 16,
            steps: true,
            opt: Default::default(),
            hidden: false,
            screen: String::new(),
            screens: BTreeMap::new(),
        }
    }
}
/// The file format of version 1.0: four fixed workspaces.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Old {
    rules: Vec<Rule>,
    active: usize,
    spaces: [Vec<Group>; 4],
    snapshots: [Vec<Vec<Group>>; 4],
    bindings: BTreeMap<String, usize>,
    snap: bool,
    motion: bool,
    gestures: bool,
    auto: bool,
    usage: BTreeMap<String, u64>,
    glass: bool,
}
impl Old {
    /// Each old workspace becomes a named one. Ones never touched (a single
    /// empty default group, nothing saved, linked or ruled) are left out.
    fn upgrade(self) -> Book {
        let mut spaces = Vec::new();
        let mut index = [0usize; 4];
        let mut active = 0;
        for (i, (groups, snapshots)) in self.spaces.into_iter().zip(self.snapshots).enumerate() {
            let apps: Vec<_> = self
                .bindings
                .iter()
                .filter(|(_, s)| **s == i)
                .map(|(a, _)| a.clone())
                .collect();
            let untouched = groups.len() == 1
                && groups[0].items.is_empty()
                && groups[0].extra.tabs.is_empty()
                && groups[0].extra.widget == 0
                && groups[0].name == OLD_NAMES[i];
            if untouched
                && i != self.active
                && snapshots.is_empty()
                && apps.is_empty()
                && !self.rules.iter().any(|r| r.space == i)
            {
                continue;
            }
            if i == self.active {
                active = spaces.len();
            }
            index[i] = spaces.len();
            spaces.push(Space {
                name: OLD_NAMES[i].into(),
                groups,
                layouts: snapshots
                    .into_iter()
                    .map(|groups| Layout { saved: 0, groups })
                    .collect(),
                apps,
            });
        }
        let mut rules = self.rules;
        for r in &mut rules {
            r.space = index[r.space.min(3)];
        }
        Book {
            rules,
            active,
            spaces,
            snap: self.snap,
            motion: self.motion,
            gestures: self.gestures,
            auto: self.auto,
            usage: self.usage,
            glass: self.glass,
            chip: true,
            look: None,
            gap: 16,
            steps: true,
            opt: Default::default(),
            hidden: false,
            screen: String::new(),
            screens: BTreeMap::new(),
        }
    }
}
impl Book {
    fn validate(&self) -> io::Result<()> {
        if self.spaces.is_empty()
            || self.active >= self.spaces.len()
            || self.rules.iter().any(|r| r.space >= self.spaces.len())
            || self
                .spaces
                .iter()
                .flat_map(|s| &s.layouts)
                .any(|l| l.groups.is_empty())
        {
            return Err(io::Error::other("Invalid workspace data"));
        }
        Ok(())
    }
    /// Reads version 2, else upgrades version 1, else the original layout file.
    fn load(path: &Path, old: &Path, legacy: &Path) -> io::Result<Self> {
        let mut b = match fs::read(path) {
            Ok(buf) => serde_json::from_slice(&buf)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => match fs::read(old) {
                Ok(buf) => serde_json::from_slice::<Old>(&buf)?.upgrade(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let mut b = Self::default();
                    b.spaces[0].groups = read(legacy)?;
                    b.glass = false;
                    b
                }
                Err(e) => return Err(e),
            },
            Err(e) => return Err(e),
        };
        b.validate()?;
        b.glassify();
        for s in &mut b.spaces {
            split_tabs(&mut s.groups);
            for l in &mut s.layouts {
                split_tabs(&mut l.groups);
            }
            let saved = s.layouts.iter_mut().flat_map(|l| &mut l.groups);
            for g in s.groups.iter_mut().chain(saved) {
                if g.extra.id == 0 {
                    g.extra.id = new_id();
                }
            }
        }
        if b.spaces[b.active].groups.is_empty() {
            b.spaces[b.active].groups.push(Group::new(0));
        }
        Ok(b)
    }
    /// Move groups still on the wallpaper look to glass, once.
    fn glassify(&mut self) {
        if self.glass {
            return;
        }
        for s in &mut self.spaces {
            let saved = s.layouts.iter_mut().flat_map(|l| &mut l.groups);
            for g in s.groups.iter_mut().chain(saved) {
                if g.extra.material == 0 {
                    g.extra.material = GLASS;
                }
            }
        }
        self.glass = true;
    }
    /// Remove workspace `i` (not the shown one) and renumber what points past it.
    fn remove_space(&mut self, i: usize) {
        if self.spaces.len() < 2 || i >= self.spaces.len() || i == self.active {
            return;
        }
        self.spaces.remove(i);
        self.rules.retain(|r| r.space != i);
        for r in &mut self.rules {
            if r.space > i {
                r.space -= 1;
            }
        }
        if self.active > i {
            self.active -= 1;
        }
    }
    /// The shown fences went from `old` to what they are now: rules go along
    /// with a fence that got another name, unless one of the old name is left.
    fn follow_renames(&mut self, old: &[Group]) {
        let now = self.spaces[self.active].groups.clone();
        for was in old.iter().filter(|g| g.extra.id != 0) {
            let Some(is) = now.iter().find(|g| g.extra.id == was.extra.id) else {
                continue;
            };
            if is.name == was.name {
                continue;
            }
            for r in self.rules.iter_mut().filter(|r| r.group == was.name) {
                let here = r.space == self.active || is.extra.everywhere;
                let left = |g: &Group| g.name == was.name;
                if here && !self.spaces[r.space].groups.iter().any(left) {
                    r.group = is.name.clone();
                }
            }
        }
    }
    /// Link `app` to workspace `i`, or unlink it if it already is.
    fn toggle_app(&mut self, i: usize, app: &str) {
        let linked = self.spaces[i].apps.iter().any(|a| a == app);
        for s in &mut self.spaces {
            s.apps.retain(|a| a != app);
        }
        if !linked {
            self.spaces[i].apps.push(app.into());
            self.auto = true;
        }
    }
    /// Place every fence for the screen setup `key`: where it was last time,
    /// else as it is or scaled. True if the setup changed.
    fn adapt(&mut self, key: &str) -> bool {
        if self.screen == key || key.is_empty() {
            return false;
        }
        let old = std::mem::replace(&mut self.screen, key.into());
        let known = self.screens.get(key).cloned().unwrap_or_default();
        let mut past = BTreeMap::new();
        for g in self.spaces.iter_mut().flat_map(|s| &mut s.groups) {
            past.insert(g.extra.id, g.bounds);
            if let Some(b) = known.get(&g.extra.id) {
                g.bounds = *b;
            } else if self.opt.screens == 1 && !old.is_empty() {
                g.bounds = rescale(g.bounds, &parse(&old), &parse(key));
            }
        }
        if !old.is_empty() {
            self.screens.insert(old, past);
        }
        true
    }
    fn store(&self, path: &Path) -> io::Result<()> {
        self.validate()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("new");
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(&tmp, bytes)?;
        fs::File::options().write(true).open(&tmp)?.sync_all()?;
        if path.exists() {
            fs::copy(path, path.with_extension("bak"))?;
        }
        fs::rename(tmp, path)
    }
}
/// The screens as text: "left,top,right,bottom;..." from left to right.
fn screens() -> String {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, out: isize) -> i32 {
        let r = &*r;
        (*(out as *mut Vec<[i32; 4]>)).push([r.left, r.top, r.right, r.bottom]);
        1
    }
    let mut all: Vec<[i32; 4]> = vec![];
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(each), &mut all as *mut _ as isize);
    }
    all.sort();
    let text = |r: &[i32; 4]| r.map(|v| v.to_string()).join(",");
    all.iter().map(text).collect::<Vec<_>>().join(";")
}
fn parse(key: &str) -> Vec<[i32; 4]> {
    key.split(';')
        .filter_map(|m| {
            let v: Vec<i32> = m.split(',').filter_map(|n| n.parse().ok()).collect();
            v.try_into().ok()
        })
        .collect()
}
/// Move `b` (x, y, width, height) from its screen to the matching new one,
/// in proportion. A screen that is gone gives its fences to the main one.
fn rescale(b: [i32; 4], old: &[[i32; 4]], new: &[[i32; 4]]) -> [i32; 4] {
    let centre = [b[0] + b[2] / 2, b[1] + b[3] / 2];
    let holds =
        |m: &[i32; 4], p: [i32; 2]| (m[0]..m[2]).contains(&p[0]) && (m[1]..m[3]).contains(&p[1]);
    let main = |all: &[[i32; 4]]| all.iter().position(|m| holds(m, [0, 0])).unwrap_or(0);
    let i = old
        .iter()
        .position(|m| holds(m, centre))
        .unwrap_or(main(old));
    let target = if i == main(old) || old.len() != new.len() {
        main(new)
    } else {
        i
    };
    let (Some(from), Some(to)) = (old.get(i), new.get(target)) else {
        return b;
    };
    let mut out = b;
    for axis in 0..2 {
        let ratio = (to[axis + 2] - to[axis]) as f64 / (from[axis + 2] - from[axis]).max(1) as f64;
        out[axis] = to[axis] + ((b[axis] - from[axis]) as f64 * ratio).round() as i32;
        out[axis + 2] = (b[axis + 2] as f64 * ratio).round() as i32;
    }
    out
}
/// The screens changed and settled: put the fences where they belong there.
pub unsafe fn screens_changed() {
    if BUSY.get() {
        return;
    }
    let gs = groups();
    let next = BOOK.with_borrow_mut(|b| {
        let active = b.active;
        b.spaces[active].groups = gs;
        b.adapt(&screens()).then(|| b.spaces[active].groups.clone())
    });
    let Some(next) = next else { return };
    PANELS.with_borrow_mut(|v| {
        for (p, g) in v.iter_mut().zip(next) {
            p.g.bounds = g.bounds;
        }
    });
    for p in PANELS.with_borrow(|v| v.clone()) {
        let mut shown = p.clone();
        shown.g.bounds = monitor_bounds(p.g.bounds);
        tools::position(&shown);
        style::update(&p);
    }
    flush();
}

/// Daily copies of the saved data, newest first: (label, file).
pub fn backups() -> Vec<(String, PathBuf)> {
    let mut all: Vec<PathBuf> = fs::read_dir(backup_folder())
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    all.retain(|p| p.extension().is_some_and(|e| e == "json"));
    all.sort_by_key(|p| p.file_stem().map(|s| s.to_os_string()));
    all.reverse();
    all.into_iter()
        .map(|p| {
            let name = p.file_stem().unwrap_or_default().to_string_lossy();
            let label = match name.strip_suffix(RESTORING) {
                Some(day) => format!("{day}   \u{00B7}  before the last restore"),
                None => name.to_string(),
            };
            let n: usize = fs::read(&p)
                .ok()
                .and_then(|d| serde_json::from_slice::<Book>(&d).ok())
                .map_or(0, |b| b.spaces.iter().map(|s| s.groups.len()).sum());
            (format!("{label}   \u{00B7}  {n} cards"), p)
        })
        .collect()
}
const RESTORING: &str = " before restoring";
fn backup_folder() -> PathBuf {
    layout().with_file_name("backups")
}
/// Files to remove, by stem: daily ones past the newest seven, and copies
/// made by a restore past the newest.
fn outdated(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    let (mut days, mut restores): (Vec<_>, Vec<_>) = names.into_iter().partition(|n| n.len() == 10);
    restores.retain(|n| n.ends_with(RESTORING));
    days.truncate(days.len().saturating_sub(7));
    restores.truncate(restores.len().saturating_sub(1));
    days.extend(restores);
    days
}
fn prune() {
    let folder = backup_folder();
    let names = fs::read_dir(&folder)
        .map(|d| {
            d.flatten()
                .filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    for n in outdated(names) {
        let _ = fs::remove_file(folder.join(format!("{n}.json")));
    }
}
fn today() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
/// Once a day, copy the saved data as it is before that day's changes.
pub fn back_up() {
    thread_local! {
        static DONE: RefCell<String> = const { RefCell::new(String::new()) };
    }
    let day = today();
    if cfg!(test) || DONE.with_borrow(|d| *d == day) || !BOOK.with_borrow(|b| b.opt.backups) {
        return;
    }
    DONE.replace(day.clone());
    let folder = backup_folder();
    let file = folder.join(format!("{day}.json"));
    if file.exists() || !path().exists() || fs::create_dir_all(&folder).is_err() {
        return;
    }
    if fs::copy(path(), &file).is_ok() {
        prune();
    }
}
/// Go back to a daily copy. What is there now is kept as a copy of its own.
pub unsafe fn restore_backup(file: &Path) -> io::Result<()> {
    let none = Path::new("");
    let mut b = Book::load(file, none, none)?;
    flush();
    let now = backup_folder().join(format!("{}{RESTORING}.json", today()));
    // `file` may be that copy itself; it is read already.
    fs::copy(path(), now)?;
    prune();
    b.adapt(&screens());
    b.hidden = false;
    let gs = b.spaces[b.active].groups.clone();
    LOOK.replace(b.look.clone());
    BOOK.replace(b);
    HISTORY.take();
    rebuild(gs);
    options::applied();
    crate::chip::update();
    Ok(())
}
#[derive(Default)]
struct History {
    undo: Vec<Vec<Group>>,
    redo: Vec<Vec<Group>>,
}
impl History {
    fn push(&mut self, old: Vec<Group>) {
        self.redo.clear();
        self.undo.push(old);
        if self.undo.len() > 32 {
            self.undo.remove(0);
        }
    }
    fn step(&mut self, current: Vec<Group>, redo: bool) -> Option<Vec<Group>> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let next = from.pop()?;
        to.push(current);
        Some(next)
    }
}
thread_local! {
 pub static BOOK:RefCell<Book>=RefCell::new(Book::default());
 static HISTORY:RefCell<History>=RefCell::new(History::default());
 pub static HIDDEN:Cell<bool>=const{Cell::new(false)};
 pub static BUSY:Cell<bool>=const{Cell::new(false)};
}
pub fn groups() -> Vec<Group> {
    PANELS.with_borrow(|v| v.iter().map(|p| p.g.clone()).collect())
}
fn path() -> PathBuf {
    layout().with_file_name("workspaces-v2.json")
}
pub fn load() -> io::Result<Vec<Group>> {
    let old = layout().with_file_name("workspaces-v1.json");
    let first = !cfg!(test)
        && !path().try_exists()?
        && !old.try_exists()?
        && !layout().try_exists()?
        && !path().with_extension("bak").try_exists()?;
    let mut b = Book::load(&path(), &old, &layout())?;
    if first {
        b.spaces[0].groups = unsafe { starter() };
    }
    if !cfg!(test) {
        b.adapt(&screens());
    }
    if first {
        b.store(&path())?;
    }
    let groups = b.spaces[b.active].groups.clone();
    LOOK.replace(b.look.clone());
    BOOK.replace(b);
    Ok(groups)
}
pub fn flush() -> bool {
    if cfg!(test) {
        return true;
    }
    if let Err(e) = BOOK.with_borrow(|b| b.store(&path())) {
        alert(&format!("Unable to save workspace. {e}"));
        return false;
    }
    true
}
pub fn record(gs: &[Group]) {
    if cfg!(test) {
        if let Err(e) = write(&layout(), gs) {
            alert(&e.to_string())
        }
        return;
    }
    BOOK.with_borrow_mut(|b| {
        let slot = &mut b.spaces[b.active].groups;
        if slot != gs {
            let old = std::mem::replace(slot, gs.to_vec());
            b.follow_renames(&old);
            HISTORY.with_borrow_mut(|h| h.push(old));
        }
    });
    if flush() {
        desktop::sync(gs)
    }
}
pub unsafe fn rebuild(mut gs: Vec<Group>) {
    if gs.is_empty() {
        return;
    }
    stack::tidy(&mut gs);
    hiding::end_peek();
    select::clear();
    BUSY.set(true);
    let old = PANELS.take();
    if let Some(p) = old.first() {
        tray(p.hw, NIM_DELETE);
    }
    for g in gs.iter().cloned() {
        create(g)
    }
    if PANELS.with_borrow(|v| v.len()) != gs.len() {
        let failed = PANELS.replace(old);
        for p in failed {
            tray(p.hw, NIM_DELETE);
            dispose(&p)
        }
        if let Some(h) = first() {
            tray(h, NIM_ADD)
        }
        BUSY.set(false);
        return;
    }
    for p in old {
        dispose(&p)
    }
    HIDDEN.set(false);
    BOOK.with_borrow_mut(|b| b.hidden = false);
    BUSY.set(false);
    hiding::apply();
    if flush() {
        desktop::sync(&gs)
    }
}
unsafe fn dispose(p: &Panel) {
    if IsWindow(p.hw) == 0 {
        return;
    }
    let icons = SendMessageW(p.list, LVM_SETIMAGELIST, 0, 0);
    if icons != 0 {
        ImageList_Destroy(icons);
    }
    DestroyWindow(p.hw);
}
pub fn first() -> Option<HWND> {
    PANELS.with_borrow(|v| v.first().map(|p| p.hw))
}
pub fn count() -> usize {
    BOOK.with_borrow(|b| b.spaces.len())
}
pub fn active() -> usize {
    BOOK.with_borrow(|b| b.active)
}
pub fn name(i: usize) -> String {
    BOOK.with_borrow(|b| b.spaces.get(i).map(|s| s.name.clone()).unwrap_or_default())
}
/// Groups a workspace shows: its own, plus the shared ones.
pub fn group_count(i: usize) -> usize {
    if i == active() {
        return PANELS.with_borrow(|v| v.len());
    }
    let shared = groups().iter().filter(|g| g.extra.everywhere).count();
    BOOK.with_borrow(|b| b.spaces.get(i).map_or(0, |s| s.groups.len())) + shared
}
/// Show workspace `i`. Groups shown everywhere move along with the switch.
pub unsafe fn switch(i: usize) {
    if i >= count() || active() == i {
        return;
    }
    let (shared, own): (Vec<_>, Vec<_>) = groups().into_iter().partition(|g| g.extra.everywhere);
    let gs = BOOK.with_borrow_mut(|b| {
        b.spaces[b.active].groups = own;
        b.active = i;
        let mut gs = b.spaces[i].groups.clone();
        gs.extend(shared);
        if gs.is_empty() {
            gs.push(Group::new(0));
        }
        b.spaces[i].groups = gs.clone();
        gs
    });
    HISTORY.take();
    rebuild(gs);
    crate::chip::update();
    crate::chip::toast(&name(i));
}
/// Step to the next or previous workspace, wrapping around.
pub unsafe fn cycle(forward: bool) {
    let n = count();
    let i = active();
    switch(if forward {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    })
}
fn template(area: [i32; 4]) -> [Group; 2] {
    let [x, y, w, h] = area;
    let inset = (w / 80).clamp(0, 24);
    let width = 442.min(w - 2 * inset);
    let gap = (h / 14).min(74);
    let top = (h / 13).min(80);
    let height = ((h - top - gap - 10) / 2).min(426);
    let mut groups = [Group::plain(0), Group::plain(1)];
    for (i, g) in groups.iter_mut().enumerate() {
        g.name = ["Applications", "Files and Folders"][i].into();
        g.bounds = [
            x + w - width - inset,
            y + top + i as i32 * (height + gap),
            width,
            height,
        ];
        g.size = 32;
        g.extra.spacing = -10;
    }
    groups
}
fn application(path: &Path, folder: bool) -> bool {
    !folder
        && matches!(
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "lnk" | "url" | "appref-ms" | "exe" | "com" | "msc" | "bat" | "cmd" | "msi"
        )
}
unsafe fn starter() -> Vec<Group> {
    let mut r = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) == 0 {
        r.right = GetSystemMetrics(SM_CXSCREEN);
        r.bottom = GetSystemMetrics(SM_CYSCREEN);
    }
    let mut groups = template([r.left, r.top, r.right - r.left, r.bottom - r.top]);
    // Include already fenced Desktop files when applying the template again:
    // their hidden attribute excludes them from an ordinary scan.
    if let Some(path) = tools::known(&FOLDERID_Desktop) {
        let mut items = scan(&Tab {
            path: path.clone(),
            filter: String::new(),
        })
        .unwrap_or_default();
        let public = tools::known(&FOLDERID_PublicDesktop).map(PathBuf::from);
        let mut shared = BTreeSet::new();
        for g in self::groups() {
            for item in g.items {
                if g.extra.everywhere {
                    shared.insert(item);
                    continue;
                }
                let p = Path::new(&item);
                // Preserve already managed public shortcuts without enrolling
                // new machine-wide items or requesting elevation on first run.
                if (p.parent() == Some(Path::new(&path))
                    || (g.hide
                        && public
                            .as_deref()
                            .is_some_and(|root| p.parent() == Some(root))))
                    && p.exists()
                {
                    items.push(item);
                }
            }
        }
        items.retain(|p| !shared.contains(p));
        items.sort_unstable();
        items.dedup();
        for item in items {
            let p = Path::new(&item);
            let folder = p.is_dir()
                || (item.to_ascii_lowercase().ends_with(".lnk")
                    && shortcut(&item).is_some_and(|t| {
                        if remote::is(&t) {
                            Path::new(&t).extension().is_none()
                        } else {
                            Path::new(&t).is_dir()
                        }
                    }));
            groups[usize::from(!application(p, folder))].add(item);
        }
    }
    groups.into()
}
pub unsafe fn starter_space() {
    let mut space = Space::new("Desktop");
    space.groups = starter();
    BOOK.with_borrow_mut(|b| b.spaces.push(space));
    switch(count() - 1)
}
#[cfg(test)]
#[test]
fn starter_layout_and_types() {
    for [x, y, w, h] in [[0, 0, 1920, 1015], [-1280, 20, 1280, 680], [0, 0, 800, 560]] {
        let [a, b] = template([x, y, w, h]);
        assert_ne!(a.extra.id, b.extra.id);
        assert_eq!(a.bounds[0], b.bounds[0]);
        assert!(a.bounds[0] >= x && a.bounds[0] + a.bounds[2] <= x + w);
        assert!(a.bounds[1] + a.bounds[3] < b.bounds[1] && b.bounds[1] + b.bounds[3] <= y + h);
    }
    assert!(application(Path::new("Editor.LNK"), false));
    assert!(!application(Path::new("Docs.lnk"), true));
    assert!(!application(Path::new("Notes.pdf"), false));
}
pub unsafe fn new_space(name: &str) {
    BOOK.with_borrow_mut(|b| b.spaces.push(Space::new(name)));
    flush();
    switch(count() - 1)
}
pub fn rename_space(i: usize, name: &str) {
    BOOK.with_borrow_mut(|b| {
        if let Some(s) = b.spaces.get_mut(i) {
            s.name = name.into()
        }
    });
    flush();
    unsafe { crate::chip::update() }
}
/// Delete a workspace and its groups (never the files). Deleting the shown
/// one switches to its neighbour first.
pub unsafe fn delete_space(i: usize) {
    if count() < 2 || i >= count() {
        return;
    }
    if i == active() {
        switch(if i == 0 { 1 } else { i - 1 });
    }
    BOOK.with_borrow_mut(|b| b.remove_space(i));
    flush();
    crate::chip::update()
}
pub fn toggle_app(i: usize, app: &str) {
    BOOK.with_borrow_mut(|b| {
        if i < b.spaces.len() {
            b.toggle_app(i, app)
        }
    });
    flush();
}
/// Workspace linked to `app`, if any.
pub fn linked(app: &str) -> Option<usize> {
    BOOK.with_borrow(|b| {
        b.spaces
            .iter()
            .position(|s| s.apps.iter().any(|a| a == app))
    })
}
pub unsafe fn history(redo: bool) {
    let next = HISTORY.with_borrow_mut(|h| h.step(groups(), redo));
    if let Some(gs) = next {
        BOOK.with_borrow_mut(|b| {
            let old = std::mem::replace(&mut b.spaces[b.active].groups, gs.clone());
            b.follow_renames(&old);
        });
        rebuild(gs)
    }
}
/// Save the shown groups as a layout of this workspace; the last 8 are kept.
pub fn snapshot() {
    let saved = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    BOOK.with_borrow_mut(|b| {
        let s = &mut b.spaces[b.active].layouts;
        s.push(Layout {
            saved,
            groups: groups(),
        });
        if s.len() > 8 {
            s.remove(0);
        }
    });
    flush();
}
/// Saved layouts of the shown workspace, newest first: (label, group count).
pub fn layouts() -> Vec<(String, usize)> {
    BOOK.with_borrow(|b| {
        b.spaces[b.active]
            .layouts
            .iter()
            .rev()
            .map(|l| (when(l.saved), l.groups.len()))
            .collect()
    })
}
/// Restore the `index`th newest saved layout.
pub unsafe fn restore(index: usize) {
    let next = BOOK.with_borrow(|b| {
        b.spaces[b.active]
            .layouts
            .iter()
            .rev()
            .nth(index)
            .map(|l| l.groups.clone())
    });
    if let Some(gs) = next {
        record(&gs);
        rebuild(gs)
    }
}
/// "Today 2:14 PM", "Yesterday 9:03 AM" or "Dec 12, 4:40 PM".
pub fn when(saved: u64) -> String {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        Storage::FileSystem::FileTimeToLocalFileTime,
        System::{SystemInformation::GetLocalTime, Time::FileTimeToSystemTime},
    };
    if saved == 0 {
        return "Earlier".into();
    }
    let local = |secs: u64| unsafe {
        let ticks = secs * 10_000_000 + 116_444_736_000_000_000;
        let utc = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let mut ft = FILETIME::default();
        let mut st = SYSTEMTIME::default();
        FileTimeToLocalFileTime(&utc, &mut ft);
        FileTimeToSystemTime(&ft, &mut st);
        st
    };
    let t = local(saved);
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    let today = (now.wYear, now.wMonth, now.wDay);
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let y = local(now_secs.saturating_sub(86_400));
    let hour = match t.wHour % 12 {
        0 => 12,
        h => h,
    };
    let clock = format!(
        "{hour}:{:02} {}",
        t.wMinute,
        if t.wHour < 12 { "AM" } else { "PM" }
    );
    let day = (t.wYear, t.wMonth, t.wDay);
    if day == today {
        format!("Today {clock}")
    } else if day == (y.wYear, y.wMonth, y.wDay) {
        format!("Yesterday {clock}")
    } else {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        format!(
            "{} {}, {clock}",
            MONTHS[(t.wMonth as usize + 11) % 12],
            t.wDay
        )
    }
}
pub unsafe fn hide() {
    hiding::set(!HIDDEN.get())
}
pub fn opened(path: &str) {
    BOOK.with_borrow_mut(|b| *b.usage.entry(path.into()).or_default() += 1);
    flush();
}
/// Whether a folder fence or rule takes a file of this name.
pub fn wanted(name: &str, filter: &str) -> bool {
    !name.starts_with('.')
        && ![".crdownload", ".part", ".tmp"]
            .iter()
            .any(|end| name.ends_with(end))
        && matched(name, filter)
}
pub fn matched(name: &str, filter: &str) -> bool {
    let name = name.to_lowercase();
    let ext = name.rsplit_once('.').map(|p| p.1).unwrap_or("");
    filter.trim().is_empty()
        || filter
            .split(',')
            .map(|s| {
                s.trim()
                    .trim_start_matches("*.")
                    .trim_start_matches('.')
                    .to_lowercase()
            })
            .any(|x| {
                !x.is_empty() && (x == ext || x.strip_prefix('~').is_some_and(|v| name.contains(v)))
            })
}
/// What a folder holds now, without ever waiting for another computer. None
/// if it cannot be read, or its server has not answered yet.
pub fn contents(t: &Tab) -> Option<Vec<String>> {
    if remote::is(&t.path) {
        remote::scan(&t.path, &t.filter)
    } else {
        scan(t).ok()
    }
}
pub fn scan(t: &Tab) -> io::Result<Vec<String>> {
    use std::os::windows::fs::MetadataExt;
    let mut result = vec![];
    for entry in fs::read_dir(&t.path)?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !wanted(&name, &t.filter) {
            continue;
        }
        if entry.metadata().is_ok_and(|m| m.file_attributes() & 6 == 0) {
            result.push(entry.path().to_string_lossy().to_string());
        }
    }
    result.sort_unstable();
    Ok(result)
}
pub fn sort(items: &mut [String], by: i32) {
    match by {
        8..=10 => {
            items.sort_by_cached_key(|s| {
                let p = Path::new(s);
                (
                    if by == 10 {
                        p.extension()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                    } else {
                        String::new()
                    },
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
            });
            if by == 9 {
                items.reverse()
            }
        }
        13 => items
            .sort_by_cached_key(|s| std::cmp::Reverse(remote::meta(s).and_then(|m| m.modified))),
        14 => {
            items.sort_by_cached_key(|s| std::cmp::Reverse(remote::meta(s).map_or(0, |m| m.size)))
        }
        15 => BOOK.with_borrow(|b| {
            items.sort_by_cached_key(|s| std::cmp::Reverse(*b.usage.get(s).unwrap_or(&0)))
        }),
        _ => {}
    }
}
/// The folder a folder fence shows. Other fences show the files added to them.
pub fn tab(g: &Group) -> Option<&Tab> {
    g.extra.tabs.first()
}
/// A folder fence's name: the folder's, or the kind of files it filters for.
pub fn folder_name(t: &Tab) -> String {
    if !t.filter.is_empty() {
        return match t.filter.split(',').next().unwrap_or("") {
            "pdf" if t.filter.contains("docx") => "Docs".into(),
            "png" if t.filter.contains("jpg") => "Images".into(),
            "zip" if t.filter.contains("exe") => "Packages".into(),
            "mp3" if t.filter.contains("mp4") => "Media".into(),
            _ => t.filter.clone(),
        };
    }
    // The top of a share or drive has no file name: \\nas\media, Z:\
    match Path::new(&t.path).file_name() {
        Some(name) => name.to_string_lossy().to_string(),
        None => {
            let path = t.path.trim_end_matches('\\');
            path.rsplit('\\').next().unwrap_or(path).to_string()
        }
    }
}
/// Fences used to have tabs: their own files plus folders. Now a fence is one
/// or the other, so a tabbed fence keeps its own files (or its first folder)
/// and each other folder becomes a fence of its own beside it.
fn split_tabs(groups: &mut Vec<Group>) {
    let mut added = Vec::new();
    for g in groups.iter_mut() {
        let tabs = std::mem::take(&mut g.extra.tabs);
        g.extra.active = 0;
        let mut rest = tabs.into_iter();
        if g.items.is_empty()
            && let Some(first) = rest.next()
        {
            g.extra.tabs = vec![first];
            g.extra.active = 1;
        }
        for (k, t) in rest.enumerate() {
            let mut f = g.clone();
            f.items.clear();
            f.extra.id = new_id();
            f.name = folder_name(&t);
            f.extra.tabs = vec![t];
            f.extra.active = 1;
            f.extra.text.clear();
            f.extra.widget = 0;
            f.bounds[0] += (k as i32 + 1) * (g.bounds[2] + 16);
            added.push(f);
        }
    }
    groups.extend(added);
}
pub fn visible(g: &Group) -> Vec<String> {
    if let Some(t) = tab(g) {
        let mut v = contents(t).unwrap_or_default();
        sort(&mut v, g.extra.sort);
        v
    } else {
        g.items.clone()
    }
}
impl Rule {
    /// Files not handled before. Entries are never forgotten: a file hidden by
    /// grouping drops out of the scan and must not count as new when it returns.
    fn take_new(&mut self, found: Vec<String>) -> Vec<String> {
        found
            .into_iter()
            .filter(|p| self.seen.insert(p.clone()))
            .collect()
    }
    /// None while the folder is on a server that has not answered.
    fn scan(&self) -> Option<Vec<String>> {
        let mut found = contents(&Tab {
            path: self.folder.clone(),
            filter: self.filter.clone(),
        })?;
        found.retain(|p| self.passes(p));
        Some(found)
    }
    fn passes(&self, path: &str) -> bool {
        let want = self.text.trim().to_lowercase();
        if self.test == 0 || want.is_empty() {
            return true;
        }
        let name = list::label(path).to_lowercase();
        let file = Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let stem = Path::new(&file)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let number = want.parse::<f64>().ok();
        let meta = || remote::meta(path);
        let days = || {
            let t = meta()?.modified?;
            Some(t.elapsed().unwrap_or_default().as_secs_f64() / 86_400.)
        };
        match (self.test, number) {
            (1, _) => name.contains(&want),
            (2, _) => name.starts_with(&want),
            (3, _) => file.ends_with(&want) || stem.ends_with(&want),
            (4, _) => file == want || stem == want,
            // Reading a shortcut on another computer could hang.
            (5, _) => {
                !remote::is(path)
                    && unsafe { shortcut(path) }.is_some_and(|t| t.to_lowercase().contains(&want))
            }
            (6, Some(n)) => meta().is_some_and(|m| m.size as f64 > n * 1_048_576.),
            (7, Some(n)) => days().is_some_and(|d| d < n),
            (8, Some(n)) => days().is_some_and(|d| d > n),
            _ => false,
        }
    }
}
pub unsafe fn add_rule(mut rule: Rule, existing: bool) {
    rule.space = active();
    if !existing {
        match rule.scan() {
            Some(found) => drop(rule.take_new(found)),
            None => rule.fresh = true,
        }
    }
    BOOK.with_borrow_mut(|b| b.rules.push(rule));
    flush();
    apply_rules();
}
pub fn remove_rule(i: usize) {
    BOOK.with_borrow_mut(|b| {
        if i < b.rules.len() {
            b.rules.remove(i);
        }
    });
    flush();
}
/// Move rule `i` up or down; the first rule a file matches gets it. Returns
/// where the rule is now.
pub fn move_rule(i: usize, up: bool) -> usize {
    let to = BOOK.with_borrow_mut(|b| {
        let to = if up { i.saturating_sub(1) } else { i + 1 };
        if i >= b.rules.len() || to >= b.rules.len() {
            return i;
        }
        b.rules.swap(i, to);
        to
    });
    flush();
    to
}
/// Apply the shown workspace's rules to files that are already there too.
pub unsafe fn run_rules() {
    BOOK.with_borrow_mut(|b| {
        let active = b.active;
        for r in b.rules.iter_mut().filter(|r| r.space == active) {
            r.seen.clear();
            r.fresh = false;
        }
    });
    apply_rules();
    flush();
}
/// What each rule takes, in order: a file goes to the first rule it matches.
fn claim(rules: &mut [Rule], active: usize) -> Vec<(String, Vec<String>)> {
    let mut taken = BTreeSet::new();
    let mut out = vec![];
    for r in rules.iter_mut().filter(|r| r.space == active) {
        let Some(found) = r.scan() else { continue };
        let mut new = r.take_new(found.clone());
        if std::mem::take(&mut r.fresh) {
            new.clear();
        }
        new.retain(|p| !taken.contains(p));
        taken.extend(found);
        if !new.is_empty() {
            out.push((r.group.clone(), new));
        }
    }
    out
}
pub unsafe fn apply_rules() {
    if hiding::gone() || BUSY.get() {
        return;
    }
    let (pending, settled) = BOOK.with_borrow_mut(|b| {
        let active = b.active;
        let fresh = |rules: &[Rule]| rules.iter().filter(|r| r.fresh).count();
        let before = fresh(&b.rules);
        let pending = claim(&mut b.rules, active);
        (pending, before != fresh(&b.rules))
    });
    if pending.is_empty() {
        if settled {
            flush();
        }
        return;
    }
    for (name, files) in pending {
        let target = PANELS.with_borrow(|v| v.iter().find(|p| p.g.name == name).map(|p| p.hw));
        if let Some(h) = target {
            change(h, |g| files.into_iter().for_each(|f| g.add(f)));
            refresh(h);
        } else {
            let mut g = Group::new(PANELS.with_borrow(|v| v.len()) as i32);
            g.name = name;
            g.items = files;
            place(&mut g);
            create(g);
            save();
        }
    }
    flush();
}
/// First grid position in `area` (left, top, right, bottom) clear of `taken`.
fn free_spot(area: [i32; 4], size: [i32; 2], taken: &[[i32; 4]]) -> Option<[i32; 2]> {
    let [left, top, right, bottom] = area;
    let overlaps = |x: i32, y: i32| {
        taken.iter().any(|&[tx, ty, tw, th]| {
            x < tx + tw && tx < x + size[0] && y < ty + th && ty < y + size[1]
        })
    };
    (top + 16..=bottom - size[1])
        .step_by(16)
        .flat_map(|y| {
            (left + 16..=right - size[0])
                .step_by(16)
                .map(move |x| (x, y))
        })
        .find(|&(x, y)| !overlaps(x, y))
        .map(|(x, y)| [x, y])
}
/// Put a group the app creates itself where it covers nothing, if there is room.
pub unsafe fn place(g: &mut Group) {
    let mut r = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as _, 0) == 0 {
        return;
    }
    let taken: Vec<_> = groups()
        .iter()
        .map(|g| roll::frame(null_mut(), g))
        .collect();
    let size = [g.bounds[2], g.bounds[3]];
    if let Some([x, y]) = free_spot([r.left, r.top, r.right, r.bottom], size, &taken) {
        g.bounds[0] = x;
        g.bounds[1] = y;
    }
}
/// The smallest a group can be saved at.
pub const MIN: [i32; 2] = [96, 48];
pub unsafe fn monitor_bounds(mut b: [i32; 4]) -> [i32; 4] {
    let monitor = MonitorFromPoint(POINT { x: b[0], y: b[1] }, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return b;
    }
    let r = info.rcWork;
    // The window itself enforces the real minimum: one icon, one row.
    b[2] = b[2].clamp(MIN[0], (r.right - r.left).max(MIN[0]));
    b[3] = b[3].clamp(MIN[1], (r.bottom - r.top).max(MIN[1]));
    b[0] = b[0].clamp(r.left, (r.right - b[2]).max(r.left));
    b[1] = b[1].clamp(r.top, (r.bottom - b[3]).max(r.top));
    b
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screens_are_remembered() {
        let (small, big) = ("0,0,1000,800", "0,0,2000,1600");
        let mut b = Book::default();
        let mut g = Group::new(0);
        g.bounds = [100, 100, 300, 200];
        b.spaces = vec![Space {
            groups: vec![g],
            ..Default::default()
        }];
        assert!(b.adapt(small) && !b.adapt(small));
        // A new setup keeps the place, unless it should scale.
        b.adapt(big);
        assert_eq!(b.spaces[0].groups[0].bounds, [100, 100, 300, 200]);
        b.spaces[0].groups[0].bounds = [1500, 1200, 300, 200];
        b.adapt(small);
        assert_eq!(b.spaces[0].groups[0].bounds, [100, 100, 300, 200]);
        b.adapt(big);
        assert_eq!(b.spaces[0].groups[0].bounds, [1500, 1200, 300, 200]);
        b.opt.screens = 1;
        b.adapt("0,0,1000,1600");
        assert_eq!(b.spaces[0].groups[0].bounds, [750, 1200, 150, 200]);
        // A second screen that went away: onto the main one.
        let two = parse("0,0,1000,800;1000,0,2000,800");
        assert_eq!(
            rescale([1500, 400, 100, 100], &two, &parse(small)),
            [500, 400, 100, 100]
        );
        // Survives saving, with ids as keys.
        let text = serde_json::to_string(&b).unwrap();
        let back: Book = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), text);
    }
    #[test]
    fn rules_follow_a_renamed_fence() {
        let mut b = Book::default();
        b.spaces.push(Space::new("Other"));
        let rule = |space, group: &str| Rule {
            space,
            group: group.into(),
            ..Default::default()
        };
        let old = b.spaces[0].groups.clone();
        let name = old[0].name.clone();
        b.rules = vec![rule(0, &name), rule(0, "Else"), rule(1, &name)];
        b.spaces[0].groups[0].name = "Docs".into();
        b.follow_renames(&old);
        let names = |b: &Book| b.rules.iter().map(|r| r.group.clone()).collect::<Vec<_>>();
        assert_eq!(names(&b), ["Docs", "Else", &name]);
        // Another fence still has the old name: its rules stay with it.
        let mut twin = Group::new(0);
        twin.name = "Docs".into();
        b.spaces[0].groups.push(twin);
        let old = b.spaces[0].groups.clone();
        b.spaces[0].groups[0].name = "Papers".into();
        b.follow_renames(&old);
        assert_eq!(names(&b), ["Docs", "Else", &name]);
    }
    #[test]
    fn old_layouts_get_ids() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("fences-ids-{}.json", std::process::id()));
        let mut b = Book::default();
        let mut g = Group::new(0);
        g.extra.id = 0;
        b.spaces[0].layouts = vec![Layout {
            saved: 1,
            groups: vec![g.clone(), g],
        }];
        b.store(&file).unwrap();
        let b = Book::load(&file, &file, &file).unwrap();
        fs::remove_file(&file).unwrap();
        let ids = &b.spaces[0].layouts[0].groups;
        assert!(ids[0].extra.id != 0 && ids[0].extra.id != ids[1].extra.id);
    }
    #[test]
    fn a_week_of_backups() {
        let mut names: Vec<String> = (1..=9).map(|d| format!("2026-12-{d:02}")).collect();
        names.push(format!("2026-12-01{RESTORING}"));
        names.push(format!("2026-12-05{RESTORING}"));
        assert_eq!(
            outdated(names),
            ["2026-12-01", "2026-12-02", "2026-12-01 before restoring"]
        );
        assert!(outdated(vec!["2026-12-01".into()]).is_empty());
    }
    #[test]
    fn rule_tests_and_order() {
        let dir = std::env::temp_dir().join(format!("fences-rules-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for n in ["Invoice 12.pdf", "Screenshot 1.png", "notes.txt"] {
            fs::write(dir.join(n), "x").unwrap();
        }
        let rule = |test, text: &str, group: &str| Rule {
            test,
            text: text.into(),
            group: group.into(),
            folder: dir.to_string_lossy().into(),
            ..Default::default()
        };
        let count = |test, text| rule(test, text, "").scan().unwrap().len();
        assert_eq!(count(0, ""), 3);
        assert_eq!(count(1, "voice"), 1);
        assert_eq!(count(2, "screen"), 1);
        assert_eq!((count(3, ".pdf"), count(3, "12")), (1, 1));
        assert_eq!((count(4, "notes"), count(4, "note")), (1, 0));
        assert_eq!((count(6, "1"), count(7, "1"), count(8, "1")), (0, 3, 0));
        assert_eq!(count(8, "a while"), 0);
        // The first rule that matches gets the file, also once it is known.
        let mut rules = [rule(2, "inv", "Bills"), rule(0, "", "All")];
        let out = claim(&mut rules, 0);
        assert_eq!((out[0].0.as_str(), out[0].1.len()), ("Bills", 1));
        assert_eq!((out[1].0.as_str(), out[1].1.len()), ("All", 2));
        assert!(claim(&mut rules, 0).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn ids_differ() {
        let ids: BTreeSet<u64> = (0..100).map(|_| new_id()).collect();
        assert_eq!(ids.len(), 100);
    }
    #[test]
    fn migration_history() {
        let path = layout().with_extension("book-test");
        let old = path.with_extension("v1-test");
        let legacy = path.with_extension("old-test");
        let gs = vec![Group::new(2)];
        write(&legacy, &gs).unwrap();
        let mut b = Book::load(&path, &old, &legacy).unwrap();
        // Upgrading moves wallpaper-look groups to glass and changes nothing else.
        let mut glassy = gs.clone();
        glassy[0].extra.material = 0;
        write(&legacy, &glassy).unwrap();
        let upgraded = Book::load(&path, &old, &legacy).unwrap();
        assert_eq!(upgraded.spaces[0].groups, gs);
        assert!(upgraded.glass);
        write(&legacy, &gs).unwrap();
        b.spaces.push(Space::new("Design"));
        b.spaces[1].groups[0].extra.tabs.push(Tab {
            path: "D:\\Design".into(),
            filter: "png,psd".into(),
        });
        // A fence with a folder is a folder fence.
        b.spaces[1].groups[0].extra.active = 1;
        b.active = 1;
        b.store(&path).unwrap();
        assert!(Book::load(&path, &old, &legacy).unwrap() == b);
        assert_eq!(read(&legacy).unwrap(), gs);
        let mut h = History::default();
        h.push(gs.clone());
        let new = b.spaces[1].groups.clone();
        assert_eq!(h.step(new.clone(), false), Some(gs.clone()));
        assert_eq!(h.step(gs, true), Some(new));
        fs::remove_file(path).unwrap();
        fs::remove_file(legacy).unwrap();
    }
    #[test]
    fn four_fixed_workspaces_become_named_ones() {
        let used = |name: &str| {
            let mut g = Group::new(0);
            g.name = name.into();
            g.items = vec!["C:\\a.txt".into()];
            g
        };
        let untouched = |i: usize| {
            let mut g = Group::new(0);
            g.name = OLD_NAMES[i].into();
            vec![g]
        };
        let json = serde_json::json!({
            "active": 2,
            "spaces": [vec![used("Inbox")], untouched(1), untouched(2), vec![used("Mods")]],
            "snapshots": [[], [], [], [[used("Old")]]],
            "bindings": {"steam.exe": 3},
            "rules": [{"space": 3, "group": "Mods", "folder": "C:\\x"}],
            "snap": true, "motion": true, "gestures": true, "auto": true, "glass": true
        });
        let b = serde_json::from_value::<Old>(json).unwrap().upgrade();
        // Personal was never used; Gaming stays because it is the shown one.
        let names: Vec<_> = b.spaces.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Work", "Gaming", "Design"]);
        assert_eq!(b.active, 1);
        assert_eq!(b.spaces[2].apps, ["steam.exe"]);
        assert_eq!(b.spaces[2].layouts.len(), 1);
        assert_eq!(b.rules[0].space, 2);
        b.validate().unwrap();
    }
    #[test]
    fn workspaces_can_be_removed_and_linked() {
        let mut b = Book::default();
        b.spaces.push(Space::new("Two"));
        b.spaces.push(Space::new("Three"));
        b.active = 2;
        b.rules = vec![
            Rule {
                space: 1,
                ..Default::default()
            },
            Rule {
                space: 2,
                ..Default::default()
            },
        ];
        b.toggle_app(1, "code.exe");
        assert!(b.auto && b.spaces[1].apps == ["code.exe"]);
        b.toggle_app(2, "code.exe");
        assert!(b.spaces[1].apps.is_empty() && b.spaces[2].apps == ["code.exe"]);
        b.toggle_app(2, "code.exe");
        assert!(b.spaces[2].apps.is_empty());
        b.remove_space(2);
        assert_eq!(b.spaces.len(), 3, "the shown workspace stays");
        b.remove_space(1);
        assert_eq!(b.spaces.len(), 2);
        assert_eq!(b.active, 1);
        assert_eq!(b.rules.len(), 1);
        assert_eq!(b.rules[0].space, 1);
        b.validate().unwrap();
        assert_eq!(when(0), "Earlier");
    }
    #[test]
    fn new_groups_avoid_existing_ones() {
        let area = [0, 0, 900, 400];
        let spot = free_spot(area, [380, 288], &[[16, 16, 380, 288]]).unwrap();
        assert_eq!(spot, [400, 16]);
        assert_eq!(free_spot(area, [380, 288], &[[0, 0, 900, 400]]), None);
    }
    #[test]
    fn tabbed_fences_are_split() {
        let tab = |p: &str| Tab {
            path: p.into(),
            filter: String::new(),
        };
        let mut own = Group::new(0);
        own.items = vec!["C:\\a.txt".into()];
        own.extra.tabs = vec![tab("C:\\GitHub"), tab("C:\\Music")];
        own.extra.active = 2;
        let mut folders = Group::new(1);
        folders.extra.tabs = vec![tab("C:\\Photos"), tab("C:\\Videos")];
        let mut groups = vec![own, folders];
        split_tabs(&mut groups);
        let shown: Vec<_> = groups
            .iter()
            .map(|g| (g.name.as_str(), tab_path(g), g.items.len()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Card 1", "", 1),
                ("Card 2", "C:\\Photos", 0),
                ("GitHub", "C:\\GitHub", 0),
                ("Music", "C:\\Music", 0),
                ("Videos", "C:\\Videos", 0),
            ]
        );
        assert!(groups.iter().all(|g| g.extra.tabs.len() <= 1));
        assert_ne!(groups[2].bounds[0], groups[0].bounds[0]);
    }
    fn tab_path(g: &Group) -> &str {
        tab(g).map_or("", |t| t.path.as_str())
    }
    /// A rule on a server that has not answered waits, and then still leaves
    /// the files alone that were there when it was made.
    #[test]
    fn rules_wait_for_a_server() {
        let mut rules = [Rule {
            folder: r"\\mf-rule\in".into(),
            group: "A".into(),
            fresh: true,
            ..Default::default()
        }];
        assert!(rules[0].scan().is_none());
        assert!(claim(&mut rules, 0).is_empty() && rules[0].fresh);
        remote::tests::wait(|| rules[0].scan().is_some());
        assert!(claim(&mut rules, 0).is_empty() && !rules[0].fresh);
        assert_eq!(rules[0].seen.len(), 3);
        rules[0].seen.pop_first();
        assert_eq!(claim(&mut rules, 0)[0].1.len(), 1);
    }
    #[test]
    fn rule_adds_each_file_once() {
        let mut r = Rule::default();
        assert_eq!(r.take_new(vec!["a".into(), "b".into()]), ["a", "b"]);
        assert_eq!(r.take_new(vec![]), Vec::<String>::new());
        assert_eq!(r.take_new(vec!["a".into(), "c".into()]), ["c"]);
    }
    #[test]
    fn rules() {
        assert!(matched("A.PDF", "pdf, png"));
        assert!(!matched("a.pdf.exe", "pdf"));
        assert!(matched("Palm.xlsx", "~palm"));
    }
}
