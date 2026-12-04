//! Compare the native HTTP image pipeline to an independently placed filtered raster.
use super::engine::{initialize, process};
use crate::{
    request::{self, Request},
    Buffer, Image,
};

use libvips::VipsImage;

fn source(transparent: bool) -> Vec<u8> {
    let mut pixels = Buffer::new(12 * 6 * 4).unwrap();
    for (i, pixel) in pixels.as_mut_slice().chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 12, i / 12);
        pixel.copy_from_slice(&[
            if x < 5 { 224 } else { 32 },
            (y * 28) as u8,
            (x * 19) as u8,
            if transparent && y < 2 && x < 5 {
                85
            } else {
                255
            },
        ]);
    }
    crate::png_encode::encode(&Image {
        width: 12,
        height: 6,
        pixels,
    })
    .unwrap()
    .as_slice()
    .to_vec()
}

fn request(ops: &str) -> Request {
    request::parse(
        &format!("/unsafe/{ops}/plain/local:///image.png@png"),
        &request::Config::unsafe_local(),
    )
    .unwrap()
}

fn render(input: &[u8], options: &str) -> (Vec<u8>, [usize; 2]) {
    initialize().unwrap();
    let result = process(input.to_vec(), &request(options), &[]).unwrap();
    let image = VipsImage::new_from_buffer(&result.body, "").unwrap();
    let image = if image.hasalpha() {
        image
    } else {
        image.addalpha().unwrap()
    };
    assert_eq!(image.get_bands(), 4);
    (image.write_to_memory(), result.dimensions)
}

fn assert_canvas(
    input: &[u8],
    content_ops: &str,
    canvas_ops: &str,
    size: [usize; 2],
    content_size: [usize; 2],
    left: usize,
    top: usize,
) {
    let (content, actual_content_size) = render(input, content_ops);
    assert_eq!(actual_content_size, content_size, "{content_ops}");
    let (actual, actual_size) = render(input, canvas_ops);
    assert_eq!(actual_size, size, "{canvas_ops}");
    let mut expected = vec![0; 4 * size[0] * size[1]];
    let stride = 4 * content_size[0];
    for (y, row) in content.chunks_exact(stride).enumerate() {
        let start = 4 * ((y + top) * size[0] + left);
        expected[start..start + stride].copy_from_slice(row);
    }
    assert_eq!(actual, expected, "{canvas_ops}");
}

#[test]
fn filters_run_once_on_content_before_fixed_and_aspect_extension() {
    for transparent in [false, true] {
        let input = source(transparent);
        for filter in ["", "/bl:1.5", "/sh:1.5", "/pix:4", "/bl:1/sh:2"] {
            let content = format!("rs:fit:12:12{filter}");
            // Center uses round-to-even((canvas - content + 1) / 2).
            for (extension, top) in [("ex:1:no", 0), ("exar:1:so", 6), ("ex:1:ce/exar:1:so", 4)] {
                assert_canvas(
                    &input,
                    &content,
                    &format!("{content}/{extension}"),
                    [12, 12],
                    [12, 6],
                    0,
                    top,
                );
            }
        }
    }
}

#[test]
fn maximum_dimension_scales_content_canvas_and_padding_before_filtering() {
    let input = source(true);
    // With two pixels of padding per side the nominal extent is 16x16.
    // The limit halves DPR; content becomes 6x3, the canvas 6x6, padding 1.
    assert_canvas(
        &input,
        "rs:fit:6:6/bl:1/sh:2",
        "rs:fit:12:12/ex:1:no/pd:2/mrd:8/bl:1/sh:2",
        [8, 8],
        [6, 3],
        1,
        1,
    );
    let mut limited = request("rs:fit:12:12/ex:1/bl:1");
    limited.extra.max_source_pixels = 71;
    assert!(process(input.clone(), &limited, &[]).is_err());
    let too_large = request("rs:fit:9000:9000/ex:1/bl:1");
    assert_eq!(
        process(input, &too_large, &[]).err(),
        Some("native image exceeds pixel limit")
    );
}
