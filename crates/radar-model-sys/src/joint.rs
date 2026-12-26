//! What a live session is opened with and what it answers (`radar_joint::Session`).
use alloc::{string::String, vec::Vec};

#[derive(Debug, Clone)]
pub struct Start {
    pub start_utc: u64,
    pub region: String,
    pub modern: bool,
    pub header: String,
}
crate::wire!(Start { start_utc, region, modern, header });

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prediction {
    pub second: i32,
    pub arrival_ms: u32,
    /// For the log and for evaluation, never drawn.
    pub p: f64,
    /// The number to show, as it is.
    pub display_p: f64,
}
crate::wire!(Prediction { second, arrival_ms, p, display_p });

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Update {
    pub sequence: u64,
    pub opening: Option<f64>,
    pub five: Option<f64>,
    pub has_credit: bool,
    pub predictions: Vec<Prediction>,
    pub ended: bool,
}
crate::wire!(Update { sequence, opening, five, has_credit, predictions, ended });
