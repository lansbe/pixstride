use super::super::{engine, png_decode};
use super::*;
use crate::{request, Buffer};
use libvips::VipsImage;

fn request(options: &str) -> Request {
    request::parse(
        &format!("/unsafe/{options}/plain/local:///rgba.png@jpg"),
        &request::Config::unsafe_local(),
    )
    .unwrap()
}

fn pixels(width: usize, height: usize) -> Vec<u8> {
    // Distinct quadrant colours make axis/order errors visible after JPEG flattening.
    (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                [
                    (if x > width / 3 { 170 } else { 15 }) + (y % 48) as u8,
                    (if y > height / 2 { 95 } else { 13 }) + (x % 93) as u8,
                    ((x + 2 * y) % 251) as u8,
                    [0, 1, 30, 127, 190, 254, 255][(x / 7 + y / 11) % 7],
                ]
            })
        })
        .collect()
}

#[test]
fn owned_alpha_resize_matches_default_lanczos_including_rounded_identity() {
    let source = [89, 73];
    let data = pixels(89, 73);
    let input = Image::from_vec_u8(89, 73, data.clone(), PixelType::U8x4).unwrap();
    for target in [[42, 35], [89, 41], [15, 73], [1, 1], [89, 73]] {
        let mut plan = Plan {
            scale: [target[0] as f64 / 89.0, target[1] as f64 / 73.0],
            target,
            dpr: 1.0,
        };
        if target == source {
            plan.scale = [0.999, 1.0];
        }
        let mut baseline = Image::new(target[0] as u32, target[1] as u32, PixelType::U8x4);
        Resizer::new()
            .resize(&input, &mut baseline, &ResizeOptions::new())
            .unwrap();
        let (dimensions, actual) = resize(data.clone(), source, &mut plan).unwrap();
        assert_eq!(dimensions, target);
        let baseline = baseline.into_vec();
        if block_factors(source, target) == [1; 2] {
            assert_eq!(actual, baseline, "{target:?}");
            continue;
        }
        // Block averaging before Lanczos stays close to direct Lanczos once
        // both are flattened; hidden colour may differ.
        let error: f64 = actual
            .chunks_exact(4)
            .zip(baseline.chunks_exact(4))
            .flat_map(|(a, b)| {
                (0..3).map(move |c| {
                    (f64::from(a[c]) * f64::from(a[3]) - f64::from(b[c]) * f64::from(b[3])).abs()
                        / 255.0
                })
            })
            .sum();
        assert!(error / (actual.len() as f64 * 0.75) < 6.0, "{target:?}");
    }
}

#[test]
fn orientation_preserves_final_geometry_and_jpeg_pixel_agreement() {
    let (width, height) = (161, 109);
    let mut buffer = Buffer::new(width * height * 4).unwrap();
    buffer
        .as_mut_slice()
        .copy_from_slice(&pixels(width, height));
    let encoded = crate::png_encode::encode(&crate::Image {
        width,
        height,
        pixels: buffer,
    })
    .unwrap();
    engine::initialize().unwrap();
    for (ops, expected) in [
        ("rs:fit:64:64/rot:90", [43, 64]),
        ("rs:fit:64:64/rot:270/fl:0:1", [43, 64]),
        ("rs:force:47:26/fl:1:0", [47, 26]),
        ("rs:force:23:17/dpr:2/rot:180/fl:1:1", [46, 34]),
        (
            "rs:force:49:52:1/bl:2/sh:2/rot:90/fl:1:0/pd:9:10:11:12/bg:d9ed92/q:87",
            [71, 72],
        ),
    ] {
        let r = request(ops);
        let Some((_, Some(_))) = png_decode::try_load(encoded.as_slice(), &r).unwrap() else {
            panic!("oriented fast path was bypassed for {ops}");
        };
        let actual = engine::process(encoded.as_slice().to_vec(), &r, &[]).unwrap();
        let mut baseline = request(ops);
        // Same encoder and geometry, with byte PNG decoding and the original libvips
        // resize: the FIR path specifically requires an explicit output format.
        baseline.format = None;
        baseline.extra.force_formats = vec![OutputFormat::Jpeg];
        let original = engine::process(encoded.as_slice().to_vec(), &baseline, &[]).unwrap();
        assert_eq!(actual.dimensions, expected, "{ops}");
        assert_eq!(original.dimensions, expected, "{ops}");
        let decode = |body: &[u8]| {
            VipsImage::new_from_buffer(body, "")
                .unwrap()
                .write_to_memory()
        };
        let actual = decode(&actual.body);
        let reference = decode(&original.body);
        assert_eq!(actual.len(), 3 * expected[0] * expected[1]);
        assert_eq!(actual.len(), reference.len());
        let (mut absolute, mut squared) = (0u64, 0u64);
        for (&a, b) in actual.iter().zip(reference) {
            let d = u64::from(a.abs_diff(b));
            absolute += d;
            squared += d * d;
        }
        // V3 JPEG RGB budgets. Alpha is opaque by JPEG construction.
        let n = actual.len() as u64;
        assert!(
            absolute <= 6 * n && squared <= 144 * n,
            "{ops}: {absolute}, {squared}, {n}"
        );
    }
}
