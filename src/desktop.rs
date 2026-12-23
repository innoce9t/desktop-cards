use super::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Identity(u32, u32, u32, i64);

fn inspect(path: &str) -> io::Result<(fs::File, Identity, u32)> {
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut i) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if i.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_SYSTEM) != 0
        || (i.nNumberOfLinks > 1 && i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0)
    {
        return Err(io::Error::other("Protected or linked file"));
    }
    Ok((
        f,
        Identity(
            i.dwVolumeSerialNumber,
            i.nFileIndexHigh,
            i.nFileIndexLow,
            ((i.ftCreationTime.dwHighDateTime as i64) << 32)
                | i.ftCreationTime.dwLowDateTime as i64,
        ),
        i.dwFileAttributes,
    ))
}
fn apply(path: &str, f: &fs::File, attrs: u32) -> io::Result<()> {
    let mut data = FILE_BASIC_INFO {
        FileAttributes: if attrs == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            attrs
        },
        ..Default::default()
    };
    unsafe {
        if SetFileInformationByHandle(
            f.as_raw_handle(),
            FileBasicInfo,
            &mut data as *mut _ as _,
            size_of::<FILE_BASIC_INFO>() as _,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        SHChangeNotify(
            0x800,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            w(path).as_ptr().cast(),
            null(),
        );
    }
    Ok(())
}

#[derive(Default)]
struct State {
    tracked: BTreeMap<String, Identity>,
    handles: BTreeMap<String, fs::File>,
}
impl State {
    fn load(path: &Path) -> io::Result<Self> {
        let tracked = match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e),
        };
        Ok(Self {
            tracked,
            handles: BTreeMap::new(),
        })
    }
    fn commit(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension("tmp");
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&temp, serde_json::to_vec(&self.tracked)?)?;
        fs::rename(temp, path)
    }
    fn sync(&mut self, root: &Path, journal: &Path, desired: HashSet<String>) -> io::Result<()> {
        let valid =
            |s: &str| Path::new(s).parent() == Some(root) && !s.ends_with('.') && !s.contains('\0');
        let mut failed = false;
        for (s, id) in self.tracked.clone() {
            if !valid(&s) {
                continue;
            }
            if desired.contains(&s) && self.handles.contains_key(&s) {
                continue;
            }
            match inspect(&s) {
                Ok((_, current, attrs))
                    if current == id
                        && attrs & FILE_ATTRIBUTE_HIDDEN != 0
                        && desired.contains(&s) =>
                {
                    continue;
                }
                Ok((f, current, attrs)) if current == id && attrs & FILE_ATTRIBUTE_HIDDEN != 0 => {
                    if apply(&s, &f, attrs & !FILE_ATTRIBUTE_HIDDEN).is_err() {
                        failed = true;
                        continue;
                    }
                }
                _ => {
                    // An open handle follows the original file across renames.
                    if let Some(f) = self.handles.get(&s) {
                        let mut info = BY_HANDLE_FILE_INFORMATION::default();
                        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } != 0
                            && info.dwFileAttributes & FILE_ATTRIBUTE_HIDDEN != 0
                            && apply(&s, f, info.dwFileAttributes & !FILE_ATTRIBUTE_HIDDEN).is_err()
                        {
                            failed = true;
                            continue;
                        }
                    } else if let Err(e) = inspect(&s)
                        && e.kind() != io::ErrorKind::NotFound
                    {
                        failed = true;
                        continue;
                    }
                }
            }
            self.handles.remove(&s);
            self.tracked.remove(&s);
            self.commit(journal)?;
        }
        for path in desired {
            if !valid(&path) || self.tracked.contains_key(&path) {
                continue;
            }
            let Ok((f, id, attrs)) = inspect(&path) else {
                continue;
            };
            if attrs & FILE_ATTRIBUTE_HIDDEN != 0 {
                continue;
            }
            self.tracked.insert(path.clone(), id);
            self.commit(journal)?;
            if apply(
                &path,
                &f,
                (attrs & !FILE_ATTRIBUTE_NORMAL) | FILE_ATTRIBUTE_HIDDEN,
            )
            .is_err()
            {
                self.tracked.remove(&path);
                self.commit(journal)?;
            } else {
                self.handles.insert(path, f);
            }
        }
        if failed {
            return Err(io::Error::other(
                "Some desktop icons could not be restored. Close the files and retry.",
            ));
        }
        Ok(())
    }
}
thread_local! {static STATE:RefCell<Option<State>>=const{RefCell::new(None)};}
pub fn sync(groups: &[Group]) {
    if cfg!(test) {
        return;
    }
    let mut buf = [0; 260];
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_DESKTOPDIRECTORY as _,
            null_mut(),
            0,
            buf.as_mut_ptr(),
        )
    } != 0
    {
        return;
    }
    let root = PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|&x| x == 0).unwrap_or(0)],
    ));
    if !root.is_absolute() {
        return;
    }
    let journal = layout().with_file_name("hidden.json");
    let desired = groups
        .iter()
        .filter(|g| g.hide)
        .flat_map(|g| g.items.iter().cloned())
        .collect();
    let result = STATE.with_borrow_mut(|slot| -> io::Result<()> {
        if slot.is_none() {
            *slot = Some(State::load(&journal)?)
        }
        slot.as_mut().unwrap().sync(&root, &journal, desired)
    });
    if let Err(e) = result {
        alert(&format!("Desktop icon sync failed: {e}"))
    }
    // Start and sign-out pass no fences: the Public Desktop is left as it is
    // then, so they never bring up the administrator prompt.
    if !groups.is_empty() {
        sync_public(Some(groups));
    }
}
// ---- The Public Desktop (C:\Users\Public\Desktop): shortcuts installers put
// there for every account. Only an administrator may change them, so they are
// hidden and shown through a copy of the app started with Windows'
// administrator prompt, as Explorer does. The prompt comes only when the set
// changes: never at start or sign-out, and once more on Quit to put them back.

