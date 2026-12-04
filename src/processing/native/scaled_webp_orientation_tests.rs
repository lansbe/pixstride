use super::{equal_pixels, head, request, try_load};
use crate::{processing::native::engine, request::OutputFormat};
use libvips::{
    enums::{Angle, BandFormat, Direction, Interpretation, Kernel},
    voption::{Setter, VOption},
    VipsImage,
};
use std::sync::Arc;

fn source(width: i32, height: i32, alpha: bool) -> Arc<Vec<u8>> {
    engine::initialize().unwrap();
    let bands = if alpha { 4 } else { 3 };
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let rgba = [
                (x * 17 + y * 11) as u8,
                (x * 3 + y * 23) as u8,
                (x * y + y) as u8,
                (x * 13 + y * 29) as u8,
            ];
            pixels.extend_from_slice(&rgba[..bands]);
        }
    }
    let image = VipsImage::new_from_owned_u8(pixels, width, height, bands as i32)
        .unwrap()
        .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
        .unwrap();
    Arc::new(
        image
            .write_to_buffer_with_opts(".webp", VOption::new().set("Q", 83).set("keep", 0))
            .unwrap(),
    )
}

#[test]
fn asymmetric_webp_decode_resizes_stored_rows_before_turn_and_flip() {
    for alpha in [false, true] {
        let data = source(91, 53, alpha);
        // Scaled WebPDecode produces 33x19. A vertical Lanczos pass reaches
        // 33x15 before the image is turned and flipped in final axes.
        let decoded = VipsImage::new_from_buffer_with_opts(
            &data,
            "",
            VOption::new().set("scale", 33.0 / 91.0),
        )
        .unwrap();
        assert_eq!([decoded.get_width(), decoded.get_height()], [33, 19]);
        let native_resize = |image: &VipsImage| {
            image
                .resize_with_opts(
                    1.0,
                    VOption::new()
                        .set("vscale", 15.0 / 19.0)
                        .set("kernel", Kernel::Lanczos3 as i32),
                )
                .unwrap()
        };
        let scaled = if alpha {
            let premultiplied = decoded
                .premultiply()
                .unwrap()
                .cast(BandFormat::Uchar)
                .unwrap();
            native_resize(&premultiplied)
                .unpremultiply()
                .unwrap()
                .cast(BandFormat::Uchar)
                .unwrap()
        } else {
            native_resize(&decoded)
        };
        for (options, angle, flip) in [
            (
                "rs:force:15:33/rot:90/fl:1:0",
                Angle::D90,
                Direction::Horizontal,
            ),
            (
                "rs:force:15:33/rot:270/fl:0:1",
                Angle::D270,
                Direction::Vertical,
            ),
            (
                "rs:force:33:15/rot:180/fl:1:0",
                Angle::D180,
                Direction::Horizontal,
            ),
            ("rs:force:33:15/fl:0:1", Angle::D0, Direction::Vertical),
        ] {
            let r = request(options, "webp");
            let loaded = try_load(&data, &head(&data), &r, OutputFormat::Webp)
                .unwrap()
                .expect("static WebP shrinks before explicit orientation");
            assert_eq!(
                [loaded.image.get_width(), loaded.image.get_height()],
                [33, 15]
            );
            let result = engine::process(data.as_ref().clone(), &r, &[]).unwrap();
            assert_eq!(result.origin, [91, 53]);
            let expected = scaled.rot(angle).unwrap().flip(flip).unwrap();
            assert_eq!(
                result.dimensions,
                [
                    expected.get_width() as usize,
                    expected.get_height() as usize
                ]
            );
            equal_pixels(&head(&result.body), &expected);
        }
    }
}

#[test]
fn fill_and_dpr_keep_final_axis_gravity_after_oriented_webp_decode() {
    let data = source(91, 53, true);
    let r = request("rs:fill:9:10/dpr:2/rot:90/fl:1:0/g:so", "webp");
    let result = engine::process(data.as_ref().clone(), &r, &[]).unwrap();
    let expected =
        VipsImage::new_from_buffer_with_opts(&data, "", VOption::new().set("scale", 31.0 / 91.0))
            .unwrap()
            .rot(Angle::D90)
            .unwrap()
            .flip(Direction::Horizontal)
            .unwrap()
            .extract_area(0, 11, 18, 20)
            .unwrap();
    assert_eq!(result.dimensions, [18, 20]);
    equal_pixels(&head(&result.body), &expected);
}

