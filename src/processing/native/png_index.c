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

/* Each 16-bit lane holds at most 16 * 255. Adding packed colors therefore
 * accumulates the RGB sums without carries between channels. */
struct PaletteBox {
    const struct PaletteRaster *source;
    uint64_t colors[256];
    int factor, height;
};

static int palette_box_generate(VipsRegion *out, void *seq, void *a, void *b, gboolean *stop)
{
    (void) seq;
    (void) b;
    (void) stop;
    const struct PaletteBox *box = a;
    const VipsRect *area = &out->valid;
    const unsigned factor = (unsigned) box->factor;
    const unsigned multiplier = (1U << 24) / factor;
    for (int y = area->top; y < VIPS_RECT_BOTTOM(area); ++y) {
        const uint8_t *rows[16];
        for (unsigned k = 0; k < factor; ++k) {
            const int row = MIN(y * box->factor + (int) k, box->height - 1);
            rows[k] = box->source->indices + (size_t) row * box->source->stride + area->left;
        }
        uint8_t *dest = VIPS_REGION_ADDR(out, area->left, y);
        for (int x = 0; x < area->width; ++x, dest += 3) {
            uint64_t sums = box->colors[rows[0][x]] + box->colors[rows[1][x]];
            for (unsigned k = 2; k < factor; ++k)
                sums += box->colors[rows[k][x]];
            for (unsigned c = 0; c < 3; ++c) {
                unsigned sum = (sums >> (c * 16)) & 0xffffu;
                dest[c] = ((sum + factor / 2) * multiplier) >> 24;
            }
        }
    }
    return 0;
}

static int palette_shrinkv(VipsImage *in, VipsImage *out, int factor)
{
    const struct PaletteRaster *image = g_object_get_data(G_OBJECT(in), "pixstride-palette-source");
    if (!image || factor < 2 || factor > 16)
        return -1;
    struct PaletteBox *box = g_try_new(struct PaletteBox, 1);
    if (!box)
        return -1;
    box->source = image;
    box->factor = factor;
    box->height = in->Ysize;
    for (unsigned i = 0; i < 256; ++i) {
        const uint8_t *color = image->colors[i];
        box->colors[i] = color[0] | ((uint64_t) color[1] << 16) | ((uint64_t) color[2] << 32);
    }
    g_object_set_data_full(G_OBJECT(out), "pixstride-palette-box", box, g_free);
    g_object_set_data_full(G_OBJECT(out), "pixstride-palette-owner", g_object_ref(in), g_object_unref);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, in, NULL))
        return -1;
    out->Ysize = (in->Ysize + factor - 1) / factor;
    return vips_image_generate(out, NULL, palette_box_generate, NULL, box, NULL);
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
    /* Only this source object exposes the callback. Crops, orientations and
     * other derived images have their own object data and use normal shrinkv. */
    g_object_set_data(G_OBJECT(out), "pixstride-palette-shrinkv-1", palette_shrinkv);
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
