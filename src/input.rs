//! Low-level mouse and keyboard hooks and the gesture state machine.
//!
//! The hooks run on the thread that installed them (the main thread), so the
//! state lives in a thread-local and every callback stays short.

use std::cell::RefCell;

use crate::gesture::{Mode, Session};
use crate::platform::windows::{
    hooks, user32, window, HWND, HHOOK, KBDLLHOOKSTRUCT, LPARAM, LRESULT, MSLLHOOKSTRUCT, WPARAM,
};

const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;

const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
// The low-level keyboard hook reports the left/right variants for Alt.
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;

/// A drag in progress, plus the button that started it.
#[derive(Clone, Copy)]
struct Drag {
    session: Session,
    hwnd: HWND,
    up_message: u32,
}

#[derive(Clone, Copy, Default)]
struct State {
    enabled: bool,
    /// Alt is physically down.
    modifier_down: bool,
    drag: Option<Drag>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { enabled: true, ..State::default() });
    static HOOKS: RefCell<(HHOOK, HHOOK)> = const { RefCell::new((0, 0)) };
}

fn snapshot() -> State {
    STATE.with(|state| *state.borrow())
}

fn store(state: State) {
    STATE.with(|cell| *cell.borrow_mut() = state);
}

fn key_down(vk: i32) -> bool {
    (unsafe { user32::GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
}

pub fn is_enabled() -> bool {
    snapshot().enabled
}

pub fn set_enabled(enabled: bool) {
    let mut state = snapshot();
    state.enabled = enabled;
    store(state);
}

/// Installs both hooks. Returns false if either one fails.
pub fn install() -> bool {
    let mouse = hooks::install(hooks::WH_MOUSE_LL, Some(mouse_proc));
    let keyboard = if mouse != 0 {
        hooks::install(hooks::WH_KEYBOARD_LL, Some(keyboard_proc))
    } else {
        0
    };
    if mouse == 0 || keyboard == 0 {
        hooks::uninstall(mouse);
        hooks::uninstall(keyboard);
        return false;
    }
    HOOKS.with(|cell| *cell.borrow_mut() = (mouse, keyboard));
    true
}

pub fn uninstall() {
    HOOKS.with(|cell| {
        let (mouse, keyboard) = *cell.borrow();
        hooks::uninstall(mouse);
        hooks::uninstall(keyboard);
        *cell.borrow_mut() = (0, 0);
    });
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return hooks::next(0, code, wparam, lparam);
    }
    let message = wparam as u32;
    let info = &*(lparam as *const MSLLHOOKSTRUCT);
    let cursor = (info.pt.x, info.pt.y);
    let mut state = snapshot();
    match message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN
            if state.enabled
                && state.modifier_down
                && !key_down(VK_SHIFT)
                && !key_down(VK_CONTROL) =>
        {
            let mode = if message == WM_LBUTTONDOWN {
                Mode::Move
            } else {
                Mode::Resize
            };
            if let Some(hwnd) = window::target_at(info.pt) {
                if window::is_maximized(hwnd) {
                    window::restore(hwnd);
                }
                if let Some(rect) = window::rect(hwnd) {
                    window::raise(hwnd);
                    state.drag = Some(Drag {
                        session: Session::begin(mode, cursor, rect),
                        hwnd,
                        up_message: message + 1,
                    });
                    store(state);
                    return 1;
                }
            }
        }
        WM_MOUSEMOVE => {
            if let Some(drag) = state.drag {
                // Do not swallow moves: that would also freeze the cursor.
                let frame = drag.session.frame(cursor);
                window::apply(drag.hwnd, frame);
            }
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            if let Some(drag) = state.drag {
                if drag.up_message == message {
                    state.drag = None;
                    store(state);
                    return 1;
                }
            }
        }
        _ => {}
    }
    hooks::next(0, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return hooks::next(0, code, wparam, lparam);
    }
    let message = wparam as u32;
    let info = &*(lparam as *const KBDLLHOOKSTRUCT);
    if info.vk_code == VK_MENU as u32 || info.vk_code == VK_LMENU || info.vk_code == VK_RMENU {
        let mut state = snapshot();
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN => state.modifier_down = true,
            WM_KEYUP | WM_SYSKEYUP => state.modifier_down = false,
            _ => {}
        }
        store(state);
    }
    hooks::next(0, code, wparam, lparam)
}
