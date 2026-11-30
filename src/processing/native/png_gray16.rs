//! Reduce plain grayscale16 rows directly into the worker's eight-bit image.
use crate::{request::Request, Error};
use libvips::{
    enums::{Access, BandFormat, FailOn, Interpretation},
    voption::{Setter, VOption},
    VipsImage,
};
use std::sync::{Arc, OnceLock};

fn conversion_table() -> Result<&'static [u8], Error> {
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

// Some PNG loaders tolerate bad trailing CRCs. This route accepts only the
// three image chunks and verifies each CRC through the final empty IEND.
fn bare_chunks(data: &[u8]) -> Result<bool, Error> {
    let mut pos = 8usize;
    let mut idat = false;
    while let Some(header) = data.get(pos..pos.saturating_add(8)) {
        let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let end = pos
            .checked_add(12)
            .and_then(|n| n.checked_add(len))
            .filter(|&n| n <= data.len())
            .ok_or("truncated PNG chunk")?;
        match &header[4..] {
            b"IHDR" if pos == 8 && len == 13 => (),
            b"IDAT" => idat = true,
            b"IEND" if idat && len == 0 && end == data.len() => (),
            _ => return Ok(false),
        }
        if crc32fast::hash(&data[pos + 4..end - 4])
            != u32::from_be_bytes(data[end - 4..end].try_into().unwrap())
        {
            return Err("invalid gray16 PNG chunk checksum");
        }
        if &header[4..] == b"IEND" {
            return Ok(true);
        }
        pos = end;
    }
    Err("missing PNG end chunk")
}

pub(super) fn try_load(
    data: &Arc<Vec<u8>>,
    head: &VipsImage,
    r: &Request,
) -> Result<Option<VipsImage>, Error> {
    if data.get(24..29) != Some(&[16, 0, 0, 0, 0])
        || !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || head.get_bands() != 1
        || head.get_format().ok() != Some(BandFormat::Ushort)
        || head.get_interpretation().ok() != Some(Interpretation::Grey16)
    {
        return Ok(None);
    }
    if data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE) {
        return Err("PNG source exceeds byte limit");
    }
    let (w, h) = (head.get_width() as usize, head.get_height() as usize);
    crate::image::dimensions(w, h)?;
    if w * h > r.extra.max_source_pixels || w * h > r.extra.max_frame_pixels {
        return Err("PNG source pixel budget exceeded");
    }
    // Small rasters showed no consistent CPU or peak-memory benefit from
    // reopening the decoder, the lookup table and an eager eight-bit image.
    if w * h < 256 * 1024 || !bare_chunks(data)? {
        return Ok(None);
    }
    let table = conversion_table()?;
    // SAFETY: the lookup table contains 65,536 initialized u8 values and is
    // immutable for the process lifetime, including all derived image graphs.
    let lut = unsafe { VipsImage::new_from_memory(table, 65_536, 1, 1, BandFormat::Uchar) }
        .map_err(|_| "native gray16 table import failed")?;
    let source = super::shared::load(
        data,
        VOption::new()
            .set("access", Access::Sequential as i32)
            .set("fail_on", FailOn::Error as i32),
    )?;
    let gray = source
        .maplut(&lut)
        .and_then(|i| {
            i.copy_with_opts(VOption::new().set("interpretation", Interpretation::BW as i32))
        })
        .map_err(|_| "native gray16 conversion failed")?;
    // Evaluate every input row through the native decoder before a result crop
    // can discard it. Only the one-band eight-bit materialization survives.
    super::shared::materialize(gray).map(Some)
}

#[cfg(test)]
#[path = "png_gray16_tests.rs"]
mod tests;
