//! Render self-contained static geometry with the bundled Linux CPU renderer.
use crate::{request::Request, Error};
use libvips::{
    enums::Interpretation,
    voption::{Setter, VOption},
    VipsImage,
};
use std::{ffi::c_char, sync::OnceLock};

type Render = unsafe extern "C" fn(*const c_char, u32, *mut u32, i32, i32) -> i32;

type Window =
    unsafe extern "C" fn(*const c_char, u32, *mut u32, i32, i32, i32, i32, i32, i32) -> i32;

#[derive(Clone, Copy)]
struct Renderer {
    full: Render,
    window: Option<Window>,
}

fn renderer() -> Option<Renderer> {
    static RENDER: OnceLock<Option<Renderer>> = OnceLock::new();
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
            let viewport = libc::dlsym(handle, c"pixstride_svg_render_window_v1".as_ptr());
            Some(Renderer {
                full: std::mem::transmute::<*mut libc::c_void, Render>(address),
                window: (!viewport.is_null())
                    .then(|| std::mem::transmute::<*mut libc::c_void, Window>(viewport)),
            })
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

/// CSS pixels on a plain geometry document have the same natural dimensions
/// at either SVG loader DPI. Percentages and physical units need librsvg.
pub(super) fn intrinsic_pixels(root: roxmltree::Node<'_, '_>) -> Option<[i32; 2]> {
    let pixels = |key| {
        let value = root.attribute(key)?;
        let value = value.strip_suffix("px").unwrap_or(value);
        value
            .parse::<i32>()
            .ok()
            .filter(|n| (1..=100_000).contains(n))
    };
    let dimensions = [pixels("width")?, pixels("height")?];
    (root.tag_name().namespace() == Some("http://www.w3.org/2000/svg") && supported(root))
        .then_some(dimensions)
}

/// The geometry subset only supports source-over painting. On the x86
/// renderer an opaque backdrop stays opaque under every later shape.
/// ARM's span blender can round alpha down even on an opaque destination.
#[cfg(any(target_arch = "x86_64", test))]
fn opaque_background(root: roxmltree::Node<'_, '_>, width: i32, height: i32) -> bool {
    fn plain(node: roxmltree::Node<'_, '_>) -> bool {
        ["opacity", "fill-opacity", "transform"]
            .iter()
            .all(|key| node.attribute(*key).is_none())
    }
    fn opaque_color(value: &str) -> bool {
        value
            .strip_prefix('#')
            .is_some_and(|s| matches!(s.len(), 3 | 6) && s.bytes().all(|b| b.is_ascii_hexdigit()))
    }
    let integer = |value: &str| {
        value
            .strip_suffix("px")
            .unwrap_or(value)
            .parse::<i32>()
            .ok()
    };
    let dimensions = integer(root.attribute("width").unwrap_or_default())
        .zip(integer(root.attribute("height").unwrap_or_default()));
    let Some((sw, sh)) = dimensions.filter(|&(w, h)| w > 0 && h > 0) else {
        return false;
    };
    // The C renderer uses uniform f32 scaling with centered letterboxing.
    let scale = (width as f32 / sw as f32).min(height as f32 / sh as f32);
    if i64::from(width) * i64::from(sh) != i64::from(height) * i64::from(sw)
        || sw as f32 * scale != width as f32
        || sh as f32 * scale != height as f32
        || !plain(root)
        || root.attribute("fill").is_some()
    {
        return false;
    }
    let first_shape = root
        .children()
        .filter(|n| n.is_element())
        .find(|n| !matches!(n.tag_name().name(), "defs" | "title" | "desc"));
    let Some(rect) = first_shape.filter(|n| n.has_tag_name("rect") && plain(*n)) else {
        return false;
    };
    if rect.children().any(|n| n.is_element())
        || ["x", "y", "rx", "ry"]
            .iter()
            .any(|key| rect.attribute(*key).is_some_and(|s| s != "0"))
        || [("width", sw), ("height", sh)].iter().any(|&(key, dim)| {
            !rect
                .attribute(key)
                .is_some_and(|s| s == "100%" || integer(s) == Some(dim))
        })
    {
        return false;
    }
    let Some(fill) = rect.attribute("fill") else {
        return true;
    };
    if opaque_color(fill) {
        return true;
    }
    let Some(id) = fill
        .strip_prefix("url(#")
        .and_then(|s| s.strip_suffix(')'))
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let mut matches = root
        .descendants()
        .filter(|n| n.is_element() && n.attribute("id") == Some(id));
    let Some(gradient) = matches.next() else {
        return false;
    };
    if matches.next().is_some()
        || !gradient.has_tag_name("linearGradient")
        || !plain(gradient)
        || !gradient
            .parent()
            .is_some_and(|p| p.has_tag_name("defs") && p.parent() == Some(root) && plain(p))
    {
        return false;
    }
    // Restrict gradients to their default coordinates and plain, opaque stops.
    if gradient.attributes().any(|a| a.name() != "id") {
        return false;
    }
    let mut stops = gradient.children().filter(|n| n.is_element()).peekable();
    stops.peek().is_some()
        && stops.all(|n| {
            n.has_tag_name("stop")
                && !n.children().any(|child| child.is_element())
                && n.attributes().all(|a| match a.name() {
                    "stop-color" => opaque_color(a.value()),
                    "stop-opacity" => a.value() == "1",
                    "offset" => a
                        .value()
                        .parse::<f32>()
                        .is_ok_and(|f| (0.0..=1.0).contains(&f)),
                    _ => false,
                })
        })
}

pub(super) fn image(
    data: &[u8],
    original: &VipsImage,
    r: &Request,
) -> Result<Option<(VipsImage, bool)>, Error> {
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
    let full = [0, 0, w, h];
    let mut rect = full;
    if render.window.is_some()
        && r.effects.trim.is_none()
        && !r.extra.crop_smart
        && size >= 1024 * 1024
    {
        if let Some(crop) = r.options.crop {
            let (area, _) = super::geometry::stored_crop([w, h], r, crop.gravity)?;
            if i64::from(area[2]) * i64::from(area[3]) <= i64::from(w) * i64::from(h) / 2 {
                rect = area;
            }
        }
    }
    let (mut pixels, opaque) = loop {
        let [x, y, ww, hh] = rect;
        let size = ww as usize * hh as usize * 4;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(size)
            .map_err(|_| "SVG raster allocation failed")?;
        pixels.resize(size, 0u8);
        if pixels.as_ptr().align_offset(4) != 0 {
            return Ok(None);
        }
        // SAFETY: the target owns precisely the selected rectangle and both
        // the source and destination live until the synchronous renderer returns.
        let result = unsafe {
            if let Some(window) = render.window.filter(|_| rect != full) {
                window(
                    data.as_ptr().cast(),
                    data.len() as u32,
                    pixels.as_mut_ptr().cast(),
                    w,
                    h,
                    x,
                    y,
                    ww,
                    hh,
                )
            } else {
                (render.full)(
                    data.as_ptr().cast(),
                    data.len() as u32,
                    pixels.as_mut_ptr().cast(),
                    w,
                    h,
                )
            }
        };
        if result != 0 {
            return Ok(None);
        }
        let opaque = crate::png_encode::all_opaque(&pixels, 4);
        if !opaque || rect == full {
            break (pixels, opaque);
        }
        #[cfg(target_arch = "x86_64")]
        if opaque_background(doc.root_element(), w, h) {
            break (pixels, true);
        }
        // An opaque window alone cannot establish the opacity of the entire
        // raster. Preserve its original band selection by inspecting all pixels.
        rect = full;
    };
    // Inspect the completed render in its owning allocation, before libvips
    // can materialize a second canvas to answer the same opacity question.
    let bands = if opaque {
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
    VipsImage::new_from_owned_u8(pixels, rect[2], rect[3], bands)
        .and_then(|im| {
            im.copy_with_opts(VOption::new().set("interpretation", Interpretation::Srgb as i32))
        })
        .map(|image| Some((image, rect != full)))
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
    fn crop_requires_an_opaque_background_over_the_entire_scaled_viewport() {
        let check = |content: &str, extra: &str, w, h| {
            let svg = format!("<svg width='8' height='6' {extra}>{content}</svg>");
            let doc = roxmltree::Document::parse(&svg).unwrap();
            supported(doc.root_element()) && opaque_background(doc.root_element(), w, h)
        };
        let rect = "<rect width='100%' height='6px'/>";
        assert!(check(rect, "", 12, 9));
        assert!(!check(rect, "", 12, 10));
        assert!(!check(rect, "opacity='.5'", 8, 6));
        for attributes in [
            "x='1'",
            "ry='2'",
            "transform='scale(.9)'",
            "fill='#ffffff00'",
            "fill='none'",
        ] {
            assert!(!check(
                &format!("<rect width='8' height='6' {attributes}/>"),
                "",
                8,
                6
            ));
        }
        let gradient = "<defs><linearGradient id='g'><stop stop-color='#abc'/><stop offset='1' stop-color='#ffffff'/></linearGradient></defs><rect width='8' height='6' fill='url(#g)'/>";
        assert!(check(gradient, "", 8, 6));
        for unsafe_gradient in [
            gradient.replace("offset='1'", "stop-opacity='.5'"),
            gradient.replace("#abc", "#abcd"),
            gradient.replace("id='g'", "id='other'"),
            gradient.replace("<defs>", "<defs><path id='g'/>"),
        ] {
            assert!(!check(&unsafe_gradient, "", 8, 6));
        }
    }

    #[test]
    fn header_hint_requires_static_geometry_with_explicit_pixel_dimensions() {
        for (width, body, expected) in [
            ("13px", "<rect/>", Some([13, 7])),
            ("13", "<g/>", Some([13, 7])),
            ("13%", "", None),
            ("13mm", "", None),
            ("13.5", "", None),
            ("13", "<text/>", None),
            ("100001", "", None),
        ] {
            let xml = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='7'>{body}</svg>"
            );
            let doc = roxmltree::Document::parse(&xml).unwrap();
            assert_eq!(intrinsic_pixels(doc.root_element()), expected);
        }
    }

    #[test]
    fn hinted_and_unhinted_svg_sources_agree_when_evaluated() {
        use crate::request::{self, Config};
        use std::sync::Arc;
        super::super::engine::initialize().unwrap();
        let xml = Arc::new(br#"<svg xmlns="http://www.w3.org/2000/svg" width="17px" height="13"><rect x="2" y="3" width="5" height="6" fill="red"/></svg>"#.to_vec());
        let request = request::parse(
            "/unsafe/plain/local:///fixture.svg@png",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (_, hinted) = super::super::svg::header(&xml, &request).unwrap();
        let plain = libvips::VipsSource::new_from_shared_memory(xml).unwrap();
        for scale in [None, Some(0.39), Some(1.5)] {
            let read = |source| super::super::scaled_decode::svg_image(source, scale).unwrap();
            let a = read(&hinted);
            let b = read(&plain);
            let fields = |im: &VipsImage| {
                (
                    im.get_width(),
                    im.get_height(),
                    im.get_bands(),
                    im.get_xres(),
                    im.get_yres(),
                )
            };
            assert_eq!(fields(&a), fields(&b));
            assert_eq!(a.write_to_memory(), b.write_to_memory());
        }
    }

    #[test]
    fn a_window_preserves_source_opacity_and_uses_stored_coordinates() {
        use crate::request::{self, Config};
        if renderer().and_then(|renderer| renderer.window).is_none() {
            return;
        }
        super::super::engine::initialize().unwrap();
        let header = VipsImage::black(640, 512).unwrap();
        let doc = br#"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="512"><rect width="320" height="512" fill="red"/></svg>"#;
        let west = request::parse(
            "/unsafe/c:80:60:nowe/plain/local:///fixture.svg@bmp",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (full, cropped) = image(doc, &header, &west).unwrap().unwrap();
        assert!(!cropped);
        assert_eq!(
            (full.get_width(), full.get_height(), full.get_bands()),
            (640, 512, 4)
        );
        let east = request::parse(
            "/unsafe/rot:90/c:80:60:soea/plain/local:///fixture.svg@bmp",
            &Config::unsafe_local(),
        )
        .unwrap();
        let (view, cropped) = image(doc, &header, &east).unwrap().unwrap();
        assert!(cropped);
        assert_eq!(
            (view.get_width(), view.get_height(), view.get_bands()),
            (60, 80, 4)
        );
        assert!(super::super::raster::export(&view)
            .unwrap()
            .iter()
            .all(|v| *v == 0));
    }

    #[test]
    fn installed_renderer_keeps_fractional_edges_and_channel_order() {
        let Some(render) = renderer() else { return };
        let data = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect x=".5" width="1" height="2" fill="#ff0000"/></svg>"##;
        let mut out = [0u32; 4];
        // SAFETY: fixed 2x2 output with aligned storage, live input for the call.
        assert_eq!(
            unsafe {
                (render.full)(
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
