use super::*;
use crate::{
    request::{self, Config},
    Buffer, Image,
};

fn sample() -> Vec<u8> {
    let mut pixels = Buffer::new(8).unwrap();
    pixels
        .as_mut_slice()
        .copy_from_slice(&[255, 0, 0, 128, 2, 3, 4, 0]);
    crate::png_encode::encode(&Image {
        width: 2,
        height: 1,
        pixels,
    })
    .unwrap()
    .as_slice()
    .to_vec()
}

#[test]
fn decoding_rejects_wrong_adler_even_with_valid_idat_crc_and_late_bad_crc() {
    let source = sample();
    let mut corrupt = source.clone();
    let end = 41 + u32::from_be_bytes(corrupt[33..37].try_into().unwrap()) as usize;
    corrupt[end - 1] ^= 1;
    let crc = crc32fast::hash(&corrupt[37..end]);
    corrupt[end..end + 4].copy_from_slice(&crc.to_be_bytes());
    assert!(decode(&corrupt, &request()).is_err(), "unchecked Adler32");
    let mut late = source[..source.len() - 12].to_vec();
    late.extend_from_slice(&3u32.to_be_bytes());
    late.extend_from_slice(b"tEXtk\0v");
    late.extend_from_slice(&0u32.to_be_bytes());
    late.extend_from_slice(&source[source.len() - 12..]);
    assert!(
        decode(&late, &request()).is_err(),
        "unchecked ancillary CRC"
    );
}

#[test]
fn large_rgb_validates_split_payload_and_compacts_rows_exactly() {
    let (width, height) = (349, 257);
    let pixels: Vec<_> = (0..width * height * 3)
        .map(|i| (i / 7 + i / 31) as u8)
        .collect();
    let source = crate::png_encode::encode_pixels(width, height, &pixels, 3).unwrap();
    let idat = super::super::png_payload::bare_idat(&source)
        .unwrap()
        .unwrap();
    let compressed = super::super::png_payload::compressed(idat).unwrap();
    let r = request();
    let wrap = |payload: &[u8]| {
        let mut source = source[..33].to_vec();
        for part in payload.chunks(payload.len().div_ceil(2)) {
            let at = source.len();
            source.resize(at + part.len() + 12, 0);
            crate::png::write_chunk(&mut source, at, b"IDAT", part);
        }
        let at = source.len();
        source.resize(at + 12, 0);
        crate::png::write_chunk(&mut source, at, b"IEND", &[]);
        source
    };
    let split = wrap(&compressed);
    for png in [&source[..], &split] {
        let decoded = bare_raster(png, &r).unwrap().unwrap();
        assert_eq!(decoded.dimensions, [width as i32, height as i32]);
        assert_eq!(decoded.bands, 3);
        assert_eq!(decoded.pixels, pixels);
    }
    let mut bad = compressed.into_owned();
    *bad.last_mut().unwrap() ^= 1;
    assert!(bare_raster(&wrap(&bad), &r).is_err());
}

#[test]
fn cropped_png_checks_source_budget_and_validates_discarded_rows() {
    super::super::engine::initialize().unwrap();
    let (width, height) = (1024, 512);
    let pixels = (0..width * height * 3)
        .map(|i| (i / 7) as u8)
        .collect::<Vec<_>>();
    let source = crate::png_encode::encode_pixels(width, height, &pixels[..], 3).unwrap();
    let mut request = request::parse(
        "/unsafe/c:63:37:nowe/plain/local:///fixture.png@png",
        &Config::unsafe_local(),
    )
    .unwrap();
    let result = crop_source(&source, &request).unwrap().unwrap();
    assert_eq!(result.origin, [1024, 512]);
    assert!(result.adjusted.as_ref().unwrap().1.options.crop.is_none());
    let bytes = super::super::raster::export(&result.image).unwrap();
    for row in 0..37 {
        assert_eq!(
            &bytes[row * 63 * 3..(row + 1) * 63 * 3],
            &pixels[row * width * 3..(row * width + 63) * 3]
        );
    }
    request.extra.max_frame_pixels = width * height - 1;
    assert!(crop_source(&source, &request).is_err());
    request.extra.max_frame_pixels = width * height;
    let mut corrupt = source.clone();
    let n = corrupt.len();
    corrupt[n - 1] ^= 1;
    assert!(crop_source(&corrupt, &request).is_err());
}
fn request() -> request::Request {
    request::parse(
        "/unsafe/plain/local:///fixture.png@png",
        &Config::unsafe_local(),
    )
    .unwrap()
}

