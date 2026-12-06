//! Reduced raster decoding and direct vector rendering preserve reference samples.
use crate::{
    ops::Rotation,
    request::{OutputFormat, Request},
    Error,
};
use libvips::{
    enums::{Access, FailOn},
    voption::{Setter, VOption},
    VipsImage, VipsSource,
};
use std::sync::Arc;

pub(super) struct Loaded {
    pub image: VipsImage,
    pub plan: super::scale::Plan,
    pub request: Request,
}

pub(super) fn try_load(
    data: &Arc<Vec<u8>>,
    head: &VipsImage,
    r: &Request,
    format: OutputFormat,
    svg_source: Option<&VipsSource>,
) -> Result<Option<Loaded>, Error> {
    let vector = format == OutputFormat::Svg;
    let orientation_requested =
        r.options.rotation != Rotation::R0 || r.options.flip_horizontal || r.options.flip_vertical;
    let oriented_webp = format == OutputFormat::Webp && orientation_requested;
    let jpeg_crop = format == OutputFormat::Jpeg && r.options.crop.is_some();
    let exif = if r.auto_rotate && jpeg_crop {
        let Some(orientation) = super::jpeg_decode::source_orientation(head) else {
            return Ok(None);
        };
        orientation
    } else {
        1
    };
    let oriented_crop = jpeg_crop && (exif != 1 || orientation_requested);
    if !(jpeg_crop || matches!(format, OutputFormat::Webp | OutputFormat::Svg))
        || (!jpeg_crop && r.auto_rotate && head.get_int("orientation").unwrap_or(1) != 1)
        || (oriented_crop && r.extra.crop_smart)
        || (!jpeg_crop && orientation_requested && r.options.crop.is_some())
        || (oriented_webp
            && (r.extra.preserve_hdr
                || ["icc-profile-data", "exif-data", "loop"]
                    .iter()
                    .any(|field| head.get_typeof(field).unwrap_or(0) != 0)))
        || r.options.watermark.is_some()
        || r.effects.trim.is_some()
        || r.extra.encoding.linear
        || r.extra.enforce_thumbnail
        || head.get_n_pages() > 1
    {
        return Ok(None);
    }
    // The public plan and result gravity use final axes. The loaders take
    // one uniform scale in the stored orientation.
    let swap_axes = (exif >= 5) != matches!(r.options.rotation, Rotation::R90 | Rotation::R270);
    let oriented = |width, height| {
        if swap_axes {
            [height, width]
        } else {
            [width, height]
        }
    };
    let source = oriented(head.get_width(), head.get_height());
    super::engine::checked(source[0], source[1])?;
    let selected = super::geometry::selected_crop(source, r)?;
    let mut plan = super::scale::Plan::new(selected[0], selected[1], r, vector)?;
    // Rounded original dimensions matter: an arbitrary floating decoder scale
    // can otherwise miss the intended edge by one pixel.
    let rendered = std::array::from_fn::<_, 2, _>(|axis| {
        (f64::from(source[axis]) * plan.scale[axis])
            .round()
            .max(1.0)
    });
    let preshrink = (f64::from(source[0]) / rendered[0]).min(f64::from(source[1]) / rendered[1]);
    if jpeg_crop && !oriented_crop && super::jpeg_decode::jpeg_shrink(1.0 / preshrink) == 1 {
        if let Some(image) = super::jpeg_decode::stream_crop(data, head, r, selected)? {
            let mut request = super::copy_worker_options(r, r.source.clone());
            request.options.crop = None;
            return Ok(Some(Loaded {
                image,
                plan,
                request,
            }));
        }
    }
    if !oriented_crop && (preshrink == 1.0 || (!vector && preshrink < 1.0)) {
        return Ok(None);
    }
    if oriented_webp {
        // Keep the original admission limits for final-axis and stored-row
        // convolution, including very asymmetric force resizes.
        let target = super::geometry::scaled_dimensions(source, plan.scale)?;
        let stored = [head.get_width(), head.get_height()];
        if !super::geometry::resize_work_fits(source, target)
            || !super::geometry::resize_work_fits(stored, oriented(target[0], target[1]))
        {
            return Ok(None);
        }
    }
    let (image, decoded_region) = if jpeg_crop {
        let shrink = super::jpeg_decode::jpeg_shrink(1.0 / preshrink);
        if (shrink == 1 && !oriented_crop)
            || !super::jpeg_decode::plain_pixels(head)
            || head.get_typeof("icc-profile-data").unwrap_or(0) != 0
        {
            return Ok(None);
        }
        let target = super::geometry::scaled_dimensions(selected, plan.scale)?;
        if !super::geometry::resize_work_fits(selected, target)
            || !super::geometry::resize_work_fits(
                oriented(selected[0], selected[1]),
                oriented(target[0], target[1]),
            )
        {
            return Ok(None);
        }
        #[cfg(pixstride_jpeg_region)]
        let direct = jpeg_crop_region(data, head, r, shrink, exif, selected, swap_axes)?;
        #[cfg(not(pixstride_jpeg_region))]
        let direct: Option<(VipsImage, [i32; 2], Request)> = None;
        if let Some((image, grid, adjusted)) = direct {
            (image, Some((grid, adjusted)))
        } else {
            let image = super::jpeg_decode::load_plain(data, head, r, shrink, Access::Sequential)?;
            // Finish every JPEG scanline before a crop can discard the tail.
            if !super::shared::fits_memory(&image) {
                return Ok(None);
            }
            (super::shared::materialize(image)?, None)
        }
    } else {
        #[cfg(pixstride_plain_webp)]
        let direct = if vector {
            None
        } else {
            super::webp_decode::decode(data, head, r, 1.0 / preshrink)?
        };
        #[cfg(not(pixstride_plain_webp))]
        let direct = None;
        let image = match direct {
            Some(image) => image,
            None => load_webp_or_svg(data, source, 1.0 / preshrink, vector, svg_source)?,
        };
        (image, None)
    };
    let grid = decoded_region
        .as_ref()
        .map(|(grid, _)| *grid)
        .unwrap_or([image.get_width(), image.get_height()]);
    let decoded = oriented(grid[0], grid[1]);
    super::engine::checked(decoded[0], decoded[1])?;
    let axis_preshrink =
        std::array::from_fn::<_, 2, _>(|axis| f64::from(source[axis]) / f64::from(decoded[axis]));
    for axis in 0..2 {
        plan.scale[axis] *= axis_preshrink[axis];
        if (!oriented_crop || source != decoded)
            && (f64::from(decoded[axis]) * plan.scale[axis]).round() == f64::from(decoded[axis])
        {
            plan.scale[axis] = 1.0;
        }
    }
    let image = if oriented_webp {
        // Resolve the residual anisotropic resize on stored rows before the
        // explicit turn/flips. Final cropping still uses the original plan.
        let [sx, sy] = match r.options.rotation {
            Rotation::R90 | Rotation::R270 => [plan.scale[1], plan.scale[0]],
            _ => plan.scale,
        };
        let image = super::geometry::resize_scale(&image, sx, sy, false)?;
        plan.scale = [1.0; 2];
        image
    } else {
        image
    };
    let cropped_in_decoder = decoded_region.is_some();
    let mut request = decoded_region
        .map(|(_, request)| request)
        .unwrap_or_else(|| adjusted_crop_request(r, selected, axis_preshrink));
    let image = if let Some(crop) = request.options.crop.filter(|_| oriented_crop) {
        request.options.crop = None;
        let image = if cropped_in_decoder {
            image
        } else {
            super::jpeg_decode::crop_stored_axes(&image, &crop, &request, exif)?
        };
        let mut scale = plan.scale;
        if swap_axes {
            scale.swap(0, 1);
        }
        let image = super::geometry::resize_scale(&image, scale[0], scale[1], false)?;
        plan.scale = [1.0; 2];
        image
    } else {
        image
    };
    if cropped_in_decoder {
        request.options.crop = None;
    }
    Ok(Some(Loaded {
        image,
        plan,
        request,
    }))
}

