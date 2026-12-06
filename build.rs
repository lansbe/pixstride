//! Discover native libraries only when the optional engine is enabled.
fn main() {
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG");
    println!("cargo:rustc-check-cfg=cfg(pixstride_packaged_service)");
    println!("cargo:rustc-check-cfg=cfg(pixstride_packaged_worker)");
    println!("cargo:rustc-check-cfg=cfg(pixstride_jpeg_region)");
    println!("cargo:rustc-check-cfg=cfg(pixstride_plain_webp)");
    if std::env::var_os("CARGO_FEATURE_NATIVE_CODECS").is_none() {
        return;
    }
    #[cfg(feature = "native-codecs")]
    {
        if let Ok(jpeg) = pkg_config::Config::new()
            .cargo_metadata(false)
            .probe("libjpeg")
        {
            let file = "src/processing/native/jpeg_region.c";
            let fast = "src/processing/native/jpeg_fast.c";
            println!("cargo:rerun-if-changed={file}");
            println!("cargo:rerun-if-changed={fast}");
            cc::Build::new()
                .includes(jpeg.include_paths)
                .file(file)
                .file(fast)
                // The decoder declines a file whose terms exceed 32 bits, after
                // having computed with them.
                .flag_if_supported("-fwrapv")
                .compile("pixstride_jpeg_region");
            pkg_config::probe_library("libjpeg").expect("cannot link discovered JPEG SDK");
            println!("cargo:rustc-cfg=pixstride_jpeg_region");
        }
        let headers = pkg_config::Config::new()
            .cargo_metadata(false)
            .atleast_version("8.18")
            .probe("vips")
            .expect("native-codecs requires libvips 8.18 or newer development headers");
        if let Ok(webp) = pkg_config::Config::new()
            .cargo_metadata(false)
            .probe("libwebp")
        {
            let file = "src/processing/native/webp_decode.c";
            println!("cargo:rerun-if-changed={file}");
            cc::Build::new()
                .includes(webp.include_paths)
                .file(file)
                .compile("pixstride_plain_webp");
            pkg_config::probe_library("libwebp").expect("cannot link discovered WebP SDK");
            println!("cargo:rustc-cfg=pixstride_plain_webp");
        }
        let sources = [
            "src/processing/native/rgba8.c",
            "src/processing/native/bmp_rows.c",
            "src/processing/native/png_index.c",
            "src/processing/native/png_spans.c",
            "src/processing/native/png_rgb_runs.c",
        ];
        for source in sources {
            println!("cargo:rerun-if-changed={source}");
        }
        cc::Build::new()
            .includes(headers.include_paths)
            .files(sources)
            .compile("pixstride_raster");
    }
    let executable = std::env::var_os("PKG_CONFIG").unwrap_or_else(|| "pkg-config".into());
    let mut paths = std::collections::BTreeSet::new();
    for library in ["vips", "glib-2.0", "gobject-2.0"] {
        let output = std::process::Command::new(&executable)
            .args(["--variable=libdir", library])
            .output()
            .expect("native-codecs requires pkg-config and libvips development packages");
        assert!(
            output.status.success(),
            "cannot discover native library {library}"
        );
        let directory = String::from_utf8(output.stdout).expect("invalid native library directory");
        let directory = directory.trim();
        assert!(!directory.is_empty(), "missing native library {library}");
        println!("cargo:rustc-link-search=native={directory}");
        paths.insert(directory.to_owned());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for directory in paths {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{directory}");
        }
    }
}