#[test]
fn decoding_preserves_straight_alpha_and_invisible_rgb() {
    let decoded = decode(&sample(), &request()).unwrap().unwrap();
    assert_eq!(decoded.dimensions, [2, 1]);
    assert_eq!(decoded.bands, 4);
    assert_eq!(decoded.pixels, [255, 0, 0, 128, 2, 3, 4, 0]);
}

#[test]
fn static_header_reuse_respects_source_and_metadata_semantics() {
    super::super::engine::initialize().unwrap();
    let source = sample();
    let mut r = request();
    let header = static_source(&source, &r).unwrap().unwrap();
    assert_eq!((header.get_width(), header.get_height()), (2, 1));
    assert!(static_source(b"P6\n1 1\n255\nabc", &r).unwrap().is_none());
    let mut corrupt = source.clone();
    corrupt[29] ^= 1;
    assert!(static_source(&corrupt, &r).is_err());
    let mut annotated = source[..source.len() - 12].to_vec();
    let text = b"tEXtk\0v";
    annotated.extend_from_slice(&3u32.to_be_bytes());
    annotated.extend_from_slice(text);
    annotated.extend_from_slice(&crc32fast::hash(text).to_be_bytes());
    annotated.extend_from_slice(&source[source.len() - 12..]);
    assert!(static_source(&annotated, &r).unwrap().is_none());
    r.extra.raw = true;
    assert!(static_source(&source, &r).unwrap().is_none());
    r.extra.raw = false;
    r.extra.skip.push(request::OutputFormat::Png);
    assert!(static_source(&source, &r).unwrap().is_none());
}

#[test]
fn resized_alpha_jpeg_validates_the_complete_original_before_downscaling() {
    super::super::engine::initialize().unwrap();
    let source = sample();
    let mut r = request::parse(
        "/unsafe/rs:fit:1:1/plain/local:///fixture.png@jpg",
        &Config::unsafe_local(),
    )
    .unwrap();
    let (image, plan) = try_load(&source, &r).unwrap().unwrap();
    assert_eq!((image.get_width(), image.get_height()), (1, 1));
    assert_eq!(plan.unwrap().scale, [1.0; 2]);
    assert!(try_load(&source[..source.len() - 1], &r).is_err());
    let mut corrupt = source.clone();
    let end = 41 + u32::from_be_bytes(corrupt[33..37].try_into().unwrap()) as usize;
    corrupt[end - 1] ^= 1;
    let crc = crc32fast::hash(&corrupt[37..end]);
    corrupt[end..end + 4].copy_from_slice(&crc.to_be_bytes());
    assert!(try_load(&corrupt, &r).is_err());
    r.extra.max_source_pixels = 1;
    assert!(try_load(&source, &r).is_err());
}

#[test]
fn rejects_crc_truncation_and_source_budget_without_dropping_metadata() {
    let source = sample();
    let mut bad = source.clone();
    let idat_len = u32::from_be_bytes(bad[33..37].try_into().unwrap()) as usize;
    bad[33 + 8 + idat_len] ^= 1;
    assert!(decode(&bad, &request()).is_err());
    assert!(decode(&source[..source.len() - 1], &request()).is_err());
    let mut r = request();
    r.extra.max_source_pixels = 1;
    assert!(decode(&source, &r).is_err());
    let mut r = request();
    r.strip_metadata = false;
    assert!(decode(&source, &r).unwrap().is_none());
    let mut r = request();
    r.strip_color_profile = false;
    assert!(decode(&source, &r).unwrap().is_none());
}

fn gray_noise(width: usize, height: usize) -> (Vec<u8>, Vec<u8>) {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let pixels: Vec<u8> = (0..width * height)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect();
    let source = crate::png_encode::encode_pixels(width, height, &pixels[..], 1).unwrap();
    (pixels, source)
}

