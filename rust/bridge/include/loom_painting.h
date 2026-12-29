#ifndef LOOM_PAINTING_H
#define LOOM_PAINTING_H
#include "loom_scroll.h"

typedef struct {
    double duration, delay, a, b, c, d;
    uint32_t kind;
} LoomTransitionTiming;
typedef struct {
    size_t name;
    double scale, duration, x, y, blur, blurDuration;
    uint32_t curve;
    bool hasScale, hasDuration, hasOffset, hasBlur, hasBlurDuration, sinks, lifts, immediate;
} LoomTransitionSide;
typedef struct { double opacity, scale, x, y, own, radius; } LoomTransitionPose;
LoomTransitionSide loom_transition_side(const char *_Nonnull text, size_t count);
LoomBridgeAnswer loom_transition_start(uint64_t previous, uint8_t operation, const char *_Nonnull text, size_t count,
                                      LoomControlRect frame, double width, bool mirrored, LoomTransitionTiming timing,
                                      double animation, double update, double limit, double time);
bool loom_transition_active(uint64_t handle, double time);
LoomTransitionPose loom_transition_pose(uint64_t handle, double time);
#endif
