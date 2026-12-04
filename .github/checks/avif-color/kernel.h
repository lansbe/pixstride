#include <immintrin.h>
#include <stdint.h>

__attribute__((target("avx512bw,avx512vbmi")))
static int heif_420_blocks(int x, int end, const uint8_t *luma, const uint8_t *cb,
                           const uint8_t *cr, uint8_t *rgb) {
    // Input chroma is horizontally subsampled. Start a block at an even luma column.
    if (x & 1) return 0;
    static const uint16_t twins[32] = {0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13,14,14,15,15};
    static const uint8_t indices[2][64] = {{0,32,64,1,33,65,2,34,66,3,35,67,4,36,68,5,37,69,6,38,70,7,39,71,8,40,72,9,41,73,10,42,74,11,43,75,12,44,76,13,45,77,14,46,78,15,47,79,16,48,80,17,49,81,18,50,82,19,51,83,20,52,84,21},{53,85,22,54,86,23,55,87,24,56,88,25,57,89,26,58,90,27,59,91,28,60,92,29,61,93,30,62,94,31,63,95,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0}};
    const __m512i duplicate = _mm512_loadu_si512(twins);
    const __m512i first = _mm512_loadu_si512(indices[0]), second = _mm512_loadu_si512(indices[1]);
    const __m256i center = _mm256_set1_epi16(128);
    const int begin = x;
    for (; end-x >= 32; x += 32, rgb += 96) {
        __m256i u = _mm256_sub_epi16(_mm256_cvtepu8_epi16(_mm_loadu_si128((const __m128i *)(cb+x/2))), center);
        __m256i v = _mm256_sub_epi16(_mm256_cvtepu8_epi16(_mm_loadu_si128((const __m128i *)(cr+x/2))), center);
        // Split off the integral component of each coefficient before scaling.
        // The remaining signed numerator, including the rounding bias, fits 16 bits.
        __m256i dr = _mm256_add_epi16(v,_mm256_srai_epi16(_mm256_add_epi16(center,_mm256_mullo_epi16(v,_mm256_set1_epi16(103))),8));
        __m256i gg = _mm256_add_epi16(_mm256_mullo_epi16(u,_mm256_set1_epi16(-88)),_mm256_mullo_epi16(v,_mm256_set1_epi16(73)));
        __m256i dg = _mm256_sub_epi16(_mm256_srai_epi16(_mm256_add_epi16(gg,center),8),v);
        __m256i db = _mm256_add_epi16(_mm256_add_epi16(u,u),_mm256_srai_epi16(_mm256_add_epi16(center,_mm256_mullo_epi16(u,_mm256_set1_epi16(-58))),8));
        const __m512i y = _mm512_cvtepu8_epi16(_mm256_loadu_si256((const __m256i *)(luma+x)));
#define YUV_CHANNEL(D) _mm512_cvtusepi16_epi8(_mm512_max_epi16(_mm512_setzero_si512(),_mm512_add_epi16(y,_mm512_permutexvar_epi16(duplicate,_mm512_castsi256_si512(D)))))
        __m256i r = YUV_CHANNEL(dr), g = YUV_CHANNEL(dg), b = YUV_CHANNEL(db);
#undef YUV_CHANNEL
        __m512i rg = _mm512_inserti64x4(_mm512_castsi256_si512(r),g,1);
        __m512i bl = _mm512_castsi256_si512(b);
        _mm512_storeu_si512(rgb,_mm512_permutex2var_epi8(rg,first,bl));
        _mm256_storeu_si256((__m256i *)(rgb+64),_mm512_castsi512_si256(_mm512_permutex2var_epi8(rg,second,bl)));
    }
    return x-begin;
}
