//! Notification-area icon and its popup menu.

use std::mem::size_of;

use super::{
    kernel32, shell32, user32, wide, HMENU, HWND, LPARAM, LRESULT, NOTIFYICONDATAW, POINT, WM_APP,
    WM_DESTROY, WM_NULL, WNDCLASSEXW, WPARAM,
};
use crate::{input, preferences, update};

/// Message the icon sends to our hidden window.
pub const WM_TRAY: u32 = WM_APP + 1;
/// Posted when a newer release has been downloaded.
pub const WM_UPDATE: u32 = WM_APP + 2;

const CLASS_NAME: &str = "SoriyaTrayWindow";
const WINDOW_TITLE: &str = "Soriya";
const TRAY_ID: u32 = 1;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x01;

const MF_STRING: u32 = 0x0000;
const MF_CHECKED: u32 = 0x0008;
const MF_SEPARATOR: u32 = 0x0800;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_NONOTIFY: u32 = 0x0080;
const TPM_RETURNCMD: u32 = 0x0100;

const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;

const IDI_APPLICATION: usize = 32512;

const MENU_TOGGLE: usize = 1;
const MENU_AUTOSTART: usize = 2;
const MENU_UPDATE: usize = 3;
const MENU_EXIT: usize = 4;

/// Creates the hidden window and adds the tray icon. Returns the window.
pub fn create() -> Option<HWND> {
    unsafe {
        let instance = kernel32::GetModuleHandleW(std::ptr::null());
        let class_name = wide(CLASS_NAME);
        let class = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: 0,
        };
        if user32::RegisterClassExW(&class) == 0 {
            return None;
        }
        let title = wide(WINDOW_TITLE);
        let hwnd = user32::CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            instance,
            std::ptr::null(),
        );
        if hwnd == 0 {
            return None;
        }
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.hwnd = hwnd;
        data.uid = TRAY_ID;
        data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.u_callback_message = WM_TRAY;
        data.h_icon = user32::LoadIconW(0, IDI_APPLICATION as *const u16);
        set_text(&mut data.sz_tip, WINDOW_TITLE);
        if shell32::Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            user32::DestroyWindow(hwnd);
            return None;
        }
        Some(hwnd)
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.hwnd = hwnd;
        data.uid = TRAY_ID;
        shell32::Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

/// Shows the icon's menu next to the cursor and runs the chosen command.
pub fn show_menu(hwnd: HWND) {
    unsafe {
        let mut point = POINT::default();
        user32::GetCursorPos(&mut point);
        let menu: HMENU = user32::CreatePopupMenu();
        append(menu, MENU_TOGGLE, "Enabled", input::is_enabled());
        append(
            menu,
            MENU_AUTOSTART,
            "Start with Windows",
            preferences::autostart_enabled(),
        );
        user32::AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        match update::ready() {
            Some(ready) => append(
                menu,
                MENU_UPDATE,
                &format!("Update to {} and exit", ready.version),
                false,
            ),
            None => append(menu, MENU_UPDATE, "Check for updates", false),
        }
        append(menu, MENU_EXIT, "Exit", false);

        // Required by the shell so the menu closes when clicked away.
        user32::SetForegroundWindow(hwnd);
        let command = user32::TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        user32::DestroyMenu(menu);
        user32::PostMessageW(hwnd, WM_NULL, 0, 0);

        match command as usize {
            MENU_TOGGLE => input::set_enabled(!input::is_enabled()),
            MENU_AUTOSTART => preferences::set_autostart(!preferences::autostart_enabled()),
            MENU_UPDATE => match update::ready() {
                Some(_) => user32::PostQuitMessage(0),
                None => update::check_in_background(hwnd),
            },
            MENU_EXIT => user32::PostQuitMessage(0),
            _ => {}
        }
    }
}

fn append(menu: HMENU, id: usize, text: &str, checked: bool) {
    let text = wide(text);
    let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
    unsafe {
        user32::AppendMenuW(menu, flags, id, text.as_ptr());
    }
}

/// Copies `text` into a fixed UTF-16 buffer, always null-terminated.
fn set_text(dest: &mut [u16], text: &str) {
    let limit = dest.len() - 1;
    dest.fill(0);
    for (slot, ch) in dest.iter_mut().take(limit).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

/// Shows a balloon tip from the tray icon.
pub fn notify(hwnd: HWND, title: &str, text: &str) {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
        data.hwnd = hwnd;
        data.uid = TRAY_ID;
        data.u_flags = NIF_INFO;
        data.dw_info_flags = NIIF_INFO;
        set_text(&mut data.sz_info_title, title);
        set_text(&mut data.sz_info, text);
        shell32::Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TRAY => {
            let event = lparam as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            0
        }
        WM_UPDATE => {
            if let Some(ready) = update::ready() {
                notify(
                    hwnd,
                    "Soriya update",
                    &format!(
                        "{} is ready. It will be applied when you exit.",
                        ready.version
                    ),
                );
            }
            0
        }
        WM_DESTROY => {
            user32::PostQuitMessage(0);
            0
        }
        _ => user32::DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
