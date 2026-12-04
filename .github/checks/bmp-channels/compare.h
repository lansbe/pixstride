static inline void original_swap(const unsigned char *restrict src,
    unsigned char *restrict dst, int pixels, int input_bands, int output_bands)
{
#if defined(__ARM_NEON)
    for (; pixels >= 16; pixels -= 16) {
        uint8x16x3_t rgb;
        if (input_bands == 3) {
            const uint8x16x3_t bgr = vld3q_u8(src);
            rgb.val[0] = bgr.val[2];
            rgb.val[1] = bgr.val[1];
            rgb.val[2] = bgr.val[0];
        } else {
            uint8x16x4_t bgra = vld4q_u8(src);
            const uint8x16_t blue = bgra.val[0];
            bgra.val[0] = bgra.val[2];
            bgra.val[2] = blue;
            if (output_bands == 4) {
                vst4q_u8(dst, bgra);
                src += 64;
                dst += 64;
                continue;
            }
            rgb.val[0] = bgra.val[0];
            rgb.val[1] = bgra.val[1];
            rgb.val[2] = bgra.val[2];
        }
        vst3q_u8(dst, rgb);
        src += 16 * input_bands;
        dst += 48;
    }
#endif
    for (int x = 0; x < pixels; ++x) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        if (output_bands == 4)
            dst[3] = src[3];
        src += input_bands;
        dst += output_bands;
    }
}

#if defined(__linux__) && defined(__x86_64__) && defined(__GNUC__)
#include <immintrin.h>

__attribute__((target("avx512vbmi,avx512bw,avx512f")))
static void swap_bmp_vectors(const unsigned char *restrict src,
    unsigned char *restrict dst, int pixels, int input_bands, int output_bands)
{
    static const unsigned char order[3][64] = {
    {
        2, 1, 0, 5, 4, 3, 8, 7, 6, 11, 10, 9, 14, 13, 12, 17,
        16, 15, 20, 19, 18, 23, 22, 21, 26, 25, 24, 29, 28, 27, 32, 31,
        30, 35, 34, 33, 38, 37, 36, 41, 40, 39, 44, 43, 42, 47, 46, 45,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    },
    {
        2, 1, 0, 6, 5, 4, 10, 9, 8, 14, 13, 12, 18, 17, 16, 22,
        21, 20, 26, 25, 24, 30, 29, 28, 34, 33, 32, 38, 37, 36, 42, 41,
        40, 46, 45, 44, 50, 49, 48, 54, 53, 52, 58, 57, 56, 62, 61, 60,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    },
    {
        2, 1, 0, 3, 6, 5, 4, 7, 10, 9, 8, 11, 14, 13, 12, 15,
        18, 17, 16, 19, 22, 21, 20, 23, 26, 25, 24, 27, 30, 29, 28, 31,
        34, 33, 32, 35, 38, 37, 36, 39, 42, 41, 40, 43, 46, 45, 44, 47,
        50, 49, 48, 51, 54, 53, 52, 55, 58, 57, 56, 59, 62, 61, 60, 63,
    }
    };
    const __m512i shuffle = _mm512_loadu_si512(order[input_bands == 3 ? 0 : (output_bands == 3 ? 1 : 2)]);
    const __mmask64 in = input_bands == 4 ? ~(__mmask64)0 : 0xffffffffffffULL;
    const __mmask64 out = output_bands == 4 ? ~(__mmask64)0 : 0xffffffffffffULL;
    while (pixels >= 16) {
        const __m512i v = _mm512_maskz_loadu_epi8(in, src);
        _mm512_mask_storeu_epi8(dst, out, _mm512_permutexvar_epi8(shuffle, v));
        src += 16 * input_bands;
        dst += 16 * output_bands;
        pixels -= 16;
    }
    if (pixels) {
        const __mmask64 tail_in = (1ULL << (pixels * input_bands)) - 1;
        const __mmask64 tail_out = (1ULL << (pixels * output_bands)) - 1;
        const __m512i v = _mm512_maskz_loadu_epi8(tail_in, src);
        _mm512_mask_storeu_epi8(dst, tail_out, _mm512_permutexvar_epi8(shuffle, v));
    }
}
#endif

static inline void swap_channels(const unsigned char *restrict src,
    unsigned char *restrict dst, int pixels, int input_bands, int output_bands)
{
#if defined(__linux__) && defined(__x86_64__) && defined(__GNUC__)
    if (pixels >= 16 && __builtin_cpu_supports("avx512vbmi") &&
        __builtin_cpu_supports("avx512bw")) {
        swap_bmp_vectors(src, dst, pixels, input_bands, output_bands);
        return;
    }
#endif
#if defined(__ARM_NEON)
    for (; pixels >= 16; pixels -= 16) {
        uint8x16x3_t rgb;
        if (input_bands == 3) {
            const uint8x16x3_t bgr = vld3q_u8(src);
            rgb.val[0] = bgr.val[2];
            rgb.val[1] = bgr.val[1];
            rgb.val[2] = bgr.val[0];
        } else {
            uint8x16x4_t bgra = vld4q_u8(src);
            const uint8x16_t blue = bgra.val[0];
            bgra.val[0] = bgra.val[2];
            bgra.val[2] = blue;
            if (output_bands == 4) {
                vst4q_u8(dst, bgra);
                src += 64;
                dst += 64;
                continue;
            }
            rgb.val[0] = bgra.val[0];
            rgb.val[1] = bgra.val[1];
            rgb.val[2] = bgra.val[2];
        }
        vst3q_u8(dst, rgb);
        src += 16 * input_bands;
        dst += 48;
    }
#endif
    for (int x = 0; x < pixels; ++x) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        if (output_bands == 4)
            dst[3] = src[3];
        src += input_bands;
        dst += output_bands;
    }
}

