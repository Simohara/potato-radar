//! optional: a backend without it leaves the window as it was. Nothing here is computed again or made up: what is
//! missing stays missing. Rows are matched by account, never by their place in a list.
use crate::battle::{Battle, JointDisplay, Model, Player, PlayerNow};
use serde::Deserialize;

/// 局势易变: how likely the chance on screen is to move by 15 points or more, either way, within 60 s.
#[derive(Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Volatility {
    /// The battle second it was said for: 120, then every 5.
    pub second: i32,
    pub probability: f64,
    /// 0 low .. 3 very high, as the library grades it: never worked out from `probability`.
    pub level: u8,
    pub first_alert: bool,
}
impl Volatility {
    pub fn said(&self) -> &'static str {
        ["局势易变 · 低", "局势易变 · 中", "局势易变 · 高", "局势易变 · 很高"][usize::from(self.level.min(3))]
    }
    /// 高 and 很高: yellow and blinking (user, 2026-12-24: "高的时候变色闪烁").
    pub fn high(&self) -> bool {
        self.level >= 2
    }
    /// Where there is no room for `said`.
    pub fn short(&self) -> &'static str {
        ["易变 · 低", "易变 · 中", "易变 · 高", "易变 · 很高"][usize::from(self.level.min(3))]
    }
}

/// A player's damage so far as the backend's live strategy estimates it. `source` and `reason` are for debugging.
#[derive(Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct DamageLive {
    pub account: i64,
    /// None = unknown.
    pub value: Option<f64>,
    /// "decided_guarded", "pvp_final", "final3", "d19", or "records": only what was seen, a lower bound.
    pub source: String,
    pub second: i32,
    pub reason: Option<String>,
}

/// A player's damage as estimated from the whole recording once the battle is over.
#[derive(Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
pub struct DamageFinal {
    pub account: i64,
    pub final3: Option<f64>,
    pub decided_guarded: Option<f64>,
    pub pvp_final: Option<f64>,
}

/// A player's damage, by how well it is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dealt {
    /// The game's own number, 0 as well.
    Exact(f64),
    /// Estimated: while the battle runs, or after it.
    Live(f64),
    After(f64),
    /// He dealt this much or more: what this client saw.
    Floor(f64),
    Unknown,
}

/// The grid 局势易变 is said on, and how much later than the live frame its answer may come.
const STEP: i32 = 5;
const GRACE: f64 = 2.0;

fn sane(v: Option<f64>) -> Option<f64> {
    v.filter(|v| v.is_finite() && *v >= 0.0)
}

impl JointDisplay {
    /// The decoder orders seats within each team. The UI independently sorts ships.
    pub(crate) fn same_seats(&self, b: &Battle) -> bool {
        if (!self.lib_id.is_empty() && self.lib_id != radar_cli::LIVE_LIBRARY)
            || b.allies.players.len() != 12 || b.enemies.players.len() != 12 || self.seats.len() != 24
            || b.everyone().filter(|p| p.is_self).count() != 1 {
            return false;
        }
        let bound = self.story_seats.as_deref();
        if bound.is_some_and(|ids| ids != self.seats) { return false; }
        self.seats.iter().enumerate().all(|(i, id)| {
            let team = if i < 12 { &b.allies } else { &b.enemies };
            let matches = |p: &Player| p.account_id.as_deref().and_then(|s| s.parse().ok()) == Some(*id);
            *id > 0 && !self.seats[..i].contains(id) && if bound.is_some() {
                team.players.iter().any(matches)
            } else {
                // An older sender cannot attest a different permutation.
                matches(&team.players[i % 12])
            }
        })
    }

    /// Whether it is of `b`, seen by the same player. A backend that does not say is believed.
    fn is_of(&self, b: &Battle) -> bool {
        let same = |said: Option<String>, ours: Option<String>| said.is_none() || ours.is_none() || said == ours;
        same(self.battle.clone(), b.id()) && same(self.viewer.map(|v| v.to_string()), b.viewer().map(str::to_string))
    }
    fn newest(&self) -> Option<i32> {
        self.curve.last().map(|c| c.0)
    }
}

