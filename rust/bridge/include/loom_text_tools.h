#ifndef LOOM_TEXT_TOOLS_H
#define LOOM_TEXT_TOOLS_H

#include "loom_bridge.h"
#include "loom_text_checking.h"

const char *_Nullable loom_editor_command(bool mac, bool windows, uint16_t code, uint8_t letter, uint32_t flags);
typedef struct { uint8_t command; const char *_Nullable key; } LoomFieldKey;
LoomFieldKey loom_field_key(const char *_Nonnull selector, size_t length);

typedef struct { intptr_t start, length, base, font, kern, ink, strike, underline; } LoomSpanFields;
size_t loom_span_plan(intptr_t length, const LoomSpanFields *_Nonnull marks, size_t count, LoomSpanFields *_Nonnull output, size_t capacity);

intptr_t loom_text_glyph_count(const uint8_t *_Nonnull text, size_t length);
size_t loom_text_link_batch(const uint8_t *_Nullable text, size_t length, uint32_t kinds, const uint32_t *_Nullable system, size_t known, uint32_t *_Nonnull answer, size_t count);

typedef struct { bool copy, move, generic; } LoomDropOffer;
typedef struct { bool copy, move, remove; } LoomDragOffer;
typedef struct {
    size_t destination, source, start, length;
    bool grouped, erase, restore, finished, accepted;
} LoomDropTransfer;
LoomDragOffer loom_drag_offer(bool within, bool editable);
typedef struct { bool caret; uint8_t action; } LoomDropHover;
LoomDropHover loom_drop_hover(size_t index, intptr_t start, size_t count, bool same, LoomDropOffer offer, bool local, uint32_t flags);
bool loom_drop_removed(intptr_t start, size_t count, bool moved, size_t length);
typedef struct {
    intptr_t anchor, head, caret, press;
    LoomCheckingRange marked, saved, dragged, pending, replacement;
} LoomEditorPositions;
LoomEditorPositions loom_editor_follow(LoomEditorPositions positions, intptr_t delta, intptr_t length, intptr_t original, bool external);
LoomDropTransfer loom_drop_begin(size_t index, intptr_t start, size_t count, bool same, bool moving, size_t length);
LoomDropTransfer loom_drop_reply(LoomDropTransfer step, bool accepted);
bool loom_text_service(bool sends, bool send_ok, bool returns, bool return_ok, bool selected, bool editable);

typedef struct { uint32_t value; bool opens, closes; } LoomBreakScalar;
typedef struct { double lower, upper; } LoomClusterWidths;
typedef struct { intptr_t end, level, paragraph; } LoomBidiPart;
typedef struct {
    intptr_t location, length;
    double advance;
    bool hasColor;
} LoomLabelLetter;
typedef struct { intptr_t end, style; } LoomLabelSpan;
typedef struct {
    double ascent, descent, leading, gap;
    intptr_t alike;
    bool attached, token;
} LoomLabelLook;
typedef struct { uint64_t id; size_t seam; bool tabs; } LoomLabelText;
LoomLabelText loom_label_open(uint64_t earlier, intptr_t offset, size_t same, size_t first, const uint16_t *_Nullable units, size_t length,
                              const LoomLabelLetter *_Nullable letters, size_t count, const LoomLabelSpan *_Nullable spans, size_t spanCount,
                              const LoomLabelLook *_Nullable looks, size_t lookCount, const intptr_t *_Nullable breaks, size_t total,
                              const LoomBreakScalar *_Nullable fallback, size_t scalars, const LoomBidiPart *_Nullable parts, size_t readings);
