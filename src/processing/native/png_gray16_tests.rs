use super::super::engine;
use crate::request::{self, Request};
use libvips::{enums::Interpretation, VipsImage};

fn decode(data: &[u8], r: &Request) -> Result<Option<VipsImage>, crate::Error> {
    engine::initialize()?;
    super::try_load(data, r)
}

fn request(ops: &str, format: &str) -> Request {
    request::parse(
        &format!("/unsafe/{ops}/plain/local:///gray.png@{format}"),
        &request::Config::unsafe_local(),
    )
    .unwrap()
}

fn chunk(bytes: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    let offset = bytes.len();
    bytes.resize(offset + 12 + payload.len(), 0);
    crate::png::write_chunk(bytes, offset, kind, payload);
}

fn fixture(w: u32, h: u32, depth: u8, color: u8, interlace: u8, rows: &[u8]) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = [0; 13];
    header[..4].copy_from_slice(&w.to_be_bytes());
    header[4..8].copy_from_slice(&h.to_be_bytes());
    header[8..].copy_from_slice(&[depth, color, 0, 0, interlace]);
    chunk(&mut bytes, b"IHDR", &header);
    chunk(
        &mut bytes,
        b"IDAT",
        &crate::deflate_encode::compress(rows).unwrap(),
    );
    chunk(&mut bytes, b"IEND", &[]);
    bytes
}

fn samples(w: u32, h: u32) -> Vec<u8> {
    let mut rows = Vec::new();
    for y in 0..h {
        rows.push(0);
        for x in 0..w {
            let code = ((y * w + x) as u16)
                .wrapping_mul(40_503)
                .wrapping_add(22_649);
            rows.extend(code.to_be_bytes());
        }
    }
    fixture(w, h, 16, 0, 0, &rows)
}

#[test]
fn all_gray16_values_match_the_linked_native_conversion_exactly() {
    engine::initialize().unwrap();
    let data = samples(512, 512);
    let result = decode(&data, &request("", "png")).unwrap().unwrap();
    assert_eq!([result.get_width(), result.get_height()], [512, 512]);
    assert_eq!(result.get_bands(), 1);
    let pixels = result.write_to_memory();
    let loaded = VipsImage::new_from_buffer(&data, "").unwrap();
    assert_eq!(loaded.get_interpretation().unwrap(), Interpretation::Grey16);
    let expected = loaded
        .colourspace(Interpretation::BW)
        .unwrap()
        .write_to_memory();
    assert_eq!(expected.len(), 512 * 512);
    assert!(
        pixels == expected,
        "first differing sample at {:?}",
        pixels.iter().zip(expected).position(|(&a, b)| a != b)
    );
}

#[test]
fn gray16_worker_matches_existing_encoder_and_transform_outputs() {
    let data = samples(769, 347);
    for (ops, fmt) in [
        ("", "png"),
        ("rot:90/rs:force:29:17/fl:1:0", "bmp"),
        ("rs:fill:31:21/g:soea/sh:1", "jpg"),
    ] {
        let r = request(ops, fmt);
        let actual = engine::process(data.clone(), &r, &[]).unwrap();
        // A harmless text chunk forces the existing native loader. The same
        // request strips this tag and uses identical encoder settings.
        let mut tagged = data[..33].to_vec();
        chunk(&mut tagged, b"tEXt", b"note\0fallback");
        tagged.extend_from_slice(&data[33..]);
        assert!(decode(&tagged, &r).unwrap().is_none());
        let baseline = engine::process(tagged, &r, &[]).unwrap();
        assert_eq!(actual.dimensions, baseline.dimensions);
        assert!(
            actual.body == baseline.body,
            "encoded {fmt} differs for {ops}"
        );
    }
}

