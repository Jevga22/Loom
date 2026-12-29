#ifndef LOOM_WALLPAPER_H
#define LOOM_WALLPAPER_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { float red, green, blue; } LoomWallpaperRGB;
typedef struct { size_t width, height; bool moving, changed; } LoomWallpaperFrame;
LoomVectorPoint loom_wallpaper_canvas(double width, double height);
LoomVectorPoint loom_wallpaper_size(double width, double height);
LoomControlRect loom_wallpaper_ends(double width, double height, double rotation);
void loom_wallpaper_phase(int64_t phase, LoomVectorPoint *_Nonnull points, size_t count);
bool loom_wallpaper_animates(double duration);
size_t loom_wallpaper_steps(double duration, double *_Nonnull values, size_t count);
size_t loom_wallpaper_tiles(LoomControlRect frame, double w, double h, bool tiled, bool bottom, LoomControlRect *_Nonnull tiles, size_t count);
void loom_wallpaper_pixels(size_t width, size_t height, size_t stride, bool padded, bool flip, const LoomWallpaperRGB *_Nonnull colors,
                           const LoomVectorPoint *_Nonnull points, size_t length, uint8_t *_Nonnull bytes, size_t count);
LoomBridgeAnswer loom_wallpaper_motion(void);
LoomWallpaperFrame loom_wallpaper_picture(uint64_t id, const LoomWallpaperRGB *_Nonnull colors, size_t count, int64_t phase,
                                          double duration, double width, double height, double time, bool still,
                                          uint8_t *_Nonnull output, size_t capacity);
typedef struct { float opacity; bool tiled, blends, bottom; } LoomWallpaperPatternInfo;
LoomWallpaperPatternInfo loom_wallpaper_pattern(size_t colors, bool invert, double intensity);
#endif
