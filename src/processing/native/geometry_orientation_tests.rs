use super::{super::engine, super::scale::Plan, apply};
use crate::request::{self, Request};
use libvips::{
    enums::{Angle, BandFormat, Direction, Interpretation, Kernel},
    voption::{Setter, VOption},
    VipsImage,
};

fn request(options: &str) -> Request {
    request::parse(
        &format!("/unsafe/{options}/plain/local:///fixture.png@png"),
        &request::Config::unsafe_local(),
    )
    .unwrap()
}

fn source() -> VipsImage {
    engine::initialize().unwrap();
    let pixels: Vec<_> = (0..37)
        .flat_map(|y| {
            (0..67).flat_map(move |x| {
                [
                    ((19 * x + 11 * y) % 251) as u8,
                    ((x * y + 3 * y) % 223) as u8,
                    ((x / 3 + y / 7) % 2 * 255) as u8,
                ]
            })
        })
        .collect();
    VipsImage::new_from_memory_copy(&pixels, 67, 37, 3, BandFormat::Uchar)
        .unwrap()
        .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
        .unwrap()
}

fn reference_resize(image: &VipsImage, x: f64, y: f64) -> VipsImage {
    image
        .resize_with_opts(
            x,
            VOption::new()
                .set("vscale", y)
                .set("kernel", Kernel::Lanczos3 as i32),
        )
        .unwrap()
}

fn same(actual: &VipsImage, expected: &VipsImage) {
    assert_eq!(
        [actual.get_width(), actual.get_height()],
        [expected.get_width(), expected.get_height()]
    );
    let a = actual.write_to_memory();
    let b = expected.write_to_memory();
    assert_eq!(a.len(), b.len());
    assert!(
        a == b,
        "first differing channel at {:?}",
        a.iter().zip(b).position(|(x, y)| *x != y)
    );
}

#[test]
fn asymmetric_downscales_sample_source_rows_before_turns_and_flips() {
    let input = source();
    for (options, angle, flip) in [
        (
            "rs:force:13:19/rot:90/fl:1:0",
            Angle::D90,
            Direction::Horizontal,
        ),
        (
            "rs:force:13:19/rot:270/fl:0:1",
            Angle::D270,
            Direction::Vertical,
        ),
        (
            "rs:force:19:13/rot:180/fl:1:0",
            Angle::D180,
            Direction::Horizontal,
        ),
        ("rs:force:19:13/fl:0:1", Angle::D0, Direction::Vertical),
    ] {
        let scaled = reference_resize(&input, 19.0 / 67.0, 13.0 / 37.);
        let expected = scaled.rot(angle).unwrap().flip(flip).unwrap();
        let (actual, _) = apply(input.clone(), &request(options), false, None).unwrap();
        same(&actual, &expected);
    }
}

#[test]
fn final_axis_plan_honors_dpr_and_result_dimension_limit() {
    let input = source();
    let mut r = request("rs:force:13:19/dpr:2/rot:90");
    r.extra.max_result_dimension = 19;
    let (actual, plan) = apply(input.clone(), &r, false, None).unwrap();
    assert_eq!((plan.target, plan.dpr), ([13, 19], 1.0));
    let expected = reference_resize(&input, 19.0 / 67.0, 13.0 / 37.0)
        .rot(Angle::D90)
        .unwrap();
    same(&actual, &expected);
}

#[test]
fn fill_result_gravity_is_applied_after_rotation_and_final_axis_flip() {
    let input = source();
    let r = request("rs:fill:10:11/rot:90/fl:1:0/g:so");
    let (actual, _) = apply(input.clone(), &r, false, None).unwrap();
    let turned = reference_resize(&input, 10.0 / 37.0, 10.0 / 37.)
        .rot(Angle::D90)
        .unwrap()
        .flip(Direction::Horizontal)
        .unwrap();
    let expected = turned
        .extract_area(0, turned.get_height() - 11, 10, 11)
        .unwrap();
    same(&actual, &expected);
}

#[test]
fn source_crop_rounds_relative_half_pixels_up_and_truncates_absolute_lengths() {
    let input = source().extract_area(0, 0, 66, 37).unwrap();
    for (lengths, w, h) in [("0.25:0.5", 17, 19), ("16.9:18.9", 16, 18)] {
        let area = input.extract_area(0, 37 - h, w, h).unwrap();
        let (actual, _) = apply(
            input.clone(),
            &request(&format!("c:{lengths}:sowe/rs:force:11:9")),
            false,
            None,
        )
        .unwrap();
        same(
            &actual,
            &reference_resize(&area, 11.0 / f64::from(w), 9.0 / f64::from(h)),
        );
    }
}

