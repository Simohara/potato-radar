//! Maps keyed by the stream's own numbers (entity and vehicle ids), which the decoder looks up several times for every
//! Seeded once per process, so a replay cannot be written to make its ids collide. Like `HashMap`'s, the order such a
//! map is walked in changes from one run to the next: nothing that is shown or logged may depend on it.
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::OnceLock;

pub type IdMap<K, V> = HashMap<K, V, IdState>;
pub type IdSet<K> = HashSet<K, IdState>;

#[derive(Clone, Copy, Debug)]
pub struct IdState(u64);

impl Default for IdState {
    fn default() -> Self {
        static SEED: OnceLock<u64> = OnceLock::new();
        Self(*SEED.get_or_init(|| RandomState::new().hash_one(0u8)))
    }
}

impl BuildHasher for IdState {
    type Hasher = IdHasher;

    fn build_hasher(&self) -> IdHasher {
        IdHasher(self.0)
    }
}

pub struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.write_u64(u64::from_le_bytes(word));
        }
        self.write_u64(bytes.len() as u64);
    }

    /// Both halves of the 128-bit product folded into one: every bit of the number reaches every bit of the hash, the
    /// low ones the map picks its bucket by and the high ones it tells neighbours apart by.
    fn write_u64(&mut self, n: u64) {
        let wide = (self.0 ^ n) as u128 * 0x9E37_79B9_7F4A_7C15_u128;
        self.0 = wide as u64 ^ (wide >> 64) as u64;
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ids as the game numbers them (close together, or all multiples of a power of two) must not pile up in one bucket.
    #[test]
    fn close_and_stepped_ids_spread_over_the_buckets() {
        for step in [1u64, 2, 256, 1 << 16, 1 << 20] {
            let mut buckets = [0u32; 1024];
            for i in 0..4096u64 {
                let hash = IdState::default().hash_one((500_000 + i * step) as i64);
                buckets[(hash & 1023) as usize] += 1;
            }
            let worst = buckets.iter().max().unwrap();
            // 4 to a bucket on average; by chance alone 25 come once in 10^12 buckets
            assert!(*worst <= 24, "step {step}: {worst} of 4096 ids in one of 1024 buckets");
            let mut tags = [0u32; 128];
            for i in 0..4096u64 {
                tags[(IdState::default().hash_one((500_000 + i * step) as i64) >> 57) as usize] += 1;
            }
            assert!(*tags.iter().max().unwrap() <= 80, "step {step}: the top bits repeat");
        }
        let mut map = IdMap::default();
        map.insert((7i64, 9i64), 1.5);
        assert_eq!(map.get(&(7, 9)), Some(&1.5));
        assert_eq!(map.get(&(9, 7)), None);
    }
}
