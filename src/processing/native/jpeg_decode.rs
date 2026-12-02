//! Native access policy and JPEG plans reduce work without changing geometry.
use super::scale::Plan;
use crate::{ops::Rotation, request::Request, Error};
use libvips::{
    enums::{Access, BandFormat, FailOn, Interpretation},
    voption::{Setter, VOption},
    VipsImage,
};

pub(super) fn first_page_access(format: crate::request::OutputFormat, r: &Request) -> Access {
    // libnsgif scans the container in the header and decodes the complete
    // selected frame before emitting its first row, even for a vertical crop.
    if format == crate::request::OutputFormat::Gif
        && sequential(r)
        && !r.extra.encoding.png_interlaced
    {
        Access::Sequential
    } else {
        Access::Random
    }
}

pub(super) fn source_access(
    format: Option<crate::request::OutputFormat>,
    head: &VipsImage,
    r: &Request,
) -> Access {
    if format == Some(crate::request::OutputFormat::Tiff)
        && r.options.crop.is_none()
        && sequential(r)
        && Plan::new(head.get_width(), head.get_height(), r, false)
            .is_ok_and(|p| reads_all_rows(&p, head.get_height()))
        && (!r.auto_rotate || head.get_int("orientation").unwrap_or(1) == 1)
    {
        Access::Sequential
    } else {
        Access::Random
    }
}

fn plan(width: i32, height: i32, r: &Request) -> Result<Option<Plan>, Error> {
    if r.options.crop.is_some()
        || r.effects.trim.is_some()
        || r.extra.encoding.linear
        || r.extra.enforce_thumbnail
    {
        return Ok(None);
    }
    Plan::new(width, height, r, false).map(Some)
}

pub(super) fn jpeg_shrink(largest_scale: f64) -> i32 {
    [8, 4, 2]
        .into_iter()
        .find(|n| largest_scale <= 1.0 / f64::from(*n))
        .unwrap_or(1)
}

fn adjust(mut p: Plan, original: [i32; 2], decoded: [i32; 2]) -> Plan {
    for axis in 0..2 {
        p.scale[axis] *= f64::from(original[axis]) / f64::from(decoded[axis]);
    }
    p
}

fn sequential(r: &Request) -> bool {
    r.extra.max_bytes == 0
        && !r.extra.encoding.png_quantize
        && !r.extra.smart
        && !r.extra.crop_smart
        && r.options.rotation == Rotation::R0
        && !r.options.flip_vertical
        && r.options.padding == Default::default()
        && r.options.background.is_none()
        && r.options.watermark.is_none()
        && r.watermark.is_none()
        && !r.extra.extend
        && !r.extra.extend_aspect
        && !r.extra.fill_down
        && !r.extra.enforce_thumbnail
        && r.effects.trim.is_none()
        && r.effects.pixelate <= 1
}

fn reads_all_rows(plan: &Plan, height: i32) -> bool {
    // Final fill/auto/min/zoom geometry can discard the decoder's last rows.
    // Only horizontal cropping is safe for a single-pass source; random access
    // forces complete decoding before any implicit vertical crop is evaluated.
    plan.target[1] == 0 || f64::from(height) * plan.scale[1] <= f64::from(plan.target[1])
}

pub(super) fn plain_pixels(head: &VipsImage) -> bool {
    head.get_format().ok() == Some(BandFormat::Uchar) && plain_color(head)
}

fn plain_color(head: &VipsImage) -> bool {
    matches!(head.get_bands(), 1 | 3)
        && matches!(
            head.get_interpretation().ok(),
            Some(Interpretation::Srgb | Interpretation::BW)
        )
}

