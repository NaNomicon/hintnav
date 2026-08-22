//! hintnav enumeration CLI.
//!
//! Demonstrates the element → hint pipeline. On macOS this enumerates real
//! on-screen elements via AXUIElement; elsewhere it falls back to mock data.

use hintnav_core::{assign_hints, dedup_nested_frames, sort_by_position};

fn main() {
    let debug = std::env::args().any(|a| a == "--debug");
    let activate_id = std::env::args().position(|a| a == "--activate").map(|i| {
        match std::env::args().nth(i + 1) {
            Some(v) => v,
            None => {
                eprintln!("--activate requires an element id");
                std::process::exit(2);
            }
        }
    });

    #[cfg(target_os = "macos")]
    if debug {
        let trusted = unsafe { accessibility_sys::AXIsProcessTrusted() };
        println!("accessibility trusted: {trusted}");
    }

    // Capture the frontmost pid once and pass it to both enumerate and
    // activate so they target the same app. Re-resolving frontmost in each
    // call can drift if focus changes between them (e.g. the terminal stealing
    // focus while the user reads the hint list).
    let pid = hintnav_macos::frontmost_pid();
    let mut elements = hintnav_macos::enumerate_elements(pid, debug);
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
        let target = elements.iter().find(|e| e.id == id);
        match target {
            Some(e) => match hintnav_macos::activate(pid, &e.id, e.frame, debug) {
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
