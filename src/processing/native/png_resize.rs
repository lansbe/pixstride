//! Bounded premultiplied Lanczos3 for ordinary RGBA8 PNG-to-JPEG resizing.
use super::scale::Plan;
use crate::{
    ops,
    request::{OutputFormat, Request},
    Error,
};
use fast_image_resize::{images::Image, MulDiv, PixelType, ResizeOptions, Resizer};

fn dimensions(source: [i32; 2], plan: &Plan) -> Result<Option<[i32; 2]>, Error> {
    if source.iter().any(|n| !(1..=100_000).contains(n)) {
        return Err("invalid alpha resize dimensions");
    }
    let target = std::array::from_fn(|axis| {
        (f64::from(source[axis]) * plan.scale[axis])
            .round_ties_even()
            .max(1.0) as i32
    });
    if target.iter().any(|n| !(1..=100_000).contains(n)) {
        return Err("invalid alpha resize target");
    }
    let [w, h] = source.map(|n| n as u64);
    let [tw, th] = target.map(|n| n as u64);
    let intermediate = (h * tw).max(w * th);
    // Keep the existing conservative source, destination and scratch admission
    // budget even though premultiplication now reuses the source allocation.
    if intermediate > 16_000_000
        || w * h + 2 * intermediate + tw * th > 100_000_000
        || (2 * w * h + intermediate + tw * th) * 4 + 128 * (w + h + tw + th) + 4096
            > crate::MAX_FILE as u64
    {
        return Ok(None);
    }
    Ok(Some(target))
}

pub(super) fn plan(source: [i32; 2], bands: i32, r: &Request) -> Result<Option<Plan>, Error> {
    let o = &r.options;
    if bands != 4
        || r.format != Some(OutputFormat::Jpeg)
        || r.extra.preserve_hdr
        || r.extra.encoding.linear
        || r.extra.enforce_thumbnail
        || !matches!(o.mode, ops::ResizeMode::Fit | ops::ResizeMode::Force)
        || o.crop.is_some()
        || r.effects.trim.is_some()
    {
        return Ok(None);
    }
    let quarter_turn = matches!(o.rotation, ops::Rotation::R90 | ops::Rotation::R270);
    let [w, h] = if quarter_turn {
        [source[1], source[0]]
    } else {
        source
    };
    let mut plan = Plan::new(w, h, r, false)?;
    if quarter_turn {
        // Resize in source row order. Geometry then rotates the smaller raster
        // and uses the original final-oriented crop target and DPR.
        plan.scale.swap(0, 1);
    }
    if plan.scale.iter().any(|s| *s > 1.0)
        || plan.scale == [1.0; 2]
        || dimensions(source, &plan)?.is_none()
    {
        return Ok(None);
    }
    Ok(Some(plan))
}

/// Whole-pixel averaging that leaves Lanczos at least a twofold reduction,
/// the split libvips uses for large shrinks. Below an eightfold drop in pixel
/// count the extra pass costs more than the smaller Lanczos saves.
fn block_factors(source: [i32; 2], target: [i32; 2]) -> [usize; 2] {
    let factors: [usize; 2] =
        std::array::from_fn(|axis| ((source[axis] / target[axis]) as usize / 2).clamp(1, 128));
    if factors[0] * factors[1] < 8 {
        return [1; 2];
    }
    factors
}

