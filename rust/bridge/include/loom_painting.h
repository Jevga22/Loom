#ifndef LOOM_PAINTING_H
#define LOOM_PAINTING_H
#include "loom_scroll.h"
#include "loom_sampling.h"
#include "loom_fire.h"
#include "loom_gradient.h"
#include "loom_wallpaper.h"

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

typedef struct { double a, b, c, d, tx, ty; uint8_t kind; } LoomInkTransform;
typedef struct { double value; bool present; } LoomInkNumber;
typedef struct { double radius, opacity, x, y; bool theme, follows, valid; } LoomInkShadowInfo;
typedef struct { LoomControlRect pixels, area; double away, x, y, blur; bool valid; } LoomInkRaster;
typedef struct { uint64_t kind; double x, y, ax, ay, bx, by; } LoomInkPathStep;
size_t loom_ink_selection(const LoomControlRect *_Nonnull rects, size_t count, double radius, LoomInkPathStep *_Nonnull output, size_t capacity);
LoomInkTransform loom_ink_turn(LoomControlRect frame, double ax, double ay, double degrees, double scale, double sx, double sy, bool mirrored);
LoomInkShadowInfo loom_ink_shadow(double plain, bool clipped, bool themed, bool path, bool content, LoomInkNumber radius, LoomInkNumber opacity, LoomInkNumber x, LoomInkNumber y);
LoomControlRect loom_ink_extent(LoomInkShadowInfo shadow, LoomControlRect frame);
LoomInkRaster loom_ink_raster(LoomInkShadowInfo shadow, LoomControlRect frame, double scale, size_t side, size_t limit);
double loom_ink_scale(double a, double b, double c, double d, bool raster);
LoomControlRect loom_ink_picture(LoomControlRect bounds, double width, double height, const char *_Nonnull mode, size_t count, double scale);

typedef struct { LoomControlRect frame; size_t level; } LoomFlatLevelEntry;
bool loom_flat_kind(uint8_t kind, bool movable);
bool loom_flat_box_kind(uint8_t kind);
bool loom_flat_group(uint8_t kind, bool children, double opacity, bool clip, bool background, double border);
bool loom_flat_overlaps(LoomControlRect a, LoomControlRect b);
size_t loom_flat_level(const LoomFlatLevelEntry *_Nullable layers, size_t count, LoomControlRect frame);

#endif
