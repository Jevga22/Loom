#ifndef LOOM_INSPECTION_H
#define LOOM_INSPECTION_H
#include "loom_bridge.h"

LoomBridgeAnswer loom_inspection_selector(const char *_Nonnull input, size_t length);
bool loom_inspection_compare(uint8_t op, double actual, double target);

#endif
