use super::*;
use crate::request::{self, Config};
use std::io::Write;

fn example(le: bool, compressed: bool) -> (Vec<u8>, Vec<u8>) {
    let u16b = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let u32b = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let (w, h, rows, bands) = (64usize, 7usize, 2usize, 3usize);
    let pixels = (0..w * h * bands)
        .map(|i| ((i / bands * 3 + i % bands * 17) % 251) as u8)
        .collect::<Vec<_>>();
    let mut bytes = vec![0; 8];
    bytes[..4].copy_from_slice(if le { b"II\x2a\x00" } else { b"MM\0\x2a" });
    let mut offsets = vec![];
    let mut lengths = vec![];
    for strip in pixels.chunks(rows * w * bands) {
        let mut values = strip.to_vec();
        if compressed {
            for row in values.chunks_exact_mut(w * bands) {
                for i in (bands..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - bands]);
                }
            }
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(&values).unwrap();
            values = z.finish().unwrap();
        }
        offsets.push(bytes.len() as u32);
        lengths.push(values.len() as u32);
        bytes.extend(values);
    }
    let bits = bytes.len() as u32;
    for _ in 0..3 {
        bytes.extend(u16b(8));
    }
    let where_offsets = bytes.len() as u32;
    for v in &offsets {
        bytes.extend(u32b(*v));
    }
    let where_lengths = bytes.len() as u32;
    for v in &lengths {
        bytes.extend(u32b(*v));
    }
    let ifd = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&u32b(ifd));
    bytes.extend(u16b(11));
    let tags = [
        (256, 3, 1, w as u32),
        (257, 3, 1, h as u32),
        (258, 3, 3, bits),
        (259, 3, 1, if compressed { 8 } else { 1 }),
        (262, 3, 1, 2),
        (273, 4, offsets.len() as u32, where_offsets),
        (277, 3, 1, 3),
        (278, 3, 1, rows as u32),
        (279, 4, lengths.len() as u32, where_lengths),
        (284, 3, 1, 1),
        (317, 3, 1, if compressed { 2 } else { 1 }),
    ];
    for (tag, ty, count, value) in tags {
        bytes.extend(u16b(tag));
        bytes.extend(u16b(ty));
        bytes.extend(u32b(count));
        if ty == 3 && count == 1 {
            bytes.extend(u16b(value as u16));
            bytes.extend([0; 2]);
        } else {
            bytes.extend(u32b(value));
        }
    }
    bytes.extend([0; 4]);
    (bytes, pixels)
}
fn req() -> Request {
    request::parse(
        "/unsafe/plain/local:///fixture.tiff@png",
        &Config::unsafe_local(),
    )
    .unwrap()
}

#[test]
fn direct_strips_preserve_rgb_and_horizontal_prediction_in_both_byte_orders() {
    super::super::engine::initialize().unwrap();
    for le in [true, false] {
        for compressed in [true, false] {
            let (mut bytes, target) = example(le, compressed);
            let image = prepare(&mut bytes, &req()).unwrap().unwrap().image;
            assert!(bytes.is_empty());
            assert_eq!(
                super::super::raster::export(&image).unwrap().as_ref(),
                target
            );
        }
    }
}

#[test]
fn layout_fallbacks_preserve_input_and_invalid_strips_fail() {
    super::super::engine::initialize().unwrap();
    let (original, _) = example(true, true);
    let ifd = u32::from_le_bytes(original[4..8].try_into().unwrap()) as usize;
    let mut pages = original.clone();
    pages[ifd + 2 + 11 * 12] = 8;
    assert!(prepare(&mut pages, &req()).unwrap().is_none());
    let mut extra = original.clone();
    extra[ifd + 2..ifd + 4].copy_from_slice(&34675u16.to_le_bytes());
    assert!(prepare(&mut extra, &req()).unwrap().is_none());
    assert_eq!(extra.len(), original.len());
    let mut raw = req();
    raw.extra.raw = true;
    let mut bytes = original.clone();
    assert!(prepare(&mut bytes, &raw).unwrap().is_none());
    assert_eq!(bytes, original);
    let last = parse(&bytes).unwrap().strips.pop().unwrap().end;
    bytes[last - 1] ^= 1;
    assert!(prepare(&mut bytes, &req()).is_err());
    let mut limit = req();
    limit.extra.max_frame_pixels = 2;
    let mut bytes = original.clone();
    assert!(prepare(&mut bytes, &limit).is_err());
    assert_eq!(bytes, original);
}

