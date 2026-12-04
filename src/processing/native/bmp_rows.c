/* libvips provides full-width strips in order, with one active writer. Store
 * them in final BMP row order while earlier graph regions can be released. */
#include <vips/vips.h>

#if defined(__ARM_NEON)
#include <arm_neon.h>
#endif

/* BGR/BGRA input and RGB/RGBA output use the same red/blue exchange.
 * The validated unpacked strips never overlap, including for 32-bit BMPs
 * whose fourth channel is padding. */
static inline void swap_channels(const unsigned char *restrict src,
    unsigned char *restrict dst, int pixels, int input_bands, int output_bands)
{
#if defined(__ARM_NEON)
    for (; pixels >= 16; pixels -= 16) {
        uint8x16x3_t rgb;
        if (input_bands == 3) {
            const uint8x16x3_t bgr = vld3q_u8(src);
            rgb.val[0] = bgr.val[2];
            rgb.val[1] = bgr.val[1];
            rgb.val[2] = bgr.val[0];
        } else {
            uint8x16x4_t bgra = vld4q_u8(src);
            const uint8x16_t blue = bgra.val[0];
            bgra.val[0] = bgra.val[2];
            bgra.val[2] = blue;
            if (output_bands == 4) {
                vst4q_u8(dst, bgra);
                src += 64;
                dst += 64;
                continue;
            }
            rgb.val[0] = bgra.val[0];
            rgb.val[1] = bgra.val[1];
            rgb.val[2] = bgra.val[2];
        }
        vst3q_u8(dst, rgb);
        src += 16 * input_bands;
        dst += 48;
    }
#endif
    for (int x = 0; x < pixels; ++x) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        if (output_bands == 4)
            dst[3] = src[3];
        src += input_bands;
        dst += output_bands;
    }
}

typedef struct {
    unsigned char *raster;
    size_t stride;
    int width, height, bands, next;
} BmpRows;

static int write_strip(VipsRegion *region, VipsRect *area, void *context)
{
    BmpRows *rows = context;
    if (area->left != 0 || area->width != rows->width ||
        area->top != rows->next || area->height <= 0 ||
        area->height > rows->height - rows->next ||
        !vips_rect_includesrect(&region->valid, area))
        return -1;
    for (int y = area->top; y < VIPS_RECT_BOTTOM(area); y++) {
        const unsigned char *restrict src = VIPS_REGION_ADDR(region, 0, y);
        unsigned char *restrict dst = rows->raster + (rows->height - 1 - y) * rows->stride;
        if (rows->bands == 3)
            swap_channels(src, dst, rows->width, 3, 3);
        else
            swap_channels(src, dst, rows->width, 4, 4);
    }
    rows->next += area->height;
    return 0;
}

int pixstride_bmp_rows(VipsImage *image, unsigned char *out, size_t length, size_t stride)
{
    BmpRows rows = { out, stride, image->Xsize, image->Ysize, image->Bands, 0 };
    if (image->Coding != VIPS_CODING_NONE || image->BandFmt != VIPS_FORMAT_UCHAR ||
        (rows.bands != 3 && rows.bands != 4) || rows.width <= 0 || rows.height <= 0 ||
        stride < (size_t) rows.width * rows.bands || length / stride != (size_t) rows.height ||
        length % stride != 0)
        return -1;
    return vips_sink_disc(image, write_strip, &rows) == 0 && rows.next == rows.height ? 0 : -1;
}

typedef struct {
    const unsigned char *raster;
    size_t stride;
    int height, channels, bands, top_down;
} BmpSource;

static int read_bmp_rows(VipsRegion *out, void *seq, void *a, void *b, gboolean *stop)
{
    (void) seq;
    (void) b;
    (void) stop;
    const BmpSource *src = a;
    const VipsRect *area = &out->valid;
    for (int y = area->top; y < VIPS_RECT_BOTTOM(area); y++) {
        size_t row = src->top_down ? y : src->height - 1 - y;
        const unsigned char *restrict p = src->raster + row * src->stride +
            (size_t) area->left * src->channels;
        unsigned char *restrict q = VIPS_REGION_ADDR(out, area->left, y);
        if (src->channels == 3)
            swap_channels(p, q, area->width, 3, 3);
        else if (src->bands == 4)
            swap_channels(p, q, area->width, 4, 4);
        else
            swap_channels(p, q, area->width, 4, 3);
    }
    return 0;
}

VipsImage *pixstride_bmp_source(const unsigned char *raster, size_t length,
    int width, int height, size_t stride, int channels, int bands, int top_down)
{
    if (!raster || width <= 0 || height <= 0 || (channels != 3 && channels != 4) ||
        (bands != 3 && bands != 4) || bands > channels ||
        (size_t) width > stride / channels || stride > length / (size_t) height)
        return NULL;
    VipsImage *out = vips_image_new();
    BmpSource *ctx = VIPS_NEW(out, BmpSource);
    if (!ctx || vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, NULL)) {
        g_object_unref(out);
        return NULL;
    }
    *ctx = (BmpSource){ raster, stride, height, channels, bands, top_down };
    vips_image_init_fields(out, width, height, bands, VIPS_FORMAT_UCHAR,
        VIPS_CODING_NONE, VIPS_INTERPRETATION_sRGB, 1.0, 1.0);
    if (vips_image_generate(out, NULL, read_bmp_rows, NULL, ctx, NULL)) {
        g_object_unref(out);
        return NULL;
    }
    return out;
}