#[test]
fn mixed_scales_sample_stored_rows_while_explicit_crops_and_decoder_plans_keep_their_axes() {
    let input = source();
    let turned = input.rot(Angle::D90).unwrap();
    let cropped = turned.extract_area(14, 36, 23, 31).unwrap();
    let expected = reference_resize(&cropped, 11.0 / 23.0, 17.0 / 31.);
    let (actual, _) = apply(
        input.clone(),
        &request("c:23:31:soea/rs:force:11:17/rot:90"),
        false,
        None,
    )
    .unwrap();
    same(&actual, &expected);

    let (actual, _) = apply(
        input.clone(),
        &request("rs:force:40:17:1/rot:90"),
        false,
        None,
    )
    .unwrap();
    same(
        &actual,
        &reference_resize(&input, 17.0 / 67.0, 40.0 / 37.0)
            .rot(Angle::D90)
            .unwrap(),
    );

    let plan = Plan {
        scale: [11.0 / 37.0, 17.0 / 67.],
        target: [11, 17],
        dpr: 0.75,
    };
    let (actual, returned) =
        apply(input, &request("rs:force:11:17/rot:90"), false, Some(plan)).unwrap();
    assert_eq!(returned.dpr, 0.75);
    same(&actual, &reference_resize(&turned, 11.0 / 37.0, 17.0 / 67.));
}

#[test]
fn full_resolution_exif_orientation_precedes_resampling_and_explicit_flip() {
    let mut input = source();
    input.set_int("orientation", 6).unwrap();
    let jpeg = input.write_to_buffer(".jpg").unwrap();
    let decoded = VipsImage::new_from_buffer(&jpeg, "").unwrap();
    assert_eq!(decoded.get_int("orientation").unwrap(), 6);
    let normalized = decoded.rot(Angle::D90).unwrap();
    let expected = reference_resize(&normalized, 23.0 / 37.0, 39.0 / 67.0)
        .flip(Direction::Horizontal)
        .unwrap();
    let out = engine::process(jpeg, &request("rs:force:23:39/fl:1:0"), &[]).unwrap();
    let actual = VipsImage::new_from_buffer(&out.body, "").unwrap();
    same(&actual, &expected);
}

#[test]
fn quarter_turn_preserves_resize_admission_in_both_scratch_orders() {
    engine::initialize().unwrap();
    let image = VipsImage::black(6000, 4000).unwrap();
    // Source-order scratch would be 20 MP; the final-order resize needs just 6 MP.
    let (actual, _) = apply(
        image.clone(),
        &request("rs:force:1000:5000/rot:90"),
        false,
        None,
    )
    .unwrap();
    assert_eq!([actual.get_width(), actual.get_height()], [1000, 5000]);
    // The final-order scratch would be 18 MP even though source order needs only 4 MP.
    let error = apply(image, &request("rs:force:3000:1000/rot:90"), false, None).err();
    assert_eq!(error, Some("resize computation budget exceeded"));
}

#[test]
fn stored_crop_matches_displayed_crop_for_quarter_turns_and_both_flips() {
    use crate::ops::Rotation::*;
    let image = source();
    for (rotation, angle) in [
        (R0, Angle::D0),
        (R90, Angle::D90),
        (R180, Angle::D180),
        (R270, Angle::D270),
    ] {
        for horizontal in [false, true] {
            for vertical in [false, true] {
                let mut r = request("c:0.37:0.61:soea");
                r.options.rotation = rotation;
                r.options.flip_horizontal = horizontal;
                r.options.flip_vertical = vertical;
                r.extra.crop_offsets = [0.13, -2.0];
                let orient = |input: &VipsImage| {
                    let mut v = input.rot(angle).unwrap();
                    if horizontal {
                        v = v.flip(Direction::Horizontal).unwrap();
                    }
                    if vertical {
                        v = v.flip(Direction::Vertical).unwrap();
                    }
                    v
                };
                let displayed = orient(&image);
                let axes = [displayed.get_width(), displayed.get_height()];
                let selected = super::selected_crop(axes, &r).unwrap();
                let gravity = r.options.crop.unwrap().gravity;
                let [x, y] =
                    super::crop_origin(axes, selected, gravity, r.extra.crop_offsets).unwrap();
                let expected = displayed.crop(x, y, selected[0], selected[1]).unwrap();
                let ([left, top, w, h], out) =
                    super::stored_crop([image.get_width(), image.get_height()], &r, gravity)
                        .unwrap();
                assert_eq!(out, selected);
                same(&orient(&image.crop(left, top, w, h).unwrap()), &expected);
            }
        }
    }
}
