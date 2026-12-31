#ifndef LOOM_PAGE_H
#define LOOM_PAGE_H

#include "loom_bridge.h"
#include "loom_vectors.h"

LoomBridgeAnswer loom_page_model_pixels(uint64_t page, float w, float h, size_t width, size_t height, const uint8_t *_Nonnull data, size_t length);
LoomBridgeAnswer loom_page_fill(uint64_t arguments, const uint8_t *_Nonnull strings, size_t length);
LoomBridgeAnswer loom_page_compile_plan(uint64_t name_length, const uint8_t *_Nonnull plan, size_t length);
typedef void (*LoomPageAsk)(uint64_t host, uint32_t kind, uint64_t request, size_t length);
typedef struct { uint8_t digits[9]; } LoomColorHex;
LoomColorHex loom_color_hex(uint32_t value);
uint64_t loom_color_short(uint64_t mode, uint64_t head, uint64_t tail, size_t size);
uint32_t loom_color_parse(uint64_t mode, const char *_Nonnull text, size_t length, uint8_t *_Nonnull output, size_t capacity);
LoomBridgeAnswer loom_color_transform(uint64_t reserved, const uint8_t *_Nonnull input, size_t length);
typedef struct { size_t offset; bool failed; LoomBridgeAnswer output; } LoomBinaryRead;
typedef struct { size_t bytes; int64_t nodes, expressions, strings, collection, shapes; size_t depth; } LoomReadLimits;
typedef struct {
    uint32_t bytes, nodes, expressions, strings, collection, shapes, states, functions, depth, bundled;
    uint16_t version;
} LoomBinaryLimits;
LoomBinaryLimits loom_binary_limits(void);
LoomBinaryRead loom_binary_prefix(const uint8_t *_Nonnull bytes, size_t length, LoomReadLimits limits);
LoomBinaryRead loom_document_validate(const uint8_t *_Nonnull bytes, size_t length, LoomReadLimits limits, LoomVectorLimits vectors, bool names);
/* One word for each node, after the tables of `loom_document_validate`; then one word for each state slot, then the calls of functions:
 * their number (or all bits set) and, for each, the function and how it is called. */
/* Last, two words with one bit for each kind that a node of the document has, and `LOOM_PROPERTY_WORDS` words with
 * one bit for each property that a node sets. Then the features that older engines of add-ons don't have, after
 * their number: for each the first version that has it and its name, each text as its length and four bytes to a word.
 * Then `LOOM_PAGE_` bits, the number of expressions and of actions, the exclusive actions, the opening header with an
 * expression for each key, the expression of a value plan or all bits set, where the tables of texts and shapes end, and
 * where the expressions begin and end.
 * With `names` the answer is only what a host asks about the program: the texts of pictures, screens, ids and roles, the
 * events with their number of arguments, the calls of actions and those of sources, each with its function and a constant
 * text, the fields that expressions read, and for each action the event that it only sends. */
