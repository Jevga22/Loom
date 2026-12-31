#ifndef LOOM_NAVIGATION_H
#define LOOM_NAVIGATION_H
#include "loom_scroll.h"

typedef struct { double width, exitX, leading, trailing, depth; } LoomStageInput;
typedef struct { double keep, inset; bool full; } LoomRouteInput;
typedef struct { double from, to, duration, offset; bool accepted, run, stop; } LoomStageUpdate;
typedef struct { double travel; uint64_t turn; bool slide, stop; } LoomHeaderDeparture;
LoomStageUpdate loom_nav_slide(double model, double target, bool layer, bool running, double shown, double duration, bool animated);
LoomStageUpdate loom_nav_fade(float model, float target, bool layer, bool running, double shown, double duration, bool animated);
LoomHeaderDeparture loom_nav_header_departure(uint64_t id, double top, double height, bool animated, double duration, bool layer);
bool loom_nav_header_done(uint64_t id, uint64_t turn);

typedef struct { bool animated, clears, shows_default, immediate, always, primary, main, requested; uint8_t style; } LoomStackPush;
typedef struct { uint64_t show, drop_after; size_t count; uint8_t style, release; bool empty_back; } LoomStackOutcome;
typedef struct { bool current, left; uint8_t departure; } LoomStackFinish;
typedef struct { LoomStageInput stage; LoomRouteInput incoming, outgoing; double base, section, shift, from, finger; bool push, attached; } LoomStackChange;
typedef struct { uint64_t turn; double incoming_from, incoming_to, outgoing_from, outgoing_to, duration, fade_duration; float incoming_backdrop, outgoing_backdrop, alpha; bool fades_incoming, parks_first; } LoomStackPlan;
typedef struct { double active, previous, travelled, active_rest, previous_rest; float opacity; bool covers; } LoomStackSwipe;
void loom_stack_free(uint64_t stack);
LoomStackOutcome loom_stack_insert(uint64_t stack, uint64_t screen, intptr_t index, uint64_t *_Nullable screens, size_t capacity);
LoomStackOutcome loom_stack_remove(uint64_t stack, uint64_t screen, uint64_t root, bool up_next, uint64_t *_Nullable screens, size_t capacity);
LoomStackOutcome loom_stack_keep(uint64_t stack, size_t count, uint64_t *_Nullable screens, size_t capacity);
LoomStackOutcome loom_stack_push(uint64_t stack, uint64_t screen, uint64_t root, LoomStackPush push, uint64_t *_Nullable screens, size_t capacity);
LoomStackOutcome loom_stack_back(uint64_t stack, uint8_t style, uint64_t default_empty, bool animated, bool main, bool always, bool forced, uint64_t *_Nullable screens, size_t capacity);
uint64_t loom_stack_lock(uint64_t stack, bool locked);
LoomStackPlan loom_stack_plan(uint64_t stack, uint64_t screen, LoomStackChange input);
LoomStackFinish loom_stack_finish(uint64_t stack, uint64_t turn, bool animated, bool keeps, bool previous_keeps);
bool loom_stack_unlock(uint64_t stack, uint64_t turn);
LoomStackSwipe loom_stack_swipe(LoomStageInput stage, LoomRouteInput active, LoomRouteInput previous, double shift, double delta);
typedef struct { LoomControlRect rect; double offset, keep; } LoomPagePlacement;
typedef struct { double width, height, host, inset, overflow, left, top, right, bottom, requested, reserve, bar; bool behind, absorbs, full, resize, show, swipe, update, tied; } LoomPageLayoutInput;
typedef struct { double leading, trailing, headerX, width; } LoomHeaderColumns;
typedef struct { double distance, velocity, time, finger; uint8_t phase; bool back, moved, starts; } LoomSwipeUpdate;
LoomPagePlacement loom_nav_frame(LoomPageLayoutInput input);
LoomHeaderColumns loom_nav_columns(double width, double leading, double trailing, double keep, bool rtl, double own, double host, bool reserved, bool hosted);
LoomSwipeUpdate loom_nav_advance(LoomSwipeUpdate swipe, uint64_t event, double x, double y, double time, bool inverted, bool rtl, double width, bool flings);
uint8_t loom_nav_swipe(bool back, uint8_t phase, uint8_t previous, bool answer);
double loom_nav_settle(LoomSwipeUpdate swipe, double distance);
typedef struct { double reserved, bottom, top, overflow; bool returns; } LoomHeaderStep;
LoomHeaderStep loom_nav_header(double reserved, double bottom, double height, double realHeight, uint64_t id);
typedef struct { double duration, fade, span, opacity, scale; bool zoom; } LoomFlightDropLook;
LoomFlightDropLook loom_flight_drop(double scale, double duration, double fade, bool spring, double elapsed);

#endif
