//! hintnav enumeration CLI.
//!
//! Demonstrates the element → hint pipeline. On macOS this enumerates real
//! on-screen elements via AXUIElement; elsewhere it falls back to mock data.

use hintnav_core::assign_hints;

fn main() {
    let debug = std::env::args().any(|a| a == "--debug");

    #[cfg(target_os = "macos")]
    if debug {
        let trusted = unsafe { accessibility_sys::AXIsProcessTrusted() };
        println!("accessibility trusted: {trusted}");
    }

    let elements = hintnav_macos::enumerate_elements(debug);
    println!("elements found: {}", elements.len());

    let hints =
        assign_hints(&elements, 26).expect("more elements than the hint alphabet can cover");

    for (element, hint) in elements.iter().zip(hints) {
        println!("{hint:>4}  {:?}  {}", element.frame, element.id);
    }
}
