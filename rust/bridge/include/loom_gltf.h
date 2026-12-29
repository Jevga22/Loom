#pragma once

#include "loom_bridge.h"

size_t loom_gltf_components(const uint8_t *_Nonnull kind, size_t length);
uint32_t loom_gltf_bounds(const float *_Nonnull values, size_t count, float *_Nonnull output, size_t length);
LoomBridgeAnswer loom_gltf_write(const uint8_t *_Nonnull json, size_t length, const uint8_t *_Nonnull bin, size_t size);
LoomBridgeAnswer loom_gltf_read(const uint8_t *_Nullable model, size_t length, const uint64_t *_Nullable numbers, size_t count,
                                const uint8_t *_Nullable files, size_t files_length);
typedef struct {
    LoomBridgeAnswer answer;
    uint64_t start;
    uint64_t end;
} LoomModelStep;
LoomModelStep loom_model_walk(uint64_t id, const uint8_t *_Nullable window, size_t length, uint64_t base, size_t total,
                              const uint64_t *_Nullable numbers, size_t count);
bool loom_model_holds(uint64_t id, size_t block, const void *_Nonnull values, size_t length, size_t count);
bool loom_gltf_floats(uint64_t id, size_t index, float *_Nonnull output, size_t length);
bool loom_gltf_indices(uint64_t id, size_t index, uint32_t *_Nonnull output, size_t length);
bool loom_gltf_joints(uint64_t id, size_t index, uint16_t *_Nonnull output, size_t length);
bool loom_gltf_colors(uint64_t id, size_t index, uint8_t *_Nonnull output, size_t length);
bool loom_gltf_range(uint64_t id, size_t offset, uint8_t *_Nonnull output, size_t length);
