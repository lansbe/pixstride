/* libvips provides full-width strips in order, with one active writer. Store
 * them in final BMP row order while earlier graph regions can be released. */
#include <vips/vips.h>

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
        if (rows->bands == 3) {
            for (int x = 0; x < rows->width; x++, src += 3, dst += 3) {
                dst[0] = src[2]; dst[1] = src[1]; dst[2] = src[0];
            }
        } else {
            for (int x = 0; x < rows->width; x++, src += 4, dst += 4) {
                dst[0] = src[2]; dst[1] = src[1]; dst[2] = src[0]; dst[3] = src[3];
            }
        }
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
