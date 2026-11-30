//! Source orientation, optional source crop, and bounded resize before final cropping.
use super::super::scale::Plan;
use super::{crop, resize_scale, resize_work_fits, scaled_dimensions, size};
use crate::{
    ops::{Rotation, TransformOptions},
    request::Request,
    Error,
};
use libvips::{
    enums::{Angle, Direction, Interpretation},
    VipsImage,
};

fn oriented_axes<T>([x, y]: [T; 2], rotation: Rotation) -> [T; 2] {
    match rotation {
        Rotation::R90 | Rotation::R270 => [y, x],
        _ => [x, y],
    }
}

fn orient(mut image: VipsImage, o: &TransformOptions) -> Result<VipsImage, Error> {
    image = match o.rotation {
        Rotation::R0 => image,
        Rotation::R90 => image
            .rot(Angle::D90)
            .map_err(|_| "native rotation failed")?,
        Rotation::R180 => image
            .rot(Angle::D180)
            .map_err(|_| "native rotation failed")?,
        Rotation::R270 => image
            .rot(Angle::D270)
            .map_err(|_| "native rotation failed")?,
    };
    if o.flip_horizontal {
        image = image
            .flip(Direction::Horizontal)
            .map_err(|_| "native flip failed")?;
    }
    if o.flip_vertical {
        image = image
            .flip(Direction::Vertical)
            .map_err(|_| "native flip failed")?;
    }
    Ok(image)
}

fn resample(mut image: VipsImage, scale: [f64; 2], linear: bool) -> Result<VipsImage, Error> {
    if linear && scale != [1.0; 2] {
        let space = image
            .get_interpretation()
            .map_err(|_| "invalid resize colour space")?;
        let pixel_type = image
            .get_format()
            .map_err(|_| "invalid resize pixel type")?;
        image = image
            .colourspace(Interpretation::Scrgb)
            .map_err(|_| "linear colour conversion failed")?;
        image = resize_scale(&image, scale[0], scale[1], false)?;
        image = image
            .colourspace(space)
            .and_then(|i| i.cast(pixel_type))
            .map_err(|_| "linear resize colour restoration failed")?;
    } else {
        image = resize_scale(&image, scale[0], scale[1], false)?;
    }
    Ok(image)
}

pub(super) fn apply(
    mut image: VipsImage,
    r: &Request,
    vector: bool,
    mut decoded_plan: Option<Plan>,
) -> Result<(VipsImage, Plan), Error> {
    let o = &r.options;
    let e = &r.extra;
    if decoded_plan.is_none()
        && o.crop.is_none()
        && (o.rotation != Rotation::R0 || o.flip_horizontal || o.flip_vertical)
    {
        // Requests and gravity use final axes. Libvips reads the prepared source rows.
        let source = [image.get_width(), image.get_height()];
        let oriented = oriented_axes(source, o.rotation);
        let plan = Plan::new(oriented[0], oriented[1], r, vector)?;
        if plan.scale.iter().all(|s| *s <= 1.0) {
            let target = scaled_dimensions(oriented, plan.scale)?;
            // The separable convolution budget depends on row order. Keep both
            // the original admission decision and the actual source-order cap.
            if target != oriented
                && resize_work_fits(oriented, target)
                && resize_work_fits(source, oriented_axes(target, o.rotation))
            {
                let scale = oriented_axes(plan.scale, o.rotation);
                let resized = resample(image, scale, e.encoding.linear)?;
                return Ok((orient(resized, o)?, plan));
            }
        }
        decoded_plan = Some(plan);
    }

    image = orient(image, o)?;
    // Crop in final orientation so gravity and fractional offsets share one frame.
    if let Some(c) = o.crop {
        let values = e.crop_size.unwrap_or([c.width as f64, c.height as f64]);
        let dims = [image.get_width(), image.get_height()];
        let mut selected = [0; 2];
        for i in 0..2 {
            selected[i] = if values[i] == 0.0 {
                dims[i]
            } else if values[i] < 1.0 {
                size(f64::from(dims[i]) * values[i])?
            } else {
                size(values[i])?
            };
        }
        image = crop(
            &image,
            selected[0],
            selected[1],
            c.gravity,
            e.crop_offsets,
            e.crop_smart,
        )?;
    }
    let plan = match decoded_plan {
        Some(plan) => plan,
        None => Plan::new(image.get_width(), image.get_height(), r, vector)?,
    };
    Ok((resample(image, plan.scale, e.encoding.linear)?, plan))
}
