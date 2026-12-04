#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <vips/vips.h>

/* Compare every native output sample against a 64-bit scalar reference. */
static uint32_t rng = 19;
static unsigned checked;

static int clamp(int index, int length) {
    return index < 0 ? 0 : index >= length ? length - 1 : index;
}

enum kernel { UNIFORM, SPARSE, POSITIVE, SIGNED_OFFSET, UNIT, MAX_AVERAGE, ABOVE_LIMIT };

static int coefficient(enum kernel mode, int tap, int taps) {
    switch (mode) {
    case UNIFORM:
        return 1;
    case SPARSE:
        return tap % 3 ? 7 : 0;
    case POSITIVE:
        return (tap + 1) * 37;
    case SIGNED_OFFSET:
        return tap % 3 ? 119 : -91;
    case UNIT:
        return tap == taps / 2;
    case MAX_AVERAGE:
        return tap == 0 || tap == taps - 1 ? 32767 : 0;
    case ABOVE_LIMIT:
        return tap == 0 ? 32768 : tap == taps - 1 ? 32767 : 0;
    }
    abort();
}

static void check(int w, int h, int bands, int taps, int vertical, enum kernel mode) {
    const size_t n = (size_t)w * h * bands;
    int16_t *src = g_malloc_n(n, sizeof(*src));
    for (size_t i = 0; i < n; i++) {
        rng = rng * 1664525u + 1013904223u;
        src[i] = i % 19 == 0 ? INT16_MIN : i % 23 == 0 ? INT16_MAX : (int16_t)(rng >> 16);
    }
    double weights[31];
    int sum = 0;
    for (int i = 0; i < taps; i++) {
        int weight = coefficient(mode, i, taps);
        weights[i] = weight;
        sum += weight;
    }
    if (sum <= 0) {
        weights[taps / 2] += 1 - sum;
        sum = 1;
    }
    int scale = mode == SIGNED_OFFSET ? sum + 17 : sum, offset = mode == SIGNED_OFFSET ? -7 : 0;
    VipsImage *im =
        vips_image_new_from_memory(src, n * sizeof(*src), w, h, bands, VIPS_FORMAT_SHORT);
    VipsImage *m = vips_image_new_matrix_from_array(vertical ? 1 : taps, vertical ? taps : 1,
                                                    weights, taps),
              *result = NULL;
    if (!im || !m)
        exit(2);
    vips_image_set_double(m, "scale", scale);
    vips_image_set_double(m, "offset", offset);
    if (vips_convi(im, &result, m, NULL))
        exit(2);
    size_t bytes = 0;
    int16_t *actual = vips_image_write_to_memory(result, &bytes);
    if (!actual || bytes != n * sizeof(*src))
        exit(3);
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
            for (int c = 0; c < bands; c++) {
                int64_t s = 0;
                for (int i = 0; i < taps; i++) {
                    int dx = vertical ? 0 : i - taps / 2, dy = vertical ? i - taps / 2 : 0;
                    s += (int64_t)weights[i] *
                         src[(clamp(y + dy, h) * w + clamp(x + dx, w)) * bands + c];
                }
                s = (s + scale / 2) / scale + offset;
                s = s < INT16_MIN ? INT16_MIN : s > INT16_MAX ? INT16_MAX : s;
                if (actual[(y * w + x) * bands + c] != s) {
                    fprintf(stderr,
                            "mismatch width=%d x=%d y=%d mode=%d taps=%d expected=%lld actual=%d\n",
                            w, x, y, mode, taps, (long long)s, actual[(y * w + x) * bands + c]);
                    exit(4);
                }
                checked++;
            }
    g_free(actual);
    g_object_unref(result);
    g_object_unref(m);
    g_object_unref(im);
    g_free(src);
}
int main(int argc, char **argv) {
    (void)argc;
    if (VIPS_INIT(argv[0]))
        return 1;
    vips_cache_set_max(0);
    const int widths[] = {1, 7, 31, 32, 33, 63, 79};
    const int taps[] = {3, 5, 11, 17, 31};
    for (unsigned w = 0; w < G_N_ELEMENTS(widths); w++)
        for (unsigned t = 0; t < G_N_ELEMENTS(taps); t++)
            for (int c = 1; c <= 4; c += 1)
                for (int v = 0; v <= 1; v++)
                    for (int mode = 0; mode <= ABOVE_LIMIT; mode++)
                        check(widths[w], 15, c, taps[t], v, mode);
    printf("Matched %u signed-short samples and normalized or fallback kernels\n", checked);
    vips_shutdown();
    return 0;
}
