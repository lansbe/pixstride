//! Reconstruct three or four independent PNG channels with baseline SSE2.
use core::arch::x86_64::*;

#[inline]
unsafe fn lanes(word: u32) -> __m128i {
    _mm_unpacklo_epi8(_mm_cvtsi32_si128(word as i32), _mm_setzero_si128())
}

pub(crate) fn unfilter<const BANDS: usize>(row: &mut [u8], above: &[u8]) -> usize {
    assert_eq!(row.len(), above.len());
    assert!(BANDS == 3 || BANDS == 4);
    let group = 16 * BANDS;
    let mut x = 0;
    // SSE2 is part of the x86-64 baseline. Every four-byte access below
    // stays within its slice. The fourth RGB lane never enters the output.
    unsafe {
        let mut left = _mm_setzero_si128();
        let mut corner = left;
        while x + 4 <= row.len() {
            let end = (x + group).min(row.len());
            if end - x == group
                && (x == 0 || row[x - BANDS..x] == above[x - BANDS..x])
                && row[x..end]
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .all(|v| *v == [0; 16])
            {
                row[x..end].copy_from_slice(&above[x..end]);
                let word = u32::from_le_bytes(above[end - 4..end].try_into().unwrap());
                left = lanes(word >> (8 * (4 - BANDS)));
                corner = left;
                x = end;
                continue;
            }
            while x < end && x + 4 <= row.len() {
                let upper = lanes(u32::from_le_bytes(above[x..x + 4].try_into().unwrap()));
                let residual = lanes(u32::from_le_bytes(row[x..x + 4].try_into().unwrap()));
                let low = _mm_min_epi16(left, upper);
                let high = _mm_max_epi16(left, upper);
                // Relative to 3*corner-left-upper, the smaller and larger
                // neighbors bound the range in which Paeth chooses the corner.
                let t = _mm_sub_epi16(
                    _mm_add_epi16(corner, _mm_slli_epi16::<1>(corner)),
                    _mm_add_epi16(left, upper),
                );
                let lo_mask = _mm_cmpgt_epi16(high, t);
                let hi_mask = _mm_cmpgt_epi16(t, low);
                let center_or_low = _mm_or_si128(
                    _mm_and_si128(lo_mask, corner),
                    _mm_andnot_si128(lo_mask, low),
                );
                let predicted = _mm_or_si128(
                    _mm_and_si128(hi_mask, center_or_low),
                    _mm_andnot_si128(hi_mask, high),
                );
                left = _mm_and_si128(_mm_add_epi16(residual, predicted), _mm_set1_epi16(255));
                corner = upper;
                let out = _mm_cvtsi128_si32(_mm_packus_epi16(left, left)).to_le_bytes();
                row[x..x + BANDS].copy_from_slice(&out[..BANDS]);
                x += BANDS;
            }
        }
    }
    x
}
