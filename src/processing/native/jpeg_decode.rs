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

/// A JPEG of four megapixels or more keeps the write-behind thread busy for
/// longer than the resize lasts. Decoded row by row inside the pipeline, the
/// source is read while earlier strips are compressed, and no decoded copy of
/// the whole source is held.
fn feeds_large_jpeg(r: &Request, plan: &Plan, source: [i32; 2]) -> bool {
    r.format
        .is_none_or(|f| f == crate::request::OutputFormat::Jpeg)
        && super::geometry::scaled_dimensions(source, plan.scale)
            .is_ok_and(|[w, h]| i64::from(w) * i64::from(h) >= 4_000_000)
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
    // A crop that keeps nearly everything saves less than its row copies cost.
    if source_bytes < 64 * 1024
        || selected_bytes > source_bytes / 8 * 7
        || selected_bytes > crate::MAX_FILE as i64
    {
        return Ok(None);
    }
    let [left, top] =
        super::geometry::crop_origin(source, selected, crop.gravity, r.extra.crop_offsets)?;
    #[cfg(pixstride_jpeg_region)]
    if let Some(image) = super::jpeg_region::decode(
        data,
        head,
        r,
        1,
        Some([left, top, selected[0], selected[1]]),
    )? {
        return Ok(Some(image));
    }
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

pub(super) fn load_plain(
    data: &std::sync::Arc<Vec<u8>>,
    _head: &VipsImage,
    _r: &Request,
    shrink: i32,
    access: Access,
) -> Result<VipsImage, Error> {
    #[cfg(pixstride_jpeg_region)]
    if let Some(image) = super::jpeg_region::decode(data, _head, _r, shrink, None)? {
        return Ok(image);
    }
    load(data, shrink, access)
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
    r: &Request,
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
    // Mixed enlargement and reduction still need the convolution on stored
    // axes. A quarter-turn before Lanczos changes the edge sampling.
    let [sx, sy] = p.scale;
    let mixed = sx.min(sy) < 1.0 && sx.max(sy) > 1.0;
    if shrink == 1 && !mixed {
        return Ok(None);
    }
    let target = super::geometry::scaled_dimensions(source, p.scale)?;
    if !super::geometry::resize_work_fits(source, target) {
        return Ok(None);
    }
    // The region decoder already owns its validated scanlines. The lazy
    // libvips fallback must consume its tail before an oriented crop.
    #[cfg(pixstride_jpeg_region)]
    let owned = super::jpeg_region::decode(data, head, r, shrink, None)?;
    #[cfg(not(pixstride_jpeg_region))]
    let owned = None;
    let image = if let Some(image) = owned {
        image
    } else {
        let image = load(data, shrink, Access::Sequential)?;
        if !super::shared::fits_memory(&image) {
            return Ok(None);
        }
        super::shared::materialize(image)?
    };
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

/// Undo the displayed crop's transformations before rounding its stored origin.
pub(super) fn crop_stored_axes(
    image: &VipsImage,
    crop: &crate::ops::Crop,
    r: &Request,
    exif: i32,
) -> Result<VipsImage, Error> {
    let rect = stored_rectangle([image.get_width(), image.get_height()], crop, r, exif)?;
    image
        .extract_area(rect[0], rect[1], rect[2], rect[3])
        .map_err(|_| "native JPEG source crop failed")
}

pub(super) fn stored_rectangle(
    dims: [i32; 2],
    crop: &crate::ops::Crop,
    r: &Request,
    exif: i32,
) -> Result<[i32; 4], Error> {
    use crate::ops::Alignment;
    let (ax, ay) = crate::ops::alignments(crop.gravity)?;
    let [dx, dy] = r.extra.crop_offsets;
    let mut axes = [(crop.width as i32, ax, dx), (crop.height as i32, ay, dy)];
    let mut undo = |swap_axes: bool, mirrored: [bool; 2]| {
        if swap_axes {
            axes.swap(0, 1);
        }
        for ((_, align, offset), mirror) in axes.iter_mut().zip(mirrored) {
            if mirror {
                *align = match *align {
                    Alignment::Start => Alignment::End,
                    Alignment::End => Alignment::Start,
                    Alignment::Center => {
                        *offset = -*offset;
                        Alignment::Center
                    }
                    Alignment::Focus(p) => Alignment::Focus(1.0 - p),
                };
            }
        }
    };
    // Rendering applies EXIF, the requested turn, then the requested flips.
    // Map gravity and offsets back through these stages in reverse order.
    undo(false, [r.options.flip_horizontal, r.options.flip_vertical]);
    let turn = r.options.rotation;
    undo(
        matches!(turn, Rotation::R90 | Rotation::R270),
        [
            matches!(turn, Rotation::R180 | Rotation::R270),
            matches!(turn, Rotation::R90 | Rotation::R180),
        ],
    );
    undo(
        exif >= 5,
        [matches!(exif, 2 | 3 | 7 | 8), matches!(exif, 3 | 4 | 6 | 7)],
    );
    let mut origin = [0; 2];
    let mut size = [0; 2];
    for i in 0..2 {
        let (length, align, offset) = axes[i];
        size[i] = length.clamp(1, dims[i]);
        origin[i] = super::geometry::crop_axis_origin(dims[i], size[i], align, offset);
    }
    Ok([origin[0], origin[1], size[0], size[1]])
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
    // Four-ink samples become sRGB in `prepare`. Reduced by the decoder first,
    // that conversion runs over a fraction of the stored pixels.
    let inks = head.get_format().ok() == Some(BandFormat::Uchar)
        && head.get_bands() == 4
        && head.get_interpretation().ok() == Some(Interpretation::Cmyk);
    if !plain_pixels(head) && !inks {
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
        if inks {
            return Ok(None);
        }
        return oriented_load(data, head, p, source, swap, r);
    }
    let shrink = jpeg_shrink(p.scale[0].max(p.scale[1]));
    if inks && shrink == 1 {
        return Ok(None);
    }
    let access = if sequential(r) && reads_all_rows(&p, head.get_height()) {
        Access::Sequential
    } else {
        Access::Random
    };
    let image = if shrink == 1 && access == Access::Random {
        #[cfg(pixstride_jpeg_region)]
        if let Some(image) = super::jpeg_region::decode(data, head, r, shrink, None)? {
            image
        } else {
            return Ok(None);
        }
        #[cfg(not(pixstride_jpeg_region))]
        return Ok(None);
    } else if access == Access::Sequential && feeds_large_jpeg(r, &p, source) {
        load(data, shrink, access)?
    } else {
        load_plain(data, head, r, shrink, access)?
    };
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
#[path = "jpeg_decode_tests.rs"]
mod tests;
