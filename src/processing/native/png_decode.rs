//! Bounded Rust PNG inflation before native geometry; preserve metadata/HDR fallbacks.
use crate::{request::Request, Error};
use fast_png::{BitDepth, ColorType, DecodeOptions, Decoder, Info, Limits, Transformations};
use libvips::{
    enums::Interpretation,
    voption::{Setter, VOption},
    VipsImage,
};
use std::io::Cursor;

struct Decoded {
    dimensions: [i32; 2],
    bands: i32,
    pixels: Vec<u8>,
    indexed: bool,
}

pub(super) struct Palette {
    pub dimensions: [i32; 2],
    pub pixels: Vec<u8>,
    pub colors: [u8; 768],
}

pub(super) fn indices(data: &[u8], request: &Request) -> Result<Option<Palette>, Error> {
    let mut colors = [0; 768];
    Ok(
        decode_raster(data, request, Some(&mut colors), None)?.map(|decoded| Palette {
            dimensions: decoded.dimensions,
            pixels: decoded.pixels,
            colors,
        }),
    )
}

pub(super) fn plain(info: &Info<'_>) -> bool {
    !info.interlaced
        && info.bit_depth == BitDepth::Eight
        && (matches!(
            info.color_type,
            ColorType::Rgb | ColorType::Rgba | ColorType::Grayscale | ColorType::GrayscaleAlpha
        ) && info.palette.is_none()
            || info.color_type == ColorType::Indexed
                && info.palette.as_deref().is_some_and(|p| p.len() == 256 * 3))
        && info.icc_profile.is_none()
        && info.exif_metadata.is_none()
        && info.source_gamma.is_none()
        && info.source_chromaticities.is_none()
        && info.gamma().is_none()
        && info.chromaticities().is_none()
        && info.srgb.is_none()
        && info.coding_independent_code_points.is_none()
        && info.mastering_display_color_volume.is_none()
        && info.content_light_level.is_none()
        && info.trns.is_none()
        && info.sbit.is_none()
        && info.bkgd.is_none()
        && info.animation_control.is_none()
        && info.frame_control.is_none()
}

// The decoder verifies CRCs in finish(), but may ignore malformed ancillary
// metadata rather than expose it through Info. A palette import must not erase
// any profile/precision/animation declaration, even one placed after IDAT.
fn palette_chunks_plain(data: &[u8]) -> Result<bool, Error> {
    let mut at = 8usize;
    let mut palette = false;
    let mut pixels = false;
    while let Some(header) = data.get(at..at.saturating_add(8)) {
        let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let end = at
            .checked_add(12)
            .and_then(|n| n.checked_add(size))
            .filter(|&n| n <= data.len())
            .ok_or("invalid PNG chunk framing")?;
        match &header[4..8] {
            b"PLTE" if palette || pixels => return Ok(false),
            b"PLTE" => palette = true,
            b"IDAT" => pixels = true,
            b"IEND" => return Ok(true),
            b"tRNS" | b"iCCP" | b"eXIf" | b"gAMA" | b"cHRM" | b"sRGB" | b"cICP" | b"mDCV"
            | b"cLLI" | b"sBIT" | b"bKGD" | b"acTL" | b"fcTL" | b"fdAT" => return Ok(false),
            _ => {}
        }
        at = end;
    }
    Err("missing PNG end chunk")
}

fn decode(data: &[u8], r: &Request) -> Result<Option<Decoded>, Error> {
    if let Some(decoded) = bare_raster(data, r)? {
        return Ok(Some(decoded));
    }
    decode_raster(data, r, None, None)
}

