/* A two-band image uses the generic scalar convolution. Compare its first
 * band with a single-band source under identical region demand and phases. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <vips/vips.h>

static int compare(VipsImage *gray, VipsImage *paired, double shrink, VipsKernel kernel) {
    VipsImage *a = NULL, *b = NULL;
    if (vips_reduceh(gray, &a, shrink, "kernel", kernel, NULL) ||
        vips_reduceh(paired, &b, shrink, "kernel", kernel, NULL)) return 1;
    VipsRegion *one = vips_region_new(a), *two = vips_region_new(b);
    int failed = a->Xsize != b->Xsize || a->Ysize != b->Ysize;
    for (int left = 0; !failed && left < a->Xsize; left += 133) {
        VipsRect r = { left, 3, VIPS_MIN(133, a->Xsize - left), 13 };
        if (vips_region_prepare(one, &r) || vips_region_prepare(two, &r)) {
            failed = 1;
            break;
        }
        for (int y = r.top; y < VIPS_RECT_BOTTOM(&r); y++) {
            const uint8_t *g = VIPS_REGION_ADDR(one, left, y);
            const uint8_t *p = VIPS_REGION_ADDR(two, left, y);
            for (int i = 0; i < r.width; i++)
                if (g[i] != p[2*i]) failed = 1;
        }
    }
    if (failed) fprintf(stderr, "Gray reduce mismatch at shrink %g and kernel %d\n", shrink, kernel);
    g_object_unref(one);
    g_object_unref(two);
    g_object_unref(a);
    g_object_unref(b);
    return failed;
}

int main(void) {
    enum { W = 4093, H = 19 };
    static uint8_t gray[W*H], paired[2*W*H];
    if (VIPS_INIT("gray-reduce")) return 1;
    uint32_t seed = 398213;
    for (int i = 0; i < W*H; i++) {
        seed = seed * 1664525u + 1013904223u;
        gray[i] = i % W < 512 ? (i % 3 ? 255 : 0) : (uint8_t)(seed >> 24);
        paired[2*i] = gray[i];
        paired[2*i+1] = 255 - gray[i];
    }
    VipsImage *a = vips_image_new_from_memory(gray, sizeof(gray), W, H, 1, VIPS_FORMAT_UCHAR);
    VipsImage *b = vips_image_new_from_memory(paired, sizeof(paired), W, H, 2, VIPS_FORMAT_UCHAR);
    if (!a || !b) return 1;
    const double factors[] = {1.125, 1.5, 2.01, 3.875, 11.875, 31.5};
    for (int k = VIPS_KERNEL_NEAREST; k < VIPS_KERNEL_LAST; k++)
        for (size_t i = 0; i < G_N_ELEMENTS(factors); i++)
            if (compare(a, b, factors[i], (VipsKernel)k)) return 1;
    g_object_unref(a);
    g_object_unref(b);
    vips_shutdown();
    return 0;
}
