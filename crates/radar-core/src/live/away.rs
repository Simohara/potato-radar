use serde::{Deserialize, Serialize};

/// Log odds each costs his side beside the joint model's own number, which counts his ship like any other.
const EACH: f64 = 0.6;
/// A larger difference between the sides was hardly ever seen: what it costs is not known.
const MOST: i32 = 2;
/// The battle second it counts from: in the first minute many are still loading (user, 2026-12-25: "开局不管，一分钟后开始算").
const START: i64 = 60;

/// A player afloat without a connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Away {
    pub account: i64,
    pub ally: bool,
    /// The battle second it began, and the first one it was over; None = it goes on.
    pub from: i64,
    pub to: Option<i64>,
    /// It was over because he came back, not because his ship sank.
    pub back: bool,
}

impl Away {
    /// Whether he counts at `sec`.
    pub fn at(&self, sec: i64) -> bool {
        sec >= START && self.from <= sec && self.to.is_none_or(|to| sec < to)
    }
}

/// What those away at `sec` move our chance by, in log odds.
pub fn shift(away: &[Away], sec: i64) -> f64 {
    let more: i32 = away.iter().filter(|a| a.at(sec)).map(|a| if a.ally { -1 } else { 1 }).sum();
    EACH * f64::from(more.clamp(-MOST, MOST))
}

/// `p` moved by `d` log odds: by nothing (or non-finite shift / endpoint) it stays bit for bit.
/// Any interior probability stays strictly inside `(0.0, 1.0)` so inverse shifts stay invertible.
pub fn moved(p: f64, d: f64) -> f64 {
    if d == 0. || !d.is_finite() || !(p > 0. && p < 1.) {
        return p;
    }
    let out = p / (p + (1. - p) * (-d).exp());
    if out.is_finite() {
        out.clamp(f64::MIN_POSITIVE, 1.0 - f64::EPSILON / 2.0)
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_costs_his_side_for_as_long_as_he_is_away() {
        let spell = |ally, from, to| Away { account: 1, ally, from, to, back: true };
        let ours = [spell(true, 70, Some(90))];
        assert_eq!([69, 70, 89, 90].map(|s| shift(&ours, s)), [0., -EACH, -EACH, 0.]);
        // the first minute never counts, whoever is still away after it does
        assert_eq!([0, 20, 59, 60].map(|s| shift(&[spell(true, 0, Some(50)), spell(true, 20, None)], s)), [0., 0., 0., -EACH]);
        assert_eq!(shift(&[spell(false, 60, None)], 1000), EACH);
        assert_eq!(shift(&[spell(true, 0, None), spell(false, 0, None)], 65), 0.);
        assert_eq!(shift(&vec![spell(true, 0, None); 5], 65), -2. * EACH);
        assert!((moved(0.5, shift(&ours, 70)) - 0.354).abs() < 0.001);
        assert!((moved(moved(0.3, EACH), -EACH) - 0.3).abs() < 1e-12);
        assert_eq!([moved(0.3, 0.), moved(0., 1.), moved(1., -1.), moved(0.5, f64::NAN), moved(0.5, f64::INFINITY)], [0.3, 0., 1., 0.5, 0.5]);
        for p in [1e-12, 1.0 - 1e-12] {
            for d in [-1.2, -0.6, 0.6, 1.2] {
                let q = moved(p, d);
                assert!(q.is_finite() && (0.0..=1.0).contains(&q), "{p} {d} -> {q}");
            }
        }
    }

    #[test]
    fn moved_never_saturates_interior_probabilities_to_endpoints() {
        let hi = moved(1.0 - f64::EPSILON / 2.0, 1.2);
        assert!(hi > 0.0 && hi < 1.0, "upper boundary saturated: {hi}");
        assert!(moved(hi, -1.2) < 1.0, "inverse shift stuck at 1.0");

        let lo = moved(f64::MIN_POSITIVE, -1.2);
        assert!(lo > 0.0 && lo < 1.0, "lower boundary saturated: {lo}");
        assert!(moved(lo, 1.2) > 0.0, "inverse shift stuck at 0.0");
    }
}
