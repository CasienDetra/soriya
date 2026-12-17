//! Low-level mouse and keyboard hooks and the gesture state machine.
//!
//! The hooks run on the thread that installed them (the main thread), so the
//! state lives in a thread-local and every callback stays short.

use std::cell::RefCell;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::gesture::{Mode, Rect, Session};
use crate::platform::windows::{
    hooks, user32, window, HHOOK, HWND, KBDLLHOOKSTRUCT, LPARAM, LRESULT, MSLLHOOKSTRUCT, WPARAM,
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

const VK_LBUTTON: i32 = 0x01;
const VK_RBUTTON: i32 = 0x02;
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
    /// Last frame handed to the writer, to skip repeated updates.
    last_frame: Rect,
    /// When that frame was handed over, for the update cadence.
    last_enqueue: Instant,
}

/// Whether the button that started the drag is no longer physically down.
fn lost_release(up_message: u32, down: impl Fn(i32) -> bool) -> bool {
    let button = if up_message == WM_LBUTTONUP {
        VK_LBUTTON
    } else {
        VK_RBUTTON
    };
    !down(button)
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

/// The newest frame waiting to be applied. The hook overwrites it, so a slow
/// target app only ever receives the latest position instead of a backlog.
struct Pending {
    frame: Mutex<Option<(HWND, Rect)>>,
    signal: Condvar,
}

static PENDING: OnceLock<Arc<Pending>> = OnceLock::new();

/// Fastest rate frames are handed to the writer: above any display refresh,
/// below a high-polling-rate mouse.
const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(8);

/// Hands frames to a writer thread: the hook never blocks on the target.
fn pending() -> &'static Arc<Pending> {
    PENDING.get_or_init(|| {
        let pending = Arc::new(Pending {
            frame: Mutex::new(None),
            signal: Condvar::new(),
        });
        let worker = Arc::clone(&pending);
        std::thread::spawn(move || loop {
            let (hwnd, frame) = {
                let mut slot = worker.frame.lock().unwrap();
                while slot.is_none() {
                    slot = worker.signal.wait(slot).unwrap();
                }
                slot.take().unwrap()
            };
            // shortcut: a hung target stalls this writer; the hook, cursor and
            // tray stay responsive, and the newest frame lands when it recovers.
            window::apply(hwnd, frame);
        });
        pending
    })
}

fn enqueue(hwnd: HWND, frame: Rect) {
    let pending = pending();
    *pending.frame.lock().unwrap() = Some((hwnd, frame));
    pending.signal.notify_one();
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
                        last_frame: rect,
                        last_enqueue: Instant::now(),
                    });
                    store(state);
                    return 1;
                }
            }
            store(state);
        }
        WM_MOUSEMOVE => {
            if let Some(drag) = state.drag {
                // A missed mouse-up would otherwise keep the drag alive.
                if lost_release(drag.up_message, key_down) {
                    state.drag = None;
                    store(state);
                }
            }
            if let Some(mut drag) = state.drag {
                // Do not swallow moves: that would also freeze the cursor.
                let frame = drag.session.frame(cursor);
                let now = Instant::now();
                if frame != drag.last_frame
                    && now.duration_since(drag.last_enqueue) >= MIN_FRAME_INTERVAL
                {
                    drag.last_frame = frame;
                    drag.last_enqueue = now;
                    state.drag = Some(drag);
                    store(state);
                    enqueue(drag.hwnd, frame);
                }
            }
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            if let Some(drag) = state.drag {
                if drag.up_message == message {
                    let frame = drag.session.frame(cursor);
                    if frame != drag.last_frame {
                        enqueue(drag.hwnd, frame);
                    }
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
            WM_KEYUP | WM_SYSKEYUP => {
                state.modifier_down = false;
            }
            _ => {}
        }
        store(state);
    }
    hooks::next(0, code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_released_button_ends_the_drag() {
        assert!(lost_release(WM_LBUTTONUP, |vk| vk != VK_LBUTTON));
        assert!(!lost_release(WM_LBUTTONUP, |vk| vk == VK_LBUTTON));
        assert!(lost_release(WM_RBUTTONUP, |vk| vk != VK_RBUTTON));
        assert!(!lost_release(WM_RBUTTONUP, |vk| vk == VK_RBUTTON));
    }
}
