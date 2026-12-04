//! Bounded strip decoding for highly compressed, plain eight-bit RGBA PNGs.
//! Store short runs of equal pixels and share identical adjacent scanlines.
use crate::{request::Request, Error};
use libvips::{bindings, VipsImage};
use std::ffi::c_void;

unsafe extern "C" {
    fn pixstride_png_span_source(
        bytes: *const u8,
        offsets: *const usize,
        width: i32,
        height: i32,
    ) -> *mut bindings::VipsImage;
}

const CHANNELS: usize = 4;
const RECORD: usize = 8;
const MAX_RUNS: usize = 32;

struct Rows {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Rows {
    fn push(&mut self, row: &[u8]) -> Result<(), Error> {
        let start = self.bytes.len();
        let max_runs = MAX_RUNS.min(row.len() / RECORD);
        self.bytes
            .try_reserve(1 + max_runs * RECORD)
            .map_err(|_| "PNG row allocation failed")?;
        // Zero marks a literal row. Otherwise the tag counts eight-byte records
        // containing an exclusive end column and the four unassociated channels.
        self.bytes.push(0);
        let mut at = 0;
        for runs in 1..=max_runs {
            let color: &[u8; 4] = row[at..].first_chunk().unwrap();
            let pattern: [u8; 32] = std::array::from_fn(|i| color[i % CHANNELS]);
            at += CHANNELS;
            while row[at..].first_chunk::<32>() == Some(&pattern) {
                at += 32;
            }
            while row[at..].first_chunk::<4>() == Some(color) {
                at += CHANNELS;
            }
            self.bytes
                .extend_from_slice(&((at / CHANNELS) as u32).to_ne_bytes());
            self.bytes.extend_from_slice(color);
            if at == row.len() {
                self.bytes[start] = runs as u8;
                break;
            }
        }
        if self.bytes[start] == 0 {
            self.bytes.truncate(start + 1);
            self.bytes
                .try_reserve(row.len())
                .map_err(|_| "PNG row allocation failed")?;
            self.bytes.extend_from_slice(row);
        }
        self.offsets.push(start);
        Ok(())
    }

    fn repeat(&mut self) {
        self.offsets.push(*self.offsets.last().unwrap());
    }

    fn strip(&mut self, data: &mut [u8], count: usize, stride: usize) -> Result<(), Error> {
        let row = stride + 1;
        let mut previous = 0;
        for i in 0..count {
            let at = (i + 1) * row;
            let residual = &data[at + 1..at + row];
            // With Up or Paeth, zero residuals reproduce the preceding row.
            // Its pixels need copying only when a later filter refers to them.
            if !self.offsets.is_empty()
                && matches!(data[at], 2 | 4)
                && residual.chunks_exact(32).all(|chunk| chunk == [0; 32])
                && residual
                    .chunks_exact(32)
                    .remainder()
                    .iter()
                    .all(|&v| v == 0)
            {
                self.repeat();
                continue;
            }
            if previous != i {
                data.copy_within(previous * row..(previous + 1) * row, i * row);
            }
            data[i * row] = 0;
            crate::png::reconstruct(&mut data[i * row..at + row], 2, stride, CHANNELS)?;
            let decoded = &data[at + 1..at + row];
            if !self.offsets.is_empty() && decoded == &data[i * row + 1..at] {
                self.repeat();
            } else {
                self.push(decoded)?;
            }
            previous = i + 1;
        }
        if previous != 0 {
            data.copy_within(previous * row..(previous + 1) * row, 0);
        }
        Ok(())
    }

