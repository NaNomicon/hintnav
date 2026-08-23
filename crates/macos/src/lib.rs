//! macOS backend for hintnav.
//!
//! Enumerates on-screen elements via the macOS Accessibility (AXUIElement)
//! API and returns them as [`hintnav_core::Element`]s for hint assignment.
//!
//! The real AXUIElement walker is macOS-only. On other platforms this falls
//! back to mock data so the pipeline stays exercisable anywhere.

use hintnav_core::{assign_hints, dedup_nested_frames, sort_by_position, Element};

/// C ABI bridge for the Swift/AppKit shell. Not cfg-gated so it compiles and
/// tests on Linux via the mock path.
pub mod ffi;

/// Error from [`activate`].
#[derive(Debug)]
pub enum ActivateError {
    /// No element matched the id+frame.
    NotFound,
    /// The element exposes no press-like action (AXPress/AXConfirm/AXOpen/
    /// AXPick/AXIncrement/AXDecrement/AXRaise).
    ActionUnsupported,
    /// The AX call failed (e.g. stale element, messaging timeout).
    Failed(String),
}

impl std::fmt::Display for ActivateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActivateError::NotFound => write!(f, "no element matched id+frame"),
            ActivateError::ActionUnsupported => write!(f, "element has no press-like action"),
            ActivateError::Failed(e) => write!(f, "activation failed: {e}"),
        }
    }
}

impl std::error::Error for ActivateError {}
/// Frontmost app pid, if any. macOS only; returns `None` elsewhere.
///
/// Lets a caller capture the pid once and pass it to both [`enumerate_elements`]
/// and [`activate`] so both target the same app, instead of each re-resolving
/// the frontmost app (which can drift if focus changes between calls).
pub fn frontmost_pid() -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        ax::frontmost_pid(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Activate a hinted element by id+frame.
///
/// On macOS this re-walks the accessibility tree of `pid`, matches the element
/// by id (nearest frame center on collision), and performs its press-like
/// action. On other platforms it returns [`ActivateError::NotFound`] (no real
/// AX session).
pub fn activate(pid: Option<i32>, id: &str, frame: (f64, f64, f64, f64), debug: bool) -> Result<(), ActivateError> {
    #[cfg(target_os = "macos")]
    {
        ax::activate(pid, id, frame, debug)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, id, frame, debug);
        Err(ActivateError::NotFound)
    }
}

/// Enumerate on-screen elements.
///
/// On macOS this walks the accessibility tree of `pid` (or the frontmost app
/// when `pid` is `None`). On other platforms it returns mock data. `debug`
/// prints walker diagnostics to stderr (macOS only). Elements are returned in
/// AX tree order; callers sort for presentation (see `sort_by_position` in the
/// core crate).
pub fn enumerate_elements(pid: Option<i32>, debug: bool) -> Vec<Element> {
    #[cfg(target_os = "macos")]
    {
        ax::enumerate(pid, debug)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, debug);
        mock_elements()
    }
}

/// Enumerate → dedup → sort → assign hints. Returns `None` if more elements
/// than the hint alphabet can cover (26 single letters + 26² chains = 702).
///
/// Single source of truth for the pipeline: the CLI and the FFI bridge both
/// call this, so hint assignment can't drift between them.
pub fn enumerate_hints(
    pid: Option<i32>,
    single_letter_count: usize,
    debug: bool,
) -> Option<Vec<(Element, String)>> {
    let mut elements = enumerate_elements(pid, debug);
    dedup_nested_frames(&mut elements);
    sort_by_position(&mut elements);
    let hints = assign_hints(&elements, single_letter_count)?;
    Some(elements.into_iter().zip(hints).collect())
}

#[cfg(not(target_os = "macos"))]
fn mock_elements() -> Vec<Element> {
    eprintln!("[mock] macOS backend unavailable on this platform; returning mock data");
    vec![
        Element {
            id: "menu-bar".into(),
            frame: (0.0, 0.0, 1440.0, 24.0),
        },
        Element {
            id: "address-bar".into(),
            frame: (0.0, 24.0, 1440.0, 40.0),
        },
        Element {
            id: "tab-1".into(),
            frame: (0.0, 64.0, 200.0, 30.0),
        },
        Element {
            id: "tab-2".into(),
            frame: (200.0, 64.0, 200.0, 30.0),
        },
        Element {
            id: "content".into(),
            frame: (0.0, 94.0, 1440.0, 800.0),
        },
    ]
}

