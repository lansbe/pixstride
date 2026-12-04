/* Bit k denotes an existing nonzero coefficient at JPEG zigzag position k.
 * The coefficient array itself stays in libjpeg's natural DCT order. */
#ifndef PIXSTRIDE_JPEG_REFINEMENT_MASK_H
#define PIXSTRIDE_JPEG_REFINEMENT_MASK_H
#include <stdint.h>

#if BITS_IN_JSAMPLE == 8 && ((defined(__aarch64__) && defined(__ARM_NEON) && \
    __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__) || (defined(__x86_64__) && defined(__GNUC__)))
#define JPEG_HAS_REFINEMENT_MASK 1
static const uint8_t zigzag_positions[64] = {
   0, 1, 8,16, 9, 2, 3,10,17,24,32,25,18,11, 4, 5,
  12,19,26,33,40,48,41,34,27,20,13, 6, 7,14,21,28,
  35,42,49,56,57,50,43,36,29,22,15,23,30,37,44,51,
  58,59,52,45,38,31,39,46,53,60,61,54,47,55,62,63
};

#if defined(__aarch64__)
#include <arm_neon.h>
#define refinement_mask_available() 1
static inline uint64_t refinement_mask(const int16_t block[64])
{
  const uint8x16_t weights = vreinterpretq_u8_u64(vdupq_n_u64(UINT64_C(0x8040201008040201)));
  uint8x16x4_t flags;
  uint8x16_t bits[4];
  for (int i = 0; i < 4; i++) {
    const int16_t *p = block + 16*i;
    uint8x8_t low = vmovn_u16(vceqzq_s16(vld1q_s16(p)));
    uint8x8_t high = vmovn_u16(vceqzq_s16(vld1q_s16(p+8)));
    flags.val[i] = vmvnq_u8(vcombine_u8(low, high));
  }
  for (int i = 0; i < 4; i++)
    bits[i] = vandq_u8(vqtbl4q_u8(flags, vld1q_u8(zigzag_positions+16*i)), weights);
  /* Sum eight distinct bit weights per result byte. */
  uint8x16_t sums = vpaddq_u8(vpaddq_u8(bits[0], bits[1]), vpaddq_u8(bits[2], bits[3]));
  return vget_lane_u64(vreinterpret_u64_u8(vget_low_u8(vpaddq_u8(sums,sums))), 0);
}
#else
#include <tmmintrin.h>
#define refinement_mask_available() __builtin_cpu_supports("ssse3")
__attribute__((target("ssse3")))
static inline uint64_t refinement_mask(const int16_t block[64])
{
  __m128i zero = _mm_setzero_si128(), flags[4];
  for (int i = 0; i < 4; i++) {
    const int16_t *p = block + 16*i;
    __m128i a = _mm_loadu_si128((const __m128i *)p);
    __m128i b = _mm_loadu_si128((const __m128i *)(p+8));
    flags[i] = _mm_packs_epi16(_mm_cmpeq_epi16(a,zero), _mm_cmpeq_epi16(b,zero));
  }
  uint64_t mask = 0;
  for (int i = 0; i < 4; i++) {
    __m128i order = _mm_loadu_si128((const __m128i *)(zigzag_positions+16*i));
    __m128i group = _mm_and_si128(order, _mm_set1_epi8(0x30));
    __m128i selected = zero;
    for (int j = 0; j < 4; j++) {
      /* pshufb selects within a group of sixteen. Keep its matching lanes. */
      __m128i value = _mm_shuffle_epi8(flags[j], order);
      __m128i active = _mm_cmpeq_epi8(group, _mm_set1_epi8((char)(j*16)));
      selected = _mm_or_si128(selected, _mm_and_si128(value, active));
    }
    uint16_t nonzero = (uint16_t)~_mm_movemask_epi8(selected);
    mask |= (uint64_t)nonzero << (16*i);
  }
  return mask;
}
#endif
#endif
#endif
