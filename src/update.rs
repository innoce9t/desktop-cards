//! Updates from GitHub Releases. A background check downloads the newest stable
//! release into %LOCALAPPDATA%\MyFences\updates\vX.Y.Z. It counts only when its
//! signature matches the key built in below. The next time My Fences starts, an
//! installed copy swaps itself for it and starts again. A portable copy is
//! never replaced; it only says where the new version is.
use super::*;
use std::{
    cell::Cell,
    os::windows::process::CommandExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Security::Cryptography::*;

/// The public half of the release signing key (a BCRYPT_ECCPUBLIC_BLOB, P-256).
/// The release workflow signs MyFences.exe with the private half, kept as the
/// repository secret MF_SIGNING_KEY.
const KEY: [u8; 72] = [
    0x45, 0x43, 0x53, 0x31, 0x20, 0x00, 0x00, 0x00, 0xcb, 0x47, 0xa2, 0x89, 0x57, 0x8e, 0x47, 0x8d,
    0xe1, 0xf0, 0x86, 0xae, 0x16, 0xd2, 0x25, 0xa4, 0x5f, 0x67, 0xf3, 0x38, 0x82, 0x65, 0xfc, 0xde,
    0x9b, 0x32, 0x94, 0x82, 0x3e, 0x50, 0x92, 0xb3, 0xe0, 0x53, 0x96, 0x60, 0x02, 0x00, 0x40, 0x52,
    0x60, 0x62, 0x1e, 0x1d, 0x32, 0xde, 0xd0, 0x1b, 0xfa, 0x9b, 0x47, 0x91, 0xba, 0x09, 0xce, 0xb8,
    0x7c, 0x3b, 0x42, 0xf8, 0xd4, 0x26, 0x4b, 0x26,
];

thread_local! {
    static LAST:Cell<Option<Instant>>=const{Cell::new(None)};
    static JOB:RefCell<Option<(bool,thread::JoinHandle<String>)>>=const{RefCell::new(None)};
    static READY:RefCell<Option<String>>=const{RefCell::new(None)};
    /// What the last check found, for the About page.
    static NEWS:RefCell<String>=const{RefCell::new(String::new())};
}
fn root() -> PathBuf {
    layout().with_file_name("updates")
}
/// Where install.ps1 puts the program. Only this copy updates itself.
pub fn installed() -> bool {
    let (Some(local), Ok(me)) = (std::env::var_os("LOCALAPPDATA"), std::env::current_exe()) else {
        return false;
    };
    let want = PathBuf::from(local).join(r"Programs\MyFences\MyFences.exe");
    me.to_string_lossy()
        .eq_ignore_ascii_case(&want.to_string_lossy())
}
fn download() -> String {
    run(concat!(
        include_str!("update.ps1"),
        "\ntry { Invoke-Update $env:MF_VERSION $env:MF_UPDATES } catch { $_.Exception.Message }"
    ))
}
fn run(script: &str) -> String {
    let Ok(system) = std::env::var("SystemRoot") else {
        return String::new();
    };
    let result =
        Command::new(Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .creation_flags(0x08000000)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ])
            .env("MF_VERSION", env!("CARGO_PKG_VERSION"))
            .env("MF_UPDATES", root())
            .output();
    result
        .ok()
        .filter(|r| r.status.success())
        .map(|r| String::from_utf8_lossy(&r.stdout).trim().to_string())
        .unwrap_or_default()
}

/// True when `sig` (64 bytes, r then s) is a P-256 ECDSA signature of the
/// SHA-256 of `data` by `key`. Windows does the maths (CNG).
fn genuine(data: &[u8], sig: &[u8], key: &[u8]) -> bool {
    if sig.len() != 64 {
        return false;
    }
    unsafe {
        let mut hash = [0u8; 32];
        let mut sha = null_mut();
        if BCryptOpenAlgorithmProvider(&mut sha, BCRYPT_SHA256_ALGORITHM, null(), 0) != 0 {
            return false;
        }
        let hashed = BCryptHash(
            sha,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            hash.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(sha, 0);
        if hashed != 0 {
            return false;
        }
        let mut ec = null_mut();
        if BCryptOpenAlgorithmProvider(&mut ec, BCRYPT_ECDSA_P256_ALGORITHM, null(), 0) != 0 {
            return false;
        }
        let mut k = null_mut();
        let mut ok = false;
        if BCryptImportKeyPair(
            ec,
            null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut k,
            key.as_ptr(),
            key.len() as u32,
            0,
        ) == 0
        {
            ok = BCryptVerifySignature(k, null(), hash.as_ptr(), 32, sig.as_ptr(), 64, 0) == 0;
            BCryptDestroyKey(k);
        }
        BCryptCloseAlgorithmProvider(ec, 0);
        ok
    }
}
/// The file and its `.sig` beside it are signed with the release key.
fn signed(file: &Path) -> bool {
    let mut sig = file.as_os_str().to_owned();
    sig.push(".sig");
    matches!((fs::read(file), fs::read(&sig)), (Ok(d), Ok(s)) if genuine(&d, &s, &KEY))
}
/// `--verify <file>`: exit code 0 when the file is signed with the built-in key.
/// The release workflow uses it to check its secret matches this key.
pub fn verify_command(file: &str) -> i32 {
    !signed(Path::new(file)) as i32
}

fn version(tag: &str) -> Option<(u32, u32, u32)> {
    let mut parts = tag.strip_prefix('v')?.split('.');
    let mut next = || -> Option<u32> {
        let n = parts.next()?;
        (!n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()))
            .then(|| n.parse().ok())?
    };
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}
fn valid(s: &str) -> bool {
    version(s).is_some()
}
fn newer(tag: &str) -> bool {
    version(tag) > version(concat!("v", env!("CARGO_PKG_VERSION")))
}
/// The newest signed update waiting in the updates folder. Older or broken ones are removed.
fn staged() -> Option<(String, PathBuf)> {
    let mut best: Option<(String, PathBuf)> = None;
    for entry in fs::read_dir(root()).ok()?.flatten() {
        let tag = entry.file_name().to_string_lossy().to_string();
        let file = entry.path().join("MyFences.exe");
        if !valid(&tag) || !newer(&tag) {
            let _ = fs::remove_dir_all(entry.path());
        } else if file.exists()
            && signed(&file)
            && best
                .as_ref()
                .is_none_or(|(b, _)| version(&tag) > version(b))
        {
            best = Some((tag, file));
        }
    }
    best
}

