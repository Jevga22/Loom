#ifndef LOOM_TERRAIN_PARTICLES_H
#define LOOM_TERRAIN_PARTICLES_H

#include "loom_bridge.h"
#include "loom_scroll.h"

typedef struct { double center, reach, middle, rest; } LoomMaskBand;
LoomMaskBand loom_mask_sample(const char *_Nonnull name, size_t count, double width, double time, double band, double alpha, double period);
typedef struct { double left, top, right, bottom, alpha; } LoomMaskStrip;
size_t loom_mask_strips(LoomMaskBand band, LoomMaskStrip bounds, double scale, double by, double from,
                        LoomMaskStrip *_Nonnull out, size_t capacity);
double loom_mask_alpha(LoomMaskBand band, double x);

typedef struct { uint64_t generation; bool revealed, windowFrozen, faded; } LoomDustPlayback;
typedef struct { LoomDustPlayback state; double duration, until; float opacity; uint8_t kind; } LoomDustDecision;
typedef struct { LoomControlRect rect; double radius, falloff; float rate; } LoomDustEmitter;
typedef struct { double x, y, width, height, births; uint64_t stream; double from, until; } LoomDustWord;
typedef struct { double offset, local; bool frozen; } LoomDustClock;
typedef struct { uint64_t made; size_t count; bool filled, changed; } LoomDustUpdate;
LoomDustClock loom_dust_clock(LoomDustClock state, double now, bool frozen);
LoomDustEmitter loom_dust_emitter(double width, double height);
double loom_dust_births(double width, double height, double density, double cap, double lifetime);
double loom_dust_twinkle(double age);
bool loom_dust_frozen(LoomDustPlayback state);
LoomDustDecision loom_dust_change(LoomDustPlayback state, uint8_t action, bool value, bool animated, uint64_t generation);
LoomDustUpdate loom_dust_words(LoomDustUpdate state, const LoomDustWord *_Nullable words, size_t count,
                                const LoomControlRect *_Nullable rects, size_t length, double rate, LoomDustClock clock,
                                LoomDustWord *_Nullable out, size_t capacity);


typedef struct {
    uint32_t seed;
    float amplitude, scale;
    uint32_t octaves;
} LoomTerrainNoise;

typedef struct {
    uint32_t width, depth;
    float cell, step;
    uint32_t blocks, has_steep, steep;
} LoomTerrainGrid;

typedef struct { float height; uint32_t color; } LoomTerrainStop;

typedef struct {
    float lo[3], hi[3];
    uint32_t triangles, offset, length, packed;
} LoomTerrainEntry;

typedef struct { uint32_t chunk, offset; } LoomTerrainSource;

typedef struct {
    float center[2], radius, amount, scale_y, local_min[2], local_max[2], world_x[4], world_z[4];
} LoomTerrainBrush;

typedef struct { uint32_t index; float height; } LoomTerrainHeightEdit;

typedef struct { uint32_t status; size_t edits, dirty; } LoomTerrainSculptResult;

typedef struct { LoomBridgeAnswer data; bool edited; } LoomTerrainEditedPage;

float loom_terrain_height(LoomTerrainNoise noise, float x, float z);
uint32_t loom_terrain_color(LoomTerrainGrid grid, const LoomTerrainStop *_Nonnull stops, size_t stop_count,
                            const float *_Nonnull heights, size_t count, float height, float up);
uint32_t loom_terrain_make_heights(LoomTerrainNoise noise, uint32_t width, uint32_t depth, float cell,
                                   float *_Nonnull output, size_t length);
LoomTerrainSculptResult loom_terrain_sculpt(LoomTerrainGrid grid, LoomTerrainBrush brush,
                                            const float *_Nonnull samples, size_t sample_count,
                                            LoomTerrainHeightEdit *_Nonnull edits, size_t edit_count,
                                            uint32_t *_Nonnull dirty, size_t dirty_count);
