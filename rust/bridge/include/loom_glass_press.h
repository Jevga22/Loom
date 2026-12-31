#ifndef LOOM_GLASS_PRESS_H
#define LOOM_GLASS_PRESS_H

#include "loom_bridge.h"

typedef struct { double width, height; } LoomPressSize;

LoomPressSize loom_glass_segment_control(const uint8_t *_Nonnull name, size_t length, const double *_Nullable advances, size_t count);

#endif
