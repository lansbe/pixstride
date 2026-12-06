//! Cut a window out of TIFF strips and judge the strips around it.
use super::super::verified;
use super::{Inflater, Raster};
use crate::Error;
use std::{ops::Range, sync::Mutex};

/// The rows one strip gives to the window, or none when it is only judged.
struct Job<'a> {
    strip: usize,
    kept: Range<usize>,
    out: &'a mut [u8],
}

/// Validate the sizes and compressed payloads of every strip. Horizontal
/// prediction only needs reconstruction up to the right edge of visible rows.
/// Strips outside the crop are inflated only to judge the file; when they
/// hold at least an eighth of the rows and identical bytes passed before,
/// they are left alone. Large sources use the request's second thread.
pub(super) fn cropped_strips(
    data: &[u8],
    t: &Raster,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, Error> {
    let paired = data.len() >= super::PARALLEL && super::super::shared::decode_threads() > 1;
    window(data, t, [left, top, width, height], paired)
}

/// Strips are independent streams and each one's rows have their own place
/// in the window, so two threads taking strips in turn produce the bytes of
/// one. The second thread first reads the source's fingerprint, which the
/// verdict on hidden strips waits for.
pub(super) fn window(
    data: &[u8],
    t: &Raster,
    [left, top, width, height]: [usize; 4],
    paired: bool,
) -> Result<Vec<u8>, Error> {
    let stride = t.width * t.bands;
    let out_stride = width * t.bands;
    let right = (left + width) * t.bands;
    let total = t.strips.len();
    let count = |i: usize| t.rows.min(t.height - i * t.rows);
    let kept = |i: usize| {
        let start = i * t.rows;
        top.saturating_sub(start).min(count(i))..(top + height).saturating_sub(start).min(count(i))
    };
    let mut output = Vec::new();
    output
        .try_reserve_exact(out_stride * height)
        .map_err(|_| "TIFF crop allocation failed")?;
    if !t.deflate {
        for (i, src) in t.strips.iter().enumerate() {
            if src.len() != count(i) * stride {
                return Err("invalid TIFF uncompressed strip");
            }
            for y in kept(i) {
                let begin = src.start + y * stride;
                output.extend_from_slice(&data[begin + left * t.bands..begin + right]);
            }
        }
        return Ok(output);
    }
    let touched = (top + height).div_ceil(t.rows).min(total) - (top / t.rows).min(total);
    let fingerprinted = (total - touched) * 8 >= total;
    output.resize(
        (0..total).map(|i| kept(i).len()).sum::<usize>() * out_stride,
        0,
    );
    let inflate = |inflater: &mut Inflater, scratch: &mut [u8], i: usize| {
        inflater.bytes(
            &data[t.strips[i].clone()],
            &mut scratch[..count(i) * stride],
        )
    };
    let mut hidden = Vec::new();
    let source_id = {
        let mut jobs = Vec::new();
        let mut rest = output.as_mut_slice();
        for strip in 0..total {
            let kept = kept(strip);
            let (out, after) = std::mem::take(&mut rest).split_at_mut(kept.len() * out_stride);
            rest = after;
            if kept.is_empty() && fingerprinted {
                hidden.push(strip)
            } else {
                jobs.push(Job { strip, kept, out })
            }
        }
        let queue = Mutex::new(jobs);
        let expand = || -> Result<(), Error> {
            let mut inflater = Inflater::new()?;
            let mut scratch = vec![0; t.rows * stride];
            loop {
                let next = queue
                    .lock()
                    .map_err(|_| "TIFF strip expansion failed")?
                    .pop();
                let Some(job) = next else {
                    return Ok(());
                };
                inflate(&mut inflater, &mut scratch, job.strip)?;
                for (y, out) in job.kept.zip(job.out.chunks_exact_mut(out_stride.max(1))) {
                    let row = &mut scratch[y * stride..y * stride + right];
                    if t.predictor {
                        crate::png::undo_horizontal_prediction(row, t.bands)
                    }
                    out.copy_from_slice(&row[left * t.bands..]);
                }
            }
        };
        let identify = || fingerprinted.then(|| verified::fingerprint(data));
        let (source_id, expanded) = if paired {
            std::thread::scope(|scope| {
                let other = scope.spawn(|| (identify(), expand()));
                let here = expand();
                other
                    .join()
                    .map(|(id, there)| (id, here.and(there)))
                    .map_err(|_| "TIFF strip expansion failed")
            })?
        } else {
            (identify(), expand())
        };
        expanded?;
        source_id
    };
    if let Some(source_id) = source_id.filter(|id| !verified::passed(id)) {
        let mut inflater = Inflater::new()?;
        let mut scratch = vec![0; t.rows * stride];
        for strip in hidden {
            inflate(&mut inflater, &mut scratch, strip)?;
        }
        verified::record(source_id);
    }
    Ok(output)
}