uint32_t loom_terrain_smooth_page(LoomTerrainGrid grid, const LoomTerrainStop *_Nonnull stops, size_t stop_count,
                                  const uint32_t *_Nonnull indices, size_t count,
                                  const float *_Nonnull samples, size_t sample_count,
                                  uint32_t *_Nonnull words, size_t word_count, LoomTerrainEntry *_Nonnull entries);
LoomTerrainEditedPage loom_terrain_edited_page(LoomTerrainGrid grid, const LoomTerrainStop *_Nonnull stops, size_t stop_count,
                                               const LoomTerrainSource *_Nonnull sources, size_t count,
                                               const float *_Nonnull samples, size_t sample_count,
                                               const float *_Nonnull original, size_t original_count,
                                               LoomTerrainEntry *_Nonnull entries);
LoomBridgeAnswer loom_terrain_mesh_entries(LoomTerrainGrid grid, const LoomTerrainStop *_Nonnull stops, size_t stop_count,
                                           const uint32_t *_Nonnull indices, size_t count,
                                           const float *_Nonnull samples, size_t sample_count,
                                           bool packed, LoomTerrainEntry *_Nonnull entries);
uint32_t loom_terrain_triangle_indices(uint32_t *_Nonnull output, size_t count);
uint32_t loom_terrain_strip_indices(uint16_t *_Nonnull output, size_t count);
uint32_t loom_terrain_quad_indices(uint16_t *_Nonnull output, size_t count);

LoomBridgeAnswer loom_3d_box(void);
LoomBridgeAnswer loom_3d_card(void);
LoomBridgeAnswer loom_3d_card_grid(intptr_t cells);
LoomBridgeAnswer loom_3d_plane(void);
LoomBridgeAnswer loom_3d_sphere(intptr_t segments, intptr_t rings);
LoomBridgeAnswer loom_3d_cylinder(intptr_t segments);

typedef struct { float x, y, z; uint32_t normal, color; } LoomMeshVertex;
typedef struct { LoomBridgeAnswer data; float lo[3], hi[3]; } LoomVoxelSurface;
bool loom_3d_voxel_write(uint64_t id, LoomMeshVertex *_Nonnull vertices, size_t vertex_count, uint32_t *_Nonnull indices, size_t index_count);
LoomVoxelSurface loom_3d_voxel_mesh(size_t sx, size_t sy, size_t sz, float scale,
                                    const uint32_t *_Nonnull palette, size_t palette_count,
                                    const uint8_t *_Nonnull cells, size_t cell_count, bool shaded);

typedef struct { LoomBridgeAnswer data; float scale; } LoomVoxelModelAnswer;

LoomVoxelModelAnswer loom_3d_voxels(uint32_t sx, uint32_t sy, uint32_t sz, float scale,
                                   const uint32_t *_Nonnull palette, size_t palette_count,
                                   const uint8_t *_Nonnull grid, size_t grid_count);

typedef struct { double x, y, width, height; } LoomParticleArea;
typedef struct { double x, y; } LoomParticlePoint;
typedef struct { double birth_rate, lifetime, lifetime_range; } LoomParticleCellRates;
typedef struct { double birth_rate, span; } LoomParticleRate;
typedef struct { float birth_rate, span; } LoomParticleRateF32;
typedef struct { double time, red, green, blue, alpha; } LoomParticleKeyframe;
typedef struct { bool found, has_speed; LoomParticleKeyframe start, speed; } LoomParticleFade;

uint64_t loom_particle_seed(const uint8_t *_Nonnull bytes, size_t count);
LoomParticleArea loom_particle_area(double width, double height, double x, double y, double w, double h);
LoomParticlePoint loom_particle_circle(double x, double y, double width, double angle, double fraction);
double loom_particle_radians(double degrees);
typedef struct { double rate; size_t count; float strength; } LoomSpriteEmitter;
typedef struct { double rate; bool changed, reset; } LoomSpriteChange;
LoomSpriteEmitter loom_sprite_emitter(double rate, double life, size_t count, size_t limit, double strength);
LoomSpriteChange loom_sprite_change(bool playing, bool next, size_t count, double requested, bool archive, double rate);

