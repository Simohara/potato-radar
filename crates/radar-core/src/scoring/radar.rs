//! The overview radar: ten axes over a player's account and ships — win rate, average damage, horse content,
//! average XP, kill efficiency, main-battery hits, second-battery hits, potential damage, capture points and
//! spotting. The three PR axes score on the PR formula, the rest on benchmarks thresholds weighted by class,
//! tier and (for each tier separately) its difficulty.
use super::ship::{score_value, SCORE_POINTS};
use super::{benchmarks, PlayerStats, Scores, ShipRecord};
use std::collections::{BTreeMap, HashSet};

/// The axes of the overview radar, in the order they are drawn.
pub const OVERVIEW_AXES: [&str; 10] = ["胜率", "场均伤害", "🐴含量", "场均经验", "击杀效率", "主炮命中", "副炮命中", "场均抗伤", "场均占点", "场均侦查"];

/// Axes scored on the PR formula instead of thresholds (only the first two are on the radar).
const PR_AXES: [&str; 3] = ["胜率", "场均伤害", "场均击杀"];

fn metric_key(display: &str) -> Option<&'static str> {
    Some(match display {
        "胜率" => "win_rate",
        "场均伤害" => "avg_damage",
        "场均经验" => "avg_xp",
        "场均击杀" => "avg_frags",
        "生存率" => "survival_rate",
        "主炮命中" => "main_battery_hit_rate",
        "副炮命中" => "second_battery_hit_rate",
        "场均抗伤" => "avg_potential_damage",
        "场均占点" => "avg_capture_points",
        "场均侦查" => "avg_scouting_damage",
        "击杀效率" => "kd_ratio",
        _ => return None,
    })
}

fn raw_stat(s: &PlayerStats, key: &str) -> f64 {
    match key {
        "win_rate" => s.win_rate(),
        "avg_damage" => s.avg_damage(),
        "avg_xp" => s.avg_xp(),
        "avg_frags" => s.avg_frags(),
        "survival_rate" => s.survival_rate(),
        "main_battery_hit_rate" => s.main_battery_hit_rate(),
        "second_battery_hit_rate" => s.second_battery_hit_rate(),
        "avg_potential_damage" => s.avg_potential_damage(),
        "avg_capture_points" => s.avg_control_captured_points(),
        "avg_scouting_damage" => s.avg_scouting_damage(),
        "kd_ratio" => s.kd_ratio(),
        _ => 0.0,
    }
}

/// The radar's axes: each one's raw value and its score. `pr_n_*` are the account's smoothed n values that
/// score the win-rate and damage axes (`power::normalize` on the account's ratios).
pub fn overview_scores(stats: &PlayerStats, ships: &[ShipRecord], pr_n_damage: f64, pr_n_frags: f64, pr_n_wins: f64) -> Scores {
    let refs: Vec<&ShipRecord> = ships.iter().collect();
    let total_battles: u64 = ships.iter().map(|r| r.battles).sum();
    let mut out = Scores::new();
    for display in OVERVIEW_AXES {
        if display == "🐴含量" {
            // one class only: the axis becomes that class's battle count instead
            let kinds: HashSet<&str> = ships.iter().map(|r| r.kind.as_str()).collect();
            if kinds.len() == 1 && !ships.is_empty() {
                if total_battles > 0 {
                    let key = match *kinds.iter().next().unwrap() {
                        "Battleship" => "战列场次",
                        "Cruiser" => "巡洋场次",
                        "Destroyer" => "驱逐场次",
                        "AirCarrier" => "航母场次",
                        "Submarine" => "潜艇场次",
                        _ => "场次",
                    };
                    let battles = total_battles as f64;
                    out.insert(key, (battles, score_value(battles, &[100.0, 500.0, 1500.0, 3000.0, 5000.0])));
                }
                continue;
            }
            if let Some(pair) = horse_ratio(&refs) {
                out.insert(display, pair);
            }
            continue;
        }
        // the ship API has no captured points: account level only
        if display == "场均占点" {
            if let Some(base) = benchmarks::base("avg_capture_points") {
                let raw = stats.avg_control_captured_points();
                out.insert(display, (raw, score_value(raw, &base)));
            }
            continue;
        }
        let Some(metric) = metric_key(display) else { continue };
        let raw = raw_stat(stats, metric);
        if PR_AXES.contains(&display) {
            let n = match display {
                "胜率" => pr_n_wins,
                "场均伤害" => pr_n_damage,
                "场均击杀" => pr_n_frags,
                _ => 0.0,
            };
            let mut sc = if display == "胜率" { 90.0 * n - 50.0 } else { 60.0 * n - 20.0 };
            sc = sc.clamp(0.0, SCORE_POINTS[4] * 1.15);
            // small samples cannot show much
            if total_battles < 40 {
                sc *= 0.5 + 0.5 * total_battles.saturating_sub(1).min(39) as f64 / 39.0;
            }
            out.insert(display, (raw, sc));
            continue;
        }
        let sc = tier_weighted_score(metric, &refs).unwrap_or_else(|| score_value(raw, &class_mix_thresholds(metric, &refs)));
        out.insert(display, (raw, sc));
    }
    out
}

