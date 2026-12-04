#include <emmintrin.h>

static inline __m128i short_quotients(__m128i x, __m128i multiplier, __m128i shift)
{
    const __m128i sign = _mm_srai_epi32(x, 31);
    const __m128i mag = _mm_sub_epi32(_mm_xor_si128(x, sign), sign);
    const __m128i even = _mm_srl_epi64(_mm_mul_epu32(mag, multiplier), shift);
    const __m128i odd = _mm_srl_epi64(_mm_mul_epu32(_mm_srli_si128(mag, 4), multiplier), shift);
    const __m128i q = _mm_or_si128(even, _mm_slli_epi64(odd, 32));
    return _mm_sub_epi32(_mm_xor_si128(q, sign), sign);
}

static void short_sse(const int16_t *restrict in, int16_t *restrict out,
    int width, const int *weights, const int *offsets, int taps,
    int scale, uint32_t factor, unsigned shift)
{
    const __m128i mult = _mm_set1_epi32((int32_t)factor);
    const __m128i count = _mm_cvtsi32_si128((int)shift);
    const __m128i bias = _mm_set1_epi32(scale/2);
    int x = 0;
    for (; x <= width-16; x += 16) {
        __m128i a = bias, b = bias, c = bias, d = bias;
        for (int t = 0; t < taps; t += 2) {
            const int16_t *p = in + x + offsets[t];
            const __m128i u = _mm_loadu_si128((const __m128i *)p);
            const __m128i uu = _mm_loadu_si128((const __m128i *)(p+8));
            __m128i v = _mm_setzero_si128(), vv = v;
            int packed = weights[t];
            if (t+1 < taps) {
                p = in+x+offsets[t+1];
                v = _mm_loadu_si128((const __m128i *)p);
                vv = _mm_loadu_si128((const __m128i *)(p+8));
                packed |= weights[t+1] << 16;
            }
            const __m128i w = _mm_set1_epi32(packed);
            a = _mm_add_epi32(a,_mm_madd_epi16(_mm_unpacklo_epi16(u,v),w));
            b = _mm_add_epi32(b,_mm_madd_epi16(_mm_unpackhi_epi16(u,v),w));
            c = _mm_add_epi32(c,_mm_madd_epi16(_mm_unpacklo_epi16(uu,vv),w));
            d = _mm_add_epi32(d,_mm_madd_epi16(_mm_unpackhi_epi16(uu,vv),w));
        }
        _mm_storeu_si128((__m128i *)(out+x),_mm_packs_epi32(short_quotients(a,mult,count),short_quotients(b,mult,count)));
        _mm_storeu_si128((__m128i *)(out+x+8),_mm_packs_epi32(short_quotients(c,mult,count),short_quotients(d,mult,count)));
    }
    if (x != width)
        vips_convi_short_average(in+x, out+x, width-x, weights, offsets, taps, scale,
            (UINT64_C(1) << 32)/scale);
}
