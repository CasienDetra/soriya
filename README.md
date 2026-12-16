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

No third-party dependencies: the standard library plus hand-written Win32
bindings.

## Use

Run `soriya.exe`. It lives in the notification area.

- Alt + left-drag moves the window under the cursor.
- Alt + right-drag resizes it from the nearest corner.
- Dragging a maximized window restores it first.
- The tray menu can disable the gestures, toggle starting with Windows, or
  exit.

## Caveats

Two caveats: 125 Hz is below the refresh rate of some high-refresh monitors,
so dragging may look less smooth there; and synchronous `SetWindowPos` can
block the single writer on a hung target, delaying updates to any later drag
until it recovers. The latter is documented and may be an acceptable
trade-off. I couldn't run tests or Clippy because command execution was
denied, so this is a source review only.

## Build

Install Rust, then run:

```powershell
cargo build --release
```
