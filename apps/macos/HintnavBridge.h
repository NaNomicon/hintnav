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
// Return distinguishes two empty cases (both ptr null):
//   len == 0        → no elements found (nothing actionable on screen)
//   len == SIZE_MAX → more elements than the hint alphabet can cover
HintnavHintVec hintnav_enumerate_hints(int pid, size_t single_letter_count, bool debug);

// Frees a vec returned by hintnav_enumerate_hints. Null-safe.
void hintnav_hint_vec_free(HintnavHintVec v);

#endif // HINTNAV_BRIDGE_H
