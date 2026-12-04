use super::*;

fn background_request(color: &str) -> Request {
    crate::request::parse(
        &format!("/unsafe/bg:{color}/plain/local:///fixture.png@png"),
        &crate::request::Config::unsafe_local(),
    )
    .unwrap()
}

#[test]
fn background_preserves_opaque_rgb_and_gray_samples_and_bands() {
    super::super::engine::initialize().unwrap();
    for (pixels, bands, space) in [
        (vec![9u8, 27, 81], 3, libvips::enums::Interpretation::Srgb),
        (vec![91u8], 1, libvips::enums::Interpretation::BW),
    ] {
        let image = VipsImage::new_from_memory_copy(
            &pixels,
            1,
            1,
            bands,
            libvips::enums::BandFormat::Uchar,
        )
        .unwrap()
        .copy_with_opts(VOption::new().set("interpretation", space as i32))
        .unwrap();
        for color in ["ffffff", "080b12"] {
            let r = background_request(color);
            let result = decorate(image.clone(), &r, 1.0, r.options.background).unwrap();
            assert_eq!(result.get_bands(), bands);
            assert_eq!(
                result.getpoint(0, 0).unwrap(),
                pixels.iter().map(|p| f64::from(*p)).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn colored_canvas_preserves_composited_content_and_background_samples() {
    super::super::engine::initialize().unwrap();
    for bands in [3, 4] {
        let pixels = (0..11 * 7 * bands).map(|i| (i * 97 + 3) as u8).collect();
        let source = VipsImage::new_from_owned_u8(pixels, 11, 7, bands).unwrap();
        for color in [[255; 4], [54, 24, 150, 255]] {
            for (x, y, w, h) in [(0, 0, 11, 7), (5, 9, 43, 27)] {
                let expected =
                    background(embed(source.clone(), x, y, w, h, None).unwrap(), color).unwrap();
                let actual = embed(source.clone(), x, y, w, h, Some(color)).unwrap();
                assert_eq!(actual.get_bands(), expected.get_bands());
                assert_eq!(actual.write_to_memory(), expected.write_to_memory());
            }
        }
    }
}

#[test]
fn background_still_flattens_real_transparency() {
    super::super::engine::initialize().unwrap();
    let image = VipsImage::new_from_memory_copy(
        &[100u8, 50, 10, 0],
        1,
        1,
        4,
        libvips::enums::BandFormat::Uchar,
    )
    .unwrap()
    .copy_with_opts(VOption::new().set(
        "interpretation",
        libvips::enums::Interpretation::Srgb as i32,
    ))
    .unwrap();
    let r = background_request("080b12");
    let result = decorate(image, &r, 1.0, r.options.background).unwrap();
    assert_eq!(result.get_bands(), 3);
    assert_eq!(result.getpoint(0, 0).unwrap(), [8.0, 11.0, 18.0]);
}

#[test]
fn identity_geometry_does_not_charge_nonexistent_convolution_work() {
    super::super::engine::initialize().unwrap();
    let image = VipsImage::black(4096, 4096).unwrap();
    let result = resize_scale(&image, 1.0, 1.0, false).unwrap();
    assert_eq!([result.get_width(), result.get_height()], [4096, 4096]);
    let cross_axis = VipsImage::black(1, 4001).unwrap();
    assert!(matches!(
        resize_scale(&cross_axis, 4001.0, 1.0 / 4001.0, false),
        Err("resize computation budget exceeded")
    ));
}

#[test]
fn alpha_resize_uses_the_input_precision_for_premultiplied_samples() {
    super::super::engine::initialize().unwrap();
    let data = [128u8, 64, 32, 128].repeat(64);
    let image = VipsImage::new_from_memory_copy(&data, 8, 8, 4, libvips::enums::BandFormat::Uchar)
        .unwrap()
        .copy_with_opts(VOption::new().set(
            "interpretation",
            libvips::enums::Interpretation::Srgb as i32,
        ))
        .unwrap();
    let resized = resize_scale(&image, 0.5, 0.5, false).unwrap();
    assert_eq!(resized.getpoint(0, 0).unwrap(), [127., 63., 31., 128.]);
}
