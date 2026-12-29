#ifndef LOOM_FIRE_H
#define LOOM_FIRE_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { double side; LoomVectorPoint origin; double radius; } LoomFireGeometry;
typedef struct { double start; bool paused; double total; } LoomFireCountdown;
typedef struct { bool half, timeout; } LoomFireEvents;
typedef struct { double deadline, timeout; bool paused; LoomFireCountdown countdown; LoomFireEvents sent; bool started; } LoomFireClock;
typedef struct { LoomFireClock clock; bool changed; } LoomFireChange;
typedef struct { LoomFireClock clock; LoomFireEvents sent; } LoomFireDelivery;
typedef struct { double remaining, due; bool timed, counting; } LoomFireReading;
typedef struct { double r, g, b, a; uint64_t present; } LoomFireStop;
typedef struct { size_t index; LoomFireStop color; } LoomFireColor;
typedef struct { double x, y, opacity; } LoomFireSpark;

LoomFireGeometry loom_fire_geometry(double width, double height, double line);
LoomVectorPoint loom_fire_head(LoomFireGeometry geometry, double angle);
double loom_fire_share(double remaining, double timeout);
double loom_fire_angle(double share);
double loom_fire_longitude(double angle);
double loom_fire_diameter(double line);
LoomFireCountdown loom_fire_pause(LoomFireCountdown clock, bool paused, double now, bool reset);
double loom_fire_remaining(LoomFireCountdown clock, double deadline, double timeout, double now);
double loom_fire_delay(double remaining, double timeout, double radius, double scale, double wall, size_t colors, double step);
double loom_fire_due(double now, double deadline, double timeout, double remaining, bool enabled, bool half, bool expired, bool paused);
LoomFireEvents loom_fire_events(double now, double deadline, double timeout, double remaining, bool enabled, bool half, bool expired, bool paused);
LoomFireChange loom_fire_set(LoomFireClock clock, double deadline, double timeout, bool paused, bool restart, double now);
LoomFireReading loom_fire_read(LoomFireClock clock, double now, bool enabled);
LoomFireDelivery loom_fire_send(LoomFireClock clock, double now, bool enabled);
LoomVectorPoint loom_fire_steps(const LoomFireStop *_Nonnull stops, size_t count);
double loom_fire_progress(double deadline, double timeout, double wall);
LoomFireColor loom_fire_color(const LoomFireStop *_Nonnull stops, size_t count, double progress);
size_t loom_fire_sparks(LoomFireGeometry geometry, double timeout, double remaining, LoomFireSpark *_Nonnull sparks, size_t capacity);

typedef struct { double x, y, vx, vy, birth, lifetime, time, alpha; } LoomFireEmber;
typedef struct { size_t kept, births; double remainder; } LoomFireStep;
LoomFireStep loom_fire_step(LoomFireEmber *_Nonnull embers, size_t count, double time, double previous, double remainder);
LoomFireEmber loom_fire_ember(double time, double x, double y, double angle, uint32_t turn, uint32_t speed, uint32_t life);
double loom_fire_opacity(LoomFireEmber spark, double time);
#endif
