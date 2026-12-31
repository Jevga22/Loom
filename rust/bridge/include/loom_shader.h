#ifndef LOOM_SHADER_H
#define LOOM_SHADER_H

#include "loom_bridge.h"

typedef struct {
    double x, y, width, height, advance, ascent, descent;
    size_t has_ink;
} LoomGlyphMeasure;
typedef struct {
    size_t source, x, y;
    double rect[4];
    float uv[4], size[2], offset[2];
} LoomGlyphCell;
typedef struct {
    size_t count, columns, cell_width, cell_height, width, height;
    double scale;
} LoomGlyphGrid;
LoomGlyphGrid loom_shader_glyph_plan(const LoomGlyphMeasure *_Nonnull input, size_t count, bool outlines,
                                    double scale, LoomGlyphCell *_Nonnull output, size_t capacity);

LoomBridgeAnswer loom_shader_program(const uint64_t *_Nonnull words, size_t count,
                                     const uint8_t *_Nullable name, size_t length);
LoomBridgeAnswer loom_shader_source(uint64_t build, const uint8_t *_Nonnull input, size_t count);
LoomBridgeAnswer loom_shader_diagnostic(uint64_t file_length, const uint8_t *_Nonnull input, size_t count);

#endif