/// The argument that starts the administrator copy.
pub const HELPER: &str = "--public-desktop";

/// Public shortcuts this app hid; the set last turned down at Windows'
/// prompt (no asking again until the fences change); the latest wanted set;
/// whether a worker is busy.
#[derive(Default)]
struct Public {
    hidden: BTreeSet<String>,
    declined: Option<BTreeSet<String>>,
    wanted: Option<BTreeSet<String>>,
    busy: bool,
    loaded: bool,
}
static PUBLIC: std::sync::Mutex<Option<Public>> = std::sync::Mutex::new(None);

fn public<R>(f: impl FnOnce(&mut Public) -> R) -> R {
    let mut guard = PUBLIC.lock().unwrap_or_else(|e| e.into_inner());
    let p = guard.get_or_insert_with(Public::default);
    if !p.loaded {
        p.loaded = true;
        let list: Vec<String> = fs::read(public_journal())
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default();
        p.hidden = list.into_iter().collect();
    }
    f(p)
}

fn known_folder(id: u32) -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    if unsafe { SHGetFolderPathW(null_mut(), id as _, null_mut(), 0, buf.as_mut_ptr()) } != 0 {
        return None;
    }
    let p = PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|&x| x == 0).unwrap_or(0)],
    ));
    p.is_absolute().then_some(p)
}

/// `path` names an item directly inside `dir`, compared as Windows does.
fn direct_child(path: &str, dir: &Path) -> bool {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().to_string());
    let parent = p.parent().map(|d| d.to_string_lossy().to_lowercase());
    let dir = dir.to_string_lossy().to_lowercase();
    matches!(name, Some(n) if !n.is_empty() && n != ".." && n != ".")
        && parent.is_some_and(|d| d.trim_end_matches('\\') == dir.trim_end_matches('\\'))
}

fn public_journal() -> PathBuf {
    layout().with_file_name("hidden-public.json")
}

fn is_hidden(path: &str) -> Option<bool> {
    inspect(path)
        .ok()
        .map(|(_, _, a)| a & FILE_ATTRIBUTE_HIDDEN != 0)
}

/// Hide the Public Desktop shortcuts in fences that hide their originals, and
/// show again the ones no longer there. `None` puts every one back (Quit) and
/// waits for it; otherwise the work runs on its own thread, so Windows'
/// prompt never blocks the fences.
pub fn sync_public(groups: Option<&[Group]>) {
    if cfg!(test) {
        return;
    }
    let Some(root) = known_folder(CSIDL_COMMON_DESKTOPDIRECTORY) else {
        return;
    };
    let quitting = groups.is_none();
    let desired: BTreeSet<String> = groups
        .unwrap_or_default()
        .iter()
        .filter(|g| g.hide)
        .flat_map(|g| g.items.iter())
        .filter(|p| direct_child(p, &root))
        .cloned()
        .collect();
    let start = public(|p| {
        p.wanted = Some(desired);
        !std::mem::replace(&mut p.busy, true)
    });
    if quitting {
        // Let a running worker finish, then do the last pass here.
        for _ in 0..300 {
            if start || !public(|p| p.busy) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        public(|p| p.busy = true);
        work_public();
    } else if start {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as _,
            );
            work_public();
            CoUninitialize();
        });
    }
}

