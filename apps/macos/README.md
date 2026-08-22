# hintnav — macOS app shell

This directory will hold the Swift/AppKit shell for the macOS build of
hintnav. It is a placeholder for now.

Planned responsibilities:

- **Overlay window** — draws the keyboard hints over on-screen elements.
- **Global hotkeys** — captures the hint keypresses and routes them to the
  Rust core.
- **Core bridge** — calls into the Rust core (`hintnav-core`) to assign
  hints, and into the macOS backend (`hintnav-macos`) to enumerate elements.

The Swift shell will be added in a later milestone. macOS is the first
supported platform; Windows and Linux backends will follow.
