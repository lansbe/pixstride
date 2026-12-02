//! Four-band sRGB geometry keeps the original integer Lanczos filter and
//! evaluates alpha association and byte conversion together in each strip.
use crate::Error;
use libvips::{bindings, VipsImage};
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    fn pixstride_rgba8_interpreted(image: *mut bindings::VipsImage) -> c_int;
    fn pixstride_rgba8_alpha(
        image: *mut bindings::VipsImage,
        restore: c_int,
    ) -> *mut bindings::VipsImage;
}

pub(super) fn applies(image: &VipsImage) -> bool {
    // SAFETY: the native function only inspects the live image header.
    unsafe { pixstride_rgba8_interpreted(image.as_mut_ptr()) != 0 }
}

pub(super) fn convert(image: &VipsImage, restore: bool) -> Result<VipsImage, Error> {
    unsafe extern "C" fn release_input(owner: *mut c_void) {
        // SAFETY: the fresh output owns the one Box installed below.
        unsafe { drop(Box::from_raw(owner.cast::<VipsImage>())) };
    }
    // SAFETY: image stays live during setup. The native function returns one
    // owned output reference, or NULL on failure.
    let out = unsafe { pixstride_rgba8_alpha(image.as_mut_ptr(), restore.into()) };
    if out.is_null() {
        return Err("native alpha conversion failed");
    }
    // A lazy generator reads the source after this call. Keep the whole Rust
    // handle, including any rs-vips-owned buffers, until output finalization.
    let owner = Box::into_raw(Box::new(image.clone()));
    unsafe {
        bindings::g_object_set_data_full(
            out.cast(),
            c"pixstride-alpha-input".as_ptr(),
            owner.cast(),
            Some(release_input),
        );
    }
    Ok(VipsImage::from(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use libvips::{
        enums::{BandFormat, Interpretation, Kernel},
        voption::{Setter, VOption},
    };

    #[test]
    fn every_channel_alpha_pair_matches_native_float_cast_in_both_directions() {
        super::super::super::engine::initialize().unwrap();
        let mut data = Vec::with_capacity(256 * 256 * 4);
        for alpha in 0..=255u8 {
            for color in 0..=255u8 {
                data.extend_from_slice(&[color, 255 - color, color.rotate_left(3), alpha]);
            }
        }
        let mut source = VipsImage::new_from_owned_u8(data, 256, 256, 4)
            .unwrap()
            .copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
            .unwrap();
        source.set_int("orientation", 7).unwrap();
        assert!(applies(&source));
        for restore in [false, true] {
            let reference = if restore {
                source.unpremultiply()
            } else {
                source.premultiply()
            }
            .unwrap()
            .cast(BandFormat::Uchar)
            .unwrap();
            let actual = convert(&source, restore).unwrap();
            assert_eq!(actual.get_int("orientation").unwrap(), 7);
            assert_eq!(actual.write_to_memory(), reference.write_to_memory());
        }
        let gray = source.extract_band(0).unwrap();
        assert!(!applies(&gray));
        assert!(!applies(&source.cast(BandFormat::Ushort).unwrap()));
        assert!(!applies(
            &source
                .copy_with_opts(VOption::new().set("interpretation", Interpretation::Cmyk as i32))
                .unwrap()
        ));
    }

    #[test]
    fn cropped_and_resized_graph_survives_releasing_wrapped_source() {
        super::super::super::engine::initialize().unwrap();
        let pixels: Vec<u8> = (0..131 * 83 * 4)
            .map(|i: usize| ((i * 37) ^ (i >> 3)) as u8)
            .collect();
        let bytes = VipsImage::new_from_owned_u8(pixels, 131, 83, 4)
            .unwrap()
            .write_to_buffer(".png")
            .unwrap();
        for (sx, sy) in [(0.57, 0.73), (1.3, 1.56), (0.9, 1.7)] {
            let source = VipsImage::new_from_buffer(&bytes, "")
                .unwrap()
                .extract_area(13, 5, 113, 73)
                .unwrap();
            assert!(applies(&source));
            let expected = source
                .premultiply()
                .unwrap()
                .cast(BandFormat::Uchar)
                .unwrap()
                .resize_with_opts(
                    sx,
                    VOption::new()
                        .set("vscale", sy)
                        .set("kernel", Kernel::Lanczos3 as i32),
                )
                .unwrap()
                .unpremultiply()
                .unwrap()
                .cast(BandFormat::Uchar)
                .unwrap()
                .write_to_memory();
            let image = super::super::resize_scale(&source, sx, sy, false).unwrap();
            drop(source);
            assert_eq!(image.write_to_memory(), expected);
        }
    }
}