    fn image(self, width: usize, height: usize) -> Result<VipsImage, Error> {
        unsafe extern "C" fn release(p: *mut c_void) {
            // SAFETY: the source owns the single Box installed below.
            unsafe { drop(Box::<Rows>::from_raw(p.cast())) };
        }
        // SAFETY: offsets has height entries; each points to a complete row
        // spanning width RGBA pixels. Moving the Vec owners preserves their data.
        let out = unsafe {
            pixstride_png_span_source(
                self.bytes.as_ptr(),
                self.offsets.as_ptr(),
                width as i32,
                height as i32,
            )
        };
        if out.is_null() {
            return Err("native PNG span source failed");
        }
        unsafe {
            bindings::g_object_set_data_full(
                out.cast(),
                c"pixstride-span-rows".as_ptr(),
                Box::into_raw(Box::new(self)).cast(),
                Some(release),
            );
        }
        Ok(VipsImage::from(out))
    }
}

pub(super) fn try_load(data: &[u8], r: &Request) -> Result<Option<VipsImage>, Error> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || data.get(24..29) != Some(&[8, 6, 0, 0, 0])
    {
        return Ok(None);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    let size = crate::image::dimensions(width, height)?;
    if size < 1024 * 1024 || data.len() > size / 32 || size + height > crate::MAX_FILE {
        return Ok(None);
    }
    if width * height > r.extra.max_source_pixels.min(r.extra.max_frame_pixels)
        || data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE)
    {
        return Err("PNG source exceeds configured limit");
    }
    if r.format == Some(crate::request::OutputFormat::Jpeg)
        && super::png_resize::plan([width as i32, height as i32], 4, r)?.is_some()
    {
        return Ok(None);
    }
    let Some(chunks) = super::png_payload::bare_idat(data)? else {
        return Ok(None);
    };
    let compressed = super::png_payload::compressed(chunks)?;
    let stride = width * CHANNELS;
    let mut rows = Rows {
        bytes: Vec::new(),
        offsets: Vec::new(),
    };
    rows.offsets
        .try_reserve_exact(height)
        .map_err(|_| "PNG row table allocation failed")?;
    super::png_payload::inflate_strips(
        &compressed,
        height,
        stride + 1,
        stride + 1,
        |_, count, data| rows.strip(data, count, stride),
    )?;
    rows.image(width, height).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_to_jpeg_retains_its_decode_resize_plan_and_uses_spans_at_original_size() {
        use crate::request::{self, Config};
        super::super::engine::initialize().unwrap();
        let (width, height) = (1024, 1024);
        let rgba = [60, 80, 28, 128].repeat(width * height);
        let data = crate::png_encode::encode_pixels(width, height, &rgba[..], 4).unwrap();
        let parse = |options: &str| {
            request::parse(
                &format!("/unsafe/{options}plain/local:///image.png@jpg"),
                &Config::unsafe_local(),
            )
            .unwrap()
        };
        let original = super::super::png_decode::static_source(&data, &parse(""))
            .unwrap()
            .unwrap();
        assert_eq!((original.get_width(), original.get_height()), (1024, 1024));
        let first = original.extract_area(0, 0, 1, 1).unwrap();
        assert_eq!(
            &super::super::raster::export(&first).unwrap()[..],
            &rgba[..4]
        );
        let resized = parse("rs:fit:128:128/");
        assert!(super::super::png_resize::plan([1024, 1024], 4, &resized)
            .unwrap()
            .is_some());
        assert!(super::super::png_decode::static_source(&data, &resized)
            .unwrap()
            .is_none());
    }

    #[test]
    fn zero_residuals_keep_the_previous_row_across_strip_boundaries() {
        let mut rows = Rows {
            bytes: Vec::new(),
            offsets: Vec::new(),
        };
        // Two RGBA pixels per line. Only the first two scanlines carry colors.
        let mut strip = vec![0; 9 * 4];
        strip[10..18].copy_from_slice(&[4, 16, 31, 64, 81, 93, 245, 128]);
        strip[18] = 2;
        strip[19] = 2;
        strip[27] = 4;
        rows.strip(&mut strip, 3, 8).unwrap();
        assert_eq!(rows.offsets[1], rows.offsets[2]);
        assert_ne!(rows.offsets[0], rows.offsets[1]);
        assert_eq!(strip[1], 6);
        strip[9..].fill(0);
        strip[9] = 2;
        strip[18] = 4;
        strip[27] = 2;
        strip[28] = 1;
        rows.strip(&mut strip, 3, 8).unwrap();
        assert_eq!(rows.offsets[1..5], [rows.offsets[1]; 4]);
        assert_eq!(strip[1], 7);
        strip[9] = 9;
        assert!(rows.strip(&mut strip, 1, 8).is_err());
    }