typedef struct {
    double size, kern;
    bool design, name, style, markdown, truncation, sized;
} LoomTextFontInfo;
size_t loom_text_span_font(const uint8_t *_Nonnull data, size_t count, bool scalar, uint32_t *_Nonnull out, size_t length);
typedef struct { size_t clusters, lines, ink, spans; } LoomTextLimits;
typedef struct { double x, y, width, height; } LoomTextInkBounds;
typedef struct { bool drawing, rounded, shape; } LoomTextMeasurement;
LoomTextLimits loom_text_limits(void);
double loom_text_ink_scale(double scale);
double loom_text_width(double width);
int64_t loom_text_limit(int64_t count);
LoomTextInkBounds loom_text_outline(double x, double y, double width, double height, double scale);
LoomTextMeasurement loom_text_measurement(const char *_Nonnull key, size_t length, bool spans, bool rendered);
double loom_text_answer_width(LoomTextMeasurement plan, double width, double height, int64_t lines);
double loom_text_font_size(double n);
LoomTextFontInfo loom_text_font(double n, double kern, size_t name, size_t style, size_t markdown, const uint8_t *_Nonnull design, size_t d, const uint8_t *_Nonnull truncation, size_t t);
LoomBridgeAnswer loom_text_feature_tags(uint64_t reserved, const uint8_t *_Nonnull data, size_t count);
LoomBridgeAnswer loom_text_weights(uint64_t options, const uint8_t *_Nonnull data, size_t count);

typedef struct {
    intptr_t location, length, style, logical;
    double x, advance;
    bool isRightToLeft, isToken, hasColor;
} LoomPlacedGlyph;
typedef struct { double width, trailing; intptr_t kept; bool containsRTL, startsRTL, ordered, readsRTL; } LoomLabelMetrics;
typedef struct { LoomLabelMetrics line; size_t first, count; intptr_t length; size_t end; bool reshape; LoomClusterWidths keeps; } LoomLabelLine;
typedef struct {
    intptr_t start;
    double width;
    intptr_t count, covered;
    size_t limit;
    bool wraps, exact, reshaped;
} LoomLineQuestion;
typedef struct { intptr_t location, length; double min, max; bool isRightToLeft, isToken; } LoomLabelRun;
typedef struct {
    intptr_t location, length;
    double width, trailing, ascent, descent, leading, x, y;
    intptr_t cutStart, cutEnd, logical;
    size_t glyphs, runs;
    bool containsRTL, startsRTL, isCut;
    uint8_t truncation;
    double room;
} LoomLabelRow;
LoomLabelLine loom_label_line(uint64_t text, LoomLineQuestion question, const LoomLabelLetter *_Nullable letters, size_t count,
                              LoomLabelRow *_Nullable row, LoomPlacedGlyph *_Nullable placed, size_t places,
                              LoomLabelRun *_Nullable runs, size_t room);

typedef struct { intptr_t limit; uint8_t mode; bool wraps; } LoomLabelStack;
typedef struct {
    intptr_t endsAt;
    uint32_t end;
    bool composes;
    double advance, first, ltr, rtl;
    intptr_t containsAt;
    bool skipLeading;
} LoomLabelStacking;

typedef struct {
    intptr_t start, length;
    double width, height, spacing, lift;
    LoomLabelStack stack;
    uint8_t alignment, truncation;
} LoomLabelAsk;
#ifdef __APPLE__
#include <TargetConditionals.h>
#if TARGET_OS_OSX
#include <CoreFoundation/CoreFoundation.h>
typedef struct { LoomLabelAsk label; bool exact, hardBreaks, prose; } LoomStackedAsk;
typedef struct { double width; bool truncated; LoomLabelStacking stacking; } LoomStacked;
CFArrayRef _Nullable loom_label_stacked(CFAttributedStringRef _Nonnull text, CFStringRef _Nonnull ellipsis, CFStringRef _Nonnull filler,
                                       CFDictionaryRef _Nonnull attributes, CFStringRef _Nonnull fontKey, CFTypeRef _Nonnull font,
                                       CFStringRef _Nullable tokenKey, CFTypeRef _Nullable tokenValue,
                                       CFStringRef _Nullable colourKey, CFArrayRef _Nullable colours, const intptr_t *_Nullable starts,
                                       size_t count, LoomStackedAsk ask, LoomStacked *_Nonnull found) CF_RETURNS_RETAINED;
