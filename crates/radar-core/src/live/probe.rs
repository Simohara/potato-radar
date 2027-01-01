//! build with `test-util` has them, which no shipped program is; anywhere else `time` is the call itself.

/// What the library is asked: its share of a frame is not the host's.
pub const FFI_FRAME: usize = 0;
pub const FFI_ALERTS: usize = 1;
pub const FFI_STAKE: usize = 2;
/// `prepared::run` / `prepared::number`: small calls into the library from host code.
pub const FFI_PREPARED: usize = 3;
pub const FOLLOW: usize = 4;
pub const ESTIMATE: usize = 5;
pub const ALERTS: usize = 6;
pub const LINE: usize = 7;
pub const STAKE: usize = 8;
pub const SNAPSHOT: usize = 9;
pub const FRAME_IN: usize = 10;
pub const ASSEMBLE: usize = 11;
pub const ALERT_SAMPLES: usize = 12;
/// Per packet: these cost about as much as some of what they time, and are on from level 2 only.
pub const PLAY: usize = 13;
pub const RESEARCH: usize = 14;
pub const LEDGER: usize = 15;
pub const SLOTS: usize = 16;

#[cfg(feature = "test-util")]
mod on {
    use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

    static LEVEL: AtomicU8 = AtomicU8::new(0);
    static NS: [AtomicU64; super::SLOTS] = [const { AtomicU64::new(0) }; super::SLOTS];

    /// 0 off, 1 the stages of a frame, 2 every packet too.
    pub fn set(level: u8) {
        LEVEL.store(level, Relaxed);
    }

    /// Nanoseconds per slot since the last call.
    pub fn take() -> [u64; super::SLOTS] {
        std::array::from_fn(|i| NS[i].swap(0, Relaxed))
    }

    #[inline]
    pub fn time<T>(slot: usize, f: impl FnOnce() -> T) -> T {
        if LEVEL.load(Relaxed) < 1 + (slot >= super::PLAY) as u8 {
            return f();
        }
        let started = std::time::Instant::now();
        let out = f();
        NS[slot].fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
        out
    }
}

#[cfg(feature = "test-util")]
pub use on::{set, take, time};

#[cfg(not(feature = "test-util"))]
#[inline(always)]
pub fn time<T>(_slot: usize, f: impl FnOnce() -> T) -> T {
    f()
}
