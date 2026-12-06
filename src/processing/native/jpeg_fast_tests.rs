//! The decoder must equal libjpeg or decline.
use libvips::VipsImage;

extern "C" {
    fn pixstride_jpeg_fast_every(
        src: *const u8,
        n: usize,
        shrink: i32,
        source: *const i32,
        rectangle: *const i32,
        bands: i32,
        out: *mut u8,
        capacity: usize,
    ) -> i32;
    fn pixstride_jpeg_fast(
        src: *const u8,
        n: usize,
        shrink: i32,
        source: *const i32,
        rectangle: *const i32,
        bands: i32,
        out: *mut u8,
        capacity: usize,
    ) -> i32;
    fn pixstride_read_jpeg_region_libjpeg(
        src: *const u8,
        n: usize,
        shrink: i32,
        source: *const i32,
        rectangle: *const i32,
        bands: i32,
        out: *mut u8,
        capacity: usize,
    ) -> i32;
}

type Decoder =
    unsafe extern "C" fn(*const u8, usize, i32, *const i32, *const i32, i32, *mut u8, usize) -> i32;

const SIZE: [i32; 2] = [1024, 640];

fn decode(f: Decoder, data: &[u8], shrink: i32, rect: [i32; 4], bands: i32) -> Option<Vec<u8>> {
    let size = (rect[2] * rect[3] * bands) as usize;
    let mut out = vec![0u8; size];
    // SAFETY: every pointer is live for the call and `out` holds `size` bytes.
    let status = unsafe {
        f(
            data.as_ptr(),
            data.len(),
            shrink,
            SIZE.as_ptr(),
            rect.as_ptr(),
            bands,
            out.as_mut_ptr(),
            size,
        )
    };
    (status == 0).then_some(out)
}

/// A photo-like raster: smooth gradients with detail, so that blocks carry
/// both short and long codes.
fn jpeg(bands: i32, options: &str) -> Vec<u8> {
    super::super::engine::initialize().unwrap();
    let [w, h] = SIZE;
    let mut state = 0x2545_f491_u32;
    let pixels = (0..w * h * bands)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let (x, y) = ((i / bands) % w, (i / bands) / w);
            let noise = if (x / 64 + y / 64) % 3 == 0 {
                (state >> 26) as i32
            } else {
                (state >> 30) as i32
            };
            ((x * 3 + y * 2 + i % bands * 40) / 8 + noise).clamp(0, 255) as u8
        })
        .collect();
    let image = VipsImage::new_from_owned_u8(pixels, w, h, bands).unwrap();
    image.write_to_buffer(&format!(".jpg[{options}]")).unwrap()
}

#[test]
fn reduced_decoder_equals_libjpeg_on_whole_images_and_rectangles() {
    if !super::available() {
        return;
    }
    for (bands, options, shrinks) in [
        (3, "Q=92,subsample_mode=off", &[2, 4, 8][..]),
        (1, "Q=92,subsample_mode=off", &[2, 4, 8][..]),
        (
            3,
            "Q=92,subsample_mode=off,interlace=true",
            &[1, 2, 4, 8][..],
        ),
        (1, "Q=88,interlace=true", &[1, 2, 4, 8][..]),
    ] {
        let data = jpeg(bands, options);
        for &shrink in shrinks {
            let [w, h] = SIZE.map(|v| v / shrink);
            for rect in [
                [0, 0, w, h],
                [5, 3, w - 9, h - 7],
                [w / 2, h / 3, 1, 1],
                [w - 17, 0, 17, h],
                [0, h - 2, w, 2],
            ] {
                let fast = decode(pixstride_jpeg_fast_every, &data, shrink, rect, bands);
                let reference = decode(
                    pixstride_read_jpeg_region_libjpeg,
                    &data,
                    shrink,
                    rect,
                    bands,
                );
                assert!(reference.is_some());
                assert_eq!(
                    fast, reference,
                    "{bands} bands, {options}, 1/{shrink}, {rect:?}"
                );
            }
        }
    }
}

