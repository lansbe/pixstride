//! Read validated uncompressed BGR and BGRA rasters by native region.
use crate::Error;
use libvips::VipsImage;

/// Decode validated BMP rows directly into the part of the native graph being read.
pub(super) fn load(owner: &std::sync::Arc<Vec<u8>>) -> Result<VipsImage, Error> {
    use libvips::bindings;
    use std::{ffi::c_void, sync::Arc};

    unsafe extern "C" {
        fn pixstride_bmp_source(
            pixels: *const u8,
            length: usize,
            width: i32,
            height: i32,
            stride: usize,
            channels: i32,
            bands: i32,
            top_down: i32,
        ) -> *mut bindings::VipsImage;
    }
    unsafe extern "C" fn release(owner: *mut c_void) {
        // SAFETY: the native image owns exactly the Arc reference installed below.
        unsafe { drop(Arc::<Vec<u8>>::from_raw(owner.cast())) };
    }
    let view = crate::image::BmpView::parse(owner)?;
    let [width, height] = view.dimensions();
    let (raster, stride, channels, top_down, alpha) = view.native_rows();
    let bands = if alpha { 4 } else { 3 };
    if width * height * bands > crate::MAX_FILE {
        return Err("BMP raster exceeds limit");
    }
    // SAFETY: BmpView validated the full raster and all strides before this
    // call. The generator only reads it, and its input outlives every region.
    let pointer = unsafe {
        pixstride_bmp_source(
            raster.as_ptr(),
            raster.len(),
            width as i32,
            height as i32,
            stride,
            channels as i32,
            bands as i32,
            top_down.into(),
        )
    };
    if pointer.is_null() {
        return Err("native BMP source failed");
    }
    unsafe {
        bindings::g_object_set_data_full(
            pointer.cast(),
            c"pixstride-bmp-input".as_ptr(),
            Arc::into_raw(Arc::clone(owner)).cast_mut().cast(),
            Some(release),
        );
    }
    Ok(VipsImage::from(pointer))
}
