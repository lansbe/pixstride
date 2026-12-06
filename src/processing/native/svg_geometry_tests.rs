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

#[test]
fn small_rasters_with_a_step_that_magnifies_edges_are_left_to_librsvg() {
    use crate::request::{self, Config};
    let needs = |options: &str, format: &str, pixels: usize| {
        let url = format!("/unsafe/{options}/plain/local:///fixture.svg@{format}");
        needs_reference_edges(
            &request::parse(&url, &Config::unsafe_local()).unwrap(),
            pixels,
        )
    };
    let small = 129 * 97;
    for (options, format) in [
        ("rs:force:52:39:1/q:1", "avif"),
        ("rs:force:84:63:1/q:35", "avif"),
        ("rs:force:52:39:1/q:1", "webp"),
        ("rs:force:56:34:1/sh:0.8/q:61", "avif"),
        ("rs:force:56:34:1/sh:0.8", "png"),
    ] {
        assert!(needs(options, format, small), "{options} {format}");
        assert!(!needs(options, format, 201 * 151), "{options} {format}");
    }
    for (options, format) in [
        ("rs:force:52:39:1", "avif"),
        ("rs:force:52:39:1/q:36", "webp"),
        ("rs:force:52:39:1/q:1", "jpg"),
        ("rs:force:52:39:1/q:1", "png"),
        ("rs:force:34:21:1/bl:0.8/sh:0.8/q:61", "avif"),
        ("rs:force:34:21:1/bl:0.8", "png"),
    ] {
        assert!(!needs(options, format, small), "{options} {format}");
    }
}

#[test]
fn installed_renderer_keeps_an_opaque_backdrop_opaque_under_translucent_shapes() {
    let Some(render) = renderer() else { return };
    // A gradient backdrop under many translucent curves and edges at every
    // span alignment: the vector blender must not lower a full alpha.
    let (w, h) = (251usize, 173usize);
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs><linearGradient id="g"><stop stop-color="#e0f1fc"/><stop offset="1" stop-color="#4d276c"/></linearGradient></defs><rect width="100%" height="100%" fill="url(#g)"/>"##
    );
    for i in 0..300usize {
        let (x, y) = (i * 73 % w, i * 61 % h);
        svg.push_str(&format!(
            r##"<path d="M{x} {y} Q{} {} {} {} Z" fill="#{:06x}" fill-opacity="0.{}"/>"##,
            (x + w / 7) % w,
            (y + h / 3) % h,
            (x + w / 2) % w,
            (y + h / 2) % h,
            i * 53_271 % 16_777_216,
            1 + i % 9,
        ));
    }
    svg.push_str("</svg>");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert!(supported(doc.root_element()));
    assert!(opaque_background(doc.root_element(), w as i32, h as i32));
    let mut out = vec![0u32; w * h];
    // SAFETY: the output holds w * h aligned pixels and the input lives for the call.
    let status = unsafe {
        (render.full)(
            svg.as_ptr().cast(),
            svg.len() as u32,
            out.as_mut_ptr(),
            w as i32,
            h as i32,
        )
    };
    assert_eq!(status, 0);
    assert!(out.iter().all(|p| p.to_le_bytes()[3] == 255));
}
