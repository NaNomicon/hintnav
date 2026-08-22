# Architecture

hintnav is cross-platform by design: a platform-agnostic Rust core plus per-OS
backends, wrapped in a native app shell.

## Layers

| Layer    | Location            | Responsibility                                        |
|----------|---------------------|-------------------------------------------------------|
| Core     | `crates/core/`       | Element model, hint assignment. No platform code.     |
| Backend  | `crates/macos/`      | Enumerate on-screen elements (AXUIElement on macOS). |
| Shell    | `apps/macos/`        | Overlay window, global hotkeys, calls into core.      |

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
