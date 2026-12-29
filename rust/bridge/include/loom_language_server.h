#ifndef LOOM_LANGUAGE_SERVER_H
#define LOOM_LANGUAGE_SERVER_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_cli_request(uint64_t unused, const uint8_t *_Nonnull input, size_t length);
uint32_t loom_cli_run(uint64_t unused, const uint8_t *_Nonnull launch, size_t length, uint8_t *_Nonnull code, size_t count);

typedef struct { uint64_t token; double time; } LoomMockDue;
LoomBridgeAnswer loom_mock_open(void);
uint64_t loom_mock_schedule(uint64_t id, double time);
void loom_mock_cancel(uint64_t id, uint64_t token);
double loom_mock_end(double time, double millis);
LoomMockDue loom_mock_live(uint64_t id);
LoomMockDue loom_mock_next(uint64_t id, double end, size_t delivered);

#endif