double loom_particle_duration(double value);
double loom_particle_burst_duration(double value, double maximum);
uint32_t loom_particle_clamp_cells(const LoomParticleCellRates *_Nonnull input, size_t count, double max_duration,
                                   bool has_max_life, double max_life, LoomParticleCellRates *_Nonnull output);
double loom_particle_cell_rate_scale(const LoomParticleRate *_Nonnull input, size_t count, double limit);
float loom_particle_cell_rate_scale_f32(const LoomParticleRateF32 *_Nonnull input, size_t count, float limit);
uint32_t loom_particle_even_times(double *_Nonnull output, size_t count);
uint32_t loom_particle_normalized_times(const double *_Nonnull input, size_t count, double *_Nonnull output);
uint32_t loom_particle_keyframes(const LoomParticleKeyframe *_Nonnull input, size_t count, bool has_times,
                                 LoomParticleKeyframe *_Nonnull output);
LoomParticleFade loom_particle_fade(const LoomParticleKeyframe *_Nonnull input, size_t count, double lifetime);

typedef struct {
    float x;
    float y;
    float z;
} LoomRigVector;

typedef struct {
    float x;
    float y;
    float z;
    float w;
} LoomRigQuaternion;

typedef struct {
    LoomRigVector position;
    LoomRigQuaternion rotation;
    LoomRigVector half;
    float radius;
    uint32_t category, mask;
    int32_t body;
    uint32_t sensor;
} LoomPhysics3DObstacle;
size_t loom_physics_obstacles(uint64_t id, size_t limit, bool sensors, LoomPhysics3DObstacle *output, size_t capacity);

LoomRigQuaternion loom_terrain_contact(LoomTerrainGrid grid, const float *_Nonnull heights, size_t count,
                                       LoomRigVector origin, LoomRigVector direction, bool ray);

typedef struct {
    LoomRigQuaternion columns[4];
} LoomRigMatrix;

typedef struct {
    double time;
    LoomRigVector eye, right, up;
} LoomParticleView;

typedef struct {
    LoomRigVector centre, across, along, color;
    uint8_t code, narrow, lit, reserved;
} LoomParticleCard;

LoomBridgeAnswer loom_particle_flight(LoomParticleView view, const void *_Nonnull systems, size_t count,
                                      size_t stride, const float *_Nonnull heights, size_t samples);
uint32_t loom_particle_read(uint64_t id, LoomParticleCard *_Nonnull output, size_t count);

typedef struct {
    LoomRigMatrix world;
    LoomRigVector size, lo, hi;
    uint8_t kind;
} LoomBodyPiece3D;
typedef struct {
    LoomRigMatrix inverse;
    LoomRigVector position;
    LoomRigQuaternion rotation;
    uint32_t category, mask;
    bool character, vehicle, terrain, contacts, layered;
} LoomBodySetup3D;
intptr_t loom_scene_hull_piece(LoomBodySetup3D setup, const LoomBodyPiece3D *pieces, size_t count);
typedef struct {
    int32_t id;
    uint32_t category, mask;
    LoomRigVector center, half;
    float gravityScale, breakImpulse, density, friction, restitution;
    uint8_t kind;
    bool sensor, events, constant, extended;
} LoomInstalledBody3D;
LoomInstalledBody3D loom_scene_body(uint64_t id, LoomBodySetup3D setup, const uint8_t *spec, size_t length,
                                   const LoomBodyPiece3D *pieces, size_t count, const LoomMeshVertex *vertices, size_t vertex_count);

typedef struct { float x, z, cell; } LoomParticleSquare;

