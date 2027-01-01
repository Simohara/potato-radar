//! Personal random-battle summaries. No model calls or requests for other players.
use super::{
    summary::{day_of, Rooms},
    Row,
};
use crate::{cache::PlayerCache, expected::ExpectedMap, fetch::Combat, game::Region};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::SystemTime};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub total: Combat,
    pub xp: Option<u64>,
    pub rated: u64,
    #[serde(default, skip_serializing_if = "Rooms::empty")]
    pub rooms: Rooms,
    actual: [f64; 3],
    expected: [f64; 3],
}

impl Record {
    fn ratio(actual: f64, expected: f64) -> Option<f64> {
        let value = actual / expected;
        (expected.is_finite() && expected > 0. && value.is_finite() && value >= 0.).then_some(value)
    }

    /// Accumulate raw counters and expectations, never average daily percentages or PR.
    pub fn merge(&mut self, other: &Self) {
        self.total.battles += other.total.battles;
        self.total.wins += other.total.wins;
        self.total.damage += other.total.damage;
        self.total.frags += other.total.frags;
        self.total.survived += other.total.survived;
        self.xp = match (self.xp, other.xp) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or_default() + b.unwrap_or_default()),
        };
        self.rated += other.rated;
        self.rooms.merge(other.rooms);
        for i in 0..3 {
            self.actual[i] += other.actual[i];
            self.expected[i] += other.expected[i];
        }
    }

    pub fn damage_ratio(&self) -> Option<f64> {
        Self::ratio(self.actual[0], self.expected[0])
    }

    pub fn frag_ratio(&self) -> Option<f64> {
        Self::ratio(self.actual[1], self.expected[1])
    }

    fn include(&mut self, ship: &str, c: Combat, table: &ExpectedMap) {
        let Some(e) = table.get(ship) else { return };
        let expected = [e.damage, e.frags, e.win_rate / 100.0];
        if c.wins > c.battles || e.win_rate > 100. || !expected.iter().all(|v| v.is_finite() && *v > 0.0) {
            return;
        }
        self.rated += c.battles;
        for (i, v) in [c.damage, c.frags, c.wins].into_iter().enumerate() {
            self.actual[i] += v as f64;
            self.expected[i] += expected[i] * c.battles as f64;
        }
    }

    pub fn win(&self) -> Option<f64> {
        if self.total.battles == 0 || self.total.wins > self.total.battles {
            return None;
        }
        Some(100.0 * self.total.wins as f64 / self.total.battles as f64)
    }

    /// WoWS Numbers https://wows-numbers.com/personal/rating/
    /// Repeat the observed ship mix and results. PR itself is not a per-battle average.
    pub fn projected_pr(&self, pace: &Self, games: u32) -> Option<f64> {
        if self.rated == 0 || (games > 0 && pace.rated == 0) {
            return None;
        }
        let factor = games as f64 / pace.rated.max(1) as f64;
        let norm = |i: usize, floor: f64| {
            let ratio = Self::ratio(
                self.actual[i] + factor * pace.actual[i],
                self.expected[i] + factor * pace.expected[i],
            )?;
            Some(((ratio - floor) / (1.0 - floor)).max(0.0))
        };
        let score = 700.0 * norm(0, 0.4)? + 300.0 * norm(1, 0.1)? + 150.0 * norm(2, 0.7)?;
        score.is_finite().then_some(score)
    }

    pub fn pr(&self) -> Option<f64> {
        self.projected_pr(self, 0)
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub career: Option<Record>,
    #[serde(default)]
    pub career_at: u64,
    #[serde(default, alias = "before_week")]
    pub before_window: Record,
    pub age_hours: u64,
    pub local: Record,
    pub month: Record,
    /// Local game days, oldest first, including days without replays.
    #[serde(default)]
    pub days: Vec<(String, Record)>,
}

impl Profile {
    pub fn period(&self, count: usize) -> &[(String, Record)] {
        &self.days[self.days.len().saturating_sub(count)..]
    }

