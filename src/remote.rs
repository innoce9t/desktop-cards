//! Folders on other computers: network shares, a NAS, mapped drives. A server
//! can take a minute to answer, or never do, so nothing here is read on the
//! window thread. Threads list folders; fences show the last list they got.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, QueryDosDeviceW,
};

/// The most items a fence shows of a remote folder.
pub const MOST: usize = 1000;
/// The most items read from one.
const READ: usize = 50_000;
/// Between two looks at a folder, and after a failed one.
const AGAIN: Duration = Duration::from_secs(10);
const FAILED: Duration = Duration::from_secs(30);
/// A folder that takes longer to answer counts as offline.
const PATIENCE: Duration = Duration::from_secs(15);
/// Folders nobody asks for are forgotten after this.
const KEEP: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Meta {
    pub dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}
impl From<fs::Metadata> for Meta {
    fn from(m: fs::Metadata) -> Self {
        Self {
            dir: m.is_dir(),
            size: m.len(),
            modified: m.modified().ok(),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Ready,
    Connecting,
    SignIn,
    Offline,
}
/// The paths and details in a folder, by lower-case name.
type Files = BTreeMap<String, (String, Meta)>;
struct Slot {
    /// The last list that arrived; kept while the server is away.
    files: Option<Files>,
    failed: Option<Status>,
    /// A thread has been reading since then. There is never a second one.
    busy: Option<Instant>,
    next: Instant,
    asked: Instant,
}
static SLOTS: Mutex<BTreeMap<String, Slot>> = Mutex::new(BTreeMap::new());
static NEWS: AtomicBool = AtomicBool::new(false);
static OPENING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static UNOPENED: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether what Windows says a drive letter stands for may be slow to answer.
/// Disks in this computer are not; anything unknown or missing may be.
fn far(device: &str) -> bool {
    let d = device.to_lowercase();
    let near = [r"\device\harddisk", r"\device\cdrom", r"\device\ramdisk"];
    // A folder given a letter with SUBST.
    let subst = d
        .strip_prefix(r"\??\")
        .is_some_and(|t| !t.starts_with(r"unc\"));
    !(subst || near.iter().any(|n| d.starts_with(n)))
}
/// Whether reading `path` could keep us waiting. Decided from the path and
/// Windows' own table of drives, without going to the drive.
pub fn is(path: &str) -> bool {
    let p = path.replace('/', r"\");
    let p = match p.strip_prefix(r"\\?\").or(p.strip_prefix(r"\\.\")) {
        Some(rest) if rest.to_lowercase().starts_with(r"unc\") => return true,
        Some(rest) => rest,
        None if p.starts_with(r"\\") => return true,
        None => &p,
    };
    let b = p.as_bytes();
    if b.len() < 2 || b[1] != b':' || !b[0].is_ascii_alphabetic() {
        return false;
    }
    let mut buf = [0; 512];
    let n = unsafe { QueryDosDeviceW(w(&p[..2]).as_ptr(), buf.as_mut_ptr(), 512) };
    let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
    n == 0 || far(&String::from_utf16_lossy(&buf[..end]))
}

/// A typed network address as Windows wants it, or None if it is not one.
pub fn address(text: &str) -> Option<String> {
    let t = text.trim().trim_matches('"').trim();
    let low = t.to_lowercase();
    let t = ["smb:", "file:"]
        .iter()
        .find(|p| low.starts_with(**p))
        .map_or(t, |p| &t[p.len()..]);
    let t = t.replace('/', r"\");
    let b = t.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return match &t[2..] {
            "" => Some(format!(r"{t}\")),
            rest if rest.starts_with('\\') => Some(t),
            _ => None,
        };
    }
    let mut parts = t.strip_prefix(r"\\")?.trim_matches('\\').split('\\');
    let good = |s: Option<&str>| s.is_some_and(|s| !s.is_empty() && s != "?" && s != ".");
    if !good(parts.next()) || !good(parts.next()) {
        return None;
    }
    Some(format!(r"\\{}", t.trim_matches('\\')))
}

fn key(folder: &str) -> String {
    folder.trim_end_matches(['\\', '/']).to_lowercase()
}
fn read(folder: &str) -> io::Result<Files> {
    #[cfg(test)]
    if let Some(answer) = tests::pretend(folder) {
        return answer;
    }
    use std::os::windows::fs::MetadataExt;
    let mut files = Files::new();
    for entry in fs::read_dir(folder)? {
        // A connection lost halfway must not look like deleted files.
        let entry = entry?;
        // Comes with the list; no further trip to the server.
        let Ok(m) = entry.metadata() else { continue };
        if m.file_attributes() & 6 != 0 {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let path = entry.path().to_string_lossy().to_string();
        files.insert(name, (path, m.into()));
        if files.len() >= READ {
            break;
        }
    }
    Ok(files)
}
/// Why a folder could not be read: a sign-in Windows must ask for, or no answer.
fn reason(e: &io::Error) -> Status {
    match e.raw_os_error() {
        Some(5 | 86 | 1219 | 1265 | 1326..=1331 | 1385 | 1907 | 1909) => Status::SignIn,
        _ => Status::Offline,
    }
}

/// Note that `folder` is wanted, and have a thread read it when that is due.
fn ask<'a>(slots: &'a mut BTreeMap<String, Slot>, folder: &str) -> &'a Slot {
    let now = Instant::now();
    let id = key(folder);
    let slot = slots.entry(id.clone()).or_insert_with(|| Slot {
        files: None,
        failed: None,
        busy: None,
        next: now,
        asked: now,
    });
    slot.asked = now;
    if slot.busy.is_none() && slot.next <= now {
        let (folder, id2) = (folder.to_string(), id.clone());
        let started = std::thread::Builder::new()
            .name("remote folder".into())
            .spawn(move || work(&folder, &id2))
            .is_ok();
        if started {
            slot.busy = Some(now);
        } else {
            slot.next = now + FAILED;
        }
        slots.retain(|_, s| s.busy.is_some() || now - s.asked < KEEP);
    }
    &slots[&id]
}
fn work(folder: &str, id: &str) {
    let start = Instant::now();
    let answer = read(folder);
    let took = start.elapsed();
    let mut slots = lock(&SLOTS);
    let Some(slot) = slots.get_mut(id) else {
        return;
    };
    slot.busy = None;
    let changed = match answer {
        Ok(files) => {
            // A slow server is asked less often.
            slot.next = Instant::now() + (took * 10).clamp(AGAIN, 6 * AGAIN);
            let old = slot.files.replace(files);
            slot.failed.take().is_some() || old != slot.files
        }
        Err(e) => {
            slot.next = Instant::now() + FAILED;
            let why = Some(reason(&e));
            std::mem::replace(&mut slot.failed, why) != why
        }
    };
    if changed {
        NEWS.store(true, Relaxed);
    }
}

/// What is in `folder` now, as far as we know; None before the first answer.
pub fn scan(folder: &str, filter: &str) -> Option<Vec<String>> {
    let mut slots = lock(&SLOTS);
    let files = ask(&mut slots, folder).files.as_ref()?;
    let mut found: Vec<_> = files
        .values()
        .filter(|(path, _)| {
            let name = Path::new(path).file_name().unwrap_or_default();
            work::wanted(&name.to_string_lossy(), filter)
        })
        .map(|(path, _)| path.clone())
        .collect();
    found.sort_unstable();
    Some(found)
}
pub fn status(folder: &str) -> Status {
    if !is(folder) {
        return Status::Ready;
    }
    let slots = lock(&SLOTS);
    match slots.get(&key(folder)) {
        Some(s) if s.failed.is_some() => s.failed.unwrap_or(Status::Offline),
        Some(s) if s.busy.is_some_and(|t| t.elapsed() > PATIENCE) => Status::Offline,
        Some(s) if s.files.is_some() => Status::Ready,
        _ => Status::Connecting,
    }
}
/// Look again now instead of at the next turn.
pub fn retry(folder: &str) {
    let mut slots = lock(&SLOTS);
    if let Some(s) = slots.get_mut(&key(folder)) {
        s.next = Instant::now();
    }
    ask(&mut slots, folder);
}
/// Size, date and kind of any file. For a remote one this is what its
/// folder's list said, or None until that has arrived.
pub fn meta(path: &str) -> Option<Meta> {
    if !is(path) {
        return fs::metadata(path).ok().map(Meta::from);
    }
    let p = Path::new(path);
    let (folder, name) = (p.parent()?, p.file_name()?);
    let mut slots = lock(&SLOTS);
    let files = ask(&mut slots, &folder.to_string_lossy()).files.as_ref()?;
    Some(files.get(&name.to_string_lossy().to_lowercase())?.1)
}
/// Whether a folder's contents or state changed since the last `take_news`.
pub fn news() -> bool {
    NEWS.load(Relaxed)
}
pub fn take_news() -> bool {
    NEWS.swap(false, Relaxed)
}

/// Open a remote file on a thread, since Windows waits for the server.
/// Clicking again while it waits does nothing.
pub fn open(path: &str) {
    if !lock(&OPENING).insert(path.into()) {
        return;
    }
    let file = path.to_string();
    let job = move || unsafe {
        use windows_sys::Win32::System::Com::*;
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as _,
        );
        let name = w(&file);
        let done = ShellExecuteW(
            null_mut(),
            null(),
            name.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        CoUninitialize();
        lock(&OPENING).remove(&file);
        if done as usize <= 32 {
            UNOPENED.store(true, Relaxed);
        }
    };
    if std::thread::Builder::new().spawn(job).is_err() {
        lock(&OPENING).remove(path);
        UNOPENED.store(true, Relaxed);
    }
}
/// Whether opening something failed since the last call.
pub fn unopened() -> bool {
    UNOPENED.swap(false, Relaxed)
}

/// A made-up name of the same kind as a remote file. "folder" is a folder.
pub fn kind(path: &str) -> String {
    let ext = Path::new(path).extension();
    match (meta(path), ext) {
        (Some(m), _) if m.dir => "folder".into(),
        // Not known yet: most names without a type are folders.
        (None, None) => "folder".into(),
        _ => format!(
            "file.{}",
            ext.unwrap_or_default().to_string_lossy().to_lowercase()
        ),
    }
}
/// The system's icon for a kind of file, without looking at any file.
pub unsafe fn icon(kind: &str, info: &mut SHFILEINFOW) -> usize {
    SHGetFileInfoW(
        w(kind).as_ptr(),
        if kind == "folder" {
            FILE_ATTRIBUTE_DIRECTORY
        } else {
            FILE_ATTRIBUTE_NORMAL
        },
        info,
        size_of::<SHFILEINFOW>() as _,
        SHGFI_SYSICONINDEX | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    pub static READS: AtomicUsize = AtomicUsize::new(0);
    pub static DOWN: AtomicBool = AtomicBool::new(false);

    /// Servers that exist only in tests: one slow, one that is never there.
    pub fn pretend(folder: &str) -> Option<io::Result<Files>> {
        let rest = folder.strip_prefix(r"\\mf-")?;
        READS.fetch_add(rest.starts_with("slow") as usize, Relaxed);
        std::thread::sleep(Duration::from_millis(700));
        if rest.starts_with("dead") || rest.starts_with("slow") && DOWN.load(Relaxed) {
            return Some(Err(io::Error::from_raw_os_error(53)));
        }
        let file = |name: &str, dir, size| {
            let meta = Meta {
                dir,
                size,
                modified: None,
            };
            (name.to_lowercase(), (format!(r"{folder}\{name}"), meta))
        };
        let mut files = Files::from([file("Films", true, 0), file("a.txt", false, 9)]);
        files.extend([file("B.pdf", false, 70)]);
        if rest.starts_with("big") {
            files.extend((0..9000).map(|i| file(&format!("photo {i:05}.jpg"), false, i)));
        }
        Some(Ok(files))
    }
    pub fn wait(what: impl Fn() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(20), "no answer");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn which_paths_are_remote() {
        for p in [
            r"\\nas\media",
            "//nas/media",
            r"\\?\UNC\nas\media",
            r"\\wsl$\x\y",
        ] {
            assert!(is(p), "{p}");
        }
        for p in [r"C:\Users", r"\\?\C:\Users", "notes.txt", ""] {
            assert!(!is(p), "{p}");
        }
        assert!(!far(r"\Device\HarddiskVolume3"));
        assert!(!far(r"\??\C:\Work"));
        assert!(far(r"\??\UNC\nas\media"));
        assert!(far(r"\Device\LanmanRedirector\;Z:000000000001\nas\media"));
        assert!(far(r"\Device\Mup\nas\media"));
    }
    #[test]
    fn typed_addresses() {
        let ok = |s: &str, to: &str| assert_eq!(address(s).as_deref(), Some(to), "{s}");
        ok(r"\\nas\media", r"\\nas\media");
        ok(" \"\\\\nas\\media\\\" ", r"\\nas\media");
        ok("smb://nas/media/films", r"\\nas\media\films");
        ok("//192.168.1.5/share", r"\\192.168.1.5\share");
        ok("Z:", r"Z:\");
        ok(r"Z:\Films", r"Z:\Films");
        for bad in ["", "nas", r"\\nas", r"\\nas\", r"\\?\C:", "Z:films", "é"] {
            assert_eq!(address(bad), None, "{bad}");
        }
    }
    #[test]
    fn reasons() {
        let why = |n| reason(&io::Error::from_raw_os_error(n));
        assert_eq!(why(5), Status::SignIn);
        assert_eq!(why(1326), Status::SignIn);
        assert_eq!(why(53), Status::Offline);
    }
    /// Real network paths: an address nobody has, and this computer's own
    /// shares. Neither may hold the caller up.
    #[test]
    #[ignore]
    fn real_servers() {
        for folder in [r"\\192.0.2.1\share", r"\\localhost\C$\Windows"] {
            let start = Instant::now();
            assert_eq!(scan(folder, ""), None);
            assert_eq!(status(folder), Status::Connecting);
            assert!(start.elapsed() < Duration::from_millis(100));
            while status(folder) == Status::Connecting {
                let call = Instant::now();
                scan(folder, "");
                assert!(call.elapsed() < Duration::from_millis(100));
                std::thread::sleep(Duration::from_millis(50));
            }
            println!(
                "{folder}: {:?} after {:?}, {:?} items",
                status(folder),
                start.elapsed(),
                scan(folder, "").map(|v| v.len())
            );
        }
    }
}
