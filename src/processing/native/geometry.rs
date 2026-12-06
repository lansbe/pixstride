//! Native geometry uses the same bounded plans as the builtin engine.
#[path = "geometry_transform.rs"]
mod transform;

use super::{engine::checked, rgba8};
use crate::{ops as plan, request::Request, Error};
use libvips::{
    enums::{BandFormat, Extend, Interpretation, Kernel},
    voption::{Setter, VOption},
    VipsImage,
};

fn size(n: f64) -> Result<i32, Error> {
    if !n.is_finite() || n > 100_000.0 || n < 0.0 {
        return Err("native dimensions exceed limit");
    }
    Ok((n.round_ties_even() as i32).max(1))
}

pub(super) fn resize(
    image: &VipsImage,
    width: i32,
    height: i32,
    nearest: bool,
) -> Result<VipsImage, Error> {
    resize_scale(
        image,
        f64::from(width) / f64::from(image.get_width()),
        f64::from(height) / f64::from(image.get_height()),
        nearest,
    )
}

pub(super) fn scaled_dimensions([w, h]: [i32; 2], [sx, sy]: [f64; 2]) -> Result<[i32; 2], Error> {
    let width = size(f64::from(w) * sx)?;
    let height = size(f64::from(h) * sy)?;
    checked(width, height)?;
    Ok([width, height])
}

pub(super) fn resize_work_fits(source: [i32; 2], target: [i32; 2]) -> bool {
    let [w, h] = source.map(i64::from);
    let [tw, th] = target.map(i64::from);
    let intermediate = h * tw;
    intermediate <= 16_000_000 && w * h + 2 * intermediate + tw * th <= 100_000_000
}

pub(super) fn resize_scale(
    image: &VipsImage,
    sx: f64,
    sy: f64,
    nearest: bool,
) -> Result<VipsImage, Error> {
    let source = [image.get_width(), image.get_height()];
    let target = scaled_dimensions(source, [sx, sy])?;
    if sx == 1.0 && sy == 1.0 {
        return Ok(image.clone());
    }
    if !resize_work_fits(source, target) {
        return Err("resize computation budget exceeded");
    }
    let options = VOption::new().set("vscale", sy).set(
        "kernel",
        if nearest {
            Kernel::Nearest as i32
        } else {
            Kernel::Lanczos3 as i32
        },
    );
    if !nearest && rgba8::applies(image) {
        let associated = rgba8::convert(image, false)?;
        let resized = associated
            .resize_with_opts(sx, options)
            .map_err(|_| "native alpha resize failed")?;
        return rgba8::convert(&resized, true);
    }
    if image.hasalpha() {
        let format = image
            .get_format()
            .map_err(|_| "invalid native pixel type")?;
        image
            .premultiply()
            // Preserve the source precision for integer convolution, as in
            // imgproxy's native resize pipeline; floating/HDR types stay typed.
            .and_then(|i| if nearest { Ok(i) } else { i.cast(format) })
            .and_then(|i| i.resize_with_opts(sx, options))
            .and_then(|i| i.unpremultiply())
            .and_then(|i| i.cast(format))
            .map_err(|_| "native alpha resize failed")
    } else {
        image
            .resize_with_opts(sx, options)
            .map_err(|_| "native resize failed")
    }
}

/// Resolve source crop lengths before decoder scaling or native geometry.
/// Positive relative half pixels round up and absolute lengths truncate.
pub(super) fn selected_crop(source: [i32; 2], r: &Request) -> Result<[i32; 2], Error> {
    let Some(crop) = r.options.crop else {
        return Ok(source);
    };
    let values = r
        .extra
        .crop_size
        .unwrap_or([crop.width as f64, crop.height as f64]);
    let mut selected = source;
    for axis in 0..2 {
        let value = values[axis];
        if !(0.0..=100_000.0).contains(&value) {
            return Err("invalid native source crop");
        }
        selected[axis] = if value == 0.0 {
            source[axis]
        } else if value < 1.0 {
            (f64::from(source[axis]) * value).round().max(1.0) as i32
        } else {
            value.min(f64::from(source[axis])).trunc().max(1.0) as i32
        };
    }
    Ok(selected)
}

