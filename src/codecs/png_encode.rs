//! Lossless gray/gray-alpha/RGB/RGBA PNG encoding with adaptive filters and the
//! bounded libdeflate zlib encoder.
//!
//! Packed eight-bit samples retain their grayscale or RGB representation.
//! An alpha channel is omitted only when every sample is opaque.

use crate::{deflate_encode, Buffer, Error, Image, MAX_FILE, MAX_PIXELS};
#[cfg(test)]
mod raw_tests;
#[cfg(target_arch = "x86_64")]
mod x86;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_DIMENSION: usize = 100_000;

fn write_chunk(output: &mut [u8], pos: usize, kind: &[u8; 4], data: &[u8]) -> usize {
    output[pos..pos + 4].copy_from_slice(&(data.len() as u32).to_be_bytes());
    output[pos + 4..pos + 8].copy_from_slice(kind);
    output[pos + 8..pos + 8 + data.len()].copy_from_slice(data);
    let crc = crate::png::crc32(&output[pos + 4..pos + 8 + data.len()]);
    output[pos + 8 + data.len()..pos + 12 + data.len()].copy_from_slice(&crc.to_be_bytes());
    pos + 12 + data.len()
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (i32::from(a), i32::from(b), i32::from(c));
    let p = a + b - c;
    let da = (p - a).abs();
    let db = (p - b).abs();
    let dc = (p - c).abs();
    if da <= db && da <= dc {
        a as u8
    } else if db <= dc {
        b as u8
    } else {
        c as u8
    }
}

#[inline]
fn filtered(kind: usize, x: u8, a: u8, b: u8, c: u8) -> u8 {
    match kind {
        0 => x,
        1 => x.wrapping_sub(a),
        2 => x.wrapping_sub(b),
        3 => x.wrapping_sub(((u16::from(a) + u16::from(b)) / 2) as u8),
        4 => x.wrapping_sub(paeth(a, b, c)),
        _ => unreachable!(),
    }
}

#[cfg(any(
    test,
    not(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))
))]
fn score_filters_scalar(current: &[u8], previous: &[u8], channels: usize) -> [u64; 5] {
    let mut scores = [0u64; 5];
    for i in 0..current.len() {
        let a = if i >= channels {
            current[i - channels]
        } else {
            0
        };
        let b = previous[i];
        let c = if i >= channels {
            previous[i - channels]
        } else {
            0
        };
        for (kind, score) in scores.iter_mut().enumerate() {
            let value = u16::from(filtered(kind, current[i], a, b, c));
            *score += u64::from(value.min(256 - value));
        }
    }
    scores
}