#endif
#endif
typedef struct { uint64_t id; intptr_t start, length; } LoomLabelMark;
typedef struct {
    double width, height;
    size_t lines, glyphs, runs;
    intptr_t wantedStart, wantedLength, markAt;
    bool laid, truncated, wantsMark, markStyled, isShort;
} LoomLabelLay;
LoomLabelLay loom_label_lay(uint64_t text, LoomLabelAsk ask, LoomLabelMark mark, intptr_t wantedStart, intptr_t wantedLength,
                            const LoomLabelLetter *_Nullable letters, size_t count, LoomLabelRow *_Nullable rows, size_t rowRoom,
                            LoomPlacedGlyph *_Nullable placed, size_t places, LoomLabelRun *_Nullable runs, size_t runRoom);
typedef struct {
    intptr_t start, length, id;
    double padding, trailing, header, headerWidth;
    bool measured;
} LoomLayoutBlock;
typedef struct {
    intptr_t length, limit;
    double width, lineHeight, spacing, lift, offset, flush, cutWidth, cutHeight;
    bool leadingCut, hasCut, quote, clips, textView;
} LoomBlockOptions;
typedef struct {
    intptr_t index, start, length;
    double y, width, height;
} LoomBlockBackdrop;
typedef struct {
    intptr_t start, index;
    double baseline, leading, room, extra, minimum;
    bool opens, fit, skipBreak;
} LoomBlockSlot;
typedef struct {
    LoomBlockSlot slot;
    LoomBlockBackdrop backdrop;
    intptr_t rows;
    double width, height, inset, boxWidth, lineWidth, flush;
    bool ordered, changed, merged, done, truncated;
} LoomBlockFlow;
LoomBlockFlow loom_block_begin(LoomBlockOptions options, const LoomLayoutBlock *_Nonnull blocks, size_t count);
bool loom_block_advance(LoomBlockFlow *_Nonnull flow, LoomBlockOptions options, const LoomLayoutBlock *_Nonnull blocks,
                        size_t count, intptr_t length, double width, bool rtl);

typedef struct { double primary, secondary; } LoomLabelCaret;
typedef struct { double min, max; bool found; } LoomLabelExtent;
typedef struct { intptr_t character, location; bool found; } LoomLabelHit;
bool loom_glyph_plain(uint16_t unit);
bool loom_glyph_reuse(const char *_Nonnull text, size_t length, const intptr_t *_Nonnull borders, size_t count);
typedef struct {
    intptr_t start, length;
    double room;
    uint64_t mark;
    intptr_t markStart, markLength;
    uint8_t truncation;
    bool cut;
} LoomLineName;
typedef struct { LoomLineName line; intptr_t location, length; bool ink; } LoomSpotAsk;
typedef struct { LoomLabelCaret from, to; LoomLabelExtent extent; } LoomLabelSpot;
bool loom_label_spots(uint64_t text, const LoomSpotAsk *_Nullable asks, LoomLabelSpot *_Nullable spots, size_t count);
LoomLabelHit loom_label_character(uint64_t text, LoomLineName line, double x, intptr_t fallback);

#define LOOM_TEXT_SAVE 1u
#define LOOM_TEXT_CONFIGURE 2u
#define LOOM_TEXT_SELECT 3u
#define LOOM_TEXT_QUOTES 4u
#define LOOM_TEXT_BACKGROUNDS 5u
#define LOOM_TEXT_HOST 6u
#define LOOM_TEXT_INSIDE 7u
#define LOOM_TEXT_OUTSIDE 8u
#define LOOM_TEXT_LINES 9u
#define LOOM_TEXT_STRIKES 10u
#define LOOM_TEXT_UNDERLINES 11u
#define LOOM_TEXT_RESTORE 12u
#define LOOM_TEXT_IMAGES 13u
#define LOOM_TEXT_STEP_LIMIT 12

typedef struct {
    bool hosted, isolated, selection, quotes, backgrounds, spoilers, shown, only, piece, strikes, underlined, images;
} LoomTextPaint;

