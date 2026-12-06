//! Expand bounded, contiguous grayscale or RGB TIFF strips in the source buffer.
use crate::{
    request::{OutputFormat, Request},
    Error,
};
use libdeflate_sys as ffi;
use libvips::{
    enums::Interpretation,
    voption::{Setter, VOption},
    VipsImage,
};
use std::{ops::Range, ptr::NonNull};

#[derive(Copy, Clone)]
struct Values<'a> {
    bytes: &'a [u8],
    width: usize,
    le: bool,
}
impl Values<'_> {
    fn get(&self, i: usize) -> Option<usize> {
        let at = i.checked_mul(self.width)?;
        let bytes = self.bytes.get(at..at.checked_add(self.width)?)?;
        Some(match (self.width, self.le) {
            (2, true) => u16::from_le_bytes(bytes.try_into().ok()?) as usize,
            (2, false) => u16::from_be_bytes(bytes.try_into().ok()?) as usize,
            (4, true) => u32::from_le_bytes(bytes.try_into().ok()?) as usize,
            (4, false) => u32::from_be_bytes(bytes.try_into().ok()?) as usize,
            _ => return None,
        })
    }
    fn len(self) -> usize {
        self.bytes.len() / self.width
    }
    fn one(self) -> Option<usize> {
        (self.len() == 1).then(|| self.get(0)).flatten()
    }
}

struct Raster {
    width: usize,
    height: usize,
    bands: usize,
    rows: usize,
    deflate: bool,
    predictor: bool,
    strips: Vec<Range<usize>>,
}
fn parse(bytes: &[u8]) -> Option<Raster> {
    let le = match bytes.get(..4)? {
        b"II\x2a\x00" => true,
        b"MM\x00\x2a" => false,
        _ => return None,
    };
    let view = |at: usize, n: usize, width: usize| {
        Some(Values {
            bytes: bytes.get(at..at.checked_add(n.checked_mul(width)?)?)?,
            width,
            le,
        })
    };
    let at = view(4, 1, 4)?.get(0)?;
    let count = view(at, 1, 2)?.get(0)?;
    if at < 8 || count > 12 || view(at.checked_add(2 + count * 12)?, 1, 4)?.get(0)? != 0 {
        return None;
    }
    let tags = [256, 257, 258, 259, 262, 273, 277, 278, 279, 284, 317];
    let mut fields = [None; 11];
    for i in 0..count {
        let e = at + 2 + i * 12;
        let tag = view(e, 1, 2)?.get(0)?;
        let key = tags.iter().position(|n| *n == tag)?;
        if fields[key].is_some() {
            return None;
        }
        let width = match view(e + 2, 1, 2)?.get(0)? {
            3 => 2,
            4 => 4,
            _ => return None,
        };
        let n = view(e + 4, 1, 4)?.get(0)?;
        let source = if n.checked_mul(width)? <= 4 {
            e + 8
        } else {
            view(e + 8, 1, 4)?.get(0)?
        };
        fields[key] = Some(view(source, n, width)?);
    }
    let width = fields[0]?.one()?;
    let height = fields[1]?.one()?;
    if width == 0 || height == 0 || width > 100_000 || height > 100_000 {
        return None;
    }
    let bands = fields[6].map_or(Some(1), Values::one)?;
    let bits = fields[2]?;
    if !matches!((bands, fields[4]?.one()?), (1, 1) | (3, 2))
        || bits.len() != bands
        || !(0..bands).all(|n| bits.get(n) == Some(8))
        || fields[9].map_or(Some(1), Values::one)? != 1
    {
        return None;
    }
    let deflate = match fields[3].map_or(Some(1), Values::one)? {
        1 => false,
        8 | 32946 => true,
        _ => return None,
    };
    let predictor = match fields[10].map_or(Some(1), Values::one)? {
        1 => false,
        2 if deflate => true,
        _ => return None,
    };
    let rows = fields[7].map_or(Some(height), Values::one)?.min(height);
    if rows == 0 {
        return None;
    }
    let offsets = fields[5]?;
    let lengths = fields[8]?;
    let total = height.div_ceil(rows);
    if offsets.len() != total || lengths.len() != total {
        return None;
    }
    let mut strips = Vec::new();
    strips.try_reserve_exact(total).ok()?;
    let mut previous = 8;
    for i in 0..total {
        let lo = offsets.get(i)?;
        let hi = lo.checked_add(lengths.get(i)?)?;
        if lo < previous || hi <= lo || hi > bytes.len() {
            return None;
        }
        previous = hi;
        strips.push(lo..hi);
    }
    Some(Raster {
        width,
        height,
        bands,
        rows,
        deflate,
        predictor,
        strips,
    })
}

