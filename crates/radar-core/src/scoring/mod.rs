//! Player scoring algorithms: the softened n curve and PR, battle power and its four modifiers, six-axis
//! single-ship scores, the overview radar axes, battle styles and challenges. Every input the algorithms read is
//! on `ShipRecord` and `PlayerStats`, so a caller maps its own data into them; nothing here touches the radar's
//! own rating (`crate::rating`).
use std::collections::BTreeMap;

pub use challenges::{completed_challenges, Challenge, CHALLENGES};
pub use power::{apply_modifiers, battle_power, battle_power_modifiers, normalize, pr, ship_battle_power, smooth_n, BattlePowerModifiers};
pub use radar::{analyze_strengths, overview_scores, OVERVIEW_AXES};
pub use record::{PlayerStats, ShipRecord};
pub use ship::{grade, score_value, single_ship_scores, ShipScores, SCORE_POINTS};
pub use style::{infer_battle_styles, BattleStyle};

pub mod benchmarks;
pub mod challenges;
pub mod power;
pub mod radar;
pub mod record;
pub mod ship;
pub mod style;

/// Metric display name -> (raw value, score), as the radar axes, the single-ship scores and the style inference
/// pass it around.
pub type Scores = BTreeMap<&'static str, (f64, f64)>;

#[cfg(test)]
mod tests;
