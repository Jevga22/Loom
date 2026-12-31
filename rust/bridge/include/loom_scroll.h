#ifndef LOOM_SCROLL_H
#define LOOM_SCROLL_H
#include "loom_bridge.h"


typedef struct { double limit, length; bool top, bottom; } LoomScrollEdges;
typedef struct { double x, y, offset, limit; uint64_t phase, momentum; bool precise, replayed, present, rendered, horizontal, passes, rtl, pager; } LoomTurnInput;
typedef struct { bool target, keep, clear, hold, release, reset; } LoomTurnStep;
typedef struct { int64_t selected, count; double offset, width; bool disabled, rtl; } LoomPagingFrame;
typedef struct { double offset; int64_t neighbor; } LoomPagingTravel;
typedef struct { double delta; int64_t target; uint8_t kind; bool consumed, active; } LoomPagingStep;
LoomBridgeAnswer loom_paging_open(uint64_t id);
LoomPagingStep loom_paging_handle(uint64_t id, uint64_t phase, uint64_t momentum, double dx, double dy, double time, bool inverted, uint8_t answer, LoomPagingFrame frame);
int64_t loom_paging_record(uint64_t id, double now, int64_t selected, double previous, double offset);
int64_t loom_paging_release(uint64_t id, double now, LoomPagingFrame frame);
LoomPagingTravel loom_paging_offset(double current, double delta, int64_t selected, int64_t count, double width);
int64_t loom_paging_target(int64_t selected, double offset, double width, double speed);

LoomBridgeAnswer loom_horizontal_open(void);
bool loom_horizontal_lookup(uint64_t id, uint64_t phase, uint64_t momentum);
LoomTurnStep loom_horizontal_turn(uint64_t id, LoomTurnInput event);
double loom_wheel_distance(double x, double y, bool precise, bool strip, double offset, double limit, bool horizontalOnly, bool passes, bool rtl, bool pager);

typedef struct { LoomBridgeAnswer plan; double anchor, velocity, finish, rest, bounce; } LoomGlideResult;
typedef struct { LoomScrollEdges track; double offset, delta, scale, now, timestamp; uint64_t phase; uint8_t action; } LoomStretchTick;
typedef struct { LoomBridgeAnswer state; double offset; } LoomStretchStep;
LoomStretchStep loom_stretch_advance(uint64_t id, LoomStretchTick tick);
bool loom_stretch_settling(uint64_t id);
LoomGlideResult loom_glide_new(double time, double anchor, double velocity, LoomScrollEdges edges, double scale, double phase, double period);
double loom_glide_offset(uint64_t id, double time);
double loom_glide_speed(uint64_t id, double time);
bool loom_glide_read(uint64_t id, double *_Nonnull times, double *_Nonnull offsets, size_t count);

typedef struct { double start, track, visible, content; } LoomScrollBar;

typedef struct { double x, y, width, height; } LoomControlRect;
double loom_scroll_clamped(double offset, double limit);
typedef struct { double value, content, length, leading, trailing; bool horizontal; } LoomScrollViewport;
double loom_scroll_turn(LoomScrollViewport view, uint8_t direction);
typedef struct { double offset; int8_t bottom; } LoomScrollPlacement;
LoomScrollPlacement loom_scroll_move(LoomScrollViewport view, double delta);
bool loom_scroll_bottom(double value, double limit);
double loom_wheel_autoscroll(bool rendered, double limit, double y, double top, double height);
LoomControlRect loom_scroll_spring(double duration);
double loom_scroll_leading(double value, double limit, bool horizontal, bool rtl, bool pager);

