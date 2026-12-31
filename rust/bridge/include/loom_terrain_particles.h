#ifndef LOOM_TERRAIN_PARTICLES_H
#define LOOM_TERRAIN_PARTICLES_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { LoomControlRect rect; double radius, falloff; float rate; } LoomDustEmitter;
typedef struct { double x, y, width, height, births; uint64_t stream; double from, until; } LoomDustWord;
typedef struct { double offset, local; bool frozen; } LoomDustClock;
typedef struct { uint64_t made; size_t count; bool filled, changed; } LoomDustUpdate;
LoomDustClock loom_dust_clock(LoomDustClock state, double now, bool frozen);
LoomDustEmitter loom_dust_emitter(double width, double height);
LoomDustUpdate loom_dust_words(LoomDustUpdate state, const LoomDustWord *_Nullable words, size_t count,
                                const LoomControlRect *_Nullable rects, size_t length, double rate, LoomDustClock clock,
                                LoomDustWord *_Nullable out, size_t capacity);

typedef struct { double rate; size_t count; float strength; } LoomSpriteEmitter;
typedef struct { double rate; bool changed, reset; } LoomSpriteChange;
LoomSpriteEmitter loom_sprite_emitter(double rate, double life, size_t count, size_t limit, double strength);
LoomSpriteChange loom_sprite_change(bool playing, bool next, size_t count, double requested, bool archive, double rate);

#endif
