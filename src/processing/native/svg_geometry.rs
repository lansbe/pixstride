//! Render self-contained static geometry with the bundled Linux CPU renderer.
use crate::{request::Request, Error};
use libvips::{
    enums::Interpretation,
    voption::{Setter, VOption},
    VipsImage,
};
use std::{ffi::c_char, sync::OnceLock};

type Render = unsafe extern "C" fn(*const c_char, u32, *mut u32, i32, i32) -> i32;

fn renderer() -> Option<Render> {
    static RENDER: OnceLock<Option<Render>> = OnceLock::new();
    *RENDER.get_or_init(|| {
        // SAFETY: the fixed distribution path contains a versioned C ABI. A
        // successful lookup retains the library until the isolated worker exits.
        unsafe {
            let handle = libc::dlopen(
                c"/opt/pixstride-codecs/lib/libpixstride-svg.so.1".as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            if handle.is_null() {
                return None;
            }
            let address = libc::dlsym(handle, c"pixstride_svg_render_v1".as_ptr());
            if address.is_null() {
                libc::dlclose(handle);
                return None;
            }
            Some(std::mem::transmute::<*mut libc::c_void, Render>(address))
        }
    })
}

fn side(value: &str) -> Option<f32> {
    let value: f32 = value.strip_suffix("px").unwrap_or(value).parse().ok()?;
    (value.is_finite() && value > 0.0 && value <= 100_000.0).then_some(value)
}

fn supported(root: roxmltree::Node<'_, '_>) -> bool {
    let viewport = root
        .attribute("width")
        .and_then(side)
        .zip(root.attribute("height").and_then(side));
    let Some((w, h)) = viewport else { return false };
    if let Some(v) = root.attribute("viewBox") {
        let mut parts = v
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty());
        if ![0.0, 0.0, w, h]
            .into_iter()
            .all(|expected| parts.next().and_then(|s| s.parse::<f32>().ok()) == Some(expected))
            || parts.next().is_some()
        {
            return false;
        }
    }
    root.descendants().filter(|n| n.is_element()).all(|n| {
        let tag = n.tag_name().name();
        if !matches!(
            n.tag_name().namespace(),
            None | Some("http://www.w3.org/2000/svg")
        ) {
            return false;
        }
        let geometry: &[&str] = match tag {
            "svg" if n == root => &["width", "height", "viewBox"],
            "g" | "defs" | "title" | "desc" => &[],
            "path" => &["d"],
            "rect" => &["x", "y", "width", "height", "rx", "ry"],
            "circle" => &["cx", "cy", "r"],
            "ellipse" => &["cx", "cy", "rx", "ry"],
            "polygon" | "polyline" => &["points"],
            "linearGradient" => &["x1", "y1", "x2", "y2"],
            "stop" => &["offset", "stop-color", "stop-opacity"],
            _ => return false,
        };
        n.attributes().all(|a| {
            a.namespace().is_none()
                && (geometry.contains(&a.name())
                    || matches!(
                        a.name(),
                        "id" | "fill" | "fill-rule" | "fill-opacity" | "opacity" | "transform"
                    ))
        })
    })
}

pub(super) fn image(
    data: &[u8],
    original: &VipsImage,
    r: &Request,
) -> Result<Option<VipsImage>, Error> {
    if !r.strip_metadata
        || !r.strip_color_profile
        || r.extra.keep_copyright
        || r.extra.preserve_hdr
        || r.extra.encoding.linear
        || r.extra.encoding.sanitize_svg
    {
        return Ok(None);
    }
    let Some(render) = renderer() else {
        return Ok(None);
    };
    let (w, h) = (original.get_width(), original.get_height());
    super::engine::checked(w, h)?;
    let size = (w as usize) * (h as usize) * 4;
    if size > crate::MAX_FILE {
        return Ok(None);
    }
    // The native SVG header has already validated document size, complexity
    // and every external reference before reaching this more restrictive path.
    let text = std::str::from_utf8(data).map_err(|_| "invalid SVG encoding")?;
    let doc = roxmltree::Document::parse(text).map_err(|_| "invalid SVG document")?;
    if !supported(doc.root_element()) {
        return Ok(None);
    }
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(size)
        .map_err(|_| "SVG raster allocation failed")?;
    pixels.resize(size, 0u8);
    if pixels.as_ptr().align_offset(4) != 0 {
        return Ok(None);
    }
    // SAFETY: the checked target holds width*height aligned pixels. The C
    // call synchronously completes rendering before releasing either borrow.
    if unsafe {
        render(
            data.as_ptr().cast(),
            data.len() as u32,
            pixels.as_mut_ptr().cast(),
            w,
            h,
        )
    } != 0
    {
        return Ok(None);
    }
    // Inspect the completed render in its owning allocation, before libvips
    // can materialize a second canvas to answer the same opacity question.
    let bands = if crate::resize::all_opaque(&pixels) {
        let count = pixels.len() / 4;
        for i in 1..count {
            pixels.copy_within(i * 4..i * 4 + 3, i * 3);
        }
        pixels.truncate(count * 3);
        if pixels.capacity() - pixels.len() >= 1024 * 1024 {
            pixels.shrink_to_fit();
        }
        3
    } else {
        4
    };
    VipsImage::new_from_owned_u8(pixels, w, h, bands)
        .and_then(|im| {
            im.copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
        })
        .map(Some)
        .map_err(|_| "SVG raster import failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confines_geometry_to_the_supported_viewport_and_paint_model() {
        fn check(body: &str, root: &str) -> bool {
            let s = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="6" {root}>{body}</svg>"#
            );
            supported(roxmltree::Document::parse(&s).unwrap().root_element())
        }
        assert!(check(
            r##"<path d="M1 2L4 5Z" fill="#ff2211"/>"##,
            "viewBox='0 0 9 6'"
        ));
        for body in [
            "<text>label</text>",
            "<image href='asset.png'/>",
            "<style/>",
            "<rect stroke='red'/>",
            "<svg/>",
            "<g filter='url(#f)'/>",
        ] {
            assert!(!check(body, ""));
        }
        assert!(!check("<rect/>", "viewBox='0 0 4 3'"));
        assert!(!check("<rect/>", "preserveAspectRatio='none'"));
    }

    #[test]
    fn installed_renderer_keeps_fractional_edges_and_channel_order() {
        let Some(render) = renderer() else { return };
        let data = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect x=".5" width="1" height="2" fill="#ff0000"/></svg>"##;
        let mut out = [0u32; 4];
        // SAFETY: fixed 2x2 output with aligned storage, live input for the call.
        assert_eq!(
            unsafe {
                render(
                    data.as_ptr().cast(),
                    data.len() as u32,
                    out.as_mut_ptr(),
                    2,
                    2,
                )
            },
            0
        );
        for p in out {
            let [red, green, blue, alpha] = p.to_le_bytes();
            assert!((125..=130).contains(&alpha) && red >= 250 && green == 0 && blue == 0);
        }
    }
}
