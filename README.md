# Soriya

Soriya is a planned Windows desktop utility for controlling windows with
modifier-key mouse gestures. It is inspired by the interaction idea in Drift,
but has its own name, project layout, and implementation.

## Source layout

- `src/main.rs` - process entry point
- `src/app.rs` - application lifecycle and coordination
- `src/input.rs` - gesture input state
- `src/gesture.rs` - gesture definitions and decisions
- `src/preferences.rs` - user settings
- `src/platform/windows/hooks.rs` - Windows input hooks
- `src/platform/windows/window.rs` - window lookup and positioning
- `src/platform/windows/tray.rs` - notification-area menu

The scaffold has no third-party dependencies. The Windows features are not
implemented yet.

## Build

Install Rust, then run:

```powershell
cargo build --release
```
