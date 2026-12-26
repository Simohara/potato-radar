//! order (`Wire`): no names, no layout shared with the other side's compiler. All the calculations are on the other
//! side; this crate is all the app knows of them, and it has none of its own.
#![no_std]
extern crate alloc;
#[cfg(feature = "host")]
extern crate std;

mod types;
mod wire;
#[cfg(feature = "host")]
mod host;

pub use types::*;
pub use wire::{from_bytes, to_bytes, Wire};
#[cfg(feature = "host")]
pub use host::*;

#[doc(hidden)]
pub use alloc::vec::Vec as WireVec;

/// `rm_call` operations.
pub mod op {
    /// () -> `Info`
    pub const INFO: u32 = 1;
    /// (tokens, map) -> Option<f64>
    pub const MARGIN: u32 = 2;
    /// () -> Option<`Thresholds`>
    pub const THRESHOLDS: u32 = 3;
    /// Vec<`DueIn`> -> Vec<`DueOut`>
    pub const DUE: u32 = 4;
    /// Vec<(Token, sunk, xp)> -> Vec<Option<([f64; 2], f64)>>
    pub const BLAME_AFTER: u32 = 5;
    /// (usual damage, damage) -> bool: the settled damage clears the live blame mark.
    pub const BLAME_CLEARED: u32 = 6;
    /// `ForecastIn` -> Option<f64>
    pub const FORECAST: u32 = 7;
    /// mode -> Option<`Hyper`>
    pub const HYPER: u32 = 8;
    /// `LearnIn` -> Option<`LearnOut`>
    pub const LEARN: u32 = 9;
    pub const STEP: u32 = 10;
}

/// `rm_feed` operations on a live feed (one battle).
pub mod feed_op {
    /// (Vec<(Option<i64>, Token)>, Vec<(i64, DueSeat)>, Vec<(i64, Who)>) -> ()
    pub const PLAYERS: u32 = 1;
    /// `PlanView` -> (): the players, anew.
    pub const PLAN_VIEW: u32 = 2;
    /// (`FullInputs`, missing pieces) -> Vec<`Event`>
    pub const FULL: u32 = 3;
    /// Option<Personal> -> ()
    pub const PERSONAL: u32 = 4;
    /// `FrameIn` -> `FrameOut`
    pub const FRAME: u32 = 5;
    /// (Vec<RosterRow>, now: Sample, old: Option<Sample>) -> Vec<Alert>
    pub const ALERTS: u32 = 6;
    /// (mode: 0 no-request / 1 full, personal correction on) -> bool: false without the models of that mode.
    pub const PLAN: u32 = 7;
    /// () -> (): a clan battle, for a roster given after this.
    pub const ALIKE: u32 = 8;
    /// (my team, battle second, `Record` with the one snapshot, Vec<(roster entry, health)>) -> Vec<f64>: for each, what
    /// it cost the entry's own side in win chance that the ship has the snapshot's health and not that one.
    pub const UNDO: u32 = 9;
    /// A clan battle's alerts: (Vec<RosterRow>, Sample now, Option<Sample> a span before, Vec<(seconds ago, roster entry,
    /// health)>, Vec<(seconds ago, roster entry)> of the torpedoes that hit, Vec<Option<[f64; 5] as a tuple>> per roster
    /// entry, Vec<(seconds ago, entry that took it, entry that dealt it, damage, whether armour-piercing)>) -> Vec<Alert>.
    pub const CLAN_ALERTS: u32 = 10;
}

pub mod damage;
pub mod joint;
pub mod live_damage;

#[cfg(feature = "host")]
pub mod prepared;
#[cfg(feature = "host")]
pub mod rr;
#[cfg(feature = "host")]
pub mod s120;
