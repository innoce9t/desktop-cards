//! The Microsoft Store version (`--features store`). It runs from a package that
//! Windows installs, updates and removes, so it leaves the app's own updater, the
//! registry entry for starting with Windows, the desktop menu entry and the
//! administrator prompt alone.
use super::*;
use windows_sys::Win32::{
    Storage::Packaging::Appx::GetCurrentPackageFamilyName,
    System::{Recovery::*, Registry::*},
};

pub const ON: bool = cfg!(feature = "store");
/// The start-up task's name in store/AppxManifest.xml.
const TASK: &str = "DesktopCards";

fn family() -> Option<String> {
    let mut buf = [0u16; 256];
    let mut n = buf.len() as u32;
    let got = unsafe { GetCurrentPackageFamilyName(&mut n, buf.as_mut_ptr()) } == 0;
    got.then(|| String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]))
}
/// Whether Windows starts the app at sign-in: 2 is on, 4 is on by a policy.
pub fn starts() -> bool {
    let Some(family) = family() else { return false };
    let key = format!(
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\{family}\{TASK}"
    );
    let (mut state, mut n) = (0u32, 4u32);
    let got = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(&key).as_ptr(),
            w("State").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut state).cast(),
            &mut n,
        )
    } == 0;
    got && matches!(state, 2 | 4)
}
/// Only the user may turn a packaged app's start-up task on, in Windows' own settings.
pub unsafe fn startup_settings(h: HWND) {
    ShellExecuteW(
        h,
        null(),
        w("ms-settings:startupapps").as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}
/// The Store closes the app to update it; ask Windows to open it again afterwards.
pub unsafe fn restart_after_update() {
    if ON {
        RegisterApplicationRestart(
            null(),
            RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT,
        );
    }
}

#[test]
fn no_package_here() {
    assert!(family().is_none() && !starts());
}
