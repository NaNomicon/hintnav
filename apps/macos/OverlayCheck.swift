// Standalone self-check for the AX→AppKit coordinate conversion.
//
// The overlay window lifecycle isn't testable headless, but `convert(_:primaryHeight:screenOrigin:)`
// is pure and static — so it gets one runnable check. Compiled with the app's own
// OverlayView.swift so there is no twin copy:
//
//     swiftc OverlayView.swift OverlayCheck.swift -framework AppKit -o overlay-check && ./overlay-check
//
// Exits non-zero if any case fails. Run on macOS (AppKit import).

import AppKit

@main
struct OverlayCheck {
    static func main() {
        let primary = CGSize(width: 1440, height: 900)

        // Primary screen: origin (0,0), so the flip is pure against primary height.
        let p0 = OverlayView.convert(
            CGRect(x: 100, y: 50, width: 40, height: 20),
            primaryHeight: primary.height,
            screenOrigin: CGPoint(x: 0, y: 0)
        )
        assert(p0.origin.x == 100, "primary x stays global (100)")
        assert(p0.origin.y == primary.height - (50 + 20), "primary y flips bottom-left (830)")

        // Secondary to the right: AX x is global, view-local subtracts screen origin.x.
        let right = OverlayView.convert(
            CGRect(x: 1440 + 80, y: 200, width: 20, height: 20),
            primaryHeight: primary.height,
            screenOrigin: CGPoint(x: 1440, y: 0)
        )
        assert(right.origin.x == 80, "right-screen x is local (80)")
        assert(right.origin.y == primary.height - (200 + 20), "right-screen y uses primary flip")

        // Secondary below: AppKit origin.y negative, AX y large; y must land in-screen.
        let below = OverlayView.convert(
            CGRect(x: 300, y: primary.height + 100, width: 50, height: 50),
            primaryHeight: primary.height,
            screenOrigin: CGPoint(x: 0, y: -600)
        )
        assert(below.origin.x == 300, "below-screen x local (300)")
        assert(below.origin.y == primary.height - (primary.height + 100 + 50) - (-600), "below y shifts +600")

        // Secondary above: AppKit origin.y positive, AX y negative; must land in-screen.
        let above = OverlayView.convert(
            CGRect(x: 200, y: -150, width: 30, height: 30),
            primaryHeight: primary.height,
            screenOrigin: CGPoint(x: 0, y: primary.height)
        )
        assert(above.origin.x == 200, "above x local (200)")
        assert(above.origin.y == primary.height - (-150 + 30) - primary.height, "above y = 120")

        print("overlay-check: convert() OK")
    }
}
