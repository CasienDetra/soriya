#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gesture;
mod input;
mod platform;
mod preferences;
mod update;

fn main() {
    // Per-monitor-v2 awareness keeps cursor and window coordinates in physical
    // pixels; it must precede any Win32 call.
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
    unsafe {
        platform::windows::user32::SetProcessDpiAwarenessContext(
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    app::run();
}