impl Model {
    /// The newest snapshot; false when it is of another battle or another player's view, and dropped. 局势易变 comes every
    /// 5 s only: between two the last one stays, unless the session stopped or went back in time.
    pub fn take_joint(&mut self, mut j: JointDisplay) -> bool {
        if self.battle.as_ref().is_some_and(|b| !j.is_of(b)) {
            return false;
        }
        if j.volatility.is_none() && j.active {
            let kept = self.joint.as_ref().filter(|old| old.active).and_then(|old| old.volatility);
            j.volatility = kept.filter(|v| j.newest().is_none_or(|now| now >= v.second));
        }
        if let Some(old) = self.joint.as_ref()
            && old.battle == j.battle && old.viewer == j.viewer
            && (old.newest() > j.newest() || old.rev > j.rev || old.important.zip(j.important).is_some_and(|(a,b)| a.seq > b.seq))
        {
            j.important = None;
        }
        self.joint = Some(j);
        true
    }

    /// Never infer an alert from a story, the win estimate or the sink list.
    pub(crate) fn important(&self) -> Option<radar_cli::important::Important> {
        let j = self.shown_joint()?;
        let b = self.battle.as_ref()?;
        let frame = self.frame.as_ref()?;
        let mut f = j.important?;
        let &(second, arrival, raw, shown) = j.curve.last()?;
        if self.ended || self.stalled || frame.stage != Some(0) || b.mode != "pvp"
            || j.battle.as_ref()? != &b.id()? || j.viewer? != b.viewer()?.parse::<i64>().ok()?
            || j.lib_id != radar_cli::LIVE_LIBRARY || !j.same_seats(b) || f.version != 1 || f.seq == 0
            || (second, arrival) != (f.second, f.arrival) || frame.sec? != f64::from(second)
            || !self.clock.is_finite() || ((self.clock * 1000.).round() - f64::from(arrival)).abs() > 1.
            || j.display_p != Some(shown) || j.p != Some(raw)
        {
            return None;
        }
        f.heavy = f.heavy.filter(|t| (301..=302).contains(t) && (*t..480).contains(&second));
        f.urgent &= f.heavy.is_some_and(|t| second - t < 5);
        f.home = f.home.filter(|&[a, b]| a != b && a.max(b) <= 1200
            && [a,b].iter().any(|t| (1..=15).contains(t)));
        f.slipped = f.slipped.filter(|&ours| !f.urgent && f.home.is_none()
            && if ours { shown > 0.5 && raw > 0.5 } else { shown < 0.5 && raw < 0.5 });
        Some(f)
    }

    /// Player details may be opened after sorting the roster. Match the whole identity,
    /// including the side. The last verified cumulative score survives a connection gap.
    pub fn combat_entry(&self, b: &Battle, p: &Player) -> Option<&radar_cli::combat::Player> {
        let j = self.shown_joint()?;
        let snapshot = j.combat.as_ref()?;
        if b.mode != "pvp" || b.allies.players.len() != 12 || b.enemies.players.len() != 12
            || j.battle.as_ref()? != &b.id()? || j.viewer? != b.viewer()?.parse::<i64>().ok()?
            || !snapshot.valid() || j.newest()? != snapshot.second
            || !snapshot.players.iter().map(|row| row.account as i64).eq(j.seats.iter().copied())
        {
            return None;
        }
        if !self.ended {
            let age = self.frame.as_ref()?.sec? - f64::from(snapshot.second);
            if !age.is_finite() || age < 0.0 {
                return None;
            }
        }
        let account = p.account_id.as_deref()?.parse::<u64>().ok()?;
        let ship = p.ship.id.parse::<u64>().ok()?;
        let row = snapshot.players.iter().find(|r| r.account == account && r.ship == ship)?;
        let team = if row.ally { &b.allies } else { &b.enemies };
        team.players.iter().any(|member| member.account_id == p.account_id && member.ship.id == p.ship.id)
            .then_some(row)
    }