#[test]
fn windows_match_rgb_and_check_compressed_strips_beyond_the_crop() {
    for le in [true, false] {
        for compressed in [true, false] {
            let (mut bytes, target) = example(le, compressed);
            let t = parse(&bytes).unwrap();
            let expected: Vec<_> = target
                .chunks_exact(t.width * t.bands)
                .skip(1)
                .take(3)
                .flat_map(|row| row[9..30].iter().copied())
                .collect();
            assert_eq!(cropped_strips(&bytes, &t, 3, 1, 7, 3).unwrap(), expected);
            if compressed {
                bytes[t.strips.last().unwrap().end - 1] ^= 1;
                assert!(cropped_strips(&bytes, &t, 3, 1, 7, 3).is_err());
            }
        }
    }
}

#[test]
fn a_source_that_passed_skips_hidden_strips_and_a_damaged_one_is_always_refused() {
    use super::super::verified::{fingerprint, passed};
    let (bytes, _) = example(true, true);
    let t = parse(&bytes).unwrap();
    let crop = |bytes: &[u8]| cropped_strips(bytes, &t, 3, 1, 7, 3);
    let first = crop(&bytes).unwrap();
    assert!(passed(&fingerprint(&bytes)));
    assert_eq!(crop(&bytes).unwrap(), first);
    // The last strip lies under the crop. Damaged, it is found each time.
    let mut damaged = bytes.clone();
    damaged[t.strips.last().unwrap().end - 1] ^= 1;
    for _ in 0..2 {
        assert!(crop(&damaged).is_err());
    }
    assert!(!passed(&fingerprint(&damaged)));
    // Uncompressed strips are checked by their sizes alone, every time.
    let (plain, _) = example(true, false);
    let layout = parse(&plain).unwrap();
    cropped_strips(&plain, &layout, 3, 1, 7, 3).unwrap();
    assert!(!passed(&fingerprint(&plain)));
}

#[test]
fn a_window_cut_on_two_threads_matches_one_and_refuses_any_damaged_strip() {
    for le in [true, false] {
        let (bytes, _) = example(le, true);
        let t = parse(&bytes).unwrap();
        // Hidden strips are fingerprinted (rows 1..4 of 7), then all are in the window.
        for area in [[3, 1, 7, 3], [0, 0, t.width, t.height], [5, 2, 1, 5]] {
            let one = crop::window(&bytes, &t, area, false).unwrap();
            for _ in 0..8 {
                assert_eq!(
                    crop::window(&bytes, &t, area, true).unwrap(),
                    one,
                    "{area:?}"
                );
            }
            for at in 0..t.strips.len() {
                let mut damaged = bytes.clone();
                damaged[t.strips[at].end - 1] ^= 1;
                assert!(
                    crop::window(&damaged, &t, area, true).is_err(),
                    "{area:?} {at}"
                );
            }
        }
    }
}

#[test]
fn paired_expansion_matches_the_pixels_whatever_the_batch_and_reports_a_damaged_strip() {
    for le in [true, false] {
        let (bytes, target) = example(le, true);
        let t = parse(&bytes).unwrap();
        let strip = t.rows * t.width * t.bands;
        let size = t.width * t.height * t.bands;
        assert!((1..t.strips.len()).all(|i| i * strip >= t.strips[i - 1].end));
        // One strip at a time, two, and every strip in a single batch.
        for batch in [1, t.strips[1].end - t.strips[0].start, usize::MAX] {
            let mut data = bytes.clone();
            data.resize(size.max(data.len()), 0);
            inflate_pairs(&mut data[..size], &t, strip, batch).unwrap();
            assert_eq!(&data[..size], &target[..], "batch {batch}");
        }
        for at in 0..t.strips.len() {
            let mut data = bytes.clone();
            data[t.strips[at].end - 1] ^= 1;
            data.resize(size.max(data.len()), 0);
            assert!(inflate_pairs(&mut data[..size], &t, strip, usize::MAX).is_err());
        }
    }
}