/// Real AXUIElement walker. macOS only.
#[cfg(target_os = "macos")]
mod ax {
    use crate::ActivateError;
    use accessibility::{AXAttribute, AXUIElement, AXUIElementAttributes, Error};
    use accessibility_sys::kAXErrorCannotComplete;
    use core_foundation::{
        base::{CFType, TCFType},
        boolean::CFBoolean,
        number::CFNumber,
        string::CFString,
    };
    use core_graphics::window::{
        create_description_from_array, create_window_list, kCGWindowLayer, kCGWindowOwnerPID,
        kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
    };
    use hintnav_core::Element;

    const MAX_DEPTH: usize = 25;
    const MAX_ELEMENTS: usize = 2000;
    const TIMEOUT_SECS: f32 = 2.0;
    // Chromium builds its AX tree asynchronously after AXManualAccessibility
    // is set; walking immediately returns an empty/partial tree.
    const CHROMIUM_SETTLE_MS: u64 = 300;
    // Press-like AX actions. Shared by `activate` (priority order) and
    // `has_press_action` (membership) — keeping them in one place means adding
    // an action can't make the two disagree. AXShowMenu is excluded (menu
    // items are already hinted via their role).
    const PRESS_ACTIONS: [&str; 6] = [
        "AXPress", "AXConfirm", "AXOpen", "AXPick", "AXIncrement", "AXDecrement",
    ];

    pub fn enumerate(pid: Option<i32>, debug: bool) -> Vec<Element> {
        let root = match pid {
            Some(pid) => AXUIElement::application(pid),
            None => focused_app(debug),
        };
        let _ = root.set_messaging_timeout(TIMEOUT_SECS);
        enable_chromium_accessibility(&root);
        std::thread::sleep(std::time::Duration::from_millis(CHROMIUM_SETTLE_MS));

        let mut out = Vec::new();
        walk(&root, 0, debug, &mut out);
        out
    }

    /// Chromium/Electron ship their web-content AX tree OFF and only build it
    /// when an assistive client asks. Without this, the first walk of Arc/VS
    /// Code/Electron returns an empty or title-bar-only tree.
    fn enable_chromium_accessibility(app: &AXUIElement) {
        let attr = AXAttribute::<CFType>::new(&CFString::new("AXManualAccessibility"));
        let _ = app.set_attribute(&attr, CFBoolean::from(true).as_CFType());
    }

    /// The system-wide root has no `AXChildren`, and reading
    /// `AXFocusedApplication` from it is flaky (`kAXErrorCannotComplete`).
    /// The robust route is the frontmost app's pid via CGWindowList, then
    /// `AXUIElement::application(pid)`.
    fn focused_app(debug: bool) -> AXUIElement {
        let system = AXUIElement::system_wide();
        match frontmost_pid(debug) {
            Some(pid) => {
                if debug {
                    eprintln!("frontmost pid: {pid}");
                }
                AXUIElement::application(pid)
            }
            None => {
                if debug {
                    eprintln!("frontmost pid: none, falling back to system-wide");
                }
                system
            }
        }
    }

