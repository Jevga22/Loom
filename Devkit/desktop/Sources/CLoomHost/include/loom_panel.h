#include "loom_host.h"

uint64_t loom_panel_draws(void);

typedef struct { size_t cell; double x, y, scale, turn, red, green, blue, alpha; } LoomPanelSpark;
typedef struct { size_t end; double side; } LoomPanelCell;
typedef struct { size_t cells, sparks, bytes; uint32_t tints; bool sprite, additive; } LoomPanelEmission;
typedef struct { LoomPanelCell *_Nonnull data; size_t length; } LoomPanelCells;
typedef struct { LoomPanelSpark *_Nonnull data; size_t length; } LoomPanelSparks;

LoomPanelEmission loom_panel_emission(uint64_t handle, size_t instance, LoomPanelCells cells, LoomPanelSparks sparks, LoomMaskBuffer names);
static inline LoomPanelEmission loom_panel_emission_copy(uint64_t handle, size_t instance, LoomPanelCell *_Nonnull cells, size_t cellCount, LoomPanelSpark *_Nonnull sparks, size_t sparkCount, uint8_t *_Nonnull names, size_t bytes) {
    return loom_panel_emission(handle, instance, (LoomPanelCells){cells, cellCount}, (LoomPanelSparks){sparks, sparkCount}, (LoomMaskBuffer){names, bytes});
}

typedef struct { double x, y, u, v, width, alpha; } LoomPanelFin;
typedef struct { LoomPanelFin *_Nonnull data; size_t length; } LoomPanelFins;
size_t loom_panel_phase(double time);
double loom_panel_wake(double time);
size_t loom_panel_segments(double x, double y, double width, double height, double time, LoomPanelFins output);
static inline size_t loom_panel_fins(double x, double y, double w, double h, double time, LoomPanelFin *_Nonnull data, size_t count) {
    return loom_panel_segments(x, y, w, h, time, (LoomPanelFins){data, count});
}
double loom_panel_spin(double x, double y, double w, double h, double time, bool paused,
                       double a, double b, double c, double d, double tx, double ty, uint32_t color, double opacity);

typedef struct { double target, start, from, opacity; bool fading, ready; } LoomDustFade;
typedef struct { double x, y, width, height, tl, tr, br, bl; } LoomDustHole;
typedef struct { double x, y, side, alpha; } LoomDustDot;
typedef struct { const LoomDustHole *_Nonnull data; size_t length; } LoomDustHoles;
typedef struct { LoomDustDot *_Nonnull data; size_t length; } LoomDustDots;
LoomDustFade loom_panel_fade(LoomDustFade fade, bool revealed, double time);
bool loom_panel_masked(LoomDustHole hole, double x, double y);
size_t loom_panel_dust(double x, double y, double w, double h, bool stationary, double time, intptr_t limit, LoomDustHoles holes, LoomDustDots dots);
static inline size_t loom_panel_dots(double x, double y, double w, double h, bool stationary, double time, intptr_t limit,
                                     const LoomDustHole *_Nonnull holes, size_t count, LoomDustDot *_Nonnull dots, size_t capacity) {
    return loom_panel_dust(x, y, w, h, stationary, time, limit, (LoomDustHoles){holes, count}, (LoomDustDots){dots, capacity});
}