/// Horse content: the surface share the axis shows (carriers, submarines and hybrids excluded), and a score on
/// the purity `1 - (carriers + 2 * submarines + 0.5 * hybrids) / total`.
fn horse_ratio(ships: &[&ShipRecord]) -> Option<(f64, f64)> {
    let total: u64 = ships.iter().map(|r| r.battles).sum();
    if total == 0 {
        return None;
    }
    let cv: u64 = ships.iter().filter(|r| r.kind == "AirCarrier").map(|r| r.battles).sum();
    let sub: u64 = ships.iter().filter(|r| r.kind == "Submarine").map(|r| r.battles).sum();
    let hybrid: u64 = ships.iter().filter(|r| r.is_hybrid).map(|r| r.battles).sum();
    let total = total as f64;
    let surface_ratio = (total - cv as f64 - sub as f64 - hybrid as f64) / total;
    let purity = 1.0 - (cv as f64 + sub as f64 * 2.0 + hybrid as f64 * 0.5) / total;
    let sc = score_value(purity, &[0.40, 0.65, 0.85, 0.95, 1.00]);
    Some((surface_ratio, sc))
}

/// Scores each tier on its own thresholds and averages by battles × tier difficulty: no averaging of averages.
fn tier_weighted_score(metric: &str, ships: &[&ShipRecord]) -> Option<f64> {
    if ships.is_empty() {
        return None;
    }
    let applicable: Vec<&ShipRecord> = ships.iter().copied().filter(|r| benchmarks::class_factor(&r.kind, metric).is_some()).collect();
    if applicable.is_empty() {
        return None;
    }
    let mut by_tier: BTreeMap<u8, Vec<&ShipRecord>> = BTreeMap::new();
    for r in &applicable {
        by_tier.entry(r.tier).or_default().push(*r);
    }
    let (mut weighted_sum, mut weight_total, mut any) = (0.0, 0.0, false);
    for (tier, group) in &by_tier {
        let battles: u64 = group.iter().map(|r| r.battles).sum();
        if battles == 0 {
            continue;
        }
        let Some(actual) = aggregated_metric(metric, group) else { continue };
        let Some(thresholds) = class_mix_thresholds_for_tier(metric, group, *tier) else { continue };
        any = true;
        let score_t = score_value(actual, &thresholds);
        let weight = battles as f64 * benchmarks::tier_difficulty(*tier);
        weighted_sum += weight * score_t;
        weight_total += weight;
    }
    (any && weight_total > 0.0).then(|| weighted_sum / weight_total)
}

