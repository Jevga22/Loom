#ifndef LOOM_SURFACE_MENU_H
#define LOOM_SURFACE_MENU_H
#include "loom_bridge.h"

typedef struct {
    double x, y;
} LoomMenuMotionPoint;
typedef struct {
    double width, height;
} LoomMenuMotionSize;
typedef struct {
    LoomMenuMotionPoint origin;
    LoomMenuMotionSize size;
} LoomMenuMotionRect;
typedef struct {
    LoomMenuMotionPoint center;
    LoomMenuMotionSize size;
    double radius, scale;
} LoomMenuMotionShape;
typedef struct {
    double progress;
    LoomMenuMotionShape shape, source;
    double kick, sourceKick, outlineBlur, lensScale, lensBlur, lensDepth, presence, retention, elevation;
} LoomMenuMotionMorphFrame;
typedef struct {
    LoomMenuMotionMorphFrame morph;
    LoomMenuMotionSize stretch;
    LoomMenuMotionRect highlight;
    double highlightOpacity;
    LoomMenuMotionPoint touchGlowCenter;
    double touchGlowSize, touchGlowOpacity, pressGlow, haloScale, menuOpacity, sourceOpacity, menuContentOpacity, sourceContentOpacity, menuContentBlur, sourceContentBlur, captionOpacity;
    bool showsMenu, showsSource;
} LoomMenuMotionMenuFrame;
typedef struct {
    LoomBridgeAnswer object;
    double lensBlurRadius;
} LoomMenuMotionInitial;
typedef struct {
    double time;
    bool presented, atRest;
} LoomMenuMotionStatus;

LoomMenuMotionInitial loom_surface_menu(LoomMenuMotionRect source, LoomMenuMotionRect destination, double radius, intptr_t count, bool reduced, double height, LoomMenuMotionSize inset);
LoomBridgeAnswer loom_surface_menu_copy(uint64_t id);
LoomMenuMotionStatus loom_surface_menu_step(uint64_t id, bool presented, double delta);
LoomMenuMotionMenuFrame loom_surface_menu_frame(uint64_t id);

#endif
