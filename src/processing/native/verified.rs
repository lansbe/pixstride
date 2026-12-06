//! Remember the sources this process has already validated in full.
//!
//! A crop needs part of a file, yet the rest is still decoded so that a
//! damaged source is refused whatever the request asks of it. That verdict
//! depends on the bytes alone: a source that passed once passes again. For
//! bytes seen before, a reader may therefore stop after the part it needs.
//! Only complete, successful validations are recorded, so a damaged source
//! is examined, and refused, every time.
use std::sync::{Mutex, OnceLock};

/// Recent sources kept, replaced in turn.
const SLOTS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Fingerprint {
    digest: [u64; 2],
    len: usize,
}

struct Seen {
    next: usize,
    slots: [Option<Fingerprint>; SLOTS],
}

impl Seen {
    const fn new() -> Self {
        Self {
            next: 0,
            slots: [None; SLOTS],
        }
    }
    fn holds(&self, source: &Fingerprint) -> bool {
        self.slots.contains(&Some(*source))
    }
    fn keep(&mut self, source: Fingerprint) {
        if !self.holds(&source) {
            self.slots[self.next] = Some(source);
            self.next = (self.next + 1) % SLOTS;
        }
    }
}

static SEEN: Mutex<Seen> = Mutex::new(Seen::new());

/// Secrets drawn once per process: equal digests cannot be prepared ahead.
fn secrets() -> &'static [u64; 6] {
    static SECRETS: OnceLock<[u64; 6]> = OnceLock::new();
    SECRETS.get_or_init(|| {
        use std::hash::BuildHasher;
        let state = std::collections::hash_map::RandomState::new();
        std::array::from_fn(|n| state.hash_one(n) | 1)
    })
}

fn fold(a: u64, b: u64) -> u64 {
    let product = u128::from(a) * u128::from(b);
    (product as u64) ^ ((product >> 64) as u64)
}

fn digest(data: &[u8], secrets: &[u64; 6]) -> [u64; 2] {
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    let mut lanes = [secrets[0], secrets[1], secrets[2], secrets[3]];
    let mut blocks = data.chunks_exact(32);
    for block in &mut blocks {
        for n in 0..4 {
            lanes[n] = fold(lanes[n] ^ word(&block[n * 8..n * 8 + 8]), secrets[n]);
        }
    }
    let mut last = [0u8; 32];
    let rest = blocks.remainder();
    last[..rest.len()].copy_from_slice(rest);
    for n in 0..4 {
        lanes[n] = fold(lanes[n] ^ word(&last[n * 8..n * 8 + 8]), secrets[n]);
    }
    let len = data.len() as u64;
    [
        fold(lanes[0] ^ secrets[4], lanes[1] ^ len) ^ fold(lanes[2] ^ secrets[5], lanes[3]),
        fold(
            lanes[0] ^ lanes[3] ^ secrets[5],
            lanes[1] ^ lanes[2] ^ secrets[4],
        )
        .wrapping_add(fold(lanes[2] ^ len, secrets[4])),
    ]
}

impl Fingerprint {
    /// The same bytes as judged by another reader: verdicts are not shared
    /// between readers that could differ over an unusual file.
    pub(super) fn judged_by(mut self, reader: u64) -> Self {
        self.digest[0] = fold(self.digest[0] ^ reader, secrets()[4]);
        self
    }
}

pub(super) fn fingerprint(data: &[u8]) -> Fingerprint {
    Fingerprint {
        digest: digest(data, secrets()),
        len: data.len(),
    }
}

/// Whether identical bytes passed a complete validation in this process.
pub(super) fn passed(source: &Fingerprint) -> bool {
    SEEN.lock().is_ok_and(|seen| seen.holds(source))
}

/// Record a source every byte of which was just decoded without fault.
pub(super) fn record(source: Fingerprint) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.keep(source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_passes_only_after_identical_bytes_were_kept() {
        let data: Vec<u8> = (0..100_003u32).map(|n| (n * 31 + n / 251) as u8).collect();
        let mut seen = Seen::new();
        let source = fingerprint(&data);
        assert!(!seen.holds(&source));
        seen.keep(source);
        assert!(seen.holds(&fingerprint(&data)));
        // One changed bit anywhere, a shorter file and a longer one all differ.
        for at in [0, 31, 32, 50_000, data.len() - 33, data.len() - 1] {
            let mut damaged = data.clone();
            damaged[at] ^= 0x10;
            assert!(!seen.holds(&fingerprint(&damaged)), "byte {at}");
        }
        assert!(!seen.holds(&fingerprint(&data[..data.len() - 1])));
        let mut longer = data.clone();
        longer.push(0);
        assert!(!seen.holds(&fingerprint(&longer)));
        // Trailing zero bytes are told apart by the length.
        assert!(fingerprint(&[0u8; 31]) != fingerprint(&[0u8; 32]));
    }

    #[test]
    fn the_oldest_source_is_forgotten_first() {
        let sources: Vec<Fingerprint> = (0..=SLOTS)
            .map(|n| fingerprint(format!("forgotten-first-{n}").as_bytes()))
            .collect();
        let mut seen = Seen::new();
        for source in &sources {
            seen.keep(*source);
            seen.keep(*source);
        }
        assert!(!seen.holds(&sources[0]));
        assert!(sources[1..].iter().all(|source| seen.holds(source)));
    }

    #[test]
    fn the_process_table_reports_what_it_recorded() {
        let source = fingerprint(b"recorded by the process table");
        record(source);
        // Other tests may record at the same time, never sixty-four at once.
        assert!(passed(&source));
    }
}
