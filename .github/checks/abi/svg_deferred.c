/* Check the distribution loader and exercise real pixel evaluation after
 * libvips registers its SVG operations in a fresh Linux process. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <vips/vips.h>

static int backend_loaded(void)
{
    void *handle = dlopen("librsvg-2.so.2", RTLD_NOW | RTLD_NOLOAD);
    if (!handle)
        return 0;
    dlclose(handle);
    return 1;
}

int main(void)
{
    static const char svg[] =
        "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='5'>"
        "<rect width='9' height='5' fill='#f04020'/></svg>";
    VipsImage *image = NULL;
    unsigned char *pixels = NULL;
    size_t size = 0;
    int ok = 0;
    if (VIPS_INIT("pixstride-svg-loader") || backend_loaded() ||
        !vips_type_find("VipsOperation", "svgload_buffer"))
        return 1;
    if (vips_svgload_buffer((void *)svg, sizeof(svg) - 1, &image, NULL))
        goto done;
    pixels = vips_image_write_to_memory(image, &size);
    if (!pixels || !backend_loaded() || size != 9 * 5 * 4)
        goto done;
    for (size_t i = 0; i < size; i += 4)
        if (memcmp(pixels + i, (unsigned char[]){240, 64, 32, 255}, 4))
            goto done;
    ok = 1;
done:
    g_free(pixels);
    VIPS_UNREF(image);
    if (!ok)
        fprintf(stderr, "SVG backend did not render the expected raster: %s\n", vips_error_buffer());
    vips_shutdown();
    return !ok;
}
