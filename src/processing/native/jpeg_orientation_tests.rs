use super::{super::engine, try_load};
use crate::request::{self, Request};
use libvips::{
    enums::{Angle, Direction, Interpretation, Kernel},
    voption::{Setter, VOption},
    VipsImage,
};
use std::sync::Arc;

fn request(options: &str) -> Request {
    request::parse(
        &format!("/unsafe/{options}/plain/local:///fixture.jpg@png"),
        &request::Config::unsafe_local(),
    )
    .unwrap()
}

fn fixture(width: i32, height: i32, exif: i32, profile: bool) -> Vec<u8> {
    engine::initialize().unwrap();
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            pixels.extend([
                (x * 220 / width + y * 20 / height) as u8,
                (y * 160 / height + x * 50 / width) as u8,
                (40 + x * 90 / width + y * 90 / height + (x / 9 + y / 11) % 2 * 18) as u8,
            ]);
        }
    }
    let mut image = VipsImage::new_from_owned_u8(pixels, width, height, 3).unwrap();
    image.set_int("orientation", exif).unwrap();
    let mut options = VOption::new().set("Q", 90);
    if profile {
        options = options.set("profile", "srgb");
    }
    image.write_to_buffer_with_opts(".jpg", options).unwrap()
}

fn reference(bytes: &[u8], shrink: i32, target: [i32; 2]) -> VipsImage {
    let image =
        VipsImage::new_from_buffer_with_opts(bytes, "", VOption::new().set("shrink", shrink))
            .unwrap();
    image
        .resize_with_opts(
            f64::from(target[0]) / f64::from(image.get_width()),
            VOption::new()
                .set(
                    "vscale",
                    f64::from(target[1]) / f64::from(image.get_height()),
                )
                .set("kernel", Kernel::Lanczos3 as i32),
        )
        .unwrap()
}

fn exif_transform(image: VipsImage, orientation: i32) -> VipsImage {
    use Angle::{D180, D270, D90};
    use Direction::{Horizontal, Vertical};
    match orientation {
        1 => image,
        2 => image.flip(Horizontal).unwrap(),
        3 => image.rot(D180).unwrap(),
        4 => image.flip(Vertical).unwrap(),
        5 => image.rot(D90).unwrap().flip(Horizontal).unwrap(),
        6 => image.rot(D90).unwrap(),
        7 => image.rot(D90).unwrap().flip(Vertical).unwrap(),
        8 => image.rot(D270).unwrap(),
        _ => unreachable!(),
    }
}

fn same_pixels(actual: &[u8], expected: &[u8]) {
    assert_eq!(actual.len(), expected.len());
    assert!(
        actual == expected,
        "first differing channel at {:?}",
        actual.iter().zip(expected).position(|(a, b)| a != b)
    );
}

#[test]
fn all_exif_permutations_match_source_order_jpeg_shrink_then_explicit_turn_and_flip() {
    for exif in 1..=8 {
        let data = Arc::new(fixture(151, 107, exif, false));
        let head = super::super::shared::load(&data, VOption::new()).unwrap();
        assert_eq!(head.get_int("orientation").unwrap(), exif);
        let r = request("rs:force:17:21/rot:90/fl:1:0");
        let (scaled, p) = try_load(&data, &head, &r)
            .unwrap()
            .expect("oriented JPEG reduced load");
        let stored_target = if exif >= 5 { [17, 21] } else { [21, 17] };
        assert_eq!([scaled.get_width(), scaled.get_height()], stored_target);
        assert_eq!(p.target, [17, 21]);
        assert_eq!(p.scale, [1.0; 2]);
        let out = engine::process(data.to_vec(), &r, &[]).unwrap();
        assert_eq!(out.dimensions, [17, 21]);
        let actual = VipsImage::new_from_buffer(&out.body, "")
            .unwrap()
            .write_to_memory();
        for shrink in [4, 1] {
            let expected = exif_transform(reference(&data, shrink, stored_target), exif)
                .rot(Angle::D90)
                .unwrap()
                .flip(Direction::Horizontal)
                .unwrap()
                .write_to_memory();
            // imgproxy uses a reduced IDCT here. The full-resolution IDCT
            // yields observably different samples on this odd, subsampled JPEG.
            if shrink == 4 {
                same_pixels(&actual, &expected);
            } else {
                assert_ne!(actual, expected);
            }
        }
    }
}

