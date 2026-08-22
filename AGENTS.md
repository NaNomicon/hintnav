# Agent Instructions

## Package Manager
- Rust workspace (Cargo). No external package manager.

## Commands
| Task | Command |
|------|---------|
| Test core | `cargo test -p hintnav-core` |
| Build all | `cargo build` |
| Run macOS CLI | `cargo run -q -p hintnav-macos --bin enumerate -- --debug` |
| Sync to MacBook | `rsync -az --exclude target --exclude .git --exclude .agents <local>/ <host>:~/hintnav/` |

## External References
| Need | File |
|------|------|
| Architecture | `docs/architecture.md` |
| Roadmap | `docs/roadmap.md` |
| Development | `docs/development.md` |

## Key Conventions
- **Comments on non-obvious code are mandatory.** AX quirks, framework links, retry behavior, layer semantics — document why, not what.
- **Update docs after any change** that affects architecture, roadmap, or development workflow. `README.md` and `AGENTS.md` are special — update them only when the change is user-facing or alters agent conventions, not on every change.
- macOS backend (`crates/macos`) is `cfg(target_os = "macos")`-gated; non-macOS falls back to mock data.
- `accessibility` crate pinned to git master (crates.io 0.2.0 lacks frame accessors). Do not downgrade.
- `.cargo/config.toml` sets `git-fetch-with-cli = true` (libgit2 auth fails on this box).
- Runtime AX verification needs a GUI terminal with Accessibility permission; SSH sessions lack it.
