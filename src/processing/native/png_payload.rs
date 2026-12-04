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
