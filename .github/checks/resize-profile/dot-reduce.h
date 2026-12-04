#pragma once
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <new>

#if defined(__linux__) && defined(__aarch64__) && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
#include <arm_neon.h>
#include <asm/hwcap.h>
#include <sys/auxv.h>
#define REDUCE_DOT_TARGET __attribute__((target("arch=armv8.6-a+i8mm")))
static bool dot_available() { return (getauxval(AT_HWCAP2) & HWCAP2_I8MM) != 0; }
#elif defined(__x86_64__) && defined(__GNUC__)
#include <immintrin.h>
#define REDUCE_DOT_TARGET __attribute__((target("avx512vnni,avx512vl,ssse3,sse4.1")))
static bool dot_available() {
    return __builtin_cpu_supports("avx512vnni") && __builtin_cpu_supports("avx512vl");
}
#endif

#ifdef REDUCE_DOT_TARGET
struct WeightGroup {
    uint32_t low;
    uint32_t high;
};

// The final four-pixel load ends at the last tap. Any taps already counted
// in the preceding group receive zero weight here.
static bool pack_groups(const int16_t *weights, int taps, WeightGroup *out) {
    const int groups = (taps + 3) / 4;
    for (int g = 0; g < groups; ++g) {
        uint32_t low = 0, high = 0;
        const int start = std::min(4 * g, taps - 4);
        for (int k = 0; k < 4; ++k) {
            const int w = start + k < 4 * g ? 0 : weights[start + k];
            const int lo = ((w & 255) ^ 128) - 128;
            const int hi = (w - lo) / 256;
            if (hi > INT8_MAX || hi < INT8_MIN)
                return false;
            low |= uint32_t(uint8_t(lo)) << (8 * k);
            high |= uint32_t(uint8_t(hi)) << (8 * k);
        }
        out[g] = {low, high};
    }
    return true;
}

using DotRow = void (*)(uint8_t *, const uint8_t *, int, const WeightGroup *, double, double);

// Interleave four adjacent samples of the same channel in each dot-product lane.
template<int bands, int taps>
REDUCE_DOT_TARGET static void
horizontal_fixed(uint8_t *dst, const uint8_t *input, int width,
    const WeightGroup *table, double position, double scale) {
    constexpr int count = (taps + 3) / 4;
    alignas(16) static constexpr uint8_t shuffle3[16] = {0,3,6,9,1,4,7,10,2,5,8,11,128,128,128,128};
    alignas(16) static constexpr uint8_t shuffle4[16] = {0,4,8,12,1,5,9,13,2,6,10,14,3,7,11,15};
#ifdef __aarch64__
    const auto shuffle = vld1q_u8(bands == 3 ? shuffle3 : shuffle4);
#else
    const auto shuffle = _mm_load_si128(reinterpret_cast<const __m128i *>(bands == 3 ? shuffle3 : shuffle4));
#endif
    for (int x = 0; x < width; ++x, position += scale, dst += bands) {
        const int sx = int(position * (2 * VIPS_TRANSFORM_SCALE));
        const int phase = ((sx & (2 * VIPS_TRANSFORM_SCALE - 1)) + 1) >> 1;
        const WeightGroup *weights = table + count * phase;
        const uint8_t *src = input + int(position) * bands;
#ifdef __aarch64__
        auto low = vdupq_n_s32(VIPS_INTERPOLATE_SCALE / 2);
        auto high = vdupq_n_s32(0);
#else
        auto low = _mm_set1_epi32(VIPS_INTERPOLATE_SCALE / 2);
        auto high = _mm_setzero_si128();
#endif
        #pragma GCC unroll 12
        for (int g = 0; g < count; ++g) {
            const int offset = bands * std::min(4 * g, taps - 4);
            const int start = std::min(offset, taps * bands - 16);
#ifdef __aarch64__
            const auto order = vaddq_u8(shuffle, vdupq_n_u8(offset - start));
            const auto pixels = vqtbl1q_u8(vld1q_u8(src + start), order);
            low = vusdotq_s32(low, pixels, vreinterpretq_s8_u32(vdupq_n_u32(weights[g].low)));
            high = vusdotq_s32(high, pixels, vreinterpretq_s8_u32(vdupq_n_u32(weights[g].high)));
#else
            const auto order = _mm_add_epi8(shuffle, _mm_set1_epi8(offset - start));
            const auto pixels = _mm_shuffle_epi8(_mm_loadu_si128(reinterpret_cast<const __m128i *>(src + start)), order);
            low = _mm_dpbusd_epi32(low, pixels, _mm_set1_epi32(weights[g].low));
            high = _mm_dpbusd_epi32(high, pixels, _mm_set1_epi32(weights[g].high));
#endif
        }
#ifdef __aarch64__
        const auto sum = vaddq_s32(low, vshlq_n_s32(high, 8));
        const auto rounded = vqshrun_n_s32(sum, VIPS_INTERPOLATE_SHIFT);
        const auto bytes = vqmovn_u16(vcombine_u16(rounded, rounded));
        const uint32_t pixel = vget_lane_u32(vreinterpret_u32_u8(bytes), 0);
#else
        const auto sum = _mm_add_epi32(low, _mm_slli_epi32(high, 8));
        const auto rounded = _mm_srai_epi32(sum, VIPS_INTERPOLATE_SHIFT);
        const auto words = _mm_packs_epi32(rounded, rounded);
        const uint32_t pixel = _mm_cvtsi128_si32(_mm_packus_epi16(words, words));
#endif
        if (bands == 3) {
            dst[0] = uint8_t(pixel);
            dst[1] = uint8_t(pixel >> 8);
            dst[2] = uint8_t(pixel >> 16);
        }
        else
            memcpy(dst, &pixel, sizeof(pixel));
    }
}

template<int bands>
static DotRow choose_dot_row(int taps) {
    switch (taps) {
#define REDUCE_DOT_CASE(n) case n: return horizontal_fixed<bands,n>;
        REDUCE_DOT_CASE(7)  REDUCE_DOT_CASE(9)  REDUCE_DOT_CASE(11)
        REDUCE_DOT_CASE(13) REDUCE_DOT_CASE(15) REDUCE_DOT_CASE(17)
        REDUCE_DOT_CASE(19) REDUCE_DOT_CASE(21) REDUCE_DOT_CASE(23)
        REDUCE_DOT_CASE(25) REDUCE_DOT_CASE(27) REDUCE_DOT_CASE(31)
        REDUCE_DOT_CASE(47)
#undef REDUCE_DOT_CASE
        default: return nullptr;
    }
}
#endif
