#ifndef LOOM_PHYSICS_2D_H
#define LOOM_PHYSICS_2D_H

#include "loom_bridge.h"

typedef struct { float x, y; } LoomPhysicsPoint;

typedef struct {
    double width, height, corner;
    float rotation, scale, x, y;
    uint32_t category, mask;
    bool circle;
} LoomPhysicsPlacement;

typedef struct {
    size_t cap, bodies;
    double fps, steps;
    size_t gameBodies;
    double gameFPS, gameSteps;
    bool limited, games;
} LoomPhysicsLimits;

typedef struct {
    uint64_t seed;
    double display;
    size_t count, substeps;
    float scale, gx, gy, inertia, hz;
    bool bounds, paused, animations, continuous;
} LoomPhysicsSettings;

typedef struct {
    float radius;
    uint8_t kind;
    bool sensor, oneWay;
} LoomPhysicsCollider;

typedef struct {
    float x, y, rounded;
    bool valid;
} LoomPhysicsOutline;

typedef struct {
    LoomPhysicsCollider collider;
    float x, y, angle, vx, vy, spin, linear, angular, gravity;
    float density, friction, restitution, rolling, breakImpulse;
    float ax, ay, bx, by, radius;
    uint32_t category, mask;
    uint8_t kind, geometry;
    bool platformer, drag, fixedRotation, bullet, oneWay, events;
} LoomPhysicsPlan;

LoomPhysicsSettings loom_physics_settings(const uint8_t *bytes, size_t length, LoomPhysicsLimits limits);
LoomPhysicsPlan loom_physics_plan(const uint8_t *bytes, size_t length, LoomPhysicsPlacement place);
LoomPhysicsOutline loom_physics_outline(LoomPhysicsCollider spec, double width, double height, float scale, bool circle, double corner);


typedef struct {
    LoomPhysicsPoint origin, turn, center, center_before, turn_before, local_center, velocity;
    float spin, mass, inertia;
    uint32_t flags;
} LoomPhysicsBody;

typedef struct {
    double width, height;
    float x, y, scale;
    int32_t body;
    uint32_t category, mask;
} LoomControllerSetup;

typedef struct {
    float walk;
    bool jump, down;
} LoomControllerInput;

typedef struct {
    float facing, landingSpeed;
    uint8_t motion;
    bool grounded, landed, jumped;
} LoomControllerState;

typedef struct {
    double x, y, vx, vy, coyote;
    int64_t wall;
    int32_t facing;
    bool grounded;
} LoomControllerRecord;

typedef struct {
    LoomBridgeAnswer handle;
    LoomControllerState state;
    bool keys;
} LoomControllerOpened;

LoomControllerOpened loom_controller_open(LoomControllerSetup setup, const uint8_t *_Nonnull spec, size_t count);
LoomControllerInput loom_controller_keys(const uint8_t *_Nonnull keys, size_t count);
LoomControllerState loom_controller_step(uint64_t id, uint64_t world, float dt, bool keys, LoomControllerInput input, LoomControllerInput held);
LoomControllerState loom_controller_velocity(uint64_t id, float x, float y, float scale, bool add);
LoomControllerRecord loom_controller_record(uint64_t id, float x, float y, float scale);

typedef struct {
    int64_t x, y, width, height, outWidth, outHeight;
} LoomPixelRegion;

typedef struct {
    uint64_t id;
    uint32_t first;
    int64_t width, height, columns, count, margin, spacing;
} LoomTileAtlas;

typedef struct {
    int64_t width, height, tileWidth, tileHeight;
    size_t index;
    LoomPixelRegion region;
} LoomTileChunk;

typedef struct {
    int64_t width, height;
    LoomBridgeAnswer rgba;
} LoomTileImage;

LoomBridgeAnswer loom_pixels_atlas(int64_t width, int64_t height, const uint8_t *_Nonnull rgba, size_t length);
bool loom_pixels_sprite(uint64_t atlas, LoomPixelRegion region, bool flip, uint8_t *pixels, size_t length);
LoomBridgeAnswer loom_pixels_chunk(LoomTileChunk request, const LoomTileAtlas *_Nonnull sets, size_t count);
uint32_t loom_pixels_layer(uint64_t id, int64_t width, int64_t height, float opacity, const uint32_t *_Nonnull gids, size_t count);
LoomTileImage loom_pixels_finish(uint64_t id);

LoomBridgeAnswer loom_physics_2d_open(void);
uint32_t loom_physics_2d_run(uint64_t id, const uint32_t *_Nonnull commands, size_t count, uint32_t *_Nonnull answer, size_t length);
uint32_t loom_physics_2d_bodies(uint64_t id, const uint32_t *_Nonnull commands, size_t count, LoomPhysicsBody *_Nonnull bodies, size_t slots);
LoomBridgeAnswer loom_physics_2d_list(uint64_t id, uint32_t what);

#endif
