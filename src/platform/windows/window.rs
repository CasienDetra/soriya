//! Window lookup, filtering and positioning through Win32.

use std::mem::size_of;

use super::{user32, HWND, MONITORINFO, POINT};
use crate::gesture::Rect;

pub const GA_ROOT: u32 = 2;

const SW_RESTORE: i32 = 9;
const SW_MAXIMIZE: i32 = 3;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const FULLSCREEN_TOLERANCE: i32 = 2;

const SHELL_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// The root window under the cursor, if it is a valid gesture target.
pub fn target_at(point: POINT) -> Option<HWND> {
    unsafe {
        let under = user32::WindowFromPoint(point);
        if under == 0 {
            return None;
        }
        let root = user32::GetAncestor(under, GA_ROOT);
        (root != 0 && eligible(root)).then_some(root)
    }
}

fn eligible(hwnd: HWND) -> bool {
    unsafe {
        if user32::IsWindowVisible(hwnd) == 0 || user32::IsIconic(hwnd) != 0 {
            return false;
        }
        let mut pid = 0;
        user32::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        !is_shell(hwnd) && !is_fullscreen(hwnd)
    }
}

fn is_shell(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 64];
    let len = unsafe { user32::GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    let class = String::from_utf16_lossy(&buffer[..len.max(0) as usize]);
    SHELL_CLASSES.contains(&class.as_str())
}

/// A window covering its whole monitor while not maximized: a fullscreen app.
fn is_fullscreen(hwnd: HWND) -> bool {
    unsafe {
        if user32::IsZoomed(hwnd) != 0 {
            return false;
        }
        let Some(window) = rect(hwnd) else {
            return false;
        };
        let monitor = user32::MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cb_size = size_of::<MONITORINFO>() as u32;
        if user32::GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let screen = Rect::from(info.rc_monitor);
        let close = |a: i32, b: i32| (a - b).abs() <= FULLSCREEN_TOLERANCE;
        close(window.left, screen.left)
            && close(window.top, screen.top)
            && close(window.right, screen.right)
            && close(window.bottom, screen.bottom)
    }
}

pub fn rect(hwnd: HWND) -> Option<Rect> {
    let mut raw = super::RECT::default();
    let ok = unsafe { user32::GetWindowRect(hwnd, &mut raw) } != 0;
    ok.then(|| raw.into())
}

pub fn is_maximized(hwnd: HWND) -> bool {
    unsafe { user32::IsZoomed(hwnd) != 0 }
}

pub fn restore(hwnd: HWND) {
    unsafe {
        user32::ShowWindow(hwnd, SW_RESTORE);
    }
}

/// Maximizes the window, or restores it when it is already maximized.
pub fn toggle_maximized(hwnd: HWND) {
    let command = if is_maximized(hwnd) {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    unsafe {
        user32::ShowWindow(hwnd, command);
    }
}

pub fn raise(hwnd: HWND) {
    unsafe {
        user32::SetForegroundWindow(hwnd);
    }
}

/// Applies a gesture frame. Blocks until the target processes it, so only
/// the writer thread may call this.
pub fn apply(hwnd: HWND, frame: Rect) {
    unsafe {
        user32::SetWindowPos(
            hwnd,
            0,
            frame.left,
            frame.top,
            frame.width(),
            frame.height(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
