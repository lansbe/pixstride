//! Direct bounded scanline decoding when the prepared request strips metadata.
use crate::{request::Request, Error};
use libvips::{
    voption::{Setter, VOption},
    VipsImage,
};

extern "C" {
    fn pixstride_jpeg_regions_available() -> i32;
    fn pixstride_read_jpeg_region(
        src: *const u8,
        n: usize,
        shrink: i32,
        source: *const i32,
        rectangle: *const i32,
        bands: i32,
        out: *mut u8,
        capacity: usize,
        verified: i32,
    ) -> i32;
}

pub(super) fn available() -> bool {
    // SAFETY: this constant probe has no arguments and owns no resources.
    unsafe { pixstride_jpeg_regions_available() != 0 }
}

pub(super) fn decode(
    data: &[u8],
    head: &VipsImage,
    r: &Request,
    shrink: i32,
    rect: Option<[i32; 4]>,
) -> Result<Option<VipsImage>, Error> {
    if !available()
        || !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.enforce_thumbnail
        || !super::jpeg_decode::plain_pixels(head)
        || head.get_typeof("icc-profile-data").unwrap_or(0) != 0
        || !matches!(shrink, 1 | 2 | 4 | 8)
    {
        return Ok(None);
    }
    let source = [head.get_width(), head.get_height()];
    // The libjpeg scanline grid rounds up; libvips exposes the top-left
    // floor-sized raster before residual resizing. The hidden edge samples
    // are still consumed to detect a truncated scan.
    let dims = source.map(|v| v / shrink);
    if dims.contains(&0) {
        return Ok(None);
    }
    let rect = rect.unwrap_or([0, 0, dims[0], dims[1]]);
    let bands = head.get_bands();
    let bytes = i64::from(rect[2]) * i64::from(rect[3]) * i64::from(bands);
    if !(1..=crate::MAX_FILE as i64).contains(&bytes) {
        return Ok(None);
    }
    let size = bytes as usize;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(size)
        .map_err(|_| "JPEG region allocation failed")?;
    // Rows under a crop are decoded only to judge the file. When at least an
    // eighth of the image lies there, ask whether these bytes passed before.
    let below = i64::from(dims[1]) - i64::from(rect[1]) - i64::from(rect[3]);
    let source_id =
        (below >= i64::from(dims[1] / 8) && below > 64).then(|| super::verified::fingerprint(data));
    let verified = source_id.as_ref().is_some_and(super::verified::passed);
    // SAFETY: all arrays and the encoded source remain live for the call. The
    // C decoder validates dimensions and capacity and writes each row before success.
    unsafe {
        let status = pixstride_read_jpeg_region(
            data.as_ptr(),
            data.len(),
            shrink,
            source.as_ptr(),
            rect.as_ptr(),
            bands,
            pixels.as_mut_ptr(),
            size,
            i32::from(verified),
        );
        if status == -2 {
            return Err("truncated JPEG scan");
        }
        if status != 0 && status != 1 {
            return Ok(None);
        }
        pixels.set_len(size);
        // Only libjpeg's complete pass over the file counts as its verdict.
        if let Some(source_id) = source_id.filter(|_| status == 0 && !verified) {
            super::verified::record(source_id);
        }
    }
    let mut image = VipsImage::new_from_owned_u8(pixels, rect[2], rect[3], bands)
        .and_then(|im| {
            im.copy_with_opts(
                VOption::new().set("interpretation", head.get_interpretation()? as i32),
            )
        })
        .map_err(|_| "native JPEG import failed")?;
    if let Ok(orientation) = head.get_int("orientation") {
        image
            .set_int("orientation", orientation)
            .map_err(|_| "native JPEG orientation failed")?;
    }
    Ok(Some(image))
}

#[cfg(test)]
#[path = "jpeg_fast_tests.rs"]
mod fast_tests;
