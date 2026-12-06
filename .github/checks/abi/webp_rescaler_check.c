/* Compare the scalar and SIMD implementations of horizontal shrink with the
 * source-pixel recurrence for planar and interleaved rows. */
#include "src/dsp/dsp.h"
#include "src/utils/rescaler_utils.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint32_t state = 82931;
static uint32_t next_random(void) {
    state = state * 1664525u + 1013904223u;
    return state;
}

static int check(int width, int target, int channels, unsigned pattern) {
    size_t bytes = (size_t)width * channels;
    size_t samples = (size_t)target * channels;
    uint8_t *src = malloc(bytes);
    rescaler_t *reference = malloc(samples * sizeof(*reference));
    rescaler_t *actual = malloc(samples * sizeof(*actual));
#if defined(__AARCH64EL__) || (defined(__x86_64__) && defined(__GNUC__))
    const size_t groups = channels == 1 ? WebPPlaneGroupCount(width, target) : 0;
    WebPPlaneGroup *plan = groups ? calloc(groups, WebPPlaneGroupStride(width, target)) : NULL;
#endif
    int okay = 0;
    if (!src || !reference || !actual) goto done;
    for (size_t i = 0; i < bytes; ++i) {
        uint8_t v = (uint8_t)(next_random() >> 24);
        src[i] = pattern == 0 ? 0 : pattern == 1 ? 255 :
                 pattern == 2 ? (i % 7 == 0 ? 255 : 0) : v;
    }
    WebPRescaler work = {0};
    work.src_width = work.x_add = width;
    work.dst_width = work.x_sub = target;
    work.num_channels = channels;
    work.src_height = 1;
    work.fx_scale = WEBP_RESCALER_FRAC(1, target);
    work.frow = actual;
    for (int c = 0; c < channels; ++c) {
        int input = c, phase = 0;
        uint32_t sum = 0;
        for (int x = 0; x < target; ++x) {
            unsigned last = 0;
            phase += width;
            while (phase > 0) {
                phase -= target;
                last = src[input];
                input += channels;
                sum += last;
            }
            uint32_t fraction = last * (unsigned)(-phase);
            reference[x * channels + c] = sum * target - fraction;
            sum = ((uint64_t)fraction * work.fx_scale + (UINT64_C(1) << 31)) >> 32;
        }
    }
#if defined(__AARCH64EL__) || (defined(__x86_64__) && defined(__GNUC__))
    if (groups) {
        if (!plan) goto done;
        WebPPlanPlaneGroups(&work, plan);
    }
#endif
    WebPRescalerImportRowShrink_C(&work, src);
    okay = memcmp(reference, actual, samples * sizeof(*actual)) == 0;
done:
    if (!okay) fprintf(stderr, "WebP row mismatch at %d -> %d, %d channels, pattern %u\n",
                       width, target, channels, pattern);
#if defined(__AARCH64EL__) || (defined(__x86_64__) && defined(__GNUC__))
    free(plan);
#endif
    free(actual);
    free(reference);
    free(src);
    return okay;
}

static int run(unsigned *total) {
    unsigned count = 0;
    state = 82931;
    for (int width = 1; width <= 96; ++width) {
        for (int target = 1; target <= width; ++target) {
            for (int channels = 1; channels <= 4; ++channels, ++count) {
                if (!check(width, target, channels, count % 4)) return 1;
            }
        }
    }
    // Exercise both sides of every gather-table boundary and the scalar tail.
    const int widths[] = {16, 17, 31, 64, 127, 251, 1000};
    for (unsigned i = 0; i < sizeof(widths) / sizeof(widths[0]); ++i) {
        for (int ratio = 4; ratio <= 16; ratio *= 2) {
            for (int offset = -2; offset <= 2; ++offset) {
                for (unsigned pattern = 0; pattern < 4; ++pattern, ++count) {
                    if (!check(widths[i] * ratio + offset, widths[i], 1, pattern))
                        return 1;
                }
            }
        }
    }
    for (int i = 0; i < 3000; ++i, ++count) {
        int width = 97 + next_random() % (16383 - 96);
        int target = i % 3 == 0 ? 1 : i % 3 == 1 ? width : 1 + (int)(next_random() % (unsigned)width);
        if (!check(width, target, i % 4 + 1, i % 5)) return 1;
    }
    *total += count;
    return 0;
}

int main(void) {
    unsigned count = 0, kernels = 1;
    if (run(&count)) return 1;
#if defined(__x86_64__) && defined(__GNUC__)
    /* A machine with AVX-512 also runs the plan through the AVX2 kernel. */
    if (WebPPlaneWide()) {
        WebPPlaneNarrowOnly = 1;
        if (WebPPlaneWide() || run(&count)) return 1;
        ++kernels;
    }
#endif
    printf("Verified %u horizontal WebP shrink rows (%u pass%s)\n", count, kernels,
           kernels == 1 ? "" : "es");
    return 0;
}
