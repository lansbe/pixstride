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
    consume: impl FnMut(usize, usize, &mut [u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    inflate_rows(input, height, None, row, carry, consume)
}

/// As [`inflate_strips`]. `passed` is for a stream whose identical bytes
/// already passed in full: it holds the rows still wanted. The read ends after
/// the strip with the last of them, and the checksum is not computed again.
pub(super) fn inflate_rows(
    input: &[u8],
    height: usize,
    passed: Option<usize>,
    row: usize,
    carry: usize,
    mut consume: impl FnMut(usize, usize, &mut [u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    use flate2::{Decompress, FlushDecompress, Status};
    let batch = (128 * 1024 / row).clamp(1, height);
    let mut rows = vec![0; carry + batch * row];
    // The four standard 32-KiB zlib headers differ only in their compression
    // hint. For these streams, verify the trailer over untouched strip bytes
    // with libdeflate. Other window sizes and dictionaries keep wrapper parsing.
    let standard =
        input.len() >= 6 && input[0] == 0x78 && matches!(input[1], 0x01 | 0x5e | 0x9c | 0xda);
    let (input, checksum) = if standard {
        let (deflate, trailer) = input[2..].split_last_chunk::<4>().unwrap();
        (deflate, Some(u32::from_be_bytes(*trailer)))
    } else {
        (input, None)
    };
    let needed = passed.unwrap_or(height);
    let checksum = checksum.filter(|_| passed.is_none());
    let mut adler = 1;
    let mut decoder = Decompress::new(!standard);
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
        if checksum.is_some() {
            let filtered = &rows[carry..end];
            // SAFETY: the decoder initialized the complete strip above.
            adler =
                unsafe { ffi::libdeflate_adler32(adler, filtered.as_ptr().cast(), filtered.len()) };
        }
        consume(y, count, &mut rows[..end])?;
        if y + count >= needed && y + count < height {
            return Ok(());
        }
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
    if checksum.is_some_and(|expected| expected != adler) {
        return Err("invalid PNG final checksum");
    }
    Ok(())
}

/// Validate all block boundaries before overwriting any input. A stream can
/// switch from stored to compressed blocks at any boundary.
fn stored_checksum(stream: &[u8], size: usize) -> Option<u32> {
    let header: [u8; 2] = stream.get(..2)?.try_into().ok()?;
    if header[0] & 15 != 8
        || header[0] >> 4 > 7
        || header[1] & 32 != 0
        || !u16::from_be_bytes(header).is_multiple_of(31)
    {
        return None;
    }
    let mut rest = &stream[2..];
    let mut remaining = size;
    loop {
        let &[flags, lo, hi, nlo, nhi] = rest.first_chunk::<5>()?;
        let len = u16::from_le_bytes([lo, hi]);
        if flags & 6 != 0 || len != !u16::from_le_bytes([nlo, nhi]) {
            return None;
        }
        remaining = remaining.checked_sub(usize::from(len))?;
        rest = rest.get(5 + usize::from(len)..)?;
        if flags & 1 != 0 {
            return (remaining == 0).then_some(u32::from_be_bytes(rest.try_into().ok()?));
        }
    }
}

pub(super) fn into_filtered(mut stream: Vec<u8>, size: usize) -> Result<Vec<u8>, Error> {
    let Some(expected) = stored_checksum(&stream, size) else {
        return filtered(&stream, size);
    };
    let mut source = 2;
    let mut dest = 0;
    // stored_checksum has validated all blocks up to the four-byte Adler-32.
    while source < stream.len() - 4 {
        let len = usize::from(u16::from_le_bytes([stream[source + 1], stream[source + 2]]));
        stream.copy_within(source + 5..source + 5 + len, dest);
        source += 5 + len;
        dest += len;
    }
    stream.truncate(dest);
    // SAFETY: libdeflate reads exactly the initialized, immutable scanline bytes.
    let checksum = unsafe { ffi::libdeflate_adler32(1, stream.as_ptr().cast(), stream.len()) };
    if checksum != expected {
        return Err("invalid PNG zlib checksum");
    }
    Ok(stream)
}

#[cfg(test)]
mod stored_tests {
    use super::*;

    #[test]
    fn strip_checksum_precedes_row_edits_and_covers_the_entire_stream() {
        let (row, height, carry) = (461usize, 809usize, 11usize);
        let source: Vec<u8> = (0..row * height)
            .map(|n| (n / row * 17 + n % row * 13) as u8)
            .collect();
        let packed = crate::deflate_encode::compress(&source).unwrap();
        let inspect = |bytes: &[u8]| {
            inflate_strips(bytes, height, row, carry, |y, count, buf| {
                assert_eq!(&buf[carry..], &source[y * row..(y + count) * row]);
                if y != 0 {
                    assert_eq!(&buf[..carry], &[0x7d; 11]);
                }
                buf.fill(0x7d);
                Ok(())
            })
        };
        assert!(inspect(&packed).is_ok());
        let mut bad = packed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(inspect(&bad).is_err());
        for n in [1, 4, 6] {
            assert!(inspect(&packed[..packed.len() - n]).is_err());
        }
        let mut extra = packed.clone();
        extra.insert(extra.len() - 4, 0);
        assert!(inspect(&extra).is_err());
        // A stored block is valid for every allowed window size.
        for cmf in [0x08u8, 0x38, 0x78] {
            let hint = ((31 - ((cmf as u16) << 8) % 31) % 31) as u8;
            let bytes = [
                cmf, hint, 1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c', 2, 0x4d, 1, 0x27,
            ];
            inflate_strips(&bytes, 1, 3, 0, |_, _, buf| {
                assert_eq!(buf, b"abc");
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn reuses_stored_blocks_and_validates_extent_and_checksum() {
        // The empty first block has nonzero alignment padding. The final
        // block carries "abc", whose zlib Adler-32 is 0x024d0127.
        let bytes = vec![
            0x78, 0x01, 0xf8, 0, 0, 0xff, 0xff, 1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c', 2, 0x4d, 1,
            0x27,
        ];
        let source = bytes.clone();
        let ptr = source.as_ptr();
        let output = into_filtered(source, 3).unwrap();
        assert_eq!(output, b"abc");
        assert_eq!(ptr, output.as_ptr());
        for size in [2, 4] {
            assert!(into_filtered(bytes.clone(), size).is_err());
        }
        for index in [1, 5, 10, 18] {
            let mut bad = bytes.clone();
            bad[index] ^= 1;
            assert!(into_filtered(bad, 3).is_err());
        }
        for len in 0..bytes.len() {
            assert!(into_filtered(bytes[..len].to_vec(), 3).is_err());
        }
        let mut trailing = bytes;
        trailing.push(0);
        assert!(into_filtered(trailing, 3).is_err());
    }

    #[test]
    fn mixed_stored_and_fixed_blocks_use_full_decoder() {
        let bytes = vec![
            0x78, 0x01, 0, 0, 0, 0xff, 0xff, 0x4b, 0x4c, 0x4a, 0x06, 0, 2, 0x4d, 1, 0x27,
        ];
        assert_eq!(stored_checksum(&bytes, 3), None);
        assert_eq!(into_filtered(bytes, 3).unwrap(), b"abc");
    }
}
