//! C ABI bridge for the Swift/AppKit shell.
//!
//! Exposes the enumerate → hint pipeline as `#[no_mangle] extern "C"` fns so
//! a Swift/AppKit shell can call it. Rust is compiled as a staticlib; the
//! shell links `libhintnav_macos.a` and calls these fns directly.
//!
//! Ownership rule: **Rust allocates, Rust frees.** The shell must never free
//! pointers returned here — it hands the whole [`FfiHintVec`] back to
//! [`hintnav_hint_vec_free`] when done.
//!
//! Threading: must be called on the main thread. AXUIElement is not
//! thread-safe; calling from a background queue can hang or return
//! `kAXErrorCannotComplete`.

use std::ffi::{c_char, CStr, CString};

use hintnav_core::Element;

use crate::{enumerate_hints, ActivateError};

/// A single hinted element, mirrored for C.
///
/// `id` and `hint` are owned CStrings (NUL-terminated) allocated by Rust and
/// freed by [`hintnav_hint_vec_free`]. `frame` is `(x, y, w, h)` — Swift
/// imports a `[f64; 4]` as a tuple.
#[repr(C)]
pub struct FfiHint {
    pub id: *const c_char,
    pub frame: [f64; 4],
    pub hint: *const c_char,
}

/// A heap-allocated array of [`FfiHint`]s, mirrored for C.
///
/// `ptr`/`len`/`cap` come from `Vec::into_raw_parts`; the shell reads `len`
/// elements and returns the whole struct to [`hintnav_hint_vec_free`].
#[repr(C)]
pub struct FfiHintVec {
    pub ptr: *mut FfiHint,
    pub len: usize,
    pub cap: usize,
}

/// Enumerate → dedup → sort → assign hints, returned as a C-visible vec.
///
/// `pid`: `-1` = None (frontmost app), else `Some(pid)`.
///
/// Return distinguishes two empty cases so the shell can react differently:
/// - `len == 0` (ptr dangling, non-null): no elements found (nothing
///   actionable on screen).
/// - `len == usize::MAX` (ptr null): more elements than the hint alphabet can
///   cover — the caller should refine the view and retry.
#[no_mangle]
pub extern "C" fn hintnav_enumerate_hints(
    pid: i32,
    single_letter_count: usize,
    debug: bool,
) -> FfiHintVec {
    match enumerate_hints(pid_to_option(pid), single_letter_count, debug) {
        Some(hinted) => {
            let vec: Vec<FfiHint> = hinted.into_iter().map(to_ffi_hint).collect();
            // Leak the Vec into raw parts; ownership passes to the caller, who
            // returns it to hintnav_hint_vec_free. into_raw_parts is stable
            // since Rust 1.93.
            let (ptr, len, cap) = vec.into_raw_parts();
            FfiHintVec { ptr, len, cap }
        }
        None => {
            eprintln!("[ffi] more elements than hint alphabet can cover; returning overflow sentinel");
            overflow_vec()
        }
    }
}

/// Free a [`FfiHintVec`] returned by [`hintnav_enumerate_hints`]. Null-safe.
///
/// # Safety
///
/// `v` must be exactly what [`hintnav_enumerate_hints`] returned (or a
/// zeroed/empty vec). Each element's `id`/`hint` CStrings are dropped, then
/// the backing array is freed. Do NOT call this twice on the same vec, and do
/// NOT free a vec you did not receive from [`hintnav_enumerate_hints`] — both
/// are UB.
#[no_mangle]
pub unsafe extern "C" fn hintnav_hint_vec_free(v: FfiHintVec) {
    if v.ptr.is_null() {
        return;
    }
    for i in 0..v.len {
        // Reclaim the owned CStrings so their buffers are freed. The struct
        // stores `*const` for C ergonomics; from_raw needs `*mut`.
        drop(CString::from_raw((*v.ptr.add(i)).id as *mut c_char));
        drop(CString::from_raw((*v.ptr.add(i)).hint as *mut c_char));
    }
    drop(Vec::from_raw_parts(v.ptr, v.len, v.cap));
}

/// The frontmost app's pid, so a caller can target the SAME app for both
/// enumerate and activate.
///
/// Enumerate and activate both accept `pid: -1` to mean "frontmost", but each
/// re-resolves it independently — a Cmd+Tab (or any focus change) between them
/// would activate in the WRONG app. Capture the pid once at enumerate time via
/// this function and pass the same value to both, so both target the app the
/// user actually looked at. See [`crate::frontmost_pid`].
#[no_mangle]
pub extern "C" fn hintnav_frontmost_pid() -> i32 {
    crate::frontmost_pid().unwrap_or(-1)
}

