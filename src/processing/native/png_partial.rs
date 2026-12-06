//! A fill that leaves the bottom of a large gray PNG out of the picture
//! decodes those rows only to judge the file. For bytes this reader has
//! already accepted in full, reading stops under the rows in reach.
use super::verified::Fingerprint;
use crate::{request::Request, Error};
use fast_png::Reader;
use std::io::Cursor;

/// Smallest raster worth a partial read.
const PARTIAL: usize = 1 << 20;
/// This reader's mark on the sources it has accepted in full.
const READER: u64 = 0x504e_4721;

/// A raster of zeros that the system hands over without writing it.
fn zeroed(len: usize) -> Result<Vec<u8>, Error> {
    let layout = std::alloc::Layout::array::<u8>(len).map_err(|_| "PNG raster exceeds limit")?;
    if len == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: the layout has a nonzero size and byte alignment; the block is
    // len initialized bytes that a Vec of that length and capacity may own.
    unsafe {
        let block = std::alloc::alloc_zeroed(layout);
        if block.is_null() {
            return Err("PNG decode allocation failed");
        }
        Ok(Vec::from_raw_parts(block, len, len))
    }
}

/// Source rows that a resize followed by a crop anchored above the bottom
/// edge can still reach: the rows under the kept area and the resampling
/// support around them, with a margin. None when the request keeps the whole
/// height or does more than resize and crop.
pub(super) fn rows_shown([width, height]: [i32; 2], r: &Request) -> Result<Option<usize>, Error> {
    let o = &r.options;
    let e = &r.extra;
    if o.crop.is_some()
        || o.rotation != crate::ops::Rotation::R0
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
    let resized = super::geometry::scaled_dimensions([width, height], resize.scale)?;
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
    let Ok([_, top]) = super::geometry::crop_origin(resized, kept, o.gravity, offsets) else {
        return Ok(None);
    };
    // Lanczos3 reaches three output rows on each side, the block average
    // before it less than one more: eight rows and two blocks cover both.
    let step = 1.0 / resize.scale[1];
    let rows = (f64::from(top + kept[1] + 8) * step).ceil() + 2.0 * step.ceil() + 16.0;
    Ok((rows < f64::from(height)).then_some(rows as usize))
}

/// The rows a request can reach in a large one-band raster and the name its
/// bytes are remembered under, when at least an eighth of it lies below.
pub(super) fn reach(
    data: &[u8],
    [width, height]: [usize; 2],
    r: &Request,
) -> Result<Option<(usize, Fingerprint)>, Error> {
    if width * height < PARTIAL {
        return Ok(None);
    }
    Ok(rows_shown([width as i32, height as i32], r)?
        .filter(|rows| (height - rows) * 8 >= height)
        .map(|rows| (rows, super::verified::fingerprint(data).judged_by(READER))))
}

/// The first `rows` rows of a one-band raster, over zeros for the rest.
pub(super) fn read(
    reader: &mut Reader<Cursor<&[u8]>>,
    [width, height]: [usize; 2],
    rows: usize,
) -> Result<Vec<u8>, Error> {
    let mut pixels = zeroed(width * height)?;
    for target in pixels.chunks_exact_mut(width).take(rows) {
        let row = reader
            .next_row()
            .map_err(|_| "PNG row decode failed")?
            .ok_or("missing PNG row")?;
        if row.data().len() != width {
            return Err("invalid PNG row length");
        }
        target.copy_from_slice(row.data());
    }
    Ok(pixels)
}
