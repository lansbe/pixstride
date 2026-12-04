mod paeth_x86;
use std::fs;
use std::time::Instant;
fn p(a: u8, b: u8, c: u8) -> u8 {
    let v = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (v - i16::from(a)).abs(),
        (v - i16::from(b)).abs(),
        (v - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}
#[inline(never)]
fn row(dst: &mut [u8], above: &[u8], n: usize, simd: bool) {
    let x = if simd {
        if n == 4 {
            paeth_x86::unfilter::<4>(dst, above)
        } else {
            paeth_x86::unfilter::<3>(dst, above)
        }
    } else {
        0
    };
    for i in x..dst.len() {
        let left = if i >= n { dst[i - n] } else { 0 };
        let corner = if i >= n { above[i - n] } else { 0 };
        dst[i] = dst[i].wrapping_add(p(left, above[i], corner));
    }
}
fn main() {
    let mut seed: u32 = 782763;
    let mut byte = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as u8
    };
    for n in [3, 4] {
        for width in 0..260 {
            for offset in 0..4 {
                let len = width * n + offset;
                let mut a = (0..len + 8).map(|_| byte()).collect::<Vec<_>>();
                let b = (0..len).map(|_| byte()).collect::<Vec<_>>();
                let mut y = a.clone();
                row(&mut a[4..4 + len], &b, n, false);
                row(&mut y[4..4 + len], &b, n, true);
                assert_eq!(y, a);
            }
        }
    }
    for arg in std::env::args().skip(1) {
        let file = fs::read(&arg).unwrap();
        let w = u32::from_le_bytes(file[0..4].try_into().unwrap()) as usize;
        let n = file[4] as usize;
        let stride = w * n;
        let mut prev = vec![0; stride];
        let mut rows = Vec::new();
        let mut above = Vec::new();
        let mut count = 0;
        for r in file[5..].chunks_exact(1 + stride) {
            let mut x = r[1..].to_vec();
            if r[0] == 4 {
                let mut y = x.clone();
                row(&mut x, &prev, n, false);
                row(&mut y, &prev, n, true);
                assert_eq!(x, y);
                if count % 5 == 0 && rows.len() < 96 {
                    rows.push(r[1..].to_vec());
                    above.push(prev.clone());
                }
                count += 1;
            } else {
                for i in 0..stride {
                    let left = if i >= n { x[i - n] } else { 0 };
                    let top = prev[i];
                    x[i] = x[i].wrapping_add(match r[0] {
                        0 => 0,
                        1 => left,
                        2 => top,
                        3 => ((u16::from(left) + u16::from(top)) / 2) as u8,
                        _ => unreachable!(),
                    });
                }
            }
            prev = x;
        }
        if rows.is_empty() {
            continue;
        }
        let mut times = [Vec::new(), Vec::new()];
        for rep in 0..11 {
            for j in 0..2 {
                let k = (j + rep) % 2;
                let mut nanos = 0;
                for _ in 0..12 {
                    let mut work = rows.clone();
                    let start = Instant::now();
                    for (d, u) in work.iter_mut().zip(&above) {
                        row(d, u, n, k != 0)
                    }
                    std::hint::black_box(&work);
                    nanos += start.elapsed().as_nanos();
                }
                times[k].push(nanos);
            }
        }
        println!("{} {} {:?} {:?}", arg, count, times[0], times[1]);
    }
}
