#ifndef LOOM_CLOCK_H
#define LOOM_CLOCK_H

#include "loom_bridge.h"
#include "loom_frame_clock.h"

typedef struct {
    double duration, delay, a, b, c, d;
    uint32_t kind;
} LoomParsedCurve;

typedef struct { size_t colors, pictures; bool is_shape, is_gradient, is_contents, mixes_color; } LoomLayerSurface;
LoomBridgeAnswer loom_layer_tracks(const uint8_t *_Nonnull record, size_t count, LoomLayerSurface surface, uint8_t *_Nonnull out, size_t capacity);
LoomBridgeAnswer loom_host_keyframes(const uint8_t *_Nonnull input, size_t count, uint8_t *_Nonnull out, size_t capacity);
LoomParsedCurve loom_curve_name(const char *_Nonnull name, size_t length, bool timing);
LoomParsedCurve loom_curve_value(const uint8_t *_Nonnull data, size_t length);
LoomParsedCurve loom_curve_continue(LoomParsedCurve curve, double distance, double remaining, double next);

/* All threads share one table of timelines: any thread may make, step and free one. Calls on the same timeline are made one at a time. */
uint64_t loom_clock_timeline_new(void);
bool loom_clock_timeline_free(uint64_t handle);
/* input and output are arrays of 64-bit words, count and length are in bytes */
uint32_t loom_clock_timeline_step(uint64_t handle, const uint64_t *_Nonnull input, size_t count, uint64_t *_Nonnull inout_words, size_t length);

#endif
