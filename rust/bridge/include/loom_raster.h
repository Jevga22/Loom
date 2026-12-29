#ifndef LOOM_RASTER_H
#define LOOM_RASTER_H

#include "loom_bridge.h"

LoomBridgeAnswer loom_raster_renderer(void);
LoomBridgeAnswer loom_raster_gains(void);
size_t loom_raster_vignette(uint64_t id, float strength, size_t width, size_t height, uint8_t *_Nonnull pixels, size_t length);
LoomBridgeAnswer loom_raster_mesh_data(uint64_t id);
LoomBridgeAnswer loom_raster_mesh(uint32_t kind, const uint32_t *_Nonnull vertices, size_t words, const uint32_t *_Nonnull indices, size_t count);
LoomBridgeAnswer loom_raster_texture(uint32_t kind, size_t width, size_t height, const void *_Nonnull pixels, size_t length);
uint64_t loom_raster_draw(uint64_t renderer, const uint32_t *_Nonnull frame, size_t words, uint8_t *_Nonnull pixels, size_t length,
                          float *_Nullable depth, void *_Nullable info, size_t samples);
size_t loom_raster_bytes(uint64_t renderer);

LoomBridgeAnswer loom_raster_materials(uint64_t renderer, const uint32_t *_Nonnull frame, size_t words, const uint32_t *_Nonnull ids, size_t count,
                                      const uint32_t *_Nonnull colors, size_t length);
uint32_t loom_raster_owners(uint64_t frame, size_t lane, size_t band, void *_Nonnull owners, size_t length);
uint32_t loom_raster_resolve(uint64_t frame, size_t lane, size_t band, const void *_Nonnull colors, size_t count, uint8_t *_Nonnull pixels, size_t length);

#endif