fn crop(
    image: &VipsImage,
    width: i32,
    height: i32,
    gravity: plan::Gravity,
    offsets: [f64; 2],
    smart: bool,
) -> Result<VipsImage, Error> {
    let (width, height) = (
        width.min(image.get_width()).max(1),
        height.min(image.get_height()).max(1),
    );
    if width == image.get_width() && height == image.get_height() {
        return Ok(image.clone());
    }
    if smart {
        // Analysis and the eventual crop both consume these pixels. Keep one
        // bounded raster instead of evaluating the upstream resize twice.
        let image = if super::shared::fits_memory(image) {
            super::shared::materialize(image.clone())?
        } else {
            image.clone()
        };
        return image
            .smartcrop(width, height)
            .map_err(|_| "native smart crop failed");
    }
    let [left, top] = crop_origin(
        [image.get_width(), image.get_height()],
        [width, height],
        gravity,
        offsets,
    )?;
    image
        .extract_area(left, top, width, height)
        .map_err(|_| "native crop failed")
}

pub(super) fn crop_origin(
    [width, height]: [i32; 2],
    [crop_width, crop_height]: [i32; 2],
    gravity: plan::Gravity,
    offsets: [f64; 2],
) -> Result<[i32; 2], Error> {
    let (ax, ay) = plan::alignments(gravity)?;
    Ok([
        crop_axis_origin(width, crop_width, ax, offsets[0]),
        crop_axis_origin(height, crop_height, ay, offsets[1]),
    ])
}

/// Resolve gravity in displayed coordinates, then undo flips and the quarter
/// turn to locate the same set of samples in the stored raster.
pub(super) fn stored_crop(
    [width, height]: [i32; 2],
    r: &Request,
    gravity: crate::ops::Gravity,
) -> Result<([i32; 4], [i32; 2]), Error> {
    use crate::ops::Rotation::*;
    let rotation = r.options.rotation;
    let axes = match rotation {
        R90 | R270 => [height, width],
        R0 | R180 => [width, height],
    };
    let selected = selected_crop(axes, r)?;
    let [w, h] = selected;
    let [mut x, mut y] = crop_origin(axes, selected, gravity, r.extra.crop_offsets)?;
    if r.options.flip_horizontal {
        x = axes[0] - w - x;
    }
    if r.options.flip_vertical {
        y = axes[1] - h - y;
    }
    let rect = match rotation {
        R0 => [x, y, w, h],
        R90 => [y, height - w - x, h, w],
        R180 => [width - w - x, height - h - y, w, h],
        R270 => [width - h - y, x, h, w],
    };
    Ok((rect, selected))
}

/// Source rows that a resize followed by a crop anchored above the bottom
/// edge can still reach: the rows under the kept area and the resampling
/// support around them, with a margin. None when the request keeps the whole
/// height or does more than resize and crop.
pub(super) fn rows_shown([width, height]: [i32; 2], r: &Request) -> Result<Option<usize>, Error> {
    let o = &r.options;
    let e = &r.extra;
    if o.crop.is_some()
        || o.rotation != plan::Rotation::R0
        || o.flip_horizontal
        || o.flip_vertical
        || e.smart
        || e.fill_down
        || e.extend
        || e.extend_aspect
        || e.enforce_thumbnail
        || e.encoding.linear
        || r.effects != crate::effects::Effects::default()
        || r.watermark.is_some()
    {
        return Ok(None);
    }
    let resize = super::scale::Plan::new(width, height, r, false)?;
    if resize.scale.iter().any(|scale| *scale > 1.0) || resize.target[1] == 0 {
        return Ok(None);
    }
    let resized = scaled_dimensions([width, height], resize.scale)?;
    let kept = [
        if resize.target[0] == 0 {
            resized[0]
        } else {
            resize.target[0].min(resized[0])
        },
        resize.target[1].min(resized[1]),
    ];
    let offsets = e
        .offsets
        .map(|n| if n.abs() < 1.0 { n } else { n * resize.dpr });
    let Ok([_, top]) = crop_origin(resized, kept, o.gravity, offsets) else {
        return Ok(None);
    };
    // Lanczos3 reaches three output rows on each side, the block average
    // before it less than one more: eight rows and two blocks cover both.
    let step = 1.0 / resize.scale[1];
    let rows = (f64::from(top + kept[1] + 8) * step).ceil() + 2.0 * step.ceil() + 16.0;
    Ok((rows < f64::from(height)).then_some(rows as usize))
}

