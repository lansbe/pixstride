//! Reduce plain grayscale16 rows directly into the worker's eight-bit image.
use crate::{request::Request, Error};
use libvips::{
    enums::Interpretation,
    voption::{Setter, VOption},
    VipsImage,
};
use std::sync::OnceLock;

pub(super) fn conversion_table() -> Result<&'static [u8], Error> {
    // Libvips expands Grey16 to three equal RGB16 channels, linearizes them
    // and converts to B_W. Build its pointwise mapping without a raster graph.
    static TABLE: OnceLock<Box<[u8]>> = OnceLock::new();
    if let Some(table) = TABLE.get() {
        return Ok(table);
    }
    super::engine::initialize()?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(65_536)
        .map_err(|_| "native gray16 table allocation failed")?;
    for sample in 0..=i32::from(u16::MAX) {
        let (mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32);
        let (mut gray, mut clipped) = (0i32, 0i32);
        // SAFETY: these libvips scalar colour transforms accept inclusive 16-bit
        // input and write to the distinct stack outputs, which live through both calls.
        let ok = unsafe {
            libvips::bindings::vips_col_sRGB2scRGB_16(
                sample, sample, sample, &mut r, &mut g, &mut b,
            ) == 0
                && libvips::bindings::vips_col_scRGB2BW_8(r, g, b, &mut gray, &mut clipped) == 0
        };
        if !ok {
            return Err("native gray16 conversion table failed");
        }
        bytes.push(u8::try_from(gray).map_err(|_| "invalid native gray16 conversion")?);
    }
    Ok(TABLE.get_or_init(|| bytes.into_boxed_slice()))
}

pub(super) fn try_load(data: &[u8], r: &Request) -> Result<Option<VipsImage>, Error> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || data.get(24..29) != Some(&[16, 0, 0, 0, 0])
        || !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
    {
        return Ok(None);
    }
    if data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE) {
        return Err("PNG source exceeds byte limit");
    }
    let w = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let h = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    crate::image::dimensions(w, h)?;
    if w * h > r.extra.max_source_pixels || w * h > r.extra.max_frame_pixels {
        return Err("PNG source pixel budget exceeded");
    }
    let stride = 2 * w;
    let Some(chunks) = super::png_payload::bare_idat(data)? else {
        return Ok(None);
    };
    let table = conversion_table()?;
    let size = (stride + 1) * h;
    let compressed = super::png_payload::compressed(chunks)?;
    let pixels = if size >= 2 * 1024 * 1024 {
        stream_gray(&compressed, w, h, table)?
    } else {
        let mut bytes = super::png_payload::filtered(&compressed, size)?;
        crate::png::reconstruct(&mut bytes, h, stride, 2)?;
        // Compact toward the front. Every source sample begins after its output byte.
        for y in 0..h {
            let start = y * (stride + 1) + 1;
            for x in 0..w {
                let i = start + 2 * x;
                bytes[y * w + x] = table[usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]))];
            }
        }
        bytes.truncate(w * h);
        bytes
    };
    VipsImage::new_from_owned_u8(pixels, w as i32, h as i32, 1)
        .and_then(|image| {
            image.copy_with_opts(VOption::new().set("interpretation", Interpretation::BW as i32))
        })
        .map(Some)
        .map_err(|_| "native gray16 raster import failed")
}

// Store one previous reconstructed row and a bounded strip of filtered rows.
// Validate the complete zlib stream, including unused trailing input, before
// the image can be cropped or returned.
fn stream_gray(input: &[u8], width: usize, height: usize, table: &[u8]) -> Result<Vec<u8>, Error> {
    let row = 2 * width + 1;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(width * height)
        .map_err(|_| "PNG raster allocation failed")?;
    super::png_payload::inflate_strips(input, height, row, row, |_, count, rows| {
        let end = rows.len();
        rows[0] = 0;
        crate::png::reconstruct(rows, count + 1, row - 1, 2)?;
        for scan in rows[row..end].chunks_exact(row) {
            pixels.extend(
                scan[1..]
                    .chunks_exact(2)
                    .map(|v| table[usize::from(u16::from_be_bytes([v[0], v[1]]))]),
            );
        }
        rows.copy_within(end - row..end, 0);
        Ok(())
    })?;
    Ok(pixels)
}

#[cfg(test)]
#[path = "png_gray16_tests.rs"]
mod tests;