#[test]
fn gray16_declines_metadata_transparency_animation_and_other_precision() {
    engine::initialize().unwrap();
    let bare = samples(512, 512);
    assert!(decode(&samples(511, 512), &request("", "png"))
        .unwrap()
        .is_some());
    let r = request("", "png");
    for (kind, payload) in [
        (b"gAMA", &45455u32.to_be_bytes()[..]),
        (b"tRNS", &[0u8, 44][..]),
        (b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0][..]),
        (b"iCCP", &b"RGB\0\0bad"[..]),
        (b"sBIT", &[12][..]),
        (b"eXIf", &b"data"[..]),
        (b"PLTE", &[0u8, 0, 0][..]),
        (b"tEXt", &b"key\0value"[..]),
    ] {
        for offset in [33, bare.len() - 12] {
            let mut bytes = bare[..offset].to_vec();
            chunk(&mut bytes, kind, payload);
            bytes.extend_from_slice(&bare[offset..]);
            assert!(
                !matches!(decode(&bytes, &r), Ok(Some(_))),
                "accepted {kind:?} at {offset}"
            );
        }
    }
    for (color, interlace, bands) in [(2, 0, 3), (4, 0, 2), (0, 1, 1)] {
        let data = fixture(1, 1, 16, color, interlace, &vec![0; 1 + 2 * bands]);
        assert!(decode(&data, &r).unwrap().is_none());
    }
    let mut hdr = request("", "png");
    hdr.extra.preserve_hdr = true;
    let mut metadata = request("", "png");
    metadata.strip_metadata = false;
    let mut profile = request("", "png");
    profile.strip_color_profile = false;
    let mut copyright = r;
    copyright.extra.keep_copyright = true;
    for r in [hdr, metadata, profile, copyright] {
        assert!(decode(&bare, &r).unwrap().is_none());
    }
}

#[test]
fn native_fallback_preserves_hdr_samples_and_declared_transparency() {
    let data = fixture(2, 1, 16, 0, 0, &[0, 0, 33, 1, 0]);
    let mut hdr = request("", "png");
    hdr.extra.preserve_hdr = true;
    let output = engine::process(data.clone(), &hdr, &[]).unwrap();
    let image = VipsImage::new_from_buffer(&output.body, "").unwrap();
    assert_eq!(
        image.get_format().unwrap(),
        libvips::enums::BandFormat::Ushort
    );
    assert_eq!(image.getpoint(0, 0).unwrap(), [33.0]);
    assert_eq!(image.getpoint(1, 0).unwrap(), [256.0]);

    let mut transparent = data[..33].to_vec();
    chunk(&mut transparent, b"tRNS", &33u16.to_be_bytes());
    transparent.extend_from_slice(&data[33..]);
    let output = engine::process(transparent, &request("", "png"), &[]).unwrap();
    let image = VipsImage::new_from_buffer(&output.body, "").unwrap();
    assert!(image.hasalpha());
    assert_eq!(image.getpoint(0, 0).unwrap().last(), Some(&0.0));
    assert_eq!(image.getpoint(1, 0).unwrap().last(), Some(&255.0));
}

#[test]
fn gray16_rows_and_trailer_are_validated_before_cropping() {
    engine::initialize().unwrap();
    let r = request("c:1:1:nowe", "png");
    let data = samples(512, 512);
    assert!(engine::process(data.clone(), &r, &[]).is_ok());
    let end = 41 + u32::from_be_bytes(data[33..37].try_into().unwrap()) as usize;
    let mut crc = data.clone();
    crc[end] ^= 1;
    let mut adler = data.clone();
    adler[end - 1] ^= 1;
    let repaired = crc32fast::hash(&adler[37..end]);
    adler[end..end + 4].copy_from_slice(&repaired.to_be_bytes());
    // Keep IDAT framing and CRC valid while removing its zlib checksum.
    let mut missing_adler = data[..33].to_vec();
    chunk(&mut missing_adler, b"IDAT", &data[41..end - 4]);
    missing_adler.extend_from_slice(&data[end + 4..]);
    let mut trailer = data.clone();
    *trailer.last_mut().unwrap() ^= 1;
    let mut bad_row = vec![0; 512 * (1 + 2 * 512)];
    bad_row[511 * (1 + 2 * 512)] = 9;
    for bytes in [
        crc,
        adler,
        missing_adler,
        trailer,
        data[..data.len() - 1].to_vec(),
        fixture(512, 512, 16, 0, 0, &bad_row),
    ] {
        assert!(engine::process(bytes, &r, &[]).is_err());
    }
    let mut limited = r;
    // Each limit applies independently before allocating the output raster.
    limited.extra.max_source_bytes = data.len() - 1;
    assert!(decode(&data, &limited).is_err());
    limited.extra.max_source_bytes = crate::MAX_FILE;
    limited.extra.max_source_pixels = 512 * 512 - 1;
    assert!(decode(&data, &limited).is_err());
    limited.extra.max_source_pixels = crate::MAX_PIXELS;
    limited.extra.max_frame_pixels = 512 * 512 - 1;
    assert!(decode(&data, &limited).is_err());
}

