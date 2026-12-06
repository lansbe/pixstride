/* Compare the private packed-row kernel to the decoder's BT.601 equations. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "heif_rgb_amd64.h"

#if defined(__linux__) && defined(__x86_64__) && defined(__GNUC__)
enum { WIDTH = 2 * 256 * 256, GUARD = 32 };
static uint8_t luma[WIDTH], cb[WIDTH / 2], cr[WIDTH / 2];
static uint8_t expected[WIDTH * 3], result[WIDTH * 3 + GUARD * 2];

static uint8_t clip(int x) { return x < 0 ? 0 : x > 255 ? 255 : (uint8_t)x; }

typedef int (*Blocks)(int, int, const uint8_t *, const uint8_t *, const uint8_t *, uint8_t *);

static int verify(Blocks blocks) {
    for (int i = 0; i < WIDTH / 2; i++) {
        cb[i] = (uint8_t)(i >> 8);
        cr[i] = (uint8_t)i;
    }
    for (int light = 0; light <= 255; light++) {
        for (int x = 0; x < WIDTH; x++) {
            const int u = cb[x / 2] - 128, v = cr[x / 2] - 128;
            luma[x] = (uint8_t)(light + (x & 1));
            expected[3 * x] = clip(luma[x] + ((359 * v + 128) >> 8));
            expected[3 * x + 1] = clip(luma[x] + ((-88 * u - 183 * v + 128) >> 8));
            expected[3 * x + 2] = clip(luma[x] + ((454 * u + 128) >> 8));
        }
        if (blocks(0, WIDTH, luma, cb, cr, result) != WIDTH ||
            memcmp(result, expected, 3 * WIDTH))
            return 1;
    }
    for (int left = 0; left < 10; left++)
        for (int width = 0; width < 160; width++) {
            size_t offset = GUARD + left;
            const int count = (left & 1) ? 0 : width - width % 32;
            memset(result, 0xa7, GUARD * 2 + left + 3 * width);
            if (blocks(left, left + width, luma, cb, cr, result + offset) != count ||
                memcmp(result + offset, expected + 3 * left, 3 * count))
                return 2;
            for (size_t i = 0; i < offset + 3 * width + GUARD; i++) {
                if ((i < offset || i >= offset + 3 * count) && result[i] != 0xa7) return 3;
            }
        }
    return 0;
}
#endif

int main(void) {
#if defined(__linux__) && defined(__x86_64__) && defined(__GNUC__)
    /* Each kernel this processor can run, not only the one the loader picks. */
    int kernels = 0, failure = 0;
    if (vips_heif_420_blocks_wide_available()) {
        failure = verify(vips_heif_420_blocks_wide);
        kernels++;
    }
    if (!failure && __builtin_cpu_supports("avx2")) {
        failure = verify(vips_heif_420_blocks_avx2);
        kernels++;
    }
    if (!failure && kernels != 0 && !vips_heif_420_blocks_available()) failure = 4;
    if (!failure && kernels != 0) failure = verify(vips_heif_420_blocks);
    if (failure) return failure;
    if (kernels != 0)
        printf("16777216 YCbCr triples and 1600 guarded RGB spans passed (%d kernel%s)\n",
               kernels, kernels == 1 ? "" : "s");
#endif
    return 0;
}
