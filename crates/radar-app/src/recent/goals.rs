use super::Answer;
use radar_core::recent::profile::{Profile, Record};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Win,
    Pr,
}

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Goals {
    pub win: Option<Target>,
    pub pr: Option<Target>,
    #[serde(default)]
    pub history: Vec<Snapshot>,
}

impl Default for &Goals {
    fn default() -> Self {
        static EMPTY: Goals = Goals {
            win: None,
            pr: None,
            history: Vec::new(),
        };
        &EMPTY
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub struct Snapshot {
    pub at: u64,
    pub win: Option<f64>,
    pub pr: Option<f64>,
}

impl Snapshot {
    pub fn capture(at: u64, r: &Record) -> Self {
        Self {
            at,
            win: r.win(),
            pr: Metric::Pr.value(r),
        }
    }

    pub fn day(self) -> String {
        super::local_date(self.at.saturating_sub(6 * 3600))
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Target {
    pub start: f64,
    pub end: f64,
}

impl Target {
    pub fn progress(self, value: f64) -> f64 {
        ((value - self.start) / (self.end - self.start)).clamp(0., 1.)
    }

    pub fn needed_wins(self, r: &Record) -> u64 {
        // Roundoff at an integer boundary must not add a whole win.
        ((self.end / 100. * (r.total.battles as f64 + 100.) - r.total.wins as f64) - 1e-9).ceil() as u64
    }
}

impl Metric {
    pub fn value(self, r: &Record) -> Option<f64> {
        match self {
            Self::Win => r.win(),
            Self::Pr => r.pr().map(f64::round),
        }
    }

    pub fn show(self, v: f64) -> String {
        match self {
            Self::Win => format!("{v:.2}%"),
            Self::Pr => format!("{v:.0}"),
        }
    }

    pub fn projected(self, r: &Record, pace: &Record) -> Option<f64> {
        match self {
            Self::Win => Some(100. * (r.total.wins as f64 + pace.win()?) / (r.total.battles as f64 + 100.)),
            Self::Pr => r.projected_pr(pace, 100).map(f64::round),
        }
    }
}

impl Goals {
    /// Retain the last observation of each game day, even before a goal is set.
    pub fn observe(&mut self, sample: Snapshot) -> bool {
        let last = self.history.last().copied().unwrap_or_default();
        if sample.at == 0 || sample.at < last.at || sample == last {
            return false;
        }
        if sample.day() == last.day() && last.at != 0 {
            self.history.pop();
        }
        self.history.push(sample);
        self.history.drain(..self.history.len().saturating_sub(90));
        true
    }

    pub fn totals(&self, profile: &Profile, local: bool, count: usize) -> Vec<Snapshot> {
        let days = profile.period(count);
        if !local {
            // Cache refreshes may skip days. The daily bars use calendar slots.
            let mut aligned = vec![Snapshot::default(); days.len()];
            for point in self.history.iter().filter(|s| s.at != 0) {
                let date = point.day();
                if let Ok(i) = days.binary_search_by(|(d, _)| d.cmp(&date)) {
                    aligned[i] = *point;
                }
            }
            return aligned;
        }
        let mut sum = profile.before_window;
        for (_, r) in &profile.days[..profile.days.len() - days.len()] {
            sum.merge(r);
        }
        days.iter()
            .map(|(_, r)| {
                sum.merge(r);
                Snapshot::capture(0, &sum)
            })
            .collect()
    }

    pub fn get(&self, m: Metric) -> Option<Target> {
        match m {
            Metric::Win => self.win,
            Metric::Pr => self.pr,
        }
    }

    fn slot(&mut self, m: Metric) -> &mut Option<Target> {
        match m {
            Metric::Win => &mut self.win,
            Metric::Pr => &mut self.pr,
        }
    }

    pub fn set_target(&mut self, m: Metric, r: &Record, text: &str) -> bool {
        let Some(current) = m.value(r) else { return false };
        let text = text.trim();
        let end = match m {
            Metric::Win => {
                let number = text.strip_suffix(['%', '％']).unwrap_or(text).trim_end();
                if !number.bytes().all(|c| c.is_ascii_digit() || c == b'.')
                    || number.split_once('.').is_some_and(|(_, fraction)| fraction.len() > 2)
                {
                    return false;
                }
                let Ok(value) = number.parse::<f64>() else { return false };
                if value > 100. {
                    return false;
                }
                value
            }
            Metric::Pr => {
                let Ok(value) = text.parse::<u32>() else { return false };
                f64::from(value)
            }
        };
        let slot = self.slot(m);
        let start = slot.filter(|g| current < g.end).map_or(current, |g| g.start);
        if end <= start {
            return false;
        }
        *slot = Some(Target { start, end });
        true
    }

    pub fn change(&mut self, m: Metric, r: &Record, delta: i16) {
        let slot = self.slot(m);
        if delta == 0 {
            *slot = None;
            return;
        }
        let Some(current) = m.value(r) else { return };
        let mut g = slot.unwrap_or(Target {
            start: current,
            end: current,
        });
        let step = if m == Metric::Win { 0.1 } else { 1.0 };
        // Manual targets may be off the baseline's 0.1-point grid.
        let steps = (g.end - g.start) / step;
        g.end = if (steps - steps.round()).abs() < 1e-9 {
            g.start + (steps.round() + f64::from(delta)) * step
        } else {
            ((g.end * 100.).round() + f64::from(delta) * 10.) / 100.
        };
        if m == Metric::Win {
            g.end = g.end.min(100.);
        }
        *slot = (g.end > g.start + 1e-9).then_some(g);
    }
}

pub struct Personal<'a> {
    pub key: String,
    pub profile: &'a Profile,
    pub record: &'a Record,
    pub local: bool,
}

impl Answer {
    pub fn personal(&self, prefer_local: bool) -> Option<Personal<'_>> {
        let id = self.account?;
        let account = self.accounts.iter().find(|a| a.id == id)?;
        let profile = self.profile.as_ref()?;
        let local = (prefer_local && profile.local.total.battles > 0) || profile.career.is_none();
        let record = if local { &profile.local } else { profile.career.as_ref()? };
        let key = format!("{}:{id}:{}", account.region, if local { "local" } else { "career" });
        Some(Personal {
            key,
            profile,
            local,
            record,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_targets_keep_precision_and_reject_invalid_changes() {
        let mut r = Record::default();
        r.total.battles = 3;
        r.total.wins = 1;
        let mut g = Goals::default();
        assert!(g.set_target(Metric::Win, &r, " 54.25％ "));
        for text in ["", "0", "25", "-1", "100.01", "NaN", "5e1", "54.256", "55%%"] {
            assert!(!g.set_target(Metric::Win, &r, text));
        }
        assert_eq!(g.win.unwrap().end, 54.25);
        g.change(Metric::Win, &r, 1);
        assert_eq!(g.win.unwrap().end, 54.35);
        g.change(Metric::Win, &r, -1);
        assert_eq!(g.win.unwrap().end, 54.25);
        assert!(g.set_target(Metric::Win, &r, "100%"));
        assert_eq!(g.win.unwrap().start, r.win().unwrap());
        assert!(!g.set_target(Metric::Pr, &r, "1500"));
    }

    #[test]
    fn repeated_steps_reach_the_same_target_as_one_large_step() {
        let mut r = Record::default();
        r.total.battles = 1000;
        r.total.wins = 500;
        let mut small = Goals::default();
        let mut large = Goals::default();
        for _ in 0..10 {
            small.change(Metric::Win, &r, 1);
        }
        large.change(Metric::Win, &r, 10);
        assert_eq!(small.win.unwrap().end, large.win.unwrap().end);
        assert_eq!(small.win.unwrap().progress(51.), 1.);
    }

    #[test]
    fn required_wins_match_integer_arithmetic() {
        for battles in [1, 17, 100, 999, 10000, 75321] {
            let mut r = Record::default();
            r.total.battles = battles;
            r.total.wins = battles / 2;
            for tenths in 0..=1000 {
                let target = Target {
                    start: 0.,
                    end: tenths as f64 / 10.,
                };
                let wins = (tenths * (battles + 100)).div_ceil(1000);
                assert_eq!(target.needed_wins(&r), wins.saturating_sub(r.total.wins));
            }
        }
    }

    #[test]
    fn local_totals_include_older_games_and_carry_across_idle_days() {
        let mut p = Profile::default();
        p.days.resize_with(7, Default::default);
        p.before_window.total.battles = 99;
        p.before_window.total.wins = 49;
        p.days[1].1.total.battles = 1;
        p.days[1].1.total.wins = 1;
        let points = Goals::default().totals(&p, true, 7);
        assert!(points[0].win.unwrap() < 50.);
        assert_eq!(points[1].win, Some(50.));
        assert_eq!(points[6], points[1]);
        assert!(points[6].pr.is_none());
    }

    #[test]
    fn career_history_replaces_the_same_game_day_and_ignores_stale_data() {
        let mut goals = Goals::default();
        let sample = |hour, win| Snapshot {
            at: hour * 3600_u64,
            win: Some(win),
            pr: None,
        };
        assert!(goals.observe(sample(24, 51.)));
        assert!(goals.observe(sample(29, 52.)));
        assert!(!goals.observe(sample(29, 52.)));
        assert!(goals.observe(sample(30, 53.)));
        assert!(!goals.observe(sample(28, 50.)));
        let saved: Goals = serde_json::from_str(&serde_json::to_string(&goals).unwrap()).unwrap();
        assert_eq!(saved.history.len(), 2);
        assert_eq!(saved.history[0].win, Some(52.));
        assert_eq!(saved.history[1].win, Some(53.));
        let profile = Profile {
            days: (1..=7).map(|i| (format!("1970-01-{i:02}"), Record::default())).collect(),
            ..Default::default()
        };
        let aligned = saved.totals(&profile, false, 7);
        assert_eq!(aligned[0].win, Some(52.));
        assert_eq!(aligned[1].win, Some(53.));
        assert!(aligned[6].win.is_none());
        for i in 2..=95 {
            goals.observe(sample(i * 24 + 6, 54.));
        }
        assert_eq!(goals.history.len(), 90);
        assert_eq!(goals.history[0].day(), "1970-01-07");
    }

    #[test]
    fn next_hundred_and_pr_use_separate_baselines() {
        let r: Record = serde_json::from_value(serde_json::json!({
            "total":{"battles":1000,"wins":520,"damage":60000000,"frags":1000,"survived":320},
            "rated":1000, "actual":[60000000,1000,520], "expected":[50000000,1000,500], "xp":null
        }))
        .unwrap();
        let mut pace = Record::default();
        pace.total.battles = 50;
        pace.total.wins = 30;
        let mut g = Goals::default();
        g.change(Metric::Win, &r, 5);
        g.change(Metric::Pr, &r, 100);
        assert_eq!(g.win.unwrap().needed_wins(&r), 58);
        assert_eq!(Metric::Win.show(Metric::Win.projected(&r, &pace).unwrap()), "52.73%");
        assert_eq!(g.pr.unwrap().end, 1503.);
        g.change(Metric::Win, &r, 500);
        assert_eq!(g.win.unwrap().end, 100.);
        assert!(g.win.unwrap().needed_wins(&r) > 100);
        g.change(Metric::Pr, &r, -100);
        assert!(g.pr.is_none());
        assert!(g.win.is_some());
    }

    #[test]
    fn target_survives_refresh_and_roundtrip() {
        let mut r = Record::default();
        r.total.battles = 1000;
        r.total.wins = 500;
        let mut g = Goals::default();
        g.change(Metric::Win, &r, 10);
        r.total.wins += 5;
        let mut g: Goals = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        let t = g.win.unwrap();
        assert_eq!(t.progress(50.5), 0.5);
        assert_eq!(t.needed_wins(&r), 56);
        assert_eq!(t.progress(49.), 0.);
        assert_eq!(t.progress(52.), 1.);
        g.change(Metric::Win, &r, 0);
        assert!(g.win.is_none());
        assert!(Metric::Win.projected(&r, &Record::default()).is_none());
        assert!(Metric::Pr.value(&r).is_none());
    }
}
