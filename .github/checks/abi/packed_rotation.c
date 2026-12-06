#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <vips/vips.h>

/* Compare complete and cropped requests, including partial transpose tiles
 * and source regions whose row stride differs from their byte width. */
static int check(VipsImage *src, const uint8_t *data, int w, int h,
                 int bytes, VipsAngle angle, int inset) {
    VipsImage *rotated = NULL, *region = NULL;
    size_t length = 0;
    uint8_t *output = NULL;
    int ok = 0;
    if (vips_rot(src, &rotated, angle, NULL)) goto done;
    const int rw = angle == VIPS_ANGLE_D180 ? w : h;
    const int rh = angle == VIPS_ANGLE_D180 ? h : w;
    const int ow = rw - 2 * inset, oh = rh - 2 * inset;
    if (rotated->Xsize != rw || rotated->Ysize != rh ||
        vips_crop(rotated, &region, inset, inset, ow, oh, NULL)) goto done;
    output = vips_image_write_to_memory(region, &length);
    if (!output || length != (size_t)ow * oh * bytes) goto done;
    for (int y = 0; y < oh; ++y) {
        for (int x = 0; x < ow; ++x) {
            const int rx = x + inset, ry = y + inset;
            const int sx = angle == VIPS_ANGLE_D90 ? ry :
                           angle == VIPS_ANGLE_D180 ? w - 1 - rx : w - 1 - ry;
            const int sy = angle == VIPS_ANGLE_D90 ? h - 1 - rx :
                           angle == VIPS_ANGLE_D180 ? h - 1 - ry : rx;
            if (memcmp(output + ((size_t)y * ow + x) * bytes,
                       data + ((size_t)sy * w + sx) * bytes, bytes)) goto done;
        }
    }
    ok = 1;
done:
    g_free(output);
    VIPS_UNREF(region);
    VIPS_UNREF(rotated);
    return ok;
}

/* Mirror a cropped area: every inset changes where the sixteen-byte steps
 * of the reversed copy end in the row. */
static int check_flip(VipsImage *src, const uint8_t *data, int w, int h,
                      int bytes, VipsDirection direction, int inset) {
    VipsImage *flipped = NULL, *region = NULL;
    size_t length = 0;
    uint8_t *output = NULL;
    int ok = 0;
    const int ow = w - inset, oh = h - 2;
    if (vips_flip(src, &flipped, direction, NULL) ||
        vips_crop(flipped, &region, inset, 1, ow, oh, NULL)) goto done;
    output = vips_image_write_to_memory(region, &length);
    if (!output || length != (size_t)ow * oh * bytes) goto done;
    for (int y = 0; y < oh; ++y) {
        for (int x = 0; x < ow; ++x) {
            const int fx = x + inset, fy = y + 1;
            const int sx = direction == VIPS_DIRECTION_HORIZONTAL ? w - 1 - fx : fx;
            const int sy = direction == VIPS_DIRECTION_HORIZONTAL ? fy : h - 1 - fy;
            if (memcmp(output + ((size_t)y * ow + x) * bytes,
                       data + ((size_t)sy * w + sx) * bytes, bytes)) goto done;
        }
    }
    ok = 1;
done:
    g_free(output);
    VIPS_UNREF(region);
    VIPS_UNREF(flipped);
    return ok;
}

int main(int argc, char **argv) {
    (void)argc;
    if (VIPS_INIT(argv[0])) return 1;
    static uint8_t data[137 * 71 * 8];
    for (size_t i = 0; i < sizeof(data); ++i)
        data[i] = (uint8_t)((i * 13) ^ (i >> 5));
    for (int bands = 1; bands <= 4; ++bands) {
        for (int wide = 0; wide <= 1; ++wide) {
            const int bytes = bands * (wide + 1);
            VipsImage *src = vips_image_new_from_memory(
                data, sizeof(data), 137, 71, bands,
                wide ? VIPS_FORMAT_USHORT : VIPS_FORMAT_UCHAR);
            if (!src) return 1;
            for (int angle = VIPS_ANGLE_D90; angle <= VIPS_ANGLE_D270; ++angle) {
                for (int inset = 0; inset <= 3; inset += 3) {
                    if (!check(src, data, 137, 71, bytes, angle, inset)) {
                        fprintf(stderr, "rotation mismatch (%d %d %d)\n", bytes, angle, inset);
                        return 1;
                    }
                }
            }
            for (int inset = 0; inset <= 136; ++inset) {
                if (inset <= 33 && 2 * inset < 71 &&
                    !check(src, data, 137, 71, bytes, VIPS_ANGLE_D180, inset)) {
                    fprintf(stderr, "half-turn mismatch (%d %d)\n", bytes, inset);
                    return 1;
                }
                for (int direction = VIPS_DIRECTION_HORIZONTAL;
                     direction <= VIPS_DIRECTION_VERTICAL; ++direction) {
                    if (!check_flip(src, data, 137, 71, bytes, direction, inset)) {
                        fprintf(stderr, "flip mismatch (%d %d %d)\n", bytes, direction, inset);
                        return 1;
                    }
                }
            }
            g_object_unref(src);
        }
    }
    vips_shutdown();
    return 0;
}