    pub fn pace(&self, count: usize) -> Record {
        if count == 30 && self.days.len() < 30 {
            return self.month; // Older servers supplied just seven daily records.
        }
        let mut result = Record::default();
        for (_, day) in self.period(count) {
            result.merge(day);
        }
        result
    }
}

#[derive(Default)]
pub struct Snapshot {
    // Keep only one player's aggregate, never all of players.json between requests.
    cached: Option<((Region, i64, SystemTime, Option<SystemTime>), Option<(u64, Record)>)>,
}

impl Snapshot {
    fn career(&mut self, data: &Path, region: Region, id: i64, table: &ExpectedMap) -> Option<(u64, Record)> {
        let path = data.join("players.json");
        let key = (
            region,
            id,
            path.metadata().ok()?.modified().ok()?,
            data.join("expected.json").metadata().and_then(|m| m.modified()).ok(),
        );
        if let Some((prev, value)) = self.cached {
            if prev == key {
                return value;
            }
        }
        let cache = PlayerCache::load(Some(path));
        let value = cache.personal(region, id).map(|(at, p)| {
            let mut record = Record {
                total: p.overall,
                xp: p.base_xp,
                ..Default::default()
            };
            for (ship, &stats) in &p.ships {
                record.include(ship, stats, table);
            }
            (at, record)
        });
        self.cached = Some((key, value));
        value
    }

    pub fn profile(&mut self, data: &Path, region: Region, id: i64, rows: &[Row], now: &str, table: &ExpectedMap) -> Profile {
        let mut profile = Profile::default();
        if let Some((at, record)) = self.career(data, region, id, table) {
            profile.career = Some(record);
            profile.career_at = at;
            let secs = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            profile.age_hours = secs.saturating_sub(at) / 3600;
        }
        let today = day_of(now);
        profile.days = (0..90)
            .rev()
            .map(|age| (super::summary::civil(today - age), Record::default()))
            .collect();
        for r in rows
            .iter()
            .filter(|r| r.mode == "pvp" && r.account == Some(id) && !r.owner_inferred && r.region.is_none_or(|a| a == region))
        {
            let age = today - day_of(&r.start);
            if age < 0 {
                continue;
            }
            let c = Combat {
                battles: 1,
                wins: r.win.into(),
                damage: r.damage as u64,
                frags: r.kills.into(),
                survived: r.alive.into(),
            };
            let mut battle = Record {
                total: c,
                xp: Some(r.xpw as u64),
                ..Default::default()
            };
            battle.include(&r.ship, c, table);
            battle.rooms.add(r);
            profile.local.merge(&battle);
            if age < 30 {
                profile.month.merge(&battle);
            }
            let bucket = profile
                .days
                .iter_mut()
                .rev()
                .nth(age as usize)
                .map(|(_, rec)| rec)
                .unwrap_or(&mut profile.before_window);
            bucket.merge(&battle);
        }
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_records_keep_empty_days_and_use_the_six_am_boundary() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let mut r: Row = serde_json::from_value(fixture["rows"][0].clone()).unwrap();
        r.account = Some(42);
        r.region = Some(Region::Asia);
        r.owner_inferred = false;
        r.mode = "pvp".into();
        r.win = false;
        r.draw = false;
        r.log.without = Some(0.625);
        r.damage = 10000.;
        r.kills = 2;
        let table = ExpectedMap::from([(
            r.ship.clone(),
            crate::expected::Expected {
                damage: 5000.,
                frags: 1.,
                win_rate: 50.,
            },
        )]);
        let rows = [
            "2026-10-04T05:59:00",
            "2026-10-04T06:00:00",
            "2026-12-26T05:59:00",
            "2027-01-01T05:59:00",
            "2027-01-01T06:00:00",
        ]
        .map(|t| Row {
            start: t.into(),
            ..r.clone()
        });
        let p = Snapshot::default().profile(
            Path::new("tests/fixtures"),
            Region::Asia,
            42,
            &rows,
            "2027-01-01T10:00:00",
            &table,
        );
        assert_eq!(p.local.total.battles, 5);
        assert_eq!(p.pace(7).total.battles, 2);
        assert_eq!(p.pace(30).total.battles, 3);
        assert_eq!(p.pace(90).total.battles, 4);
        for (n, start) in [(7, 3), (30, 2), (90, 1)] {
            let expected = super::super::summary::lean(&rows[start..].iter().collect::<Vec<_>>());
            assert_eq!(super::super::summary::room_figures(p.pace(n).rooms), expected);
        }
        let mut total = p.before_window;
        assert_eq!(total.total.battles, 1);
        for (_, day) in &p.days {
            total.merge(day);
        }
        assert_eq!(total.total, p.local.total);
        assert_eq!(total.pr(), p.local.pr());
        let week = p.period(7);
        assert_eq!(week[0].0, "2026-12-26");
        assert_eq!(week[0].1.win(), None);
        assert_eq!(week[5].1.win(), Some(0.));
        assert_eq!(week[6].1.total.battles, 1);
        assert_eq!(week[6].1.damage_ratio(), Some(2.));
        assert_eq!(week[6].1.frag_ratio(), Some(2.));
        assert!(week[6].1.pr().unwrap() > 2000.);
    }

