# Roadmap

Order is deliberate: de-risk the unknown first.

## 1. Backend enumeration (done)

Real AXUIElement enumeration works on macOS: frontmost app detected via
CGWindowList, tree walked with depth/element caps, Chromium/Electron
`AXManualAccessibility` enabled. The CLI in `crates/macos/src/bin/enumerate.rs`
demonstrates the pipeline; non-macOS falls back to mock data.

Known gaps: Chromium first-call partial tree (settle delay mitigates), system
UI (menu bar, Spotlight) not enumerated.

## 2. Swift/AppKit shell

Overlay window that draws hint boxes over frames. Global hotkey capture.

Progress: the read-side FFI bridge (this step's dependency root) is done — the
enumerate → hint pipeline is exposed as a C ABI in `crates/macos/src/ffi.rs`,
with the C declarations and Swift reference contract in `apps/macos/`. The
overlay window shell is in place (`apps/macos/OverlayWindow.swift` +
`OverlayView.swift` + `HintnavApp.swift`), pending MacBook runtime
verification (SSH can't run AX). The write side (`activate`) is pending step
3. Global hotkey capture is also still pending in this step.

## 3. Wire core → shell

Type hint → activate element (AXUIElement perform action).

## 4. Windows / Linux backends

Same core, new backends.
