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
    private let hintKeyManager = HintKeyManager()
    /// The hints currently drawn, keyed by hint letter for activate. Cleared
    /// when the overlay hides. `currentPid` is the app the hints were enumerated
    /// from — captured once so activate targets the SAME app (passing pid: -1
    /// re-resolves "frontmost" independently and could drift on a Cmd+Tab).
    private var currentHints: [EnumeratedHint] = []
    private var currentPid: Int32 = -1
    /// Whether the overlay is user-shown. Hidden stays hidden: auto-refresh
    /// (app switch, screen change) only redraws while visible.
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

        // Hint-letter + Esc capture. onHint(nil) = Esc. Registration is driven
        // by apply() — only when there are hints to activate (an invisible,
        // empty overlay must not swallow the user's a-z keys).
        hintKeyManager.onHint = { [weak self] hint in
            self?.handleHintKey(hint)
        }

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
    /// `showingHints`. Hint-key capture is driven by `apply` (registered only
    /// while there are hints to activate), not by visibility alone.
    private func toggleOverlay() {
        showingHints.toggle()
        if showingHints {
            refreshHints()
        } else {
            hintKeyManager.unregister()
            hideHints()
            NSLog("hintnav: overlay hidden")
        }
    }

    /// A hint key matched an element, or Esc (hint == nil). Match the letter to
    /// the currently-shown hints and activate the element; Esc just dismisses.
    /// Either way the overlay hides — one key activates one element.
    // ponytail: only single-letter hints activate. With 26 hint keys, chains
    // ("aa", "ab", …) appear only when >26 elements are actionable; they match
    // nothing here and just dismiss. Add a 2-key buffer if dense UIs need them.
    private func handleHintKey(_ hint: Character?) {
        guard showingHints else { return }
        if let hint, let target = currentHints.first(where: { $0.hint == String(hint) }) {
            let f = target.frame
            let status = activateHint(pid: currentPid, id: target.id, frame: f)
            switch status {
            case .ok:
                NSLog("hintnav: activated %@ (%@)", target.id, String(hint))
            case .notFound:
                NSLog("hintnav: element %@ not found on activate", target.id)
            case .actionUnsupported:
                NSLog("hintnav: element %@ has no press action", target.id)
            case .failed:
                NSLog("hintnav: activate failed for %@", target.id)
            }
        } else if hint == nil {
            NSLog("hintnav: Esc — overlay dismissed")
        }
        showingHints = false
        hintKeyManager.unregister()
        hideHints()
    }

    /// Clear the drawn hints and the current-hint lookup.
    private func hideHints() {
        currentHints = []
        currentPid = -1
        for window in overlayWindows {
            (window.contentView as? OverlayView)?.hints = []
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
        // Capture the pid up front so activate targets the SAME app enumerate
        // did — passing -1 to both lets a Cmd+Tab between them drift to a new
        // frontmost app and activate there instead.
        currentPid = frontmostPid()
        let hints = enumerateHints(pid: currentPid, singleLetterCount: 26, debug: false)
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
            // the next app switch. Current hints stay active, so a key still
            // matches against the prior app's ids/frames; if the user switched
            // apps, pid=-1 re-walks the new frontmost app → id mismatch →
            // NotFound (no wrong activation). Add a 2-key buffer for dense UIs.
            NSLog("hintnav: overflow — too many elements; keeping prior overlay")
            return
        }
        if hints.isEmpty {
            NSLog("hintnav: no actionable elements; clearing overlay")
            currentHints = []
            currentPid = -1
            hintKeyManager.unregister()
            for window in overlayWindows {
                (window.contentView as? OverlayView)?.hints = []
            }
            return
        }
        NSLog("hintnav: drew %d hints", hints.count)
        // Keep the enumerated hints (id/frame/hint) for keypress→activate
        // lookup; the views draw only frame + text. Capture keys only while
        // there are hints to activate.
        currentHints = hints
        hintKeyManager.register()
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
