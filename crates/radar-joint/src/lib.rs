//! Public snapshot stub for live joint sessions: compiles without the private native library.
pub use radar_model_sys::{
    damage::DamageSnapshot,
    joint::{Prediction, Start, Update},
    s120, LIB_ID,
};
use std::sync::Arc;

pub mod live_damage;
pub mod story;

pub const VERSION: u32 = 0x52335504;
pub const PORTABLE_LIB_ID: &str = "public-stub";

pub fn warm_up() -> bool {
    false
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volatility {
    pub second: i32,
    pub probability: f64,
    pub level: u8,
    pub first_alert: bool,
}

pub struct Session(());

impl Session {
    pub fn open(_start: &Start) -> Option<Self> {
        None
    }

    pub fn push(&mut self, _seq: u64, _packet: String) -> Option<(Update, Option<DamageSnapshot>)> {
        None
    }

    pub fn volatility(&self) -> Option<Volatility> {
        None
    }

    pub fn preview(&mut self) -> Option<Option<f64>> {
        None
    }

    pub fn reason(&self) -> Option<&'static str> {
        None
    }

    pub fn explain(&mut self, _on: bool, _detail: bool) {}

    pub fn story(&mut self) -> Option<Arc<story::Story>> {
        None
    }

    pub fn told(&mut self) -> (Option<Arc<story::Story>>, bool) {
        (None, false)
    }

    pub fn finish(self) -> Option<Update> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_stub_is_inactive() {
        assert!(!warm_up());
        assert_eq!(LIB_ID, PORTABLE_LIB_ID);
        let start = Start { start_utc: 0, region: "ASIA".into(), modern: true, header: String::new() };
        assert!(Session::open(&start).is_none());
    }
}
