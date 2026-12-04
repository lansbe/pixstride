//! Represent sparse RGB scanlines by their color changes. For a PNG Sub row,
//! a nonzero residual identifies a change without unfiltering the whole row.
use crate::{request::Request, Error};
use libvips::{bindings, VipsImage};
use std::ffi::c_void;

#[repr(C)]
struct Run {
    x: u32,
    rgb: u32,
}
#[repr(C)]
struct Row {
    offset: u32,
    count: u32,
}
#[derive(Default)]
struct Rows {
    runs: Vec<Run>,
    rows: Vec<Row>,
    literals: Vec<u8>,
}

unsafe extern "C" {
    fn pixstride_rgb_record(row: *const u8, width: i32, sub: i32, runs: *mut Run, cap: i32) -> i32;
    fn pixstride_rgb_expand(dst: *mut u8, runs: *const Run, count: u32, left: i32, width: i32);
    fn pixstride_rgb_source(
        rows: *const Row,
        runs: *const Run,
        raw: *const u8,
        width: i32,
        height: i32,
    ) -> *mut bindings::VipsImage;
}

impl Rows {
    fn previous(&self, dst: &mut [u8], width: usize) {
        match self.rows.last() {
            None => dst.fill(0),
            Some(Row { offset, count: 0 }) => {
                let start = *offset as usize;
                dst.copy_from_slice(&self.literals[start..start + dst.len()]);
            }
            Some(row) => {
                let runs = &self.runs[row.offset as usize..][..row.count as usize];
                // SAFETY: the first run starts at zero. Its successors have
                // increasing columns below width, and dst holds width RGB triples.
                unsafe {
                    pixstride_rgb_expand(
                        dst.as_mut_ptr(),
                        runs.as_ptr(),
                        row.count,
                        0,
                        width as i32,
                    )
                }
            }
        }
    }

    fn push(&mut self, pair: &mut [u8], width: usize) -> Result<(), Error> {
        let stride = width * 3;
        let row = stride + 1;
        let filter = pair[row];
        if filter >= 2 {
            self.previous(&mut pair[1..row], width);
            pair[0] = 0;
            crate::png::reconstruct(pair, 2, stride, 3)?;
        }
        // A dense scanline costs three bytes per pixel. Stop attempting to
        // store eight-byte changes before their representation exceeds it.
        let cap = width / 4;
        self.runs
            .try_reserve(cap)
            .map_err(|_| "PNG run allocation failed")?;
        let start = self.runs.len();
        // SAFETY: record reads a complete row and writes at most cap records to
        // the spare capacity. A zero result leaves the trial records uncommitted.
        let count = unsafe {
            pixstride_rgb_record(
                pair[row + 1..].as_ptr(),
                width as i32,
                i32::from(filter == 1),
                self.runs.spare_capacity_mut().as_mut_ptr().cast(),
                cap as i32,
            )
        };
        if count > 0 {
            // SAFETY: record initialized exactly count valid Run values.
            unsafe { self.runs.set_len(start + count as usize) };
            self.rows.push(Row {
                offset: start as u32,
                count: count as u32,
            });
        } else {
            if filter == 1 {
                crate::png::reconstruct(&mut pair[row..], 1, stride, 3)?;
            }
            self.rows.push(Row {
                offset: self.literals.len() as u32,
                count: 0,
            });
            self.literals
                .try_reserve(stride)
                .map_err(|_| "PNG literal allocation failed")?;
            self.literals.extend_from_slice(&pair[row + 1..]);
        }
        Ok(())
    }

    fn image(self, width: usize, height: usize) -> Result<VipsImage, Error> {
        unsafe extern "C" fn release(data: *mut c_void) {
            // SAFETY: this is the one Box installed on the source below.
            unsafe { drop(Box::<Rows>::from_raw(data.cast())) }
        }
        // SAFETY: every row references its initialized literal or run range.
        // The source retains the backing allocations until its last use.
        let out = unsafe {
            pixstride_rgb_source(
                self.rows.as_ptr(),
                self.runs.as_ptr(),
                self.literals.as_ptr(),
                width as i32,
                height as i32,
            )
        };
        if out.is_null() {
            return Err("native RGB PNG source failed");
        }
        unsafe {
            bindings::g_object_set_data_full(
                out.cast(),
                c"pixstride-rgb-rows".as_ptr(),
                Box::into_raw(Box::new(self)).cast(),
                Some(release),
            );
        }
        Ok(VipsImage::from(out))
    }
}