#[test]
fn split_idat_preserves_pixels_and_rejects_unused_compressed_bytes() {
    let original = samples(7, 11);
    let len = u32::from_be_bytes(original[33..37].try_into().unwrap()) as usize;
    let payload = &original[41..41 + len];
    let r = request("", "png");
    let reference = decode(&original, &r).unwrap().unwrap().write_to_memory();
    let build = |tail: &[u8]| {
        let mut data = original[..33].to_vec();
        for part in [&payload[..1], &[], &payload[1..], tail] {
            chunk(&mut data, b"IDAT", part);
        }
        chunk(&mut data, b"IEND", &[]);
        data
    };
    assert_eq!(
        decode(&build(&[]), &r).unwrap().unwrap().write_to_memory(),
        reference
    );
    assert!(decode(&build(&[1]), &r).is_err());
}

#[test]
fn strips_validate_filter_history_length_and_the_final_checksum() {
    let (w, h) = (413, 257);
    let row = 2 * w + 1;
    let mut filtered: Vec<u8> = (0..row * h).map(|i| (i * 173 + i / 17) as u8).collect();
    for (y, scan) in filtered.chunks_exact_mut(row).enumerate() {
        scan[0] = (y % 5) as u8;
    }
    let table: Vec<_> = (0..65536usize).map(|v| (v / 257) as u8).collect();
    let zlib = crate::deflate_encode::compress(&filtered).unwrap();
    let full = super::stream_gray(&zlib, w, h, &table).unwrap();
    let mut expected = filtered.clone();
    crate::png::reconstruct(&mut expected, h, row - 1, 2).unwrap();
    let expected: Vec<_> = expected
        .chunks_exact(row)
        .flat_map(|scan| scan[1..].chunks_exact(2))
        .map(|s| table[usize::from(u16::from_be_bytes([s[0], s[1]]))])
        .collect();
    assert_eq!(expected, full);
    for input in [&zlib[..zlib.len() - 1], &[zlib.as_slice(), &[0]].concat()] {
        assert!(super::stream_gray(input, w, h, &table).is_err());
    }
    let mut invalid = zlib.clone();
    *invalid.last_mut().unwrap() ^= 1;
    assert!(super::stream_gray(&invalid, w, h, &table).is_err());
    assert!(super::stream_gray(&zlib, w, h - 1, &table).is_err());
    assert!(super::stream_gray(&zlib, w, h + 1, &table).is_err());
    filtered[(h - 1) * row] = 5;
    assert!(super::stream_gray(
        &crate::deflate_encode::compress(&filtered).unwrap(),
        w,
        h,
        &table
    )
    .is_err());
}

#[test]
fn sixteen_bit_crop_converts_only_retained_samples_and_checks_trailing_rows() {
    let (w, h) = (1201usize, 901usize);
    let row_len = 1 + w * 2;
    let mut filtered = vec![0u8; row_len * h];
    for (y, row) in filtered.chunks_exact_mut(row_len).enumerate() {
        row[0] = (y % 5) as u8;
        for (x, byte) in row[1..].iter_mut().enumerate() {
            *byte = (y * 29 + x * 13 + y * x / 5) as u8;
        }
    }
    let file = fixture(w as u32, h as u32, 16, 0, 0, &filtered);
    let r = request("c:37:19:soea", "png");
    let actual = super::super::png_decode::crop_source(&file, &r)
        .unwrap()
        .unwrap();
    assert_eq!(actual.origin, [w as i32, h as i32]);
    let full = decode(&file, &r).unwrap().unwrap();
    let reference = full
        .extract_area(w as i32 - 37, h as i32 - 19, 37, 19)
        .unwrap();
    assert_eq!(actual.image.write_to_memory(), reference.write_to_memory());
    filtered[(h - 1) * row_len] = 5;
    let bad = fixture(w as u32, h as u32, 16, 0, 0, &filtered);
    let first = request("c:1:1:nowe", "png");
    assert!(super::super::png_decode::crop_source(&bad, &first).is_err());
}