float loom_particle_cell(LoomParticleSquare grid, float x, float z, float extent, double time, LoomRigVector last, double previous);
float loom_particle_elevation(LoomParticleSquare grid, const float *samples, size_t count, float x, float z);
LoomParticleSquare loom_particle_project(float x, float z, float cell, LoomTerrainGrid grid, const float *heights, size_t count, LoomRigMatrix world,
                               const float *obstacles, size_t obstacleCount, float *output, size_t length);


typedef struct {
    LoomBridgeAnswer codes, additions;
    size_t dropped;
} LoomGlyphList;

typedef struct { uint32_t words[4]; } LoomPackedGlyphs;

typedef struct { LoomPackedGlyphs packed; size_t count; } LoomParticleLetters;

typedef struct {
    LoomParticleLetters glyphs, splashGlyphs;
    size_t count, splashCount;
    LoomRigVector at, area, velocityLow, velocityHigh, gravity;
    float wind, drag, wander, life[2], cycle[2], size[2], stretch, spin[2], bounce, splashSize, splashLife, rings, farFade;
    LoomRigVector colorStart, colorEnd;
    uint32_t seed;
    bool followCamera, collide, lit;
} LoomParticleConfig;

typedef struct {
    LoomGlyphList glyphs;
    LoomParticleConfig config;
} LoomParticleSettings;

bool loom_particle_equal(LoomParticleConfig a, LoomParticleConfig b);
void loom_particle_prepare(LoomParticleConfig config, size_t count, LoomRigVector centre, LoomRigVector wind,
                           LoomParticleSquare grid, bool heights, void *_Nonnull output, size_t stride);

LoomGlyphList loom_glyph_codes(const uint8_t *text, size_t length, const uint32_t *assigned, size_t count, bool extended, size_t limit);
LoomParticleSettings loom_particle_settings(const uint8_t *request, size_t length, const uint32_t *assigned, size_t count, bool extended);
size_t loom_particle_budget(uint8_t trust);
LoomPackedGlyphs loom_particle_codes(const uint8_t *input, size_t length);
LoomBridgeAnswer loom_particle_letters(LoomPackedGlyphs glyphs, size_t count);


typedef struct {
    size_t count;
    uint32_t active;
} LoomEmitterState;

typedef struct {
    LoomBridgeAnswer image;
    LoomEmitterState state;
    LoomRigVector facing;
    uint32_t fixed_facing, additive;
} LoomEmitterInfo;

typedef struct {
    LoomRigQuaternion place, motion, color, extra;
} LoomEmitterInstance;

typedef struct {
    float x, y, z, height;
    uint32_t color, glyph;
} LoomGrassCard;

typedef struct {
    LoomBridgeAnswer blades;
    LoomRigVector lo, hi;
    float sway, radius;
    uint32_t weight;
    LoomRigQuaternion live;
} LoomGrassField;

typedef struct {
    LoomRigQuaternion cell, ink;
    LoomPackedGlyphs codes;
    LoomRigQuaternion extra, live;
    size_t key, end;
} LoomGlyphStyle;

typedef struct {
    LoomGlyphStyle base;
    LoomGlyphList changes;
    LoomBridgeAnswer variants;
} LoomGlyphStyles;

LoomGlyphStyles loom_glyph_styles(const uint8_t *input, size_t length, const uint32_t *assigned, size_t count, bool extended, bool water);
uint32_t loom_glyph_variants(uint64_t id, LoomGlyphStyle *output, size_t count);

typedef struct {
    size_t count;
    double end;
} LoomDustState;

void loom_character_walk(uint64_t id, int32_t body, float x, float z);
void loom_character_jump(uint64_t id, int32_t body, float speed, bool standard);
void loom_character_placed(uint64_t id, int32_t body);
bool loom_character_grounded(uint64_t id, int32_t body);

size_t loom_grass_budget(uint8_t trust);
LoomGrassField loom_grass_field(const uint8_t *input, size_t length, const uint8_t *glyphs, size_t count, size_t budget);
uint32_t loom_grass_blades(uint64_t id, LoomGrassCard *output, size_t count);
LoomBridgeAnswer loom_dust_open(void);
LoomDustState loom_dust_spawn(uint64_t id, LoomRigVector point, uint32_t color, double time);
size_t loom_dust_cards(uint64_t id, double time, LoomGrassCard *output, size_t count);

