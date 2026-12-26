#include "loom_media.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    const uint8_t path[] = "fixtures/sample.png";
    uint8_t data[1024];
    uint8_t pixels[64 * 48 * 4];
    FILE *input = fopen((const char *)path, "rb");
    assert(input);
    size_t len = fread(data, 1, sizeof data, input);
    fclose(input);
    LoomMedia still = loom_media_open_bytes((LoomMediaBytes){data, len});
    assert(still);
    memset(data, 0, sizeof data);
    assert(loom_media_width(still) == 64 && loom_media_height(still) == 48);
    assert(loom_media_frame_count(still) == 1 && loom_media_duration(still) == 0);
    assert(!loom_media_open_bytes((LoomMediaBytes){NULL, 0}));
    assert(!loom_media_open_path((LoomMediaBytes){NULL, 3}));
    assert(!loom_media_frame_at(still, 0, (LoomMediaBuffer){NULL, sizeof pixels}));
    assert(!loom_media_frame_at(still, 0, (LoomMediaBuffer){pixels, sizeof pixels - 1}));
    assert(loom_media_frame_at(still, 0, (LoomMediaBuffer){pixels, sizeof pixels}));
    assert(pixels[0] == 126 && pixels[1] == 64 && pixels[2] == 32 && pixels[3] == 127);
    loom_media_close(still);
    uint8_t small[32 * 24 * 4];
    assert(!loom_media_shrink((LoomMediaBytes){NULL, 0}, 64, 48, (LoomMediaBuffer){small, sizeof small}, 32, 24));
    assert(!loom_media_shrink((LoomMediaBytes){pixels, sizeof pixels}, 64, 48, (LoomMediaBuffer){small, sizeof small - 4}, 32, 24));
    assert(!loom_media_shrink((LoomMediaBytes){pixels, sizeof pixels}, 64, 48, (LoomMediaBuffer){small, 0}, 32, 0));
    assert(!loom_media_shrink((LoomMediaBytes){small, sizeof small}, 32, 24, (LoomMediaBuffer){pixels, sizeof pixels}, 64, 48));
    assert(loom_media_shrink((LoomMediaBytes){pixels, sizeof pixels}, 64, 48, (LoomMediaBuffer){small, sizeof small}, 32, 24));
    assert(small[3] >= small[0] && small[3] > 0);
    const uint8_t gif[] = "fixtures/sample.gif";
    LoomMedia animation = loom_media_open_path((LoomMediaBytes){gif, sizeof gif - 1});
    assert(animation && animation != still);
    assert(loom_media_frame_count(animation) == 4);
    assert(loom_media_frame_start(animation, 0) == 0 && loom_media_frame_start(animation, 2) == 0.3 && loom_media_frame_start(animation, 4) == 0);
    assert(loom_media_clock(animation, 1.25, true) == 0.25);
    assert(!loom_media_width(still));
    loom_media_close(animation);
    return 0;
}
