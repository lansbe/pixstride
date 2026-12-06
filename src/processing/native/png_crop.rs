//! Reconstruct only the scanline prefixes needed for a validated PNG crop.
use super::png_payload;
use crate::{request::Request, Error};

pub(super) fn direct_crop(
    data: &[u8],
    r: &Request,
    source: [i32; 2],
    area: [usize; 4],
) -> Result<Option<Vec<u8>>, Error> {
    let [width, height] = source.map(|v| v as usize);
    let [left, top, w, h] = area;
    // The caller checked the plain interleaved IHDR and source dimensions.
    // Indexed crops retain their decoder's palette expansion.
    let gray16 = data[24] == 16 && data[25] == 0;
    let bands = match data[25] {
        0 if gray16 => 2,
        0 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return Ok(None),
    };
    if width * height > r.extra.max_source_pixels
        || width * height > r.extra.max_frame_pixels
        || data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE)
    {
        return Err("PNG source exceeds configured limit");
    }
    if width * height * bands > crate::MAX_FILE {
        return Ok(None);
    }
    if w == 0
        || h == 0
        || left.checked_add(w).is_none_or(|n| n > width)
        || top.checked_add(h).is_none_or(|n| n > height)
    {
        return Err("PNG crop exceeds source bounds");
    }
    let Some(chunks) = png_payload::bare_idat(data)? else {
        return Ok(None);
    };
    let compressed = png_payload::compressed(chunks)?;
    let row = 1 + width * bands;
    let prefix = 1 + (left + w) * bands;
    let gray_table = gray16
        .then(super::png_gray16::conversion_table)
        .transpose()?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(w * h * if gray16 { 1 } else { bands })
        .map_err(|_| "PNG crop allocation failed")?;
    // Rows under the crop are inflated only to judge the file. When at least
    // an eighth of the image lies there, ask whether these bytes passed before.
    let source_id = ((height - top - h) * 8 >= height).then(|| super::verified::fingerprint(data));
    let verified = source_id.as_ref().is_some_and(super::verified::passed);
    let needed = if verified { top + h } else { height };
    png_payload::inflate_rows(
        &compressed,
        height,
        needed,
        row,
        prefix,
        |y, count, rows| {
            let needed = count.min((top + h).saturating_sub(y));
            // An independent scanline (None or Sub) severs every dependency
            // on earlier pixel values. Preserve the last row of each strip for
            // the next one, even when the whole strip precedes the visible crop.
            let hidden = top.saturating_sub(y).min(needed.saturating_sub(1));
            let first = if hidden > 0 {
                (0..=hidden)
                    .rev()
                    .find(|&n| rows[prefix + n * row] < 2)
                    .unwrap_or(0)
            } else {
                0
            };
            let tags_valid = |part: &[u8]| part.chunks_exact(row).all(|scan| scan[0] <= 4);
            if !tags_valid(&rows[prefix..prefix + first * row])
                || !tags_valid(&rows[prefix + needed * row..])
            {
                return Err("invalid PNG row filter");
            }
            if needed > 0 {
                for n in first..needed {
                    let start = prefix + n * row;
                    rows.copy_within(start..start + prefix, (n + 1 - first) * prefix);
                }
                rows[0] = 0;
                let end = (needed + 1 - first) * prefix;
                crate::png::reconstruct(&mut rows[..end], needed + 1 - first, prefix - 1, bands)?;
                for scan in rows[prefix..end]
                    .chunks_exact(prefix)
                    .skip(top.saturating_sub(y + first))
                {
                    let selected = &scan[1 + left * bands..];
                    if let Some(table) = gray_table {
                        pixels.extend(
                            selected
                                .chunks_exact(2)
                                .map(|v| table[usize::from(u16::from_be_bytes([v[0], v[1]]))]),
                        );
                    } else {
                        pixels.extend_from_slice(selected);
                    }
                }
                rows.copy_within(end - prefix..end, 0);
            }
            Ok(())
        },
    )?;
    if let Some(source_id) = source_id.filter(|_| !verified) {
        super::verified::record(source_id);
    }
    Ok(Some(pixels))
}

#[cfg(test)]
mod tests {
    use crate::request::{self, Config};