LoomBridgeAnswer loom_emitter_open(void);
LoomEmitterInfo loom_emitter_update(uint64_t id, const uint8_t *_Nonnull input, size_t length);
size_t loom_emitter_budget(uint8_t trust);
LoomEmitterState loom_emitter_advance(uint64_t id, float seconds, LoomRigMatrix world, size_t budget);
uint32_t loom_emitter_instances(uint64_t id, LoomEmitterInstance *_Nonnull output, size_t count);
LoomRigQuaternion loom_emitter_sample(uint64_t id, size_t index, uint32_t velocity);

typedef struct {
    LoomRigVector translation;
    LoomRigQuaternion rotation;
    LoomRigVector scale;
} LoomRigPose;

typedef struct {
    float speed;
    size_t wheels, contacts;
    float steer;
} LoomVehicleStats;

void loom_vehicle_wheel(uint64_t id, int32_t body, size_t index, LoomRigVector mount, LoomRigQuaternion base, float radius, bool drive, bool steer);
void loom_vehicle_remove_wheel(uint64_t id, int32_t body, size_t index);
void loom_vehicle_drive(uint64_t id, int32_t body, float throttle, float steering, float brake);
LoomRigPose loom_vehicle_placement(uint64_t id, int32_t body, size_t index, LoomRigVector p, LoomRigQuaternion q);
LoomVehicleStats loom_vehicle_stats(uint64_t id, int32_t body, LoomRigVector velocity, LoomRigQuaternion rotation);


typedef struct {
    int32_t parent;
    LoomRigPose pose;
} LoomRigJoint;

typedef struct {
    float stiffness;
    float damping;
    LoomRigVector gravity;
    LoomRigVector wind;
    uint32_t scene_wind;
} LoomRigSpring;

typedef struct {
    uint32_t joint_count;
    LoomRigSpring spring;
} LoomRigSpringInput;

typedef struct {
    LoomRigVector point;
    float footWeight, step, tilt;
    uint32_t dust;
    float lookWeight, limits[2], smoothing, speeds[2], lean, turn, blend;
    bool foot, align, events, hasDust, look, hasPoint, locomotion, face;
    size_t chains;
    LoomRigSpring springs[8];
} LoomRigOptions;

typedef struct {
    LoomBridgeAnswer names;
    LoomRigOptions options;
} LoomRigControls;

LoomRigControls loom_rig_settings(const uint8_t *_Nonnull packet, size_t length);

typedef struct {
    uint32_t joint;
    LoomRigVector axis;
    float length;
} LoomRigSpringLink;

typedef struct {
    uint32_t source;
    uint32_t end;
    uint32_t link_count;
    LoomRigSpringLink links[11];
} LoomRigSpringBinding;

typedef struct {
    float value;
    uint8_t present;
} LoomRigOptionalFloat;

typedef struct {
    LoomRigVector position;
    LoomRigMatrix instance;
    float dt;
    float walk_speed;
    float run_speed;
    float lean;
    float turn;
    LoomRigOptionalFloat playback_speed;
    LoomRigOptionalFloat walk_duration;
    LoomRigOptionalFloat run_duration;
    uint8_t enabled;
    uint8_t face;
    uint8_t managed;
    uint8_t idle_available;
} LoomRigLocomotion;

typedef struct {
    float speed;
    float run_weight;
    uint8_t changed;
    uint8_t walk;
    uint8_t idle;
} LoomRigPlayback;

typedef struct {
    uint32_t state;
    LoomRigPlayback playback;
    LoomRigVector velocity;
    float speed;
    float heading;
    float yaw_offset;
    float lean_roll;
    float lean_pitch;
    uint8_t moving;
} LoomRigMotion;

