//! Undo the PNG Sub filter with an inclusive byte sum in each channel.
fn carried_lanes(bands: usize) -> [u8; 16] {
    std::array::from_fn(|lane| (16 - bands + lane % bands) as u8)
}

pub(super) fn unfilter(row: &mut [u8], bands: usize) {
    let mut done = 0;
    if row.len() >= 16 && (1..=4).contains(&bands) {
        #[cfg(target_arch = "aarch64")]
        {
            // Advanced SIMD is part of the AArch64 baseline.
            done = unsafe { neon(row, bands) };
        }
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("ssse3") {
            // The runtime check covers byte shuffle. Loads and stores are unaligned.
            done = unsafe { ssse3(row, bands) };
        }
    }
    for x in done.max(bands)..row.len() {
        row[x] = row[x].wrapping_add(row[x - bands]);
    }
}

#[cfg(target_arch = "aarch64")]
unsafe fn neon(row: &mut [u8], bands: usize) -> usize {
    use core::arch::aarch64::*;
    let carry = vld1q_u8(carried_lanes(bands).as_ptr());
    let zero = vdupq_n_u8(0);
    let mut previous = zero;
    let blocks = row.chunks_exact_mut(16);
    let done = blocks.len() * 16;
    for block in blocks {
        // Each pass doubles the number of input pixels in each channel sum.
        let mut v = vld1q_u8(block.as_ptr());
        macro_rules! add_shift {
            ($n:literal) => {
                v = vaddq_u8(v, vextq_u8::<{ 16 - $n }>(zero, v))
            };
        }
        match bands {
            1 => {
                add_shift!(1);
                add_shift!(2);
                add_shift!(4);
                add_shift!(8);
            }
            2 => {
                add_shift!(2);
                add_shift!(4);
                add_shift!(8);
            }
            3 => {
                add_shift!(3);
                add_shift!(6);
                add_shift!(12);
            }
            _ => {
                add_shift!(4);
                add_shift!(8);
            }
        }
        previous = vaddq_u8(v, vqtbl1q_u8(previous, carry));
        vst1q_u8(block.as_mut_ptr(), previous);
    }
    done
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "ssse3")]
unsafe fn ssse3(row: &mut [u8], bands: usize) -> usize {
    use core::arch::x86_64::*;
    let carry = _mm_loadu_si128(carried_lanes(bands).as_ptr().cast());
    let mut previous = _mm_setzero_si128();
    let blocks = row.chunks_exact_mut(16);
    let done = blocks.len() * 16;
    for block in blocks {
        let mut v = _mm_loadu_si128(block.as_ptr().cast());
        macro_rules! add_shift {
            ($n:literal) => {
                v = _mm_add_epi8(v, _mm_slli_si128::<$n>(v))
            };
        }
        match bands {
            1 => {
                add_shift!(1);
                add_shift!(2);
                add_shift!(4);
                add_shift!(8);
            }
            2 => {
                add_shift!(2);
                add_shift!(4);
                add_shift!(8);
            }
            3 => {
                add_shift!(3);
                add_shift!(6);
                add_shift!(12);
            }
            _ => {
                add_shift!(4);
                add_shift!(8);
            }
        }
        previous = _mm_add_epi8(v, _mm_shuffle_epi8(previous, carry));
        _mm_storeu_si128(block.as_mut_ptr().cast(), previous);
    }
    done
}

#[cfg(test)]
mod tests {
    #[test]
    fn sub_matches_reference_across_channels_blocks_and_tails() {
        for bands in 1..=4 {
            for length in 1..=97 {
                let mut expected: Vec<_> =
                    (0..length).map(|i| (i * 73 + i * i * 19) as u8).collect();
                let mut actual = expected.clone();
                for i in bands..length {
                    expected[i] = expected[i].wrapping_add(expected[i - bands]);
                }
                super::unfilter(&mut actual, bands);
                assert_eq!(actual, expected);
            }
        }
    }
}
