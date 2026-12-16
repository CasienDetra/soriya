//! Start-with-Windows setting, stored in the user's Run key.

use crate::platform::windows::{advapi32, kernel32, wide, HKEY};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Soriya";

/// Predefined registry keys are sign-extended 32-bit handles on 64-bit Windows.
const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as i32 as isize;

const KEY_QUERY_VALUE: u32 = 0x0001;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;

pub fn autostart_enabled() -> bool {
    unsafe {
        let sub_key = wide(RUN_KEY);
        let mut key: HKEY = 0;
        if advapi32::RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        ) != 0
        {
            return false;
        }
        let name = wide(VALUE_NAME);
        let mut size = 0u32;
        let exists = advapi32::RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) == 0;
        advapi32::RegCloseKey(key);
        exists
    }
}

pub fn set_autostart(enabled: bool) {
    unsafe {
        let sub_key = wide(RUN_KEY);
        let mut key: HKEY = 0;
        if advapi32::RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) != 0
        {
            return;
        }
        let name = wide(VALUE_NAME);
        if enabled {
            let command = exe_command();
            advapi32::RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                command.as_ptr() as *const u8,
                (command.len() * 2) as u32,
            );
        } else {
            advapi32::RegDeleteValueW(key, name.as_ptr());
        }
        advapi32::RegCloseKey(key);
    }
}

/// The quoted path of the running executable, as UTF-16 with a null terminator.
fn exe_command() -> Vec<u16> {
    // shortcut: assumes the exe path fits in 1024 UTF-16 units; widen if long-path installs matter.
    let mut buffer = [0u16; 1024];
    let len = unsafe { kernel32::GetModuleFileNameW(0, buffer.as_mut_ptr(), buffer.len() as u32) }
        as usize;
    let path = String::from_utf16_lossy(&buffer[..len]);
    wide(&format!("\"{path}\""))
}
