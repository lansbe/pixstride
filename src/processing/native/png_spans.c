#include <vips/vips.h>
#include <stdint.h>
#include <string.h>

struct SpanPng {
    const uint8_t *bytes;
    const size_t *offsets;
    int height;
    gboolean all_spans;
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

static unsigned span_end(const uint8_t *record)
{
    uint32_t end;
    memcpy(&end, record, sizeof(end));
    return end;
}

static uint64_t associated_lanes(const uint8_t *record)
{
    uint8_t rgba[4];
    pixstride_premultiply_row(record + 4, rgba, 1);
    return rgba[0] | ((uint64_t)rgba[1] << 16) |
        ((uint64_t)rgba[2] << 32) | ((uint64_t)rgba[3] << 48);
}

/* At most sixteen values fit in each 16-bit lane. The column following
 * the first ending run is the next place where any channel can change. */
static int span_box_generate(VipsRegion *out, void *seq, void *a, void *b, gboolean *stop)
{
    (void) seq;
    (void) stop;
    const struct SpanPng *image = a;
    const int factor = GPOINTER_TO_INT(b);
    const unsigned multiplier = (1u << 24) / (unsigned)factor;
    const VipsRect *r = &out->valid;
    const unsigned right = (unsigned)VIPS_RECT_RIGHT(r);
    for (int y = r->top; y < VIPS_RECT_BOTTOM(r); ++y) {
        const uint8_t *record[16];
        unsigned end[16];
        uint64_t colors[16];
        uint64_t sum = 0;
        unsigned x = (unsigned)r->left;
        for (int k = 0; k < factor; ++k) {
            int row = MIN(y * factor + k, image->height - 1);
            const uint8_t *p = image->bytes + image->offsets[row] + 1;
            while (span_end(p) <= x)
                p += 8;
            record[k] = p;
            end[k] = span_end(p);
            colors[k] = associated_lanes(p);
            sum += colors[k];
        }
        uint8_t *dst = VIPS_REGION_ADDR(out, r->left, y);
        while (x < right) {
            unsigned next = right;
            for (int k = 0; k < factor; ++k)
                next = MIN(next, end[k]);
            uint8_t color[4];
            for (unsigned c = 0; c < 4; ++c) {
                const unsigned value = (sum >> (16 * c)) & 65535u;
                color[c] = ((value + (unsigned)factor / 2) * multiplier) >> 24;
            }
            for (; x < next; ++x, dst += 4)
                memcpy(dst, color, 4);
            if (x == right)
                break;
            for (int k = 0; k < factor; ++k) {
                if (end[k] == x) {
                    record[k] += 8;
                    end[k] = span_end(record[k]);
                    sum -= colors[k];
                    colors[k] = associated_lanes(record[k]);
                    sum += colors[k];
                }
            }
        }
    }
    return 0;
}

static int span_box(VipsImage *in, VipsImage *out, int factor)
{
    struct SpanPng *image = g_object_get_data(G_OBJECT(in), "pixstride-associated-spans");
    if (!image || factor < 2 || factor > 16)
        return -1;
    g_object_set_data_full(G_OBJECT(out), "pixstride-span-box-owner",
        g_object_ref(in), g_object_unref);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, in, NULL))
        return -1;
    out->Ysize = (in->Ysize + factor - 1) / factor;
    return vips_image_generate(out, NULL, span_box_generate, NULL, image, GINT_TO_POINTER(factor));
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
    if (image->all_spans) {
        g_object_set_data(G_OBJECT(out), "pixstride-associated-spans", image);
        g_object_set_data(G_OBJECT(out), "pixstride-palette-shrinkv-1", span_box);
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
    *image = (struct SpanPng){ bytes, offsets, h, TRUE };
    for (int row = 0; row < h; ++row)
        if (bytes[offsets[row]] == 0) {
            image->all_spans = FALSE;
            break;
        }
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
