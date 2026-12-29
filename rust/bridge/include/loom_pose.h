#ifndef LOOM_POSE_H
#define LOOM_POSE_H

#include "loom_terrain_particles.h"
#include "loom_morph.h"

typedef struct {
    uint64_t mesh;
    uint64_t color;
    uint64_t relief;
    uint64_t finish;
    uint64_t light;
    size_t vertices;
    size_t indices;
    size_t stride;
    size_t group;
    uint32_t coverage;
    uint32_t sampler;
    uint32_t light_sampler;
    float red;
    float green;
    float blue;
    float threshold;
    float normal;
    bool glyph;
    bool cull;
} LoomSceneDraw;

typedef struct {
    uint64_t generation;
    size_t bones;
    size_t descriptors;
    size_t alpha;
    size_t glow;
    size_t tilt;
    size_t gloss;
    size_t table;
    size_t sets;
    size_t rects;
    size_t level;
    size_t style;
    size_t entries;
    size_t scalars;
    size_t shadow;
    size_t triangles;
    bool ascii;
    bool linear;
    bool mapped;
    bool blends;
    bool emission;
    bool shifted;
    bool glyphs;
    bool vignette;
    bool valid;
} LoomSceneFramePlan;
typedef struct {
    size_t width;
    size_t height;
    double scale;
    size_t bytes;
} LoomSceneTarget;

LoomSceneTarget loom_scene_target(double width, double height, double scale, intptr_t cap, size_t shadow,
                                  size_t frames, size_t samples, bool ascii, bool memoryless, bool tilt);
size_t loom_scene_grid_budget(size_t width, size_t height, intptr_t cap, size_t shadow, size_t frames);
LoomSceneFramePlan loom_scene_frame(const uint32_t *_Nonnull words, size_t length,
                                LoomSceneDraw *_Nonnull draws, size_t count);

typedef struct { float shift_x, shift_y, fov, ortho; } LoomSceneLens;
typedef struct { LoomRigQuaternion planes[6]; } LoomViewPlanes;
typedef struct {
    LoomRigMatrix matrix;
    LoomViewPlanes frustum;
    LoomRigVector right, up;
    float distance;
} LoomCameraView;
typedef struct { LoomRigVector eye, target, up; float fov; bool settled; } LoomCameraLook;
LoomBridgeAnswer loom_camera_rig(void);
typedef struct {
    LoomRigVector position, target, offset;
    LoomSceneLens lens;
    float smoothing;
    bool needsVelocity;
} LoomCameraSettings;
LoomCameraSettings loom_camera_configure(uint64_t id, const uint8_t *input, size_t count, uint64_t seed, bool active, bool reset);
void loom_camera_command(uint64_t id, const uint8_t *input, size_t count, bool shake);
LoomCameraLook loom_camera_look(uint64_t id, LoomRigVector eye, LoomRigVector target, float fov, LoomRigVector position, LoomRigVector velocity, bool found, bool moving, double dt, bool preview);
LoomRigVector loom_camera_step(uint64_t id, LoomRigVector target, LoomRigVector velocity, float dt);
LoomRigMatrix loom_scene_lens(LoomSceneLens lens, float distance, float aspect);
LoomCameraView loom_scene_view(LoomSceneLens lens, LoomRigVector eye, LoomRigVector target, LoomRigVector up, float width, float height);
float loom_scene_box_ray(LoomRigVector origin, LoomRigVector direction, LoomRigVector lo, LoomRigVector hi);
LoomRigMatrix loom_scene_perspective(float fov, float aspect, float near_z, float far_z);
LoomRigMatrix loom_scene_ortho(float width, float height, float near_z, float far_z);
LoomRigMatrix loom_scene_look_at(LoomRigVector eye, LoomRigVector target, LoomRigVector up);
LoomViewPlanes loom_scene_planes(LoomRigMatrix matrix);

LoomBridgeAnswer loom_pose_demo(bool rig);
LoomBridgeAnswer loom_pose_robot(bool binary);

typedef struct {
    uint32_t joint, keys, channels;
} LoomJointTrack;

typedef struct {
    float time;
    LoomRigPose pose;
} LoomJointKey;

typedef struct {
    LoomRigPose pose;
    LoomRigMatrix inverse_bind;
    int32_t parent;
} LoomPoseJoint;

typedef struct {
    LoomRigVector lo, hi;
} LoomPoseBounds;

typedef struct {
    int32_t rank, count, joint, parentFirst;
} LoomMeshOrder;

typedef struct {
    LoomBridgeAnswer mesh;
    LoomPoseBounds bounds;
    size_t ranks;
    bool cards;
} LoomMeshInfo;

typedef struct {
    LoomBridgeAnswer poses;
    LoomPoseBounds bind, animated;
} LoomMeshSummary;

LoomBridgeAnswer loom_mesh_begin(const LoomPoseJoint *_Nonnull joints, size_t count);
uint32_t loom_mesh_morph_track(uint64_t id, size_t clip, size_t mesh, const float *_Nonnull times, size_t keys,
                                const float *_Nonnull weights, size_t count);