/// The metric over a set of ships, battle-weighted.
fn aggregated_metric(metric: &str, ships: &[&ShipRecord]) -> Option<f64> {
    let total: u64 = ships.iter().map(|r| r.battles).sum();
    if total == 0 {
        return None;
    }
    let total = total as f64;
    Some(match metric {
        "win_rate" => ships.iter().map(|r| r.wins).sum::<u64>() as f64 / total,
        "avg_damage" => ships.iter().map(|r| r.damage).sum::<u64>() as f64 / total,
        "avg_xp" => ships.iter().map(|r| r.xp).sum::<u64>() as f64 / total,
        "avg_frags" => ships.iter().map(|r| r.frags).sum::<u64>() as f64 / total,
        "survival_rate" => ships.iter().map(|r| r.survived).sum::<u64>() as f64 / total,
        "main_battery_hit_rate" => {
            let shots: u64 = ships.iter().map(|r| r.main_battery_shots).sum();
            if shots == 0 {
                return None;
            }
            ships.iter().map(|r| r.main_battery_hits).sum::<u64>() as f64 / shots as f64
        }
        "second_battery_hit_rate" => {
            let shots: u64 = ships.iter().map(|r| r.second_battery_shots).sum();
            if shots == 0 {
                return None;
            }
            ships.iter().map(|r| r.second_battery_hits).sum::<u64>() as f64 / shots as f64
        }
        "avg_potential_damage" => ships.iter().map(|r| r.art_agro + r.torpedo_agro).sum::<u64>() as f64 / total,
        "avg_scouting_damage" => ships.iter().map(|r| r.damage_scouting).sum::<u64>() as f64 / total,
        "kd_ratio" => {
            let deaths = total - ships.iter().map(|r| r.survived).sum::<u64>() as f64;
            let frags = ships.iter().map(|r| r.frags).sum::<u64>() as f64;
            if deaths <= 0.0 {
                frags
            } else {
                frags / deaths
            }
        }
        _ => return None,
    })
}

/// Benchmarks thresholds weighted by battles for one tier: every ship's class factor (and its guns' mechanical
/// accuracy for main-battery hits) and the tier factor.
fn class_mix_thresholds_for_tier(metric: &str, ships: &[&ShipRecord], tier: u8) -> Option<[f64; 5]> {
    let base = benchmarks::base(metric)?;
    let (mut total, mut weighted) = (0u64, 0.0);
    for r in ships {
        let Some(mut cf) = benchmarks::class_factor(&r.kind, metric) else { continue };
        if metric == "main_battery_hit_rate" {
            if let Some(factor) = r.hit_rate_factor.filter(|f| *f > 0.0) {
                cf *= factor;
            }
        }
        total += r.battles;
        weighted += r.battles as f64 * cf;
    }
    if total == 0 {
        return None;
    }
    let class_f = weighted / total as f64;
    let tier_f = benchmarks::tier_factor(metric, tier);
    Some(base.map(|b| b * class_f * tier_f))
}

/// Benchmarks thresholds weighted by battles across all tiers: the class factor and the tier factor averaged
/// over the battles (unknown metrics fall back to 1, 2, 3, 4, 5).
fn class_mix_thresholds(metric: &str, ships: &[&ShipRecord]) -> [f64; 5] {
    let base = benchmarks::base(metric).unwrap_or([1.0, 2.0, 3.0, 4.0, 5.0]);
    if ships.is_empty() {
        return base;
    }
    let (mut total, mut class_w, mut tier_w) = (0u64, 0.0, 0.0);
    for r in ships {
        let Some(mut cf) = benchmarks::class_factor(&r.kind, metric) else { continue };
        if metric == "main_battery_hit_rate" {
            if let Some(factor) = r.hit_rate_factor.filter(|f| *f > 0.0) {
                cf *= factor;
            }
        }
        total += r.battles;
        class_w += r.battles as f64 * cf;
        tier_w += r.battles as f64 * benchmarks::tier_factor(metric, r.tier);
    }
    if total == 0 {
        return base;
    }
    let cf = class_w / total as f64;
    let tf = tier_w / total as f64;
    base.map(|b| b * cf * tf)
}

/// The `n` strongest and the `n` weakest axes by score: the strongest first, the weakest last.
pub fn analyze_strengths(scores: &Scores, n: usize) -> (Vec<(&'static str, (f64, f64))>, Vec<(&'static str, (f64, f64))>) {
    let mut items: Vec<(&'static str, (f64, f64))> = scores.iter().map(|(k, v)| (*k, *v)).collect();
    items.sort_by(|a, b| b.1 .1.partial_cmp(&a.1 .1).unwrap_or(std::cmp::Ordering::Equal));
    let strengths = items.iter().take(n).copied().collect();
    let weaknesses = items.iter().rev().take(n).rev().copied().collect();
    (strengths, weaknesses)
}