    #[test]
    fn associated_run_rows_shrink_at_region_edges() {
        use libvips::voption::{Setter, VOption};
        super::super::engine::initialize().unwrap();
        let (width, height) = (213, 39);
        let mut rows = Rows {
            bytes: Vec::new(),
            offsets: Vec::new(),
        };
        let mut raster = Vec::new();
        for y in 0..height {
            let row: Vec<u8> = (0..width)
                .flat_map(|x| {
                    let band = ((x + y / 3) / 17) as u8;
                    [
                        band.wrapping_mul(53),
                        255 - band,
                        band,
                        [0, 1, 97, 255][usize::from(band % 4)],
                    ]
                })
                .collect();
            if y % 3 == 0 {
                rows.push(&row).unwrap();
                assert_ne!(rows.bytes[rows.offsets[y]], 0);
            } else {
                rows.repeat();
            }
            raster.extend_from_slice(&row);
        }
        let plain = VipsImage::new_from_owned_u8(raster, width as i32, height as i32, 4).unwrap();
        let runs = rows.image(width, height).unwrap();
        let runs = super::super::rgba8::convert(&runs, false).unwrap();
        let plain = plain
            .premultiply()
            .unwrap()
            .cast(libvips::enums::BandFormat::Uchar)
            .unwrap();
        for factor in 2..=16 {
            let materialize = |im: &VipsImage| {
                let out = im
                    .shrinkv_with_opts(factor, VOption::new().set("ceil", true))
                    .unwrap();
                out.extract_area(11, 0, 197, out.get_height())
                    .unwrap()
                    .write_to_memory()
            };
            assert_eq!(materialize(&runs), materialize(&plain), "factor {factor}");
        }
    }

    #[test]
    fn mixed_literal_and_repeated_rows_support_partial_regions_and_alpha_conversion() {
        super::super::engine::initialize().unwrap();
        let width = 71;
        let mut rows = Rows {
            bytes: Vec::new(),
            offsets: Vec::new(),
        };
        let literal: Vec<_> = (0..width * 4).map(|i| (i * 39) as u8).collect();
        let runs: Vec<_> = (0..width)
            .flat_map(|i| {
                if i < 29 {
                    [12, 56, 189, 128]
                } else {
                    [250, 42, 1, 0]
                }
            })
            .collect();
        rows.push(&literal).unwrap();
        rows.push(&runs).unwrap();
        rows.repeat();
        assert_eq!(rows.bytes[rows.offsets[0]], 0);
        assert_eq!(rows.bytes[rows.offsets[1]], 2);
        let graph = rows.image(width, 3).unwrap();
        let expected = [literal, runs.clone(), runs].concat();
        for associate in [false, true] {
            let image = if associate {
                super::super::rgba8::convert(&graph, false).unwrap()
            } else {
                graph.clone()
            };
            let area = image.extract_area(13, 0, 38, 3).unwrap();
            let mut bytes: Vec<_> = expected
                .chunks_exact(4 * width)
                .flat_map(|r| r[13 * 4..51 * 4].iter().copied())
                .collect();
            if associate {
                for p in bytes.chunks_exact_mut(4) {
                    let alpha = u16::from(p[3]);
                    for value in &mut p[..3] {
                        *value = (u16::from(*value) * alpha / 255) as u8;
                    }
                }
            }
            assert_eq!(area.write_to_memory(), bytes);
        }
    }
}
