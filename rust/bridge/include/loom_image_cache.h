#ifndef LOOM_IMAGE_CACHE_H
#define LOOM_IMAGE_CACHE_H
#include "loom_bridge.h"

typedef struct {
    intptr_t countLimit, byteLimit, volatileByteLimit;
    double idleTimeout, closedScopeGrace, volatileAfter, sweepInterval;
} LoomImageStoragePolicy;
#ifdef __clang__
#define LOOM_CACHE_NAME(name) __attribute__((swift_name(name)))
#else
#define LOOM_CACHE_NAME(name)
#endif

intptr_t loom_image_volatile_limit(intptr_t bytes);
bool loom_image_over_limit(LoomImageStoragePolicy policy, intptr_t count, intptr_t cost, intptr_t parked)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.isOverLimit(self:residentCount:residentCost:volatileCost:)");
bool loom_image_evictable(LoomImageStoragePolicy policy, bool resident, intptr_t count, intptr_t cost, intptr_t parked)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.isEvictable(self:resident:residentCount:residentCost:volatileCost:)");
bool loom_image_evicts(bool orphaned, double used, bool otherOrphaned, double otherUsed)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.evicts(orphaned:lastUsed:before:_:)");
bool loom_image_expired(LoomImageStoragePolicy policy, double used, bool orphaned, double closed, double now);
bool loom_image_can_park(LoomImageStoragePolicy policy, bool sample, bool rejected)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.mayPark(self:hasSampleBuffer:rejected:)");
bool loom_image_idle(LoomImageStoragePolicy policy, double used, double now)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.isIdleEnoughToPark(self:lastUsed:now:)");
double loom_image_due(LoomImageStoragePolicy policy, double earliest, double used, bool orphaned, double closed, bool purged, bool parks, double now);
double loom_image_delay(LoomImageStoragePolicy policy, double due)
    LOOM_CACHE_NAME("LoomImageStoragePolicy.sweepDelay(self:_:)");
bool loom_image_keeps_timer(bool scheduled, double time, double target);
uint8_t loom_image_scope_exit(LoomImageStoragePolicy policy, intptr_t remaining);
size_t loom_image_regions(intptr_t *_Nullable lengths, size_t count, intptr_t limit);
#undef LOOM_CACHE_NAME
#endif