    /// Frontmost app pid via CGWindowList. The description array is ordered
    /// front-to-back; the frontmost app is the first window in normal layer
    /// (0). Desktop/background windows have negative layers, menu bar has a
    /// positive layer. Exclude our own pid (the future overlay window will
    /// also be layer 0).
    pub fn frontmost_pid(debug: bool) -> Option<i32> {
        let windows = create_window_list(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            0,
        )?;
        let infos = create_description_from_array(windows)?;
        let own_pid = std::process::id() as i32;
        for info in infos.iter() {
            // kCGWindowLayer / kCGWindowOwnerPID are extern statics (unsafe).
            let (layer, pid) = unsafe {
                let layer = info
                    .find(kCGWindowLayer)
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_i32())
                    .unwrap_or(i32::MAX);
                let pid = info
                    .find(kCGWindowOwnerPID)
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_i32());
                (layer, pid)
            };
            if layer == 0 && pid != Some(own_pid) {
                if debug {
                    eprintln!("frontmost window layer/pid: ({layer}, {pid:?})");
                }
                return pid;
            }
        }
        None
    }

    fn walk(el: &AXUIElement, depth: usize, debug: bool, out: &mut Vec<Element>) {
        if depth > MAX_DEPTH || out.len() >= MAX_ELEMENTS {
            return;
        }
        // Messaging timeouts are per AX object, not inherited from the root.
        let _ = el.set_messaging_timeout(TIMEOUT_SECS);
        if debug && depth == 0 {
            eprintln!(
                "root role={:?} frame={:?}",
                el.role().map(|r| r.to_string()),
                el.frame().map(|f| (f.origin.x, f.origin.y, f.size.width, f.size.height))
            );
        }
        if let Some(e) = to_element(el) {
            out.push(e);
        }
        // At the app root, macOS puts windows in AXChildren only when the app
        // is frontmost; AXWindows returns them regardless of focus. Union both
        // so backgrounded apps still enumerate.
        let children = children_of(el, depth, debug);
        for child in children {
            walk(&child, depth + 1, debug, out);
        }
    }

    /// Collect an element's AX children. At the app root, macOS puts windows
    /// in AXChildren only when the app is frontmost; AXWindows returns them
    /// regardless of focus. Union both so backgrounded apps still enumerate.
    /// Dedup by identity (AXUIElement is a CF object; `==` is pointer
    /// equality).
    fn children_of(el: &AXUIElement, depth: usize, debug: bool) -> Vec<AXUIElement> {
        if depth == 0 {
            let mut seen: Vec<AXUIElement> = Vec::new();
            let mut all: Vec<AXUIElement> = Vec::new();
            match el.attribute(&AXAttribute::children()) {
                Ok(c) => {
                    for child in c.into_iter() {
                        let owned = child.clone();
                        if !seen.contains(&owned) {
                            seen.push(owned.clone());
                            all.push(owned);
                        }
                    }
                }
                Err(e) => {
                    if debug {
                        eprintln!("root children error: {e}");
                    }
                }
            }
            match el.attribute(&AXAttribute::windows()) {
                Ok(w) => {
                    for win in w.into_iter() {
                        let owned = win.clone();
                        if !seen.contains(&owned) {
                            seen.push(owned.clone());
                            all.push(owned);
                        }
                    }
                }
                Err(e) => {
                    if debug {
                        eprintln!("root windows error: {e}");
                    }
                }
            }
            all
        } else {
            match el.attribute(&AXAttribute::children()) {
                Ok(c) => c.into_iter().map(|x| x.clone()).collect(),
                Err(e) => {
                    if debug {
                        eprintln!("children error at depth {depth}: {e}");
                    }
                    Vec::new()
                }
            }
        }
    }

    /// Re-walk the tree and return the element whose id matches `id`, picking
    /// the one nearest `frame`'s center when ids collide (e.g. hundreds of
    /// "AXButton"). Activation re-walks rather than caching the AXUIElement
    /// from enumeration: the handle can go stale between hint assignment and
    /// activation, and re-walking by id+frame is the production pattern
    /// (pi-computer-use `refindElement`).
    fn find_matching(
        pid: Option<i32>,
        id: &str,
        frame: (f64, f64, f64, f64),
        debug: bool,
    ) -> Option<AXUIElement> {
        let root = match pid {
            Some(pid) => AXUIElement::application(pid),
            None => focused_app(debug),
        };
        let _ = root.set_messaging_timeout(TIMEOUT_SECS);
        enable_chromium_accessibility(&root);
        std::thread::sleep(std::time::Duration::from_millis(CHROMIUM_SETTLE_MS));

        let target = frame_center(frame);
        // ponytail: nearest-center disambiguation assumes the element hasn't
        // moved since enumeration. If the UI scrolled/animated, the stale
        // frame can pick a sibling with the same id. Upgrade path: cache the
        // AXUIElement handle at enumeration and fall back to this re-walk only
        // when the handle is stale (Chromium rebuilds AX trees).
        let mut best: Option<(AXUIElement, f64)> = None;
        walk_match(&root, 0, id, target, debug, &mut best);
        best.map(|(el, _)| el)
    }

    fn walk_match(
        el: &AXUIElement,
        depth: usize,
        id: &str,
        target: (f64, f64),
        debug: bool,
        best: &mut Option<(AXUIElement, f64)>,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        let _ = el.set_messaging_timeout(TIMEOUT_SECS);
        // Match only actionable elements, mirroring `to_element` during
        // enumeration. Without this, a non-actionable container sharing the
        // element's id (e.g. an AXGroup titled "Submit" wrapping the button)
        // could win the nearest-center pick and then fail the action gate.
        if is_actionable(el) && element_id(el) == id {
            if let Ok(frame) = el.frame() {
                // No degenerate-frame guard here (unlike to_element): a
                // zero-size frame's center is its origin, which loses the
                // nearest-center competition against a real target. Benign.
                let d = dist2(frame_center((frame.origin.x, frame.origin.y, frame.size.width, frame.size.height)), target);
                if best.as_ref().is_none_or(|(_, bd)| d < *bd) {
                    *best = Some((el.clone(), d));
                }
            }
        }
        for child in children_of(el, depth, debug) {
            walk_match(&child, depth + 1, id, target, debug, best);
        }
    }

    fn frame_center((x, y, w, h): (f64, f64, f64, f64)) -> (f64, f64) {
        (x + w / 2.0, y + h / 2.0)
    }

    fn dist2(a: (f64, f64), b: (f64, f64)) -> f64 {
        let dx = a.0 - b.0;
        let dy = a.1 - b.1;
        dx * dx + dy * dy
    }

    /// Activate a hinted element: re-walk, match by id+frame, then perform the
    /// element's press-like action.
    ///
    /// The action set is the shared `PRESS_ACTIONS` const (AXPress, AXConfirm,
    /// AXOpen, AXPick, AXIncrement, AXDecrement) so any element that got a hint
    /// during enumeration is activatable — keeping it in one place means a
    /// mismatch here can't hint an element that then fails with
    /// ActionUnsupported. AXRaise is window-only, tried last.
    ///
    /// Gotcha: AXUIElementPerformAction returns kAXErrorSuccess even when the
    /// element does not advertise the action (silent no-op), so we gate on
    /// action_names() first. kAXErrorCannotComplete does NOT mean failure
    /// (Apple header: apps do modal processing in action callbacks and may
    /// exceed the messaging timeout), but the action may already have run, so
    /// we only retry idempotent actions (AXRaise, AXIncrement, AXDecrement).
    /// Retrying AXPress on a submit/delete button would double-fire.
    pub fn activate(
        pid: Option<i32>,
        id: &str,
        frame: (f64, f64, f64, f64),
        debug: bool,
    ) -> Result<(), ActivateError> {
        let el = find_matching(pid, id, frame, debug).ok_or(ActivateError::NotFound)?;
        let names = el
            .action_names()
            .map_err(|e| ActivateError::Failed(e.to_string()))?;
        let has = |s: &str| names.iter().any(|n| n.to_string() == s);
        // Priority order mirrors the shared PRESS_ACTIONS; AXRaise is the
        // window-only last resort.
        let action = PRESS_ACTIONS
            .iter()
            .copied()
            .find(|a| has(a))
            .or_else(|| has("AXRaise").then_some("AXRaise"))
            .ok_or(ActivateError::ActionUnsupported)?;
        // Only these are safe to retry on CannotComplete: they are idempotent
        // (raise an already-raised window, step a slider). AXPress/Confirm/Open
        // may have already executed, so a retry could double-fire.
        let retryable = matches!(action, "AXRaise" | "AXIncrement" | "AXDecrement");
        let cf = CFString::new(action);
        match el.perform_action(&cf) {
            Ok(()) => Ok(()),
            Err(Error::Ax(code)) if code == kAXErrorCannotComplete && retryable => el
                .perform_action(&cf)
                .map_err(|e| ActivateError::Failed(e.to_string())),
            Err(e) => Err(ActivateError::Failed(e.to_string())),
        }
    }

    /// Interactive AX roles that get keyboard hints.
    /// AXScrollArea, AXWindow, AXStaticText, ...) are excluded — they have no
    /// action and would crowd out real targets. Mirrors BitFun's allowlist.
    fn is_actionable(el: &AXUIElement) -> bool {
        // Skip explicitly-disabled controls (e.g. a greyed-out button).
        if let Ok(enabled) = el.enabled() {
            if !bool::from(enabled) {
                return false;
            }
        }
        match el.role().ok().map(|r| r.to_string()).as_deref() {
            Some(role) => is_actionable_role(role),
            // Fallback: Chromium/Electron expose clickable `<div onclick>` /
            // `<img>` without ARIA roles as AXGroup/AXImage that still carry a
            // press action. Catch those by action, not role.
            // ponytail: extra AX IPC per excluded element; gate on title
            // presence if walk latency ever matters.
            None => has_press_action(el),
        }
    }

    /// Pure role-allowlist check, extracted so it is unit-testable without a
    /// macOS AX session.
    fn is_actionable_role(role: &str) -> bool {
        matches!(
            role,
            "AXButton" | "AXMenuButton" | "AXPopUpButton" | "AXCheckBox"
                | "AXRadioButton" | "AXSwitch" | "AXToggle" | "AXTextField"
                | "AXSecureTextField" | "AXSearchField" | "AXTextArea"
                | "AXComboBox" | "AXLink" | "AXTab" | "AXSlider"
                | "AXIncrementor" | "AXStepper" | "AXMenuItem"
                | "AXMenuBarItem" | "AXDisclosureTriangle" | "AXRow"
                | "AXOutlineRow"
        )
    }

    /// True if the element exposes any of the press-like AX actions. Mirrors
    /// BitFun's action set; AXShowMenu is excluded (menu items are already
    /// hinted via their role).
    // ponytail: can't unit-test without macOS GUI + AX permission.
    fn has_press_action(el: &AXUIElement) -> bool {
        match el.action_names() {
            Ok(actions) => actions.into_iter().any(|a| {
                let s = a.to_string();
                PRESS_ACTIONS.contains(&s.as_str())
            }),
            Err(_) => false,
        }
    }

    fn to_element(el: &AXUIElement) -> Option<Element> {
        let frame = el.frame().ok()?;
        // Reject non-finite or degenerate frames. AX frames are normally
        // finite, but a NaN origin would poison the reading-order sort
        // (total_cmp sorts NaN last) and a zero-size frame is not visible.
        // ponytail: validation lives here (macOS only); the mock path is
        // hardcoded-finite. Share it if a second backend lands.
        if !frame.origin.x.is_finite()
            || !frame.origin.y.is_finite()
            || !frame.size.width.is_finite()
            || !frame.size.height.is_finite()
            || frame.size.width < 1.0
            || frame.size.height < 1.0
        {
            return None;
        }
        if !is_actionable(el) {
            return None;
        }
        Some(Element {
            id: element_id(el),
            frame: (
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            ),
        })
    }

    fn element_id(el: &AXUIElement) -> String {
        // Role is a weak discriminator (hundreds of "AXButton"), so try it
        // last. identifier/title/description are far more specific.
        for v in [el.identifier(), el.title(), el.description(), el.role()]
            .into_iter()
            .flatten()
        {
            let s = v.to_string();
            if !s.is_empty() {
                return s;
            }
        }
        "unknown".to_string()
    }

    #[cfg(test)]
    mod tests {
        use super::is_actionable_role;

        #[test]
        fn known_interactive_roles_are_actionable() {
            assert!(is_actionable_role("AXButton"));
            assert!(is_actionable_role("AXTextField"));
            assert!(is_actionable_role("AXMenuItem"));
        }

        #[test]
        fn container_roles_are_not_actionable() {
            assert!(!is_actionable_role("AXGroup"));
            assert!(!is_actionable_role("AXScrollArea"));
            assert!(!is_actionable_role("AXWindow"));
            assert!(!is_actionable_role("AXStaticText"));
        }

        #[test]
        fn unknown_or_empty_roles_are_not_actionable() {
            assert!(!is_actionable_role(""));
            assert!(!is_actionable_role("AXBogus"));
        }
    }
}