/// Bring the Public Desktop to the latest wanted set, again while it changes.
fn work_public() {
    while let Some((desired, hide, show)) = public(|p| {
        // Done: free the worker in the same step, so no wish is lost.
        let Some(desired) = p.wanted.take() else {
            p.busy = false;
            return None;
        };
        if p.declined.as_ref() == Some(&desired) {
            return Some((desired, vec![], vec![]));
        }
        // Hide what is wanted and still showing; show what this app hid and
        // is no longer wanted. Files hidden by someone else are left alone.
        let hide: Vec<_> = desired
            .iter()
            .filter(|f| !p.hidden.contains(*f) && is_hidden(f) == Some(false))
            .cloned()
            .collect();
        let show: Vec<_> = p.hidden.difference(&desired).cloned().collect();
        Some((desired, hide, show))
    }) {
        if hide.is_empty() && show.is_empty() {
            continue;
        }
        let mut args: Vec<String> = hide
            .iter()
            .map(|f| format!("+{f}"))
            .chain(show.iter().map(|f| format!("-{f}")))
            .collect();
        // Most PCs let the user change these marks; ask Windows for
        // administrator rights only for what is left.
        args.retain(|a| helper(std::slice::from_ref(a)) != 0);
        let refused = !args.is_empty() && {
            let line: Vec<_> = args.iter().map(|a| format!("\"{a}\"")).collect();
            store::ON || !elevated(&line.join(" "))
        };
        public(|p| {
            p.declined = refused.then(|| desired.clone());
            for f in hide {
                if is_hidden(&f) == Some(true) {
                    p.hidden.insert(f);
                }
            }
            for f in show {
                // Gone, or shown again: either way no longer ours.
                if is_hidden(&f) != Some(true) {
                    p.hidden.remove(&f);
                }
            }
            let list: Vec<_> = p.hidden.iter().collect();
            if let Ok(data) = serde_json::to_vec(&list) {
                let _ = fs::write(public_journal(), data);
            }
        });
    }
}

/// Run this app as administrator with `args`; Windows asks first. True if it
/// ran and finished without an error.
fn elevated(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let file = w(&exe.to_string_lossy());
    let params = w(&format!("{HELPER} {args}"));
    let verb = w("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as _,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return false;
        }
        WaitForSingleObject(info.hProcess, 15_000);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        code == 0
    }
}

/// The administrator copy: hide (+path) or show (-path) items lying directly
/// in the Public Desktop, and nothing else. It trusts none of its input: it
/// asks Windows where the folder is and refuses links and anything outside.
pub fn helper(args: &[String]) -> i32 {
    let Some(root) = known_folder(CSIDL_COMMON_DESKTOPDIRECTORY) else {
        return 2;
    };
    let mut failed = false;
    for arg in args {
        let (on, path) = match arg.split_at_checked(1) {
            Some(("+", p)) => (true, p),
            Some(("-", p)) => (false, p),
            _ => {
                failed = true;
                continue;
            }
        };
        if !direct_child(path, &root) {
            failed = true;
            continue;
        }
        let done = inspect(path).and_then(|(f, _, attrs)| {
            let next = if on {
                (attrs & !FILE_ATTRIBUTE_NORMAL) | FILE_ATTRIBUTE_HIDDEN
            } else {
                attrs & !FILE_ATTRIBUTE_HIDDEN
            };
            apply(path, &f, next)
        });
        failed |= done.is_err();
    }
    failed as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_direct_children_of_the_public_desktop() {
        let root = Path::new("C:\\Users\\Public\\Desktop");
        assert!(direct_child("C:\\Users\\Public\\Desktop\\Steam.lnk", root));
        assert!(direct_child("c:\\users\\public\\desktop\\Steam.lnk", root));
        assert!(!direct_child(
            "C:\\Users\\Public\\Desktop\\Games\\Steam.lnk",
            root
        ));
        assert!(!direct_child("C:\\Users\\Public\\Desktop\\..", root));
        assert!(!direct_child("C:\\Users\\HP\\Desktop\\Steam.lnk", root));
        assert!(!direct_child("C:\\Users\\Public\\Desktop", root));
    }
    #[test]
    fn restore_only_owned_icons() {
        let dir = std::env::temp_dir().join(format!("desktop-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let journal = dir.join("hidden.json");
        let file = dir.join("normal.txt").display().to_string();
        let existing = dir.join("existing.txt").display().to_string();
        for s in [&file, &existing] {
            fs::write(s, b"keep").unwrap()
        }
        let hidden = |s: &str| inspect(s).unwrap().2 & FILE_ATTRIBUTE_HIDDEN != 0;
        apply(
            &existing,
            &inspect(&existing).unwrap().0,
            FILE_ATTRIBUTE_HIDDEN,
        )
        .unwrap();
        let mut state = State::default();
        state
            .sync(
                &dir,
                &journal,
                HashSet::from([file.clone(), existing.clone()]),
            )
            .unwrap();
        assert!(hidden(&file));
        assert_eq!(state.tracked.len(), 1);
        drop(state);
        State::load(&journal)
            .unwrap()
            .sync(&dir, &journal, HashSet::new())
            .unwrap();
        assert!(!hidden(&file) && hidden(&existing));
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        for s in [&file, &existing] {
            fs::remove_file(s).unwrap()
        }
        fs::remove_file(journal).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