#[test]
fn odd_fit_chooses_shrink_from_both_rounded_edges_and_uses_the_fractional_residual() {
    let data = Arc::new(fixture(200, 101, 6, false));
    let r = request("rs:fit:0:25");
    let out = engine::process(data.to_vec(), &r, &[]).unwrap();
    assert_eq!(out.dimensions, [13, 25]);
    // Full width permits 8x shrink but the rounded short edge is 13,
    // so the reference decoder uses 4x and leaves the unrounded y residual.
    let raw =
        VipsImage::new_from_buffer_with_opts(&data, "", VOption::new().set("shrink", 4)).unwrap();
    let scaled = raw
        .resize_with_opts(
            25.0 / f64::from(raw.get_width()),
            VOption::new()
                .set("vscale", 12.625 / f64::from(raw.get_height()))
                .set("kernel", Kernel::Lanczos3 as i32),
        )
        .unwrap();
    let expected = scaled.rot(Angle::D90).unwrap().write_to_memory();
    let actual = VipsImage::new_from_buffer(&out.body, "")
        .unwrap()
        .write_to_memory();
    same_pixels(&actual, &expected);
}

#[test]
fn four_ink_jpeg_is_reduced_by_the_decoder_before_its_colour_conversion() {
    let bytes = VipsImage::new_from_buffer(&fixture(256, 192, 1, false), "")
        .unwrap()
        .colourspace(Interpretation::Cmyk)
        .unwrap()
        .write_to_buffer_with_opts(".jpg", VOption::new().set("Q", 90).set("keep", 0))
        .unwrap();
    let data = Arc::new(bytes);
    // Without a profile, the request and the reference below convert alike.
    let head = VipsImage::new_from_buffer(&data, "").unwrap();
    assert_eq!(head.get_bands(), 4);
    assert_eq!(head.get_typeof("icc-profile-data").unwrap_or(0), 0);
    let (image, _) = try_load(&data, &head, &request("rs:force:60:40"))
        .unwrap()
        .unwrap();
    assert_eq!([image.get_width(), image.get_height()], [64, 48]);
    // Without a reduction, and with a turn, the stored samples stay whole.
    for options in ["rs:force:200:150", "rs:force:60:40/rot:90"] {
        assert!(try_load(&data, &head, &request(options)).unwrap().is_none());
    }
    let out = engine::process(data.to_vec(), &request("rs:force:60:40"), &[]).unwrap();
    assert_eq!(out.dimensions, [60, 40]);
    let reduced =
        VipsImage::new_from_buffer_with_opts(&data, "", VOption::new().set("shrink", 4)).unwrap();
    let srgb = reduced.colourspace(Interpretation::Srgb).unwrap();
    let expected = srgb
        .resize_with_opts(
            60.0 / 64.0,
            VOption::new()
                .set("vscale", 40.0 / 48.0)
                .set("kernel", Kernel::Lanczos3 as i32),
        )
        .unwrap()
        .write_to_memory();
    let actual = VipsImage::new_from_buffer(&out.body, "")
        .unwrap()
        .write_to_memory();
    same_pixels(&actual, &expected);
}

