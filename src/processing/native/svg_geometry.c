/* Optional Linux SVG renderer. The SVG has already passed the worker's
 * document limits and static geometry checks. No file loaders are built. */
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <thorvg_capi.h>

static pthread_once_t once = PTHREAD_ONCE_INIT;
static bool initialized;

static void init_engine(void)
{
    initialized = tvg_engine_init(0) == TVG_RESULT_SUCCESS;
}

__attribute__((visibility("default")))
int pixstride_svg_render_window_v1(const char *svg, uint32_t size, uint32_t *rgba,
                            int width, int height, int x, int y, int target_width, int target_height)
{
    if (x < 0 || y < 0 || target_width <= 0 || target_height <= 0 ||
        width < target_width || height < target_height ||
        x > width - target_width || y > height - target_height) return -1;
    if (pthread_once(&once, init_engine) || !initialized)
        return -1;
    Tvg_Canvas canvas = tvg_swcanvas_create(0);
    Tvg_Paint picture = tvg_picture_new();
    int status = -1;
    float original_width = 0, original_height = 0;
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
    picture = NULL; /* the canvas owns the picture now */
    if (tvg_canvas_draw(canvas, true) == TVG_RESULT_SUCCESS &&
        tvg_canvas_sync(canvas) == TVG_RESULT_SUCCESS)
        status = 0;
done:
    if (picture) tvg_paint_unref(picture, true);
    if (canvas) tvg_canvas_destroy(canvas);
    return status;
}

__attribute__((visibility("default")))
int pixstride_svg_render_v1(const char *svg, uint32_t size, uint32_t *rgba,
                            int width, int height)
{
    return pixstride_svg_render_window_v1(svg, size, rgba, width, height,
                                          0, 0, width, height);
}
