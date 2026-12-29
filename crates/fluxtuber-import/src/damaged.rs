//! For the tests that feed the importers damaged drawings: a fixed-seed dice, a way to damage
//! bytes, and a check that an import of them ends without a crash.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// How many damaged copies of each drawing a test tries; `FT_DAMAGED_ROUNDS` runs more.
pub fn rounds() -> usize {
    std::env::var("FT_DAMAGED_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(60)
}

/// xorshift64*: enough randomness to pick bytes, the same on every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// Changes one to eight bytes at random places, or now and then cuts the bytes short.
    pub fn damage(&mut self, bytes: &mut Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if self.below(5) == 0 {
            let keep = self.below(bytes.len());
            bytes.truncate(keep);
            return;
        }
        for _ in 0..1 + self.below(8) {
            let at = self.below(bytes.len());
            bytes[at] = self.next() as u8;
        }
    }
}

/// Imports `bytes` and fails the test if that crashed.
pub fn survives(bytes: &[u8], what: &str) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = crate::bundle::import_any(bytes, "damaged");
    }));
    assert!(result.is_ok(), "{what}: the import crashed");
}
