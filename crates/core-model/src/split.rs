//! Held-out split shared by every agent. Split by series (never by game) so
//! games from one series can't leak between train and test.

use crate::ids::SeriesId;

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a, 64-bit.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(OFFSET, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(PRIME))
}

/// `true` if the series is in the held-out test set (about 20% of series).
pub fn is_test(series: &SeriesId) -> bool {
    fnv1a64(series.0.as_bytes()).is_multiple_of(5)
}
