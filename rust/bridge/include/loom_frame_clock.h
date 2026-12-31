#ifndef LOOM_FRAME_CLOCK_H
#define LOOM_FRAME_CLOCK_H

#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct {
    uint64_t handle;
    size_t id, index, count;
    double interval;
    bool fast, changed;
} LoomClockSubscription;
typedef struct { size_t index, id; double dt; bool fast, due; } LoomClockStep;
typedef struct { double time; bool valid; } LoomClockDeadline;
LoomClockSubscription loom_clock_subscription(uint64_t handle, bool adding, size_t id, double fps, bool fast, bool started, double time, bool untrusted);
LoomClockDeadline loom_clock_time(uint64_t handle, double time, bool reset, bool started, bool pause);
void loom_clock_bracket(uint64_t handle, bool begin);
LoomClockStep loom_clock_due(uint64_t handle, double now, size_t start, bool bracketed);

typedef struct {
    int64_t divisor, transitions;
    uint8_t reason;
    double recovery_delay, level, trend, peak;
    uint64_t late, missed, overrun, overdue, hot;
    int64_t observed, projected_run;
    double last, changed_at;
    uint8_t stepped_up;
    double warm_since, recovery_since;
    int64_t recovery_count, recovery_warm, probe;
} LoomPacer;

LoomPacer loom_pacer_new(void);
void loom_pacer_resume(LoomPacer *_Nonnull state, double now);
bool loom_pacer_step(LoomPacer *_Nonnull state, double timestamp, double period, double end, double work, double native_period);

typedef struct { float minimum, maximum, preferred; bool valid; } LoomRateChoice;
typedef struct { bool pending, queueHost, queueDelivery, scheduleDrain, drainNow, bracketTick, topLevel, bracketFrame; } LoomCommit;
LoomCommit loom_clock_commit(bool batching, bool inside, bool frame, bool host, bool delivery, bool scheduled, bool stepped);
typedef struct { LoomRateChoice choice; double timer; int64_t divisor; float nativeRate; bool pace; double shared; } LoomClockSchedule;
LoomClockSchedule loom_clock_schedule(float screen, float cap, float threshold, bool automatic, double rate, bool capped, int64_t divisor, bool fast, const double *_Nonnull intervals, size_t count, bool low_power, bool scroll);
typedef struct { intptr_t rate; double refresh, period, beat, target, stepped; } LoomClockWindow;
typedef struct { float minimum, maximum, preferred; double made, last, target, timestamp; bool due, changed; } LoomClockLink;
typedef struct { double wait, grace, patience; bool changed; } LoomClockFrame;
LoomClockFrame loom_clock_window(LoomClockWindow *_Nonnull state, LoomClockLink *_Nonnull links, size_t count, double time, double refresh, bool drawn);

typedef struct { double duration, delay, stiffness, damping; } LoomSpringResponse;
LoomSpringResponse loom_clock_spring(double response, double bounce, double delay);
double loom_clock_settling(double mass, double stiffness, double damping);
double loom_clock_settling_duration(double mass, double stiffness, double damping);
double loom_clock_bezier(double a, double b, double c, double d, double progress);
double loom_clock_residual(double mass, double stiffness, double damping, double velocity, double time);
double loom_clock_spring_progress(double mass, double stiffness, double damping, double span, double duration, double time);
typedef struct { double x, y, width, height; bool starts, moves, changesHeight, changesWidth; } LoomResidualShift;
LoomResidualShift loom_residual_motion(double fx, double fy, double tx, double ty, double ow, double oh, double nw, double nh);
LoomResidualShift loom_residual_fold(LoomResidualShift motion, uint8_t side, double first, double second, double left);
double loom_residual_elapsed(double begin, double now);
bool loom_residual_disturbs(const uint8_t *path, size_t length);
double loom_clock_preset(uint8_t preset, double duration, double time);

typedef struct { LoomControlRect screen; intptr_t width, height; } LoomModalCapture;
LoomModalCapture loom_modal_capture(LoomControlRect rect, bool known, double height, double scale);
bool loom_modal_blank(const uint8_t *_Nonnull pixels, size_t count, intptr_t width, intptr_t height, intptr_t stride, uint8_t threshold);


typedef struct { bool here, shown, closing, blocks, attached, full, blur, setsBlur; double alpha; } LoomModalMember;
typedef struct { intptr_t top, blur, dimmed; } LoomModalOrder;
LoomModalOrder loom_modal_order(LoomModalMember *_Nonnull members, size_t count, intptr_t changing, bool closing);

typedef struct { double width, height; } LoomModalSize;
typedef struct { double x, y; } LoomModalPoint;
typedef struct {
    double radius, controlRadius, border, alpha, shadow;
    uint8_t corners;
    bool hasControl;
} LoomModalStyle;
typedef struct {
    double fraction;
    LoomControlRect box;
    double radius, corners[4], shadowOpacity, borderWidth, backgroundOpacity, dimOpacity;
    LoomModalSize control;
    double controlOpacity;
    LoomModalPoint position;
    LoomModalSize content;
    double contentScale, contentOpacity;
    LoomModalPoint offset;
    bool landed, valid;
} LoomModalFrame;
typedef struct { bool restore, show, remove, outdated; } LoomModalEnding;
typedef struct { LoomModalFrame frame; LoomModalEnding finish; bool completed; } LoomModalTick;
typedef struct { double duration; size_t count; uint64_t generation; } LoomModalTrack;
typedef struct { LoomControlRect frame, viewport; LoomModalPoint origin, unit; bool live; } LoomModalLanding;
typedef struct { LoomBridgeAnswer answer; LoomModalTrack track; } LoomModalStart;

LoomControlRect loom_modal_displayed(LoomControlRect bounds, LoomModalSize layer, LoomModalPoint anchor, double a, double b, double c, double d, double tx, double ty);
LoomModalStart loom_modal_player(LoomModalStyle style, LoomControlRect control, LoomControlRect modal, bool opening, LoomControlRect start, bool starting, LoomModalSize size, LoomModalPoint anchor, LoomModalLanding landing, bool reduced, bool keyframes, double scale, LoomModalFrame *_Nonnull frames, size_t capacity);
LoomModalTrack loom_modal_redirect(uint64_t id, LoomControlRect modal, LoomModalSize size, double now, double scale, double shadow, LoomModalFrame *_Nonnull frames, size_t capacity);
LoomModalTick loom_modal_advance(uint64_t id, double now, double shadow);
LoomModalEnding loom_modal_end(uint64_t id, uint64_t generation, bool cancelled);


size_t loom_text_path_frames(LoomVectorTextPath input, bool animated);

#endif
