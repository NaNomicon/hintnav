//! macOS backend for hintnav.
//!
//! Enumerates on-screen elements via the macOS Accessibility (AXUIElement)
//! API and returns them as [`hintnav_core::Element`]s for hint assignment.
//!
//! The real AXUIElement walker is macOS-only. On other platforms this falls
//! back to mock data so the pipeline stays exercisable anywhere.

use hintnav_core::{sort_by_position, Element};

/// Enumerate on-screen elements.
///
/// On macOS this walks the accessibility tree of the frontmost app. On other
/// platforms it returns mock data. `debug` prints walker diagnostics to
/// stderr (macOS only). Elements are sorted in reading order (top-to-bottom,
/// left-to-right) so hints are stable and intuitive.
pub fn enumerate_elements(debug: bool) -> Vec<Element> {
    #[cfg(target_os = "macos")]
    {
        let mut elements = ax::enumerate(None, debug);
        sort_by_position(&mut elements);
        elements
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = debug;
        let mut elements = mock_elements();
        sort_by_position(&mut elements);
        elements
    }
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
    use accessibility::{AXAttribute, AXUIElement, AXUIElementAttributes};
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
    fn frontmost_pid(debug: bool) -> Option<i32> {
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
        let children = if depth == 0 {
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
        };
        for child in children {
            walk(&child, depth + 1, debug, out);
        }
    }

    /// Interactive AX roles that get keyboard hints. Containers (AXGroup,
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
        const PRESS_ACTIONS: [&str; 6] = [
            "AXPress", "AXConfirm", "AXOpen", "AXPick", "AXIncrement", "AXDecrement",
        ];
        match el.action_names() {
            Ok(actions) => actions.into_iter().any(|a| {
                let s = a.to_string();
                PRESS_ACTIONS.contains(&s.as_str())
            }),
            Err(_) => false,
        }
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

    fn to_element(el: &AXUIElement) -> Option<Element> {
        let frame = el.frame().ok()?;
        // Reject non-finite or degenerate frames. AX frames are normally
        // finite, but a NaN origin would poison the reading-order sort
        // (total_cmp sorts NaN last) and a zero-size frame is not visible.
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
        for attr in [el.identifier(), el.title(), el.description(), el.role()] {
            if let Ok(v) = attr {
                let s = v.to_string();
                if !s.is_empty() {
                    return s;
                }
            }
        }
        "unknown".to_string()
    }
}
