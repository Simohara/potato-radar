//! Transient display data only. One owner for the lifetime of a live JointRunner.
mod race;
mod receipt;
use crate::joint::JointDisplay;
use radar_joint::Session;
use receipt::{Lead, Minute, Sample, Stamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Important {
    pub version: u8,
    pub seq: u64,
    pub second: i32,
    pub arrival: u32,
    /// Delivered battle second, retained as a dated entry until the end of the forecast window.
    pub heavy: Option<i32>,
    pub urgent: bool,
    /// Our capture of their base, then theirs of ours. Zero means no invasion.
    pub home: Option<[u16; 2]>,
    pub slipped: Option<bool>,
}

#[derive(Clone, Copy, PartialEq)]
struct Request<'a> {
    battle: &'a str,
    viewer: i64,
    seats: &'a [i64],
    version: &'a str,
    at: Stamp,
    arrival: u32,
}

// No untrusted packet fields, executable plug-ins or extra bytes in rr_push.
struct Provider {
    library: &'static str,
    contract: u32,
    read: for<'a> fn(&'a Session, Request<'a>) -> Option<(Request<'a>, bool)>,
}
const APPROVED: &[Provider] = &[Provider {
    library: radar_joint::LIB_ID,
    contract: 1,
    read: |s, q| {
        s.heavy(q.at.seq, q.arrival, q.viewer, q.seats)
            .map(|flag| (q, flag))
    },
}];
impl Provider {
    fn read(&self, s: &Session, q: Request<'_>) -> bool {
        self.library == radar_joint::LIB_ID
            && self.contract == 1
            && q.at.t == 300
            && (self.read)(s, q).is_some_and(|(echo, yes)| echo == q && yes)
    }
}

// reply if this revision cannot account for every seat or either team has <2 afloat.
fn possible(live: &Value, seats: &[i64]) -> bool {
    let Some(weights) = live["ship_weights"].as_array().filter(|a| a.len() <= 24) else {
        return false;
    };
    let Some(rows) = live["players"].as_array().filter(|r| r.len() == 24) else {
        return false;
    };
    let mut alive = [0; 2];
    let mut covered = 0u32;
    for row in weights {
        let Some(index) = row["account"]
            .as_i64()
            .and_then(|id| seats.iter().position(|v| *v == id))
        else {
            return false;
        };
        if covered & (1 << index) != 0
            || row["ally"].as_bool() != Some(index < 12)
            || !row["seen"].is_boolean()
            || !row["hp"]
                .as_f64()
                .is_some_and(|hp| (0.0..=1.0).contains(&hp))
        {
            return false;
        }
        covered |= 1 << index;
    }
    let mut seen = 0u32;
    for row in rows {
        let Some(index) = row["account"]
            .as_i64()
            .and_then(|id| seats.iter().position(|v| *v == id))
        else {
            return false;
        };
        seen |= 1 << index;
        match row.get("sunk") {
            Some(Value::Null) if covered & (1 << index) != 0 => alive[index / 12] += 1,
            Some(t) if t.as_i64().is_some_and(|s| (0..=300).contains(&s)) => {}
            _ => return false,
        }
    }
    seen.count_ones() == 24 && alive.iter().all(|n| *n >= 2)
}

fn bars(live: &Value, team: i64) -> Option<[f64; 2]> {
    let zones = live["zones"].as_array()?;
    if zones.len() != 2 {
        return None;
    }
    let mut seen = [false; 2];
    let mut p = [0.; 2];
    for z in zones {
        let owner = z[0].as_i64()?;
        let invader = z[1].as_i64()?;
        let value = z[2].as_f64()?;
        if !(0..=1).contains(&owner) || (invader != 1 - owner && !(value == 0. && invader == -1)) {
            return None;
        }
        let i = usize::from(owner == team);
        if std::mem::replace(&mut seen[i], true) {
            return None;
        }
        p[i] = value;
    }
    Some(p)
}

