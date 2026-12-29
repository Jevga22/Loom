#ifndef LOOM_SCREEN_FRAMES_H
#define LOOM_SCREEN_FRAMES_H
#include "loom_bridge.h"

double loom_frames_interval(double limit);
double loom_frames_ticks(double interval, double rate);
double loom_frames_rate(const double *_Nullable intervals, size_t count, double top);
double loom_frames_model_time(double host, double frame);
bool loom_frames_due(double last, double interval, double now, bool elapsed);
double loom_frames_duration(double last, double interval, double now, double vsync, double period, bool elapsed);

typedef struct {
    intptr_t rate;
    double refresh, period, beat, target, stepped;
} LoomWindowTiming;

double loom_window_patience(void);
LoomWindowTiming loom_window_timing(void);
LoomWindowTiming loom_window_refresh(LoomWindowTiming clock, double period);
LoomWindowTiming loom_window_step(LoomWindowTiming clock, double time, bool fallback);
double loom_window_target(LoomWindowTiming clock, double now);
double loom_window_gap(LoomWindowTiming clock, float minimum, float maximum, float preferred);
double loom_window_delay(LoomWindowTiming clock, double last, double gap, double now);
bool loom_window_fallback(LoomWindowTiming clock, double now, double shortest);

#endif
