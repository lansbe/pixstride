#include <stdint.h>
#include <string.h>
#include <vips/vips.h>
#if defined(__AARCH64EL__)
#include <arm_neon.h>
#elif defined(__SSE2__)
#include <emmintrin.h>
#endif

/* These two records also have repr(C) in png_rgb_runs.rs. A zero count denotes
 * a raw RGB row. Other rows have increasing start columns beginning at zero. */
struct RgbRun {
    uint32_t x, rgb;
};
struct RgbRow {
    uint32_t offset, count;
};
struct RgbSource {
    const struct RgbRow *rows;
    const struct RgbRun *runs;
    const uint8_t *raw;
    int height;
};

static inline uint32_t rgb_value(const uint8_t *p)
{
    return p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16);
}

static inline uint32_t row_color(const uint8_t *p, uint32_t previous, int sub)
{
    if (!sub)
        return rgb_value(p);
    return (uint8_t)(previous + p[0]) | ((uint32_t)(uint8_t)((previous >> 8) + p[1]) << 8) |
           ((uint32_t)(uint8_t)((previous >> 16) + p[2]) << 16);
}

#if defined(__AARCH64EL__)
/* Each nibble of the mask describes one pixel. For Sub a nonzero channel
 * changes the previous pixel. On reconstructed rows compare neighbors. */
static inline uint64_t changed_pixels(const uint8_t *p, int sub)
{
    uint8x16x3_t v = vld3q_u8(p);
    if (!sub) {
        const uint8x16x3_t prev = vld3q_u8(p - 3);
        for (int c = 0; c < 3; c++)
            v.val[c] = veorq_u8(v.val[c], prev.val[c]);
    }
    const uint8x16_t diff = vorrq_u8(v.val[0], vorrq_u8(v.val[1], v.val[2]));
    const uint8x8_t packed = vshrn_n_u16(vreinterpretq_u16_u8(vtstq_u8(diff, diff)), 4);
    return vget_lane_u64(vreinterpret_u64_u8(packed), 0);
}
#elif defined(__SSE2__)
/* x86 movemask generates one bit per changed channel. */
static inline uint64_t changed_pixels(const uint8_t *p, int sub)
{
    uint64_t mask = 0;
    for (unsigned i = 0; i < 3; ++i, p += 16) {
        const __m128i channels = _mm_loadu_si128((const __m128i *)p);
        const __m128i prev = sub ? _mm_setzero_si128() : _mm_loadu_si128((const __m128i *)(p - 3));
        unsigned equal = (unsigned)_mm_movemask_epi8(_mm_cmpeq_epi8(channels, prev));
        mask |= (uint64_t)(equal ^ 0xffffu) << (16 * i);
    }
    return mask;
}
#endif

int pixstride_rgb_record(const uint8_t *row, int width, int sub, struct RgbRun *runs, int cap)
{
    uint32_t color = rgb_value(row);
    int count = 1, x = 1;
    runs[0] = (struct RgbRun){0, color};
#if defined(__AARCH64EL__) || defined(__SSE2__)
    for (; x + 16 <= width; x += 16) {
        const uint8_t *p = row + 3 * x;
        uint64_t mask = changed_pixels(p, sub);
        while (mask) {
            if (count == cap)
                return 0;
            const unsigned bit = (unsigned)__builtin_ctzll(mask);
#if defined(__AARCH64EL__)
            const unsigned pixel = bit / 4;
            mask &= ~(UINT64_C(15) << (4 * pixel));
#else
            const unsigned pixel = bit / 3;
            mask &= ~(UINT64_C(7) << (3 * pixel));
#endif
            color = row_color(p + 3 * pixel, color, sub);
            runs[count++] = (struct RgbRun){x + pixel, color};
        }
    }
#endif
    for (; x < width; ++x) {
        const uint32_t next = row_color(row + 3 * x, color, sub);
        if (next != color) {
            if (count == cap)
                return 0;
            color = next;
            runs[count++] = (struct RgbRun){(unsigned)x, color};
        }
    }
    return count;
}

static unsigned first_run(const struct RgbRun *runs, unsigned count, unsigned column)
{
    unsigned lo = 0, hi = count;
    while (lo + 1 < hi) {
        unsigned middle = (lo + hi) / 2;
        if (runs[middle].x <= column)
            lo = middle;
        else
            hi = middle;
    }
    return lo;
}

static void fill_rgb(uint8_t *dst, uint32_t color, int count)
{
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
    const uint64_t tile = (uint64_t)color | ((uint64_t)color << 24) | ((uint64_t)color << 48);
    /* Lay down complete RGB periods. A final overlapping copy ends at the
     * last pixel even when its start falls between channels. */
    const uint64_t after_one = (tile >> 8) | (tile << 16);
    const uint64_t after_two = (tile >> 16) | (tile << 8);
    while (count >= 8) {
        memcpy(dst, &tile, 8);
        memcpy(dst + 8, &after_two, 8);
        memcpy(dst + 16, &after_one, 8);
        dst += 24;
        count -= 8;
    }
    if (count >= 3) {
        memcpy(dst, &tile, 8);
        if (count >= 6)
            memcpy(dst + 8, &after_two, 8);
        memcpy(dst + 3 * count - 8, &after_one, 8);
    } else if (count == 2) {
        memcpy(dst, &tile, 4);
        memcpy(dst + 2, &after_two, 4);
    } else if (count) {
        memcpy(dst, &color, 3);
    }
#else
    for (int i = 0; i < count; ++i, dst += 3) {
        dst[0] = color;
        dst[1] = color >> 8;
        dst[2] = color >> 16;
    }
#endif
}

