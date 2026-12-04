#include <vips/vips.h>
#include <stdint.h>
#include <string.h>

struct SpanPng {
    const uint8_t *bytes;
    const size_t *offsets;
};

extern void pixstride_premultiply_row(const uint8_t *, uint8_t *, int);

static int span_generate(VipsRegion *out, void *seq, void *a, void *associated, gboolean *stop)
{
    (void) seq;
    (void) stop;
    const struct SpanPng *image = a;
    const VipsRect *r = &out->valid;
    for (int y = r->top; y < VIPS_RECT_BOTTOM(r); y++) {
        const uint8_t *src = image->bytes + image->offsets[y];
        const unsigned runs = *src++;
        uint8_t *dst = VIPS_REGION_ADDR(out, r->left, y);
        if (runs == 0) {
            const uint8_t *first = src + (size_t)r->left * 4;
            if (associated)
                pixstride_premultiply_row(first, dst, r->width);
            else
                memcpy(dst, first, (size_t)r->width * 4);
            continue;
        }
        int x = r->left;
        const int right = VIPS_RECT_RIGHT(r);
        for (unsigned i = 0; i < runs && x < right; ++i, src += 8) {
            uint32_t end_column;
            memcpy(&end_column, src, sizeof(end_column));
            int end = MIN((int)end_column, right);
            if (end <= x)
                continue;
            uint32_t color;
            if (associated)
                pixstride_premultiply_row(src + 4, (uint8_t *)&color, 1);
            else
                memcpy(&color, src + 4, sizeof(color));
            for (; x < end; ++x, dst += 4)
                memcpy(dst, &color, sizeof(color));
        }
    }
    return 0;
}

/* rgba8::convert keeps the input alive through evaluation of this view. */
VipsImage *pixstride_png_span_associate(VipsImage *in)
{
    struct SpanPng *image = g_object_get_data(G_OBJECT(in), "pixstride-span-source");
    if (!image)
        return NULL;
    VipsImage *out = vips_image_new();
    if (!out)
        return NULL;
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, in, NULL) ||
        vips_image_generate(out, NULL, span_generate, NULL, image, GINT_TO_POINTER(1))) {
        g_object_unref(out);
        return NULL;
    }
    return out;
}

VipsImage *pixstride_png_span_source(const uint8_t *bytes, const size_t *offsets, int w, int h)
{
    struct SpanPng *image = g_try_new(struct SpanPng, 1);
    if (!image)
        return NULL;
    VipsImage *out = vips_image_new();
    if (!out) {
        g_free(image);
        return NULL;
    }
    *image = (struct SpanPng){ bytes, offsets };
    g_object_set_data_full(G_OBJECT(out), "pixstride-span-source", image, g_free);
    vips_image_init_fields(out, w, h, 4, VIPS_FORMAT_UCHAR, VIPS_CODING_NONE,
        VIPS_INTERPRETATION_sRGB, 1, 1);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, NULL) ||
        vips_image_generate(out, NULL, span_generate, NULL, image, NULL)) {
        g_object_unref(out);
        return NULL;
    }
    return out;
}
