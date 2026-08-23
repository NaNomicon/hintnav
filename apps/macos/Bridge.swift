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
