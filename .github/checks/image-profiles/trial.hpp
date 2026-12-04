/* Exact mixed-byte dot products for horizontal reduction. Distributed with
 * libvips under the same LGPL-2.1-or-later terms as reduceh.cpp. */
#pragma once
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <new>

#if defined(__linux__) && defined(__aarch64__) && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
#include <arm_neon.h>
#include <asm/hwcap.h>
#include <sys/auxv.h>
#define VIPS_REDUCEH_DOT_TARGET __attribute__((target("+i8mm")))
static bool reduceh_has_dot()
{
    static const bool available = (getauxval(AT_HWCAP2) & HWCAP2_I8MM) != 0;
    return available;
}
#elif defined(__linux__) && defined(__x86_64__) && defined(__GNUC__)
#include <immintrin.h>
#define VIPS_REDUCEH_DOT_TARGET __attribute__((target("avx512vnni,avx512vl,ssse3,sse4.1")))
static bool reduceh_has_dot() {
    static const bool available = __builtin_cpu_supports("avx512vnni") &&
        __builtin_cpu_supports("avx512vl");
    return available;
}
#endif

#ifdef VIPS_REDUCEH_DOT_TARGET
struct ReducehWeights {
    uint32_t low;
    uint32_t high;
};

// The final four-pixel load ends at the last tap. Any taps already counted
// in the preceding group receive zero weight here.
static bool reduceh_pack_weights(const int16_t *weights, int taps, ReducehWeights *out) {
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

using ReducehDotRow = void (*)(uint8_t *, const uint8_t *, int, const ReducehWeights *, double, double);

// Interleave four adjacent samples of the same channel in each dot-product lane.
template<int bands, int taps>
VIPS_REDUCEH_DOT_TARGET static void
reduceh_dot_pixels(uint8_t *dst, const uint8_t *input, int width,
    const ReducehWeights *table, double position, double scale) {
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
        const ReducehWeights *weights = table + count * phase;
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
static ReducehDotRow reduceh_dot_row(int taps) {
    switch (taps) {
        case 7: return reduceh_dot_pixels<bands, 7>;
        case 9: return reduceh_dot_pixels<bands, 9>;
        case 11: return reduceh_dot_pixels<bands, 11>;
        case 13: return reduceh_dot_pixels<bands, 13>;
        case 15: return reduceh_dot_pixels<bands, 15>;
        case 17: return reduceh_dot_pixels<bands, 17>;
        case 19: return reduceh_dot_pixels<bands, 19>;
        case 21: return reduceh_dot_pixels<bands, 21>;
        case 23: return reduceh_dot_pixels<bands, 23>;
        case 25: return reduceh_dot_pixels<bands, 25>;
        case 27: return reduceh_dot_pixels<bands, 27>;
        case 31: return reduceh_dot_pixels<bands, 31>;
        case 47: return reduceh_dot_pixels<bands, 47>;
        default: return nullptr;
    }
}
template<int bands, int taps, int rows>
VIPS_REDUCEH_DOT_TARGET static void
reduceh_dot_multi(uint8_t *dst, const uint8_t *input, int width,
    const ReducehWeights *table, double position, double scale, ptrdiff_t iskip, ptrdiff_t oskip) {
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
        const ReducehWeights *weights = table + count * phase;
        const uint8_t *src = input + int(position) * bands;
#ifdef __aarch64__
        int32x4_t low[rows], high[rows];
        for (int y = 0; y < rows; ++y) {
            low[y] = vdupq_n_s32(VIPS_INTERPOLATE_SCALE / 2);
            high[y] = vdupq_n_s32(0);
        }
#else
        __m128i low[rows], high[rows];
        for (int y = 0; y < rows; ++y) {
            low[y] = _mm_set1_epi32(VIPS_INTERPOLATE_SCALE / 2);
            high[y] = _mm_setzero_si128();
        }
#endif
#pragma GCC unroll 12
        for (int g = 0; g < count; ++g) {
            const int offset = bands * std::min(4 * g, taps - 4);
            const int start = std::min(offset, taps * bands - 16);
#ifdef __aarch64__
            const auto order = vaddq_u8(shuffle, vdupq_n_u8(offset - start));
            const auto wl = vreinterpretq_s8_u32(vdupq_n_u32(weights[g].low));
            const auto wh = vreinterpretq_s8_u32(vdupq_n_u32(weights[g].high));
            for (int y = 0; y < rows; ++y) {
                const auto pixels = vqtbl1q_u8(vld1q_u8(src + start + y * iskip), order);
                low[y] = vusdotq_s32(low[y], pixels, wl);
                high[y] = vusdotq_s32(high[y], pixels, wh);
            }
#else
            const auto order = _mm_add_epi8(shuffle, _mm_set1_epi8(offset - start));
            const auto wl = _mm_set1_epi32(weights[g].low);
            const auto wh = _mm_set1_epi32(weights[g].high);
            for (int y = 0; y < rows; ++y) {
                const auto pixels = _mm_shuffle_epi8(_mm_loadu_si128(reinterpret_cast<const __m128i *>(src + start + y * iskip)), order);
                low[y] = _mm_dpbusd_epi32(low[y], pixels, wl);
                high[y] = _mm_dpbusd_epi32(high[y], pixels, wh);
            }
#endif
        }
        for (int y = 0; y < rows; ++y) {
            uint8_t *target = dst + y * oskip;
#ifdef __aarch64__
        const auto sum = vaddq_s32(low[y], vshlq_n_s32(high[y], 8));
        const auto rounded = vqshrun_n_s32(sum, VIPS_INTERPOLATE_SHIFT);
        const auto bytes = vqmovn_u16(vcombine_u16(rounded, rounded));
        const uint32_t pixel = vget_lane_u32(vreinterpret_u32_u8(bytes), 0);
#else
        const auto sum = _mm_add_epi32(low[y], _mm_slli_epi32(high[y], 8));
        const auto rounded = _mm_srai_epi32(sum, VIPS_INTERPOLATE_SHIFT);
        const auto words = _mm_packs_epi32(rounded, rounded);
        const uint32_t pixel = _mm_cvtsi128_si32(_mm_packus_epi16(words, words));
#endif
        if (bands == 3) {
            target[0] = uint8_t(pixel);
            target[1] = uint8_t(pixel >> 8);
            target[2] = uint8_t(pixel >> 16);
        }
        else
            memcpy(target, &pixel, sizeof(pixel));
        }
    }
}

using ReducehStrip = void (*)(uint8_t *, const uint8_t *, int, const ReducehWeights *, double, double, ptrdiff_t, ptrdiff_t);
template<int bands, int rows> static ReducehStrip select_strip(int n) {
    switch (n) {
        case 7: return reduceh_dot_multi<bands,7,rows>;
        case 9: return reduceh_dot_multi<bands,9,rows>;
        case 11: return reduceh_dot_multi<bands,11,rows>;
        case 13: return reduceh_dot_multi<bands,13,rows>;
        case 15: return reduceh_dot_multi<bands,15,rows>;
        case 17: return reduceh_dot_multi<bands,17,rows>;
        case 19: return reduceh_dot_multi<bands,19,rows>;
        case 21: return reduceh_dot_multi<bands,21,rows>;
        case 23: return reduceh_dot_multi<bands,23,rows>;
        case 25: return reduceh_dot_multi<bands,25,rows>;
        case 27: return reduceh_dot_multi<bands,27,rows>;
        case 31: return reduceh_dot_multi<bands,31,rows>;
        case 47: return reduceh_dot_multi<bands,47,rows>;
        default: return nullptr;
    }
}
#endif
