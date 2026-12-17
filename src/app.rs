//! Application lifecycle: single instance, tray icon, hooks, message loop.

use crate::input;
use crate::platform::windows::{kernel32, tray, user32, wide, MSG};
use crate::update;

const ERROR_ALREADY_EXISTS: u32 = 183;
const MB_ICONERROR: u32 = 0x10;

pub fn run() {
    update::cleanup();
    unsafe {
        let Some(mutex) = single_instance() else {
            return;
        };
        let Some(hwnd) = tray::create() else {
            kernel32::CloseHandle(mutex);
            return;
        };
        if !input::install() {
            tray::remove(hwnd);
            kernel32::CloseHandle(mutex);
            return;
        }
        update::check_in_background(hwnd);

        let mut message: MSG = std::mem::zeroed();
        while user32::GetMessageW(&mut message, 0, 0, 0) > 0 {
            user32::TranslateMessage(&message);
            user32::DispatchMessageW(&message);
        }

        input::uninstall();
        if !update::apply_on_exit() {
            let text = wide("The update could not be applied.");
            let title = wide("Soriya update");
            user32::MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_ICONERROR);
        }
        tray::remove(hwnd);
        kernel32::CloseHandle(mutex);
    }
}

/// Keeps a second launch from installing duplicate hooks.
unsafe fn single_instance() -> Option<isize> {
    let name = wide("Soriya.SingleInstance");
    let handle = kernel32::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    if handle == 0 {
        return None;
    }
    if kernel32::GetLastError() == ERROR_ALREADY_EXISTS {
        kernel32::CloseHandle(handle);
        return None;
    }
    Some(handle)
}
