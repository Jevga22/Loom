#include <CoreFoundation/CoreFoundation.h>
#include <stdint.h>
#include <stdbool.h>

#include "BridgeV2.h"

struct LoomCommandBuffer;
struct LoomTexture;
bool loom_gpui_glass_encode(const struct LoomCommandBuffer *commands, const struct LoomTexture *frame, LoomBytes program);
static inline bool loom_gpui_glass_submit(uintptr_t commands, uintptr_t frame, CFDataRef program) {
    if (!commands || !frame || CFDataGetLength(program) < 32) return false;
    return loom_gpui_glass_encode((const struct LoomCommandBuffer *)commands, (const struct LoomTexture *)frame,
                                  (LoomBytes){CFDataGetBytePtr(program), (size_t)CFDataGetLength(program)});
}

bool loom_gpui_glass_warm(const struct LoomCommandBuffer *commands, const struct LoomTexture *frame, LoomBytes program);
static inline bool loom_gpui_glass_warm_submit(uintptr_t commands, uintptr_t frame, CFDataRef program) {
    if (!commands || !frame || CFDataGetLength(program) < 32) return false;
    return loom_gpui_glass_warm((const struct LoomCommandBuffer *)commands, (const struct LoomTexture *)frame,
                                (LoomBytes){CFDataGetBytePtr(program), (size_t)CFDataGetLength(program)});
}

bool loom_gpui_v2_submit(LoomSurface surface, CFArrayRef parts, bool draws);
