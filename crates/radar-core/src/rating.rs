//! Ratings: hands a player's numbers to the model library and puts names on its answers; the colour bands are the UI's.
use crate::expected::{Expected, ExpectedMap};
use crate::fetch::Combat;
use std::collections::HashMap;

use radar_model_sys::prepared as model;

pub fn level(wins: u64, battles: u64) -> Option<usize> {
    model::get(model::number(2, &[wins as f64, battles as f64])).map(|v| v as usize)
}
pub fn padded_win_rate(wins: f64, battles: u64) -> f64 {
    model::number(1, &[wins, battles as f64])
}
pub fn account_input(wins: f64, battles: u64, survived: u64) -> [f64; 8] {
    model::run(4, &[wins, battles as f64, survived as f64], &[])
}
pub fn by_tier(ships: &HashMap<String, Combat>, tier: impl Fn(&str) -> Option<u8>, target: u8) -> Option<f64> {
    model::get(model::run(14, &[target as f64], &tiers(ships, tier))[0])
}
fn tiers(ships: &HashMap<String, Combat>, tier: impl Fn(&str) -> Option<u8>) -> Vec<f64> {
    ships.iter().flat_map(|(id, c)| [tier(id).unwrap_or(0) as f64, c.battles as f64, c.wins as f64]).collect()
}
/// wows-numbers colour bands (also used by old PotatoAlert).
pub const PR_CUTS: [f64; 7] = [750.0, 1100.0, 1350.0, 1550.0, 1750.0, 2100.0, 2450.0];
/// Old PotatoAlert win-rate bands, percent.
pub const WR_CUTS: [f64; 7] = [47.0, 49.0, 52.0, 54.0, 56.0, 60.0, 65.0];
/// Old PotatoAlert battle-count bands.
pub const BATTLE_CUTS: [f64; 5] = [2000.0, 5000.0, 9000.0, 14000.0, 20000.0];

