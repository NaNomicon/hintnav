//! hintnav enumeration CLI.
//!
//! Demonstrates the element → hint pipeline. On macOS this enumerates real
//! on-screen elements via AXUIElement; elsewhere it falls back to mock data.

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
    let hinted = hintnav_macos::enumerate_hints(pid, 26, debug)
        .expect("more elements than the hint alphabet can cover");
    // Count is post-dedup (enumerate_hints drops nested containers before
    // sorting/assigning), so it can be lower than the raw AX element count.
    println!("elements found: {}", hinted.len());

    for (element, hint) in &hinted {
        println!("{hint:>4}  {:?}  {}", element.frame, element.id);
    }

    if let Some(id) = activate_id {
        let target = hinted.iter().find(|(e, _)| e.id == id);
        match target {
            Some((e, _)) => match hintnav_macos::activate(pid, &e.id, e.frame, debug) {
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
