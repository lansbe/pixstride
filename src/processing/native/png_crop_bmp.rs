//! Write a plain crop of a large RGB or RGBA PNG straight into BMP rows.
use super::{bmp_encode::ALPHA_OFFSET, engine::NativeResult, png_crop};
use crate::{
    ops::Rotation,
    request::{OutputFormat, Request},
    Error,
};

struct Bmp {
    body: Vec<u8>,
    length: usize,
    offset: usize,
    stride: usize,
    dimensions: [usize; 2],
    bands: usize,
    /// Start of the last row written; rows fill the raster from its end.
    at: usize,
}

impl png_crop::Rows for Bmp {
    fn begin(&mut self) -> Result<(), Error> {
        let [width, height] = self.dimensions;
        self.body = crate::zeroed(self.length).ok_or("BMP allocation failed")?;
        if self.bands == 3 {
            self.body[..54].copy_from_slice(&crate::image::bmp_header(width, height, self.length));
        } else {
            super::bmp_encode::alpha_header(&mut self.body, width, height);
        }
        self.at = self.length;
        Ok(())
    }
    fn row(&mut self, samples: &[u8]) {
        // BMP stores the bottom row first. A row beyond the raster is left
        // out here and reported by the caller, which counts on `at`.
        let Some(at) = self
            .at
            .checked_sub(self.stride)
            .filter(|n| *n >= self.offset)
        else {
            self.at = 0;
            return;
        };
        self.at = at;
        let Some(output) = self.body.get_mut(at..at + samples.len()) else {
            self.at = 0;
            return;
        };
        if self.bands == 3 {
            crate::resize::rgb_to_bgr(samples, output);
        } else {
            for (rgba, bgra) in samples.chunks_exact(4).zip(output.chunks_exact_mut(4)) {
                bgra.copy_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);
            }
        }
    }
}

/// Serve a crop that is the whole request: the samples of the stored
/// rectangle become the BMP, as the general pipeline writes them.
pub(super) fn try_process(
    data: &[u8],
    r: &Request,
    mark: &[u8],
) -> Result<Option<NativeResult>, Error> {
    #[cfg(test)]
    if tests::GENERAL.get() {
        return Ok(None);
    }
    let o = &r.options;
    if !super::indexed_bmp::untouched(r, mark)
        || o.rotation != Rotation::R0
        || o.flip_horizontal
        || o.flip_vertical
    {
        return Ok(None);
    }
    let Some(window) = png_crop::window(data, r)? else {
        return Ok(None);
    };
    let [left, top, width, height] = window.rect.map(|v| v as usize);
    let bands = match data[24..26] {
        [8, 2] => 3,
        [8, 6] => 4,
        _ => return Ok(None),
    };
    let plan = super::scale::Plan::new(window.selected[0], window.selected[1], r, false)?;
    if window.selected != [window.rect[2], window.rect[3]]
        || plan.scale != [1.0; 2]
        || width.max(height) > r.extra.max_result_dimension
    {
        return Ok(None);
    }
    let (offset, stride) = if bands == 3 {
        (54, (width * 3 + 3) & !3)
    } else {
        (ALPHA_OFFSET, width * 4)
    };
    let length = offset + stride * height;
    if length > crate::MAX_FILE {
        return Ok(None);
    }
    let mut rows = Bmp {
        body: Vec::new(),
        length,
        offset,
        stride,
        dimensions: [width, height],
        bands,
        at: 0,
    };
    if !png_crop::crop_rows(
        data,
        r,
        window.source,
        [left, top, width, height],
        &mut rows,
    )? {
        return Ok(None);
    }
    if rows.at != offset {
        return Err("incomplete PNG crop");
    }
    Ok(Some(NativeResult {
        body: rows.body,
        dimensions: [width, height],
        origin: window.source.map(|v| v as usize),
        format: OutputFormat::Bmp,
    }))
}

#[cfg(test)]
#[path = "png_crop_bmp_tests.rs"]
mod tests;
