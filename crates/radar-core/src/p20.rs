//! Public snapshot stub for roster grades.
use crate::p13;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub band: usize,
    pub display: u32,
}

pub use crate::p13::{Account, Ship};

pub fn is_stub() -> bool {
    true
}

pub fn band_of(_: f64) -> usize {
    3
}

pub fn score(_: Account, _: Option<Ship>) -> Option<f64> {
    None
}

pub fn rate(_: Option<p13::Card>, _: Option<Account>, _: Option<Ship>) -> Option<Card> {
    None
}
