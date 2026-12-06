/* The renderer draws a target as horizontal bands to bound its working
 * memory. Compare each banded render with a single pass over the same canvas:
 * translucent edges, group opacity and gradients must give the same bytes. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <thorvg_capi.h>

int pixstride_svg_render_window_v1(const char *svg, uint32_t size, uint32_t *rgba, int width,
                                   int height, int x, int y, int target_width, int target_height);
int pixstride_svg_band_rows_v1(int width, int height, int target_width, int target_height);

static uint32_t state = 90217;
static double next(double low, double high)
{
    state = state * 1664525u + 1013904223u;
    return low + (high - low) * (state >> 8) / 16777216.0;
}

/* No backdrop: every edge keeps partial alpha, which a second conversion
 * from premultiplied colour would change. */
static size_t document(char *out, size_t room)
{
    size_t used = (size_t) snprintf(out, room,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"600\" "
        "viewBox=\"0 0 800 600\"><defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">"
        "<stop offset=\"0\" stop-color=\"#ff8800\" stop-opacity=\"0.9\"/>"
        "<stop offset=\"1\" stop-color=\"#0044ff\"/></linearGradient></defs>");
    for (int i = 0; i < 90 && used + 600 < room; i++) {
        const double x = next(-50, 750), y = next(-50, 550);
        const char *fill = i % 3 ? "#3a7bd5" : "url(#g)";
        const char *alpha = i % 4 == 1 ? " fill-opacity=\"0.5\"" : i % 4 == 2 ? " opacity=\"0.35\"" : "";
        if (i % 7 == 3)
            used += (size_t) snprintf(out + used, room - used,
                "<g opacity=\"0.6\" transform=\"translate(3.5 -2.25)\">");
        switch (i % 5) {
        case 0:
            used += (size_t) snprintf(out + used, room - used,
                "<circle cx=\"%.2f\" cy=\"%.2f\" r=\"%.2f\" fill=\"%s\"%s/>", x, y, next(5, 160), fill, alpha);
            break;
        case 1:
            used += (size_t) snprintf(out + used, room - used,
                "<ellipse cx=\"%.2f\" cy=\"%.2f\" rx=\"%.2f\" ry=\"%.2f\" fill=\"%s\"%s "
                "transform=\"rotate(%.0f %.1f %.1f)\"/>", x, y, next(5, 200), next(5, 90), fill, alpha,
                next(0, 360), x, y);
            break;
        case 2:
            used += (size_t) snprintf(out + used, room - used,
                "<rect x=\"%.2f\" y=\"%.2f\" width=\"%.2f\" height=\"%.2f\" rx=\"%.1f\" fill=\"%s\"%s/>",
                x, y, next(5, 300), next(5, 300), next(0, 30), fill, alpha);
            break;
        case 3:
            used += (size_t) snprintf(out + used, room - used,
                "<polygon points=\"%.1f,%.1f %.1f,%.1f %.1f,%.1f %.1f,%.1f %.1f,%.1f\" "
                "fill=\"%s\" fill-rule=\"evenodd\"%s/>", x, y, x + next(-150, 150), y + next(-150, 150),
                x + next(-150, 150), y + next(-150, 150), x + next(-150, 150), y + next(-150, 150),
                x + next(-150, 150), y + next(-150, 150), fill, alpha);
            break;
        default:
            used += (size_t) snprintf(out + used, room - used,
                "<path d=\"M%.1f %.1f Q%.1f %.1f %.1f %.1f C%.1f %.1f %.1f %.1f %.1f %.1f Z\" "
                "fill=\"%s\"%s/>", x, y, next(0, 800), next(0, 600), next(0, 800), next(0, 600),
                next(0, 800), next(0, 600), next(0, 800), next(0, 600), next(0, 800), next(0, 600),
                fill, alpha);
        }
        if (i % 7 == 3)
            used += (size_t) snprintf(out + used, room - used, "</g>");
    }
    return used + (size_t) snprintf(out + used, room - used, "</svg>");
}