#[test]
fn a_large_jpeg_output_reads_its_source_inside_the_pipeline() {
    if !super::super::jpeg_region::available() {
        return;
    }
    let data = Arc::new(fixture(2600, 1700, 1, false));
    let head = VipsImage::new_from_buffer(&data, "").unwrap();
    let whole = head.write_to_memory();
    // The owned decode carries no loader name; the libvips source does.
    for (options, jpeg, streamed) in [
        ("rs:force:2500:1650", true, true),
        ("rs:force:2500:1650", false, false),
        ("rs:force:1200:800", true, false),
    ] {
        let mut r = request(options);
        if jpeg {
            r.format = Some(request::OutputFormat::Jpeg);
        }
        let (image, _) = try_load(&data, &head, &r).unwrap().unwrap();
        assert_eq!(
            image.get_typeof("vips-loader").unwrap_or(0) != 0,
            streamed,
            "{options} {jpeg}"
        );
        if image.get_width() == 2600 {
            same_pixels(&image.write_to_memory(), &whole);
        }
    }
}

#[test]
fn reduced_exif_fill_preserves_decoder_samples_and_final_axis_gravity() {
    let data = fixture(151, 107, 6, false);
    let raw =
        VipsImage::new_from_buffer_with_opts(&data, "", VOption::new().set("shrink", 8)).unwrap();
    // The eighth-resolution decoder has already rounded to the intended
    // 18x13 span. A redundant fractional resize would shift the crop samples.
    assert_eq!([raw.get_width(), raw.get_height()], [18, 13]);
    let upright = raw.rot(Angle::D90).unwrap();
    let expected = upright
        .extract_area(0, upright.get_height() - 13, 13, 13)
        .unwrap()
        .write_to_memory();
    let out = engine::process(data, &request("rs:fill:13:13/g:soea"), &[]).unwrap();
    assert_eq!(out.dimensions, [13, 13]);
    let actual = VipsImage::new_from_buffer(&out.body, "")
        .unwrap()
        .write_to_memory();
    same_pixels(&actual, &expected);
}

#[test]
fn oriented_progressive_grayscale_keeps_one_band_and_reduced_decoder_samples() {
    let rgb = fixture(151, 107, 3, false);
    let image = VipsImage::new_from_buffer(&rgb, "")
        .unwrap()
        .colourspace(libvips::enums::Interpretation::BW)
        .unwrap();
    let gray = image
        .write_to_buffer_with_opts(".jpg", VOption::new().set("interlace", true))
        .unwrap();
    let r = request("rs:force:15:10");
    let expected = reference(&gray, 8, [15, 10])
        .rot(Angle::D180)
        .unwrap()
        .write_to_memory();
    let result = engine::process(gray, &r, &[]).unwrap();
    let output = VipsImage::new_from_buffer(&result.body, "").unwrap();
    assert_eq!(output.get_bands(), 1);
    same_pixels(&output.write_to_memory(), &expected);
}

#[test]
fn crop_profile_and_unreduced_downscales_keep_full_jpeg_route() {
    let data = Arc::new(fixture(151, 107, 6, false));
    let head = super::super::shared::load(&data, VOption::new()).unwrap();
    for ops in [
        "c:80:40:ce/rs:fit:15:15",
        "rs:force:107:151",
        "rs:force:20:101",
        "rs:fit:10:10/trim:10",
    ] {
        assert!(
            try_load(&data, &head, &request(ops)).unwrap().is_none(),
            "{ops}"
        );
    }
    let profiled = Arc::new(fixture(151, 107, 6, true));
    let head = super::super::shared::load(&profiled, VOption::new()).unwrap();
    assert_ne!(head.get_typeof("icc-profile-data").unwrap(), 0);
    let r = request("rs:fit:15:15");
    assert!(try_load(&profiled, &head, &r).unwrap().is_none());
    assert!(engine::process(profiled.to_vec(), &r, &[]).is_ok());
}

#[test]
fn full_resolution_jpeg_resamples_stored_axes_before_exif_rotation() {
    let data = fixture(151, 107, 6, false);
    let r = request("rs:force:172:91:1");
    let expected = reference(&data, 1, [91, 172]).rot(Angle::D90).unwrap();
    let result = engine::process(data.clone(), &r, &[]).unwrap();
    let image = VipsImage::new_from_buffer(&result.body, "").unwrap();
    assert_eq!([image.get_width(), image.get_height()], [172, 91]);
    same_pixels(&image.write_to_memory(), &expected.write_to_memory());
    assert!(engine::process(data[..data.len() - 2].to_vec(), &r, &[]).is_err());
}

