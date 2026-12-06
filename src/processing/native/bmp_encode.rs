//! Native BMP preserves straight RGBA samples, including hidden RGB channels.
use crate::Error;
use libvips::{
    enums::{BandFormat, Interpretation},
    VipsImage,
};

// For large rasters the bounded libvips strip buffers cost less than a second
// full RGB(A) frame. Small images retain the lower-overhead packed export.
const STREAM_THRESHOLD: usize = 2 * 1024 * 1024;
pub(super) const ALPHA_OFFSET: usize = 14 + 124;

pub(super) fn save(image: &VipsImage) -> Result<Vec<u8>, Error> {
    if let Some(bytes) = super::bmp_gray::try_save(image)? {
        return Ok(bytes);
    }
    let image = image
        .colourspace(Interpretation::Srgb)
        .and_then(|i| i.cast(BandFormat::Uchar))
        .map_err(|_| "native BMP conversion failed")?;
    let (width, height) = (image.get_width() as usize, image.get_height() as usize);
    super::engine::checked(image.get_width(), image.get_height())?;
    if image.get_bands() == 3 {
        let stride = (width * 3 + 3) & !3;
        let length = 54 + stride * height;
        if length > crate::MAX_FILE {
            return Err("native output exceeds file limit");
        }
        if stride * height < STREAM_THRESHOLD {
            return crate::image::encode_bmp_rgb(width, height, &super::raster::export(&image)?);
        }
        let mut bytes = output_buffer(length)?;
        bytes[..54].copy_from_slice(&crate::image::bmp_header(width, height, length));
        write_strips(&image, &mut bytes[54..], stride)?;
        return Ok(bytes);
    }
    if image.get_bands() != 4 {
        return Err("unsupported native BMP bands");
    }
    let stride = width.checked_mul(4).ok_or("BMP row overflow")?;
    let raster = stride.checked_mul(height).ok_or("BMP size overflow")?;
    let length = raster
        .checked_add(ALPHA_OFFSET)
        .filter(|n| *n <= crate::MAX_FILE)
        .ok_or("native output exceeds limit")?;
    let mut bytes = output_buffer(length)?;
    alpha_header(&mut bytes, width, height);
    if raster >= STREAM_THRESHOLD {
        write_strips(&image, &mut bytes[ALPHA_OFFSET..], stride)?;
        return Ok(bytes);
    }
    let memory = super::raster::export(&image)?;
    for (input, output) in memory
        .chunks_exact(stride)
        .rev()
        .zip(bytes[ALPHA_OFFSET..].chunks_exact_mut(stride))
    {
        for (rgba, bgra) in input.chunks_exact(4).zip(output.chunks_exact_mut(4)) {
            bgra.copy_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);
        }
    }
    Ok(bytes)
}

/// The 138-byte header of a 32-bit BMP with an alpha mask, for a buffer
/// that holds the complete zeroed file.
pub(super) fn alpha_header(bytes: &mut [u8], width: usize, height: usize) {
    let length = bytes.len();
    let raster = length - ALPHA_OFFSET;
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&(length as u32).to_le_bytes());
    bytes[10..14].copy_from_slice(&(ALPHA_OFFSET as u32).to_le_bytes());
    bytes[14..18].copy_from_slice(&124u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&(width as u32).to_le_bytes());
    bytes[22..26].copy_from_slice(&(height as u32).to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&32u16.to_le_bytes());
    bytes[30..34].copy_from_slice(&3u32.to_le_bytes());
    bytes[34..38].copy_from_slice(&(raster as u32).to_le_bytes());
    bytes[54..70].copy_from_slice(&crate::image::BMP_ALPHA_MASKS);
    bytes[70..74].copy_from_slice(b"BGRs");
    bytes[122..126].copy_from_slice(&4u32.to_le_bytes());
}

fn output_buffer(length: usize) -> Result<Vec<u8>, Error> {
    crate::zeroed(length).ok_or("BMP allocation failed")
}

fn write_strips(image: &VipsImage, output: &mut [u8], stride: usize) -> Result<(), Error> {
    unsafe extern "C" {
        fn pixstride_bmp_rows(
            image: *mut libvips::bindings::VipsImage,
            out: *mut u8,
            len: usize,
            stride: usize,
        ) -> std::ffi::c_int;
    }
    // SAFETY: image and the exclusive destination remain live until libvips
    // joins its strip writers. The C entry point checks layout and output size.
    let status = unsafe {
        pixstride_bmp_rows(
            image.as_mut_ptr(),
            output.as_mut_ptr(),
            output.len(),
            stride,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err("native BMP strip export failed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_red_blue_exchange_matches_the_pixel_loop() {
        unsafe extern "C" {
            fn pixstride_bmp_exchange_check() -> std::ffi::c_int;
        }
        // SAFETY: the check works on its own fixed buffers.
        let kernels = unsafe { pixstride_bmp_exchange_check() };
        assert!(
            kernels >= 1,
            "a red and blue exchange differs from the pixel loop"
        );
        // An AMD64 Linux build always has the SSSE3 exchange besides the dispatcher.
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        assert!(kernels >= 2 || !std::is_x86_feature_detected!("ssse3"));
    }
    #[test]
    fn strips_match_packed_rows_for_rgb_and_rgba_with_odd_stride() {
        super::super::engine::initialize().unwrap();
        let (width, height) = (513, 137);
        for bands in [3, 4] {
            let pixels: Vec<u8> = (0..width * height * bands)
                .map(|i| (i ^ (i >> 7)) as u8)
                .collect();
            let image = VipsImage::new_from_owned_u8(
                pixels.clone(),
                width as i32,
                height as i32,
                bands as i32,
            )
            .unwrap();
            let stride = (width * bands + 3) & !3;
            let mut out = vec![0; stride * height];
            write_strips(&image, &mut out, stride).unwrap();
            for (src, dst) in pixels
                .chunks_exact(width * bands)
                .rev()
                .zip(out.chunks_exact(stride))
            {
                for (p, q) in src.chunks_exact(bands).zip(dst.chunks_exact(bands)) {
                    assert_eq!(q[0..3], [p[2], p[1], p[0]]);
                    if bands == 4 {
                        assert_eq!(p[3], q[3]);
                    }
                }
                assert!(dst[width * bands..].iter().all(|b| *b == 0));
            }
            assert!(write_strips(&image, &mut out[1..], stride).is_err());
        }
    }
}
