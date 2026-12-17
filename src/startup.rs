//! Start Dunes when the user signs in to Windows, through the per-user Run key.
use crate::draw::wide;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Dunes";

/// What Windows should run. The flag keeps the gallery closed.
fn command(exe: &str) -> String {
    format!("\"{exe}\" --tray")
}
/// A build that cargo just made is for testing and should not come back by itself.
fn lasting(exe: &str) -> bool {
    let exe = exe.to_lowercase();
    !exe.contains(r"\target\release\") && !exe.contains(r"\target\debug\")
}
unsafe fn current() -> Option<String> {
    let mut v = [0u16; 1024];
    let mut n = size_of_val(&v) as u32;
    let r = RegGetValueW(
        HKEY_CURRENT_USER,
        wide(KEY).as_ptr(),
        wide(NAME).as_ptr(),
        RRF_RT_REG_SZ,
        null_mut(),
        v.as_mut_ptr().cast(),
        &mut n,
    );
    (r == 0).then(|| String::from_utf16_lossy(&v[..(n as usize / 2).saturating_sub(1)]))
}
/// Make Windows agree with the setting, also after the app was moved. A pause set in
/// Task Manager is kept by Windows elsewhere and stays as it is.
pub unsafe fn sync(on: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe = exe.to_string_lossy();
    if !lasting(&exe) {
        return false;
    }
    set(&exe, on)
}
/// The same for a program somewhere else, as the installer needs it.
pub unsafe fn set(exe: &str, on: bool) -> bool {
    if !on {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr());
        return current().is_none();
    }
    let want = command(exe);
    if current().as_deref() == Some(&want) {
        return true;
    }
    let v = wide(&want);
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        wide(KEY).as_ptr(),
        wide(NAME).as_ptr(),
        REG_SZ,
        v.as_ptr().cast(),
        (v.len() * 2) as u32,
    ) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_survives_spaces() {
        assert_eq!(
            command(r"C:\My apps\Dunes.exe"),
            "\"C:\\My apps\\Dunes.exe\" --tray"
        );
        assert!(lasting(r"C:\My apps\Dunes.exe"));
        assert!(!lasting(r"C:\Dunes\target\Release\dunes.exe"));
    }
}
