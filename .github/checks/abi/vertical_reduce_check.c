#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vips/vips.h>
#include <vips/vector.h>

static void *render(VipsImage *input, double factor, VipsKernel kernel,
                    int vector, int left, int width, size_t *size)
{
    VipsImage *small = NULL, *crop = NULL;
    void *pixels = NULL;
    vips_vector_set_enabled(vector);
    if (!vips_reducev(input, &small, factor, "kernel", kernel, NULL) &&
        !vips_extract_area(small, &crop, left, 1, width, small->Ysize - 2, NULL))
        pixels = vips_image_write_to_memory(crop, size);
    VIPS_UNREF(crop);
    VIPS_UNREF(small);
    return pixels;
}

int main(void)
{
    enum { WIDTH = 199, HEIGHT = 157, MAX_BANDS = 4 };
    uint8_t data[WIDTH * HEIGHT * MAX_BANDS];
    uint32_t seed = 0x837fab27u;
    size_t checked = 0;
    const double factors[] = {1.125, 1.875, 2.75, 7.25};
    const int widths[] = {7, 15, 16, 17, 61, 179};
    if (VIPS_INIT("vertical-reduce-check"))
        return 1;
    vips_cache_set_max(0);
    for (size_t i = 0; i < sizeof(data); i++) {
        seed = seed * 1664525u + 1013904223u;
        data[i] = i % 161 < 41 ? ((i & 1) ? 0 : 255) : (uint8_t)(seed >> 24);
    }
    for (int bands = 1; bands <= MAX_BANDS; bands++) {
        VipsImage *input = vips_image_new_from_memory(data, WIDTH * HEIGHT * bands,
                                                      WIDTH, HEIGHT, bands, VIPS_FORMAT_UCHAR);
        if (!input)
            return 1;
        for (int k = VIPS_KERNEL_NEAREST; k < VIPS_KERNEL_LAST; k++) {
            for (size_t f = 0; f < G_N_ELEMENTS(factors); f++) {
                for (size_t i = 0; i < G_N_ELEMENTS(widths); i++) {
                    size_t n = 0, m = 0;
                    void *scalar = render(input, factors[f], (VipsKernel)k, 0, i + 1, widths[i], &n);
                    void *vector = render(input, factors[f], (VipsKernel)k, 1, i + 1, widths[i], &m);
                    if (!scalar || !vector || n != m || !n || memcmp(scalar, vector, n)) {
                        fprintf(stderr, "Vertical reduce mismatch at %d bands, kernel %d, shrink %g, width %d\n",
                                bands, k, factors[f], widths[i]);
                        return 1;
                    }
                    checked += n;
                    g_free(scalar);
                    g_free(vector);
                }
            }
        }
        g_object_unref(input);
    }
    vips_shutdown();
    printf("Matched %zu vertically resampled bytes\n", checked);
    return 0;
}