/// Inflate a bounded bare raster once, then compact its reconstructed rows
/// into the same allocation. Unknown chunks keep the metadata-aware decoder.
fn bare_raster(data: &[u8], r: &Request) -> Result<Option<Decoded>, Error> {
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || data.get(24..26) != Some(&[8, 2])
        || data.get(26..29) != Some(&[0, 0, 0])
    {
        return Ok(None);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    crate::image::dimensions(width, height)?;
    if width * height > r.extra.max_source_pixels
        || width * height > r.extra.max_frame_pixels
        || data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE)
    {
        return Err("PNG source exceeds configured limit");
    }
    let stride = width * 3;
    let size = (stride + 1) * height;
    if !(256 * 1024..=crate::MAX_FILE).contains(&size) {
        return Ok(None);
    }
    let Some(chunks) = super::png_payload::bare_idat(data)? else {
        return Ok(None);
    };
    let compressed = super::png_payload::compressed(chunks)?;
    let mut pixels = super::png_payload::filtered(&compressed, size)?;
    crate::png::reconstruct(&mut pixels, height, stride, 3)?;
    for y in 0..height {
        let start = y * (stride + 1) + 1;
        pixels.copy_within(start..start + stride, y * stride);
    }
    pixels.truncate(stride * height);
    Ok(Some(Decoded {
        dimensions: [width as i32, height as i32],
        bands: 3,
        pixels,
        indexed: false,
    }))
}

/// Smallest raster worth a partial read, and this reader's mark on the
/// sources it has accepted in full.
const PARTIAL: usize = 1 << 20;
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

fn decode_raster(
    data: &[u8],
    r: &Request,
    palette: Option<&mut [u8; 768]>,
    window: Option<[usize; 4]>,
) -> Result<Option<Decoded>, Error> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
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
    // png defaults to ignoring Adler32 and tolerating ancillary CRC failures.
    // Require both checks, including late chunks read by finish().
    let mut checks = DecodeOptions::default();
    checks.set_ignore_checksums(false);
    checks.set_skip_ancillary_crc_failures(false);
    let mut decoder = Decoder::new_with_options(Cursor::new(data), checks);
    // Normal loading expands a full opaque Indexed8 palette to RGB. Exact
    // palette permutations retain the one-byte plane with the same validation.
    decoder.set_transformations(if palette.is_some() {
        Transformations::IDENTITY
    } else {
        Transformations::EXPAND
    });
    decoder.set_limits(Limits {
        bytes: crate::MAX_FILE,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|_| "PNG header decode failed")?;
    let info = reader.info();
    if !plain(info) || (palette.is_some() && info.color_type != ColorType::Indexed) {
        return Ok(None);
    }
    if let Some(palette) = palette {
        palette.copy_from_slice(info.palette.as_deref().ok_or("missing PNG palette")?);
    }
    let (width, height) = (info.width as usize, info.height as usize);
    crate::image::dimensions(width, height)?;
    let pixels = width.checked_mul(height).ok_or("PNG dimensions overflow")?;
    if pixels > r.extra.max_source_pixels || pixels > r.extra.max_frame_pixels {
        return Err("PNG source pixel budget exceeded");
    }
    let indexed = info.color_type == ColorType::Indexed;
    let (output_color, output_depth) = reader.output_color_type();
    if output_depth != BitDepth::Eight {
        return Err("inconsistent PNG output precision");
    }
    let bands = output_color.samples();
    let expected = pixels
        .checked_mul(bands)
        .ok_or("PNG raster exceeds limit")?;
    if expected > crate::MAX_FILE {
        return Ok(None);
    }
    if reader.output_buffer_size() != Some(expected) {
        return Err("inconsistent PNG raster size");
    }
    let mut source_id = None;
    let (dimensions, pixels) = if let Some([left, top, w, h]) = window {
        if left.checked_add(w).is_none_or(|n| n > width)
            || top.checked_add(h).is_none_or(|n| n > height)
        {
            return Err("PNG crop exceeds source bounds");
        }
        let mut kept = Vec::new();
        kept.try_reserve_exact(w * h * bands)
            .map_err(|_| "PNG crop allocation failed")?;
        for y in 0..height {
            let row = reader
                .next_row()
                .map_err(|_| "PNG row decode failed")?
                .ok_or("missing PNG row")?;
            if row.data().len() != width * bands {
                return Err("invalid PNG row length");
            }
            if (top..top + h).contains(&y) {
                kept.extend_from_slice(&row.data()[left * bands..(left + w) * bands]);
            }
        }
        if reader
            .next_row()
            .map_err(|_| "PNG row validation failed")?
            .is_some()
        {
            return Err("extra PNG rows");
        }
        ([w as i32, h as i32], kept)
    } else {
        // A fill that leaves the bottom of a large gray raster out of the
        // picture decodes those rows only to judge the file. For bytes this
        // reader has already accepted in full, stop under the rows in reach.
        let shown = if bands == 1 && !indexed && expected >= PARTIAL {
            super::geometry::rows_shown([width as i32, height as i32], r)?
                .filter(|rows| (height - rows) * 8 >= height)
        } else {
            None
        };
        source_id = shown.map(|_| super::verified::fingerprint(data).judged_by(READER));
        if let Some(rows) =
            shown.filter(|_| source_id.as_ref().is_some_and(super::verified::passed))
        {
            let mut pixels = zeroed(expected)?;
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
            return Ok(Some(Decoded {
                dimensions: [width as i32, height as i32],
                bands: 1,
                pixels,
                indexed: false,
            }));
        }
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(expected)
            .map_err(|_| "PNG decode allocation failed")?;
        pixels.resize(expected, 0);
        let output = reader
            .next_frame(&mut pixels)
            .map_err(|_| "PNG frame decode failed")?;
        if output.width as usize != width
            || output.height as usize != height
            || output.bit_depth != BitDepth::Eight
            || output.color_type != output_color
            || output.buffer_size() != expected
        {
            return Err("inconsistent PNG decoded frame");
        }
        ([width as i32, height as i32], pixels)
    };
    // Validate the final image/chunk checksums and late metadata before exposing pixels.
    reader
        .finish()
        .map_err(|_| "PNG trailer validation failed")?;
    if !plain(reader.info()) || (indexed && !palette_chunks_plain(data)?) {
        return Ok(None);
    }
    if let Some(source_id) = source_id {
        super::verified::record(source_id);
    }
    Ok(Some(Decoded {
        dimensions,
        bands: bands as i32,
        pixels,
        indexed,
    }))
}

