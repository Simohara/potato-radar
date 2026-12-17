//! What the scoring algorithms read: one ship's record (`ShipRecord`) and one account's statistics
//! (`PlayerStats`). Expected values and win rates are fractions here (0.50 = 50 %).
use super::{normalize, pr};
use std::collections::BTreeMap;

/// One ship's random-battle record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShipRecord {
    pub ship_id: String,
    pub name: String,
    pub tier: u8,
    /// `AirCarrier`, `Battleship`, `Cruiser`, `Destroyer` or `Submarine`, as the catalogue names them.
    pub kind: String,
    pub battles: u64,
    pub wins: u64,
    pub damage: u64,
    pub xp: u64,
    pub frags: u64,
    pub survived: u64,
    pub main_battery_hits: u64,
    pub main_battery_shots: u64,
    pub torpedo_hits: u64,
    pub torpedo_shots: u64,
    pub planes_killed: u64,
    pub damage_scouting: u64,
    pub ships_spotted: u64,
    pub art_agro: u64,
    pub torpedo_agro: u64,
    pub second_battery_hits: u64,
    pub second_battery_shots: u64,
    pub max_damage_scouting: u64,
    pub expected_damage: Option<f64>,
    pub expected_frags: Option<f64>,
    pub expected_win_rate: Option<f64>,
    /// Mechanical accuracy of the ship's guns over its class mean: scales the main-battery thresholds.
    pub hit_rate_factor: Option<f64>,
    /// An aviation battleship, cruiser or destroyer: no carrier, but with planes of its own.
    pub is_hybrid: bool,
}

impl ShipRecord {
    fn per(&self, value: u64) -> f64 {
        if self.battles > 0 { value as f64 / self.battles as f64 } else { 0.0 }
    }

    pub fn win_rate(&self) -> f64 {
        self.per(self.wins)
    }

    pub fn avg_damage(&self) -> f64 {
        self.per(self.damage)
    }

    pub fn avg_xp(&self) -> f64 {
        self.per(self.xp)
    }

    pub fn avg_frags(&self) -> f64 {
        self.per(self.frags)
    }

    pub fn survival_rate(&self) -> f64 {
        self.per(self.survived)
    }

    pub fn main_battery_hit_rate(&self) -> f64 {
        ratio(self.main_battery_hits, self.main_battery_shots)
    }

    pub fn torpedo_hit_rate(&self) -> f64 {
        ratio(self.torpedo_hits, self.torpedo_shots)
    }

    pub fn avg_scouting_damage(&self) -> f64 {
        self.per(self.damage_scouting)
    }

    pub fn avg_potential_damage(&self) -> f64 {
        self.per(self.art_agro + self.torpedo_agro)
    }

    pub fn second_battery_hit_rate(&self) -> f64 {
        ratio(self.second_battery_hits, self.second_battery_shots)
    }

    pub fn avg_planes_killed(&self) -> f64 {
        self.per(self.planes_killed)
    }

    pub fn kd_ratio(&self) -> f64 {
        let deaths = self.battles.saturating_sub(self.survived);
        if deaths == 0 { self.frags as f64 } else { self.frags as f64 / deaths as f64 }
    }

    /// wows-numbers n values of the ship, with the top of the curve softened (`power::smooth_n`).
    pub fn n_damage(&self) -> Option<f64> {
        normalize(Some(self.avg_damage()), self.expected_damage, 0.4)
    }

    pub fn n_frags(&self) -> Option<f64> {
        normalize(Some(self.avg_frags()), self.expected_frags, 0.1)
    }

    pub fn n_wins(&self) -> Option<f64> {
        normalize(Some(self.win_rate()), self.expected_win_rate, 0.7)
    }

    /// The ship's PR: 700 n_damage + 300 n_frags + 150 n_wins, None until all three expected values are known.
    pub fn ship_pr(&self) -> Option<f64> {
        Some(pr(self.n_damage()?, self.n_frags()?, self.n_wins()?))
    }
}

fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator > 0 { numerator as f64 / denominator as f64 } else { 0.0 }
}