/// Activate a hinted element, mirroring [`crate::activate`].
///
/// `pid`: `-1` = None (frontmost app), else `Some(pid)`. `id` is a NUL-terminated
/// C string (the `id` from a previously-enumerated [`FfiHint`]); `frame` points
/// at a 4-element `double` array `(x, y, w, h)` — the same values the hint
/// carried. The re-walk matches by id+frame (nearest frame center on
/// collision), so a stale frame degrades to a sibling with the same id rather
/// than failing outright.
///
/// Threading matches [`hintnav_enumerate_hints`]: main thread only (AXUIElement
/// is not thread-safe).
///
/// Returns an [`ActivateStatus`] so the shell can log the failure cause without
/// parsing strings; scalar, no allocation (the caller owns nothing).
///
/// # Safety
///
/// `id` and `frame` must be valid pointers to (respectively) a NUL-terminated
/// string and a 4-element `double` array for the duration of the call. Null
/// pointers are handled and return [`ActivateStatus::NotFound`].
#[no_mangle]
pub unsafe extern "C" fn hintnav_activate(
    pid: i32,
    id: *const c_char,
    frame: *const f64,
    debug: bool,
) -> ActivateStatus {
    if id.is_null() || frame.is_null() {
        return ActivateStatus::NotFound;
    }
    // A NUL in the id truncates it (CStrings can't hold NULs) — same known
    // limitation as enumerate's to_ffi_hint, so an id that round-trips through
    // enumerate→activate stays consistent.
    let Ok(id) = CStr::from_ptr(id).to_str() else {
        // Non-UTF8 id: can't match anything enumerated (ids are valid UTF-8).
        return ActivateStatus::NotFound;
    };
    // Copy the 4-element frame array out, then unpack to the tuple activate takes.
    let mut frame_tuple = [0.0f64; 4];
    std::ptr::copy_nonoverlapping(frame, frame_tuple.as_mut_ptr(), 4);
    let (f, f2, f3, f4) = (frame_tuple[0], frame_tuple[1], frame_tuple[2], frame_tuple[3]);
    match crate::activate(pid_to_option(pid), id, (f, f2, f3, f4), debug) {
        Ok(()) => ActivateStatus::Ok,
        Err(ActivateError::NotFound) => ActivateStatus::NotFound,
        Err(ActivateError::ActionUnsupported) => ActivateStatus::ActionUnsupported,
        Err(ActivateError::Failed(_)) => ActivateStatus::Failed,
    }
}

/// Result of [`hintnav_activate`], mirrored for C as a plain int.
///
/// Kept as a distinct type so Swift can switch on a named case instead of
/// magic numbers; `#[repr(i32)]` makes the size exactly match the C `int` /
/// Swift `Int32` the header and shell declare (a smaller repr would leave the
/// caller's upper bytes undefined and misread the status).
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActivateStatus {
    /// Element matched and its press-like action ran.
    Ok = 0,
    /// No element matched the id+frame (stale id, or element vanished).
    NotFound = 1,
    /// The element exposes no press-like action — hinting and activation are
    /// meant to agree, so this is a bug (see activate's action-set mirror).
    ActionUnsupported = 2,
    /// The AX call failed (stale element, messaging timeout).
    Failed = 3,
}

/// Convert a `(Element, hint)` pair into an [`FfiHint`], owning the strings.
///
/// A NUL byte in `id` truncates it to the empty string (CStrings can't hold
/// NULs). Known limitation: an element whose id contains NUL gets an empty id.
fn to_ffi_hint((element, hint): (Element, String)) -> FfiHint {
    FfiHint {
        id: cstring_or_empty(element.id),
        frame: [
            element.frame.0,
            element.frame.1,
            element.frame.2,
            element.frame.3,
        ],
        hint: cstring_or_empty(hint),
    }
}

/// Build an owned CString, falling back to empty on interior NUL.
fn cstring_or_empty(s: String) -> *const c_char {
    CString::new(s).unwrap_or_default().into_raw()
}

/// `-1` → None (frontmost), anything else → `Some(pid)`.
fn pid_to_option(pid: i32) -> Option<i32> {
    if pid == -1 {
        None
    } else {
        Some(pid)
    }
}