// The 8-bit inputs give p in -255..510 and differences in -510..510,
// which fit exactly in signed 16-bit lanes. Tie order matches scalar Paeth.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[inline(always)]
unsafe fn paeth_lanes(
    a: core::arch::aarch64::uint8x8_t,
    b: core::arch::aarch64::uint8x8_t,
    c: core::arch::aarch64::uint8x8_t,
) -> core::arch::aarch64::uint8x8_t {
    use core::arch::aarch64::*;
    let a = vreinterpretq_s16_u16(vmovl_u8(a));
    let b = vreinterpretq_s16_u16(vmovl_u8(b));
    let c = vreinterpretq_s16_u16(vmovl_u8(c));
    let p = vsubq_s16(vaddq_s16(a, b), c);
    let da = vabdq_s16(p, a);
    let db = vabdq_s16(p, b);
    let dc = vabdq_s16(p, c);
    let choose_a = vandq_u16(vcleq_s16(da, db), vcleq_s16(da, dc));
    let choose_b = vcleq_s16(db, dc);
    vmovn_u16(vreinterpretq_u16_s16(vbslq_s16(
        choose_a,
        a,
        vbslq_s16(choose_b, b, c),
    )))
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[inline(always)]
unsafe fn paeth16(
    a: core::arch::aarch64::uint8x16_t,
    b: core::arch::aarch64::uint8x16_t,
    c: core::arch::aarch64::uint8x16_t,
) -> core::arch::aarch64::uint8x16_t {
    use core::arch::aarch64::*;
    vcombine_u8(
        paeth_lanes(vget_low_u8(a), vget_low_u8(b), vget_low_u8(c)),
        paeth_lanes(vget_high_u8(a), vget_high_u8(b), vget_high_u8(c)),
    )
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
fn score_filters(current: &[u8], previous: &[u8], channels: usize) -> [u64; 5] {
    use core::arch::aarch64::*;
    debug_assert_eq!(current.len(), previous.len());
    let mut scores = [0u64; 5];
    let mut i = 0usize;
    // The first pixel has no left or upper-left neighbour.
    while i < channels.min(current.len()) {
        for (kind, score) in scores.iter_mut().enumerate() {
            let v = u16::from(filtered(kind, current[i], 0, previous[i], 0));
            *score += u64::from(v.min(256 - v));
        }
        i += 1;
    }
    // SAFETY: every vector load is inside both equally-sized slices; the
    // shifted neighbours start at i - channels and are in bounds as well.
    unsafe {
        let mut sums = [vdupq_n_u16(0); 5];
        let mut blocks = 0usize;
        while i + 16 <= current.len() {
            let x = vld1q_u8(current.as_ptr().add(i));
            let a = vld1q_u8(current.as_ptr().add(i - channels));
            let b = vld1q_u8(previous.as_ptr().add(i));
            let c = vld1q_u8(previous.as_ptr().add(i - channels));
            let residuals = [
                x,
                vsubq_u8(x, a),
                vsubq_u8(x, b),
                vsubq_u8(x, vhaddq_u8(a, b)),
                vsubq_u8(x, paeth16(a, b, c)),
            ];
            for (kind, value) in residuals.into_iter().enumerate() {
                // -128 remains 0x80 and is interpreted as unsigned 128.
                let magnitude = vreinterpretq_u8_s8(vabsq_s8(vreinterpretq_s8_u8(value)));
                sums[kind] = vpadalq_u8(sums[kind], magnitude);
            }
            i += 16;
            blocks += 1;
            if blocks == 255 {
                // Each lane receives at most 256 per block, so 255 blocks
                // are bounded by 65 280, below the u16 overflow boundary.
                for kind in 0..5 {
                    scores[kind] += u64::from(vaddlvq_u16(sums[kind]));
                    sums[kind] = vdupq_n_u16(0);
                }
                blocks = 0;
            }
        }
        for kind in 0..5 {
            scores[kind] += u64::from(vaddlvq_u16(sums[kind]));
        }
    }
    while i < current.len() {
        let (a, b, c) = (current[i - channels], previous[i], previous[i - channels]);
        for (kind, score) in scores.iter_mut().enumerate() {
            let v = u16::from(filtered(kind, current[i], a, b, c));
            *score += u64::from(v.min(256 - v));
        }
        i += 1;
    }
    scores
}

#[cfg(target_arch = "x86_64")]
fn score_filters(current: &[u8], previous: &[u8], channels: usize) -> [u64; 5] {
    x86::scores(current, previous, channels)
}

#[cfg(not(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_feature = "neon")
)))]
fn score_filters(current: &[u8], previous: &[u8], channels: usize) -> [u64; 5] {
    score_filters_scalar(current, previous, channels)
}

