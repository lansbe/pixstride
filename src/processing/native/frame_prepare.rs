fn prepare(mut image: VipsImage, r: &Request) -> Result<VipsImage, Error> {
    if r.auto_rotate
        && (image.get_typeof("orientation").unwrap_or(0) != 0
            || image.get_typeof("exif-ifd0-Orientation").unwrap_or(0) != 0)
    {
        image = image.autorot().map_err(|_| "native EXIF rotation failed")?;
    }
    if r.strip_color_profile && image.get_typeof("icc-profile-data").unwrap_or(0) != 0 {
        image = image
            .icc_transform_with_opts(
                "srgb",
                VOption::new()
                    .set("embedded", true)
                    .set("depth", if r.extra.preserve_hdr { 16 } else { 8 }),
            )
            .map_err(|_| "native ICC conversion failed")?;
    } else if !r.extra.preserve_hdr {
        let gray = matches!(
            image.get_interpretation(),
            Ok(Interpretation::BW | Interpretation::Grey16)
        );
        let space = if gray {
            Interpretation::BW
        } else {
            Interpretation::Srgb
        };
        if image.get_interpretation().ok() != Some(space) {
            image = image
                .colourspace(space)
                .map_err(|_| "native colour conversion failed")?;
        }
    }
    if !r.extra.preserve_hdr
        && image.get_format().map_err(|_| "invalid pixel type")? != BandFormat::Uchar
    {
        image = image
            .cast(BandFormat::Uchar)
            .map_err(|_| "native eight-bit conversion failed")?;
    }
    if let Some(trim) = r.effects.trim {
        let options = VOption::new().set("threshold", f64::from(trim.threshold));
        let background = if let Some(c) = trim.color {
            c.map(f64::from).to_vec()
        } else {
            image
                .getpoint(0, 0)
                .map_err(|_| "native trim sample failed")?
        };
        let options = options.set("background", background.as_slice());
        let (mut x, mut y, mut w, mut h) = image
            .find_trim_with_opts(options)
            .map_err(|_| "native trim failed")?;
        if w > 0 && h > 0 {
            if r.extra.trim_equal[0] {
                x = x.min(image.get_width() - x - w);
                w = image.get_width() - 2 * x;
            }
            if r.extra.trim_equal[1] {
                y = y.min(image.get_height() - y - h);
                h = image.get_height() - 2 * y;
            }
            image = image
                .extract_area(x, y, w, h)
                .map_err(|_| "native trim crop failed")?;
        }
    }
    Ok(image)
}