void pixstride_rgb_expand(uint8_t *dst, const struct RgbRun *runs, unsigned count, int left, int width)
{
    const int right = left + width;
    unsigned i = left ? first_run(runs, count, left) : 0;
    for (int x = left; x < right; ++i) {
        const int end = i + 1 < count ? MIN(right, (int)runs[i + 1].x) : right;
        fill_rgb(dst, runs[i].rgb, end - x);
        dst += 3 * (end - x);
        x = end;
    }
}

static int generate_rgb(VipsRegion *out, void *seq, void *a, void *b, gboolean *stop)
{
    (void)seq;
    (void)b;
    (void)stop;
    const struct RgbSource *source = a;
    const VipsRect *r = &out->valid;
    for (int y = r->top; y < VIPS_RECT_BOTTOM(r); ++y) {
        const struct RgbRow *row = source->rows + y;
        uint8_t *dst = VIPS_REGION_ADDR(out, r->left, y);
        if (row->count)
            pixstride_rgb_expand(dst, source->runs + row->offset, row->count, r->left, r->width);
        else
            memcpy(dst, source->raw + row->offset + 3 * r->left, 3u * r->width);
    }
    return 0;
}

/* At most 16 rows of 8-bit colors fit into independent 16-bit sums. Each
 * change contributes its new color minus the preceding one. Adding the
 * differences across columns gives the same sum as expanding every pixel. */
static inline uint64_t lanes(uint32_t rgb)
{
    return (rgb & 255u) | ((uint64_t)((rgb >> 8) & 255u) << 16) | ((uint64_t)(rgb >> 16) << 32);
}

static void accumulate_changes(uint64_t *delta, const struct RgbSource *source, int y,
                               const VipsRect *area)
{
    const struct RgbRow *row = source->rows + y;
    uint64_t previous = 0;
    if (row->count) {
        const struct RgbRun *runs = source->runs + row->offset;
        unsigned first = first_run(runs, row->count, area->left);
        for (unsigned i = first; i < row->count && (int)runs[i].x < VIPS_RECT_RIGHT(area); ++i) {
            const uint64_t value = lanes(runs[i].rgb);
            delta[MAX(0, (int)runs[i].x - area->left)] += value - previous;
            previous = value;
        }
    } else {
        const uint8_t *p = source->raw + row->offset + 3 * area->left;
        for (int x = 0; x < area->width; ++x, p += 3) {
            const uint64_t value = lanes(rgb_value(p));
            delta[x] += value - previous;
            previous = value;
        }
    }
}

static int generate_shrink(VipsRegion *out, void *seq, void *data, void *context, gboolean *stop)
{
    (void)seq;
    (void)stop;
    const struct RgbSource *source = data;
    const int factor = GPOINTER_TO_INT(context);
    const unsigned multiplier = (1u << 24) / (unsigned)factor;
    const VipsRect *r = &out->valid;
    uint64_t *delta = g_try_new(uint64_t, r->width);
    if (!delta)
        return -1;
    for (int y = r->top; y < VIPS_RECT_BOTTOM(r); ++y) {
        memset(delta, 0, (size_t)r->width * sizeof(*delta));
        for (int k = 0; k < factor; ++k)
            accumulate_changes(delta, source, MIN(y * factor + k, source->height - 1), r);
        uint8_t *dst = VIPS_REGION_ADDR(out, r->left, y);
        uint64_t sum = 0;
        for (int x = 0; x < r->width; ++x, dst += 3) {
            sum += delta[x];
            for (int c = 0; c < 3; ++c) {
                const unsigned total = (unsigned)((sum >> (16 * c)) & 0xffff);
                dst[c] = ((total + (unsigned)factor / 2) * multiplier) >> 24;
            }
        }
    }
    g_free(delta);
    return 0;
}

static int shrink_rgb(VipsImage *in, VipsImage *out, int factor)
{
    struct RgbSource *source = g_object_get_data(G_OBJECT(in), "pixstride-rgb-source");
    if (!source || factor < 2 || factor > 16)
        return -1;
    g_object_set_data_full(G_OBJECT(out), "pixstride-rgb-owner", g_object_ref(in), g_object_unref);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, in, NULL))
        return -1;
    out->Ysize = (in->Ysize + factor - 1) / factor;
    return vips_image_generate(out, NULL, generate_shrink, NULL, source, GINT_TO_POINTER(factor));
}

VipsImage *pixstride_rgb_source(const struct RgbRow *rows, const struct RgbRun *runs,
                                const uint8_t *raw, int width, int height)
{
    VipsImage *out = vips_image_new();
    if (!out)
        return NULL;
    struct RgbSource *source = g_try_new(struct RgbSource, 1);
    if (!source) {
        g_object_unref(out);
        return NULL;
    }
    *source = (struct RgbSource){rows, runs, raw, height};
    g_object_set_data_full(G_OBJECT(out), "pixstride-rgb-source", source, g_free);
    g_object_set_data(G_OBJECT(out), "pixstride-palette-shrinkv-1", shrink_rgb);
    vips_image_init_fields(out, width, height, 3, VIPS_FORMAT_UCHAR, VIPS_CODING_NONE,
                           VIPS_INTERPRETATION_sRGB, 1, 1);
    if (vips_image_pipelinev(out, VIPS_DEMAND_STYLE_THINSTRIP, NULL) ||
        vips_image_generate(out, NULL, generate_rgb, NULL, source, NULL)) {
        g_object_unref(out);
        return NULL;
    }
    return out;
}