/// Premultiply straight RGBA8 and average `factors` blocks. The result is
/// premultiplied; a partial block at the right or bottom edge averages the
/// pixels it has.
fn average_blocks(
    pixels: Vec<u8>,
    source: [i32; 2],
    factors: [usize; 2],
) -> Result<(Vec<u8>, [i32; 2]), Error> {
    let [w, h] = source.map(|n| n as usize);
    let [fx, fy] = factors;
    let [rw, rh] = [w.div_ceil(fx), h.div_ceil(fy)];
    let mut output = Vec::new();
    let mut sums = Vec::new();
    if output.try_reserve_exact(rw * rh * 4).is_err() || sums.try_reserve_exact(w * 4).is_err() {
        return Err("alpha resize allocation failed");
    }
    let mut input = Image::from_vec_u8(source[0] as u32, source[1] as u32, pixels, PixelType::U8x4)
        .map_err(|_| "invalid alpha resize input")?;
    MulDiv::new()
        .multiply_alpha_inplace(&mut input)
        .map_err(|_| "alpha premultiplication failed")?;
    let pixels = input.into_vec();
    // At most 128 rows of bytes fit a 16-bit sum.
    sums.resize(w * 4, 0u16);
    for rows in pixels.chunks(w * 4 * fy) {
        sums.fill(0);
        for row in rows.chunks_exact(w * 4) {
            for (sum, value) in sums.iter_mut().zip(row) {
                *sum = sum.wrapping_add(u16::from(*value));
            }
        }
        let count = (rows.len() / (w * 4)) as u32;
        for block in sums.chunks(fx * 4) {
            let divisor = count * (block.len() / 4) as u32;
            let mut total = [divisor / 2; 4];
            for pixel in block.chunks_exact(4) {
                for (t, v) in total.iter_mut().zip(pixel) {
                    *t = t.wrapping_add(u32::from(*v));
                }
            }
            output.extend(total.map(|t| (t / divisor) as u8));
        }
    }
    Ok((output, [rw as i32, rh as i32]))
}

pub(super) fn resize(
    pixels: Vec<u8>,
    source: [i32; 2],
    plan: &mut Plan,
) -> Result<([i32; 2], Vec<u8>), Error> {
    let target = dimensions(source, plan)?.ok_or("alpha resize scratch limit exceeded")?;
    if pixels.len() != source[0] as usize * source[1] as usize * 4 {
        return Err("invalid alpha resize raster");
    }
    if target == source {
        plan.scale = [1.0; 2];
        return Ok((target, pixels));
    }
    let factors = block_factors(source, target);
    let (pixels, reduced, premultiplied) = if factors == [1; 2] {
        (pixels, source, false)
    } else {
        let (pixels, reduced) = average_blocks(pixels, source, factors)?;
        (pixels, reduced, true)
    };
    let mut input = Image::from_vec_u8(
        reduced[0] as u32,
        reduced[1] as u32,
        pixels,
        PixelType::U8x4,
    )
    .map_err(|_| "invalid alpha resize input")?;
    let len = target[0] as usize * target[1] as usize * 4;
    let mut output = Vec::new();
    output
        .try_reserve_exact(len)
        .map_err(|_| "alpha resize allocation failed")?;
    output.resize(len, 0);
    let mut output =
        Image::from_vec_u8(target[0] as u32, target[1] as u32, output, PixelType::U8x4)
            .map_err(|_| "invalid alpha resize output")?;
    let alpha = MulDiv::new();
    if !premultiplied {
        alpha
            .multiply_alpha_inplace(&mut input)
            .map_err(|_| "alpha premultiplication failed")?;
    }
    // A last, partial block still fills one reduced pixel: resample only the
    // extent the source really covers.
    let mut options = ResizeOptions::new().use_alpha(false);
    if premultiplied {
        options = options.crop(
            0.0,
            0.0,
            f64::from(source[0]) / factors[0] as f64,
            f64::from(source[1]) / factors[1] as f64,
        );
    }
    Resizer::new()
        .resize(&input, &mut output, &options)
        .map_err(|_| "alpha Lanczos resize failed")?;
    drop(input);
    alpha
        .divide_alpha_inplace(&mut output)
        .map_err(|_| "alpha restoration failed")?;
    plan.scale = [1.0; 2];
    Ok((target, output.into_vec()))
}

#[cfg(test)]
mod tests {
    use crate::request::{self, Config};

    fn request(options: &str) -> request::Request {
        request::parse(
            &format!("/unsafe/{options}/plain/local:///fixture.png@jpg"),
            &Config::unsafe_local(),
        )
        .unwrap()
    }

