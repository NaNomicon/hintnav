// Reference contract for the step-2 Swift/AppKit shell.
//
// NOT yet wired into an app target — this file documents how the shell will
// call the Rust FFI bridge (crates/macos/src/ffi.rs) once the overlay window
// exists. It is not built on Linux CI.
//
// Ownership: Rust allocates, Rust frees. Read the vec, then hand it back to
// hintnav_hint_vec_free. Never free the pointers yourself.

import Foundation

// Mirrors HintnavHint / HintnavHintVec from HintnavBridge.h.
struct HintnavHint {
    let id: String
    let frame: (Double, Double, Double, Double)
    let hint: String
}

// Returns nil when there are more elements than the hint alphabet can cover
// (the caller should refine the view and retry); [] when nothing actionable.
func enumerateHints(pid: Int32, singleLetterCount: UInt, debug: Bool) -> [HintnavHint]? {
    var vec = hintnav_enumerate_hints(pid, singleLetterCount, debug)
    defer { hintnav_hint_vec_free(vec) }

    // Overflow sentinel: len == UInt.max (ptr null) → too many elements.
    if vec.len == UInt.max { return nil }
    guard vec.len > 0, let base = vec.ptr else { return [] }

    let buffer = UnsafeMutableBufferPointer(start: base, count: vec.len)
    return buffer.map { raw in
        HintnavHint(
            id: String(cString: raw.id),
            frame: (raw.frame.0, raw.frame.1, raw.frame.2, raw.frame.3),
            hint: String(cString: raw.hint)
        )
    }
}

// Example usage: enumerate the frontmost app's elements with single-letter
// hints, then free the vec via the defer above.
// let hints = enumerateHints(pid: -1, singleLetterCount: 26, debug: false)
