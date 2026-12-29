#ifndef LOOM_PRELUDE_H
#define LOOM_PRELUDE_H
#include "loom_bridge.h"

typedef struct {
    size_t evictions;
    bool replace, retain;
} LoomPreludeRetention;
LoomPreludeRetention loom_prelude_retain(const int64_t *_Nullable costs, size_t count, intptr_t previous, int64_t cost, intptr_t maxCount, int64_t maxCost, bool evicting);

typedef struct { size_t file, header; } LoomPreludeCacheLimits;
LoomPreludeCacheLimits loom_prelude_cache_limits(void);
size_t loom_prelude_payload(size_t header, size_t body);
size_t loom_prelude_header(const uint8_t *_Nullable prefix, size_t count, intptr_t file);
size_t loom_prelude_suffix(const char *_Nonnull name, size_t count, const char *_Nonnull extension, size_t length);
#endif
