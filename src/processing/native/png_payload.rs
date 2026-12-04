//! Strict IDAT inflation for bounded, noninterlaced PNG rasters.
use crate::Error;
use libdeflate_sys as ffi;
use std::borrow::Cow;

pub(super) struct PlainStream<'a> {
    pub idat: &'a [u8],
    pub palette: Option<&'a [u8; 768]>,
}

pub(super) fn bare_idat(source: &[u8]) -> Result<Option<&[u8]>, Error> {
    Ok(plain_stream(source, false)?.map(|stream| stream.idat))
}

pub(super) fn plain_stream(source: &[u8], indexed: bool) -> Result<Option<PlainStream<'_>>, Error> {
    let mut pos = 8;
    let mut palette = None;
    let mut start = None;
    loop {
        let header = source.get(pos..pos + 8).ok_or("truncated PNG chunk")?;
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let end = pos
            .checked_add(length)
            .and_then(|x| x.checked_add(12))
            .filter(|&x| x <= source.len())
            .ok_or("truncated PNG chunk")?;
        let kind = &header[4..8];
        match kind {
            b"IHDR" if pos == 8 && length == 13 => (),
            b"PLTE" if indexed && pos == 33 && length == 768 => {
                palette = Some(source[pos + 8..end - 4].try_into().unwrap());
            }
            b"IDAT" if indexed == palette.is_some() => {
                start.get_or_insert(pos);
            }
            b"IEND" if start.is_some() && length == 0 && end == source.len() => (),
            _ => return Ok(None),
        }
        if crc32fast::hash(&source[pos + 4..end - 4])
            != u32::from_be_bytes(source[end - 4..end].try_into().unwrap())
        {
            return Err("invalid PNG chunk checksum");
        }
        if kind == b"IEND" {
            return Ok(start.map(|at| PlainStream {
                idat: &source[at..pos],
                palette,
            }));
        }
        pos = end;
    }
}

// bare_idat already bounded every chunk and verified all CRCs. Borrow the
// usual single payload. Only split IDAT streams require a contiguous copy.
pub(super) fn compressed(chunks: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    let first = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
    let compressed = if chunks.len() == first + 12 {
        Cow::Borrowed(&chunks[8..8 + first])
    } else {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(chunks.len())
            .map_err(|_| "PNG IDAT allocation failed")?;
        let mut rest = chunks;
        while !rest.is_empty() {
            let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
            bytes.extend_from_slice(&rest[8..8 + length]);
            rest = &rest[length + 12..];
        }
        Cow::Owned(bytes)
    };
    Ok(compressed)
}

pub(super) fn filtered(compressed: &[u8], size: usize) -> Result<Vec<u8>, Error> {
    let mut raw = Vec::<u8>::new();
    raw.try_reserve_exact(size)
        .map_err(|_| "PNG raster allocation failed")?;
    let (mut used, mut written) = (0, 0);
    // SAFETY: the input is live and immutable. The exclusive destination contains
    // room for size bytes. libdeflate reports consumed and initialized lengths.
    // The owning decompressor is released exactly once after this synchronous call.
    unsafe {
        let decoder = ffi::libdeflate_alloc_decompressor();
        if decoder.is_null() {
            return Err("PNG inflater allocation failed");
        }
        let status = ffi::libdeflate_zlib_decompress_ex(
            decoder,
            compressed.as_ptr().cast(),
            compressed.len(),
            raw.as_mut_ptr().cast(),
            size,
            &mut used,
            &mut written,
        );
        ffi::libdeflate_free_decompressor(decoder);
        if status != ffi::libdeflate_result_LIBDEFLATE_SUCCESS
            || written != size
            || used != compressed.len()
        {
            return Err("invalid PNG zlib stream");
        }
        raw.set_len(written);
    }
    Ok(raw)
}

/// Inflate complete scanlines in bounded strips. The consumer can retain a
/// previous row (or part of one) in the leading scratch bytes across calls.
pub(super) fn inflate_strips(
    input: &[u8],
    height: usize,
    row: usize,
    carry: usize,
    mut consume: impl FnMut(usize, usize, &mut [u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    use flate2::{Decompress, FlushDecompress, Status};
    let batch = (128 * 1024 / row).clamp(1, height);
    let mut rows = vec![0; carry + batch * row];
    let mut decoder = Decompress::new(true);
    let mut status = Status::Ok;
    for y in (0..height).step_by(batch) {
        let count = batch.min(height - y);
        let end = carry + count * row;
        let mut offset = carry;
        while offset < end {
            let start = decoder.total_out();
            let consumed = decoder.total_in();
            status = decoder
                .decompress(
                    &input[consumed as usize..],
                    &mut rows[offset..end],
                    FlushDecompress::None,
                )
                .map_err(|_| "invalid PNG zlib stream")?;
            let wrote = (decoder.total_out() - start) as usize;
            offset += wrote;
            if (wrote == 0 && consumed == decoder.total_in())
                || (status == Status::StreamEnd && offset != end)
            {
                return Err("short PNG zlib stream");
            }
        }
        consume(y, count, &mut rows[..end])?;
    }
    if status != Status::StreamEnd {
        status = decoder
            .decompress(
                &input[decoder.total_in() as usize..],
                &mut [0u8; 1],
                FlushDecompress::Finish,
            )
            .map_err(|_| "invalid PNG final checksum")?;
    }
    if status != Status::StreamEnd
        || decoder.total_in() as usize != input.len()
        || decoder.total_out() as usize != row * height
    {
        return Err("invalid PNG zlib length");
    }
    Ok(())
}
