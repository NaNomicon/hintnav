# hintnav — macOS app shell

Swift/AppKit shell for the macOS build of hintnav. Not built on Linux CI
(Swift/AppKit); verified on the MacBook.

Responsibilities:

- **Overlay window** (`OverlayWindow.swift` + `OverlayView.swift`) — borderless,
  transparent, click-through window per screen that draws keyboard hints over
  on-screen element frames. `HintnavApp.swift` is the entry point.
- **Core bridge** (`Bridge.swift` + `HintnavBridge.h`) — calls the Rust FFI
  (`hintnav_enumerate_hints`) to enumerate the frontmost app's elements and
  assign hints.
- **Global hotkey** (`HotkeyManager.swift`) — ⌥⌘K toggles the overlay via
  Carbon's `RegisterEventHotKey` (consumes the key, no extra TCC grant). Hint
  keypress routing to the Rust core's `activate` is a later step.

Build/link against the Rust staticlib (`cargo build -p hintnav-macos
--target aarch64-apple-darwin --release` → `libhintnav_macos.a`) plus
frameworks ApplicationServices, CoreGraphics, CoreFoundation, AppKit,
QuartzCore, Carbon, objc. Direct Swift reference prevents dead-stripping.
