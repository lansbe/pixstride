use super::*;
use crate::request::{self, Config};

fn request(options: &str) -> request::Request {
    request::parse(
        &format!("/unsafe/{options}/plain/local:///fixture.jpg@jpg"),
        &Config::unsafe_local(),
    )
    .unwrap()
}

#[test]
fn shrinks_only_when_both_axes_have_enough_source_samples() {
    let fit = request("rs:fit:320:320");
    let shrink = |w, h, r| {
        let p = plan(w, h, r).unwrap().unwrap();
        jpeg_shrink(p.scale[0].max(p.scale[1]))
    };
    assert_eq!(shrink(2048, 920, &fit), 4);
    let fill = request("rs:fill:256:256");
    assert_eq!(shrink(2048, 920, &fill), 2);
    assert_eq!(shrink(320, 144, &fit), 1);
    assert!(plan(2048, 920, &request("c:800:600:ce")).unwrap().is_none());
    assert_eq!(shrink(2048, 920, &request("rot:90")), 1);
    assert!(plan(2048, 920, &request("rs:fit:320:320/trim:10"))
        .unwrap()
        .is_none());
}

#[test]
fn odd_jpeg_sizes_keep_the_unrounded_resize_plan() {
    let r = request("rs:fit:25:25");
    let p = plan(101, 71, &r).unwrap().unwrap();
    assert_eq!(jpeg_shrink(p.scale[0].max(p.scale[1])), 4);
    let p = adjust(p, [101, 71], [26, 18]);
    assert_eq!((26.0 * p.scale[0]).round_ties_even(), 25.0);
    assert_eq!((18.0 * p.scale[1]).round_ties_even(), 18.0);
    assert_eq!(p.target, [25, 25]);
}

#[test]
fn repeated_encoding_and_row_rewinds_keep_random_access() {
    assert!(sequential(&request("rs:fit:320:320")));
    assert!(!sequential(&request("rs:fit:320:320/mb:500")));
    assert!(sequential(&request("rs:fit:320:320/sh:1")));
    assert!(sequential(&request("rs:fit:320:320/bl:2")));
    assert!(!sequential(&request("rs:fit:320:320/trim:10")));
    assert!(!sequential(&request("rot:90")));
}

#[test]
fn tiff_streaming_requires_one_monotonic_pass() {
    use crate::request::OutputFormat::{Png, Tiff};
    super::super::engine::initialize().unwrap();
    let mut head = VipsImage::new_from_owned_u8(vec![0; 6], 2, 1, 3).unwrap();
    assert_eq!(
        source_access(Some(Tiff), &head, &request("rs:fit:640:640")),
        Access::Sequential
    );
    for options in [
        "rot:90",
        "c:80:60:ce",
        "rs:fit:640:640/mb:500",
        "trim:10",
        "rs:fit:640:640/g:sm",
    ] {
        assert_eq!(
            source_access(Some(Tiff), &head, &request(options)),
            Access::Random
        );
    }
    assert_eq!(
        source_access(Some(Png), &head, &request("rs:fit:640:640")),
        Access::Random
    );
    head.set_int("orientation", 6).unwrap();
    assert_eq!(
        source_access(Some(Tiff), &head, &request("rs:fit:640:640")),
        Access::Random
    );
    assert_eq!(
        source_access(Some(Tiff), &head, &request("ar:0/rs:fit:640:640")),
        Access::Sequential
    );
}

#[test]
fn gif_first_page_streams_only_for_monotonic_consumers() {
    use crate::request::OutputFormat::{Gif, Tiff};
    for options in ["rs:fit:24:12", "rs:fill:16:2/g:so", "c:4:3:so"] {
        assert_eq!(
            first_page_access(Gif, &request(options)),
            Access::Sequential
        );
        assert_eq!(first_page_access(Tiff, &request(options)), Access::Random);
    }
    for options in [
        "rot:90",
        "fl:0:1",
        "trim:10",
        "rs:fit:4:3/mb:128",
        "c:4:3:sm",
    ] {
        assert_eq!(first_page_access(Gif, &request(options)), Access::Random);
    }
}

