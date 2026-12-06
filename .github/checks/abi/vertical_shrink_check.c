#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <vips/vips.h>

/* Vertical box shrinks take three paths by factor: whole groups inside one
 * strip (up to 16), sixteen-bit sums across strips (up to 256, ARM64) and
 * the 32-bit vector sums. Each must give the rounded mean of the group,
 * with the last row repeated under an incomplete group. */
static int check(const uint8_t *data, int width, int height, int bands, int factor) {
    VipsImage *in = vips_image_new_from_memory(data, (size_t) width * height * bands, width, height, bands,
                                               VIPS_FORMAT_UCHAR);
    VipsImage *out = NULL;
    size_t length = 0;
    uint8_t *pixels = NULL;
    int ok = 0;
    if (!in || vips_shrinkv(in, &out, factor, "ceil", TRUE, NULL)) goto done;
    const int rows = (height + factor - 1) / factor;
    const size_t line = (size_t) width * bands;
    pixels = vips_image_write_to_memory(out, &length);
    if (!pixels || out->Ysize != rows || length != line * rows) goto done;
    const uint32_t multiplier = (1U << 24) / factor, amend = factor / 2;
    for (int y = 0; y < rows; y++) {
        for (size_t x = 0; x < line; x++) {
            uint32_t sum = amend;
            for (int k = 0; k < factor; k++) {
                const int row = y * factor + k < height ? y * factor + k : height - 1;
                sum += data[(size_t) row * line + x];
            }
            if (pixels[y * line + x] != (uint8_t) ((sum * multiplier) >> 24)) goto done;
        }
    }
    ok = 1;
done:
    g_free(pixels);
    VIPS_UNREF(out);
    VIPS_UNREF(in);
    return ok;
}

int main(int argc, char **argv) {
    (void) argc;
    if (VIPS_INIT(argv[0])) return 1;
    enum { WIDTH = 211, HEIGHT = 1553 };
    static uint8_t data[WIDTH * HEIGHT * 4];
    uint32_t state = 40503;
    for (size_t i = 0; i < sizeof(data); i++) {
        state = state * 1664525u + 1013904223u;
        /* Runs of the extreme values exercise the largest sums. */
        data[i] = (i / 9973) % 5 == 0 ? 255 : (i / 9973) % 5 == 1 ? 0 : (uint8_t) (state >> 24);
    }
    static const int factors[] = {2, 3, 15, 16, 17, 18, 23, 31, 32, 33, 100, 255, 256, 257, 300};
    static const int widths[] = {1, 5, 16, 33, 211};
    int checked = 0;
    for (int bands = 1; bands <= 4; bands++) {
        for (size_t w = 0; w < sizeof(widths) / sizeof(widths[0]); w++) {
            for (size_t f = 0; f < sizeof(factors) / sizeof(factors[0]); f++) {
                if (!check(data, widths[w], HEIGHT, bands, factors[f])) {
                    fprintf(stderr, "Vertical shrink mismatch at %d bands, width %d, factor %d\n", bands, widths[w],
                            factors[f]);
                    return 1;
                }
                checked++;
            }
        }
    }
    printf("Verified %d vertical box shrinks\n", checked);
    vips_shutdown();
    return 0;
}
