//! macOS backend for hintnav.
//!
//! Enumerates on-screen elements via the macOS Accessibility (AXUIElement)
//! API and returns them as [`hintnav_core::Element`]s for hint assignment.
//!
//! The real AXUIElement walker is macOS-only. On other platforms this falls
//! back to mock data so the pipeline stays exercisable anywhere.

use hintnav_core::Element;

/// Enumerate on-screen elements.
///
/// On macOS this walks the accessibility tree of the frontmost app. On other
/// platforms it returns mock data. `debug` prints walker diagnostics to
/// stderr (macOS only).
pub fn enumerate_elements(debug: bool) -> Vec<Element> {
    #[cfg(target_os = "macos")]
    {
        ax::enumerate(None, debug)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = debug;
        mock_elements()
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

    fn to_element(el: &AXUIElement) -> Option<Element> {
        let frame = el.frame().ok()?;
        if frame.size.width < 1.0 || frame.size.height < 1.0 {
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