struct Inflater(NonNull<ffi::libdeflate_decompressor>);
impl Inflater {
    fn new() -> Result<Self, Error> {
        // SAFETY: the returned decoder is owned by this guard until Drop.
        NonNull::new(unsafe { ffi::libdeflate_alloc_decompressor() })
            .map(Self)
            .ok_or("TIFF inflater allocation failed")
    }
    fn bytes(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(), Error> {
        let (mut used, mut produced) = (0, 0);
        // SAFETY: the caller supplies separate, live source and destination slices.
        let status = unsafe {
            ffi::libdeflate_zlib_decompress_ex(
                self.0.as_ptr(),
                src.as_ptr().cast(),
                src.len(),
                dst.as_mut_ptr().cast(),
                dst.len(),
                &mut used,
                &mut produced,
            )
        };
        if status != ffi::libdeflate_result_LIBDEFLATE_SUCCESS
            || used != src.len()
            || produced != dst.len()
        {
            return Err("invalid TIFF compressed strip");
        }
        Ok(())
    }
}
impl Drop for Inflater {
    fn drop(&mut self) {
        unsafe { ffi::libdeflate_free_decompressor(self.0.as_ptr()) }
    }
}

pub(super) fn prepare(
    data: &mut Vec<u8>,
    r: &Request,
) -> Result<Option<super::engine::Prepared>, Error> {
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.raw
        || r.extra.skip.contains(&OutputFormat::Tiff)
        || r.extra.enforce_thumbnail
    {
        return Ok(None);
    }
    let Some(t) = parse(data) else {
        return Ok(None);
    };
    super::engine::checked(t.width as i32, t.height as i32)?;
    let pixels = t.width * t.height;
    if pixels > r.extra.max_source_pixels.min(r.extra.max_frame_pixels) {
        return Err("native TIFF pixel budget exceeded");
    }
    let size = pixels * t.bands;
    if size > crate::MAX_FILE {
        return Ok(None);
    }
    let stride = t.width * t.bands;
    let strip = t.rows * stride;
    let origin = [t.width as i32, t.height as i32];
    if let Some(crop) = r.options.crop.filter(|_| {
        size >= 1024 * 1024
            && strip <= 2 * 1024 * 1024
            && r.effects.trim.is_none()
            && !r.extra.crop_smart
    }) {
        let ([left, top, width, height], selected) =
            super::geometry::stored_crop(origin, r, crop.gravity)?;
        if i64::from(selected[0]) * i64::from(selected[1]) <= pixels as i64 / 2 {
            let raster = cropped_strips(
                data,
                &t,
                left as usize,
                top as usize,
                width as usize,
                height as usize,
            )?;
            let image = import(raster, [width, height], t.bands)?;
            let plan = super::scale::Plan::new(selected[0], selected[1], r, false)?;
            let mut request = super::copy_worker_options(r, r.source.clone());
            request.options.crop = None;
            *data = Vec::new();
            return Ok(Some(super::engine::Prepared {
                image,
                origin,
                adjusted: Some((plan, request)),
            }));
        }
    }
    // Keep unread compressed bytes intact. Some layouts (including raw TIFF)
    // must move forward, and typical compressed strips expand backwards.
    let backward = (1..t.strips.len()).all(|i| i * strip >= t.strips[i - 1].end);
    if !backward && (1..t.strips.len()).any(|i| i * strip > t.strips[i].start) {
        return Ok(None);
    }
    if size > data.len() {
        data.try_reserve_exact(size - data.len())
            .map_err(|_| "TIFF raster allocation failed")?;
        data.resize(size, 0)
    }
    let threads = super::shared::decode_threads();
    if t.deflate && backward && threads > 1 && size >= PARALLEL && strip <= PARALLEL / 2 {
        inflate_pairs(&mut data[..size], &t, strip, PARALLEL)?;
        data.truncate(size);
        let image = import(std::mem::take(data), origin, t.bands)?;
        return Ok(Some(super::engine::Prepared {
            image,
            origin,
            adjusted: None,
        }));
    }
    let mut scratch = Vec::new();
    let mut dec = if t.deflate {
        Some(Inflater::new()?)
    } else {
        None
    };
    for index in 0..t.strips.len() {
        let i = if backward {
            t.strips.len() - index - 1
        } else {
            index
        };
        let src = &t.strips[i];
        let start = i * strip;
        let end = size.min(start + strip);
        let dst = start..end;
        if let Some(inflate) = dec.as_mut() {
            if src.end <= start {
                let (before, after) = data.split_at_mut(start);
                inflate.bytes(&before[src.clone()], &mut after[..end - start])?;
            } else if end <= src.start {
                let (before, after) = data.split_at_mut(src.start);
                inflate.bytes(&after[..src.len()], &mut before[dst.clone()])?;
            } else {
                scratch.clear();
                scratch
                    .try_reserve(src.len())
                    .map_err(|_| "TIFF strip allocation failed")?;
                scratch.extend_from_slice(&data[src.clone()]);
                inflate.bytes(&scratch, &mut data[dst.clone()])?;
            }
        } else if src.len() == end - start {
            data.copy_within(src.clone(), start)
        } else {
            return Err("invalid TIFF uncompressed strip");
        }
        if t.predictor {
            for row in data[dst].chunks_exact_mut(stride) {
                crate::png::undo_horizontal_prediction(row, t.bands)
            }
        }
    }
    data.truncate(size);
    let image = import(std::mem::take(data), origin, t.bands)?;
    Ok(Some(super::engine::Prepared {
        image,
        origin,
        adjusted: None,
    }))
}

/// Rasters from this size are inflated on two threads; a batch of compressed
/// strips of at most this size, or one strip, is set aside at a time.
const PARALLEL: usize = 4 * 1024 * 1024;

/// Expand compressed strips in place, last batch first, two strips at a time.
///
/// Every strip starts at or after the end of the compressed strip before it
/// (the caller checked), so the rows of a batch never reach compressed bytes
/// of earlier strips. The batch's own compressed bytes are copied aside
/// first, because its rows may cover them. Strips are independent streams:
/// the result is the one the serial loop produces.
fn inflate_pairs(data: &mut [u8], t: &Raster, strip: usize, batch: usize) -> Result<(), Error> {
    let stride = t.width * t.bands;
    let mut aside = Vec::new();
    let mut end = t.strips.len();
    while end > 0 {
        let mut begin = end - 1;
        while begin > 0 && t.strips[end - 1].end - t.strips[begin - 1].start <= batch {
            begin -= 1;
        }
        let from = t.strips[begin].start;
        let compressed = &data[from..t.strips[end - 1].end];
        aside.clear();
        aside
            .try_reserve(compressed.len())
            .map_err(|_| "TIFF strip allocation failed")?;
        aside.extend_from_slice(compressed);
        let rows = &mut data[begin * strip..];
        let (mut even, mut odd) = (Vec::new(), Vec::new());
        for (n, out) in rows.chunks_mut(strip).take(end - begin).enumerate() {
            if n % 2 == 0 { &mut even } else { &mut odd }.push((begin + n, out));
        }
        let aside = &aside;
        let expand = move |part: Vec<(usize, &mut [u8])>| -> Result<(), Error> {
            let mut inflater = Inflater::new()?;
            for (i, out) in part {
                let src = &t.strips[i];
                inflater.bytes(&aside[src.start - from..src.end - from], out)?;
                if t.predictor {
                    for row in out.chunks_exact_mut(stride) {
                        crate::png::undo_horizontal_prediction(row, t.bands)
                    }
                }
            }
            Ok(())
        };
        std::thread::scope(|scope| {
            let other = scope.spawn(move || expand(odd));
            let here = expand(even);
            let there = other
                .join()
                .map_err(|_| "TIFF strip expansion failed")
                .and_then(|result| result);
            here.and(there)
        })?;
        end = begin;
    }
    Ok(())
}

fn import(raster: Vec<u8>, dimensions: [i32; 2], bands: usize) -> Result<VipsImage, Error> {
    let space = if bands == 1 {
        Interpretation::BW
    } else {
        Interpretation::Srgb
    };
    VipsImage::new_from_owned_u8(raster, dimensions[0], dimensions[1], bands as i32)
        .and_then(|im| im.copy_with_opts(VOption::new().set("interpretation", space as i32)))
        .map_err(|_| "native TIFF strip import failed")
}

/// Validate the sizes and compressed payloads of every strip. Horizontal
/// prediction only needs reconstruction up to the right edge of visible rows.
/// Strips outside the crop are inflated only to judge the file; when they
/// hold at least an eighth of the rows and identical bytes passed before,
/// they are left alone.
fn cropped_strips(
    data: &[u8],
    t: &Raster,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, Error> {
    let stride = t.width * t.bands;
    let out_stride = width * t.bands;
    let mut output = Vec::new();
    output
        .try_reserve_exact(out_stride * height)
        .map_err(|_| "TIFF crop allocation failed")?;
    let mut decoder = if t.deflate {
        Some(Inflater::new()?)
    } else {
        None
    };
    let mut scratch = if t.deflate {
        vec![0; t.rows * stride]
    } else {
        Vec::new()
    };
    let right = (left + width) * t.bands;
    let total = t.strips.len();
    let touched = (top + height).div_ceil(t.rows).min(total) - (top / t.rows).min(total);
    let source_id =
        (t.deflate && (total - touched) * 8 >= total).then(|| super::verified::fingerprint(data));
    let verified = source_id.as_ref().is_some_and(super::verified::passed);
    for (i, src) in t.strips.iter().enumerate() {
        let start = i * t.rows;
        let count = t.rows.min(t.height - start);
        let len = count * stride;
        let kept =
            top.saturating_sub(start).min(count)..(top + height).saturating_sub(start).min(count);
        if verified && kept.is_empty() {
            continue;
        }
        let rows = if let Some(inflater) = &mut decoder {
            inflater.bytes(&data[src.clone()], &mut scratch[..len])?;
            if t.predictor {
                for y in kept.clone() {
                    crate::png::undo_horizontal_prediction(
                        &mut scratch[y * stride..y * stride + right],
                        t.bands,
                    );
                }
            }
            &scratch[..len]
        } else {
            if src.len() != len {
                return Err("invalid TIFF uncompressed strip");
            }
            &data[src.clone()]
        };
        for y in kept {
            let begin = y * stride;
            output.extend_from_slice(&rows[begin + left * t.bands..begin + right]);
        }
    }
    if let Some(source_id) = source_id.filter(|_| !verified) {
        super::verified::record(source_id);
    }
    Ok(output)
}

#[cfg(test)]
#[path = "tiff_strips_tests.rs"]
mod tests;
