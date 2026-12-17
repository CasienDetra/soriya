//! Hand-written Win32 bindings shared by the Windows modules.
//!
//! Only what Soriya uses, declared directly: no crates, no generated bindings.

pub mod hooks;
pub mod http;
pub mod tray;
pub mod window;

use crate::gesture::Rect;

pub type HWND = isize;
pub type HINSTANCE = isize;
pub type HHOOK = isize;
pub type HICON = isize;
pub type HMENU = isize;
pub type HKEY = isize;
pub type LRESULT = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

impl From<Rect> for RECT {
    fn from(r: Rect) -> Self {
        RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub w_param: WPARAM,
    pub l_param: LPARAM,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouse_data: u32,
    pub flags: u32,
    pub time: u32,
    pub extra_info: usize,
}

#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub vk_code: u32,
    pub scan_code: u32,
    pub flags: u32,
    pub time: u32,
    pub extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MONITORINFO {
    pub cb_size: u32,
    pub rc_monitor: RECT,
    pub rc_work: RECT,
    pub dw_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cb_size: u32,
    pub hwnd: HWND,
    pub uid: u32,
    pub u_flags: u32,
    pub u_callback_message: u32,
    pub h_icon: HICON,
    pub sz_tip: [u16; 128],
    pub dw_state: u32,
    pub dw_state_mask: u32,
    pub sz_info: [u16; 256],
    pub u_timeout_or_version: u32,
    pub sz_info_title: [u16; 64],
    pub dw_info_flags: u32,
    pub guid_item: GUID,
    pub h_balloon_icon: HICON,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cb_size: u32,
    pub style: u32,
    pub lpfn_wnd_proc: WNDPROC,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub h_instance: HINSTANCE,
    pub h_icon: HICON,
    pub h_cursor: isize,
    pub hbr_background: isize,
    pub lpsz_menu_name: *const u16,
    pub lpsz_class_name: *const u16,
    pub h_icon_sm: HICON,
}

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;
pub type HOOKPROC = Option<unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT>;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_APP: u32 = 0x8000;

/// UTF-16, null-terminated, for the `...W` functions.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Full path of the running executable.
pub fn exe_path() -> Option<std::path::PathBuf> {
    // shortcut: assumes the exe path fits in 1024 UTF-16 units; widen for long-path installs.
    let mut buffer = [0u16; 1024];
    let len = unsafe { kernel32::GetModuleFileNameW(0, buffer.as_mut_ptr(), buffer.len() as u32) }
        as usize;
    if len == 0 || len >= buffer.len() {
        return None;
    }
    Some(std::path::PathBuf::from(String::from_utf16_lossy(
        &buffer[..len],
    )))
}

pub mod kernel32 {
    use std::ffi::c_void;

    use super::HINSTANCE;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
        pub fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> isize;
        pub fn GetLastError() -> u32;
        pub fn GetModuleFileNameW(module: HINSTANCE, buffer: *mut u16, size: u32) -> u32;
        pub fn MoveFileExW(existing: *const u16, new_name: *const u16, flags: u32) -> i32;
        pub fn DeleteFileW(name: *const u16) -> i32;
        pub fn CloseHandle(handle: isize) -> i32;
    }
}

pub mod user32 {
    use std::ffi::c_void;

    use super::{
        HHOOK, HICON, HINSTANCE, HMENU, HOOKPROC, HWND, LPARAM, LRESULT, MONITORINFO, MSG, POINT,
        RECT, WNDCLASSEXW, WPARAM,
    };

    #[link(name = "user32")]
    extern "system" {
        pub fn SetWindowsHookExW(
            id_hook: i32,
            proc: HOOKPROC,
            module: HINSTANCE,
            thread_id: u32,
        ) -> HHOOK;
        pub fn UnhookWindowsHookEx(hook: HHOOK) -> i32;
        pub fn CallNextHookEx(hook: HHOOK, code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;

        pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, filter_min: u32, filter_max: u32) -> i32;
        pub fn TranslateMessage(msg: *const MSG) -> i32;
        pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
        pub fn PostMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> i32;
        pub fn PostQuitMessage(exit_code: i32);

        pub fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
        pub fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: HWND,
            menu: HMENU,
            instance: HINSTANCE,
            param: *const c_void,
        ) -> HWND;
        pub fn DestroyWindow(hwnd: HWND) -> i32;
        pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;

        pub fn GetCursorPos(point: *mut POINT) -> i32;
        pub fn WindowFromPoint(point: POINT) -> HWND;
        pub fn GetAncestor(hwnd: HWND, flags: u32) -> HWND;
        pub fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
        pub fn SetWindowPos(
            hwnd: HWND,
            insert_after: HWND,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
        pub fn IsZoomed(hwnd: HWND) -> i32;
        pub fn IsIconic(hwnd: HWND) -> i32;
        pub fn IsWindowVisible(hwnd: HWND) -> i32;
        pub fn ShowWindow(hwnd: HWND, command: i32) -> i32;
        pub fn SetForegroundWindow(hwnd: HWND) -> i32;
        pub fn GetAsyncKeyState(vk: i32) -> i16;
        pub fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, ty: u32) -> i32;
        pub fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        pub fn GetDoubleClickTime() -> u32;
        pub fn GetSystemMetrics(index: i32) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
        pub fn GetClassNameW(hwnd: HWND, buffer: *mut u16, size: i32) -> i32;

        pub fn MonitorFromWindow(hwnd: HWND, flags: u32) -> isize;
        pub fn GetMonitorInfoW(monitor: isize, info: *mut MONITORINFO) -> i32;

        pub fn LoadIconW(instance: HINSTANCE, name: *const u16) -> HICON;
        pub fn CreatePopupMenu() -> HMENU;
        pub fn AppendMenuW(menu: HMENU, flags: u32, item: usize, text: *const u16) -> i32;
        pub fn TrackPopupMenu(
            menu: HMENU,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: HWND,
            rect: *const RECT,
        ) -> i32;
        pub fn DestroyMenu(menu: HMENU) -> i32;
    }
}

pub mod shell32 {
    use super::NOTIFYICONDATAW;

    #[link(name = "shell32")]
    extern "system" {
        pub fn Shell_NotifyIconW(message: u32, data: *const NOTIFYICONDATAW) -> i32;
    }
}

pub mod advapi32 {
    use super::HKEY;

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegOpenKeyExW(
            key: HKEY,
            sub_key: *const u16,
            options: u32,
            desired: u32,
            result: *mut HKEY,
        ) -> i32;
        pub fn RegQueryValueExW(
            key: HKEY,
            name: *const u16,
            reserved: *mut u32,
            ty: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        pub fn RegSetValueExW(
            key: HKEY,
            name: *const u16,
            reserved: u32,
            ty: u32,
            data: *const u8,
            size: u32,
        ) -> i32;
        pub fn RegDeleteValueW(key: HKEY, name: *const u16) -> i32;
        pub fn RegCloseKey(key: HKEY) -> i32;
    }
}
