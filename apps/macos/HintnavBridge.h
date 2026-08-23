#ifndef HINTNAV_BRIDGE_H
#define HINTNAV_BRIDGE_H

#include <stdbool.h>
#include <stddef.h>

// C ABI mirror of the Rust FFI bridge (crates/macos/src/ffi.rs).
//
// Ownership: Rust allocates, Rust frees. Never free `id`/`hint`/`ptr`
// yourself — hand the whole HintnavHintVec back to hintnav_hint_vec_free.

typedef struct {
    const char *id;
    double frame[4]; // (x, y, w, h)
    const char *hint;
} HintnavHint;

typedef struct {
    HintnavHint *ptr;
    size_t len;
    size_t cap;
} HintnavHintVec;

// pid: -1 = frontmost app, else the app's pid.
//
// Return distinguishes two empty cases:
//   len == 0        → no elements found (ptr dangling, non-null)
//   len == SIZE_MAX → more elements than the hint alphabet can cover (ptr null)
HintnavHintVec hintnav_enumerate_hints(int pid, size_t single_letter_count, bool debug);

// Frees a vec returned by hintnav_enumerate_hints. Null-safe.
void hintnav_hint_vec_free(HintnavHintVec v);

// The frontmost app's pid, or -1 if none. Capture at enumerate time and pass
// the SAME value to both hintnav_enumerate_hints and hintnav_activate so both
// target the app the user looked at (each would otherwise re-resolve
// "frontmost" independently and could drift on a Cmd+Tab between them).
int hintnav_frontmost_pid(void);

// Activates a hinted element by id + frame (re-walk, match by id/frame-center,
// then perform its press-like action). pid: -1 = frontmost app, else the pid.
// frame points at a 4-element double array (x, y, w, h) — the frame the hint
// carried. id/frame must stay valid for the call (no copy is taken of id
// beyond the duration). Null id/frame are tolerated → ACTIVATE_NOT_FOUND.
//
// Status (see ACTIVATE_* constants): 0 = activated, 1 = not found,
// 2 = no press action, 3 = AX call failed. Main-thread only (AX is not
// thread-safe), same as hintnav_enumerate_hints.
#define ACTIVATE_OK 0
#define ACTIVATE_NOT_FOUND 1
#define ACTIVATE_ACTION_UNSUPPORTED 2
#define ACTIVATE_FAILED 3
int hintnav_activate(int pid, const char *id, const double *frame, bool debug);

#endif // HINTNAV_BRIDGE_H
