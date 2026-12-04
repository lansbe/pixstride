#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vips/vips.h>

static unsigned checked;
static void layout(int w, int bands, int bytes, VipsBandFormat fmt) {
    const int h = 5, stride = bands * bytes;
    const size_t n = (size_t)w * h * stride;
    uint8_t *src = g_malloc(n);
    for (size_t i = 0; i < n; i++)
        src[i] = (uint8_t)(i * 159u + (i >> 2) + i % 13);
    VipsImage *im = vips_image_new_from_memory(src, n, w, h, bands, fmt);
    if (!im)
        exit(1);
    for (int b = 0; b < bands; b++)
        for (int take = 1; take <= bands - b; take++) {
            VipsImage *sub = NULL;
            if (vips_extract_band(im, &sub, b, "n", take, NULL))
                exit(2);
            size_t size = 0;
            uint8_t *actual = vips_image_write_to_memory(sub, &size);
            if (!actual || size != (size_t)w * h * take * bytes)
                exit(3);
            for (int i = 0; i < w * h; i++)
                if (memcmp(actual + (size_t)i * take * bytes, src + (size_t)i * stride + b * bytes,
                           take * bytes))
                    exit(4);
            g_free(actual);
            g_object_unref(sub);
            checked++;
        }
    for (int split = 1; split < bands; split++) {
        VipsImage *a = NULL, *b = NULL, *out = NULL;
        if (vips_extract_band(im, &a, 0, "n", split, NULL) ||
            vips_extract_band(im, &b, split, "n", bands - split, NULL) ||
            vips_bandjoin2(a, b, &out, NULL))
            exit(5);
        size_t size = 0;
        uint8_t *q = vips_image_write_to_memory(out, &size);
        if (!q || size != n || memcmp(src, q, n))
            exit(6);
        g_free(q);
        g_object_unref(out);
        g_object_unref(b);
        g_object_unref(a);
        checked++;
    }
    g_object_unref(im);
    g_free(src);
}
int main(int argc, char **argv) {
    (void)argc;
    if (VIPS_INIT(argv[0]))
        return 1;
    vips_cache_set_max(0);
    const int widths[] = {1, 2, 7, 15, 16, 17, 31, 32, 33, 65, 193};
    const VipsBandFormat types[] = {VIPS_FORMAT_UCHAR, VIPS_FORMAT_SHORT, VIPS_FORMAT_FLOAT,
                                    VIPS_FORMAT_DOUBLE};
    const int bytes[] = {1, 2, 4, 8};
    for (unsigned x = 0; x < G_N_ELEMENTS(widths); x++)
        for (int c = 1; c <= 6; c++)
            for (unsigned t = 0; t < G_N_ELEMENTS(types); t++)
                layout(widths[x], c, bytes[t], types[t]);
    printf("Matched %u band extractions and joins\n", checked);
    vips_shutdown();
    return 0;
}