#[derive(Default)]
pub(crate) struct Observer {
    last: Option<Stamp>,
    team: Option<i64>,
    minute: Minute,
    binding: Option<(String, i64, Vec<i64>, String)>,
    lead: Lead,
    race: race::Race,
    disabled: bool,
    provider: Option<&'static Provider>,
}
impl Observer {
    pub fn negotiated() -> Self {
        let provider = APPROVED
            .iter()
            .find(|p| radar_joint::HEAVY_V1 && p.library == radar_joint::LIB_ID && p.contract == 1);
        Self {
            provider,
            ..Self::default()
        }
    }
    pub fn missing(&mut self, j: &mut JointDisplay, second: Option<i64>) -> bool {
        self.race.withdraw();
        self.lead = Lead::default();
        if second == Some(300) {
            self.minute.invalidate_revision();
        } else {
            self.minute.cancel();
        }
        j.important.take().is_some()
    }
    pub fn stop(&mut self, j: &mut JointDisplay) -> bool {
        self.disabled = true;
        j.important.take().is_some()
    }
    pub fn idle(&mut self, j: &mut JointDisplay, quiet: Duration) -> bool {
        let before = j.important;
        if let Some(last) = self.last {
            let ms = last
                .ms
                .saturating_add(quiet.as_millis().min(u32::MAX as u128) as u32);
            if quiet > Duration::from_secs(2) {
                self.race.withdraw();
                if last.t == 300 || quiet >= Duration::from_secs(10) {
                    self.minute.cancel()
                }
            }
            self.lead.expire(ms);
            if quiet >= Duration::from_secs(10) {
                self.lead = Lead::default()
            }
            if let Some(f) = &mut j.important {
                if quiet > Duration::from_secs(2) {
                    f.home = None
                }
                if !self.lead.visible() {
                    f.slipped = None
                }
                f.urgent &= self.minute.active(Stamp { ms, ..last });
                if self.minute.issued.is_none() {
                    f.heavy = None
                }
                if f.heavy.is_none() && f.home.is_none() && f.slipped.is_none() {
                    j.important = None
                }
            }
        }
        before != j.important
    }

    pub fn observe(
        &mut self,
        j: &mut JointDisplay,
        session: &Session,
        meta: &Value,
        live: &Value,
        seq: u64,
        clock: f64,
    ) -> bool {
        let before = j.important;
        if self
            .binding
            .as_ref()
            .is_some_and(|(battle, viewer, seats, version)| {
                j.battle.as_ref() != Some(battle)
                    || j.viewer != Some(*viewer)
                    || j.seats != *seats
                    || meta["game_version_xml"].as_str() != Some(version)
                    || !j.active
                    || j.lib_id != radar_joint::LIB_ID
                    || meta["source_kind"] != "live"
                    || meta["service"] != "wg"
                    || meta["match_group"] != "pvp"
            })
        {
            return self.stop(j);
        }
        j.important = self.read(j, session, meta, live, seq, clock);
        before != j.important
    }