    /// The first prediction may precede the live curve. Its identity is still mandatory.
    pub fn top_six(&self, b: &Battle, p: &Player) -> Option<f64> {
        let j = self.joint.as_ref()?;
        let lineup = j.lineup.as_ref()?;
        let account = p.account_id.as_deref()?.parse::<u64>().ok()?;
        if p.is_self || j.viewer? as u64 == account || self.past.is_some() || !j.active || b.mode != "pvp"
            || b.allies.players.len() != 12 || b.enemies.players.len() != 12
            || j.battle.as_ref()? != &b.id()? || j.viewer? != b.viewer()?.parse::<i64>().ok()?
            || !lineup.valid()
        {
            return None;
        }
        // Live frames and joint snapshots are delivered separately. Once combat starts,
        // wait for the locked estimate even if the first running frame has no timer yet.
        if !lineup.locked && (self.ended || self.stalled || !self.frame.as_ref().is_some_and(|frame| {
            matches!(frame.stage, Some(1 | 2)) && frame.sec.is_none()
        })) {
            return None;
        }
        let view = lineup.current()?;
        if !view.players.iter().map(|row| row.account as i64).eq(j.seats.iter().copied()) {
            return None;
        }
        let ship = p.ship.id.parse::<u64>().ok()?;
        let row = view.players.iter().find(|row| row.account == account && row.ship == ship)?;
        let side = if row.ally { &b.allies } else { &b.enemies };
        side.players.iter().any(|q| q.account_id == p.account_id && q.ship.id == p.ship.id)
            .then_some(row.probability)
    }

    /// Random battles alone have more than the win chance.
    pub fn random(&self) -> bool {
        self.battle.as_ref().is_none_or(|b| matches!(b.mode.as_str(), "" | "pvp"))
    }

    /// 局势易变 beside the live chance, and whether it is out of date: the next one is overdue, or the stream stands still.
    pub fn volatility(&self) -> Option<(Volatility, bool)> {
        if self.ended || self.past.is_some() || !self.random() {
            return None;
        }
        let j = self.shown_joint()?;
        let v = j.volatility.filter(|v| v.second >= 120 && (0.0..=1.0).contains(&v.probability))?;
        let overdue = j.newest().is_some_and(|now| now > v.second + STEP);
        let behind = self.frame.as_ref().and_then(|f| f.sec).is_some_and(|now| now > f64::from(v.second + STEP) + GRACE);
        Some((v, overdue || behind || self.stalled))
    }

    /// 倒计时预览: the chance before the battle starts, by what is known by then. 开局预判 stays what it is.
    pub fn preview(&self) -> Option<f64> {
        let waiting = self.frame.as_ref().and_then(|f| f.sec).is_none_or(|sec| sec <= 0.0);
        // once the headline is the new model's opening chance, that is this very number
        if !waiting || self.ended || self.stalled || self.past.is_some() || self.opening_p().is_some() || self.battle.as_ref()?.mode == "clan" {
            return None;
        }
        self.joint.as_ref().filter(|j| j.active && j.curve.is_empty())?.preview.filter(|p| (0.0..=1.0).contains(p))
    }

    /// The battle is over, or was one with no win chance to end (an operation) whose estimates after it have come.
    fn over(&self) -> bool {
        self.ended
            || self.past.is_some()
            || ((self.frame.is_none() || self.battle.as_ref().is_some_and(Battle::allies_only))
                && self.joint.as_ref().is_some_and(|j| !j.damage_final.is_empty()))
    }

    /// What `p` dealt. The real number first; then an estimate, never below what was seen of him; then what was seen.
    /// The estimate after a battle is never one of a running battle, nor the other way round.
    pub fn dealt(&self, p: &Player, did: &PlayerNow) -> Dealt {
        let seen = did.dealt();
        if did.exact {
            return Dealt::Exact(seen);
        }
        let account = p.account_id.as_deref().and_then(|a| a.parse::<i64>().ok()).unwrap_or(0);
        if self.over() {
            if let Some(v) = self.damage_after(account) {
                return Dealt::After(v.max(seen));
            }
        } else if let Some(v) = self.damage_est(account) {
            return Dealt::Live(v.max(seen));
        }
        if seen > 0.0 { Dealt::Floor(seen) } else { Dealt::Unknown }
    }

    /// The live estimate for `account`: the backend's strategy where it has one, else D19's, whose 0 says nothing. A
    /// ranked or a clan battle has none.
    pub fn damage_est(&self, account: i64) -> Option<f64> {
        self.damage_est_inner(account, false)
    }