#define LOOM_TEXT_SKIP 0u
#define LOOM_TEXT_LINE 1u
#define LOOM_TEXT_RUNS 2u
#define LOOM_TEXT_COLOR 3u
#define LOOM_TEXT_SPLIT 4u
#define LOOM_TEXT_RECOLOR 5u
typedef struct { size_t start, length; } LoomPaintRange;
typedef struct {
    LoomPaintRange span;
    double top, bottom, min_y, max_y;
    bool drifts, truncated, recolor, native_inks;
} LoomPaintLine;
typedef struct { uint32_t mode; intptr_t index; bool save; } LoomLinePaint;
size_t loom_text_steps(LoomTextPaint paint, uint32_t *_Nonnull steps, size_t capacity, const LoomPaintLine *_Nonnull lines, size_t count, const LoomPaintRange *_Nonnull colors, size_t inks, LoomLinePaint *_Nonnull ops);
typedef struct { double x, y, width, height; } LoomPaintBounds;
LoomPaintBounds loom_inline_band(double left, double right, double ascent, double descent, double x, double y, bool emoji, double height, bool fixed, double font_height);
LoomPaintBounds loom_text_image_place(LoomPaintBounds frame, size_t width, size_t height, double image_scale, double scale, bool shown, bool only, bool spoiler);

typedef struct { bool live, visible, background, attached; } LoomTextPlayback;
LoomTextPlayback loom_text_playback(bool visible, bool foreground, bool covered, bool background, size_t hosts);
typedef struct { double since; intptr_t budget; bool held, changed; } LoomTextStart;
LoomTextStart loom_text_start(bool playing, bool playable, bool leaves, double since, double now, double dwell, intptr_t budget);

typedef struct { int64_t index; double x, advance; } LoomPieceGlyph;
typedef struct { size_t start, end; double left, right; } LoomPieceSpan;
size_t loom_text_piece_spans(const LoomPieceGlyph *_Nonnull glyphs, size_t count, int64_t start, int64_t end, bool slabs, bool token, double edge, LoomPieceSpan *_Nonnull spans);
typedef struct { double x, y, width, height; } LoomPieceClip;
LoomPieceClip loom_text_piece_clip(double left, double right, double edge, double origin, double scale, double offset, double inverse, bool underline, double y, double height);

typedef struct { size_t start, inserted, anchor, selected; } LoomHistoryEdit;
typedef struct {
    uint64_t stack, action, discarded;
    size_t released, level;
    bool applying, undo, redo;
    LoomHistoryEdit edit;
    uint64_t text;
    size_t bytes;
} LoomHistoryState;
typedef struct { size_t end; bool typing, deleting; } LoomEditRun;
typedef struct { LoomEditRun run; bool begin, finish; } LoomEditStep;
LoomEditStep loom_history_edit(LoomEditRun run, uint8_t kind, size_t start, size_t length, size_t inserted);
LoomHistoryState loom_history_group(uint64_t id, size_t limit, bool begin);
LoomHistoryState loom_history_add(uint64_t id, size_t limit, uint64_t owner, uint64_t action, LoomHistoryEdit edit,
                                  const char *_Nullable text, size_t bytes, const size_t *_Nonnull runs, size_t count);
LoomHistoryState loom_history_remove(uint64_t id, uint64_t owner);
LoomHistoryState loom_history_next(uint64_t id, bool undo);

typedef struct { size_t old_start, old_end, new_start, new_end; } LoomTextWindow;

LoomTextWindow loom_text_commit_window(const uint16_t *_Nonnull old, size_t old_count, const uint16_t *_Nonnull next, size_t new_count, size_t start, size_t length);
LoomTextWindow loom_text_mark_ranges(size_t total, intptr_t start, intptr_t length, size_t fallback, size_t count,
                                    size_t inserted, intptr_t clause, intptr_t span);