LoomBridgeAnswer loom_mesh_animation(uint64_t id, size_t *_Nonnull offsets, size_t count);
LoomMeshSummary loom_mesh_finish(uint64_t id, const uint64_t *_Nonnull clips, const float *_Nonnull durations, size_t count);
LoomMeshInfo loom_mesh_prepare(uint64_t id, uint64_t morph,
                               const float *_Nonnull positions, size_t positions_count,
                               const float *_Nonnull normals, size_t normals_count,
                               const uint32_t *_Nonnull indices, size_t indices_count,
                               const float *_Nonnull uv, size_t uv_count,
                               const uint8_t *_Nonnull colors, size_t colors_count,
                               const float *_Nonnull cards, size_t cards_count,
                               const float *_Nonnull weights, size_t weights_count,
                               const uint16_t *_Nonnull joints, size_t joints_count,
                               const float *_Nonnull tracks, size_t tracks_count);
uint32_t loom_mesh_order(uint64_t id, LoomMeshOrder *_Nonnull output, size_t count);
uint32_t loom_mesh_global(uint64_t id, void *_Nonnull output, size_t count);
uint32_t loom_mesh_vertices(uint64_t id, LoomModelVertex3D *_Nonnull output, size_t count);
uint32_t loom_mesh_indices(uint64_t id, uint32_t *_Nonnull output, size_t count);
uint32_t loom_mesh_offsets(uint64_t id, uint32_t *_Nonnull output, size_t count);
uint32_t loom_mesh_bounds(uint64_t id, LoomRigVector *_Nonnull output, size_t count);

#define LOOM_POSE_BASE 0u
#define LOOM_POSE_FROM 1u
#define LOOM_POSE_WALK 2u
#define LOOM_POSE_REPLACE 3u
#define LOOM_POSE_ADD 4u

typedef struct {
    int32_t clip, root;
    float time, weight;
    uint32_t mode;
} LoomPoseSample;

typedef struct {
    int32_t clip, root;
    float weight;
    uint32_t sync, looped, additive;
} LoomAnimationTrack;

typedef struct {
    float speed;
    uint32_t count, base, layers, hits, playing, looped, active, dirty;
} LoomPlaybackStatus;

LoomBridgeAnswer loom_playback_open(const float *_Nonnull durations, size_t count);
bool loom_playback_play(uint64_t id, size_t clip, bool looped, float blend, float speed, float start);
void loom_playback_stop(uint64_t id);
void loom_playback_speed(uint64_t id, float value);
void loom_playback_time(uint64_t id, float value);
void loom_playback_walk(uint64_t id, int32_t clip, float weight);
void loom_playback_layers(uint64_t id, const LoomAnimationTrack *_Nonnull tracks, size_t count);
LoomAnimationTrack loom_playback_layer(uint64_t id, size_t index);
void loom_playback_events(uint64_t id, const float *_Nonnull times, size_t count, size_t base, size_t extra);
uint32_t loom_playback_markers(uint64_t id, uint32_t *_Nonnull indices, size_t count);
LoomPlaybackStatus loom_playback_advance(uint64_t id, float dt, size_t pending, LoomPoseSample *_Nonnull samples, size_t count);

LoomBridgeAnswer loom_pose_clip(const LoomJointTrack *_Nonnull tracks, size_t count, const float *_Nonnull values, size_t length);
uint32_t loom_pose_keys(uint64_t clip, uint32_t joint, LoomJointKey *_Nonnull output, size_t count);
uint32_t loom_mesh_weights(uint64_t id, const LoomPoseSample *_Nonnull samples, size_t count,
                           const float *_Nonnull snapshot, size_t saved, float *_Nonnull weights, size_t length,
                           uint8_t *_Nonnull activity, size_t activity_count);
uint32_t loom_pose_evaluate(uint64_t set, const LoomPoseSample *_Nonnull samples, size_t count,
                            const LoomRigPose *_Nonnull snapshot, size_t saved, LoomRigPose *_Nonnull output, size_t length);
uint32_t loom_pose_frame(uint64_t set, const LoomPoseSample *_Nonnull samples, size_t count,
                         const LoomRigPose *_Nonnull snapshot, size_t saved, LoomRigPose *_Nonnull output,
                         void *_Nonnull globals, void *_Nonnull skins, size_t length);
uint32_t loom_pose_compose(uint64_t set, const LoomRigPose *_Nonnull local, void *_Nonnull globals, size_t length);
uint32_t loom_pose_skin(uint64_t set, const void *_Nonnull globals, void *_Nonnull skins, size_t length);
uint32_t loom_pose_bounds(uint64_t set, const void *_Nonnull skins, size_t count,
                          const uint8_t *_Nonnull hidden, size_t submeshes, LoomPoseBounds *_Nonnull output);

#endif