/// One account's random-battle statistics, as the achievements and the overview radar read them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerStats {
    pub battles: u64,
    pub wins: u64,
    pub damage: u64,
    pub xp: u64,
    pub frags: u64,
    pub survived: u64,
    pub main_battery_hits: u64,
    pub main_battery_shots: u64,
    pub planes_killed: u64,
    pub damage_scouting: u64,
    pub ships_spotted: u64,
    pub art_agro: u64,
    pub torpedo_agro: u64,
    /// Points captured by the player himself (not the team).
    pub control_captured_points: u64,
    /// Points denied to the enemy (reset or recaptured).
    pub control_dropped_points: u64,
    pub survived_wins: u64,
    pub torpedo_hits: u64,
    pub torpedo_shots: u64,
    pub torpedo_frags: u64,
    pub second_battery_hits: u64,
    pub second_battery_shots: u64,
    pub second_battery_frags: u64,
    pub aircraft_frags: u64,
    pub draws: u64,
    pub ramming_frags: u64,
    pub max_damage_dealt: u64,
    pub max_xp: u64,
    pub max_frags_battle: u64,
    pub max_total_agro: u64,
    pub max_planes_killed: u64,
    pub max_ships_spotted: u64,
    pub max_damage_scouting: u64,
    /// Achievements by id, e.g. `SOLO_WARRIOR` -> times earned.
    pub achievements: BTreeMap<String, u64>,
}

impl PlayerStats {
    /// Sums a set of ships into the account statistics the overview radar uses. The single-battle maximums and
    /// `draws`/`ramming_frags` are account-level and stay zero.
    pub fn from_ships(ships: &[ShipRecord]) -> Self {
        let mut s = PlayerStats::default();
        for r in ships {
            s.battles += r.battles;
            s.wins += r.wins;
            s.damage += r.damage;
            s.xp += r.xp;
            s.frags += r.frags;
            s.survived += r.survived;
            s.main_battery_hits += r.main_battery_hits;
            s.main_battery_shots += r.main_battery_shots;
            s.planes_killed += r.planes_killed;
            s.damage_scouting += r.damage_scouting;
            s.ships_spotted += r.ships_spotted;
            s.art_agro += r.art_agro;
            s.torpedo_agro += r.torpedo_agro;
            s.second_battery_hits += r.second_battery_hits;
            s.second_battery_shots += r.second_battery_shots;
        }
        s
    }

    fn per(&self, value: u64) -> f64 {
        if self.battles > 0 { value as f64 / self.battles as f64 } else { 0.0 }
    }

    pub fn win_rate(&self) -> f64 {
        self.per(self.wins)
    }

    pub fn avg_damage(&self) -> f64 {
        self.per(self.damage)
    }

    pub fn avg_xp(&self) -> f64 {
        self.per(self.xp)
    }

    pub fn avg_frags(&self) -> f64 {
        self.per(self.frags)
    }

    pub fn survival_rate(&self) -> f64 {
        self.per(self.survived)
    }

    pub fn main_battery_hit_rate(&self) -> f64 {
        ratio(self.main_battery_hits, self.main_battery_shots)
    }

    pub fn avg_planes_killed(&self) -> f64 {
        self.per(self.planes_killed)
    }

    pub fn avg_scouting_damage(&self) -> f64 {
        self.per(self.damage_scouting)
    }

    pub fn avg_ships_spotted(&self) -> f64 {
        self.per(self.ships_spotted)
    }

    pub fn avg_potential_damage(&self) -> f64 {
        self.per(self.art_agro + self.torpedo_agro)
    }

    pub fn avg_control_captured_points(&self) -> f64 {
        self.per(self.control_captured_points)
    }

    pub fn avg_control_dropped_points(&self) -> f64 {
        self.per(self.control_dropped_points)
    }

    pub fn torpedo_hit_rate(&self) -> f64 {
        ratio(self.torpedo_hits, self.torpedo_shots)
    }

    pub fn second_battery_hit_rate(&self) -> f64 {
        ratio(self.second_battery_hits, self.second_battery_shots)
    }

    pub fn kd_ratio(&self) -> f64 {
        let deaths = self.battles.saturating_sub(self.survived);
        if deaths == 0 { self.frags as f64 } else { self.frags as f64 / deaths as f64 }
    }
}
