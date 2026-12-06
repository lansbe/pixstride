/* Decode a metadata-free static WebP into its final straight-alpha layout. */
#include <stddef.h>
#include <webp/decode.h>

int pixstride_webp_header(const unsigned char *input, size_t length, int shape[3])
{
    WebPBitstreamFeatures features;
    if (WebPGetFeatures(input, length, &features) != VP8_STATUS_OK || features.has_animation)
        return -1;
    shape[0] = features.width;
    shape[1] = features.height;
    shape[2] = features.has_alpha ? 4 : 3;
    return 0;
}

int pixstride_read_webp(const unsigned char *input, size_t length,
                        const int original[2], const int output[2],
                        int bands, int scaled, int crop_left, int threads,
                        unsigned char *pixels, size_t capacity)
{
    WebPDecoderConfig config;
    if (!WebPInitDecoderConfig(&config) ||
        WebPGetFeatures(input, length, &config.input) != VP8_STATUS_OK ||
        config.input.has_animation || config.input.width != original[0] ||
        config.input.height != original[1] || bands != (config.input.has_alpha ? 4 : 3) ||
        output[0] <= 0 || output[1] <= 0 ||
        capacity != (size_t) output[0] * output[1] * bands)
        return -1;
    if (crop_left >= 0) {
        if (scaled || crop_left % 2 || output[1] != original[1] ||
            output[0] > original[0] || crop_left > original[0] - output[0])
            return -1;
        config.options.use_cropping = 1;
        config.options.crop_left = crop_left;
        config.options.crop_top = 0;
        config.options.crop_width = output[0];
        config.options.crop_height = original[1];
    }
    /* A lossy frame then filters its rows on a second thread; the pixels
     * are the same. */
    config.options.use_threads = threads > 1;
    config.options.use_scaling = scaled;
    config.options.scaled_width = output[0];
    config.options.scaled_height = output[1];
    config.output.colorspace = bands == 4 ? MODE_RGBA : MODE_RGB;
    config.output.is_external_memory = 1;
    config.output.u.RGBA.rgba = pixels;
    config.output.u.RGBA.stride = output[0] * bands;
    config.output.u.RGBA.size = capacity;
    VP8StatusCode status = WebPDecode(input, length, &config);
    WebPFreeDecBuffer(&config.output);
    return status == VP8_STATUS_OK ? 0 : -1;
}
