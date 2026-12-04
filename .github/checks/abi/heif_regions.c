// Check random-access libvips regions against the public libheif RGB decoder.
#include <libheif/heif.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vips/vips.h>

static void checked(struct heif_error error) {
    if (error.code != heif_error_Ok) {
        fprintf(stderr, "HEIF region check failed: %s\n", error.message);
        exit(EXIT_FAILURE);
    }
}

static int failure(int line, int matrix, int width, int height) {
    fprintf(stderr, "HEIF %dx%d matrix %d failed at line %d: %s\n",
            width, height, matrix, line, vips_error_buffer());
    return -1;
}

static int check_regions(const char *path, int width, int height, int matrix, int full_range) {
    struct heif_context *ctx = heif_context_alloc();
    struct heif_color_profile_nclx *profile = heif_nclx_color_profile_alloc();
    struct heif_image *source;
    struct heif_encoder *encoder;
    struct heif_encoding_options *options = heif_encoding_options_alloc();
    if (!ctx || !profile || !options)
        return failure(__LINE__, matrix, width, height);
    checked(heif_image_create(width, height, heif_colorspace_YCbCr, heif_chroma_420, &source));
    const enum heif_channel channels[] = {heif_channel_Y, heif_channel_Cb, heif_channel_Cr};
    for (int k = 0; k < 3; ++k) {
        int w = k ? (width + 1) / 2 : width;
        int h = k ? (height + 1) / 2 : height;
        checked(heif_image_add_plane(source, channels[k], w, h, 8));
        size_t stride;
        uint8_t *plane = heif_image_get_plane2(source, channels[k], &stride);
        if (!plane || stride < (size_t)w)
            return failure(__LINE__, matrix, width, height);
        for (int y = 0; y < h; ++y)
            for (int x = 0; x < w; ++x)
                plane[(size_t)y * stride + x] = (uint8_t)(x * (17 + 6*k) + y * (31 - 4*k));
    }
    profile->matrix_coefficients = matrix;
    profile->full_range_flag = full_range;
    checked(heif_image_set_nclx_color_profile(source, profile));
    options->output_nclx_profile = profile;
    checked(heif_context_get_encoder_for_format(ctx, heif_compression_AV1, &encoder));
    checked(heif_encoder_set_parameter_string(encoder, "chroma", "420"));
    checked(heif_context_encode_image(ctx, source, encoder, options, NULL));
    checked(heif_context_write_to_file(ctx, path));
    heif_encoder_release(encoder);
    heif_encoding_options_free(options);
    heif_nclx_color_profile_free(profile);
    heif_image_release(source);
    heif_context_free(ctx);

    ctx = heif_context_alloc();
    struct heif_image_handle *handle;
    struct heif_image *rgb;
    gchar *encoded = NULL;
    gsize length = 0;
    if (!g_file_get_contents(path, &encoded, &length, NULL))
        return failure(__LINE__, matrix, width, height);
    checked(heif_context_read_from_memory_without_copy(ctx, encoded, length, NULL));
    checked(heif_context_get_primary_image_handle(ctx, &handle));
    checked(heif_decode_image(handle, &rgb, heif_colorspace_RGB, heif_chroma_interleaved_RGB, NULL));
    size_t stride;
    const uint8_t *reference = heif_image_get_plane_readonly2(rgb, heif_channel_interleaved, &stride);
    VipsImage *image = vips_image_new_from_buffer(encoded, length, "", NULL);
    if (!reference || !image || image->Xsize != width || image->Ysize != height || image->Bands != 3)
        return failure(__LINE__, matrix, width, height);
    VipsRegion *region = vips_region_new(image);
    const int widths[] = {1, 2, 15, 16, 17, 31, 32, 35};
    for (int i = 0; i < 8; ++i) {
        int w = widths[i];
        for (int left = 0; left <= width-w; ++left) {
            int top = (left * 3 + w) % (height - 3);
            VipsRect box = {left, top, w, 3};
            if (vips_region_prepare(region, &box))
                return failure(__LINE__, matrix, width, height);
            for (int y = top; y < top + 3; ++y)
                if (memcmp(VIPS_REGION_ADDR(region, left, y),
                           reference + (size_t)y * stride + left * 3, (size_t)w * 3)) {
                    const uint8_t *actual = VIPS_REGION_ADDR(region, left, y);
                    const uint8_t *wanted = reference + (size_t)y * stride + left * 3;
                    fprintf(stderr, "Region differs at (%d,%d), width %d. First RGB %d,%d,%d vs %d,%d,%d\n",
                            left, y, w, actual[0], actual[1], actual[2], wanted[0], wanted[1], wanted[2]);
                    return failure(__LINE__, matrix, width, height);
                }
        }
    }
    g_object_unref(region);
    g_object_unref(image);
    heif_image_release(rgb);
    heif_image_handle_release(handle);
    heif_context_free(ctx);
    g_free(encoded);
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2 || VIPS_INIT(argv[0]))
        return EXIT_FAILURE;
    vips_cache_set_max(0);
    int result = check_regions(argv[1], 68, 54, 6, 1) ||
                 check_regions(argv[1], 67, 53, 6, 1) ||
                 check_regions(argv[1], 67, 53, 5, 1) ||
                 check_regions(argv[1], 68, 54, 1, 0);
    vips_shutdown();
    return result ? EXIT_FAILURE : EXIT_SUCCESS;
}
