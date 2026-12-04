#include <vips/vips.h>
#include <stdint.h>
#include <string.h>

struct PaletteRaster {
    const uint8_t *indices;
    size_t stride;
    uint8_t colors[256][4];
};

static int palette_generate(VipsRegion *out, void *seq, void *a, void *b, gboolean *stop)
{
    (void) seq;
    (void) b;
    (void) stop;
    const struct PaletteRaster *image = a;
    const VipsRect *area = &out->valid;

    for (int y = area->top; y < VIPS_RECT_BOTTOM(area); y++) {
        const uint8_t *indices = image->indices + (size_t) y * image->stride + area->left;
        uint8_t *dest = VIPS_REGION_ADDR(out, area->left, y);
        int x = 0;
        /* Each following pixel overwrites the spare byte of the packed load.
         * The final store stays entirely inside the requested region. */
        for (; x + 1 < area->width; x++)
            memcpy(dest + (size_t) x * 3, image->colors[indices[x]], 4);
        if (x < area->width)
            memcpy(dest + (size_t) x * 3, image->colors[indices[x]], 3);
    }
    return 0;
}

VipsImage *pixstride_palette_source(const uint8_t *indices, size_t length,
                                    int width, int height, const uint8_t *colors)
{
    if (!indices || !colors || width <= 0 || height <= 0 ||
        ((size_t) width + 1) > SIZE_MAX / (size_t) height ||
        ((size_t) width + 1) * height != length)
        return NULL;

    struct PaletteRaster *image = g_try_new0(struct PaletteRaster, 1);
    if (!image)
        return NULL;
    image->indices = indices + 1;
    image->stride = (size_t) width + 1;
    for (unsigned i = 0; i < 256; i++)
        memcpy(image->colors[i], colors + 3 * i, 3);

    VipsImage *out = vips_image_new();
    g_object_set_data_full(G_OBJECT(out), "pixstride-palette-source", image, g_free);
    vips_image_init_fields(out, width, height, 3, VIPS_FORMAT_UCHAR,
        VIPS_CODING_NONE, VIPS_INTERPRETATION_sRGB, 1.0, 1.0);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, NULL) ||
        vips_image_generate(out, NULL, palette_generate, NULL, image, NULL)) {
        g_object_unref(out);
        return NULL;
    }
    vips_image_set_int(out, "palette", 1);
    vips_image_set_int(out, "bits-per-sample", 8);
    return out;
}
