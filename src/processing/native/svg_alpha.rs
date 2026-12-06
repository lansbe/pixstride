//! Validate rendered SVG opacity before avoiding unnecessary alpha processing.
use crate::{
    request::{OutputFormat, Request},
    Error,
};
use libvips::{
    enums::BandFormat,
    voption::{Setter, VOption},
    VipsImage,
};

pub(super) fn prepare(
    image: VipsImage,
    r: &Request,
    format: OutputFormat,
) -> Result<VipsImage, Error> {
    if format != OutputFormat::Svg
        || r.extra.preserve_hdr
        || r.extra.encoding.linear
        || image.get_bands() != 4
        || image.get_format().ok() != Some(BandFormat::Uchar)
        || !super::shared::fits_memory(&image)
        || !image.hasalpha()
        || opaque_alpha_matters(r)
    {
        return Ok(image);
    }
    // A lazy minimum would render the SVG again during geometry. Keep one
    // bounded raster for both consumers, including genuinely transparent SVGs.
    let image = super::shared::materialize(image)?;
    // copy_memory() owns contiguous four-band UCHAR pixels. Inspect that
    // allocation while its VipsImage is alive, without creating another graph.
    let len = image.get_width() as usize * image.get_height() as usize * 4;
    let data = unsafe { libvips::bindings::vips_image_get_data(image.as_mut_ptr()) }.cast::<u8>();
    if data.is_null() {
        return Err("native SVG opacity validation failed");
    }
    let pixels = unsafe { std::slice::from_raw_parts(data, len) };
    if pixels.chunks_exact(4).any(|pixel| pixel[3] != 255) {
        return Ok(image);
    }
    image
        .extract_band_with_opts(0, VOption::new().set("n", 3))
        .map_err(|_| "native SVG RGB extraction failed")
}

/// Whether a fully opaque alpha band still changes the response.
///
/// The reference keeps the alpha band of every rendered SVG. Two steps do not
/// leave a constant 255 alone: a lossy AVIF alpha plane, and an integer blur
/// whose mask lowers it. Dropping the band before either changes the pixels.
pub(super) fn opaque_alpha_matters(r: &Request) -> bool {
    r.format == Some(OutputFormat::Avif) || !blur_keeps_opaque(r.effects.blur_sigma)
}