    fn read(
        &mut self,
        j: &JointDisplay,
        session: &Session,
        meta: &Value,
        live: &Value,
        seq: u64,
        clock: f64,
    ) -> Option<Important> {
        if self.disabled
            || !j.active
            || meta["source_kind"] != "live"
            || meta["service"] != "wg"
            || meta["match_group"] != "pvp"
            || j.lib_id != radar_joint::LIB_ID
            || j.seats.len() != 24
        {
            return None;
        }
        let version = meta["game_version_xml"].as_str()?;
        if !["13699633", "13699747"].iter().any(|build| {
            version
                .split(',')
                .map(str::trim)
                .eq(["15", "11", "0", *build])
        }) {
            return None;
        }
        let battle = j.battle.as_deref()?;
        let viewer = j.viewer?;
        if battle.is_empty() || viewer <= 0 || !j.seats[..12].contains(&viewer) {
            return None;
        }
        let Some(t) = live["sec"]
            .as_i64()
            .filter(|t| (0..1200).contains(t) && live["stage"] == 0)
        else {
            if self.last.is_some() {
                self.disabled = true
            }
            return None;
        };
        let t = t as i32;
        let team = live["my_team"].as_i64().filter(|x| (0..=1).contains(x));
        if team.is_none()
            || (self.team.is_some() && team != self.team)
            || !(0.0..86400.).contains(&clock)
            || clock == 0.
        {
            self.disabled = true;
            return None;
        }
        self.team = team;
        let mut at = Stamp {
            t,
            seq,
            ms: (clock * 1000.).round() as u32,
        };
        let current = j.curve.last().copied().filter(|&(s, arrival, p, d)| {
            s == t
                && at.ms.abs_diff(arrival) <= 1
                && (0.0..=1.).contains(&p)
                && (0.0..=1.).contains(&d)
        });
        if let Some((_, arrival, _, _)) = current {
            at.ms = at.ms.max(arrival);
        }
        if let Some(old) = self.last.replace(at) {
            if old.t > t || old.ms > at.ms || seq <= old.seq {
                self.disabled = true;
                return None;
            }
            if at.ms - old.ms >= 10000 {
                self.minute.cancel();
                self.lead = Lead::default()
            }
        }
        let yes = t == 300
            && self.provider.is_some()
            && possible(live, &j.seats)
            && current.is_some_and(|(_, arrival, _, _)| {
                let q = Request {
                    battle,
                    viewer,
                    seats: &j.seats,
                    version,
                    at,
                    arrival,
                };
                self.provider
                    .is_some_and(|provider| provider.read(session, q))
            });
        if yes && self.binding.is_none() {
            self.binding = Some((
                battle.to_owned(),
                viewer,
                j.seats.clone(),
                version.to_owned(),
            ));
        }
        self.minute.take(at, yes);
        let Some((_, arrival, raw, shown)) = current else {
            self.lead = Lead::default();
            self.race.withdraw();
            self.minute.cancel();
            return None;
        };
        let urgent = self.minute.active(at);
        let heavy = self.minute.issued.filter(|_| t < 480).map(|x| x.t);
        let home = self.race.take(at, bars(live, team?), false);
        let grade = j
            .volatility
            .filter(|v| v.level <= 3 && (0.0..=1.).contains(&v.probability))
            .map(|v| (v.second, v.level));
        let slipped = self.lead.take(
            Sample {
                at,
                raw,
                shown,
                grade,
            },
            urgent
                || home.is_some()
                || shown < 0.30
                || (!j.sink_rows.is_empty() && j.sink_sec == t as u32),
        );
        (heavy.is_some() || home.is_some() || slipped.is_some()).then_some(Important {
            version: 1,
            seq,
            second: t,
            arrival,
            heavy,
            urgent,
            home,
            slipped,
        })
    }
}