#[test]
fn reduced_decoder_declines_what_it_does_not_cover() {
    if !super::available() {
        return;
    }
    let plain = jpeg(3, "Q=92,subsample_mode=off");
    let full = |data: &[u8], shrink: i32| {
        let [w, h] = SIZE.map(|v| v / shrink);
        decode(pixstride_jpeg_fast_every, data, shrink, [0, 0, w, h], 3)
    };
    assert!(full(&plain, 1).is_none());
    assert!(full(&jpeg(3, "Q=80,subsample_mode=on"), 2).is_none());
    assert!(full(&jpeg(3, "Q=80,subsample_mode=on,interlace=true"), 4).is_none());
    // Fill bytes where a marker is expected: libjpeg reads on and rejects.
    let mut filled = plain.clone();
    assert_eq!(filled[2..4], [0xFF, 0xE0]);
    filled[3] = 0xFF;
    assert!(full(&filled, 2).is_none());
    for shrink in [2, 4, 8] {
        // A scan that stops early, or continues after its last block, is
        // libjpeg's to accept or reject.
        assert!(full(&plain[..plain.len() - 7], shrink).is_none());
        assert!(full(&plain[..plain.len() / 2], shrink).is_none());
        let mut longer = plain[..plain.len() - 2].to_vec();
        longer.extend_from_slice(&[0x12, 0x34, 0x56, 0xFF, 0xD9]);
        assert!(full(&longer, shrink).is_none());
        let [w, h] = SIZE.map(|v| v / shrink);
        assert!(decode(pixstride_jpeg_fast_every, &plain, shrink, [1, 0, w, h], 3).is_none());
        assert!(decode(pixstride_jpeg_fast_every, &plain, shrink, [0, 0, w, h], 1).is_none());
    }
}

#[test]
fn damaged_scans_are_declined_or_decoded_as_libjpeg_decodes_them() {
    if !super::available() {
        return;
    }
    let files = [
        jpeg(3, "Q=92,subsample_mode=off"),
        jpeg(3, "Q=92,subsample_mode=off,interlace=true"),
    ];
    let mut state = 7u32;
    let mut next = |limit: usize| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (state >> 8) as usize % limit
    };
    let mut accepted = 0;
    for round in 0..480 {
        let progressive = round % 2;
        let mut data = files[progressive].clone();
        let at = 700 + next(data.len() - 700);
        match round / 2 % 3 {
            0 => data[at] ^= 1 << next(8),
            1 => data[at] = next(256) as u8,
            _ => data[at] = 0xFF,
        }
        let shrink = if progressive == 1 {
            1 << (round / 2 % 4)
        } else {
            2 << (round / 2 % 3)
        };
        let [w, h] = SIZE.map(|v| v / shrink);
        if let Some(fast) = decode(pixstride_jpeg_fast_every, &data, shrink, [0, 0, w, h], 3) {
            let reference = decode(
                pixstride_read_jpeg_region_libjpeg,
                &data,
                shrink,
                [0, 0, w, h],
                3,
            );
            assert_eq!(Some(fast), reference, "mutation {round} at {at}");
            accepted += 1;
        }
    }
    // Most single-byte changes desynchronise the scan; none may be accepted
    // with other pixels than libjpeg's.
    assert!(accepted < 480);
}

#[test]
fn only_the_sizes_measured_faster_than_libjpeg_are_taken() {
    if !super::available() {
        return;
    }
    let whole = |data: &[u8], shrink: i32| {
        let [w, h] = SIZE.map(|v| v / shrink);
        decode(pixstride_jpeg_fast, data, shrink, [0, 0, w, h], 3).is_some()
    };
    let baseline = jpeg(3, "Q=92,subsample_mode=off");
    let progressive = jpeg(3, "Q=92,subsample_mode=off,interlace=true");
    assert!(whole(&baseline, 8));
    assert!(whole(&progressive, 8));
    assert!(whole(&progressive, 4));
    for shrink in [1, 2, 4] {
        assert!(!whole(&baseline, shrink));
    }
    for shrink in [1, 2] {
        assert!(!whole(&progressive, shrink));
    }
}
