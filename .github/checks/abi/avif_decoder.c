// Compare independently decoded, nonuniform RGBA images using the installed libheif.
#include <libheif/heif.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { WIDTH = 63, HEIGHT = 47 };

static void require(int condition, const char *message) {
    if (!condition) {
        fprintf(stderr, "AVIF check failed: %s\n", message);
        exit(EXIT_FAILURE);
    }
}

static void checked(struct heif_error error) {
    require(error.code == heif_error_Ok, error.message);
}

static enum heif_chroma layout(int depth) {
    return depth == 8 ? heif_chroma_interleaved_RGBA : heif_chroma_interleaved_RRGGBBAA_LE;
}

static void encode(const char *path, int depth) {
    struct heif_context *context = heif_context_alloc();
    struct heif_encoder *encoder;
    struct heif_image *image;
    const struct heif_encoder_descriptor *first;
    require(context != NULL, "encoder context");
    require(heif_get_encoder_descriptors(heif_compression_AV1, NULL, &first, 1) == 1 &&
            strcmp(heif_encoder_descriptor_get_id_name(first), "aom") == 0, "default AV1 encoder");
    checked(heif_context_get_encoder(context, first, &encoder));
    checked(heif_encoder_set_lossy_quality(encoder, 90));
    checked(heif_image_create(WIDTH, HEIGHT, heif_colorspace_RGB, layout(depth), &image));
    checked(heif_image_add_plane(image, heif_channel_interleaved, WIDTH, HEIGHT, depth));
    size_t stride;
    uint8_t *plane = heif_image_get_plane2(image, heif_channel_interleaved, &stride);
    int bytes = depth == 8 ? 1 : 2;
    require(plane && stride >= (size_t) WIDTH * 4 * bytes, "writable RGBA plane");
    for (int y = 0; y < HEIGHT; ++y) {
        for (int x = 0; x < WIDTH; ++x) {
            int samples[] = {11 * x + 9 * y, 31 * x + 7 * y, 13 * x + 23 * y, 19 * x + 17 * y};
            for (int c = 0; c < 4; ++c) {
                unsigned value = samples[c] & ((1U << depth) - 1);
                uint8_t *out = plane + y * stride + (x * 4 + c) * bytes;
                out[0] = (uint8_t) value;
                if (bytes == 2) {
                    out[1] = (uint8_t) (value >> 8);
                }
            }
        }
    }
    struct heif_encoding_options *options = heif_encoding_options_alloc();
    require(options != NULL, "encoder options");
    if (depth == 10) {
        struct heif_color_profile_nclx *profile = heif_nclx_color_profile_alloc();
        require(profile != NULL, "NCLX profile");
        profile->color_primaries = heif_color_primaries_ITU_R_BT_2020_2_and_2100_0;
        profile->transfer_characteristics = heif_transfer_characteristic_ITU_R_BT_2100_0_PQ;
        profile->matrix_coefficients = heif_matrix_coefficients_ITU_R_BT_2020_2_non_constant_luminance;
        checked(heif_image_set_nclx_color_profile(image, profile));
        options->output_nclx_profile = profile;
    }
    checked(heif_context_encode_image(context, image, encoder, options, NULL));
    heif_nclx_color_profile_free(options->output_nclx_profile);
    heif_encoding_options_free(options);
    checked(heif_context_write_to_file(context, path));
    heif_image_release(image);
    heif_encoder_release(encoder);
    heif_context_free(context);
}

static void decode(const char *path, int depth, const char *id, uint8_t *output) {
    // Fresh contexts prevent libheif from reusing an already selected decoder.
    struct heif_context *context = heif_context_alloc();
    struct heif_image_handle *handle;
    struct heif_image *image;
    struct heif_decoding_options *options = heif_decoding_options_alloc();
    require(context && options, "decoder context and options");
    options->decoder_id = id;
    checked(heif_context_read_from_file(context, path, NULL));
    checked(heif_context_get_primary_image_handle(context, &handle));
    require(heif_image_handle_get_luma_bits_per_pixel(handle) == depth &&
            heif_image_handle_has_alpha_channel(handle), "encoded bit depth and alpha");
    if (depth == 10) {
        struct heif_color_profile_nclx *profile;
        checked(heif_image_handle_get_nclx_color_profile(handle, &profile));
        require(profile->color_primaries == heif_color_primaries_ITU_R_BT_2020_2_and_2100_0 &&
                profile->transfer_characteristics == heif_transfer_characteristic_ITU_R_BT_2100_0_PQ &&
                profile->matrix_coefficients == heif_matrix_coefficients_ITU_R_BT_2020_2_non_constant_luminance,
                "encoded BT.2020 PQ color profile");
        heif_nclx_color_profile_free(profile);
    }
    checked(heif_decode_image(handle, &image, heif_colorspace_RGB, layout(depth), options));
    require(heif_image_get_width(image, heif_channel_interleaved) == WIDTH &&
            heif_image_get_height(image, heif_channel_interleaved) == HEIGHT &&
            heif_image_get_bits_per_pixel_range(image, heif_channel_interleaved) == depth,
            "decoded geometry and bit depth");
    size_t stride, row = WIDTH * 4 * (depth == 8 ? 1 : 2);
    const uint8_t *plane = heif_image_get_plane_readonly2(image, heif_channel_interleaved, &stride);
    require(plane && stride >= row, "decoded RGBA plane");
    for (int y = 0; y < HEIGHT; ++y) {
        memcpy(output + y * row, plane + y * stride, row);
    }
    heif_image_release(image);
    heif_decoding_options_free(options);
    heif_image_handle_release(handle);
    heif_context_free(context);
}

int main(int argc, char **argv) {
    require(argc == 2, "supply a temporary AVIF path");
    checked(heif_init(NULL));
    const struct heif_decoder_descriptor *first;
    require(heif_get_decoder_descriptors(heif_compression_AV1, &first, 1) == 1 &&
            strcmp(heif_decoder_descriptor_get_id_name(first), "dav1d") == 0, "default AV1 decoder");
    uint8_t baseline[WIDTH * HEIGHT * 8], actual[sizeof(baseline)];
    const char *selections[] = {NULL, "dav1d"};
    for (int depth = 8; depth <= 10; depth += 2) {
        size_t bytes = WIDTH * HEIGHT * 4 * (depth == 8 ? 1 : 2);
        encode(argv[1], depth);
        decode(argv[1], depth, "aom", baseline);
        size_t sample = depth == 8 ? 1 : 2;
        size_t center = (HEIGHT / 2 * WIDTH + WIDTH / 2) * 4 * sample;
        require(memcmp(baseline, baseline + center, 3 * sample) != 0 &&
                memcmp(baseline + 3 * sample, baseline + center + 3 * sample, sample) != 0,
                "fixture must have nonuniform RGB and alpha");
        for (size_t i = 0; i < sizeof(selections) / sizeof(selections[0]); ++i) {
            decode(argv[1], depth, selections[i], actual);
            require(memcmp(baseline, actual, bytes) == 0, "RGBA pixels differ from AOM decode");
        }
        printf("AOM, dav1d and default AVIF decoding agree at %d bits including alpha\n", depth);
    }
    heif_deinit();
    return EXIT_SUCCESS;
}