pub(super) fn try_load(data: &[u8], r: &Request) -> Result<Option<VipsImage>, Error> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        || data.get(24..29) != Some(&[8, 2, 0, 0, 0])
    {
        return Ok(None);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap()) as usize;
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap()) as usize;
    crate::image::dimensions(width, height)?;
    let stride = width * 3;
    let size = stride * height;
    if width < 128
        || size < 1024 * 1024
        || data.len() > size / 32
        || size + height > crate::MAX_FILE
    {
        return Ok(None);
    }
    if width * height > r.extra.max_source_pixels.min(r.extra.max_frame_pixels)
        || data.len() > r.extra.max_source_bytes.min(crate::MAX_FILE)
    {
        return Err("PNG source exceeds configured limit");
    }
    let Some(chunks) = super::png_payload::bare_idat(data)? else {
        return Ok(None);
    };
    let stream = super::png_payload::compressed(chunks)?;
    let mut rows = Rows::default();
    rows.rows
        .try_reserve_exact(height)
        .map_err(|_| "PNG row table allocation failed")?;
    let row = stride + 1;
    super::png_payload::inflate_strips(&stream, height, row, row, |_, count, bytes| {
        for i in 0..count {
            rows.push(&mut bytes[i * row..(i + 2) * row], width)?;
        }
        Ok(())
    })?;
    rows.image(width, height).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use libvips::voption::{Setter, VOption};

    #[test]
    fn expand_preserves_rgb_order_at_every_tail_and_slice_boundary() {
        let runs = [
            Run {
                x: 0,
                rgb: 0x4d2902,
            },
            Run {
                x: 13,
                rgb: 0xaf027c,
            },
            Run {
                x: 18,
                rgb: 0x1932ef,
            },
        ];
        let pixels: Vec<u8> = (0..53)
            .flat_map(|x| {
                let color = runs.iter().rev().find(|run| run.x <= x).unwrap().rgb;
                [color as u8, (color >> 8) as u8, (color >> 16) as u8]
            })
            .collect();
        for left in 0..53 {
            for width in 0..=53 - left {
                let guard = 1 + left % 8;
                let mut actual = vec![0x85; guard + 3 * width + 8];
                let mut expected = actual.clone();
                expected[guard..guard + 3 * width]
                    .copy_from_slice(&pixels[3 * left..3 * (left + width)]);
                // SAFETY: the range fits this RGB row and both guards lie outside it.
                unsafe {
                    pixstride_rgb_expand(
                        actual[guard..].as_mut_ptr(),
                        runs.as_ptr(),
                        runs.len() as u32,
                        left as i32,
                        width as i32,
                    );
                }
                assert_eq!(actual, expected, "left={left} width={width}");
            }
        }
    }

    #[test]
    fn mixed_runs_and_literals_preserve_regions_and_rounded_vertical_shrinks() {
        super::super::engine::initialize().unwrap();
        let width = 145;
        let n = width * 3 + 1;
        let mut rows = Rows::default();
        let mut raster = Vec::new();
        let mut previous = vec![0u8; n - 1];
        for (y, filter) in [1u8, 2, 4, 0, 1, 3, 2].into_iter().enumerate() {
            let pixels: Vec<_> = (0..width * 3)
                .map(|i| {
                    let x = i / 3;
                    if y == 1 || y == 4 {
                        (i * 29 + y) as u8
                    } else {
                        ((x / (7 + y) + y) * (15 + i % 3)) as u8
                    }
                })
                .collect();
            let mut pair = vec![0u8; n * 2];
            pair[n] = filter;
            for (i, &v) in pixels.iter().enumerate() {
                let a = if i >= 3 { pixels[i - 3] } else { 0 };
                let b = previous[i];
                let c = if i >= 3 { previous[i - 3] } else { 0 };
                let predictor = match filter {
                    1 => a,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    4 => {
                        let p = i32::from(a) + i32::from(b) - i32::from(c);
                        [a, b, c]
                            .into_iter()
                            .min_by_key(|v| (i32::from(*v) - p).abs())
                            .unwrap()
                    }
                    _ => 0,
                };
                pair[n + 1 + i] = v.wrapping_sub(predictor);
            }
            rows.push(&mut pair, width).unwrap();
            assert_eq!(rows.rows[y].count == 0, y == 1 || y == 4);
            rows.previous(&mut previous, width);
            assert_eq!(pixels, previous);
            raster.extend(pixels);
        }
        let mut bad = vec![0u8; 2 * n];
        bad[n] = 5;
        assert!(rows.push(&mut bad, width).is_err());
        let image = rows.image(width, 7).unwrap();
        let plain = VipsImage::new_from_owned_u8(raster, width as i32, 7, 3).unwrap();
        for factor in [1, 2, 3, 6, 7, 8, 16] {
            let crop = |input: &VipsImage| {
                input
                    .shrinkv_with_opts(factor, VOption::new().set("ceil", true))
                    .unwrap()
                    .extract_area(17, 0, 103, 1)
                    .unwrap()
                    .write_to_memory()
            };
            assert_eq!(crop(&image), crop(&plain), "vertical shrink {factor}");
        }
    }
}
