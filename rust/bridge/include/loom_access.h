#ifndef LOOM_ACCESS_H
#define LOOM_ACCESS_H
#include "loom_scroll.h"
typedef struct { LoomControlRect bounds; double shown; uint32_t slide; } LoomSpokenSurface;
LoomBridgeAnswer loom_access_tree(uint64_t id, bool sensitive, LoomSpokenSurface surface, double x, double y, uint64_t focus, const uint32_t *recited, size_t count, const uint8_t *shown, size_t length);
#endif
