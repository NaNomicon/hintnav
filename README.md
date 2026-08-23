# hintnav

Keyboard-driven UI navigation. Press a key, jump to any on-screen element —
no mouse needed.

## What it is

hintnav assigns short keyboard hints to on-screen elements. Type the hint and
the app activates that element, letting you drive any UI entirely from the
keyboard.

## Architecture

Cross-platform by design: a platform-agnostic Rust core plus per-OS backends.

```
hintnav
├── crates/core/    Platform-agnostic core (hint assignment, element model)
├── crates/macos/   macOS Accessibility (AXUIElement) backend
└── apps/macos/     Swift/AppKit shell (overlay window + global hotkeys)
```

- **Rust core** — the shared logic: element model, hint assignment. No
  platform-specific code.
- **Per-OS backends** — enumerate on-screen elements and feed them to the
  core. macOS ships first; Windows and Linux come later.
- **App shell** — the native UI layer (overlay window, global hotkeys) that
  calls into the Rust core via the FFI bridge.

## Status

macOS is the first supported platform. The core and macOS backend are
functional — the backend enumerates real on-screen elements via AXUIElement,
assigns hints, and activates an element by id. The Swift/AppKit shell draws a
hint overlay per screen, toggles it with a global hotkey (⌥⌘K), and types a
hint letter to activate the element (Esc dismisses). The FFI bridge it calls
is in place.

## Known limitations

- Chromium/Electron apps (Chrome, VS Code, Arc, Slack, Discord) build their
  accessibility tree asynchronously; the first enumeration after launch may be
  partial.
- System UI (menu bar, Spotlight, file dialogs) is not enumerated — only the
  frontmost app's window tree.
- With more than 26 actionable elements, hints fall back to two-letter chains;
  the shell currently activates single-letter hints only (chain hints dismiss
  the overlay without activating).
- Hint keys are matched by **physical key position** (Carbon keycodes), so the
  hints assume a QWERTY layout. On Dvorak/Colemak/AZERTY the drawn hint letter
  won't match the keycap the user presses; the physical-key change is planned.

## License

GPL-3.0. See [LICENSE](LICENSE).

## Donations

Support development via [GitHub Sponsors](https://github.com/sponsors/NaNomicon).
