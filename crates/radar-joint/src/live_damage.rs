//! Public snapshot stub for live damage: compiles without the private native library.
pub use radar_model_sys::live_damage::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Library,
    Invalid,
    Order,
    Limit,
}

pub fn from_snapshot(s: &crate::DamageSnapshot, accounts: &[i64]) -> Result<D19, Error> {
    if accounts.len() != s.points.len() {
        return Err(Error::Invalid);
    }
    let points = accounts
        .iter()
        .copied()
        .zip(s.points)
        .filter(|(a, n)| *a > 0 && *n >= 0)
        .collect();
    Ok(D19 {
        clock: s.observed_ms as f64 / 1000.,
        points,
    })
}

pub struct Battle(());

impl Battle {
    pub fn new(_mode: Mode) -> Result<Self, Error> {
        Err(Error::Library)
    }

    pub fn push(&mut self, _entries: &[Entry]) -> Result<bool, Error> {
        Ok(false)
    }

    pub fn estimate(&mut self, me: i64, start: f64, ask: &Ask) -> Result<Answer, Error> {
        self.estimate_with(me, start, ask, Strategy::default())
    }

    pub fn estimate_with(
        &mut self,
        _me: i64,
        _start: f64,
        _ask: &Ask,
        _strategy: Strategy,
    ) -> Result<Answer, Error> {
        Err(Error::Library)
    }
}
