# Development

## Build & test

```sh
cargo test          # run core self-checks
cargo run -p hintnav-macos --bin enumerate -- --debug   # real AX enumeration (macOS)
```

## Platform notes

- The core is platform-agnostic and testable anywhere.
- The macOS backend (AXUIElement) requires macOS to develop and test. On
  non-macOS the CLI falls back to mock data so the pipeline stays exercisable.
- Runtime AX verification needs a GUI terminal (Ghostty) with Accessibility
  permission; SSH sessions lack it.
- The Swift/AppKit shell lives in `apps/macos/` and is not yet built.
