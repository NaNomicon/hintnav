# hintnav — macOS app shell

Swift/AppKit shell for the macOS build of hintnav. Not built on Linux CI
(Swift/AppKit); verified on the MacBook.

Responsibilities:

- **Overlay window** (`OverlayWindow.swift` + `OverlayView.swift`) — borderless,
  transparent, click-through window per screen that draws keyboard hints over
  on-screen element frames. `HintnavApp.swift` is the entry point.
- **Core bridge** (`Bridge.swift` + `HintnavBridge.h`) — calls the Rust FFI
  (`hintnav_enumerate_hints`, `hintnav_activate`) to enumerate the frontmost
  app's elements, assign hints, and activate a hinted element by id+frame.
- **Global hotkey** (`HotkeyManager.swift`) — ⌥⌘K toggles the overlay via
  Carbon's `RegisterEventHotKey` (consumes the key, no extra TCC grant).
- **Hint keys** (`HintKeyManager.swift`) — captures a-z + Esc as Carbon
  hotkeys while the overlay is shown. Typing a hint letter activates the
  element (→ `hintnav_activate`); Esc dismisses. Registered only while the
  overlay is visible, so the target app's typing is undisturbed. Carbon, not
  NSEvent, because the `.nonactivatingPanel` overlay means hintnav is never
  key (a local monitor would never fire; a global one would leak the key).
  Matches by physical key position (Carbon keycodes), so hint letters assume
  a QWERTY layout.

Build/link against the Rust staticlib (`cargo build -p hintnav-macos
--target aarch64-apple-darwin --release` → `libhintnav_macos.a`) plus
frameworks ApplicationServices, CoreGraphics, CoreFoundation, AppKit,
QuartzCore, Carbon, objc. Direct Swift reference prevents dead-stripping.
