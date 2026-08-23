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
overlay window shell and the global hotkey (⌥⌘K toggle via Carbon
`RegisterEventHotKey`) are in place (`apps/macos/`), pending MacBook runtime
verification (SSH can't run AX). The write side (`activate`) is pending step
3.

## 3. Wire core → shell

Type hint → activate element (AXUIElement perform action). (done)

The write-side FFI (`hintnav_activate`, `crates/macos/src/ffi.rs`) plus the
shell's Carbon hint-key capture (`HintKeyManager.swift`) close the read→write
gap: hints are drawn, typing a hint letter activates the element, Esc
dismisses. Chain hints (beyond 26 elements) don't activate yet.

## 4. Windows / Linux backends

Same core, new backends.