fn append_filtered(
    raw: &mut Vec<u8>,
    current: &[u8],
    previous: &[u8],
    channels: usize,
    kind: usize,
) {
    if kind == 0 {
        raw.extend_from_slice(current);
        return;
    }
    let mut i = 0usize;
    while i < channels.min(current.len()) {
        raw.push(filtered(kind, current[i], 0, previous[i], 0));
        i += 1;
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        use core::arch::aarch64::*;
        while i + 16 <= current.len() {
            let x = vld1q_u8(current.as_ptr().add(i));
            let a = vld1q_u8(current.as_ptr().add(i - channels));
            let b = vld1q_u8(previous.as_ptr().add(i));
            let c = vld1q_u8(previous.as_ptr().add(i - channels));
            let prediction = match kind {
                1 => a,
                2 => b,
                3 => vhaddq_u8(a, b),
                4 => paeth16(a, b, c),
                _ => unreachable!(),
            };
            let mut bytes = [0u8; 16];
            vst1q_u8(bytes.as_mut_ptr(), vsubq_u8(x, prediction));
            raw.extend_from_slice(&bytes);
            i += 16;
        }
    }
    while i < current.len() {
        #[cfg(target_arch = "x86_64")]
        if i + 16 <= current.len() {
            i = x86::append(raw, current, previous, channels, kind, i);
            continue;
        }
        raw.push(filtered(
            kind,
            current[i],
            current[i - channels],
            previous[i],
            previous[i - channels],
        ));
        i += 1;
    }
}

fn zeros(size: usize) -> Result<Vec<u8>, Error> {
    let mut row = Vec::new();
    row.try_reserve_exact(size)
        .map_err(|_| "PNG: allocation failed")?;
    row.resize(size, 0);
    Ok(row)
}

/// Inspect alpha in bounded groups without changing the first non-opaque
/// decision. Input length was checked against complete gray-alpha or RGBA pixels.
pub(crate) fn all_opaque(input: &[u8], channels: usize) -> bool {
    if channels == 2 {
        return input.as_chunks::<2>().0.iter().all(|pixel| pixel[1] == 255);
    }
    #[cfg_attr(not(target_arch = "aarch64"), allow(unused_mut))]
    let mut at = 0usize;
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        use core::arch::aarch64::{vld4q_u8, vminvq_u8};
        while at + 64 <= input.len() {
            // SAFETY: the guard covers sixteen complete RGBA pixels.
            if vminvq_u8(vld4q_u8(input.as_ptr().add(at)).3) != 255 {
                return false;
            }
            at += 64;
        }
    }
    input[at..]
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| pixel[3] == 255)
}

/// Produce the same packed RGB bytes from a validated RGBA row.
fn opaque_rgb_row(row: &[u8], rgb: &mut [u8]) {
    debug_assert_eq!(row.len() / 4 * 3, rgb.len());
    #[cfg_attr(not(target_arch = "aarch64"), allow(unused_mut))]
    let mut src = 0usize;
    #[cfg_attr(not(target_arch = "aarch64"), allow(unused_mut))]
    let mut dst = 0usize;
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        use core::arch::aarch64::{uint8x16x3_t, vld4q_u8, vst3q_u8};
        while src + 64 <= row.len() {
            // SAFETY: each load covers sixteen complete input pixels and
            // each store covers the corresponding sixteen RGB pixels.
            let rgba = vld4q_u8(row.as_ptr().add(src));
            vst3q_u8(
                rgb.as_mut_ptr().add(dst),
                uint8x16x3_t(rgba.0, rgba.1, rgba.2),
            );
            src += 64;
            dst += 48;
        }
    }
    for (pixel, dest) in row[src..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rgb[dst..].chunks_exact_mut(3))
    {
        dest.copy_from_slice(&pixel[..3]);
    }
}

#[inline]
fn append_best_row(raw: &mut Vec<u8>, current: &[u8], previous: &[u8], channels: usize) {
    // Keep the original strict comparison and therefore the same tie order.
    // Repeated scanlines have zero Up residuals. None wins the existing tie
    // on all-zero rows; every other repeated row selects Up.
    if current == previous {
        raw.push(if current.iter().all(|&v| v == 0) {
            0
        } else {
            2
        });
        raw.resize(raw.len() + current.len(), 0);
        return;
    }
    let scores = score_filters(current, previous, channels);
    let mut best = 0;
    for kind in 1..5 {
        if scores[kind] < scores[best] {
            best = kind;
        }
    }
    raw.push(best as u8);
    append_filtered(raw, current, previous, channels, best);
}

