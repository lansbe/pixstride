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
    // RGBA-to-JPEG may be resized during import. The header must describe the
    // original image in that case, for source accounting and response metadata.
    if data.get(24) != Some(&8)
        || (data.get(25) == Some(&6) && r.format == Some(OutputFormat::Jpeg))
    {
        return Ok(None);
    }
    if data.get(25) == Some(&2) {
        if let Some(image) = super::png_rgb_runs::try_load(data, r)? {
            return Ok(Some(image));
        }
    }
    if data.get(25) == Some(&6) {
        if let Some(image) = super::png_spans::try_load(data, r)? {
            return Ok(Some(image));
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
mod tests {
    use super::*;
    use crate::{
        request::{self, Config},
        Buffer, Image,
    };

    fn sample() -> Vec<u8> {
        let mut pixels = Buffer::new(8).unwrap();
        pixels
            .as_mut_slice()
            .copy_from_slice(&[255, 0, 0, 128, 2, 3, 4, 0]);
        crate::png_encode::encode(&Image {
            width: 2,
            height: 1,
            pixels,
        })
        .unwrap()
        .as_slice()
        .to_vec()
    }

    #[test]
    fn decoding_rejects_wrong_adler_even_with_valid_idat_crc_and_late_bad_crc() {
        let source = sample();
        let mut corrupt = source.clone();
        let end = 41 + u32::from_be_bytes(corrupt[33..37].try_into().unwrap()) as usize;
        corrupt[end - 1] ^= 1;
        let crc = crc32fast::hash(&corrupt[37..end]);
        corrupt[end..end + 4].copy_from_slice(&crc.to_be_bytes());
        assert!(decode(&corrupt, &request()).is_err(), "unchecked Adler32");
        let mut late = source[..source.len() - 12].to_vec();
        late.extend_from_slice(&3u32.to_be_bytes());
        late.extend_from_slice(b"tEXtk\0v");
        late.extend_from_slice(&0u32.to_be_bytes());
        late.extend_from_slice(&source[source.len() - 12..]);
        assert!(
            decode(&late, &request()).is_err(),
            "unchecked ancillary CRC"
        );
    }

    #[test]
    fn large_rgb_validates_split_payload_and_compacts_rows_exactly() {
        let (width, height) = (349, 257);
        let pixels: Vec<_> = (0..width * height * 3)
            .map(|i| (i / 7 + i / 31) as u8)
            .collect();
        let source = crate::png_encode::encode_pixels(width, height, &pixels, 3).unwrap();
        let idat = super::super::png_payload::bare_idat(&source)
            .unwrap()
            .unwrap();
        let compressed = super::super::png_payload::compressed(idat).unwrap();
        let r = request();
        let wrap = |payload: &[u8]| {
            let mut source = source[..33].to_vec();
            for part in payload.chunks(payload.len().div_ceil(2)) {
                let at = source.len();
                source.resize(at + part.len() + 12, 0);
                crate::png::write_chunk(&mut source, at, b"IDAT", part);
            }
            let at = source.len();
            source.resize(at + 12, 0);
            crate::png::write_chunk(&mut source, at, b"IEND", &[]);
            source
        };
        let split = wrap(&compressed);
        for png in [&source[..], &split] {
            let decoded = bare_raster(png, &r).unwrap().unwrap();
            assert_eq!(decoded.dimensions, [width as i32, height as i32]);
            assert_eq!(decoded.bands, 3);
            assert_eq!(decoded.pixels, pixels);
        }
        let mut bad = compressed.into_owned();
        *bad.last_mut().unwrap() ^= 1;
        assert!(bare_raster(&wrap(&bad), &r).is_err());
    }

    #[test]
    fn cropped_png_checks_source_budget_and_validates_discarded_rows() {
        super::super::engine::initialize().unwrap();
        let (width, height) = (1024, 512);
        let pixels = (0..width * height * 3)
            .map(|i| (i / 7) as u8)
            .collect::<Vec<_>>();
        let source = crate::png_encode::encode_pixels(width, height, &pixels[..], 3).unwrap();
        let mut request = request::parse(
            "/unsafe/c:63:37:nowe/plain/local:///fixture.png@png",
            &Config::unsafe_local(),
        )
        .unwrap();
        let result = crop_source(&source, &request).unwrap().unwrap();
        assert_eq!(result.origin, [1024, 512]);
        assert!(result.adjusted.as_ref().unwrap().1.options.crop.is_none());
        let bytes = super::super::raster::export(&result.image).unwrap();
        for row in 0..37 {
            assert_eq!(
                &bytes[row * 63 * 3..(row + 1) * 63 * 3],
                &pixels[row * width * 3..(row * width + 63) * 3]
            );
        }
        request.extra.max_frame_pixels = width * height - 1;
        assert!(crop_source(&source, &request).is_err());
        request.extra.max_frame_pixels = width * height;
        let mut corrupt = source.clone();
        let n = corrupt.len();
        corrupt[n - 1] ^= 1;
        assert!(crop_source(&corrupt, &request).is_err());
    }
    fn request() -> request::Request {
        request::parse(
            "/unsafe/plain/local:///fixture.png@png",
            &Config::unsafe_local(),
        )
        .unwrap()
    }

    #[test]
    fn decoding_preserves_straight_alpha_and_invisible_rgb() {
        let decoded = decode(&sample(), &request()).unwrap().unwrap();
        assert_eq!(decoded.dimensions, [2, 1]);
        assert_eq!(decoded.bands, 4);
        assert_eq!(decoded.pixels, [255, 0, 0, 128, 2, 3, 4, 0]);
    }

    #[test]
    fn static_header_reuse_respects_source_and_metadata_semantics() {
        super::super::engine::initialize().unwrap();
        let source = sample();
        let mut r = request();
        let header = static_source(&source, &r).unwrap().unwrap();
        assert_eq!((header.get_width(), header.get_height()), (2, 1));
        assert!(static_source(b"P6\n1 1\n255\nabc", &r).unwrap().is_none());
        let mut corrupt = source.clone();
        corrupt[29] ^= 1;
        assert!(static_source(&corrupt, &r).is_err());
        let mut annotated = source[..source.len() - 12].to_vec();
        let text = b"tEXtk\0v";
        annotated.extend_from_slice(&3u32.to_be_bytes());
        annotated.extend_from_slice(text);
        annotated.extend_from_slice(&crc32fast::hash(text).to_be_bytes());
        annotated.extend_from_slice(&source[source.len() - 12..]);
        assert!(static_source(&annotated, &r).unwrap().is_none());
        r.extra.raw = true;
        assert!(static_source(&source, &r).unwrap().is_none());
        r.extra.raw = false;
        r.extra.skip.push(request::OutputFormat::Png);
        assert!(static_source(&source, &r).unwrap().is_none());
    }

    #[test]
    fn resized_alpha_jpeg_validates_the_complete_original_before_downscaling() {
        super::super::engine::initialize().unwrap();
        let source = sample();
        let mut r = request::parse(
            "/unsafe/rs:fit:1:1/plain/local:///fixture.png@jpg",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (image, plan) = try_load(&source, &r).unwrap().unwrap();
        assert_eq!((image.get_width(), image.get_height()), (1, 1));
        assert_eq!(plan.unwrap().scale, [1.0; 2]);
        assert!(try_load(&source[..source.len() - 1], &r).is_err());
        let mut corrupt = source.clone();
        let end = 41 + u32::from_be_bytes(corrupt[33..37].try_into().unwrap()) as usize;
        corrupt[end - 1] ^= 1;
        let crc = crc32fast::hash(&corrupt[37..end]);
        corrupt[end..end + 4].copy_from_slice(&crc.to_be_bytes());
        assert!(try_load(&corrupt, &r).is_err());
        r.extra.max_source_pixels = 1;
        assert!(try_load(&source, &r).is_err());
    }

    #[test]
    fn rejects_crc_truncation_and_source_budget_without_dropping_metadata() {
        let source = sample();
        let mut bad = source.clone();
        let idat_len = u32::from_be_bytes(bad[33..37].try_into().unwrap()) as usize;
        bad[33 + 8 + idat_len] ^= 1;
        assert!(decode(&bad, &request()).is_err());
        assert!(decode(&source[..source.len() - 1], &request()).is_err());
        let mut r = request();
        r.extra.max_source_pixels = 1;
        assert!(decode(&source, &r).is_err());
        let mut r = request();
        r.strip_metadata = false;
        assert!(decode(&source, &r).unwrap().is_none());
        let mut r = request();
        r.strip_color_profile = false;
        assert!(decode(&source, &r).unwrap().is_none());
    }
}

#[cfg(test)]
#[path = "png_palette_decode_tests.rs"]
mod palette_tests;