#[test]
fn reduced_oriented_result_crop_requires_complete_jpeg_scan() {
    let data = fixture(383, 521, 6, false);
    let r = request("rs:fill:18:37/g:no/rot:270");
    assert!(engine::process(data.clone(), &r, &[]).is_ok());
    for end in [data.len() * 9 / 10, data.len() - 2] {
        assert!(
            engine::process(data[..end].to_vec(), &r, &[]).is_err(),
            "accepted JPEG truncated at {end}"
        );
    }
}

#[test]
fn disabled_autorotation_uses_stored_axes_with_explicit_flip() {
    let bytes = fixture(151, 107, 8, false);
    let r = request("ar:0/rs:force:19:13/fl:0:1");
    let out = engine::process(bytes.clone(), &r, &[]).unwrap();
    let expected = reference(&bytes, 4, [19, 13])
        .flip(Direction::Vertical)
        .unwrap()
        .write_to_memory();
    let actual = VipsImage::new_from_buffer(&out.body, "")
        .unwrap()
        .write_to_memory();
    same_pixels(&actual, &expected);
}

#[test]
fn jpeg_crop_uses_per_axis_decoder_dimensions_before_resizing() {
    let bytes = fixture(156, 117, 1, false);
    let reduced =
        VipsImage::new_from_buffer_with_opts(&bytes, "", VOption::new().set("shrink", 2)).unwrap();
    assert_eq!([reduced.get_width(), reduced.get_height()], [78, 58]);
    // Both requests select 98x59 in the source, mapping to 49x29 after JPEG shrink.
    // Absolute offsets shrink with their axis; relative offsets stay relative.
    for (crop, x, y) in [("0.625:0.5:noea", 29, 0), ("98.9:59.9:noea:2:0.1", 28, 6)] {
        let r = request(&format!("c:{crop}/rs:force:34:21:1"));
        let out = engine::process(bytes.clone(), &r, &[]).unwrap();
        assert_eq!(out.dimensions, [34, 21]);
        let actual = VipsImage::new_from_buffer(&out.body, "").unwrap();
        let expected = reduced
            .extract_area(x, y, 49, 29)
            .unwrap()
            .resize_with_opts(
                (34.0 / 98.0) * (156.0 / 78.0),
                VOption::new()
                    .set("vscale", (21.0 / 59.0) * (117.0 / 58.0))
                    .set("kernel", Kernel::Lanczos3 as i32),
            )
            .unwrap();
        same_pixels(&actual.write_to_memory(), &expected.write_to_memory());
    }
}

#[test]
fn reduced_source_crop_validates_jpeg_tail_before_returning_top_rows() {
    let data = fixture(383, 521, 1, false);
    let r = request("c:0.5:0.5:nowe/rs:force:19:31");
    assert!(engine::process(data.clone(), &r, &[]).is_ok());
    for end in [data.len() * 9 / 10, data.len() - 2] {
        assert!(engine::process(data[..end].to_vec(), &r, &[]).is_err());
    }
}

#[test]
fn small_source_crop_streams_every_row_and_keeps_the_exact_source_samples() {
    let data = fixture(1024, 512, 1, false);
    let bytes = Arc::new(data);
    let head = engine::load(&bytes, 1, false).unwrap();
    for (options, left, top) in [
        ("c:41:37:nowe", 0, 0),
        ("c:41:37:soea:4:3", 1024 - 41 - 4, 512 - 37 - 3),
    ] {
        let r = request(options);
        let expected = head
            .extract_area(left, top, 41, 37)
            .unwrap()
            .write_to_memory();
        let image = super::stream_crop(&bytes, &head, &r, [41, 37])
            .unwrap()
            .unwrap();
        assert_eq!(image.write_to_memory(), expected);
        let damaged = Arc::new(bytes[..bytes.len() * 9 / 10].to_vec());
        assert!(super::stream_crop(&damaged, &head, &r, [41, 37]).is_err());
    }
    let mut r = request("c:41:37:nowe");
    r.strip_metadata = false;
    assert!(super::stream_crop(&bytes, &head, &r, [41, 37])
        .unwrap()
        .is_none());
}

