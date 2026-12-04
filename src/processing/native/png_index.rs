//! Keep the validated index plane of large opaque PNGs until a region needs RGB.
use crate::{request::Request, Error};
use libvips::{bindings, VipsImage};
use std::ffi::c_void;

unsafe extern "C" {
    fn pixstride_palette_source(
        indices: *const u8,
        length: usize,
        width: i32,
        height: i32,
        colors: *const u8,
    ) -> *mut bindings::VipsImage;
}

unsafe extern "C" fn release(owner: *mut c_void) {
    // SAFETY: the image owns the unique Box installed after creating the graph.
    unsafe { drop(Box::<Vec<u8>>::from_raw(owner.cast())) };
}

struct Layout {
    width: usize,
    height: usize,
    size: usize,
}

fn layout(data: &[u8], r: &Request) -> Result<Option<Layout>, Error> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || data.get(24..29) != Some(&[8, 3, 0, 0, 0])
    {
        return Ok(None);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    crate::image::dimensions(width, height)?;
    let count = width * height;
    if count < 512 * 1024 {
        return Ok(None);
    }
    if count > r.extra.max_source_pixels
        || count > r.extra.max_frame_pixels
        || data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE)
    {
        return Err("PNG source exceeds configured limit");
    }
    let size = (width + 1) * height;
    if count * 3 > crate::MAX_FILE || size > crate::MAX_FILE {
        return Ok(None);
    }
    Ok(Some(Layout {
        width,
        height,
        size,
    }))
}

pub(super) fn try_load(data: &[u8], r: &Request) -> Result<Option<VipsImage>, Error> {
    let Some(layout) = layout(data, r)? else {
        return Ok(None);
    };
    let Some(super::png_payload::PlainStream {
        idat: chunks,
        palette: Some(palette),
    }) = super::png_payload::plain_stream(data, true)?
    else {
        return Ok(None);
    };
    let compressed = super::png_payload::compressed(chunks)?;
    let rows = super::png_payload::filtered(&compressed, layout.size)?;
    indexed_image(rows, layout, palette).map(Some)
}

/// Large, lightly compressed index planes can reuse the encoded allocation.
/// Keep the original bytes available for passthrough and crop loaders.
pub(super) fn take_source(
    data: &mut Vec<u8>,
    r: &Request,
) -> Result<Option<super::engine::Prepared>, Error> {
    if !super::png_decode::static_import_allowed(r)
        || r.extra.enforce_thumbnail
        || r.options.crop.is_some()
    {
        return Ok(None);
    }
    let Some(layout) = layout(data, r)? else {
        return Ok(None);
    };
    if data.len() < layout.size {
        return Ok(None);
    }
    let Some(super::png_payload::PlainStream {
        idat,
        palette: Some(palette),
    }) = super::png_payload::plain_stream(data, true)?
    else {
        return Ok(None);
    };
    let palette = *palette;
    // plain_stream verified the length and CRC of every chunk and the final IEND.
    let end = data.len() - 12;
    let mut chunk = end - idat.len();
    let mut written = 0;
    while chunk < end {
        let len = u32::from_be_bytes(data[chunk..chunk + 4].try_into().unwrap()) as usize;
        data.copy_within(chunk + 8..chunk + 8 + len, written);
        written += len;
        chunk += 12 + len;
    }
    data.truncate(written);
    let rows = super::png_payload::into_filtered(std::mem::take(data), layout.size)?;
    let origin = [layout.width as i32, layout.height as i32];
    Ok(Some(super::engine::Prepared {
        image: indexed_image(rows, layout, &palette)?,
        origin,
        adjusted: None,
    }))
}

fn indexed_image(
    mut rows: Vec<u8>,
    layout: Layout,
    palette: &[u8; 768],
) -> Result<VipsImage, Error> {
    let Layout { width, height, .. } = layout;
    crate::png::reconstruct(&mut rows, height, width, 1)?;
    // SAFETY: every row has one filter byte and width validated palette indices.
    // The native graph copies the palette, and borrows the immutable rows until
    // the last reference to its source image is released.
    let image = unsafe {
        pixstride_palette_source(
            rows.as_ptr(),
            rows.len(),
            width as i32,
            height as i32,
            palette.as_ptr(),
        )
    };
    if image.is_null() {
        return Err("native indexed PNG source failed");
    }
    unsafe {
        bindings::g_object_set_data_full(
            image.cast(),
            c"pixstride-palette-rows".as_ptr(),
            Box::into_raw(Box::new(rows)).cast(),
            Some(release),
        );
    }
    Ok(VipsImage::from(image))
}