#[cfg(test)]
impl Observer {
    pub(crate) fn fixture(&mut self, bad_echo: bool) {
        static ACCEPT: Provider = Provider {
            library: radar_joint::LIB_ID,
            contract: 1,
            read: |_, q| Some((q, true)),
        };
        static STALE: Provider = Provider {
            library: radar_joint::LIB_ID,
            contract: 1,
            read: |_, mut q| {
                q.at.seq -= 1;
                Some((q, true))
            },
        };
        self.provider = Some(if bad_echo { &STALE } else { &ACCEPT });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn at(t: i32) -> Stamp {
        Stamp {
            seq: t as u64,
            t,
            ms: t as u32 * 1000,
        }
    }
    #[test]
    fn important_minute_final_revision_and_deadlines() {
        for (revision, t, gap, expected) in [
            (true, 301, 0, true),
            (true, 302, 2000, true),
            (true, 303, 1500, false),
            (true, 301, 2001, false),
            (false, 301, 800, false),
        ] {
            let mut m = Minute::default();
            assert!(!m.take(at(300), !revision));
            assert!(!m.take(
                Stamp {
                    seq: 301,
                    ..at(300)
                },
                revision
            ));
            let close = Stamp {
                seq: 302,
                t,
                ms: 300000 + gap,
            };
            assert_eq!(m.take(close, true), expected);
            assert_eq!(m.active(close), expected);
            assert!(!m.take(at(300), true));
            assert!(!m.take(at(302), true));
            assert!(!m.active(Stamp {
                ms: close.ms + 5000,
                ..close
            }));
            assert!(!m.active(close));
        }
        let mut m = Minute::default();
        m.take(at(300), true);
        m.cancel();
        assert!(!m.take(at(301), true));
    }
    #[test]
    fn important_live_seats_cannot_be_guessed() {
        let seats = (112..124).chain(100..112).collect::<Vec<_>>();
        let mut live = crate::sink::tests::live(0, 300, &[]);
        assert!(possible(&live, &seats));
        let mut incomplete = live.clone();
        incomplete["ship_weights"].as_array_mut().unwrap().pop();
        assert!(!possible(&incomplete, &seats));
        incomplete["ship_weights"] = Value::Null;
        assert!(!possible(&incomplete, &seats));
        for i in 0..11 {
            live["players"][i]["sunk"] = json!(290);
        }
        assert!(!possible(&live, &seats));
        live["players"][0]["sunk"] = Value::Null;
        assert!(possible(&live, &seats));
        live["players"][1]["account"] = json!(100);
        assert!(!possible(&live, &seats));
    }

    #[test]
    fn important_home_sides_and_invalid_bars() {
        let z = json!({"zones":[[1,0,0.92],[0,1,0.96]]});
        assert_eq!(bars(&z, 1), Some([0.96, 0.92]));
        assert_eq!(bars(&z, 0), Some([0.92, 0.96]));
        for bad in [
            json!([[0, 1, 0.9], [0, 1, 0.9]]),
            json!([[0, 0, 0.9], [1, 0, 0.9]]),
            json!([[1, 0, 0.9], [0, null, 0.8]]),
            json!([[1, 0, 0.9], [0, 1, 0.8], [0, 1, 0.6]]),
        ] {
            assert!(bars(&json!({"zones":bad}), 0).is_none());
        }
    }
    fn race(elapsed: bool) -> race::Race {
        let mut r = race::Race::default();
        for i in 0..=3 {
            let p = Some([0.90 + i as f64 / 100., 0.84 + i as f64 / 100.]);
            let result = r.take(at(600 + i), p, elapsed);
            assert_eq!(
                result,
                if !elapsed && i == 3 {
                    Some([7, 13])
                } else {
                    None
                }
            );
        }
        r
    }
    #[test]
    fn important_race_independent_seconds_interrupt_once() {
        assert_eq!(
            race(true).take(at(604), Some([0.94, 0.88]), true),
            Some([6, 12])
        );
        for bad in [
            None,
            Some([1., 0.88]),
            Some([0.93, 0.88]),
            Some([0.94, 0.87]),
            Some([0.94, 0.90]),
            Some([0.929, 0.88]),
            Some([f64::NAN, 0.88]),
        ] {
            assert_eq!(race(false).take(at(604), bad, false), None);
        }
        let mut r = race(false);
        for (i, p) in [
            [0.88, 0.88],
            [0.89, 0.90],
            [0.90, 0.91],
            [0.91, 0.92],
            [0.92, 0.83],
            [0.93, 0.84],
            [0.94, 0.85],
            [0.95, 0.86],
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                r.take(at(604 + i as i32), Some(p), false),
                if i == 3 { Some([9, 8]) } else { None }
            );
        }
        let mut r = race(false);
        assert!(r.take(at(606), Some([0.96, 0.90]), false).is_none());
        let mut r = race::Race::default();
        for seq in 1..6 {
            assert!(r
                .take(
                    Stamp { seq, ..at(500) },
                    Some([0.9 + seq as f64 / 100., 0.]),
                    false
                )
                .is_none());
        }
    }
    #[test]
    fn important_no_visible_drop_no_note() {
        let mut l = Lead::default();
        for t in 120..132 {
            let x = Sample {
                at: at(t),
                raw: if t < 130 { 0.92 } else { 0.65 },
                shown: 0.64,
                grade: Some((130, 1)),
            };
            assert_eq!(l.take(x, false), None);
        }
    }
    #[test]
    fn important_lead_phases_revision_and_recovery() {
        for (t, level, p, ok) in [
            (130, 1, 0.69, true),
            (130, 0, 0.69, false),
            (130, 1, 0.70, false),
            (420, 2, 0.71, true),
            (420, 1, 0.71, false),
            (780, 1, 0.76, true),
            (780, 1, 0.79, false),
        ] {
            for ours in [true, false] {
                let mut l = Lead::default();
                let sample = |s, p| {
                    let raw = if ours { p } else { 1. - p };
                    Sample {
                        at: at(s),
                        raw,
                        shown: raw,
                        grade: Some((t, level)),
                    }
                };
                for s in t - 15..t {
                    l.take(sample(s, 0.92), false);
                }
                assert_eq!(l.take(sample(t, p), false), None);
                assert_eq!(l.take(sample(t + 1, p), false), ok.then_some(ours));
                assert_eq!(l.take(sample(t + 1, p + 0.01), false), None);
                assert_eq!(l.take(sample(t + 2, p), false), None);
            }
        }
    }
}