    #[test]
    fn invalid_counters_and_unusable_expectations_have_no_score() {
        let mut r = Record {
            rated: 1,
            ..Default::default()
        };
        r.total.battles = 1;
        r.total.wins = 2;
        assert_eq!(r.win(), None);
        assert_eq!(r.pr(), None);
        r.actual = [1.; 3];
        r.expected = [1e-320, 1., 0.5];
        assert_eq!(r.pr(), None);
        assert_eq!(r.damage_ratio(), None);
    }

    #[test]
    fn mixed_history_only_counts_confirmed_random_battles_for_the_selected_account() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let mut r: Row = serde_json::from_value(fixture["rows"][0].clone()).unwrap();
        r.account = Some(42);
        r.region = Some(Region::Asia);
        r.owner_inferred = false;
        r.mode = "pvp".into();
        r.start = "2026-12-31T13:00:00".into();
        r.win = true;
        let mut rows = vec![r; 10000];
        for chunk in rows.as_chunks_mut::<10>().0 {
            chunk[1].account = Some(43);
            chunk[2].region = Some(Region::Eu);
            chunk[3].owner_inferred = true;
            chunk[4].mode = "ranked".into();
            chunk[5].start = "2027-01-01T12:00:00".into();
            chunk[6].account = None;
            chunk[7].start = "2026-12-01T13:00:00".into();
            chunk[8].start = "2026-01-01T13:00:00".into();
            chunk[9].win = false;
        }
        let p = Snapshot::default().profile(
            Path::new("tests/fixtures"),
            Region::Asia,
            42,
            &rows,
            "2026-12-31T18:00:00",
            &ExpectedMap::default(),
        );
        assert_eq!(p.local.total.battles, 4000);
        assert_eq!(p.local.win(), Some(75.));
        assert_eq!(p.pace(7).win(), Some(50.));
        assert_eq!(p.pace(30).total.battles, 2000);
        assert_eq!(p.pace(90).total.battles, 3000);
        assert_eq!(p.before_window.total.battles, 1000);
        assert_eq!(p.local.pr(), None);
    }

    #[test]
    fn published_example_and_weighted_projection() {
        let r = Record {
            rated: 5,
            actual: [378514., 6., 4.],
            expected: [255630.39253205, 3.5246025926305, 2.5225789741604],
            ..Default::default()
        };
        assert_eq!(r.pr().unwrap().round(), 2238.);
        assert!(r.projected_pr(&Record::default(), 100).is_none());
        assert_eq!(r.projected_pr(&r, 100).unwrap().round(), 2238.);
        let double = Record {
            actual: [2., 2., 2.],
            expected: [2., 2., 2.],
            rated: 2,
            ..Default::default()
        };
        let zero = Record {
            actual: [0.; 3],
            ..double
        };
        assert_eq!(double.pr(), Some(1150.));
        assert_eq!(zero.projected_pr(&double, 2).unwrap().round(), 250.);
    }
}