#[test]
fn static_gif_preserves_first_frame_composition_and_container_limits() {
    use crate::request::OutputFormat::{Bmp, Gif};
    use gif::{DisposalMethod, Encoder, Frame};
    use std::borrow::Cow;
    let mut source = Vec::new();
    {
        let mut encoder = Encoder::new(&mut source, 5, 4, &[0, 0, 0, 255, 0, 0]).unwrap();
        let first = Frame {
            left: 1,
            top: 1,
            width: 2,
            height: 2,
            palette: Some(vec![0, 0, 0, 20, 180, 60]),
            transparent: Some(0),
            dispose: DisposalMethod::Previous,
            buffer: Cow::Borrowed(&[1, 0, 0, 1]),
            ..Default::default()
        };
        let second = Frame {
            width: 5,
            height: 4,
            dispose: DisposalMethod::Background,
            buffer: Cow::Owned(vec![1; 20]),
            ..Default::default()
        };
        encoder.write_frame(&first).unwrap();
        encoder.write_frame(&second).unwrap();
    }
    super::super::engine::initialize().unwrap();
    let baseline = super::super::engine::load(&source, 1, false).unwrap();
    let expected = super::super::raster::export(&baseline).unwrap();
    assert_eq!(&expected[(5 + 1) * 4..(5 + 2) * 4], &[20, 180, 60, 255]);
    assert_eq!(expected[(5 + 2) * 4 + 3], 0);
    let mut r = request("maf:2");
    r.format = Some(Bmp);
    let output = super::super::engine::process(source.clone(), &r, &[]).unwrap();
    let (w, h, bands, pixels) = crate::image::BmpView::parse(&output.body)
        .unwrap()
        .decode_native()
        .unwrap();
    assert_eq!((w, h, bands), (5, 4, 4));
    assert_eq!(pixels.as_slice(), &*expected);
    assert!(super::super::engine::process(source[..source.len() / 2].to_vec(), &r, &[]).is_err());
    r.format = Some(Gif);
    let animation = super::super::engine::process(source.clone(), &r, &[]).unwrap();
    let pages = super::super::engine::load(&animation.body, 2, false).unwrap();
    assert_eq!((pages.get_n_pages(), pages.get_height()), (2, 8));
    r.format = Some(Bmp);
    r.extra.max_source_pixels = 39;
    assert!(super::super::engine::process(source, &r, &[]).is_err());
}

#[test]
fn cropped_jpeg_materialization_keeps_pixels_and_releases_encoded_source() {
    use std::sync::Arc;
    super::super::engine::initialize().unwrap();
    let pixels = (0..67 * 43 * 3).map(|n| (n * 73 + 9) as u8).collect();
    let image = VipsImage::new_from_owned_u8(pixels, 67, 43, 3).unwrap();
    let data = Arc::new(image.write_to_buffer(".jpg").unwrap());
    drop(image);
    let weak = Arc::downgrade(&data);
    let head = super::super::shared::load(&data, VOption::new()).unwrap();
    let expected = super::super::raster::export(&head).unwrap();
    let r = request("c:19:13:ce/rs:fit:9:9");
    let eager = crop_input(&data, &head, &r)
        .unwrap()
        .expect("bounded crop route");
    drop(head);
    drop(data);
    libvips::Vips::thread_shutdown();
    assert!(weak.upgrade().is_none(), "materialized JPEG retains source");
    assert_eq!(&*super::super::raster::export(&eager).unwrap(), &*expected);
    let (cropped, _) = super::super::geometry::apply(eager, &r, false, None).unwrap();
    assert_eq!((cropped.get_width(), cropped.get_height()), (9, 6));
    let pixels = super::super::raster::export(&cropped).unwrap();
    assert_eq!(pixels.len(), 9 * 6 * 3);
}