/// The overflow sentinel: `len == usize::MAX` signals "too many elements",
/// distinct from the empty case (`len == 0`).
fn overflow_vec() -> FfiHintVec {
    FfiHintVec {
        ptr: std::ptr::null_mut(),
        len: usize::MAX,
        cap: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn pid_sentinel() {
        assert_eq!(pid_to_option(-1), None);
        assert_eq!(pid_to_option(0), Some(0));
        assert_eq!(pid_to_option(42), Some(42));
    }

    #[test]
    fn overflow_sentinel_is_distinct_from_empty() {
        let v = overflow_vec();
        assert!(v.ptr.is_null());
        assert_eq!(v.len, usize::MAX);
        assert_eq!(v.cap, 0);
    }

    #[test]
    fn nul_in_id_becomes_empty_string() {
        let ffi = to_ffi_hint((
            Element {
                id: "bad\0id".into(),
                frame: (1.0, 2.0, 3.0, 4.0),
            },
            "a".into(),
        ));
        unsafe {
            assert_eq!(CStr::from_ptr(ffi.id).to_str().unwrap(), "");
            assert_eq!(CStr::from_ptr(ffi.hint).to_str().unwrap(), "a");
            // Clean up the leaked CStrings.
            drop(CString::from_raw(ffi.id as *mut c_char));
            drop(CString::from_raw(ffi.hint as *mut c_char));
        }
    }

    #[test]
    fn round_trip_via_ffi() {
        // Mock path returns 5 elements; enumerate_hints pairs them with hints.
        let v = hintnav_enumerate_hints(0, 26, false);
        assert!(v.len > 0);
        assert!(!v.ptr.is_null());
        unsafe {
            for i in 0..v.len {
                let h = &*v.ptr.add(i);
                assert!(!h.id.is_null());
                assert!(!h.hint.is_null());
                let id = CStr::from_ptr(h.id).to_str().unwrap();
                let hint = CStr::from_ptr(h.hint).to_str().unwrap();
                assert!(!id.is_empty());
                assert!(!hint.is_empty());
            }
            // Free must not panic.
            hintnav_hint_vec_free(v);
        }
    }

    #[test]
    fn free_is_null_safe() {
        unsafe {
            hintnav_hint_vec_free(overflow_vec());
        }
    }

    #[test]
    fn empty_result_round_trips_safely() {
        // The Some(vec![]) path: into_raw_parts on an empty Vec yields a
        // dangling (non-null) ptr with len/cap 0. Free must not UB.
        let vec: Vec<FfiHint> = std::iter::empty::<(Element, String)>()
            .map(to_ffi_hint)
            .collect();
        let (ptr, len, cap) = vec.into_raw_parts();
        let v = FfiHintVec { ptr, len, cap };
        assert!(!v.ptr.is_null()); // dangling, not null
        assert_eq!(v.len, 0);
        unsafe {
            hintnav_hint_vec_free(v);
        }
    }

    #[test]
    fn activate_null_id_is_not_found() {
        // The id pointer is the only FFI input that can be null; it must not
        // deref. Status mapping is what matters here — non-macOS activate always
        // returns NotFound, so this also exercises the CStr → &str → status path.
        let frame = [0.0; 4];
        unsafe {
            assert_eq!(hintnav_activate(-1, std::ptr::null(), frame.as_ptr(), false), ActivateStatus::NotFound);
            let id = CString::new("x").unwrap();
            assert_eq!(hintnav_activate(-1, id.as_ptr(), std::ptr::null(), false), ActivateStatus::NotFound);
        }
    }

    #[test]
    fn activate_round_trips_cstring_id() {
        let id = CString::new("address-bar").unwrap();
        let frame = [0.0, 24.0, 1440.0, 40.0];
        // Frontmost pid (-1); mock/non-macOS path can't find it → NotFound,
        // but the CStr read + ActivateError mapping ran without UB.
        unsafe {
            assert_eq!(
                hintnav_activate(-1, id.as_ptr(), frame.as_ptr(), false),
                ActivateStatus::NotFound
            );
        }
    }

    #[test]
    fn frontmost_pid_returns_neg1_when_none() {
        // Non-macOS has no frontmost app → None → -1 (the "frontmost" sentinel
        // activate/enumerate already interpret). Tests the unwrap_or fallback.
        assert_eq!(hintnav_frontmost_pid(), -1);
    }

    #[test]
    fn activate_status_has_stable_abi_values() {
        // The C header + Swift switch on these raw ints; freezing them keeps
        // the shell from silently misinterpreting a status across versions.
        // `as i32` mirrors the repr(i32) ABI (C int / Swift Int32).
        assert_eq!(ActivateStatus::Ok as i32, 0);
        assert_eq!(ActivateStatus::NotFound as i32, 1);
        assert_eq!(ActivateStatus::ActionUnsupported as i32, 2);
        assert_eq!(ActivateStatus::Failed as i32, 3);
    }
}
