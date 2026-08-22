# Architecture

hintnav is cross-platform by design: a platform-agnostic Rust core plus per-OS
backends, wrapped in a native app shell.

## Layers

| Layer    | Location            | Responsibility                                        |
|----------|---------------------|-------------------------------------------------------|
| Core     | `crates/core/`       | Element model, hint assignment. No platform code.     |
| Backend  | `crates/macos/`      | Enumerate on-screen elements (AXUIElement on macOS). |
| FFI      | `crates/macos/src/ffi.rs` | C ABI bridge exposing the pipeline to the shell. |
| Shell    | `apps/macos/`        | Overlay window, global hotkeys, calls into core.      |

## FFI bridge

`crates/macos/src/ffi.rs` exposes the enumerate → hint pipeline as a C ABI
(`#[no_mangle] extern "C"`) so the Swift/AppKit shell can call it. Rust is
compiled as a staticlib (`libhintnav_macos.a`); the shell links it and calls
`hintnav_enumerate_hints` / `hintnav_hint_vec_free`.

Ownership: **Rust allocates, Rust frees.** The shell reads the returned
`HintnavHintVec` and hands it back to `hintnav_hint_vec_free`; it never frees
the pointers itself. The C declarations live in `apps/macos/HintnavBridge.h`;
`apps/macos/Bridge.swift` is the reference contract for the step-2 shell.

## macOS backend

- Frontmost app pid via CGWindowList (first on-screen window in layer 0,
  excluding our own pid).
- Bounded AX tree walk: depth 25, 2000 elements, 2s per-element messaging
  timeout.
- Walk filters to actionable elements (interactive AX roles + press-action
  fallback); containers excluded.
- `AXChildren` + `AXWindows` union at the app root so backgrounded apps
  enumerate.
- `AXManualAccessibility` set on the app root so Chromium/Electron build their
  web-content tree.

## Data flow

1. Backend enumerates on-screen elements → `Vec<Element>` (id + frame).
2. Core assigns a keyboard hint to each element.
3. Shell draws the hint over the element's frame.
4. User types the hint → shell activates the element.

## Platform strategy

- macOS first: AXUIElement backend + Swift/AppKit shell.
- Windows/Linux later: their own backends, same core.