#[test]
fn profile_animation_crop_and_non_reducing_webps_keep_native_geometry() {
    let data = source(91, 53, true);
    let r = request("rs:fit:16:16/rot:90", "webp");
    // Little-endian EXIF containing a single, unrotated orientation tag.
    let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0";
    for (key, metadata) in [
        ("icc-profile-data", &[1, 2, 3][..]),
        ("exif-data", &exif[..]),
    ] {
        let mut h = head(&data);
        h.set_blob_copy(key, metadata).unwrap();
        assert!(try_load(&data, &h, &r, OutputFormat::Webp)
            .unwrap()
            .is_none());
    }
    let mut h = head(&data);
    h.set_int("loop", 0).unwrap(); // An animated container can have only one frame.
    assert!(try_load(&data, &h, &r, OutputFormat::Webp)
        .unwrap()
        .is_none());
    let mut hdr = request("rs:fit:16:16/fl:1", "webp");
    hdr.extra.preserve_hdr = true;
    assert!(try_load(&data, &head(&data), &hdr, OutputFormat::Webp)
        .unwrap()
        .is_none());
    for options in [
        "rs:force:53:91/rot:90",
        "rs:force:100:200:1/rot:90",
        "c:50:40/rs:fit:16:16/fl:1",
    ] {
        assert!(try_load(
            &data,
            &head(&data),
            &request(options, "webp"),
            OutputFormat::Webp
        )
        .unwrap()
        .is_none());
    }
    // A one-pixel axis prevents a uniform reduction, even after a quarter turn.
    let thin = source(1, 511, true);
    let r = request("rs:force:13:1/rot:90", "webp");
    assert!(try_load(&thin, &head(&thin), &r, OutputFormat::Webp)
        .unwrap()
        .is_none());
    assert_eq!(
        engine::process(thin.as_ref().clone(), &r, &[])
            .unwrap()
            .dimensions,
        [13, 1]
    );
}

#[test]
fn oriented_reduction_preserves_full_source_validation_and_work_admission() {
    let data = source(91, 53, true);
    let mut r = request("rs:force:15:33/rot:90", "webp");
    r.extra.max_frame_pixels = 91 * 53 - 1;
    assert!(matches!(
        engine::process(data.as_ref().clone(), &r, &[]),
        Err("native source pixel budget exceeded")
    ));
    r.extra.max_frame_pixels += 1;
    r.extra.max_source_pixels = 91 * 53 - 1;
    assert!(matches!(
        engine::process(data.as_ref().clone(), &r, &[]),
        Err("native source pixel budget exceeded")
    ));
    r.extra.max_source_pixels += 1;
    r.extra.max_source_bytes = data.len() - 1;
    assert!(matches!(
        engine::process(data.as_ref().clone(), &r, &[]),
        Err("native source exceeds byte limit")
    ));
    let r = request("rs:force:4800:4000/rot:90", "webp");
    let large = VipsImage::black(5000, 5000).unwrap();
    assert!(try_load(&data, &large, &r, OutputFormat::Webp)
        .unwrap()
        .is_none());
    let r = request("rs:force:500:5400/rot:90", "webp");
    let asymmetric = VipsImage::black(6000, 4000).unwrap();
    assert!(try_load(&data, &asymmetric, &r, OutputFormat::Webp)
        .unwrap()
        .is_none());
    let r = request("rs:force:15:33/rot:90", "webp");
    let mut truncated = data.as_ref().clone();
    // Preserve RIFF and VP8 header sizes while shortening the entropy payload.
    let tag = truncated.windows(4).position(|b| b == b"VP8 ").unwrap();
    let len = (truncated.len() - tag - 8) / 4 * 2;
    truncated.truncate(tag + 8 + len);
    truncated[tag + 4..tag + 8].copy_from_slice(&(len as u32).to_le_bytes());
    let riff_len = (truncated.len() - 8) as u32;
    truncated[4..8].copy_from_slice(&riff_len.to_le_bytes());
    assert_eq!(head(&truncated).get_width(), 91);
    assert!(engine::process(truncated, &r, &[]).is_err());
}

#[cfg(pixstride_plain_webp)]
#[test]
fn stripped_webp_plans_from_source_dimensions_and_validates_real_pixels() {
    use super::super::super::webp_decode;
    for alpha in [false, true] {
        let bytes = source(91, 53, alpha);
        let mut r = request("rs:fit:27:20", "webp");
        let decoded = webp_decode::prepare(&bytes, &r).unwrap().unwrap();
        assert_eq!(decoded.origin, [91, 53]);
        assert!(decoded.adjusted.is_some());
        let result = engine::process(bytes.as_ref().clone(), &r, &[]).unwrap();
        assert_eq!(result.origin, [91, 53]);
        assert_eq!(result.dimensions, [27, 16]);
        r.extra.max_source_pixels = 91 * 53 - 1;
        assert!(webp_decode::prepare(&bytes, &r).is_err());
        r.extra.max_source_pixels = 91 * 53;
        r.extra.raw = true;
        assert!(webp_decode::prepare(&bytes, &r).unwrap().is_none());
        r.extra.raw = false;
        r.strip_metadata = false;
        assert!(webp_decode::prepare(&bytes, &r).unwrap().is_none());
        let mut corrupt = bytes.as_ref().clone();
        corrupt.truncate(corrupt.len() / 2);
        assert!(engine::process(corrupt, &r, &[]).is_err());
    }
}
