//! Public snapshot stub for personal strength rating.
//! Full scoring formulas and parameters are kept out of the public repository.
use serde::{Deserialize, Serialize};

pub fn is_stub() -> bool {
    true
}

#[derive(Clone, Copy)]
pub struct Account {
    pub battles: u64,
    pub solo_wr: f64,
    pub wr_raw: f64,
    pub avg_tier: f64,
    pub dmg_ratio: f64,
}

#[derive(Clone, Copy)]
pub struct Ship {
    pub battles: u64,
    pub wr_adj: f64,
    pub dmg_adj: f64,
}

#[derive(Clone, Copy)]
pub struct Context {
    pub ready: bool,
    pub script: bool,
    pub novice: bool,
    pub is_self: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tag {
    Boss,
    LowHistory,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub value: f64,
    pub band: usize,
    pub tag: Option<Tag>,
}

pub fn rate(_account: Option<Account>, _ship: Option<Ship>, _ctx: Context) -> Option<Card> {
    None
}

impl Card {
    pub fn on_pr(&self) -> f64 {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_stub_returns_none() {
        assert!(is_stub());
        let account = Account { battles: 2000, solo_wr: 55.0, wr_raw: 55.0, avg_tier: 8.0, dmg_ratio: 1.2 };
        let ship = Ship { battles: 100, wr_adj: 60.0, dmg_adj: 1.3 };
        let ctx = Context { ready: true, script: false, novice: false, is_self: false };
        assert_eq!(rate(Some(account), Some(ship), ctx), None);
        assert_eq!(Card { value: 0.5, band: 3, tag: None }.on_pr(), 0.0);
    }
}
