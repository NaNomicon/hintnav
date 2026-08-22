//! hintnav enumeration CLI.
//!
//! Demonstrates the element → hint pipeline. On macOS this enumerates real
//! on-screen elements via AXUIElement; elsewhere it falls back to mock data.

use hintnav_core::{assign_hints, dedup_nested_frames, sort_by_position};

fn main() {
    let debug = std::env::args().any(|a| a == "--debug");
    let activate_id = std::env::args().position(|a| a == "--activate").map(|i| {
        std::env::args()
            .nth(i + 1)
            .expect("--activate requires an element id")
    });

    #[cfg(target_os = "macos")]
    if debug {
        let trusted = unsafe { accessibility_sys::AXIsProcessTrusted() };
        println!("accessibility trusted: {trusted}");
    }

    let mut elements = hintnav_macos::enumerate_elements(debug);
    println!("elements found: {}", elements.len());

    // Drop nested containers so a button inside a container doesn't get two
    // hints on the same spot, then sort in reading order. Both are
    // presentation choices — the backend stays order-agnostic.
    dedup_nested_frames(&mut elements);
    sort_by_position(&mut elements);

    let hints =
        assign_hints(&elements, 26).expect("more elements than the hint alphabet can cover");

    for (element, hint) in elements.iter().zip(hints) {
        println!("{hint:>4}  {:?}  {}", element.frame, element.id);
    }

    if let Some(id) = activate_id {
        // The CLI walked the frontmost app but never captured its pid; pass
        // None so activate() re-resolves the frontmost app and re-walks to
        // match the element by id+frame.
        let target = elements.iter().find(|e| e.id == id);
        match target {
            Some(e) => match hintnav_macos::activate(None, &e.id, e.frame, debug) {
                Ok(()) => println!("activated: {id}"),
                Err(err) => {
                    eprintln!("activation failed: {err}");
                    std::process::exit(1);
                }
            },
            None => {
                eprintln!("no element with id: {id}");
                std::process::exit(1);
            }
        }
    }
}