    fn png(header: &[u8], filtered: &[u8]) -> Vec<u8> {
        let mut file = header.to_vec();
        let compressed = crate::deflate_encode::compress(filtered).unwrap();
        for part in compressed.chunks(compressed.len().div_ceil(2)) {
            let offset = file.len();
            file.resize(offset + part.len() + 12, 0);
            crate::png::write_chunk(&mut file, offset, b"IDAT", part);
        }
        let offset = file.len();
        file.resize(offset + 12, 0);
        crate::png::write_chunk(&mut file, offset, b"IEND", &[]);
        file
    }

    #[test]
    fn cropped_rows_keep_up_predictors_across_strips_and_validate_skipped_tags() {
        let r = request::parse(
            "/unsafe/plain/local:///fixture.png@png",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (w, h) = (1023usize, 375usize);
        let stride = w + 1;
        let base = crate::png_encode::encode_pixels(w, h, vec![0; w * h], 1).unwrap();
        let mut filtered = vec![1; stride * h];
        // One independent row, then a run of Up filters across two strip boundaries.
        for (y, scan) in filtered.chunks_exact_mut(stride).enumerate() {
            scan[0] = if y == 43 { 0 } else { 2 };
        }
        let area = [91, 268, 7, 2];
        let decode = |data: &[u8]| {
            super::direct_crop(&png(&base[..33], data), &r, [w as i32, h as i32], area)
        };
        let expected: Vec<u8> = [226u8, 227]
            .into_iter()
            .flat_map(|v| std::iter::repeat_n(v, 7))
            .collect();
        assert_eq!(decode(&filtered).unwrap().unwrap(), expected);
        filtered[19 * stride] = 5;
        assert!(decode(&filtered).is_err());
    }

    #[test]
    fn cropped_prefix_matches_full_decoder_across_strip_boundaries_and_filter_types() {
        let r = request::parse(
            "/unsafe/plain/local:///fixture.png@png",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (w, h) = (383usize, 389usize);
        for bands in 1..=4 {
            let stride = w * bands;
            let base = crate::png_encode::encode_pixels(w, h, vec![0; h * stride], bands).unwrap();
            let mut filtered = vec![0; (stride + 1) * h];
            for (y, row) in filtered.chunks_exact_mut(stride + 1).enumerate() {
                row[0] = ((y + 4) % 5) as u8;
                for (x, v) in row[1..].iter_mut().enumerate() {
                    *v = (y * 29 + x * 13 + y * x / 7) as u8;
                }
            }
            let file = png(&base[..33], &filtered);
            let mut reader = fast_png::Decoder::new(std::io::Cursor::new(&file))
                .read_info()
                .unwrap();
            let mut decoded = vec![0; h * stride];
            reader.next_frame(&mut decoded).unwrap();
            reader.finish().unwrap();
            for [left, top, cw, ch] in [[0, 0, 1, 1], [7, 88, 71, 300], [w - 7, h - 11, 7, 11]] {
                let crop = super::direct_crop(&file, &r, [w as i32, h as i32], [left, top, cw, ch])
                    .unwrap()
                    .unwrap();
                for (y, row) in crop.chunks_exact(cw * bands).enumerate() {
                    let start = (top + y) * stride + left * bands;
                    assert_eq!(row, &decoded[start..start + row.len()]);
                }
                assert_eq!(crop.len(), cw * ch * bands);
            }
            // The sound file passed in full above: it is known from then on,
            // and the same crop is read again without the rows under it.
            use super::super::verified::{fingerprint, passed};
            assert!(passed(&fingerprint(&file)));
            let top_left = || super::direct_crop(&file, &r, [w as i32, h as i32], [0, 0, 1, 1]);
            assert_eq!(top_left().unwrap(), top_left().unwrap());
            // A bad filter below the requested pixel still invalidates the
            // image, however often it is asked for.
            filtered[(h - 1) * (stride + 1)] = 5;
            let damaged = png(&base[..33], &filtered);
            for _ in 0..2 {
                assert!(
                    super::direct_crop(&damaged, &r, [w as i32, h as i32], [0, 0, 1, 1]).is_err()
                );
            }
            assert!(!passed(&fingerprint(&damaged)));
        }
    }
}
