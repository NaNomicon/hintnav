// Borderless, transparent, click-through overlay window for hint labels.
//
// Not built on Linux CI (Swift/AppKit). Design from AppKit overlay research:
//   - `.nonactivatingPanel` so the overlay never steals key status from the
//     app below — hintnav is a keyboard-navigation utility, the target app
//     must stay key to keep typing.
//   - `.statusBar` level (25): above normal windows AND the menu bar (24),
//     below fullscreen apps. Only raise to 102 (CGWindowLevel "overlay",
//     above `.popUpMenu` 101) if we ever draw hints over menu items — Vimac
//     had to for exactly that reason; dropdowns hid a level-25 overlay.
//   - `.ignoresMouseEvents` = click-through; affects the pointer only, not
//     the keyboard.

import AppKit

final class OverlayWindow: NSPanel {
    override init(
        contentRect: NSRect,
        styleMask: NSWindow.StyleMask,
        backing: NSWindow.BackingStoreType,
        defer flag: Bool
    ) {
        super.init(contentRect: contentRect, styleMask: .nonactivatingPanel, backing: backing, defer: flag)
        isOpaque = false
        backgroundColor = .clear
        hasShadow = false
        ignoresMouseEvents = true
        level = .statusBar
        // canJoinAllSpaces: follow across Spaces. stationary: survive Mission
        // Control. ignoresCycle: excluded from Cmd+` window cycling. No
        // fullScreenAuxiliary: don't draw over fullscreen video by default.
        collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }
}