/// A completely decoded static raster can supply the native header as well
/// as the pixels. Ancillary chunks keep the libvips header's metadata policy.
pub(super) fn static_import_allowed(r: &Request) -> bool {
    !r.extra.raw
        && !r.extra.skip.contains(&crate::request::OutputFormat::Png)
        && r.strip_metadata
        && r.strip_color_profile
        && !r.extra.preserve_hdr
        && !r.extra.keep_copyright
}

pub(super) fn static_source(data: &[u8], r: &Request) -> Result<Option<VipsImage>, Error> {
    use crate::request::OutputFormat;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || !static_import_allowed(r) {
        return Ok(None);
    }
    if data.get(24) == Some(&16) {
        return super::png_gray16::try_load(data, r);
    }
    if data.get(24) != Some(&8) {
        return Ok(None);
    }
    if data.get(25) == Some(&2) {
        if let Some(image) = super::png_rgb_runs::try_load(data, r)? {
            return Ok(Some(image));
        }
    }
    if data.get(25) == Some(&6) {
        let image = super::png_spans::try_load(data, r)?;
        // JPEG can resize during import. If spans did not supply an original-
        // size graph, let the ordinary loader retain its early resize plan.
        if image.is_some() || r.format == Some(OutputFormat::Jpeg) {
            return Ok(image);
        }
    }
    if data.get(24..29) == Some(&[8, 3, 0, 0, 0]) {
        if let Some(image) = super::png_index::try_load(data, r)? {
            return Ok(Some(image));
        }
    }
    if !bare_chunks(data)? {
        return Ok(None);
    }
    Ok(try_load(data, r)?.map(|(image, plan)| {
        debug_assert!(plan.is_none());
        image
    }))
}