    /// Live estimate even after `ended` flips, so `goal_progress` keeps the last complete live division total when
    /// settlement lacks `settled_credit`.
    pub fn live_damage_est(&self, account: i64) -> Option<f64> {
        self.damage_est_inner(account, true)
    }

    fn damage_est_inner(&self, account: i64, allow_over: bool) -> Option<f64> {
        let mode = self.battle.as_ref().map_or("", |b| b.mode.as_str());
        if (!allow_over && self.over()) || self.stalled || account == 0 || matches!(mode, "ranked" | "clan") {
            return None;
        }
        let j = self.joint.as_ref()?;
        if let Some(row) = j.damage_live.iter().find(|r| r.account == account) {
            return sane(row.value).filter(|_| row.source != "records");
        }
        if !j.active || j.d19_stop.is_some() {
            return None;
        }
        j.damage_est.iter().find(|r| r.0 == account).map(|r| f64::from(r.1)).filter(|v| *v > 0.0)
    }

    /// The estimate once the battle is over: 行动 has teammates only, a random battle each side's own first.
    fn damage_after(&self, account: i64) -> Option<f64> {
        let (j, b) = (self.joint.as_ref()?, self.battle.as_ref()?);
        let row = j.damage_final.iter().find(|r| r.account == account && account != 0)?;
        let ours = b.allies.players.iter().any(|p| p.account_id.as_deref() == Some(account.to_string().as_str()));
        match b.mode.as_str() {
            "" | "pvp" if ours => sane(row.decided_guarded).or(sane(row.pvp_final)),
            "" | "pvp" => sane(row.pvp_final).or(sane(row.decided_guarded)),
            "ranked" | "clan" => None,
            _ => sane(row.final3).filter(|_| ours),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::{fixture, play};

    fn model() -> Model {
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        m.ended = false;
        m
    }
    fn at(m: &mut Model, sec: f64) {
        m.frame.as_mut().unwrap().sec = Some(sec);
    }
    fn joint(sec: i32, volatility: Option<Volatility>) -> JointDisplay {
        JointDisplay { rev: 1, active: true, p: Some(0.6), display_p: Some(0.6), curve: vec![(sec, 0, 0.6, 0.6)], volatility, ..Default::default() }
    }
    fn said(second: i32) -> Option<Volatility> {
        Some(Volatility { second, probability: 0.62, level: 2, first_alert: false })
    }

    #[test]
    fn an_old_backend_leaves_every_new_field_out() {
        let j: JointDisplay = serde_json::from_str(r#"{"rev":3,"active":true,"p":0.6,"display_p":0.6,"curve":[[180,0,0.6,0.6]],"damage_est":[],"d19_stop":null}"#).unwrap();
        assert_eq!((j.volatility, j.preview, j.battle.clone(), j.viewer), (None, None, None, None));
        assert!(j.damage_live.is_empty() && j.damage_final.is_empty());
        let mut m = model();
        at(&mut m, 180.0);
        assert!(m.take_joint(j) && m.volatility().is_none() && m.display_p() == Some(0.6));
    }

    #[test]
    fn volatility_starts_at_two_minutes_and_greys_past_the_next_step() {
        let mut m = model();
        at(&mut m, 119.0);
        m.take_joint(joint(119, None));
        assert_eq!(m.volatility(), None, "hidden before the first");
        // one said too early is no answer
        m.take_joint(joint(119, said(119)));
        assert_eq!(m.volatility(), None);
        at(&mut m, 120.0);
        m.take_joint(joint(120, said(120)));
        assert_eq!(m.volatility().map(|v| (v.0.second, v.0.said(), v.1)), Some((120, "局势易变 · 高", false)));
        // nothing new: the last one stays, through the next step, and is out of date past it
        for (sec, stale) in [(121, false), (125, false), (126, true)] {
            at(&mut m, f64::from(sec));
            m.take_joint(joint(sec, None));
            assert_eq!(m.volatility().map(|v| (v.0.second, v.1)), Some((120, stale)), "{sec}");
        }
        m.take_joint(joint(126, said(125)));
        assert_eq!(m.volatility().map(|v| v.1), Some(false));
        // the model's answers stop while the battle goes on
        at(&mut m, 133.0);
        assert_eq!(m.volatility().map(|v| v.1), Some(true));
        at(&mut m, 126.0);
        m.stalled = true;
        assert_eq!(m.volatility().map(|v| v.1), Some(true));
    }

    #[test]
    fn volatility_goes_with_its_session_battle_and_mode() {
        let on = || {
            let mut m = model();
            at(&mut m, 180.0);
            m.take_joint(joint(180, said(180)));
            assert!(m.volatility().is_some());
            m
        };
        let mut m = on();
        m.take_joint(JointDisplay { active: false, ..joint(181, None) });
        assert_eq!(m.volatility(), None);
        m.take_joint(joint(182, None));
        assert_eq!(m.volatility(), None, "a session begun again has not said it");
        // read again from an earlier second: what was said later is not known yet
        let mut m = on();
        m.take_joint(joint(150, None));
        assert_eq!(m.volatility(), None);
        for mode in ["ranked", "clan", "pve"] {
            let mut m = on();
            m.battle.as_mut().unwrap().mode = mode.into();
            assert_eq!(m.volatility(), None, "{mode}");
        }
        for over in [|m: &mut Model| m.ended = true, |m: &mut Model| m.past = Some((None, None))] {
            let mut m = on();
            over(&mut m);
            assert_eq!(m.volatility(), None);
        }
        assert_eq!([0, 1, 2, 3, 9].map(|level| Volatility { level, ..Default::default() }.short()), ["易变 · 低", "易变 · 中", "易变 · 高", "易变 · 很高", "易变 · 很高"]);
    }

    #[test]
    fn a_snapshot_of_another_battle_or_view_is_dropped() {
        let mut m = model();
        let (id, me) = (m.battle.as_ref().unwrap().id(), m.battle.as_ref().unwrap().viewer().unwrap().parse::<i64>().unwrap());
        assert!(m.take_joint(JointDisplay { battle: id.clone(), viewer: Some(me), ..joint(180, None) }));
        for (battle, viewer) in [(Some("20200101_000000".to_string()), Some(me)), (id, Some(me + 1))] {
            assert!(!m.take_joint(JointDisplay { rev: 9, battle, viewer, ..joint(180, None) }));
            assert_eq!(m.joint.as_ref().unwrap().rev, 1);
        }
    }

    #[test]
    fn the_countdown_preview_ends_with_the_countdown() {
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        let j = JointDisplay { active: true, preview: Some(0.57), ..Default::default() };
        m.take_joint(j.clone());
        assert_eq!((m.preview(), m.joint_p()), (Some(0.57), None));
        assert_eq!(m.forecast(), fixture().win.margin, "it is not the forecast");
        m.take_joint(JointDisplay { preview: Some(0.57), ..joint(1, None) });
        assert_eq!(m.preview(), None, "the live chance has begun");
        play(&mut m);
        m.take_joint(j);
        assert_eq!(m.preview(), None, "the battle runs");
    }

    /// One ally and one enemy who are not the user, their accounts, and the battle running with nothing exact.
    fn two() -> (Model, Player, Player) {
        let m = model();
        let b = m.battle.as_ref().unwrap();
        let (a, e) = (b.allies.players.iter().find(|p| !p.is_self).unwrap().clone(), b.enemies.players[0].clone());
        (m, a, e)
    }
    fn id(p: &Player) -> i64 {
        p.account_id.as_ref().unwrap().parse().unwrap()
    }
    fn saw(p: &Player, damage: f64) -> PlayerNow {
        PlayerNow { account: id(p), damage, ..Default::default() }
    }

    #[test]
    fn damage_is_real_then_estimated_then_seen_then_unknown() {
        let (mut m, a, e) = two();
        assert_eq!(m.dealt(&a, &saw(&a, 0.0)), Dealt::Unknown);
        assert_eq!(m.dealt(&a, &saw(&a, 5_000.0)), Dealt::Floor(5_000.0));
        assert_eq!(m.dealt(&a, &PlayerNow { exact: true, ..saw(&a, 0.0) }), Dealt::Exact(0.0), "a real 0 is 0");
        // D19, by account whatever the order; its 0 says nothing; never below what was seen
        m.take_joint(JointDisplay { damage_est: vec![(id(&e), 0), (id(&a), 32_000)], ..joint(180, None) });
        assert_eq!(m.dealt(&a, &saw(&a, 5_000.0)), Dealt::Live(32_000.0));
        assert_eq!(m.dealt(&a, &saw(&a, 40_000.0)), Dealt::Live(40_000.0));
        assert_eq!(m.dealt(&a, &PlayerNow { exact: true, ..saw(&a, 9_000.0) }), Dealt::Exact(9_000.0));
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Unknown);
        // the backend's strategy goes before D19 and does not stop with it
        let live = |account, value, source: &str| DamageLive { account, value, source: source.into(), second: 180, reason: None };
        let j = m.joint.as_mut().unwrap();
        (j.damage_live, j.d19_stop) = (vec![live(id(&e), Some(21_000.0), "pvp_final"), live(id(&a), Some(5_000.0), "records")], Some("boundary".into()));
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Live(21_000.0));
        assert_eq!(m.dealt(&a, &saw(&a, 5_000.0)), Dealt::Floor(5_000.0), "records are what was seen");
        m.joint.as_mut().unwrap().damage_live = vec![live(id(&e), None, "pvp_final"), live(id(&a), Some(f64::NAN), "d19")];
        assert_eq!([m.dealt(&e, &saw(&e, 0.0)), m.dealt(&a, &saw(&a, 0.0))], [Dealt::Unknown; 2]);
        // the stream stands still: only what was seen holds
        m.joint.as_mut().unwrap().damage_live = vec![live(id(&e), Some(21_000.0), "pvp_final")];
        m.stalled = true;
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Unknown);
        m.stalled = false;
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Live(21_000.0));
        m.battle.as_mut().unwrap().mode = "ranked".into();
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Unknown, "a ranked battle has the win chance alone");
    }

    #[test]
    fn the_estimate_after_a_battle_is_picked_by_mode_and_side_and_never_shown_live() {
        let (mut m, a, e) = two();
        let row = |p: &Player| DamageFinal { account: id(p), final3: Some(1e4), decided_guarded: Some(2e4), pvp_final: Some(3e4) };
        let curve = m.curve.clone();
        m.take_joint(JointDisplay { damage_final: vec![row(&e), row(&a)], ..joint(180, None) });
        assert_eq!([m.dealt(&a, &saw(&a, 0.0)), m.dealt(&e, &saw(&e, 0.0))], [Dealt::Unknown; 2], "not while it runs");
        m.ended = true;
        let both = |m: &Model| [m.dealt(&a, &saw(&a, 0.0)), m.dealt(&e, &saw(&e, 0.0))];
        assert_eq!(both(&m), [Dealt::After(2e4), Dealt::After(3e4)]);
        assert_eq!(m.curve, curve);
        // settled: the real number
        assert_eq!(m.dealt(&a, &PlayerNow { exact: true, ..saw(&a, 7.0) }), Dealt::Exact(7.0));
        for (mode, want) in [("pve", [Dealt::After(1e4), Dealt::Unknown]), ("ranked", [Dealt::Unknown; 2])] {
            m.battle.as_mut().unwrap().mode = mode.into();
            assert_eq!(both(&m), want, "{mode}");
        }
        // one candidate missing: the other; all missing: unknown
        m.battle.as_mut().unwrap().mode = "pvp".into();
        m.joint.as_mut().unwrap().damage_final = vec![DamageFinal { decided_guarded: None, ..row(&a) }, DamageFinal { pvp_final: None, decided_guarded: None, ..row(&e) }];
        assert_eq!(both(&m), [Dealt::After(3e4), Dealt::Unknown]);
    }

    #[test]
    fn early_exit_operation_uses_damage_final_even_with_frame_and_stalled() {
        let (mut m, a, e) = two();
        m.battle.as_mut().unwrap().mode = "pve".into();
        m.stalled = true;
        assert!(m.frame.is_some() && !m.ended);
        let row = |p: &Player| DamageFinal { account: id(p), final3: Some(18_000.0), decided_guarded: Some(25_000.0), pvp_final: Some(30_000.0) };
        m.take_joint(JointDisplay { damage_final: vec![row(&a), row(&e)], ..joint(240, None) });
        assert_eq!(m.dealt(&a, &saw(&a, 4_000.0)), Dealt::After(18_000.0));
        assert_eq!(m.dealt(&e, &saw(&e, 0.0)), Dealt::Unknown);
    }
}