/* The renderer's own steps, with one draw of the whole target. */
static int single_pass(const char *svg, uint32_t size, uint32_t *rgba, int width, int height,
                       int x, int y, int target_width, int target_height)
{
    Tvg_Canvas canvas = tvg_swcanvas_create(0);
    Tvg_Paint picture = tvg_picture_new();
    float original_width = 0, original_height = 0;
    int status = -1;
    if (!canvas || !picture ||
        tvg_swcanvas_set_target(canvas, rgba, target_width, target_width, target_height,
                                TVG_COLORSPACE_ABGR8888S) != TVG_RESULT_SUCCESS ||
        tvg_picture_load_data(picture, svg, size, "svg", NULL, false) != TVG_RESULT_SUCCESS ||
        tvg_picture_get_size(picture, &original_width, &original_height) != TVG_RESULT_SUCCESS ||
        !(original_width > 0 && original_height > 0))
        goto done;
    float sx = width / original_width, sy = height / original_height;
    float scale = sx < sy ? sx : sy;
    Tvg_Matrix transform = {scale, 0, (width - original_width * scale) / 2 - x,
                            0, scale, (height - original_height * scale) / 2 - y,
                            0, 0, 1};
    if (tvg_paint_set_transform(picture, &transform) != TVG_RESULT_SUCCESS ||
        tvg_canvas_add(canvas, picture) != TVG_RESULT_SUCCESS)
        goto done;
    picture = NULL;
    if (tvg_canvas_draw(canvas, true) == TVG_RESULT_SUCCESS &&
        tvg_canvas_sync(canvas) == TVG_RESULT_SUCCESS)
        status = 0;
done:
    if (picture) tvg_paint_unref(picture, true);
    if (canvas) tvg_canvas_destroy(canvas);
    return status;
}

int main(void)
{
    /* Width, height, then the window: left, top, width, height. */
    static const int renders[][6] = {
        {800, 600, 0, 0, 800, 600},     {1333, 1000, 0, 0, 1333, 1000}, {411, 700, 0, 0, 411, 700},
        {97, 200, 0, 0, 97, 200},       {640, 129, 0, 0, 640, 129},     {2400, 1800, 0, 0, 2400, 1800},
        {1600, 1200, 300, 250, 700, 600}, {900, 2000, 0, 0, 900, 2000},
        {1000, 800, 100, 150, 800, 600}, {2000, 1500, 500, 400, 400, 300},
    };
    static char svg[65536];
    const uint32_t size = (uint32_t) document(svg, sizeof(svg));
    int partial = 0, banded = 0;
    for (size_t i = 0; i < sizeof(renders) / sizeof(renders[0]); i++) {
        const int *r = renders[i];
        const size_t pixels = (size_t) r[4] * r[5];
        uint32_t *bands = calloc(pixels, 4), *whole = calloc(pixels, 4);
        if (!bands || !whole ||
            pixstride_svg_render_window_v1(svg, size, bands, r[0], r[1], r[2], r[3], r[4], r[5]) ||
            single_pass(svg, size, whole, r[0], r[1], r[2], r[3], r[4], r[5])) {
            fprintf(stderr, "SVG render %zu failed\n", i);
            return 1;
        }
        if (memcmp(bands, whole, pixels * 4)) {
            fprintf(stderr, "banded SVG render %zu differs from a single pass\n", i);
            return 1;
        }
        for (size_t p = 0; p < pixels; p++)
            partial += (whole[p] >> 24) != 0 && (whole[p] >> 24) != 255;
        banded += pixstride_svg_band_rows_v1(r[0], r[1], r[4], r[5]) < r[5];
        free(bands);
        free(whole);
    }
    /* The comparison means nothing without bands and translucent pixels. A
     * whole raster gets up to eight bands, a window its share of them. */
    if (banded != 9 || partial < 10000 || pixstride_svg_band_rows_v1(90, 128, 90, 128) != 128 ||
        pixstride_svg_band_rows_v1(90, 129, 90, 129) != 65 ||
        pixstride_svg_band_rows_v1(3000, 4000, 3000, 4000) != 500 ||
        pixstride_svg_band_rows_v1(1600, 1200, 700, 600) != 300 ||
        pixstride_svg_band_rows_v1(1000, 800, 800, 600) != 120 ||
        pixstride_svg_band_rows_v1(4004, 3003, 1440, 1080) != 1080)
        return 1;
    printf("%d banded SVG renders match a single pass (%d translucent pixels)\n", banded, partial);
    return 0;
}
