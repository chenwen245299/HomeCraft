#pragma once
#include <stdbool.h>
#include <stdint.h>

typedef enum { GESTURE_NONE, GESTURE_SINGLE, GESTURE_DOUBLE, GESTURE_TRIPLE, GESTURE_LONG, GESTURE_SHUTDOWN } gesture_t;
typedef struct {
    bool raw_down, down, long_sent;
    unsigned clicks;
    uint64_t changed_ms, pressed_ms, released_ms, ignore_until_ms;
} button_state_t;
gesture_t button_update(button_state_t *b, bool raw_down, uint64_t now_ms);
gesture_t button_update_with_hold(button_state_t *b, bool raw_down, uint64_t now_ms, unsigned hold_ms);
typedef struct { button_state_t button; bool pause_pending, shutdown_sent; } power_button_t;
// Release after 1.2s to pause; hold 3s for shutdown, without an intermediate pause.
gesture_t power_button_update(power_button_t *b, bool raw_down, uint64_t now_ms);
// The PMU latched both PWR edges since the last read. Feed the opposite of `was_down` and then
// `was_down` again with debounce-valid times before `now_ms`, so a click shorter than the read
// interval (or a quick release and re-press) is not lost; the caller then updates with `was_down`
// at `now_ms`. Needs the previous update at or before now_ms-60; otherwise nothing is replayed.
// Returns the number of gestures written to `out` (at most 3).
unsigned power_button_replay(power_button_t *b, bool was_down, uint64_t last_ms, uint64_t now_ms, gesture_t out[3]);

typedef struct {
    bool initialized;
    float x, y, z;
    unsigned rotation, candidate;
    uint64_t candidate_since_ms, sampled_ms;
} orientation_filter_t;
bool orientation_update(orientation_filter_t *f, float x, float y, float z, uint64_t now_ms);
