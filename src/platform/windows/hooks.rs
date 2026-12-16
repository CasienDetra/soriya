//! Installing and removing the low-level mouse and keyboard hooks.

use super::{kernel32, user32, HHOOK, HOOKPROC, LPARAM, LRESULT, WPARAM};

pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;

/// Installs a global low-level hook on the current thread.
pub fn install(id: i32, proc: HOOKPROC) -> HHOOK {
    unsafe {
        let module = kernel32::GetModuleHandleW(std::ptr::null());
        user32::SetWindowsHookExW(id, proc, module, 0)
    }
}

pub fn uninstall(hook: HHOOK) {
    if hook != 0 {
        unsafe {
            user32::UnhookWindowsHookEx(hook);
        }
    }
}

/// Passes an event on to the next hook in the chain.
pub fn next(hook: HHOOK, code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { user32::CallNextHookEx(hook, code, wparam, lparam) }
}