/// Whether the integer Gaussian blur returns a fully opaque alpha unchanged.
///
/// The vector convolution rounds each mask weight to a signed 8-bit mantissa.
/// For some sigmas the rounded weights sum to less than one, and every pass
/// then lowers a constant 255. The reference blurs the alpha band it keeps, so
/// that loss, and the colour it restores when dividing by the lowered alpha,
/// are part of its output: such a blur must see the alpha band here too.
fn blur_keeps_opaque(sigma: f64) -> bool {
    // Below this the blur is a copy.
    if sigma.is_nan() || sigma < 0.2 {
        return true;
    }
    let spread = 2.0 * sigma * sigma;
    let limit = (8.0 * sigma).clamp(0.0, 5000.0) as i64;
    let mut radius = 0;
    while radius < limit && (-((radius * radius) as f64) / spread).exp() >= 0.2 {
        radius += 1;
    }
    let radius = (radius - 1).max(0);
    let weights: Vec<f64> = (-radius..=radius)
        .map(|x| (20.0 * (-((x * x) as f64) / spread).exp()).round_ties_even())
        .collect();
    let scale = match weights.iter().sum::<f64>() {
        0.0 => 1.0,
        sum => sum,
    };
    let largest = weights.iter().fold(f64::MIN, |a, w| a.max(w / scale));
    let shift = (largest.log2() + 1.0).ceil();
    // Masks the vector path refuses use exact integer division.
    if !(-24.0..=6.0).contains(&shift) || weights.len() > 1024 {
        return true;
    }
    let exponent = 7 - shift as i64;
    let mut total = 0i64;
    let mut exact = 0.0;
    for weight in &weights {
        let mantissa = (128.0 * (weight / scale) * 2f64.powf(-shift)).round_ties_even();
        if !(-128.0..=127.0).contains(&mantissa) {
            return true;
        }
        if mantissa != 0.0 {
            exact += 128.0 * (weight / scale);
            total += mantissa as i64;
        }
    }
    let round = 1i64 << (exponent - 1);
    let rounded = ((128 * total + round) >> exponent).clamp(0, 255);
    if ((exact.clamp(0.0, 255.0) as i64) - rounded).abs() > 2 {
        return true;
    }
    let pass = |value: i64| ((value * total + round) >> exponent).clamp(0, 255);
    pass(pass(255)) == 255
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{self, Config};
    use libvips::{
        enums::{BandFormat, Interpretation},
        voption::{Setter, VOption},
    };

    fn request() -> Request {
        request::parse(
            "/unsafe/plain/local:///fixture.svg@bmp",
            &Config::unsafe_local(),
        )
        .unwrap()
    }

    fn image(alpha: [u8; 2]) -> VipsImage {
        super::super::engine::initialize().unwrap();
        VipsImage::new_from_owned_u8(vec![255, 0, 0, alpha[0], 11, 22, 33, alpha[1]], 2, 1, 4)
            .unwrap()
            .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
            .unwrap()
    }

    #[test]
    fn opaque_svg_samples_drop_only_alpha_and_keep_native_metadata() {
        let mut input = image([255; 2]);
        for (name, value) in [("palette", 1), ("bits-per-sample", 8), ("orientation", 6)] {
            input.set_int(name, value).unwrap();
        }
        let output = prepare(input, &request(), OutputFormat::Svg).unwrap();
        assert_eq!(output.get_bands(), 3);
        assert_eq!(
            &*super::super::raster::export(&output).unwrap(),
            &[255, 0, 0, 11, 22, 33]
        );
        for (name, value) in [("palette", 1), ("bits-per-sample", 8), ("orientation", 6)] {
            assert_eq!(output.get_int(name).unwrap(), value);
        }
    }

    #[test]
    fn partial_antialiased_and_invisible_samples_keep_exact_rgba() {
        for alpha in [0, 128, 224, 254] {
            let output = prepare(image([255, alpha]), &request(), OutputFormat::Svg).unwrap();
            assert_eq!(output.get_bands(), 4);
            assert_eq!(
                &*super::super::raster::export(&output).unwrap(),
                &[255, 0, 0, 255, 11, 22, 33, alpha]
            );
        }
    }

    #[test]
    fn other_sources_linear_hdr_and_over_budget_rasters_keep_their_route() {
        let r = request();
        assert_eq!(
            prepare(image([255; 2]), &r, OutputFormat::Png)
                .unwrap()
                .get_bands(),
            4
        );
        let mut hdr = request();
        hdr.extra.preserve_hdr = true;
        assert_eq!(
            prepare(image([255; 2]), &hdr, OutputFormat::Svg)
                .unwrap()
                .get_bands(),
            4
        );
        let mut linear = request();
        linear.extra.encoding.linear = true;
        assert_eq!(
            prepare(image([255; 2]), &linear, OutputFormat::Svg)
                .unwrap()
                .get_bands(),
            4
        );
        let float = image([255; 2]).cast(BandFormat::Float).unwrap();
        assert_eq!(
            prepare(float, &r, OutputFormat::Svg)
                .unwrap()
                .get_format()
                .unwrap(),
            BandFormat::Float
        );
        // Header-only lazy black: the guard must not allocate or scan this >64MiB raster.
        let large = VipsImage::black_with_opts(4097, 4096, VOption::new().set("bands", 4))
            .unwrap()
            .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
            .unwrap();
        assert_eq!(
            prepare(large, &r, OutputFormat::Svg).unwrap().get_bands(),
            4
        );
    }

    #[test]
    fn opaque_alpha_stays_when_the_integer_blur_would_lower_it() {
        super::super::engine::initialize().unwrap();
        let opaque = VipsImage::new_from_owned_u8(vec![255; 96 * 8], 96, 8, 1).unwrap();
        let mut lowering = 0;
        for step in 1..=160 {
            let sigma = f64::from(step) * 0.05;
            let blurred = opaque.gaussblur(sigma).unwrap().write_to_memory();
            let kept = blurred.iter().all(|value| *value == 255);
            assert_eq!(blur_keeps_opaque(sigma), kept, "sigma {sigma}");
            lowering += usize::from(!kept);
        }
        assert!(!blur_keeps_opaque(1.25));
        assert!(blur_keeps_opaque(0.0) && blur_keeps_opaque(0.1));
        assert!(lowering > 0);
        let mut r = request();
        r.effects.blur_sigma = 1.25;
        assert_eq!(
            prepare(image([255; 2]), &r, OutputFormat::Svg)
                .unwrap()
                .get_bands(),
            4
        );
        r.effects.blur_sigma = 0.8;
        assert_eq!(
            prepare(image([255; 2]), &r, OutputFormat::Svg)
                .unwrap()
                .get_bands(),
            3
        );
        r.format = Some(OutputFormat::Avif);
        assert_eq!(
            prepare(image([255; 2]), &r, OutputFormat::Svg)
                .unwrap()
                .get_bands(),
            4
        );
    }

    #[test]
    fn real_svg_pipeline_uses_rgb_bmp_only_for_verified_opaque_pixels() {
        let opaque = br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="1"><rect width="2" height="1" fill="red"/></svg>"#;
        let output = super::super::engine::process(opaque.to_vec(), &request(), &[]).unwrap();
        assert_eq!(output.origin, [2, 1]);
        assert_eq!(output.dimensions, [2, 1]);
        assert_eq!(
            u16::from_le_bytes(output.body[28..30].try_into().unwrap()),
            24
        );
        let (_, _, bands, pixels) = crate::image::BmpView::parse(&output.body)
            .unwrap()
            .decode_native()
            .unwrap();
        assert_eq!(bands, 3);
        assert_eq!(pixels, [255, 0, 0, 255, 0, 0]);
        let partial = br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="1"><rect width="2" height="1" fill="red" opacity="0.5"/></svg>"#;
        let output = super::super::engine::process(partial.to_vec(), &request(), &[]).unwrap();
        assert_eq!(
            u16::from_le_bytes(output.body[28..30].try_into().unwrap()),
            32
        );
        let decoded = crate::image::bmp(&output.body).unwrap();
        assert_eq!(decoded.pixels.as_slice(), [255, 0, 0, 128, 255, 0, 0, 128]);
    }
}