typedef struct {
    float weight;
    float max_step;
    float tilt;
    uint8_t enabled;
    uint8_t align;
    uint8_t track_contact;
} LoomRigFootIK;

typedef struct {
    float weight;
    float smoothing;
    float yaw_limit;
    float pitch_limit;
    uint8_t enabled;
} LoomRigLook;

typedef struct {
    LoomRigMatrix instance;
    float dt;
    float time;
    LoomRigVector scene_wind;
    LoomRigVector look_target;
    LoomRigFootIK foot_ik;
    LoomRigLook look;
    uint8_t has_look_target;
} LoomRigFrame;

typedef struct {
    float x;
    float z;
    float top;
    float bottom;
} LoomRigQuery;

typedef struct {
    uint32_t state;
    uint32_t count;
    LoomRigQuery queries[4];
} LoomRigQueries;

typedef struct {
    float height;
    LoomRigVector normal;
    uint32_t present;
} LoomRigHit;

typedef struct {
    float offset;
    LoomRigVector normal;
    float ankle;
    LoomRigVector landed;
    uint8_t contact;
    uint8_t settled;
    uint8_t has_landed;
} LoomRigLeg;

typedef struct {
    LoomRigVector tail;
    LoomRigVector previous;
} LoomRigLinkState;

typedef struct {
    LoomRigVector root;
    uint32_t link_count;
    LoomRigLinkState links[11];
} LoomRigChain;

typedef struct {
    uint32_t state;
    float pelvis_offset;
    float look_yaw;
    float look_pitch;
    float look_weight;
    float spring_clock;
    uint8_t active;
    LoomRigLeg legs[4];
} LoomRigResult;

typedef struct {
    int32_t pelvis;
    int32_t lean_joint;
    uint32_t locomotion;
    uint32_t foot_count;
    uint32_t look_count;
    uint32_t eye_count;
} LoomRigTargets;

typedef struct {
    LoomBridgeAnswer object;
    uint32_t foot_count;
    uint32_t feet[4];
    uint32_t sources;
} LoomRigAttachment;

LoomRigAttachment loom_rig_attach(uint64_t id, uint64_t poses, LoomRigTargets targets,
                                  const uint32_t *_Nonnull indices, size_t index_count,
                                  const LoomRigSpringInput *_Nonnull springs, size_t spring_count);
uint32_t loom_rig_update_springs(uint64_t id, const LoomRigSpring *_Nonnull springs, size_t count);
uint32_t loom_rig_spring_bindings(uint64_t id, LoomRigSpringBinding *_Nonnull output, size_t count);
LoomRigMotion loom_rig_step_locomotion(uint64_t id, LoomRigLocomotion frame);
LoomRigPlayback loom_rig_release_locomotion(uint64_t id, LoomRigOptionalFloat speed);
LoomRigQueries loom_rig_prepare(uint64_t id, LoomRigFrame frame, const LoomRigPose *_Nonnull animated, size_t count);
LoomRigResult loom_rig_finish(uint64_t id, const LoomRigHit *_Nonnull hits, size_t hit_count,
                              LoomRigPose *_Nonnull output, size_t count);
LoomRigResult loom_rig_apply(uint64_t id, LoomRigFrame frame, const LoomRigPose *_Nonnull animated, size_t animated_count,
                             LoomRigPose *_Nonnull output, size_t count);
uint32_t loom_rig_globals(uint64_t id, void *_Nonnull output, size_t count);
uint32_t loom_rig_chains(uint64_t id, LoomRigChain *_Nonnull output, size_t count);
typedef struct {
    float x, z, vx, vz;
} LoomSwayState;
LoomSwayState loom_sway_step(LoomSwayState state, float x, float z, float stiffness, float damping, float dt);
LoomRigMatrix loom_sway_matrix(float x, float z);
LoomRigQuaternion loom_rig_from_to(LoomRigVector from, LoomRigVector to);

#endif