#[test]
fn a_fill_over_an_accepted_gray_source_reads_the_rows_in_reach_and_answers_alike() {
    super::super::engine::initialize().unwrap();
    let (width, height) = (1100, 1300);
    let (pixels, source) = gray_noise(width, height);
    let parse = |options: &str| {
        let (options, format) = options.split_once('@').unwrap_or((options, "png"));
        request::parse(
            &format!("/unsafe/{options}/plain/local:///fixture.png@{format}"),
            &Config::unsafe_local(),
        )
        .unwrap()
    };
    // The first decode of these bytes is complete whatever the request.
    let first = decode(&source, &parse("rs:fill:200:60/g:no"))
        .unwrap()
        .unwrap();
    assert_eq!(first.pixels, pixels);
    for (options, partial) in [
        ("rs:fill:200:60/g:no", true),
        ("rs:fill:311:97/g:noea:0.1:0.1", true),
        ("rs:fill:500:120/g:ce", true),
        ("rs:fill:100:30/dpr:2/g:nowe", true),
        ("rs:fill:120:300/g:no", false),
        ("rs:fill:400:100/g:so", false),
        ("rs:fill:200:60/g:no/bl:2", false),
        ("rs:fill:200:60/g:no/rot:180", false),
        ("rs:fit:200:60", false),
    ] {
        let r = parse(options);
        let again = decode(&source, &r).unwrap().unwrap();
        assert_eq!(again.dimensions, [width as i32, height as i32]);
        let rows =
            super::super::png_partial::rows_shown([width as i32, height as i32], &r).unwrap();
        if partial {
            let rows = rows.unwrap();
            assert!((height - rows) * 8 >= height, "{options}");
            assert_eq!(again.pixels[..rows * width], pixels[..rows * width]);
            assert!(again.pixels[rows * width..].iter().all(|v| *v == 0));
        } else {
            assert!(again.pixels == pixels, "{options}");
        }
    }
    // Responses: a source never seen is read whole, then in part.
    let (_, fresh) = gray_noise(width, height + 1);
    for (n, options) in [
        "rs:fill:200:60/g:no",
        "rs:fill:311:97/g:noea:0.1:0.1",
        "rs:fill:500:120/g:ce",
        "rs:fill:100:30/dpr:2/g:nowe",
        "rs:fill:64:64/g:no",
        "rs:fill:900:20/g:ce:0:-200",
        // Every reduction from none to eightyfold, the kept area right
        // above the first row left unread.
        "rs:fill:1100:700/g:no",
        "rs:fill:1000:500/g:no",
        "rs:fill:733:333/g:no",
        "rs:fill:550:211/g:no",
        "rs:fill:367:150/g:nowe",
        "rs:fill:97:31/g:noea",
        "rs:fill:41:9/g:no",
        "rs:fill:13:3/g:no",
        "rs:fill:550:211/g:no/pd:3:5/bg:336699",
        "rs:fill:300:100/g:no/q:60@jpg",
    ]
    .into_iter()
    .enumerate()
    {
        // A private chunk leaves the pixels alone and makes these bytes new
        // to the reader: every row is read.
        let end = source.len() - 12;
        let mut whole = source[..end].to_vec();
        whole.resize(end + 15 + 12, 0);
        let at = crate::png::write_chunk(&mut whole, end, b"xyZw", &[n as u8, 2, 3]);
        crate::png::write_chunk(&mut whole, at, b"IEND", &[]);
        let r = parse(options);
        let complete = super::super::engine::process(whole, &r, &[]).unwrap();
        let seen = super::super::engine::process(source.clone(), &r, &[]).unwrap();
        assert!(complete.body == seen.body, "{options}");
        let first = super::super::engine::process(fresh.clone(), &r, &[]).unwrap();
        let second = super::super::engine::process(fresh.clone(), &r, &[]).unwrap();
        assert!(first.body == second.body, "{options}");
    }
}

#[test]
fn a_damaged_gray_source_under_a_fill_is_refused_every_time() {
    let (width, height) = (1100, 1300);
    let (_, mut source) = gray_noise(width, height + 2);
    let n = source.len();
    // The stream's own checksum, with a chunk checksum that agrees.
    source[n - 17] ^= 1;
    let start = 33 + 4;
    let crc = crc32fast::hash(&source[start..n - 16]);
    source[n - 16..n - 12].copy_from_slice(&crc.to_be_bytes());
    let r = request::parse(
        "/unsafe/rs:fill:200:60/g:no/plain/local:///fixture.png@png",
        &Config::unsafe_local(),
    )
    .unwrap();
    for _ in 0..3 {
        assert!(decode(&source, &r).is_err());
    }
}