/// Select the crop on the same floor-sized grid exposed by the full JPEG loader.
/// Keep that grid for residual planning after the decoder discards its margins.
#[cfg(pixstride_jpeg_region)]
fn jpeg_crop_region(
    data: &[u8],
    head: &VipsImage,
    r: &Request,
    shrink: i32,
    exif: i32,
    selected: [i32; 2],
    swap_axes: bool,
) -> Result<Option<(VipsImage, [i32; 2], Request)>, Error> {
    let source = [head.get_width(), head.get_height()];
    let grid = source.map(|n| n / shrink);
    let area = i64::from(grid[0]) * i64::from(grid[1]);
    let bytes = area * i64::from(head.get_bands());
    if r.extra.crop_smart || !(64 * 1024..=crate::MAX_FILE as i64).contains(&bytes) {
        return Ok(None);
    }
    let mut ratio = std::array::from_fn(|i| f64::from(source[i]) / f64::from(grid[i]));
    if swap_axes {
        ratio.swap(0, 1);
    }
    let adjusted = adjusted_crop_request(r, selected, ratio);
    let Some(crop) = &adjusted.options.crop else {
        return Ok(None);
    };
    let rect = super::jpeg_decode::stored_rectangle(grid, crop, &adjusted, exif)?;
    if i64::from(rect[2]) * i64::from(rect[3]) > area / 8 * 7 {
        return Ok(None);
    }
    Ok(
        super::jpeg_region::decode(data, head, r, shrink, Some(rect))?
            .map(|image| (image, grid, adjusted)),
    )
}