    #[test]
    fn premultiplied_resize_keeps_transparent_colors_out_of_visible_pixels() {
        let r = request("rs:fit:1:1");
        let mut plan = super::plan([2, 1], 4, &r).unwrap().unwrap();
        let (dimensions, pixels) =
            super::resize(vec![255, 0, 0, 128, 0, 0, 255, 0], [2, 1], &mut plan).unwrap();
        assert_eq!(dimensions, [1, 1]);
        assert!(pixels[0] >= 250 && pixels[1] == 0 && pixels[2] == 0);
        assert!((63..=65).contains(&pixels[3]));
        assert_eq!(plan.scale, [1.0; 2]);
    }

    #[test]
    fn identity_complex_geometry_precision_and_scratch_limits_keep_native_route() {
        for options in ["", "c:1:1:ce/rs:fit:1:1", "rs:fit:1:1/trim:10"] {
            assert!(super::plan([2, 1], 4, &request(options)).unwrap().is_none());
        }
        let mut r = request("rs:fit:1:1");
        r.extra.preserve_hdr = true;
        assert!(super::plan([2, 1], 4, &r).unwrap().is_none());
        r.extra.preserve_hdr = false;
        r.extra.encoding.linear = true;
        assert!(super::plan([2, 1], 4, &r).unwrap().is_none());
        r.extra.encoding.linear = false;
        assert!(super::plan([2, 1], 3, &r).unwrap().is_none());
        assert!(super::plan([16000, 16000], 4, &r).unwrap().is_none());
    }

    #[test]
    fn opaque_constant_pixels_keep_exact_color_and_plan_dimensions() {
        let r = request("rs:fit:8:8/dpr:2");
        let mut plan = super::plan([32, 24], 4, &r).unwrap().unwrap();
        let dpr = plan.dpr;
        let (dimensions, pixels) =
            super::resize([88, 144, 200, 255].repeat(32 * 24), [32, 24], &mut plan).unwrap();
        assert_eq!(dimensions, [16, 12]);
        assert!(pixels.chunks_exact(4).all(|p| p == [88, 144, 200, 255]));
        assert_eq!(plan.dpr, dpr);
    }
}

#[cfg(test)]
mod block_tests {
    #[test]
    fn large_reductions_average_premultiplied_blocks_before_lanczos() {
        assert_eq!(super::block_factors([1803, 2404], [189, 192]), [4, 6]);
        assert_eq!(super::block_factors([32, 24], [16, 12]), [1, 1]);
        assert_eq!(super::block_factors([1803, 2404], [480, 320]), [1, 1]);
        assert_eq!(super::block_factors([100_000, 7], [1, 7]), [128, 1]);
        // Hidden colour under transparent pixels stays out of the average, and
        // a partial edge block averages only the pixels it has.
        let mut pixels = [10, 20, 30, 255].repeat(5 * 3);
        pixels[..4].copy_from_slice(&[255, 0, 0, 0]);
        pixels[16..20].copy_from_slice(&[200, 100, 50, 255]);
        let (reduced, size) = super::average_blocks(pixels, [5, 3], [2, 2]).unwrap();
        assert_eq!(size, [3, 2]);
        assert_eq!(&reduced[..4], [8, 15, 23, 191]);
        assert_eq!(&reduced[8..12], [105, 60, 40, 255]);
        assert_eq!(&reduced[12..16], [10, 20, 30, 255]);
    }

    #[test]
    fn reduced_route_keeps_constant_colour_and_target_size() {
        let r = crate::request::parse(
            "/unsafe/rs:force:9:5/plain/local:///fixture.png@jpg",
            &crate::request::Config::unsafe_local(),
        )
        .unwrap();
        let mut plan = super::plan([203, 101], 4, &r).unwrap().unwrap();
        let (size, pixels) =
            super::resize([88, 144, 200, 255].repeat(203 * 101), [203, 101], &mut plan).unwrap();
        assert_eq!(size, [9, 5]);
        assert!(pixels.chunks_exact(4).all(|p| p == [88, 144, 200, 255]));
    }
}

#[cfg(test)]
#[path = "png_resize_orientation_tests.rs"]
mod orientation_tests;