/// Produce a valid, lossless PNG with bounded libdeflate compression.
pub fn encode(image: &Image) -> Result<Buffer, Error> {
    let bytes = encode_pixels(image.width, image.height, image.pixels.as_slice(), 4)?;
    let mut aligned = Buffer::new(bytes.len())?;
    aligned.as_mut_slice().copy_from_slice(&bytes);
    Ok(aligned)
}

pub(crate) fn encode_pixels(
    width: usize,
    height: usize,
    source: impl AsRef<[u8]>,
    source_channels: usize,
) -> Result<Vec<u8>, Error> {
    encode_source(width, height, source, source_channels, false)
}

/// A raster that its holder alone owns, in ordinary process memory, and that
/// nothing reads after it is handed to [`encode_released`].
#[cfg(any(feature = "native-codecs", test))]
pub(crate) trait Released: AsRef<[u8]> {}

/// As [`encode_pixels`], for a raster this call may consume: the pages of
/// rows already filtered are given back to the system during the pass, so
/// the raster and its filtered copy are never resident together.
#[cfg(any(feature = "native-codecs", test))]
pub(crate) fn encode_released(
    width: usize,
    height: usize,
    source: impl Released,
    source_channels: usize,
) -> Result<Vec<u8>, Error> {
    encode_source(width, height, source, source_channels, true)
}

/// Give the whole pages inside `base[from..to]` back to the system and
/// return the offset up to which they were. Their content is lost.
///
/// # Safety
/// The range lies in one live allocation of ordinary process memory that its
/// holder owns alone, and no reference covers it now or reads it later.
unsafe fn discard(base: *const u8, from: usize, to: usize) -> usize {
    #[cfg(target_os = "linux")]
    {
        let page = usize::try_from(libc::sysconf(libc::_SC_PAGESIZE)).unwrap_or(0);
        if !page.is_power_of_two() {
            return from;
        }
        let address = base as usize;
        let begin = (address + from).next_multiple_of(page);
        let end = (address + to) & !(page - 1);
        if end > begin {
            libc::madvise(begin as *mut libc::c_void, end - begin, libc::MADV_DONTNEED);
            return end - address;
        }
    }
    let _ = (base, to);
    from
}

