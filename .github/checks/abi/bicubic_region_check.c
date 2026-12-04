#include <vips/vips.h>
#include <stdint.h>
#include <string.h>

/* A distinct method pointer forces affine to evaluate each pixel through
 * the public bicubic interpolator, including its normal edge handling. */
typedef VipsInterpolate ScalarBicubic;
typedef VipsInterpolateClass ScalarBicubicClass;
G_DEFINE_TYPE(ScalarBicubic, scalar_bicubic, VIPS_TYPE_INTERPOLATE)

static VipsInterpolate *bicubic;
static void scalar_pixel(VipsInterpolate *self, void *out, VipsRegion *in,
                         double x, double y) {
    (void)self;
    vips_interpolate(bicubic, out, in, x, y);
}
static void scalar_bicubic_class_init(ScalarBicubicClass *klass) {
    VIPS_OBJECT_CLASS(klass)->nickname = "pixstride-test-scalar-bicubic";
    VIPS_OBJECT_CLASS(klass)->description = "Reference bicubic pixel interpolation";
    klass->interpolate = scalar_pixel;
    klass->window_size = 4;
}
static void scalar_bicubic_init(ScalarBicubic *self) { (void)self; }

static int compare(VipsImage *src, VipsInterpolate *scalar, const double *m,
                   VipsExtend extend) {
    VipsInterpolate *methods[] = { scalar, bicubic };
    void *pixels[2] = { NULL, NULL };
    size_t bytes[2] = { 0, 0 };
    int ok = 0;
    for (int i = 0; i < 2; ++i) {
        VipsImage *out = NULL;
        if (vips_affine(src, &out, m[0], m[1], m[2], m[3],
                        "interpolate", methods[i], "odx", m[4], "ody", m[5],
                        "extend", extend, "premultiplied", TRUE, NULL)) goto done;
        pixels[i] = vips_image_write_to_memory(out, &bytes[i]);
        g_object_unref(out);
        if (!pixels[i]) goto done;
    }
    ok = bytes[0] == bytes[1] && !memcmp(pixels[0], pixels[1], bytes[0]);
done:
    g_free(pixels[0]);
    g_free(pixels[1]);
    return ok;
}

int main(int argc, char **argv) {
    (void)argc;
    if (VIPS_INIT(argv[0])) return 1;
    vips_cache_set_max(0);
    bicubic = vips_interpolate_new("bicubic");
    VipsInterpolate *scalar = g_object_new(scalar_bicubic_get_type(), NULL);
    if (!bicubic || !scalar) return 1;
    static const double matrix[][6] = {
        {1.6,0,0,2,.51,-.25}, {.8,0,0,2,.1,.4}, {2,0,0,1,-.25,.1},
        {.3,0,0,.7,0,0}, {1.05,0,0,1.07,-1.3,2.2}, {-.9,0,0,2,0,0},
        {1,.15,-.2,1,.1,.4}, {3.1,0,0,1.01,.4999,.5001}, {1,0,0,3,19.5,-16.5}
    };
    static uint8_t data[231 * 158 * 5];
    uint32_t state = 783;
    for (size_t i = 0; i < sizeof(data); ++i) {
        state = state * 1664525u + 1013904223u;
        data[i] = (uint8_t)((state >> 24) ^ (i / 17));
    }
    for (int bands = 1; bands <= 5; ++bands) {
        for (int narrow = 0; narrow < 2; ++narrow) {
            VipsImage *src = vips_image_new_from_memory(data, sizeof(data),
                narrow ? 7 : 231, narrow ? 13 : 158, bands, VIPS_FORMAT_UCHAR);
            if (!src) return 1;
            for (size_t i = 0; i < G_N_ELEMENTS(matrix); ++i) {
                if (!compare(src, scalar, matrix[i],
                             i % 2 ? VIPS_EXTEND_MIRROR : VIPS_EXTEND_COPY)) {
                    g_printerr("bicubic mismatch: bands=%d narrow=%d matrix=%zu\n",
                               bands, narrow, i);
                    return 1;
                }
            }
            g_object_unref(src);
        }
    }
    g_object_unref(scalar);
    g_object_unref(bicubic);
    vips_shutdown();
    return 0;
}
