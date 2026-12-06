//! NEON PNG residuals. Same scoring and tie order as the scalar filters.
use super::filtered;
use core::arch::aarch64::*;

// The 8-bit inputs give p in -255..510 and differences in -510..510,
// which fit exactly in signed 16-bit lanes. Tie order matches scalar Paeth.
#[inline(always)]
unsafe fn paeth_lanes(a: uint8x8_t, b: uint8x8_t, c: uint8x8_t) -> uint8x8_t {
    let a = vreinterpretq_s16_u16(vmovl_u8(a));
    let b = vreinterpretq_s16_u16(vmovl_u8(b));
    let c = vreinterpretq_s16_u16(vmovl_u8(c));
    let p = vsubq_s16(vaddq_s16(a, b), c);
    let da = vabdq_s16(p, a);
    let db = vabdq_s16(p, b);
    let dc = vabdq_s16(p, c);
    let choose_a = vandq_u16(vcleq_s16(da, db), vcleq_s16(da, dc));
    let choose_b = vcleq_s16(db, dc);
    vmovn_u16(vreinterpretq_u16_s16(vbslq_s16(
        choose_a,
        a,
        vbslq_s16(choose_b, b, c),
    )))
}

#[inline(always)]
pub(super) unsafe fn paeth16(a: uint8x16_t, b: uint8x16_t, c: uint8x16_t) -> uint8x16_t {
    vcombine_u8(
        paeth_lanes(vget_low_u8(a), vget_low_u8(b), vget_low_u8(c)),
        paeth_lanes(vget_high_u8(a), vget_high_u8(b), vget_high_u8(c)),
    )
}

pub(super) fn score_filters(current: &[u8], previous: &[u8], channels: usize) -> [u64; 5] {
    debug_assert_eq!(current.len(), previous.len());
    let mut scores = [0u64; 5];
    let mut i = 0usize;
    // The first pixel has no left or upper-left neighbour.
    while i < channels.min(current.len()) {
        for (kind, score) in scores.iter_mut().enumerate() {
            let v = u16::from(filtered(kind, current[i], 0, previous[i], 0));
            *score += u64::from(v.min(256 - v));
        }
        i += 1;
    }
    // SAFETY: every vector load is inside both equally-sized slices; the
    // shifted neighbours start at i - channels and are in bounds as well.
    unsafe {
        let mut sums = [vdupq_n_u16(0); 5];
        let mut blocks = 0usize;
        while i + 16 <= current.len() {
            let x = vld1q_u8(current.as_ptr().add(i));
            let a = vld1q_u8(current.as_ptr().add(i - channels));
            let b = vld1q_u8(previous.as_ptr().add(i));
            let c = vld1q_u8(previous.as_ptr().add(i - channels));
            let residuals = [
                x,
                vsubq_u8(x, a),
                vsubq_u8(x, b),
                vsubq_u8(x, vhaddq_u8(a, b)),
                vsubq_u8(x, paeth16(a, b, c)),
            ];
            for (kind, value) in residuals.into_iter().enumerate() {
                // -128 remains 0x80 and is interpreted as unsigned 128.
                let magnitude = vreinterpretq_u8_s8(vabsq_s8(vreinterpretq_s8_u8(value)));
                sums[kind] = vpadalq_u8(sums[kind], magnitude);
            }
            i += 16;
            blocks += 1;
            if blocks == 255 {
                // Each lane receives at most 256 per block, so 255 blocks
                // are bounded by 65 280, below the u16 overflow boundary.
                for kind in 0..5 {
                    scores[kind] += u64::from(vaddlvq_u16(sums[kind]));
                    sums[kind] = vdupq_n_u16(0);
                }
                blocks = 0;
            }
        }
        for kind in 0..5 {
            scores[kind] += u64::from(vaddlvq_u16(sums[kind]));
        }
    }
    while i < current.len() {
        let (a, b, c) = (current[i - channels], previous[i], previous[i - channels]);
        for (kind, score) in scores.iter_mut().enumerate() {
            let v = u16::from(filtered(kind, current[i], a, b, c));
            *score += u64::from(v.min(256 - v));
        }
        i += 1;
    }
    scores
}
