import AppKit

/// One overlay view per screen. Draws hint labels from the FFI frames.
///
/// Coordinate mapping (the subtle part — see `convert(_:primaryHeight:screenOrigin:)`):
/// the Rust FFI hands back AX frames in *global screen coordinates, origin
/// top-left of the primary display, in points* (confirmed in crates/macos —
/// frames pass through verbatim, no transform). AppKit's screen space is
/// bottom-left origin. Keyway flips Y against the primary screen height then
/// subtracts this window's origin; we copy that — it survives multi-screen
/// where a union-window approach drops frames (Vimac's bug).
///
/// Hidden by clearing the labels, never `orderOut()`: ordering out an
/// all-spaces overlay drops its Space registration and it re-attaches to the
/// wrong Space on re-show.

final class OverlayView: NSView {
    /// A hint to draw: AX frame + label text.
    struct Hint {
        let frame: CGRect
        let text: String
    }

    var hints: [Hint] = [] {
        didSet { needsDisplay = true }
    }

    /// Primary screen height, top-left-origin → bottom-left conversion basis.
    private let primaryScreenHeight: CGFloat
    /// This view's window's screen origin, in bottom-left global points.
    private let screenOrigin: CGPoint

    init(primaryScreenHeight: CGFloat, screenOrigin: CGPoint) {
        self.primaryScreenHeight = primaryScreenHeight
        self.screenOrigin = screenOrigin
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func draw(_ dirtyRect: NSRect) {
        for hint in hints {
            let rect = Self.convert(hint.frame, primaryHeight: primaryScreenHeight, screenOrigin: screenOrigin)
            let attrs: [NSAttributedString.Key: Any] = [
                .font: NSFont.boldSystemFont(ofSize: 12),
                .foregroundColor: NSColor.black,
                .paragraphStyle: centeredParagraph(),
            ]
            let str = NSAttributedString(string: hint.text, attributes: attrs)
            let size = str.size()

            // Draw centered at the element frame's center.
            let origin = NSPoint(x: rect.midX - size.width / 2, y: rect.midY - size.height / 2)

            // Yellow chip (Vimeo-style) behind the label + black text so it's
            // visible on any background — plain white text on a light app
            // window was invisible (the original bug).
            let chipRect = CGRect(x: origin.x, y: origin.y, width: size.width, height: size.height)
                .insetBy(dx: -4, dy: -2)
            let chipPath = NSBezierPath(roundedRect: chipRect, xRadius: 4, yRadius: 4)
            NSColor.systemYellow.setFill()
            chipPath.fill()

            str.draw(at: origin)
        }
    }

    /// Pure AX→view coordinate transform. Isolated as a static fn so it is
    /// unit-testable on macOS (the window lifecycle around it is not — GUI,
    /// untestable headless).
    ///
    /// AX rect is top-left origin, primary-relative, points. AppKit view is
    /// bottom-left origin. Flip Y against the primary screen, then subtract
    /// this screen's origin.
    static func convert(_ ax: CGRect, primaryHeight: CGFloat, screenOrigin: CGPoint) -> CGRect {
        let nsGlobalY = primaryHeight - (ax.origin.y + ax.height)
        return CGRect(
            x: ax.origin.x - screenOrigin.x,
            y: nsGlobalY - screenOrigin.y,
            width: ax.width,
            height: ax.height
        )
    }

    private func centeredParagraph() -> NSParagraphStyle {
        let p = NSMutableParagraphStyle()
        p.alignment = .center
        return p
    }
}
