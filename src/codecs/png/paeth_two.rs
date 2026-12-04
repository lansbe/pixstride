//! Reconstruct grayscale16 and grayscale-alpha PNG rows two bytes at a time.

#[inline]
fn predictor(left: u8, above: u8, corner: u8) -> u8 {
    let low = left.min(above);
    let high = left.max(above);
    // Rearranging the three Paeth distances leaves two thresholds. Equality
    // selects the outer sample before the corner, as required by PNG.
    let threshold = 3 * i16::from(corner) - i16::from(left) - i16::from(above);
    if threshold <= i16::from(low) {
        high
    } else if threshold >= i16::from(high) {
        low
    } else {
        corner
    }
}

pub(super) fn unfilter(row: &mut [u8], above: &[u8]) {
    let (pairs, tail) = row.as_chunks_mut::<2>();
    let (upper, upper_tail) = above.as_chunks::<2>();
    let mut left = [0; 2];
    let mut corner = [0; 2];
    for (pair, top) in pairs.iter_mut().zip(upper) {
        for k in 0..2 {
            pair[k] = pair[k].wrapping_add(predictor(left[k], top[k], corner[k]));
        }
        left = *pair;
        corner = *top;
    }
    if let ([value], [top]) = (tail, upper_tail) {
        *value = value.wrapping_add(predictor(left[0], *top, corner[0]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_predictor_value_matches_the_png_tie_rules() {
        for left in 0..=u8::MAX {
            for above in 0..=u8::MAX {
                for corner in 0..=u8::MAX {
                    assert_eq!(
                        predictor(left, above, corner),
                        super::super::paeth(left, above, corner)
                    );
                }
            }
        }
    }

    #[test]
    fn both_lanes_wrap_and_an_odd_prefix_uses_the_first_lane() {
        let top = [2, 250, 40, 16, 99, 255, 27];
        for len in 0..=top.len() {
            let mut actual = [254u8, 7, 233, 239, 130, 253, 202];
            let mut expected = actual;
            for x in 0..len {
                let left = x.checked_sub(2).map_or(0, |i| expected[i]);
                let corner = x.checked_sub(2).map_or(0, |i| top[i]);
                expected[x] = expected[x].wrapping_add(super::super::paeth(left, top[x], corner));
            }
            unfilter(&mut actual[..len], &top[..len]);
            assert_eq!(actual, expected);
        }
    }
}