pub(super) fn crop_axis_origin(base: i32, child: i32, align: plan::Alignment, offset: f64) -> i32 {
    let offset = if offset.abs() < 1.0 {
        offset * f64::from(base)
    } else {
        offset
    };
    let offset = offset.round_ties_even() as i128;
    let offset = if matches!(align, plan::Alignment::End) {
        -offset
    } else {
        offset
    };
    (plan::raw_axis_position(base as usize, child as usize, align) + offset)
        .clamp(0, i128::from(base - child)) as i32
}

pub(super) fn apply(
    image: VipsImage,
    r: &Request,
    vector: bool,
    decoded_plan: Option<super::scale::Plan>,
) -> Result<(VipsImage, super::scale::Plan), Error> {
    let o = &r.options;
    let e = &r.extra;
    let (mut image, p) = transform::apply(image, r, vector, decoded_plan)?;
    let dpr = p.dpr;
    {
        let mut tw = if p.target[0] == 0 {
            image.get_width()
        } else {
            p.target[0]
        };
        let mut th = if p.target[1] == 0 {
            image.get_height()
        } else {
            p.target[1]
        };
        if e.fill_down {
            let scale = (f64::from(image.get_width()) / f64::from(tw))
                .min(f64::from(image.get_height()) / f64::from(th))
                .min(1.0);
            tw = size(f64::from(tw) * scale)?;
            th = size(f64::from(th) * scale)?;
        }
        image = crop(
            &image,
            tw,
            th,
            o.gravity,
            e.offsets.map(|n| if n.abs() < 1.0 { n } else { n * dpr }),
            e.smart,
        )?;
    }
    if !e.extend && !e.extend_aspect {
        image = limit_dimension(image, e.max_result_dimension)?;
    }
    Ok((image, p))
}

/// Extend filtered content using the target and DPR from its resize plan.
pub(super) fn extend(
    image: VipsImage,
    r: &Request,
    plan: &super::scale::Plan,
    background: Option<[u8; 4]>,
) -> Result<VipsImage, Error> {
    let e = &r.extra;
    if !e.extend && !e.extend_aspect {
        return Ok(image);
    }
    let o = &r.options;
    let dpr = plan.dpr;
    let [target_w, target_h] = plan.target;
    let (mut width, mut height) = (image.get_width(), image.get_height());
    let (mut left, mut top) = (0, 0);
    for aspect in [false, true] {
        if !(if aspect { e.extend_aspect } else { e.extend }) {
            continue;
        }
        let (mut w, mut h) = (width, height);
        let tw = if o.width == 0 { w } else { target_w.max(1) };
        let th = if o.height == 0 { h } else { target_h.max(1) };
        if !aspect {
            w = w.max(tw);
            h = h.max(th);
        }
        if aspect && o.width > 0 && o.height > 0 {
            let ratio = f64::from(tw) / f64::from(th);
            if f64::from(w) / f64::from(h) < ratio {
                w = size(f64::from(h) * ratio)?;
            } else {
                h = size(f64::from(w) / ratio)?;
            }
        }
        checked(w, h)?;
        let (ax, ay) = plan::alignments(if aspect {
            e.aspect_gravity
        } else {
            e.extend_gravity
        })?;
        let offsets = if aspect {
            e.aspect_offsets
        } else {
            e.extend_offsets
        };
        let off = |n: f64, dim: i32| {
            if n.abs() < 1.0 {
                n * f64::from(dim)
            } else {
                n * dpr
            }
        };
        let x = plan::watermark_position(
            w as usize,
            width as usize,
            ax,
            off(offsets[0], w).round_ties_even() as i32,
        )
        .clamp(0, i128::from(w - width)) as i32;
        let y = plan::watermark_position(
            h as usize,
            height as usize,
            ay,
            off(offsets[1], h).round_ties_even() as i32,
        )
        .clamp(0, i128::from(h - height)) as i32;
        left += x;
        top += y;
        (width, height) = (w, h);
    }
    // A dimension limit may resample the transparent border. Keep it until
    // after that convolution. Otherwise both extensions share one final fill.
    let fill = background.filter(|_| width.max(height) as usize <= e.max_result_dimension);
    limit_dimension(
        embed(image, left, top, width, height, fill)?,
        e.max_result_dimension,
    )
}