/// 0 = below the first cut (red) .. cuts.len() = top band.
pub fn band(value: f64, cuts: &[f64]) -> u8 {
    cuts.iter().filter(|c| value >= **c).count() as u8
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ratios {
    pub damage: f64,
    pub frags: f64,
    pub wins: f64,
}

/// wows-numbers PR formula.
pub fn pr(r: Ratios) -> f64 {
    model::number(5, &[r.damage, r.frags, r.wins])
}
/// Damage-only band: PR with frags and wins held at expectation (1.0 each → +450).
pub fn damage_band(damage_ratio: f64) -> u8 {
    band(pr(Ratios { damage: damage_ratio, frags: 1.0, wins: 1.0 }), &PR_CUTS)
}

fn valid_expected(e: &Expected) -> bool {
    e.damage > 0.0 && e.frags > 0.0 && e.win_rate > 0.0
}

fn ratios(ships: &HashMap<String, Combat>, expected: &ExpectedMap, tier: impl Fn(&str) -> Option<u8>, target: u8, mode: u32) -> Option<Ratios> {
    let rows = ships
        .iter()
        .filter_map(|(id, c)| {
            let e = expected.get(id)?;
            Some([tier(id).unwrap_or(0) as f64, c.battles as f64, c.damage as f64, c.frags as f64, c.wins as f64, e.damage, e.frags, e.win_rate])
        })
        .flatten()
        .collect::<Vec<_>>();
    let y = model::run(7, &[target as f64, mode as f64], &rows);
    Some(Ratios { damage: model::get(y[0])?, frags: y[1], wins: y[2] })
}
pub fn overall_ratios(ships: &HashMap<String, Combat>, expected: &ExpectedMap) -> Option<Ratios> {
    ratios(ships, expected, |_| None, 0, 0)
}
/// Battles on the ships `overall_ratios` counts.
pub fn counted(ships: &HashMap<String, Combat>, expected: &ExpectedMap) -> f64 {
    ships.iter().filter(|(id, _)| expected.get(*id).is_some_and(valid_expected)).map(|(_, c)| c.battles as f64).sum()
}

pub fn account_ratios(ships: &HashMap<String, Combat>, expected: &ExpectedMap) -> Option<Ratios> {
    ratios(ships, expected, |_| None, 0, 1)
}
pub fn prior(ships: &HashMap<String, Combat>, expected: &ExpectedMap, tier: impl Fn(&str) -> Option<u8>, target: u8) -> Ratios {
    ratios(ships, expected, tier, target, 2).expect("account prior")
}
pub fn prior_win_rate(base: f64, ships: &HashMap<String, Combat>, tier: impl Fn(&str) -> Option<u8>, target: u8) -> f64 {
    model::run(8, &[base, target as f64], &tiers(ships, tier))[0]
}
/// Battle-weighted tier over ships with a known tier.
pub fn average_tier(ships: &HashMap<String, Combat>, tier: impl Fn(&str) -> Option<u8>) -> Option<f64> {
    let (mut sum, mut battles) = (0.0, 0.0);
    for (id, c) in ships {
        if let Some(t) = tier(id) {
            sum += t as f64 * c.battles as f64;
            battles += c.battles as f64;
        }
    }
    (battles > 0.0).then(|| sum / battles)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShipScore {
    /// Shrunk ship win rate, percent.
    pub win_rate: f64,
    pub damage_ratio: f64,
    pub frags_ratio: f64,
    pub score: f64,
}

pub fn ship_score(s: Combat, e: Expected, r: Option<Ratios>, wr: f64) -> Option<ShipScore> {
    let a = [
        s.battles as f64,
        s.wins as f64,
        s.damage as f64,
        s.frags as f64,
        e.damage,
        e.frags,
        e.win_rate,
        model::put(r.map(|x| x.damage)),
        model::put(r.map(|x| x.frags)),
        model::put(r.map(|x| x.wins)),
        wr,
    ];
    let y = model::run(6, &a, &[]);
    Some(ShipScore { win_rate: model::get(y[0])?, damage_ratio: y[1], frags_ratio: y[2], score: y[3] })
}
#[cfg(test)]
mod tests {
    use super::*;

    const E: Expected = Expected { damage: 50_000.0, frags: 1.0, win_rate: 50.0 };

    fn combat(battles: u64, wins: u64, damage: u64, frags: u64) -> Combat {
        Combat { battles, wins, damage, frags, survived: 0 }
    }

    #[test]
    fn a_better_player_never_scores_less() {
        if radar_model_sys::is_stub() { return; }
        let at = |damage, frags, wins| pr(Ratios { damage, frags, wins });
        let average = at(1.0, 1.0, 1.0);
        assert!(average.is_finite() && average > 0.0);
        for (lo, hi) in [(at(0.8, 1.0, 1.0), at(1.5, 1.0, 1.0)), (at(1.0, 0.8, 1.0), at(1.0, 1.5, 1.0)), (at(1.0, 1.0, 0.9), at(1.0, 1.0, 1.2))] {
            assert!(lo < average && average < hi, "{lo} {average} {hi}");
        }
        assert!(at(0.0, 0.0, 0.0) >= 0.0 && at(0.0, 0.0, 0.0) < average);
    }

    #[test]
    fn bands() {
        if radar_model_sys::is_stub() { return; }
        for cuts in [&PR_CUTS, &WR_CUTS] {
            assert_eq!((band(cuts[0] - 1.0, cuts), band(cuts[0], cuts), band(cuts[6] + 1.0, cuts)), (0, 1, 7));
        }
        let colours: Vec<_> = (0..40).map(|i| damage_band(i as f64 / 10.0)).collect();
        assert!(colours.windows(2).all(|w| w[0] <= w[1]) && colours[0] < colours[39]);
    }

    #[test]
    fn a_ship_score_leaves_the_prior_as_battles_come_in() {
        if radar_model_sys::is_stub() { return; }
        let prior = Some(Ratios { damage: 1.0, frags: 1.0, wins: 1.0 });
        let at = |n: u64| ship_score(combat(n, n * 4 / 5, n * 65_000, n), E, prior, 50.0).unwrap();
        let (none, few, many) = (ship_score(Combat::default(), E, prior, 50.0).unwrap(), at(10), at(1000));
        // no battle on the ship: the prior itself
        assert_eq!((none.damage_ratio, none.win_rate), (1.0, 50.0));
        assert!(none.damage_ratio < few.damage_ratio && few.damage_ratio < many.damage_ratio && many.damage_ratio < 1.3);
        assert!(none.win_rate < few.win_rate && few.win_rate < many.win_rate && many.win_rate < 80.0);
        assert!(none.score < few.score && few.score < many.score);
        // no prior and no battle: unknown
        assert!(ship_score(Combat::default(), E, None, 50.0).is_none());
    }

    #[test]
    fn overall_and_tier() {
        if radar_model_sys::is_stub() { return; }
        let mut ships = HashMap::new();
        ships.insert("a".to_string(), combat(10, 5, 500_000, 10));
        ships.insert("b".to_string(), combat(30, 15, 3_000_000, 30));
        let mut exp = ExpectedMap::new();
        exp.insert("a".into(), E);
        exp.insert("b".into(), Expected { damage: 100_000.0, frags: 1.0, win_rate: 50.0 });
        let r = overall_ratios(&ships, &exp).unwrap();
        assert!((r.damage - 1.0).abs() < 1e-9 && (r.wins - 1.0).abs() < 1e-9);
        let t = average_tier(&ships, |id| Some(if id == "a" { 6 } else { 10 })).unwrap();
        assert!((t - 9.0).abs() < 1e-9);
    }

    #[test]
    fn a_prior_is_between_the_average_and_the_players_own_numbers() {
        if radar_model_sys::is_stub() { return; }
        let ships = HashMap::from([("ten".to_string(), combat(20, 10, 20 * 100_000, 20)), ("one".to_string(), combat(20, 10, 20 * 25_000, 20))]);
        let exp: ExpectedMap = ["ten", "one"].iter().map(|id| (id.to_string(), E)).collect();
        let tier = |id: &str| Some(if id == "ten" { 10 } else { 1 });
        // the tier 1 ship says nothing of a tier 10; with the tier unknown every ship counts
        let (ten, any) = (prior(&ships, &exp, tier, 10).damage, prior(&ships, &exp, tier, 0).damage);
        assert!(1.0 < any && any < ten && ten < 2.0, "{any} {ten}");
        assert_eq!(account_ratios(&ships, &exp).unwrap().damage, any);
        let low_only = HashMap::from([("one".to_string(), ships["one"])]);
        assert_eq!(prior(&low_only, &exp, tier, 10), Ratios { damage: 1.0, frags: 1.0, wins: 1.0 }); // nothing to go by: average
        assert_eq!(padded_win_rate(0.0, 0), 50.0);
        assert!(50.0 < padded_win_rate(1.0, 1) && padded_win_rate(1.0, 1) < padded_win_rate(500.0, 500));
    }

    #[test]
    fn zero_expected_ship_is_skipped() {
        if radar_model_sys::is_stub() { return; }
        let valid_only = HashMap::from([("a".to_string(), combat(10, 5, 500_000, 10))]);
        let mut ships = valid_only.clone();
        ships.insert("z_all".to_string(), combat(20, 15, 2_000_000, 30));
        ships.insert("z_dmg".to_string(), combat(5, 5, 500_000, 10));
        ships.insert("neg_wr".to_string(), combat(5, 5, 500_000, 10));
        let exp = ExpectedMap::from([
            ("a".to_string(), E),
            ("z_all".to_string(), Expected { damage: 0.0, frags: 0.0, win_rate: 0.0 }),
            ("z_dmg".to_string(), Expected { damage: 0.0, frags: 1.0, win_rate: 50.0 }),
            ("neg_wr".to_string(), Expected { damage: 50_000.0, frags: 1.0, win_rate: -1.0 }),
        ]);

        let r = overall_ratios(&ships, &exp).unwrap();
        let vr = overall_ratios(&valid_only, &exp).unwrap();
        assert!((r.damage - vr.damage).abs() < 1e-9 && (r.frags - vr.frags).abs() < 1e-9 && (r.wins - vr.wins).abs() < 1e-9);
        assert!((r.damage - 1.0).abs() < 1e-9 && (r.frags - 1.0).abs() < 1e-9 && (r.wins - 1.0).abs() < 1e-9);
        assert_eq!(counted(&ships, &exp), 10.0);
        assert_eq!(account_ratios(&ships, &exp), account_ratios(&valid_only, &exp));

        let mut invalid_only = ships.clone();
        invalid_only.remove("a");
        assert!(overall_ratios(&invalid_only, &exp).is_none());
        assert_eq!(counted(&invalid_only, &exp), 0.0);
        assert!(account_ratios(&invalid_only, &exp).is_none());
        assert!(ship_score(combat(10, 5, 500_000, 10), Expected { damage: 0.0, frags: 0.0, win_rate: 0.0 }, None, 50.0).is_none());
    }

    #[test]
    fn prior_win_rate_removes_what_low_tiers_added() {
        if radar_model_sys::is_stub() { return; }
        let tier = |id: &str| match id {
            "t3" => Some(3),
            "t8" => Some(8),
            _ => None,
        };
        let of = |rows: &[(&str, u64, u64)]| rows.iter().map(|(id, n, w)| (id.to_string(), combat(*n, *w, 0, 0))).collect::<HashMap<_, _>>();
        let base = padded_win_rate(680.0, 1000);
        // strong at tier 3, weak at tier 8: a tier 10 does not get the tier 3 numbers
        let ships = of(&[("t3", 1000, 680), ("t8", 10, 4)]);
        let got = prior_win_rate(base, &ships, tier, 10);
        assert!((0.0..50.0).contains(&got), "{got}");
        // the ship's tier unknown, or every ship near it: as it came
        assert!((prior_win_rate(base, &ships, tier, 0) - base).abs() < 1e-9);
        let near = padded_win_rate(4.0, 10);
        assert!((prior_win_rate(near, &of(&[("t8", 10, 4)]), tier, 10) - near).abs() < 1e-9);
        // an entry without battles changes nothing, and the answer stays a percentage
        let with_zero = of(&[("t3", 1000, 680), ("t8", 10, 4), ("zero", 0, 5)]);
        assert_eq!(prior_win_rate(base, &with_zero, tier, 10), got);
        for (base, ships) in [(1.0, ships), (99.0, of(&[("t3", 1000, 320), ("t8", 100, 70)]))] {
            assert!((0.0..=100.0).contains(&prior_win_rate(base, &ships, tier, 10)));
        }
    }
}
