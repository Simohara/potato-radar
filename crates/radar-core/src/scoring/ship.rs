//! Single-ship scores: six axes — win rate, average damage, kills, average XP, main-battery hits and potential
//! damage — each graded on benchmarks thresholds scaled by the ship's class and tier, with an encouraging PR
//! axis on top of the three that PR covers (an average ship's n = 1 scores about 60).
use super::{benchmarks, Scores, ShipRecord};

/// The points the five thresholds of a metric are worth; a value at 1.5 times the last threshold caps at 130.
pub const SCORE_POINTS: [f64; 5] = [10.0, 40.0, 70.0, 100.0, 130.0];

/// The highest score any axis can reach: `SCORE_POINTS.last * 1.15`.
pub fn score_cap() -> f64 {
    SCORE_POINTS[4] * 1.15
}

/// Five-point threshold score: linear between the thresholds, 10 points at the first and 130 at the last.
pub fn score_value(value: f64, thresholds: &[f64; 5]) -> f64 {
    if value <= 0.0 {
        return 0.0;
    }
    if value < thresholds[0] {
        return SCORE_POINTS[0] * (value / thresholds[0]);
    }
    if value >= thresholds[4] * 1.5 {
        return SCORE_POINTS[4] * 1.15;
    }
    for i in 0..4 {
        if value <= thresholds[i + 1] {
            let t = (value - thresholds[i]) / (thresholds[i + 1] - thresholds[i]);
            return SCORE_POINTS[i] + t * (SCORE_POINTS[i + 1] - SCORE_POINTS[i]);
        }
    }
    SCORE_POINTS[4]
}

/// Letter of a score: S at 100, A at 70, B at 40, C at 10, D below.
pub fn grade(score: f64) -> &'static str {
    if score >= 100.0 {
        "S"
    } else if score >= 70.0 {
        "A"
    } else if score >= 40.0 {
        "B"
    } else if score >= 10.0 {
        "C"
    } else {
        "D"
    }
}

/// The six axes of a ship and how much its battle count lets them count (1.0 from 40 battles, 80 at tier 10+).
#[derive(Debug, Clone, PartialEq)]
pub struct ShipScores {
    pub scores: Scores,
    pub confidence: f64,
}

/// One ship's six-axis scores. An axis that does not apply to the ship's class (main battery and potential
/// damage on carriers and submarines) scores a neutral 50 instead of dragging the ship down.
pub fn single_ship_scores(r: &ShipRecord) -> ShipScores {
    let threshold = if r.tier >= 10 { 80u64 } else { 40u64 };
    let confidence = if r.battles >= threshold {
        1.0
    } else if r.battles <= 1 {
        0.5
    } else {
        0.5 + 0.5 * (r.battles - 1) as f64 / (threshold - 1) as f64
    };
    let thresholds = |metric: &str| -> Option<[f64; 5]> {
        let base = benchmarks::base(metric)?;
        let cf = benchmarks::class_factor(&r.kind, metric)?;
        let tf = benchmarks::tier_factor(metric, r.tier);
        Some(base.map(|b| b * cf * tf))
    };
    let score_abs = |metric: &str, value: f64| match thresholds(metric) {
        Some(t) => score_value(value, &t),
        None => 50.0,
    };
    // encouraging PR axis: n = 1 (the server average) scores 65 for win rate and 60 for damage and kills
    let score_pr = |n: Option<f64>, is_wins: bool| match n {
        Some(n) => {
            let sc = if is_wins { 70.0 * n - 5.0 } else { 50.0 * n + 10.0 };
            sc.clamp(0.0, score_cap())
        }
        None => 0.0,
    };

    let mut scores = Scores::new();
    let win_rate = r.win_rate();
    let win_rate_value = r.n_wins();
    scores.insert("胜率", (win_rate, score_abs("win_rate", win_rate).max(score_pr(win_rate_value, true))));
    let damage = r.avg_damage();
    let n_damage = r.n_damage();
    scores.insert("场均伤害", (damage, score_abs("avg_damage", damage).max(score_pr(n_damage, false))));
    let n_frags = r.n_frags();
    scores.insert("击杀效率", (r.kd_ratio(), score_abs("avg_frags", r.avg_frags()).max(score_pr(n_frags, false))));
    let xp = r.avg_xp();
    scores.insert("场均经验", (xp, score_abs("avg_xp", xp)));
    let hit = r.main_battery_hit_rate();
    scores.insert("主炮命中", (hit, score_abs("main_battery_hit_rate", hit)));
    let potential = r.avg_potential_damage();
    scores.insert("场均抗伤", (potential, score_abs("avg_potential_damage", potential)));

    // every axis is scaled by how much the battle count can say
    let scores = scores.into_iter().map(|(k, (raw, score))| (k, (raw, score * confidence))).collect();
    ShipScores { scores, confidence }
}