fn adjusted_crop_request(r: &Request, selected: [i32; 2], axis_preshrink: [f64; 2]) -> Request {
    let mut request = super::copy_worker_options(r, r.source.clone());
    if let Some(crop) = &mut request.options.crop {
        let adjusted = std::array::from_fn::<_, 2, _>(|axis| {
            (f64::from(selected[axis]) / axis_preshrink[axis])
                .round()
                .max(1.0)
        });
        crop.width = adjusted[0] as usize;
        crop.height = adjusted[1] as usize;
        request.extra.crop_size = Some(adjusted);
        for (offset, preshrink) in request.extra.crop_offsets.iter_mut().zip(axis_preshrink) {
            if offset.abs() >= 1.0 {
                *offset = (*offset / preshrink).round_ties_even();
            }
        }
    }
    request
}

fn load_webp_or_svg(
    data: &Arc<Vec<u8>>,
    source: [i32; 2],
    scale: f64,
    vector: bool,
    svg_source: Option<&VipsSource>,
) -> Result<VipsImage, Error> {
    let mut expected = [0; 2];
    for axis in 0..2 {
        // Check the entire uniform vector render, including a potentially huge
        // axis that a subsequent force resize/crop would discard. Ceil bounds
        // loader rounding conservatively before allocating any output pixels.
        let dimension = f64::from(source[axis]) * scale;
        if !dimension.is_finite() || !(0.0..=100_000.0).contains(&dimension) {
            return Err("native reduced decode dimensions exceed limit");
        }
        expected[axis] = dimension.ceil().max(1.0) as i32;
    }
    super::engine::checked(expected[0], expected[1])?;
    if vector {
        if let Some(source) = svg_source {
            return svg_image(source, Some(scale));
        }
        let source = VipsSource::new_from_shared_memory(data.clone())
            .map_err(|_| "native shared source unavailable")?;
        return svg_image(&source, Some(scale));
    }
    super::shared::load(data, decode_options().set("scale", scale))
}

fn decode_options() -> VOption<'static> {
    VOption::new()
        .set("access", Access::Random as i32)
        .set("fail_on", FailOn::Error as i32)
}

pub(super) fn svg_image(source: &VipsSource, scale: Option<f64>) -> Result<VipsImage, Error> {
    let mut options = decode_options();
    if let Some(scale) = scale {
        // Preserve the reference DPI compensation on the second header.
        options = options.set("dpi", 96.0).set("scale", scale * 72.0 / 96.0);
    }
    VipsImage::new_from_source_with_opts(source, "", options)
        .map_err(|_| "native source decode failed")
}

#[cfg(test)]
#[path = "scaled_decode_tests.rs"]
mod tests;
