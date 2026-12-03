//! Direct import for signed or unsigned requests with a bare static RIFF image.
use super::engine::Prepared;
use crate::{
    request::{OutputFormat, Request},
    Error,
};
use libvips::{
    bindings,
    enums::{BandFormat, Coding, Interpretation},
    voption::{Setter, VOption},
    VipsImage,
};
use std::sync::Arc;

extern "C" {
    fn pixstride_webp_header(data: *const u8, len: usize, shape: *mut i32) -> i32;
    fn pixstride_read_webp(
        data: *const u8,
        len: usize,
        original: *const i32,
        output: *const i32,
        bands: i32,
        scaled: i32,
        pixels: *mut u8,
        size: usize,
    ) -> i32;
}

// Restrict this path to one image and its optional alpha plane. Metadata,
// reserved flags, trailing bytes and animations keep their native semantics.
fn bare(data: &[u8]) -> bool {
    if data.get(..4) != Some(b"RIFF") || data.get(8..12) != Some(b"WEBP") {
        return false;
    }
    if u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize != data.len() - 8 {
        return false;
    }
    let mut at = 12;
    let mut state = 0u8;
    while let Some(header) = data.get(at..at + 8) {
        let n = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        let Some(end) = (at + 8).checked_add(n).filter(|&end| end <= data.len()) else {
            return false;
        };
        state = match (state, &header[..4]) {
            (0, b"VP8X") if n == 10 && data[at + 8..at + 12] == [0x10, 0, 0, 0] => 1,
            (1, b"ALPH") if n > 0 => 2,
            (0, b"VP8L") | (0 | 2, b"VP8 ") if n > 0 => 3,
            _ => return false,
        };
        if n & 1 != 0 && data.get(end) != Some(&0) {
            return false;
        }
        at = end + (n & 1);
    }
    at == data.len() && state == 3
}
/// Plan a static WebP from its bitstream header before allocating any raster.
/// The dimensions-only image stays inside this function. Every returned image
/// comes from a real decoder that consumed the source.
pub(super) fn prepare(data: &Arc<Vec<u8>>, r: &Request) -> Result<Option<Prepared>, Error> {
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.raw
        || r.extra.enforce_thumbnail
        || r.extra.skip.contains(&OutputFormat::Webp)
        || !bare(data)
    {
        return Ok(None);
    }
    let mut shape = [0i32; 3];
    // SAFETY: the input and fixed-length output stay live for this call.
    if unsafe { pixstride_webp_header(data.as_ptr(), data.len(), shape.as_mut_ptr()) } != 0 {
        return Ok(None);
    }
    let [width, height, bands] = shape;
    super::engine::checked(width, height)?;
    let pixels = width as usize * height as usize;
    if pixels > r.extra.max_source_pixels || pixels > r.extra.max_frame_pixels {
        return Err("native source pixel budget exceeded");
    }
    let head = VipsImage::new_memory().map_err(|_| "WebP header allocation failed")?;
    // SAFETY: this fresh image has no other owners. The planning routine reads
    // only header fields and obtains all samples from the supplied encoded bytes.
    unsafe {
        bindings::vips_image_init_fields(
            head.as_mut_ptr(),
            width,
            height,
            bands,
            BandFormat::Uchar as _,
            Coding::None as _,
            Interpretation::Srgb as _,
            1.0,
            1.0,
        );
    }
    if let Some(loaded) = super::scaled_decode::try_load(data, &head, r, OutputFormat::Webp, None)?
    {
        return Ok(Some(Prepared {
            image: loaded.image,
            origin: [width, height],
            adjusted: Some((loaded.plan, loaded.request)),
        }));
    }
    Ok(decode(data, &head, r, 1.0)?.map(|image| Prepared {
        image,
        origin: [width, height],
        adjusted: None,
    }))
}

pub(super) fn decode(
    data: &[u8],
    head: &VipsImage,
    r: &Request,
    scale: f64,
) -> Result<Option<VipsImage>, Error> {
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.raw
        || r.extra.enforce_thumbnail
        || !bare(data)
    {
        return Ok(None);
    }
    let original = [head.get_width(), head.get_height()];
    let scaled = original.map(|v| f64::from(v) * scale);
    if scaled
        .iter()
        .any(|z| !z.is_finite() || !(0.0..=100_000.0).contains(z))
    {
        return Ok(None);
    }
    let output = scaled.map(|z| z.round_ties_even() as i32);
    if output.contains(&0) || super::engine::checked(output[0], output[1]).is_err() {
        return Ok(None);
    }
    let bands = head.get_bands();
    if !matches!(bands, 3 | 4) {
        return Ok(None);
    }
    let n = output[0] as usize * output[1] as usize * bands as usize;
    if n > crate::MAX_FILE {
        return Ok(None);
    }
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(n)
        .map_err(|_| "WebP raster allocation failed")?;
    // SAFETY: on success libwebp initialized exactly the checked RGB(A) buffer.
    // All borrowed arguments remain valid for the synchronous decode.
    unsafe {
        if pixstride_read_webp(
            data.as_ptr(),
            data.len(),
            original.as_ptr(),
            output.as_ptr(),
            bands,
            i32::from(scale != 1.0),
            pixels.as_mut_ptr(),
            n,
        ) != 0
        {
            return Ok(None);
        }
        pixels.set_len(n);
    }
    VipsImage::new_from_owned_u8(pixels, output[0], output[1], bands)
        .and_then(|im| {
            im.copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
        })
        .map(Some)
        .map_err(|_| "native WebP raster import failed")
}
