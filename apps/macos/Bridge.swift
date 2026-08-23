// Swift wrapper over the Rust FFI bridge (crates/macos/src/ffi.rs), via the
// C declarations in HintnavBridge.h. The header is imported with
// `-import-objc-header` (a bare swiftc amalagamation imports nothing by
// default) — that's what makes hintnav_enumerate_hints / HintnavHintVec
// visible here.
//
// Ownership: Rust allocates, Rust frees. Read the vec, then hand it back to
// hintnav_hint_vec_free. Never free the pointers yourself.

import Foundation

// Ergonomic result type, distinct from the imported C `Hint` — the C struct's
// id/hint are CStrings that must be copied out.
struct EnumeratedHint {
    let id: String
    let frame: (Double, Double, Double, Double)
    let hint: String
}

// Returns nil when there are more elements than the hint alphabet can cover
// (the caller should refine the view and retry); [] when nothing actionable.
func enumerateHints(pid: Int32, singleLetterCount: Int, debug: Bool) -> [EnumeratedHint]? {
    let vec = hintnav_enumerate_hints(pid, singleLetterCount, debug)
    defer { hintnav_hint_vec_free(vec) }

    // Overflow sentinel: Rust writes `usize::MAX` (all bits 1) when there are
    // too many elements. Swift imports C `size_t` as a signed `Int`, so that
    // bit pattern reads as -1 — NOT Int.max (2^63-1). So the check is < 0.
    if vec.len < 0 { return nil }
    guard vec.len > 0, let base = vec.ptr else { return [] }

    // Walk the C array by pointer indexing rather than an inferred
    // UnsafeMutableBufferPointer — the generic Element can't be inferred from
    // the imported pointer type in a one-liner.
    var result: [EnumeratedHint] = []
    result.reserveCapacity(Int(vec.len))
    for i in 0..<Int(vec.len) {
        let raw = base[i]
        result.append(
            EnumeratedHint(
                id: raw.id.map { String(cString: $0) } ?? "",
                frame: raw.frame,
                hint: raw.hint.map { String(cString: $0) } ?? ""
            )
        )
    }
    return result
}

// Result of hintnav_activate, mirrored from the ACTIVATE_* ints in
// HintnavBridge.h. Keep the raw value so a future caller can switch on it.
enum ActivateResult {
    case ok
    case notFound
    case actionUnsupported
    case failed

    init(rawValue: Int32) {
        switch rawValue {
        case 0: self = .ok
        case 1: self = .notFound
        case 2: self = .actionUnsupported
        default: self = .failed
        }
    }
}

// Frontmost app pid. Capture once at enumerate time and pass the SAME pid to
// both enumerate and activate so both target the app the user looked at —
// each would otherwise re-resolve "frontmost" independently and could drift
// on a Cmd+Tab between them.
func frontmostPid() -> Int32 {
    hintnav_frontmost_pid()
}

// Activates a hinted element via the Rust FFI. pid: -1 = frontmost app.
// frame is the (x, y, w, h) the hint carried; Swift passes it as a pointer to
// the 4-element array the C ABI expects. Main thread only (AX contract).
func activateHint(pid: Int32, id: String, frame: (Double, Double, Double, Double)) -> ActivateResult {
    var values = [frame.0, frame.1, frame.2, frame.3]
    let status = hintnav_activate(pid, id, &values, false)
    return ActivateResult(rawValue: status)
}
