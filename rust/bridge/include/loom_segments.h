#ifndef LOOM_SEGMENTS_H
#define LOOM_SEGMENTS_H
#include "loom_scroll.h"
#include "loom_vectors.h"

typedef struct { double width, height, customHeight, minimum, inset, selection; bool compact, custom, overlapping, rightToLeft, fillsHeight; } LoomSegmentsLook;

double loom_segments_height(LoomSegmentsLook look);
void loom_segments_widths(LoomSegmentsLook look, double *_Nullable widths, size_t count);
double loom_segments_maximum(LoomSegmentsLook look, const double *_Nullable labels, size_t count);
size_t loom_segments_slots(LoomSegmentsLook look, const double *_Nullable labels, size_t count, double offset, LoomControlRect *_Nullable slots, size_t length);
intptr_t loom_segments_hit(LoomSegmentsLook look, double x, const LoomControlRect *_Nullable slots, size_t count);
LoomControlRect loom_segments_label(LoomSegmentsLook look, LoomVectorPoint size, LoomControlRect slot, double scale);
LoomControlRect loom_segments_text(LoomSegmentsLook look, LoomVectorPoint size, LoomVectorPoint label, double scale);
LoomControlRect loom_segments_icon(LoomSegmentsLook look, intptr_t index, double textWidth, LoomVectorPoint label, double scale);
bool loom_segments_fit(double *_Nullable widths, size_t count, double space, double allowance);
LoomControlRect loom_segments_selection(double position, const LoomControlRect *_Nullable slots, size_t count);
double loom_segments_position(double x, const LoomControlRect *_Nullable slots, size_t count);

typedef struct { intptr_t index; double followed, offset, position, settles, viewport; LoomVectorPoint start; intptr_t pressed; double origin, drag; bool selected, follows, shown, lifted, fitted, held, scrolls, moved; } LoomSegmentsRecord;
typedef struct { LoomSegmentsRecord state; double value; int8_t kind; bool flag, answer; } LoomSegmentsStep;
typedef struct { LoomSegmentsStep step; intptr_t index; bool picked, changed; } LoomSegmentsPicked;

LoomSegmentsStep loom_segments_follow(LoomSegmentsRecord state, bool changed, bool overlapping, intptr_t index, bool hasIndex, intptr_t titles, intptr_t shown);
LoomSegmentsStep loom_segments_apply(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, intptr_t index, bool hasIndex, double position, bool hasPosition, intptr_t titles, bool resets, bool clears);
LoomSegmentsStep loom_segments_reveal(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, double position);
LoomSegmentsStep loom_segments_scroll(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, double offset);
LoomSegmentsStep loom_segments_viewport(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count);
LoomSegmentsStep loom_segments_select(LoomSegmentsRecord state, LoomSegmentsLook look, double spring, double position, bool animated, double now, bool reduceMotion);
LoomSegmentsStep loom_segments_press(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, LoomVectorPoint point, LoomControlRect *_Nullable slots, size_t length);
LoomSegmentsStep loom_segments_lift(LoomSegmentsRecord state, bool permitted);
LoomSegmentsStep loom_segments_drag(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, const LoomControlRect *_Nullable slots, size_t length, LoomVectorPoint point);
LoomSegmentsPicked loom_segments_release(LoomSegmentsRecord state, LoomSegmentsLook look, const double *_Nullable labels, size_t count, const LoomControlRect *_Nullable slots, size_t length, LoomVectorPoint point);
LoomSegmentsStep loom_segments_cancel(LoomSegmentsRecord state);

#endif
