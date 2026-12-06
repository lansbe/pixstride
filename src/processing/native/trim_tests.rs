use super::*;
use crate::request::{self, Config};

/// A 44x30 picture: a 30x20 body of changing values and opacity, set 5 pixels
/// from the left and 3 from the top, inside a border of one colour or of
/// full transparency over hidden colour values.
fn framed(bands: usize) -> Vec<u8> {
    let (width, height) = (44, 30);
    let mut pixels = Vec::with_capacity(width * height * bands);
    for y in 0..height {
        for x in 0..width {
            let inside = (5..35).contains(&x) && (3..23).contains(&y);
            let value = (40 + x * 3 + y * 5) as u8;
            let alpha = if (x + y) % 2 == 0 { 255 } else { 180 };
            let pixel: [u8; 4] = match (bands, inside) {
                (2, true) => [value, alpha, 0, 0],
                (2, false) => [90, 0, 0, 0],
                (3, true) => [value, 255 - value, 17, 0],
                (3, false) => [200, 0, 0, 0],
                (_, true) => [value, 255 - value, 17, alpha],
                (_, false) => [10, 20, 30, 0],
            };
            pixels.extend_from_slice(&pixel[..bands]);
        }
    }
    crate::png_encode::encode_pixels(width, height, pixels, bands)
        .unwrap()
        .as_slice()
        .to_vec()
}

fn dimensions(data: &[u8], options: &str, format: &str) -> [usize; 2] {
    let r = request::parse(
        &format!("/unsafe/{options}/plain/local:///fixture.png@{format}"),
        &Config::unsafe_local(),
    )
    .unwrap();
    process(data.to_vec(), &r, &[]).unwrap().dimensions
}

#[test]
fn transparent_borders_are_trimmed_and_the_picture_keeps_its_alpha() {
    for bands in [2, 4] {
        let data = framed(bands);
        // Transparent pixels are judged over magenta, whatever they hide.
        assert_eq!(dimensions(&data, "t:10", "png"), [30, 20], "{bands}");
        assert_eq!(dimensions(&data, "trim:10:ff00ff", "png"), [30, 20]);
        assert_eq!(dimensions(&data, "trim:10:0a141e", "png"), [44, 30]);
        // Equal margins keep the smaller border on both sides of each axis.
        assert_eq!(dimensions(&data, "trim:10::1:1", "png"), [34, 24]);
        assert_eq!(dimensions(&data, "t:10/rs:force:15:10:1", "bmp"), [15, 10]);
        let r = request::parse(
            "/unsafe/t:10/plain/local:///fixture.png@png",
            &Config::unsafe_local(),
        )
        .unwrap();
        let output = process(data, &r, &[]).unwrap();
        let decoded = VipsImage::new_from_buffer(&output.body, "").unwrap();
        assert_eq!([decoded.get_width(), decoded.get_height()], [30, 20]);
        assert!(decoded.hasalpha(), "{bands}");
    }
}

#[test]
fn opaque_borders_are_trimmed_by_the_corner_or_by_a_given_colour() {
    let data = framed(3);
    assert_eq!(dimensions(&data, "t:10", "png"), [30, 20]);
    assert_eq!(dimensions(&data, "trim:10:c80000", "png"), [30, 20]);
    assert_eq!(dimensions(&data, "trim:10:00ff00", "png"), [44, 30]);
    assert_eq!(dimensions(&data, "trim:10:c80000:1:0", "bmp"), [34, 20]);
}