#[test]
fn exif_source_crop_resamples_stored_rows_then_rotates() {
    // For a displayed top-right crop, these are the stored origins in each
    // EXIF orientation of an 80 x 60 half-IDCT raster.
    for (index, [left, top]) in [
        [40, 0],
        [0, 0],
        [0, 30],
        [40, 30],
        [0, 30],
        [0, 0],
        [40, 0],
        [40, 30],
    ]
    .into_iter()
    .enumerate()
    {
        let exif = index as i32 + 1;
        let bytes = fixture(160, 120, exif, false);
        let source =
            VipsImage::new_from_buffer_with_opts(&bytes, "", VOption::new().set("shrink", 2))
                .unwrap();
        let [w, h] = if exif < 5 { [30., 20.] } else { [20., 30.] };
        let expected = source
            .extract_area(left, top, 40, 30)
            .unwrap()
            .resize_with_opts(w / 40., VOption::new().set("vscale", h / 30.))
            .unwrap()
            .autorot()
            .unwrap();
        let r = request("c:0.5:0.5:noea/rs:force:30:20:1");
        let out = engine::process(bytes.clone(), &r, &[]).unwrap();
        let actual = VipsImage::new_from_buffer(&out.body, "").unwrap();
        same_pixels(&actual.write_to_memory(), &expected.write_to_memory());
        assert!(engine::process(bytes[..bytes.len() - 2].to_vec(), &r, &[]).is_err());
    }
}

#[test]
fn jpeg_crop_composes_exif_before_the_requested_turn_and_flip() {
    // EXIF 6 followed by a clockwise turn and horizontal flip is a vertical
    // flip. EXIF 2 with the same requested operations is a 270-degree turn.
    for (exif, net_orientation, stored_size) in [(6, 4, [30., 20.]), (2, 8, [20., 30.])] {
        let bytes = fixture(160, 120, exif, false);
        let raw = VipsImage::new_from_buffer_with_opts(&bytes, "", VOption::new().set("shrink", 2))
            .unwrap();
        // Both transformations map display top-right to stored bottom-right.
        let cropped = raw.extract_area(40, 30, 40, 30).unwrap();
        let scaled = cropped
            .resize_with_opts(
                stored_size[0] / 40.,
                VOption::new().set("vscale", stored_size[1] / 30.),
            )
            .unwrap();
        let expected = exif_transform(scaled, net_orientation);
        let r = request("c:0.5:0.5:noea/rs:force:30:20:1/rot:90/fl:1:0");
        let out = engine::process(bytes, &r, &[]).unwrap();
        assert_eq!(out.dimensions, [30, 20]);
        let actual = VipsImage::new_from_buffer(&out.body, "").unwrap();
        same_pixels(&actual.write_to_memory(), &expected.write_to_memory());
    }
}

#[cfg(pixstride_jpeg_region)]
#[test]
fn large_direct_crop_matches_full_scanlines_for_every_orientation() {
    if !super::super::jpeg_region::available() {
        return;
    }
    for exif in 1..=8 {
        let bytes = fixture(1027, 859, exif, false);
        for target in ["233:151", "97:71"] {
            let r = request(&format!(
                "c:245:187:soea:3:-1/rot:90/fl:1:0/rs:force:{target}:1"
            ));
            let direct = engine::process(bytes.clone(), &r, &[]).unwrap();
            let mut full = r;
            full.extra.keep_copyright = true;
            let fallback = engine::process(bytes.clone(), &full, &[]).unwrap();
            assert_eq!(direct.dimensions, fallback.dimensions);
            let decode = |data: &[u8]| {
                VipsImage::new_from_buffer(data, "")
                    .unwrap()
                    .write_to_memory()
            };
            same_pixels(&decode(&direct.body), &decode(&fallback.body));
        }
    }
}
