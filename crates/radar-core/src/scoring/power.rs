//! PR with the top of the n curve softened (`smooth_n`), battle power built from PR, and the four multipliers
//! on battle power: challenges taken, surface share, variety, veteran.
use super::ShipRecord;
use std::collections::HashSet;

/// The n curve's knee: linear up to 1.5, then `0.5 * ln(1 + n - 1.5)` added, so a great battle cannot push
/// the n value — and PR — far past what its ratings are calibrated for.
pub fn smooth_n(v: f64) -> f64 {
    if v <= 0.0 {
        0.0
    } else if v <= 1.5 {
        v
    } else {
        1.5 + 0.5 * (1.0 + (v - 1.5)).ln()
    }
}

/// `(actual / expected - lower) / (1 - lower)` with `smooth_n` on top: the n value of one metric. None without
/// an expected value.
pub fn normalize(actual: Option<f64>, expected: Option<f64>, lower: f64) -> Option<f64> {
    let (actual, expected) = (actual?, expected?);
    if expected <= 0.0 {
        return None;
    }
    Some(smooth_n((actual / expected - lower) / (1.0 - lower)))
}

/// wows-numbers PR on the smoothed n values: 700 damage, 300 frags, 150 wins. All three at 1.0 give 1150.
pub fn pr(n_damage: f64, n_frags: f64, n_wins: f64) -> f64 {
    700.0 * n_damage + 300.0 * n_frags + 150.0 * n_wins
}

/// Battle power from PR: a sigmoid to 0..70000 with its midpoint at 1550 and slope 300 — kind to the middle
/// of the field, flat at the top.
pub fn battle_power(pr: f64) -> u64 {
    if pr <= 0.0 {
        0
    } else {
        (70_000.0 / (1.0 + (-(pr - 1550.0) / 300.0).exp())) as u64
    }
}

/// One ship's battle power: the same curve to 30,000, times how much it has been sailed, `sqrt(battles / 100)`
/// capped at 1.
pub fn ship_battle_power(ship_pr: Option<f64>, battles: u64) -> u64 {
    let Some(ship_pr) = ship_pr.filter(|p| *p > 0.0) else { return 0 };
    if battles == 0 {
        return 0;
    }
    let base = 30_000.0 / (1.0 + (-(ship_pr - 1550.0) / 300.0).exp());
    let investment = (battles as f64 / 100.0).sqrt().min(1.0);
    (base * investment) as u64
}

/// The four multipliers on battle power. `challenge` grows 2 % per challenge taken; `horse` rewards playing
/// surface ships and docks carriers and submarines; `variety` rewards sailing many classes and tiers;
/// `veteran` rewards the account's battle count (logarithmically).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattlePowerModifiers {
    pub challenge: f64,
    pub horse: f64,
    pub variety: f64,
    pub veteran: f64,
}

impl BattlePowerModifiers {
    pub fn product(&self) -> f64 {
        self.challenge * self.horse * self.variety * self.veteran
    }
}

/// The modifiers for a set of ships and the number of challenges taken.
pub fn battle_power_modifiers(ships: &[ShipRecord], challenges: usize) -> BattlePowerModifiers {
    let mut m = BattlePowerModifiers { challenge: 1.0 + 0.02 * challenges as f64, horse: 1.0, variety: 1.0, veteran: 1.0 };
    if ships.is_empty() {
        return m;
    }
    let (mut total, mut cv, mut sub) = (0u64, 0u64, 0u64);
    let (mut kinds, mut tiers) = (HashSet::new(), HashSet::new());
    for r in ships {
        total += r.battles;
        if r.kind == "AirCarrier" {
            cv += r.battles;
        } else if r.kind == "Submarine" {
            sub += r.battles;
        }
        kinds.insert(r.kind.as_str());
        tiers.insert(r.tier);
    }
    if total == 0 {
        return m;
    }
    let surface = (total.saturating_sub(cv).saturating_sub(sub)) as f64 / total as f64;
    if surface >= 0.80 {
        m.horse = 1.10;
    } else if surface < 0.30 {
        m.horse = 0.85;
    } else if surface < 0.60 {
        m.horse = 0.95;
    }
    let v = (kinds.len() as f64 - 2.0).max(0.0) * 0.025 + (tiers.len() as f64 - 3.0).max(0.0) * 0.012;
    m.variety = 1.0 + v.min(0.15);
    let bonus = (1.0 + total as f64 / 100.0).ln() / 10f64.ln() * 0.06;
    m.veteran = 1.0 + bonus.min(0.20);
    m
}

/// Battle power with the four modifiers applied; 0 stays 0.
pub fn apply_modifiers(base_power: u64, modifiers: &BattlePowerModifiers) -> u64 {
    if base_power == 0 {
        return base_power;
    }
    (base_power as f64 * modifiers.product()) as u64
}