/// At start, before anything is shown: an installed copy swaps in a signed,
/// newer version waiting in the updates folder, and starts it. Windows lets a
/// running program be renamed, so the old one steps aside as MyFences.old.exe.
/// Returns how to start the new version, once this copy has let go of its one-copy lock.
pub fn install_waiting(after_update: bool) -> Option<Command> {
    let me = std::env::current_exe().ok()?;
    let old = me.with_file_name("MyFences.old.exe");
    let _ = fs::remove_file(&old); // left by the last update
    if cfg!(test) || store::ON || !installed() {
        return None;
    }
    let (tag, file) = staged()?;
    if after_update {
        // This copy was just installed from the updates folder, yet something newer is still
        // there: its version number does not match its tag. Drop it rather than loop.
        let _ = fs::remove_dir_all(root().join(&tag));
        return None;
    }
    fs::rename(&me, &old).ok()?;
    if fs::copy(&file, &me).is_err() || !signed_copy(&me, &file) {
        let _ = fs::remove_file(&me);
        let _ = fs::rename(&old, &me);
        return None;
    }
    let _ = fs::remove_dir_all(root().join(&tag));
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "--updated")
        .collect();
    let mut start = Command::new(&me);
    start.args(args).arg("--updated");
    Some(start)
}
/// The copy is byte for byte the signed file.
fn signed_copy(copy: &Path, signed_file: &Path) -> bool {
    matches!((fs::read(copy), fs::read(signed_file)), (Ok(a), Ok(b)) if a == b)
}