typedef struct { size_t start, end; double x, baseline, ascent, descent; bool mixed; } LoomTextMorphLine;
typedef struct { size_t width, height; double scale, outset_x, outset_y; } LoomTextMorphRaster;
typedef struct { size_t old_units, new_units, old_lines, new_lines; bool keeps_lines; } LoomTextMorphSize;
typedef struct { LoomTextWindow redrawn, lines; bool whole; } LoomTextMorphEdit;
typedef struct { size_t unit, line; double x, y, width, height; int64_t style; } LoomTextMorphLetter;
typedef struct { double x, y, scale, opacity; } LoomTextMorphPose;
// One layer of a morph. group: 0 leaving, 1 moving, 2 entering. picture: 0 old letters, 1 new letters, 2 old text,
// 3 new text, 4 a fill behind, 5 a fill in front; fill is the number of that fill. eases is false when the animation of the view moves it.
typedef struct {
    uint32_t group, picture;
    size_t fill;
    double x, y, width, height;
    double part_x, part_y, part_width, part_height;
    LoomTextMorphPose from, to;
    bool eases;
    double travel, travel_delay, fade, fade_delay;
} LoomTextMorphLayer;
typedef struct { double x, y, width, height, part_x, part_y, part_width, part_height; } LoomTextMorphCell;
typedef struct { bool next, behind; double x, y, width, height; } LoomTextMorphFill;
typedef struct {
    size_t old_units, new_units, old_letters, new_letters;
    LoomTextWindow window;
    uint32_t mode;
    double x, y, duration, delay;
    bool recolors, curved, springs;
} LoomTextMorphChange;
typedef struct { size_t count; double total, blur_out, blur_in; size_t moved, removed, inserted, lines; } LoomTextMorphPlan;

bool loom_page_text_slides(uint64_t id, uint32_t instance);
LoomTextMorphEdit loom_text_morph_edit(const uint16_t *_Nonnull units, size_t count, const LoomTextMorphLine *_Nonnull lines, size_t line_count, LoomTextMorphSize size);
LoomTextMorphPlan loom_text_morph_tracks(const uint16_t *_Nonnull units, size_t count, const LoomTextMorphLine *_Nonnull lines, size_t line_count, const double *_Nonnull carets, size_t caret_count,
                                         LoomTextMorphSize size, LoomTextMorphRaster old, LoomTextMorphRaster next, const LoomTextMorphLetter *_Nonnull letters, size_t letter_count,
                                         const LoomTextMorphCell *_Nonnull cells, size_t cell_count, const LoomTextMorphFill *_Nonnull fills, size_t fill_count, bool old_hosted,
                                         LoomTextMorphChange change, LoomTextMorphLayer *_Nonnull output, size_t capacity);

LoomBridgeAnswer loom_field_text_runs(const uint8_t *_Nullable text, size_t length, const int64_t *_Nullable starts, size_t count, const int64_t *_Nullable backwards, size_t backwards_count);

typedef struct { size_t start, end; bool updateTyping; } LoomEditorSelection;
size_t loom_editor_guess_count(size_t count);
size_t loom_editor_run_end(size_t start, size_t prefix);
typedef enum {
    LOOM_EDITOR_PASS, LOOM_EDITOR_DENY, LOOM_EDITOR_ALLOW, LOOM_EDITOR_PASTE, LOOM_EDITOR_UNDO, LOOM_EDITOR_REDO, LOOM_EDITOR_SPEAKING
} LoomEditorPermission;
typedef enum {
    LOOM_CHECK_OTHER, LOOM_CHECK_NEXT, LOOM_CHECK_PANEL, LOOM_CHECK_IGNORE, LOOM_CHECK_LEARN, LOOM_CHECK_CHANGE,
    LOOM_CHECK_SPELLING, LOOM_CHECK_GRAMMAR, LOOM_CHECK_CORRECTION, LOOM_CHECK_QUOTES, LOOM_CHECK_DASHES,
    LOOM_CHECK_REPLACEMENT, LOOM_CHECK_SMART, LOOM_CHECK_LINKS, LOOM_CHECK_DETECTORS
} LoomEditorChecking;
typedef struct { LoomEditorPermission permission; LoomEditorChecking checking; } LoomEditorDecision;
LoomEditorDecision loom_editor_decide(const char *_Nonnull name, size_t length, bool editable, size_t textLength, bool selected);
bool loom_editor_valid_lookup(const uint8_t *_Nullable text, size_t length);
size_t loom_editor_replacement_order(const size_t *_Nullable pairs, size_t count, size_t scopeStart, size_t scopeLength, uint32_t *_Nullable out);
LoomEditorSelection loom_editor_selection(size_t initialStart, size_t initialLength, size_t scopeStart, size_t scopeLength, const size_t *_Nullable edits, size_t count);

#endif
