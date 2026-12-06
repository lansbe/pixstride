/* Bounded JPEG scanlines for static RGB/grayscale input. No allocation or
 * Rust frame crosses the libjpeg longjmp boundary. */
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <setjmp.h>
#include <jpeglib.h>
#include <jerror.h>

#if defined(LIBJPEG_TURBO_VERSION_NUMBER) && LIBJPEG_TURBO_VERSION_NUMBER >= 2000000
int pixstride_jpeg_regions_available(void) { return 1; }

struct Reader {
    struct jpeg_decompress_struct jpeg;
    struct jpeg_error_mgr errors;
    jmp_buf jump;
};

static void failed(j_common_ptr ptr) {
    struct Reader *reader = (struct Reader *)ptr;
    longjmp(reader->jump, 1);
}

static void warning(j_common_ptr ptr, int level) {
    if (level < 0) failed(ptr);
}

int pixstride_jpeg_fast(const unsigned char *src, size_t n, int shrink,
                        const int *source, const int *rect, int bands,
                        unsigned char *out, size_t capacity);

static int read_region(const unsigned char *src, size_t n, int shrink,
                       const int *source, const int *rect, int bands,
                       unsigned char *out, size_t capacity, int verified) {
    struct Reader *reader = calloc(1, sizeof(*reader));
    if (!reader) return -1;
    struct jpeg_decompress_struct *j = &reader->jpeg;
    j->err = jpeg_std_error(&reader->errors);
    reader->errors.error_exit = failed;
    reader->errors.emit_message = warning;
    int status = -1;
    if (setjmp(reader->jump)) {
        /* A short input must not be retried through a loader that can fill
         * the missing end of a JPEG. Other SDK or layout mismatches fall back. */
        if (reader->errors.msg_code == JWRN_JPEG_EOF ||
            reader->errors.msg_code == JERR_INPUT_EOF) status = -2;
        goto done;
    }
    jpeg_create_decompress(j);
    jpeg_mem_src(j, src, n);
    if (jpeg_read_header(j, 1) != JPEG_HEADER_OK || j->data_precision != 8 ||
        j->image_width != (unsigned)source[0] || j->image_height != (unsigned)source[1] ||
        (j->jpeg_color_space != JCS_YCbCr && j->jpeg_color_space != JCS_RGB &&
         j->jpeg_color_space != JCS_GRAYSCALE)) goto done;
    j->scale_num = 1;
    j->scale_denom = shrink;
    jpeg_calc_output_dimensions(j);
    const unsigned left = rect[0], top = rect[1], w = rect[2], h = rect[3];
    if (!w || !h || w > j->output_width || h > j->output_height ||
        left > j->output_width - w || top > j->output_height - h ||
        j->out_color_components != bands || (size_t)w * bands * h != capacity ||
        !jpeg_start_decompress(j) || j->output_components != bands) goto done;
    unsigned lo = 0;
    if (left || w != j->output_width) {
        /* One extra iMCU at each end preserves fancy chroma upsampling at
         * the real crop edges. libjpeg may round its left boundary down. */
        unsigned halo = j->max_h_samp_factor * DCTSIZE;
        lo = left > halo ? left - halo : 0;
        unsigned end = left + w + halo;
        if (end > j->output_width) end = j->output_width;
        unsigned width = end - lo;
        jpeg_crop_scanline(j, &lo, &width);
    }
    JSAMPARRAY temp = (*j->mem->alloc_sarray)((j_common_ptr)j, JPOOL_IMAGE,
                                              j->output_width * bands, 1);
    if (top && jpeg_skip_scanlines(j, top) != top) goto done;
    size_t stride = (size_t)w * bands;
    while (j->output_scanline < j->output_height) {
        unsigned y = j->output_scanline;
        if (y == top+h && verified) {
            /* Identical bytes already passed a complete decode in this
             * process: the rows under the crop need no second examination. */
            jpeg_abort_decompress(j);
            status = 0;
            goto done;
        }
        if (y == top+h && j->output_height-y > 64) {
            /* Finish with real scanlines so the source trailer is consumed. */
            unsigned skip = j->output_height-y-32;
            if (jpeg_skip_scanlines(j, skip) != skip) goto done;
            continue;
        }
        int keep = y >= top && y < top+h;
        int direct = keep && left == lo && w == j->output_width;
        JSAMPROW row = direct ? out + (size_t)(y-top)*stride : temp[0];
        if (jpeg_read_scanlines(j, &row, 1) != 1) goto done;
        if (keep && !direct) memcpy(out + (size_t)(y-top)*stride, row + (left-lo)*bands, stride);
    }
    if (jpeg_finish_decompress(j)) status = 0;
done:
    jpeg_destroy_decompress(j);
    free(reader);
    return status;
}

int pixstride_read_jpeg_region_libjpeg(const unsigned char *src, size_t n, int shrink,
                                       const int *source, const int *rect, int bands,
                                       unsigned char *out, size_t capacity) {
    return read_region(src, n, shrink, source, rect, bands, out, capacity, 0);
}

/* The reduced-size decoder declines whatever it does not cover or finds
 * irregular; libjpeg then decodes, and remains the judge of a damaged file.
 * `verified` states that libjpeg already judged these exact bytes sound.
 * Returns 0 when libjpeg decoded, 1 when the reduced-size decoder did. */
int pixstride_read_jpeg_region(const unsigned char *src, size_t n, int shrink,
                               const int *source, const int *rect, int bands,
                               unsigned char *out, size_t capacity, int verified) {
    if (!pixstride_jpeg_fast(src, n, shrink, source, rect, bands, out, capacity)) return 1;
    return read_region(src, n, shrink, source, rect, bands, out, capacity, verified);
}
#else
/* Other JPEG SDKs use the regular native decoder. */
int pixstride_jpeg_regions_available(void) { return 0; }
int pixstride_read_jpeg_region(const unsigned char *src, size_t length, int shrink,
                               const int *dimensions, const int *rect, int bands,
                               unsigned char *out, size_t capacity) {
    (void)src; (void)length; (void)shrink; (void)dimensions;
    (void)rect; (void)bands; (void)out; (void)capacity;
    return -1;
}
int pixstride_read_jpeg_region_libjpeg(const unsigned char *src, size_t length, int shrink,
                                       const int *dimensions, const int *rect, int bands,
                                       unsigned char *out, size_t capacity) {
    return pixstride_read_jpeg_region(src, length, shrink, dimensions, rect, bands, out, capacity);
}
#endif