fn bare_chunks(data: &[u8]) -> Result<bool, Error> {
    let mut at = 8;
    loop {
        let Some(header) = data.get(at..at + 8) else {
            return Ok(false);
        };
        let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let Some(next) = at
            .checked_add(12)
            .and_then(|i| i.checked_add(size))
            .filter(|&i| i <= data.len())
        else {
            return Err("truncated PNG chunk");
        };
        match &header[4..] {
            b"IHDR" | b"PLTE" | b"IDAT" => at = next,
            b"IEND" if next == data.len() => break,
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// Validate every filtered row but retain only a regular crop of a large static PNG.
pub(super) fn crop_source(
    data: &[u8],
    r: &Request,
) -> Result<Option<super::engine::Prepared>, Error> {
    use crate::request::OutputFormat;
    let Some(crop) = r.options.crop else {
        return Ok(None);
    };
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.raw
        || r.extra.enforce_thumbnail
        || r.extra.skip.contains(&OutputFormat::Png)
        || r.effects.trim.is_some()
        || r.extra.crop_smart
        || !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || (data.get(24) != Some(&8) && data.get(24..26) != Some(&[16, 0]))
        || data.get(26..29) != Some(&[0, 0, 0])
    {
        return Ok(None);
    }
    let bands = match data[25] {
        0 => 1,
        2 | 3 => 3,
        4 => 2,
        6 => 4,
        _ => return Ok(None),
    };
    let width = i32::from_be_bytes(data[16..20].try_into().unwrap());
    let height = i32::from_be_bytes(data[20..24].try_into().unwrap());
    super::engine::checked(width, height)?;
    let source = [width, height];
    let full = i64::from(width) * i64::from(height);
    if full * bands < 1024 * 1024 {
        return Ok(None);
    }
    let (rect, selected) = super::geometry::stored_crop(source, r, crop.gravity)?;
    if i64::from(selected[0]) * i64::from(selected[1]) > full / 2 || !bare_chunks(data)? {
        return Ok(None);
    }
    let window = rect.map(|i| i as usize);
    let decoded = if let Some(pixels) = super::png_crop::direct_crop(data, r, source, window)? {
        Decoded {
            dimensions: [rect[2], rect[3]],
            pixels,
            bands: bands as i32,
            indexed: false,
        }
    } else if let Some(decoded) = decode_raster(data, r, None, Some(window))? {
        decoded
    } else {
        return Ok(None);
    };
    let plan = super::scale::Plan::new(selected[0], selected[1], r, false)?;
    let mut request = super::copy_worker_options(r, r.source.clone());
    request.options.crop = None;
    Ok(Some(super::engine::Prepared {
        image: import(decoded)?,
        origin: source,
        adjusted: Some((plan, request)),
    }))
}

pub(super) fn try_load(
    data: &[u8],
    r: &Request,
) -> Result<Option<(VipsImage, Option<super::scale::Plan>)>, Error> {
    let Some(Decoded {
        mut dimensions,
        bands,
        mut pixels,
        indexed,
    }) = decode(data, r)?
    else {
        return Ok(None);
    };
    let mut plan = super::png_resize::plan(dimensions, bands, r)?;
    if let Some(plan) = &mut plan {
        (dimensions, pixels) = super::png_resize::resize(pixels, dimensions, plan)?;
    }
    Ok(Some((
        import(Decoded {
            dimensions,
            bands,
            pixels,
            indexed,
        })?,
        plan,
    )))
}

fn import(decoded: Decoded) -> Result<VipsImage, Error> {
    let Decoded {
        dimensions,
        bands,
        pixels,
        indexed,
    } = decoded;
    VipsImage::new_from_owned_u8(pixels, dimensions[0], dimensions[1], bands)
        .and_then(|image| {
            image.copy_with_opts(VOption::new().set(
                "interpretation",
                if bands <= 2 {
                    Interpretation::BW
                } else {
                    Interpretation::Srgb
                } as i32,
            ))
        })
        .and_then(|mut image| {
            if indexed {
                image.set_int("palette", 1)?;
                image.set_int("bits-per-sample", 8)?;
            }
            Ok(image)
        })
        .map_err(|_| "native PNG raster import failed")
}

#[cfg(test)]
#[path = "png_decode_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "png_palette_decode_tests.rs"]
mod palette_tests;
