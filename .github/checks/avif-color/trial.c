#include "kernel.h"
#include <stdint.h>

#define VIPS_CLIP(lo,v,hi) ((v)<(lo)?(lo):((v)>(hi)?(hi):(v)))
void trial(int x, int end, const uint8_t *luma_row, const uint8_t *cb, const uint8_t *cr, uint8_t *rgb) {
while (x < end) {
#if defined(__aarch64__)
		if (!(x & 1) && x + 16 <= end) {
			int16x8_t u
				= vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(vld1_u8(cb + x / 2))),
					vdupq_n_s16(128));
			int16x8_t v
				= vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(vld1_u8(cr + x / 2))),
					vdupq_n_s16(128));
			int32x4_t gl = vmlal_n_s16(
				vmull_n_s16(vget_low_s16(u), -88), vget_low_s16(v), -183);
			int32x4_t gh = vmlal_high_n_s16(vmull_high_n_s16(u, -88), v, -183);
			int16x8_t d[3] = {
				vrshrn_high_n_s32(vrshrn_n_s32(vmull_n_s16(vget_low_s16(v), 359), 8),
					vmull_high_n_s16(v, 359), 8),
				vrshrn_high_n_s32(vrshrn_n_s32(gl, 8), gh, 8),
				vrshrn_high_n_s32(vrshrn_n_s32(vmull_n_s16(vget_low_s16(u), 454), 8),
					vmull_high_n_s16(u, 454), 8)
			};
			uint8x16_t luma = vld1q_u8(luma_row + x);
			int16x8_t lo = vreinterpretq_s16_u16(vmovl_u8(vget_low_u8(luma)));
			int16x8_t hi = vreinterpretq_s16_u16(vmovl_high_u8(luma));
			uint8x16x3_t out;
			for (int k = 0; k < 3; k++)
				out.val[k] = vqmovun_high_s16(
					vqmovun_s16(vaddq_s16(lo, vzip1q_s16(d[k], d[k]))),
					vaddq_s16(hi, vzip2q_s16(d[k], d[k])));
			vst3q_u8(rgb, out);
			x += 16;
			rgb += 48;
			continue;
		}
#endif
		if (!(x & 1) && end-x >= 32 && __builtin_cpu_supports("avx512vbmi") && __builtin_cpu_supports("avx512bw")) {
            int n = heif_420_blocks(x, end, luma_row, cb, cr, rgb);
            x += n; rgb += 3*n;
            if (x == end) break;
        }
        int u = (int)cb[x / 2] - 128, v = (int)cr[x / 2] - 128;
		int dr = (359 * v + 128) >> 8, dg = (-88 * u - 183 * v + 128) >> 8,
			db = (454 * u + 128) >> 8;
		do {
			*rgb++ = VIPS_CLIP(0, luma_row[x] + dr, 255);
			*rgb++ = VIPS_CLIP(0, luma_row[x] + dg, 255);
			*rgb++ = VIPS_CLIP(0, luma_row[x] + db, 255);
			x++;
		} while ((x & 1) && x < end);
	}
}
