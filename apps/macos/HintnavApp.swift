import AppKit
import ApplicationServices

/// hintnav macOS shell entry point.
///
/// Menu-bar-only utility (`setActivationPolicy(.accessory)`), builds one
/// borderless click-through overlay per screen, and drives the FFI bridge on
/// the main thread. The frames it draws are what the Rust core enumerated via
/// `hintnav_enumerate_hints`.

@main
final class HintnavApp {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)

        let delegate = AppDelegate()
        app.delegate = delegate
        app.run()
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var overlayWindows: [OverlayWindow] = []
    private let hotkeyManager = HotkeyManager()
    /// Whether the overlay is user-shown. Auto-refresh (app switch, screen
    /// change) only redraws while visible; a hidden overlay stays hidden.
    private var showingHints = true

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Without Accessibility permission the AX walk returns nothing — fail
        // loudly so a silent-empty overlay is never mistaken for a working one.
        if !AXIsProcessTrusted() {
            NSLog("hintnav: NOT trusted for accessibility — grant permission in System Settings > Privacy & Security > Accessibility")
        }

        // ⌥⌘K toggles the overlay. Runs on main via the Carbon callback hop.
        hotkeyManager.onToggle = { [weak self] in
            self?.toggleOverlay()
        }
        hotkeyManager.register()

        rebuildOverlays()
        refreshHints()

        // Rebuild per-screen windows when display config changes.
        NotificationCenter.default.addObserver(
            self, selector: #selector(screensChanged),
            name: NSApplication.didChangeScreenParametersNotification,
            object: nil
        )
        // Re-enumerate when the frontmost app changes (the overlay must
        // follow the user between apps — it used to snapshot only at launch).
        NotificationCenter.default.addObserver(
            self, selector: #selector(frontmostChanged),
            name: NSWorkspace.didActivateApplicationNotification,
            object: nil
        )
    }

    @objc private func screensChanged() {
        // Rebuild even when hidden: stale windows would show wrong screen
        // config on re-show. Empty windows are invisible (transparent, no hints).
        rebuildOverlays()
        if showingHints { refreshHints() }
    }

    /// Hide by clearing hints (never `orderOut()` — see OverlayView), show by
    /// re-enumerating. Hidden stays hidden: auto-refresh paths are gated on
    /// `showingHints`.
    private func toggleOverlay() {
        showingHints.toggle()
        if showingHints {
            refreshHints()
        } else {
            for window in overlayWindows {
                (window.contentView as? OverlayView)?.hints = []
            }
            NSLog("hintnav: overlay hidden")
        }
    }

    @objc private func frontmostChanged() {
        guard showingHints else { return }
        // Coalesce rapid Cmd+Tab spam: each synchronous AX walk blocks main
        // (see refreshHints ponytail note), so don't run one per switch.
        NSObject.cancelPreviousPerformRequests(withTarget: self, selector: #selector(refreshHints), object: nil)
        perform(#selector(refreshHints), with: nil, afterDelay: 0.15)
    }
    /// One overlay window per screen, frame = that screen's frame.
    private func rebuildOverlays() {
        for window in overlayWindows {
            window.close()
        }
        overlayWindows.removeAll()

        let screens = NSScreen.screens
        let primaryHeight = screens.first?.frame.height ?? 0
        for screen in screens {
            let window = OverlayWindow(
                contentRect: screen.frame,
                styleMask: .borderless,
                backing: .buffered,
                defer: false
            )
            let view = OverlayView(
                primaryScreenHeight: primaryHeight,
                screenOrigin: screen.frame.origin
            )
            window.contentView = view
            window.orderFrontRegardless()
            overlayWindows.append(window)
        }
    }

    /// Enumerate on the main thread — the FFI contract (ffi.rs) requires the
    /// AX walk on main; AXUIElement is not thread-safe. The walk is slow, but
    /// that's the trade-off the backend mandates.
    // ponytail: synchronous AX walk blocks main up to ~6s; the proper fix is an
    // async AX API with per-element timeout — a later milestone, not this PR.
    @objc private func refreshHints() {
        // Delayed refresh (frontmostChanged's perform:afterDelay) can fire
        // after the user toggled the overlay hidden — guard here (the shared
        // function all refresh paths route through), not in each caller.
        guard showingHints else { return }
        // 26 letters in the Latin alphabet → 26 + 26^2 = 702 hints max.
        let hints = enumerateHints(pid: -1, singleLetterCount: 26, debug: false)
        apply(hints)
    }

    /// Distribute hints to per-screen views. Fail-closed, split by cause:
    /// nil (overflow) keeps the prior overlay — caller may retry with a
    /// refined view. Empty ([]) clears it — keeping stale hints from the
    /// previous app over a new one is worse than blank (a nav tool must not
    /// show wrong hints). A log line distinguishes the two.
    private func apply(_ hints: [EnumeratedHint]?) {
        guard let hints else {
            // ponytail: no retry on overflow yet — stale hints persist until
            // the next app switch. Safe while activate() is unwired (no wrong
            // element can be triggered); revisit at write-side (issue #6).
            NSLog("hintnav: overflow — too many elements; keeping prior overlay")
            return
        }
        if hints.isEmpty {
            NSLog("hintnav: no actionable elements; clearing overlay")
            for window in overlayWindows {
                (window.contentView as? OverlayView)?.hints = []
            }
            return
        }
        NSLog("hintnav: drew %d hints", hints.count)
        // Draw every hint on every window and let the view clip; partition by
        // screen when hint counts grow.
        for window in overlayWindows {
            (window.contentView as? OverlayView)?.hints = hints.map { hint in
                let f = hint.frame
                return OverlayView.Hint(
                    frame: CGRect(x: f.0, y: f.1, width: f.2, height: f.3),
                    text: hint.hint
                )
            }
        }
    }
}