typedef struct { uint8_t target, momentum, delivery, phase, inertia; bool resolved, claims, needsHit; } LoomWheelRoute;
LoomWheelRoute loom_route_wheel(uint64_t phase, uint64_t momentum, bool target, bool resolved, bool coasting, bool claims, int8_t hit);
typedef struct {
    uint64_t page, owner;
    double old, presented, target, viewport, limit, over, rowOffset, duration, x1, y1, x2, y2;
    bool timed, animated, reduced, relative, layer;
} LoomScrollOrder;
typedef struct { uint64_t page, owner, number; } LoomScrollTicket;
typedef struct { LoomScrollTicket ticket, replaced; double target, moveBy; bool ignore, join, accepted, bottom; } LoomScrollDecision;
typedef struct { double offset, goal, displacement, end, delay; bool active, landed, apply, bottom; } LoomScrollFrame;
LoomScrollDecision loom_scroll_decision(LoomScrollOrder order, const uint8_t *_Nonnull key, size_t count);
LoomScrollFrame loom_scroll_install(LoomScrollTicket ticket, double before, double placed, double limit, double scale, double now);
LoomScrollFrame loom_scroll_jump_displacement(LoomScrollTicket ticket, double current, double limit);
typedef struct { double limit, fraction; bool accessible; } LoomScrollArea;
LoomScrollArea loom_scroll_area(LoomScrollViewport view, bool scroll, bool pager);
double loom_scroll_elastic(double value, double limit);
int8_t loom_scroll_settle(LoomScrollViewport view);
typedef struct { bool consumed, changed, hold, release, first; } LoomSegmentStep;
typedef struct { double distance; uint32_t instance; } LoomPageSlide;
LoomSegmentStep loom_segment_turn(uint64_t page, double x, double y, LoomPageSlide slide, uint64_t phase, uint64_t momentum, double dx, double dy, bool shift, bool continuing);
uint64_t loom_wheel_handler(uint64_t page, double x, double y, LoomPageSlide slide);
typedef struct { double distance; int32_t direction; bool probe, keep, consumed; } LoomViewSwipeStep;
LoomViewSwipeStep loom_view_swipe(uint64_t phase, double dx, double dy, double distance, bool active, bool enabled, bool rtl);
uint64_t loom_pinch_handler(uint64_t page, double x, double y, bool rotate, LoomPageSlide slide);
uint64_t loom_swipe_target(uint64_t page, double x, double y, bool row, LoomPageSlide slide);
bool loom_wheel_blocked(uint64_t page, double x, double y, bool paging, LoomPageSlide slide);
intptr_t loom_wheel_hit(uint64_t page, double x, double y, bool horizontal, bool bounce, LoomPageSlide slide);
LoomControlRect loom_scroll_frame(uint64_t page, uint32_t scroll, LoomPageSlide slide);
typedef struct { double offset, recovery; bool handled, stop; } LoomEditorScroll;
LoomEditorScroll loom_editor_wheel(uint64_t id, double offset, double limit, double delta, uint64_t phase, uint64_t momentum, bool bouncing);
double loom_course_time(uint64_t id, double from, double v, double top, double bottom, double height, double now);
typedef struct { double time, x, y, scale, opacity; } LoomPathFrame;
typedef struct { size_t count; bool scales, fades; } LoomPathRun;
LoomPathFrame loom_path_at(const double *_Nonnull stops, size_t length, double at);
LoomPathRun loom_path_run(const double *_Nonnull stops, size_t length, double base, const double *_Nonnull times, const double *_Nonnull offsets, size_t count, LoomPathFrame *_Nonnull out);
LoomBridgeAnswer loom_follow_samples(const double *_Nonnull times, const double *_Nonnull offsets, size_t count, double origin, const double *_Nonnull kinks, size_t length);
double loom_slide_delta(double current, double x, double y, bool horizontal, double anchor, double top, double leading);
double loom_slide_request(double distance, double bounce);
double loom_slide_adopt(double offset, double overscroll, bool vertical);
uint8_t loom_scroll_event(uint8_t phase, bool vertical, bool follows, bool current, double offset, double previous);
typedef struct { double value, remaining; bool active; } LoomLiveFlight;
LoomLiveFlight loom_scroll_displayed(double old, double residual, double start, double duration, double now);
intptr_t loom_scroll_instance(uint64_t page, const uint8_t *_Nonnull id, size_t count, bool named);
typedef struct { double edge; intptr_t scroll; uint64_t identity; double offset; bool sticks_to_bottom, taken; } LoomScrollJump;
LoomScrollJump loom_scroll_enqueue(uint64_t page, const uint8_t *_Nonnull id, size_t count, uint8_t kind, const uint8_t *_Nonnull anchor, size_t length, double value, bool animated, double duration, bool queues);
#endif