/// Read every JPEG scanline in order, keeping only pixels within a static crop.
/// In particular, a crop at the top still reports errors in the decoder tail.
pub(super) fn stream_crop(
    data: &std::sync::Arc<Vec<u8>>,
    head: &VipsImage,
    r: &Request,
    selected: [i32; 2],
) -> Result<Option<VipsImage>, Error> {
    let Some(crop) = r.options.crop else {
        return Ok(None);
    };
    if r.extra.crop_smart
        || !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || !plain_pixels(head)
        || head.get_typeof("icc-profile-data").unwrap_or(0) != 0
    {
        return Ok(None);
    }
    let source = [head.get_width(), head.get_height()];
    let bands = head.get_bands();
    let source_bytes = i64::from(source[0]) * i64::from(source[1]) * i64::from(bands);
    let selected_bytes = i64::from(selected[0]) * i64::from(selected[1]) * i64::from(bands);
    // For a small source or near-full crop the ordinary materialization already
    // costs little, and avoids the extra scanline-region calls.
    if source_bytes < 1024 * 1024
        || selected_bytes > source_bytes / 2
        || selected_bytes > crate::MAX_FILE as i64
    {
        return Ok(None);
    }
    let [left, top] =
        super::geometry::crop_origin(source, selected, crop.gravity, r.extra.crop_offsets)?;
    let bottom = top + selected[1];
    let image = load(data, 1, Access::Sequential)?;
    let region = libvips::VipsRegion::new(&image).map_err(|_| "native JPEG crop region failed")?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(selected_bytes as usize)
        .map_err(|_| "native JPEG crop allocation failed")?;
    // Bound the decoder strip independently of the selected crop. Request one
    // column outside its vertical span. JPEG still decodes the full scanlines.
    let strip = (1024 * 1024 / (source[0] * bands)).clamp(1, 64);
    let mut y = 0;
    while y < source[1] {
        let keep = (top..bottom).contains(&y);
        let end = if y < top {
            top
        } else if keep {
            bottom
        } else {
            source[1]
        };
        let rows = strip.min(end - y);
        let width = if keep { selected[0] } else { 1 };
        let bytes = region
            .fetch(left, y, width, rows)
            .map_err(|_| "native JPEG crop decode failed")?;
        if keep {
            pixels.extend_from_slice(&bytes);
        }
        y += rows;
    }
    drop(region);
    drop(image);
    libvips::Vips::thread_shutdown();
    VipsImage::new_from_owned_u8(pixels, selected[0], selected[1], bands)
        .and_then(|image| {
            image.copy_with_opts(
                VOption::new().set("interpretation", head.get_interpretation()? as i32),
            )
        })
        .map(Some)
        .map_err(|_| "native JPEG crop import failed")
}

pub(super) fn crop_input(
    data: &std::sync::Arc<Vec<u8>>,
    head: &VipsImage,
    r: &Request,
) -> Result<Option<VipsImage>, Error> {
    if r.options.crop.is_none() || !super::shared::fits_memory(head) || !plain_color(head) {
        return Ok(None);
    }
    let image = super::shared::load(
        data,
        VOption::new()
            .set("access", Access::Sequential as i32)
            .set("fail_on", FailOn::Error as i32),
    )?;
    // Read every source row before cropping, preserving complete-stream
    // validation without a random-access decoder cache over the same raster.
    super::shared::materialize(image).map(Some)
}

pub(super) fn load(
    data: &std::sync::Arc<Vec<u8>>,
    shrink: i32,
    access: Access,
) -> Result<VipsImage, Error> {
    let image = super::shared::load(
        data,
        VOption::new()
            .set("shrink", shrink)
            .set("access", access as i32)
            .set("fail_on", FailOn::Error as i32),
    )
    .map_err(|_| "native JPEG reduced decode failed")?;
    super::engine::checked(image.get_width(), image.get_height())?;
    Ok(image)
}

fn axes<T>([x, y]: [T; 2], swap: bool) -> [T; 2] {
    if swap {
        [y, x]
    } else {
        [x, y]
    }
}

