#ifndef LOOM_TOKEN_RENDERER_H
#define LOOM_TOKEN_RENDERER_H

#include "loom_scroll.h"

typedef struct { int64_t id; uint32_t part; } LoomChipPrior;
typedef struct { int64_t id; double width, height; } LoomChipMeasure;
typedef struct { uint32_t part; LoomControlRect frame, title, clear; } LoomChipSlot;
typedef struct { LoomControlRect input; double height; uint32_t last; bool added; } LoomChipStrip;

LoomChipStrip loom_chip_strip(const LoomChipPrior *previous, size_t before, const LoomChipMeasure *labels, size_t count,
                             uint32_t last, double width, bool mirrored, LoomChipSlot *output, size_t capacity);

#endif