unsafe fn notify(message: &str) {
    let Some(h) = work::first() else { return };
    let mut info = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: h,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    let title = w("Desktop Cards update");
    info.szInfoTitle[..title.len()].copy_from_slice(&title);
    for (slot, c) in info.szInfo.iter_mut().take(255).zip(message.encode_utf16()) {
        *slot = c;
    }
    Shell_NotifyIconW(NIM_MODIFY, &info);
}
fn ready_text(tag: &str) -> String {
    if installed() {
        format!("Desktop Cards {tag} is ready. It installs the next time Desktop Cards starts.")
    } else {
        format!(
            "Desktop Cards {tag} is downloaded and verified. This copy is not in the usual install folder, so replace it yourself: Updates opens the folder."
        )
    }
}
pub unsafe fn menu(m: HMENU) {
    if store::ON {
        return;
    }
    let updates = actions::submenu(m, "Updates");
    actions::entry(
        updates,
        830,
        "Automatically download updates",
        options::get().auto_download,
    );
    actions::entry(
        updates,
        831,
        if JOB.with_borrow(|j| j.is_some()) {
            "Checking for updates..."
        } else {
            concat!("Check now   (v", env!("CARGO_PKG_VERSION"), ")")
        },
        false,
    );
    if let Some(tag) = READY.with_borrow(Clone::clone) {
        if installed() {
            actions::entry(
                updates,
                832,
                &format!("{tag} installs when Desktop Cards next starts"),
                false,
            );
        } else {
            actions::entry(updates, 832, &format!("Open the {tag} folder"), false);
        }
    }
}
pub unsafe fn open(h: HWND) {
    if let Some(tag) = READY.with_borrow(Clone::clone)
        && !installed()
    {
        tools::launch(h, &root().join(tag).to_string_lossy());
    }
}
pub unsafe fn check(manual: bool) {
    if cfg!(test) || store::ON {
        return;
    }
    if JOB.with_borrow_mut(|j| {
        if let Some((notify, _)) = j {
            *notify |= manual;
            true
        } else {
            false
        }
    }) {
        return;
    }
    LAST.set(Some(Instant::now()));
    if let Ok(job) = thread::Builder::new().spawn(download) {
        JOB.replace(Some((manual, job)));
    } else if manual {
        alert("Could not start the update check.");
    }
}
pub fn checking() -> bool {
    JOB.with_borrow(|j| j.is_some())
}
/// One line for the About page.
pub fn status() -> String {
    if checking() {
        return "Checking GitHub for a new version...".into();
    }
    if let Some(tag) = READY.with_borrow(Clone::clone) {
        return if installed() {
            format!("{tag} is downloaded. It installs the next time Desktop Cards starts.")
        } else {
            format!(
                "{tag} is downloaded. This copy is not in the install folder, so replace it yourself."
            )
        };
    }
    let news = NEWS.with_borrow(Clone::clone);
    if !news.is_empty() {
        news
    } else if options::get().auto_download {
        "Desktop Cards checks for updates when it starts and once a day.".into()
    } else {
        "Automatic updates are off. Check for updates any time.".into()
    }
}
pub unsafe fn tick() {
    if JOB.with_borrow(|j| j.as_ref().is_some_and(|(_, t)| t.is_finished()))
        && let Some((manual, t)) = JOB.take()
    {
        let result = t.join().unwrap_or_default();
        NEWS.replace(
            match result.as_str() {
                "current" => "You have the latest version.",
                "checksum" => "The last download was damaged. Desktop Cards will try again later.",
                r if valid(r) => "",
                _ => "Could not reach GitHub. Desktop Cards will try again later.",
            }
            .into(),
        );
        if valid(&result) {
            let file = root().join(&result).join("MyFences.exe");
            if signed(&file) {
                let old = READY.replace(Some(result.clone()));
                if manual || old.as_ref() != Some(&result) {
                    notify(&ready_text(&result));
                }
                if manual {
                    alert(&ready_text(&result));
                }
            } else {
                // Not signed with our key: never keep it where the next start would look.
                let _ = fs::remove_dir_all(root().join(&result));
                NEWS.replace("The last download failed verification, so it was removed.".into());
                if manual {
                    alert("The update failed verification, so it was removed and not installed.");
                }
            }
        } else if manual {
            alert(match result.as_str() {
                "current" => "You have the latest version.",
                "checksum" => {
                    "The update download was damaged, so it was not installed. Try again later."
                }
                _ => "Could not check for updates. Check your internet connection.",
            });
        }
        hub::refresh_about();
    }
    if options::get().auto_download
        && LAST
            .get()
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(86400))
    {
        check(false);
    }
}
#[cfg(test)]
#[test]
fn embedded_windows_powershell() {
    let script = concat!(
        include_str!("update.ps1"),
        "\nif (Test-NewRelease 'v1.10.0' '1.9.0') { Write-Output \"$repo/$env:MF_VERSION\" }"
    );
    assert_eq!(
        run(script),
        concat!("innoce9t/desktop-cards/", env!("CARGO_PKG_VERSION"))
    );
}
#[cfg(test)]
#[test]
fn staged_release_windows_powershell() {
    // Exercise the same command line used by the embedded updater with
    // local HTTP fixtures on Windows PowerShell 5.1.
    let (_, fixtures) = include_str!("../tests/update.ps1")
        .split_once("foreach ($bad")
        .unwrap();
    let script = format!("{}\nforeach ($bad{}", include_str!("update.ps1"), fixtures);
    assert_eq!(run(&script), "Update tests passed");
}
#[cfg(test)]
#[test]
fn only_version_folders() {
    assert!(valid("v1.2.30"));
    for bad in [
        "v1.2.3/..",
        "v1.2.",
        "../foo",
        "current",
        "v1.3.4-beta",
        "v1.2.3.4",
        "1.2.3",
    ] {
        assert!(!valid(bad));
    }
    assert!(version("v1.10.0") > version("v1.9.9"));
    assert!(
        newer("v999.0.0") && !newer(concat!("v", env!("CARGO_PKG_VERSION"))) && !newer("v0.0.1")
    );
}
#[cfg(test)]
#[test]
fn signatures() {
    // A throwaway test key, not the release key.
    let hex = |s: &str| {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect::<Vec<u8>>()
    };
    let key = hex(
        "454353312000000048f79be50789b880c37d209a7510cc868df7c96b87dbdff5f1013081b172f3db28be10fcacb7994bf9d8db05d9588a6aee8d92d485a117d4e3989900a87e2fd9",
    );
    let sig = hex(
        "3dd465836f9e4c0e7810958a8c4be3e77003035edf44310ae847bc6182a158603f41a1822966f97e10e7c3129f33863ca4a9a2259a54381cc60a5ef55a5d3398",
    );
    assert!(genuine(b"My Fences test", &sig, &key));
    assert!(!genuine(b"My Fences tesT", &sig, &key), "changed file");
    let mut bad = sig.clone();
    bad[10] ^= 1;
    assert!(!genuine(b"My Fences test", &bad, &key), "changed signature");
    assert!(
        !genuine(b"My Fences test", &sig, &KEY),
        "signed by another key"
    );
    assert!(!genuine(b"My Fences test", &sig[..63], &key));
}