#[test]
fn implicit_vertical_crops_reject_truncated_jpeg_tails() {
    super::super::engine::initialize().unwrap();
    let mut state = 1u32;
    let pixels = (0..256 * 1024 * 3)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect();
    let image = VipsImage::new_from_owned_u8(pixels, 256, 1024, 3).unwrap();
    let data = image
        .write_to_buffer_with_opts(".jpg", VOption::new().set("Q", 90))
        .unwrap();
    drop(image);
    for options in [
        "rs:fill:128:16/g:ce",
        "rs:fill:128:16/g:no",
        "rs:auto:64:128/g:ce",
        "rs:fit:128:64/sh:1",
    ] {
        let mut r = request(options);
        r.format = Some(if options.ends_with("sh:1") {
            crate::request::OutputFormat::Jpeg
        } else {
            crate::request::OutputFormat::Png
        });
        assert!(super::super::engine::process(data.clone(), &r, &[]).is_ok());
        let truncated = data[..data.len() * 9 / 10].to_vec();
        assert!(
            super::super::engine::process(truncated, &r, &[]).is_err(),
            "accepted truncated JPEG with {options}"
        );
    }
}

#[test]
fn tiff_vertical_crop_requires_complete_source_access() {
    super::super::engine::initialize().unwrap();
    let head = VipsImage::new_from_owned_u8(vec![0; 4 * 16 * 3], 4, 16, 3).unwrap();
    for options in ["rs:fill:4:1", "rs:auto:2:4", "rs:fill-down:4:1"] {
        assert_eq!(
            source_access(
                Some(crate::request::OutputFormat::Tiff),
                &head,
                &request(options)
            ),
            Access::Random,
            "sequential TIFF can discard rows with {options}"
        );
    }
}

#[cfg(pixstride_jpeg_region)]
#[test]
fn scanline_regions_match_odd_native_reductions_and_validate_the_tail() {
    super::super::engine::initialize().unwrap();
    if !super::super::jpeg_region::available() {
        return;
    }
    let (w, h) = (131, 97);
    let pixels = (0..w * h * 3)
        .map(|i| ((i * 31 + i / 29) % 251) as u8)
        .collect();
    let seed = VipsImage::new_from_owned_u8(pixels, w, h, 3).unwrap();
    let source = std::sync::Arc::new(seed.write_to_buffer(".jpg").unwrap());
    let head = super::super::engine::load(&source, 1, false).unwrap();
    let r = request("rs:fit:33:27");
    for shrink in [1, 2, 4, 8] {
        let original = load(&source, shrink, Access::Random).unwrap();
        let full = super::super::jpeg_region::decode(&source, &head, &r, shrink, None)
            .unwrap()
            .unwrap();
        assert_eq!(
            (full.get_width(), full.get_height()),
            (original.get_width(), original.get_height())
        );
        let samples = |im: &VipsImage| super::super::raster::export(im).unwrap().as_ref().to_vec();
        assert_eq!(samples(&full), samples(&original));
        let rect = [3, 2, original.get_width() - 5, original.get_height() - 3];
        let section = super::super::jpeg_region::decode(&source, &head, &r, shrink, Some(rect))
            .unwrap()
            .unwrap();
        assert_eq!(
            samples(&section),
            samples(
                &original
                    .extract_area(rect[0], rect[1], rect[2], rect[3])
                    .unwrap()
            )
        );
    }
    // Most rows lie under this crop. They are decoded to judge the file the
    // first time; identical bytes are then known and read up to the crop.
    use super::super::verified::{fingerprint, passed};
    let high = [5, 3, 8, 7];
    let samples = |im: &VipsImage| super::super::raster::export(im).unwrap().as_ref().to_vec();
    let crop = |bytes: &[u8]| super::super::jpeg_region::decode(bytes, &head, &r, 1, Some(high));
    let first = samples(&crop(&source).unwrap().unwrap());
    assert!(passed(&fingerprint(&source)));
    assert_eq!(samples(&crop(&source).unwrap().unwrap()), first);
    // A short file is refused each time it is asked for, and never recorded.
    let short = &source[..source.len() - 7];
    for _ in 0..2 {
        assert_eq!(crop(short).err(), Some("truncated JPEG scan"));
    }
    assert!(!passed(&fingerprint(short)));
    let mut keep = r;
    keep.strip_metadata = false;
    assert!(
        super::super::jpeg_region::decode(&source, &head, &keep, 1, None)
            .unwrap()
            .is_none()
    );
}
