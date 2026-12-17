//! Thresholds of the scoring and the per-class and per-tier factors that scale them. A metric's five thresholds
//! are where `ship::score_value` gives 10, 40, 70, 100 and 130 points; the factors scale them per ship class and
//! tier.

/// The five thresholds of a metric, or None for a metric the benchmarks do not know.
pub fn base(metric: &str) -> Option<[f64; 5]> {
    Some(match metric {
        "win_rate" => [0.47, 0.50, 0.53, 0.56, 0.60],
        "avg_damage" => [30_000.0, 50_000.0, 70_000.0, 100_000.0, 130_000.0],
        "avg_xp" => [800.0, 1200.0, 1500.0, 1800.0, 2200.0],
        "avg_frags" => [0.4, 0.7, 1.0, 1.3, 1.6],
        "survival_rate" => [0.30, 0.40, 0.50, 0.60, 0.70],
        "main_battery_hit_rate" => [0.165, 0.22, 0.275, 0.42, 0.54],
        "avg_potential_damage" => [350_000.0, 700_000.0, 1_150_000.0, 1_700_000.0, 2_400_000.0],
        "avg_scouting_damage" => [5000.0, 12_000.0, 22_000.0, 35_000.0, 60_000.0],
        "kd_ratio" => [0.6, 1.0, 1.4, 1.9, 2.5],
        "second_battery_hit_rate" => [0.08, 0.14, 0.20, 0.28, 0.38],
        "avg_capture_points" => [1.0, 2.0, 3.5, 5.0, 8.5],
        _ => return None,
    })
}

/// A class's factor for a metric, or None when the metric does not apply to that class (main battery and
/// potential damage on carriers and submarines). An unknown class counts as 1.
pub fn class_factor(kind: &str, metric: &str) -> Option<f64> {
    let table: &[(&str, Option<f64>)] = match kind {
        "AirCarrier" => &[
            ("avg_damage", Some(1.10)),
            ("avg_frags", Some(1.40)),
            ("survival_rate", Some(1.35)),
            ("main_battery_hit_rate", None),
            ("avg_potential_damage", None),
            ("avg_scouting_damage", Some(4.50)),
            ("kd_ratio", Some(2.75)),
        ],
        "Battleship" => &[
            ("avg_damage", Some(1.50)),
            ("avg_frags", Some(0.70)),
            ("survival_rate", Some(1.10)),
            ("main_battery_hit_rate", Some(0.80)),
            ("avg_potential_damage", Some(1.40)),
            ("avg_scouting_damage", Some(0.40)),
            ("kd_ratio", Some(0.85)),
        ],
        "Cruiser" => &[
            ("avg_damage", Some(1.00)),
            ("avg_frags", Some(1.00)),
            ("survival_rate", Some(1.00)),
            ("main_battery_hit_rate", Some(1.00)),
            ("avg_potential_damage", Some(1.00)),
            ("avg_scouting_damage", Some(1.00)),
            ("kd_ratio", Some(1.00)),
        ],
        "Destroyer" => &[
            ("avg_damage", Some(0.90)),
            ("avg_frags", Some(1.25)),
            ("survival_rate", Some(0.70)),
            ("main_battery_hit_rate", Some(1.20)),
            ("avg_potential_damage", Some(0.45)),
            ("avg_scouting_damage", Some(2.40)),
            ("kd_ratio", Some(1.10)),
        ],
        "Submarine" => &[
            ("avg_damage", Some(0.70)),
            ("avg_frags", Some(0.90)),
            ("survival_rate", Some(1.00)),
            ("main_battery_hit_rate", None),
            ("avg_potential_damage", None),
            ("avg_scouting_damage", Some(1.50)),
            ("kd_ratio", Some(1.70)),
        ],
        _ => return Some(1.0),
    };
    match table.iter().find(|(m, _)| *m == metric) {
        Some((_, factor)) => *factor,
        None => Some(1.0),
    }
}

const TIER_DAMAGE: &[(u8, f64)] = &[(1, 0.15), (2, 0.25), (3, 0.35), (4, 0.45), (5, 0.60), (6, 0.72), (7, 0.84), (8, 0.92), (9, 0.97), (10, 1.05), (11, 1.10)];
const TIER_XP: &[(u8, f64)] = &[(1, 0.50), (2, 0.55), (3, 0.62), (4, 0.70), (5, 0.78), (6, 0.84), (7, 0.90), (8, 0.95), (9, 0.98), (10, 1.02), (11, 1.05)];
const TIER_AGRO: &[(u8, f64)] = &[(1, 0.05), (2, 0.08), (3, 0.14), (4, 0.22), (5, 0.34), (6, 0.48), (7, 0.62), (8, 0.80), (9, 0.93), (10, 1.05), (11, 1.10)];
const TIER_SCOUT: &[(u8, f64)] = &[(1, 0.30), (2, 0.40), (3, 0.50), (4, 0.60), (5, 0.70), (6, 0.78), (7, 0.85), (8, 0.92), (9, 0.97), (10, 1.05), (11, 1.10)];
const TIER_DIFFICULTY: &[(u8, f64)] = &[(1, 0.55), (2, 0.60), (3, 0.66), (4, 0.72), (5, 0.78), (6, 0.84), (7, 0.89), (8, 0.93), (9, 0.97), (10, 1.00), (11, 1.03)];

fn at(table: &[(u8, f64)], tier: u8) -> f64 {
    table.iter().find(|(t, _)| *t == tier).map(|(_, v)| *v).unwrap_or(1.0)
}

/// How hard the tier is, 1.0 at tier 10: the weight of a tier's score in `radar`'s tier-weighted average.
pub fn tier_difficulty(tier: u8) -> f64 {
    at(TIER_DIFFICULTY, tier)
}

/// A tier's factor for a metric; 1.0 for metrics without a tier curve and for unknown tiers.
pub fn tier_factor(metric: &str, tier: u8) -> f64 {
    match metric {
        "avg_damage" => at(TIER_DAMAGE, tier),
        "avg_xp" => at(TIER_XP, tier),
        "avg_potential_damage" => at(TIER_AGRO, tier),
        "avg_scouting_damage" => at(TIER_SCOUT, tier),
        _ => 1.0,
    }
}
