/* Fused equivalents of libvips (un)premultiply + cast(UCHAR). Each generator
 * consumes only the requested strip and produces four bytes per pixel. */
#include <vips/vips.h>

void pixstride_premultiply_row(const unsigned char *restrict in,
    unsigned char *restrict out, int width)
{
    for (int x = 0; x < width; x++, in += 4, out += 4) {
        unsigned int alpha = in[3];
        for (int c = 0; c < 3; c++)
            out[c] = (unsigned int) in[c] * alpha / 255;
        out[3] = alpha;
    }
}

static void unpremultiply_row(const unsigned char *restrict in,
    unsigned char *restrict out, int width)
{
    for (int x = 0; x < width; x++, in += 4, out += 4) {
        unsigned int alpha = in[3];
        /* Match libvips' rounded float reciprocal and product: integer
         * division differs by one for some channel/alpha pairs. */
        float factor = alpha ? 255.0f / alpha : 0.0f;
        for (int c = 0; c < 3; c++) {
            float value = factor * in[c];
            out[c] = MIN(value, 255.0f);
        }
        out[3] = alpha;
    }
}

static int generate(VipsRegion *out, void *sequence, void *input,
    void *restore, gboolean *stop)
{
    (void) input;
    (void) stop;
    VipsRegion *in = sequence;
    VipsRect rect = out->valid;
    if (vips_region_prepare(in, &rect))
        return -1;
    for (int y = rect.top; y < VIPS_RECT_BOTTOM(&rect); y++) {
        const unsigned char *src = VIPS_REGION_ADDR(in, rect.left, y);
        unsigned char *dst = VIPS_REGION_ADDR(out, rect.left, y);
        if (restore)
            unpremultiply_row(src, dst, rect.width);
        else
            pixstride_premultiply_row(src, dst, rect.width);
    }
    return 0;
}

int pixstride_rgba8_interpreted(VipsImage *in)
{
    return in->Coding == VIPS_CODING_NONE && in->Type == VIPS_INTERPRETATION_sRGB &&
        in->BandFmt == VIPS_FORMAT_UCHAR && in->Bands == 4;
}

extern VipsImage *pixstride_png_span_associate(VipsImage *in);

VipsImage *pixstride_rgba8_alpha(VipsImage *in, int restore)
{
    if (!pixstride_rgba8_interpreted(in))
        return NULL;
    if (!restore) {
        VipsImage *spans = pixstride_png_span_associate(in);
        if (spans)
            return spans;
    }
    VipsImage *out = vips_image_new();
    if (!out)
        return NULL;
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, in, NULL) ||
        vips_image_generate(out, vips_start_one, generate, vips_stop_one,
            in, GINT_TO_POINTER(restore))) {
        g_object_unref(out);
        return NULL;
    }
    return out;
}