enum {
    LOOM_NODE_HOLDS_TOOLTIP = 1u << 0,
    LOOM_NODE_CHANGES_CONTENT = 1u << 2,
    LOOM_NODE_SWAPS_CONTENT = 1u << 3,
    LOOM_NODE_ANIMATES = 1u << 4,
    LOOM_NODE_MATCHES_GEOMETRY = 1u << 5,
    LOOM_NODE_TIMED = 1u << 6,
    LOOM_NODE_CUBE = 1u << 7,
    LOOM_NODE_TILTS = 1u << 8,
    LOOM_NODE_HOLDS_SCROLLS = 1u << 9,
    LOOM_NODE_ROWS_SIZED = 1u << 10,
    LOOM_NODE_ROW_KEY_IS_LOCAL = 1u << 11,
    LOOM_NODE_LIVE_SCROLL_STYLE = 1u << 12,
    LOOM_NODE_STYLED_TEXT = 1u << 13,
    LOOM_NODE_HOLDS_MODEL = 1u << 15,
    LOOM_PROPERTY_WORDS = 16,
    LOOM_PAGE_READS_IMAGE_SIZES = 1u << 0,
};
typedef struct { uint32_t instructions, actions; uint8_t builtin, each, high; } LoomBinaryUses;
typedef struct { size_t take, pad; } LoomHandlerArguments;
LoomHandlerArguments loom_handler_arguments(size_t parameters, size_t supplied);
bool loom_document_async(bool exclusive, uint32_t actions);
uint16_t loom_binary_version(uint16_t requested, LoomBinaryUses uses, bool asynchronous, bool shapes, bool vectors);
#define LOOM_HOST_DENIED ((uint8_t)255)
#define LOOM_HOST_SENSITIVE ((uint8_t)254)
double loom_host_blur_limit(uint8_t trust);
LoomBridgeAnswer loom_host_reason(uint8_t code);
bool loom_host_allows(uint8_t trust, uint8_t access);
bool loom_host_restricted(uint8_t access);
uint64_t loom_host_grants(uint8_t kind, uint8_t access, bool sensitive);
typedef struct { size_t linear, shared, orders, slots; } LoomShapePolicy;
typedef struct { uint32_t next; uint8_t slot; bool shared, remember; } LoomShapePlan;
LoomShapePolicy loom_shape_policy(void);
LoomShapePlan loom_shape_plan(size_t count, size_t stored, uint32_t next);
size_t loom_shape_recent(size_t count);
size_t loom_shape_pair_slot(size_t occupied, uint32_t id);
size_t loom_list_merge(intptr_t *_Nonnull matched, size_t count, intptr_t *_Nonnull removed, size_t old_count, intptr_t *_Nonnull places, size_t length);
uint16_t loom_style_features(const uint8_t *_Nonnull input, size_t length);
LoomBridgeAnswer loom_style_feature_names(uint16_t id);
typedef struct {
    bool style, size, weight, mono, fixed, digits;
    uint8_t family, design;
    uint16_t features, height;
} LoomStyleFont;
typedef struct {
    bool style, size, weight, mono, digits, family, features, height, design;
} LoomStyleInherited;
LoomStyleInherited loom_style_inherited(LoomStyleFont font);
uint16_t loom_style_line_height(double value, bool points, bool positive);
double loom_style_read_height(uint16_t bits, bool points);
typedef struct { double r, g, b, a; } LoomColorComponents;
uint32_t loom_color_pack(LoomColorComponents color);
typedef struct { double top, leading, bottom, trailing; } LoomStyleEdges;
LoomStyleEdges loom_style_edges(uint16_t id, double value, LoomStyleEdges current);
intptr_t loom_style_count(uint16_t id, intptr_t value, bool present);
double loom_style_crossfade(double seconds, bool present, bool boolean);
uint8_t loom_style_markdown(bool enabled, bool links, bool custom);
double loom_style_scalar(uint16_t id, double value);
uint8_t loom_style_choice(uint16_t id, const char *_Nonnull text, size_t length);
uint8_t loom_style_short_choice(uint16_t id, uint64_t head, uint64_t tail, size_t length);
typedef struct { double length, percent; } LoomStyleExtent;
typedef struct { bool ancestors, descendants, root; } LoomInvalidation;
LoomInvalidation loom_style_invalidate(bool subtree, bool root);
uint8_t loom_style_place_child(uint8_t kind, bool hidden);
double loom_style_page_distance(double height, double top, double bottom);
bool loom_style_scrolls(uint8_t kind, bool pager, bool disabled, double width, double height, double contentWidth, double contentHeight);
size_t loom_style_page_index(double value, size_t count);
bool loom_style_order_rows(const int64_t *_Nonnull indices, size_t count, size_t *_Nonnull order);
uint8_t loom_style_rtl_align(uint8_t value, bool natural);
bool loom_style_toggle(uint16_t key, bool missing, bool enabled);
uint8_t loom_style_layers(bool enabled, bool inScroll);
double loom_style_radius(bool numeric, double value, bool missing, bool truth);
LoomStyleExtent loom_style_extent(const char *_Nonnull text, size_t length);
LoomStyleExtent loom_style_short_extent(uint64_t head, uint64_t tail, size_t length);
double loom_style_coordinate(double value, bool length);
uint8_t loom_style_drop_kinds(const uint8_t *_Nonnull input, size_t length);
uint8_t loom_style_node(const char *_Nonnull name, size_t length);
uint16_t loom_style_property(const char *_Nonnull name, size_t length);
uint16_t loom_style_kind_flags(uint8_t id);
uint8_t loom_style_property_flags(uint16_t id);
uint8_t loom_style_anchor(const char *_Nonnull name, size_t length, bool rtl);
LoomBridgeAnswer loom_expression_evaluate(const uint8_t *_Nonnull program, size_t program_length, uint32_t expression, bool app, const uint8_t *_Nonnull input, size_t length, LoomPageAsk _Nonnull ask);
enum {
    LOOM_FACT_WATCHES_CHANGES = 1u << 0,
    LOOM_FACT_PAGES = 1u << 1,
    LOOM_FACT_DECLINES_FOCUS = 1u << 2,
    LOOM_FACT_LOADS_MORE = 1u << 3,
    LOOM_FACT_BINDS_GEOMETRY = 1u << 4,
    LOOM_FACT_BLOCKS_PAGING = 1u << 5,
    LOOM_FACT_SWALLOWS_SCROLL = 1u << 6,
    LOOM_FACT_HAS_DRAG_THRESHOLDS = 1u << 7,
    LOOM_FACT_BUSY = 1u << 8,
    LOOM_FACT_ALWAYS_BUSY = 1u << 9,
    LOOM_FACT_HAS_TRANSITIONS = 1u << 10,
    LOOM_FACT_HAS_OPACITY = 1u << 11,
    LOOM_FACT_HAS_ADJUSTABLES = 1u << 12,
    LOOM_FACT_HEARS_HOVER = 1u << 13,
    LOOM_FACT_HEARS_SCRUB = 1u << 14,
    LOOM_FACT_HEARS_PRESS = 1u << 15,
    LOOM_FACT_TAKES_DROPS = 1u << 16,
    LOOM_FACT_HEARS_PINCH = 1u << 17,
    LOOM_FACT_HEARS_SCROLL = 1u << 18,
    LOOM_FACT_HEARS_LOOK = 1u << 19,
};
/* The page, and what its document uses: the bits above. */
typedef struct { LoomBridgeAnswer answer; uint32_t facts; LoomBridgeAnswer refusal; } LoomPageOpening;
/* The reasons of the answer to an opening whose settings end with "check" and a rule set: the page is only read. */
enum { LOOM_RULES_KEPT = 16, LOOM_RULE_BROKEN = 17, LOOM_RULE_BUDGET = 18 };
LoomPageOpening loom_page_open_hosted(const uint8_t *_Nonnull document, size_t length, uint32_t trust, const uint8_t *_Nonnull config, size_t config_length, uint64_t host, LoomPageAsk _Nonnull ask);
bool loom_page_answer(uint64_t request, const uint8_t *_Nonnull answer, size_t length);
LoomBridgeAnswer loom_page_element_into(uint64_t id, uint32_t instance, uint8_t *_Nonnull buffer, size_t capacity);
LoomBridgeAnswer loom_page_motion(uint64_t id);
LoomBridgeAnswer loom_page_accessibility_action(uint64_t id, uint64_t revision, uint32_t row, uint32_t action, const uint8_t *_Nonnull input, size_t length);
LoomBridgeAnswer loom_page_told(uint64_t id, bool sensitive, double x, double y, double width, double height, const uint32_t *_Nullable recited, size_t count);
LoomBridgeAnswer loom_page_observe(uint64_t id, const uint8_t *_Nonnull request, size_t length);
LoomBridgeAnswer loom_page_input(uint64_t id, const uint8_t *_Nonnull commands, size_t length);
LoomBridgeAnswer loom_page_advance(uint64_t id, const uint8_t *_Nonnull commands, size_t length);

#endif