fn encode_source(
    width: usize,
    height: usize,
    source: impl AsRef<[u8]>,
    source_channels: usize,
    release: bool,
) -> Result<Vec<u8>, Error> {
    let input = source.as_ref();
    if !matches!(source_channels, 1..=4) {
        return Err("PNG: unsupported input channels");
    }
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || width.checked_mul(height).ok_or("PNG: size too large")? > MAX_PIXELS
    {
        return Err("PNG: dimensions out of bounds");
    }
    let input_stride = width
        .checked_mul(source_channels)
        .ok_or("PNG: size too large")?;
    let input_len = input_stride
        .checked_mul(height)
        .ok_or("PNG: size too large")?;
    if input.len() != input_len {
        return Err("PNG: inconsistent pixels");
    }
    let alpha = source_channels == 2 || source_channels == 4;
    let opaque = !alpha || all_opaque(input, source_channels);
    let channels = source_channels - usize::from(alpha && opaque);
    let stride = width.checked_mul(channels).ok_or("PNG: size too large")?;
    let raw_len = stride
        .checked_add(1)
        .and_then(|n| n.checked_mul(height))
        .ok_or("PNG: size too large")?;
    if raw_len > MAX_FILE {
        return Err("PNG: data too large");
    }
    let mut raw = Vec::new();
    raw.try_reserve_exact(raw_len)
        .map_err(|_| "PNG: allocation failed")?;
    let mut previous = zeros(stride)?;
    // Rows are read through the pointer from here on: no reference to the
    // raster is held across a release of its finished rows.
    let base = input.as_ptr();
    // SAFETY: the raster holds `height` rows of `input_stride` bytes and
    // `source` keeps it alive; a row is requested before it is released.
    let row_at =
        |y: usize| unsafe { std::slice::from_raw_parts(base.add(y * input_stride), input_stride) };
    // Row `y` is read once more, as the row above `y + 1`. Everything before
    // it is finished; give it back a megabyte at a time.
    let mut released = 0;
    let mut finished = |y: usize| {
        let done = y * input_stride;
        if release && done - released >= 1 << 20 {
            // SAFETY: `Released` vouches for the allocation; the only slices
            // alive start at row `y` or later.
            released = unsafe { discard(base, released, done) };
        }
    };
    if source_channels == channels {
        for y in 0..height {
            let above = if y == 0 {
                previous.as_slice()
            } else {
                row_at(y - 1)
            };
            append_best_row(&mut raw, row_at(y), above, channels);
            finished(y);
        }
    } else if opaque {
        let mut current = zeros(stride)?;
        for y in 0..height {
            let row = row_at(y);
            if source_channels == 2 {
                for (pixel, value) in row.as_chunks::<2>().0.iter().zip(&mut current) {
                    *value = pixel[0];
                }
            } else {
                opaque_rgb_row(row, &mut current);
            }
            append_best_row(&mut raw, &current, &previous, channels);
            std::mem::swap(&mut current, &mut previous);
            finished(y);
        }
    } else {
        for y in 0..height {
            let row = row_at(y);
            let above = if y == 0 {
                previous.as_slice()
            } else {
                row_at(y - 1)
            };
            append_best_row(&mut raw, row, above, channels);
            finished(y);
        }
    }
    debug_assert_eq!(raw.len(), raw_len);
    drop(previous);
    // An owned raster is no longer needed after filtering; release it before
    // the compressor allocates its output/workspace. Borrowed callers retain it.
    drop(source);
    // Write IDAT directly into the final allocation. The header is 41 bytes
    // through the chunk type, followed by the stream, its CRC and IEND.
    let mut out = zeros(41)?;
    out[..8].copy_from_slice(SIGNATURE);
    let mut header = [0u8; 13];
    header[..4].copy_from_slice(&(width as u32).to_be_bytes());
    header[4..8].copy_from_slice(&(height as u32).to_be_bytes());
    header[8] = 8;
    header[9] = match channels {
        1 => 0,
        2 => 4,
        3 => 2,
        _ => 6,
    };
    write_chunk(&mut out, 8, b"IHDR", &header);
    out[37..41].copy_from_slice(b"IDAT");
    deflate_encode::append_zlib(&raw, &mut out, MAX_FILE - 57, 16)?;
    drop(raw);
    let compressed_len = (out.len() - 41) as u32;
    out[33..37].copy_from_slice(&compressed_len.to_be_bytes());
    let crc = crate::png::crc32(&out[37..]);
    out.extend_from_slice(&crc.to_be_bytes());
    let end = out.len();
    out.resize(end + 12, 0);
    write_chunk(&mut out, end, b"IEND", &[]);
    out.shrink_to_fit();
    Ok(out)
}

#[cfg(test)]
mod released_tests {
    use super::*;

    impl Released for Vec<u8> {}

    #[test]
    fn a_consumed_raster_encodes_to_the_same_file_in_every_layout() {
        // Tall enough for several megabytes, so finished rows are given back.
        let (width, height) = (1024usize, 1400usize);
        for channels in 1..=4 {
            for opaque in [true, false] {
                let alpha = channels == 2 || channels == 4;
                let pixels: Vec<u8> = (0..width * height * channels)
                    .map(|i| {
                        if alpha && opaque && i % channels == channels - 1 {
                            255
                        } else {
                            (i * 7 + i / 1021 + i / (width * channels) * 3) as u8
                        }
                    })
                    .collect();
                let kept = encode_pixels(width, height, &pixels, channels).unwrap();
                let consumed = encode_released(width, height, pixels, channels).unwrap();
                assert!(kept == consumed, "{channels} channels, opaque {opaque}");
            }
        }
    }
}

#[cfg(test)]
mod lane_tests;
