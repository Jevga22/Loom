#ifndef LOOM_EDITOR_SELECTION_H
#define LOOM_EDITOR_SELECTION_H

#include "loom_bridge.h"

typedef struct { size_t start, end; double leading, trailing; uint8_t rtl; } LoomCaretLetter;
typedef struct { size_t index; double x; } LoomCaretLocation;

LoomBridgeAnswer loom_caret_line(const LoomCaretLetter *_Nonnull letters, size_t count, bool rtl, bool continued, LoomCaretLocation *_Nonnull locations, size_t capacity);
LoomCaretLocation loom_caret_place(uint64_t line, size_t unit);
LoomCaretLocation loom_caret_stop(uint64_t line, size_t unit, double x, bool right);

#define LOOM_MOTION_CHARACTER 1u
#define LOOM_MOTION_VERTICAL 2u
#define LOOM_MOTION_WORD 3u
#define LOOM_MOTION_LINE 4u
#define LOOM_MOTION_PARAGRAPH 5u
#define LOOM_MOTION_PARAGRAPH_STEP 6u
#define LOOM_MOTION_PARAGRAPH_FORWARD 7u
#define LOOM_MOTION_DOCUMENT 8u

typedef struct { uint32_t kind; bool forward, visual, page, extending; } LoomEditorMotion;
typedef struct { size_t origin; bool forward, collapse; } LoomEditorDirection;
typedef struct { size_t index; bool upstream; } LoomEditorCaret;
typedef struct { double x, y; } LoomEditorGoal;

LoomEditorMotion loom_editor_motion(const char *_Nonnull selector, size_t length);
LoomEditorDirection loom_editor_direction(size_t anchor, size_t head, bool positive, bool rtl, bool extending);
LoomEditorCaret loom_editor_line_end(size_t limit, size_t trailing, size_t length);
LoomEditorGoal loom_editor_vertical(double x, double y, double height, bool has_goal, double goal_x, double goal_y,
                                    bool down, bool page, double used_height, double visible_height, double line_height);

#endif
