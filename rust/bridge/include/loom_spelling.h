#ifndef LOOM_SPELLING_H
#define LOOM_SPELLING_H

#include "loom_bridge.h"

typedef struct {
    size_t revision, start, end;
    bool changed, pending, tracked, settled;
    LoomBridgeAnswer word;
} LoomPageSpelling;

LoomPageSpelling loom_page_spell(uint64_t page, uint64_t speller, size_t revision, bool waits, bool focused, bool lookup, size_t offset);
size_t loom_spelling_accept(uint64_t speller, const uint16_t *_Nullable word, size_t length, bool keeps);

#endif