fn embed(
    mut image: VipsImage,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    fill: Option<[u8; 4]>,
) -> Result<VipsImage, Error> {
    // For an opaque sRGB canvas the content and transparent border would be
    // flattened onto the same constant colour. Composite the content once,
    // then let embed emit the completed background directly.
    if let Some(color) = fill.filter(|_| {
        image.get_interpretation().ok() == Some(Interpretation::Srgb)
            && image.get_format().ok() == Some(BandFormat::Uchar)
            && matches!(image.get_bands(), 3 | 4)
    }) {
        image = background(image, color)?;
        if (width, height) == (image.get_width(), image.get_height()) {
            return Ok(image);
        }
        let [r, g, b, _] = color;
        let rgb = [r, g, b].map(f64::from);
        return image
            .embed_with_opts(
                left,
                top,
                width,
                height,
                VOption::new()
                    .set("extend", Extend::Background as i32)
                    .set("background", rgb.as_slice()),
            )
            .map_err(|_| "native canvas failed");
    }
    if !image.hasalpha() {
        image = image.addalpha().map_err(|_| "native alpha failed")?;
    }
    image
        .embed_with_opts(
            left,
            top,
            width,
            height,
            VOption::new().set("extend", Extend::Black as i32),
        )
        .map_err(|_| "native canvas failed")
}

fn limit_dimension(mut image: VipsImage, limit: usize) -> Result<VipsImage, Error> {
    let edge = image.get_width().max(image.get_height());
    if edge as usize > limit {
        let factor = limit as f64 / f64::from(edge);
        image = resize(
            &image,
            size(f64::from(image.get_width()) * factor)?,
            size(f64::from(image.get_height()) * factor)?,
            false,
        )?;
    }
    Ok(image)
}

pub(super) fn decorate(
    mut image: VipsImage,
    r: &Request,
    d: f64,
    fill: Option<[u8; 4]>,
) -> Result<VipsImage, Error> {
    let p = r.options.padding;
    let sides = [p.top, p.right, p.bottom, p.left].map(|n| (n as f64 * d).round_ties_even() as i32);
    if sides.iter().any(|&n| n > 0) {
        let w = image
            .get_width()
            .checked_add(sides[1])
            .and_then(|n| n.checked_add(sides[3]))
            .ok_or("padding overflow")?;
        let h = image
            .get_height()
            .checked_add(sides[0])
            .and_then(|n| n.checked_add(sides[2]))
            .ok_or("padding overflow")?;
        checked(w, h)?;
        image = embed(image, sides[3], sides[0], w, h, fill)?;
    }
    if let Some(color) = fill {
        image = background(image, color)?;
    }
    Ok(image)
}

pub(super) fn background(mut image: VipsImage, color: [u8; 4]) -> Result<VipsImage, Error> {
    if !image.hasalpha() {
        return Ok(image);
    }
    let space = image
        .get_interpretation()
        .map_err(|_| "invalid native background colour space")?;
    let [red, green, blue, _] = color;
    let colored = red != green || green != blue;
    let target = match space {
        Interpretation::BW if colored => Interpretation::Srgb,
        Interpretation::Grey16 if colored => Interpretation::Rgb16,
        Interpretation::BW
        | Interpretation::Grey16
        | Interpretation::Srgb
        | Interpretation::Rgb16 => space,
        Interpretation::Scrgb => Interpretation::Rgb16,
        _ if matches!(image.get_format(), Ok(BandFormat::Uchar | BandFormat::Char)) => {
            Interpretation::Srgb
        }
        _ => Interpretation::Rgb16,
    };
    if target != space {
        image = image
            .colourspace(target)
            .map_err(|_| "native background colour conversion failed")?;
    }
    let scale = if matches!(target, Interpretation::Rgb16 | Interpretation::Grey16) {
        257.0
    } else {
        1.0
    };
    let background = [red, green, blue].map(|channel| f64::from(channel) * scale);
    image = image
        .flatten_with_opts(VOption::new().set("background", background.as_slice()))
        .map_err(|_| "native background failed")?;
    Ok(image)
}

#[cfg(test)]
#[path = "geometry_orientation_tests.rs"]
mod orientation_tests;

#[cfg(test)]
#[path = "geometry_alpha_tests.rs"]
mod alpha_tests;