fn oriented_load(
    data: &std::sync::Arc<Vec<u8>>,
    head: &VipsImage,
    p: Plan,
    source: [i32; 2],
    swap: bool,
) -> Result<Option<(VipsImage, Plan)>, Error> {
    // Prepare normally applies the embedded profile before resampling.
    if head.get_typeof("icc-profile-data").unwrap_or(0) != 0 {
        return Ok(None);
    }
    // Match the decoder factor to both rounded output edges. In particular,
    // a fractional fit on the short edge must not select too few samples.
    let largest = (0..2)
        .map(|i| (f64::from(source[i]) * p.scale[i]).round().max(1.0) / f64::from(source[i]))
        .fold(0.0, f64::max);
    let shrink = jpeg_shrink(largest);
    if shrink == 1 {
        return Ok(None);
    }
    let target = super::geometry::scaled_dimensions(source, p.scale)?;
    if !super::geometry::resize_work_fits(source, target) {
        return Ok(None);
    }
    let image = load(data, shrink, Access::Sequential)?;
    if !super::shared::fits_memory(&image) {
        return Ok(None);
    }
    // Consume every scanline before an oriented result crop can discard it.
    let image = super::shared::materialize(image)?;
    let decoded = axes([image.get_width(), image.get_height()], swap);
    let mut p = adjust(p, source, decoded);
    // Shrink-on-load rounds each stored axis separately. Avoid a second
    // convolution on any axis that already contains exactly the output span.
    for i in 0..2 {
        if target[i] == decoded[i] {
            p.scale[i] = 1.0;
        }
    }
    let [sx, sy] = axes(p.scale, swap);
    let image = super::geometry::resize_scale(&image, sx, sy, false)?;
    // Prepare still consumes the EXIF tag once. Geometry then applies the
    // explicit turn/flips and crops in the original final-axis plan.
    p.scale = [1.0; 2];
    Ok(Some((image, p)))
}

pub(super) fn source_orientation(head: &VipsImage) -> Option<i32> {
    match head.get_int("orientation") {
        Ok(value) => (1..=8).contains(&value).then_some(value),
        Err(_) if head.get_typeof("exif-ifd0-Orientation").unwrap_or(0) != 0 => None,
        Err(_) => Some(1),
    }
}

pub(super) fn try_load(
    data: &std::sync::Arc<Vec<u8>>,
    head: &VipsImage,
    r: &Request,
) -> Result<Option<(VipsImage, Plan)>, Error> {
    if !plain_pixels(head) {
        return Ok(None);
    }
    let exif = if r.auto_rotate {
        let Some(value) = source_orientation(head) else {
            return Ok(None);
        };
        value
    } else {
        1
    };
    let explicit =
        r.options.rotation != Rotation::R0 || r.options.flip_horizontal || r.options.flip_vertical;
    let oriented = exif != 1 || explicit;
    let quarter_turn = matches!(r.options.rotation, Rotation::R90 | Rotation::R270);
    let swap = (exif >= 5) != quarter_turn;
    let source = axes([head.get_width(), head.get_height()], swap);
    let Some(p) = plan(source[0], source[1], r)? else {
        return Ok(None);
    };
    if oriented {
        return oriented_load(data, head, p, source, swap);
    }
    let shrink = jpeg_shrink(p.scale[0].max(p.scale[1]));
    let access = if sequential(r) && reads_all_rows(&p, head.get_height()) {
        Access::Sequential
    } else {
        Access::Random
    };
    if shrink == 1 && access == Access::Random {
        return Ok(None);
    }
    let image = load(data, shrink, access)?;
    let p = adjust(
        p,
        [head.get_width(), head.get_height()],
        [image.get_width(), image.get_height()],
    );
    Ok(Some((image, p)))
}

#[cfg(test)]
#[path = "jpeg_orientation_tests.rs"]
mod orientation_tests;

#[cfg(test)]
mod tests {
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
        assert!(
            super::super::engine::process(source[..source.len() / 2].to_vec(), &r, &[]).is_err()
        );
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
}
