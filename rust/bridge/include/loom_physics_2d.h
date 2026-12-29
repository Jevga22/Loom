#ifndef LOOM_PHYSICS_2D_H
#define LOOM_PHYSICS_2D_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double ax, ay, bx, by, elevation, scale; } LoomOverlayFlight;
typedef struct { LoomControlRect frame; double duration; LoomOverlayFlight flight; } LoomOverlayPlan;
typedef struct { double x, y, scale; } LoomOverlayPose;
typedef struct { double x, y; } LoomOverlayPoint;
typedef struct { LoomOverlayPoint points[10]; } LoomOverlayPath;
LoomOverlayPath loom_overlay_path(LoomOverlayFlight flight);
LoomOverlayPose loom_overlay_pose(LoomOverlayFlight flight, double progress, bool interpolated);
LoomOverlayPlan loom_overlay_plan(const uint8_t *_Nonnull bytes, size_t count, LoomControlRect start, LoomControlRect target, bool flies, bool rtl);
LoomControlRect loom_overlay_frame(LoomOverlayPlan plan, double time);
size_t loom_overlay_limit(bool app);


typedef struct {
    size_t bodies, joints, particles, containers;
    double seconds, fps, milliseconds;
    size_t slowFrames, steps;
    double hz;
    size_t moving, fixed;
    double gameFPS, gameHz;
    size_t gameSteps;
    double cpu;
    size_t overSeconds;
    double idle;
    size_t sprites, pixels, frames;
    bool games;
} LoomPhysicsBudget;
typedef struct { uint64_t actions; bool focused, visible; } LoomPhysicsBudgetInput;

enum { LoomPhysicsLive, LoomPhysicsFocus, LoomPhysicsIdle, LoomPhysicsCPU, LoomPhysicsLimit };
typedef struct {
    size_t runs, refused;
    double seconds, cpu;
    size_t frames, steps;
    uint8_t pause;
} LoomPhysicsRunStats;
typedef struct {
    size_t bodies, moving, joints, particles;
    int64_t hz, maxSteps;
    int32_t substeps;
    double fps;
    size_t worlds, awake, steps, sprites, steering, gliding, left, games, reads, refused;
    bool running, paused, continuous;
} LoomPhysicsUsage;

bool loom_page_physics_budget(uint64_t page, bool enabled, LoomPhysicsBudget limits, LoomPhysicsBudgetInput input);
LoomPhysicsRunStats loom_page_physics_run(uint64_t page, bool game);
LoomPhysicsUsage loom_page_physics_usage(uint64_t page);

#endif
