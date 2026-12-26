#ifndef LOOM_MEDIA_H
#define LOOM_MEDIA_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef uint64_t LoomMedia;
typedef struct { const uint8_t *ptr; size_t len; } LoomMediaBytes;
typedef struct { uint8_t *ptr; size_t len; } LoomMediaBuffer;

LoomMedia loom_media_open_path(LoomMediaBytes utf8);
LoomMedia loom_media_open_bytes(LoomMediaBytes data);
uint32_t loom_media_width(LoomMedia media);
uint32_t loom_media_height(LoomMedia media);
uint32_t loom_media_frame_count(LoomMedia media);
double loom_media_frame_start(LoomMedia media, uint32_t index);
double loom_media_duration(LoomMedia media);
double loom_media_clock(LoomMedia media, double elapsed_seconds, bool repeat);
bool loom_media_frame_at(LoomMedia media, double seconds, LoomMediaBuffer rgba);
void loom_media_close(LoomMedia media);
bool loom_media_shrink(LoomMediaBytes rgba, uint32_t width, uint32_t height, LoomMediaBuffer out, uint32_t columns, uint32_t rows);

#ifdef __cplusplus
}
#endif
#endif
