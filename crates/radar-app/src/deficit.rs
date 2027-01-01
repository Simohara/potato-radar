//! Below 30%, the largest negative terms of 当前 or, without a matched breakdown, what the board says we are
use crate::battle::*;
use crate::lang::{fmt, t};
use radar_core::live::away::{moved, shift, Away};

pub const AMOUNTS: [&str; 10] = ["舰况与交火", "比分", "占点", "位置与视野", "其余局面", "综合局势", "双方战绩", "其余开局因素", "之前的战况", "显示平滑"];

/// The points we are behind by before the score is a reason.
const SCORE_GAP: f64 = 100.0;
/// The battle second the teammates' damage says something from, and the share of our known damage with a name on it.
const MATES_FROM: f64 = 330.0;
const MATES_NAMED: f64 = 0.8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reason {
    /// One parent of 当前 and its contribution in percentage points.
    Factor(&'static str, f64),
    /// Ships lost, ours and theirs.
    Sunk(usize, usize),
    /// Points behind.
    Score(f64),
    /// Zones the enemy holds.
    Zones(usize),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Deficit {
    /// The time of the breakdown, absent for board facts.
    pub at: Option<i32>,
    /// Each only while it is against us, in the order told; at most one of a kind.
    pub reasons: Vec<Reason>,
    /// What the allies outside the user's division dealt over what they usually would have by now, in tens of percent:
    /// background, never a reason. Of all of them or None: the text does not say that somebody is missing from it.
    pub mates: Option<f64>,
}

/// Use the headline itself, even while the goal's hysteresis keeps the previous line.
/// Without an explanation the old rules for board facts and room under the goal still apply.
pub fn told(m: &Model, goal: Option<Goal>, chance: Option<f64>, explain: bool) -> Option<Deficit> {
    if m.ended || m.past.is_some() {
        return None;
    }
    let f = m.frame.as_ref()?;
    let low = chance.is_some_and(|p| (0.0..0.30).contains(&p));
    if low && explain && let Some(d) = from_stand(m, f) {
        return Some(d);
    }
    (matches!(goal, Some(Goal::Base(_) | Goal::Even(_))) && m.weighed().is_some()).then(|| if low { of(m) } else { Deficit::default() })
}

/// Both 当前 and the column apply disconnections at the snapshot's time, not at the newest frame.
pub fn shown(away: &[Away], p: f64, sec: i32) -> f64 {
    match shift(away, sec.into()) {
        0.0 => p,
        d => 100.0 * moved(p / 100.0, d),
    }
}

/// "+1.2", "−15.2". Keep rounding identical in both places.
pub fn points(v: f64) -> String {
    match (v * 10.0).round() / 10.0 {
        0.0 => "0".into(),
        r => format!("{}{:.1}", if r < 0.0 { "−" } else { "+" }, r.abs()),
    }
}

fn source(m: &Model) -> Option<(&JointDisplay, &radar_cli::story::Story, i32)> {
    let (b, j) = (m.battle.as_ref()?, m.shown_joint()?);
    if m.ended || m.stalled || b.mode != "pvp" || !j.same_seats(b)
        || j.battle.as_ref()? != &b.id()? || j.viewer? != b.viewer()?.parse::<i64>().ok()? {
        return None;
    }
    let frame = m.frame.as_ref()?.sec?.floor();
    let story = j.story.as_ref()?;
    let latest = j.curve.last()?.0;
    if !(0.0..=1200.0).contains(&frame) || story.t < 0 || story.t.max(latest) > frame as i32
        || !j.curve.windows(2).all(|w| w[0].0 < w[1].0) {
        return None;
    }
    Some((j, story, frame as i32))
}

fn matched(j: &JointDisplay, t: i32, p: f64) -> Option<f64> {
    let k = j.curve.binary_search_by_key(&t, |c| c.0).ok()?;
    let screen = 100.0 * j.curve[k].3;
    let actual = shown(&j.away, p, t);
    ((0.0..=100.0).contains(&p) && (0.0..=100.0).contains(&screen)
        && (actual - screen).abs() <= 1e-6).then_some(actual)
}

fn stand(j: &JointDisplay, story: &radar_cli::story::Story, now: i32) -> Option<f64> {
    let s = story.stand.as_ref()?;
    let sum = 50.0 + s.amounts.iter().sum::<f64>() + s.hidden + s.personal;
    if !(0..=story.t).contains(&s.t) || now - s.t > 40 || !sum.is_finite() || (sum - s.p).abs() > 1e-6 {
        return None;
    }
    matched(j, s.t, s.p)
}

fn window(j: &JointDisplay, story: &radar_cli::story::Story) -> Option<f64> {
    let w = story.window.as_ref()?;
    if w.from < 0 || w.t <= w.from || w.t > story.t { return None; }
    let mut sum = w.rest;
    for part in w.main.iter().chain(&w.parts) {
        if part.kind != radar_cli::story::Kind::Change { return None; }
        sum += part.v;
    }
    if !sum.is_finite() || (w.p[1] - w.p[0] - sum).abs() > 1e-6 { return None; }
    Some(matched(j, w.t, w.p[1])? - matched(j, w.from, w.p[0])?)
}

/// Validate at read time, even when the story worker hasn't sent a new packet.
/// Keep dated history separate from "just now". Never edit the prediction or the news feed.
pub(crate) fn checked<'a>(m: &Model, s: &'a radar_cli::story::Story) -> std::borrow::Cow<'a, radar_cli::story::Story> {
    use radar_cli::story::Kind;
    use std::borrow::Cow;
    let mut out = Cow::Borrowed(s);
    let src = source(m);
    if src.is_none() && s.origin.is_some() { out.to_mut().origin = None; }
    let current = src.and_then(|(j, s, now)| stand(j,s,now)).is_some();
    let delta = src.and_then(|(j,s,_)| window(j,s));
    if !current && s.stand.is_some() { out.to_mut().stand = None; }
    if delta.is_none() && s.window.is_some() { out.to_mut().window = None; }
    let now = src.map_or(s.t, |(_,_,now)| now);
    let valid = |(at, p): &(i32, radar_cli::story::Part)| match p.kind {
        Kind::Change => delta.is_some() && s.window.as_ref().is_some_and(|w| {
            *at == w.t && now - w.t <= 30 && (w.main.as_ref() == Some(p) && delta.is_some_and(|v| v * p.v > 0.0) || w.parts.contains(p))
        }),
        Kind::Now => current && s.stand.as_ref().is_some_and(|v| v.t == *at),
        Kind::Past(..) => current && s.stand.as_ref().is_some_and(|v| *at <= v.t && v.past.contains(p)),
    };
    if s.rows.iter().chain(&s.extra).any(|r| r.part.as_ref().is_some_and(|p| !valid(p))) {
        let copy = out.to_mut();
        for rows in [&mut copy.rows, &mut copy.extra] {
            rows.retain_mut(|r| {
                if r.part.as_ref().is_some_and(|p| !valid(p)) { r.part = None; }
                r.part.is_some() || r.fact.is_some()
            });
        }
    }
    out
}

fn from_stand(m: &Model, f: &Live) -> Option<Deficit> {
    let b = m.battle.as_ref()?;
    let (j, story, now) = source(m)?;
    let displayed = stand(j, story, now)?;
    let s = story.stand.as_ref()?;
    if displayed >= 50.0 { return None; }
    // Neither the events of 刚才 nor the children of 综合局势 are additional contributions.
    let mut losses: Vec<_> = AMOUNTS.into_iter().zip(s.amounts)
        .chain([("隐藏战绩估计", s.hidden), ("个人修正", s.personal), ("掉线", displayed - s.p)])
        .filter(|&(_, v)| v <= -1.0).collect();
    losses.sort_by(|a, b| a.1.total_cmp(&b.1));
    if losses.is_empty() {
        return None;
    }
    let reasons = losses.into_iter().take(2).map(|(name, v)| Reason::Factor(name, v)).collect();
    Some(Deficit { at: Some(s.t), reasons, mates: mates(m, b, f) })
}

fn of(m: &Model) -> Deficit {
    let (Some(b), Some(f)) = (&m.battle, &m.frame) else { return Deficit::default() };
    let mut reasons = Vec::new();
    // health is no reason: of an enemy out of view the frame has the share he was last seen with, of one never seen 1
    reasons.extend(sunk(m, b, f).filter(|(ours, theirs)| ours > theirs).map(|(ours, theirs)| Reason::Sunk(ours, theirs)));
    let score = |team: usize| f.score.get(team).copied().flatten();
    let gap = f.my_team.filter(|my| *my < 2).and_then(|my| Some(score(1 - my)? - score(my)?));
    reasons.extend(gap.filter(|g| g.is_finite() && *g >= SCORE_GAP).map(Reason::Score));
    let held = |owner: &str| f.zone_weights.iter().filter(|z| z.owner == owner).count();
    reasons.extend(Some(held("enemy")).filter(|n| *n > held("ally")).map(Reason::Zones));
    Deficit { at: None, reasons, mates: mates(m, b, f) }
}

fn account(p: &Player) -> Option<i64> {
    p.account_id.as_ref()?.parse().ok()
}
/// As the roster strikes him out: whoever lost his weight is sunk.
fn afloat(f: &Live, account: i64) -> bool {
    f.ship_weights.iter().any(|w| w.account == account)
}

/// Ships lost, ours and theirs; None when that cannot be told of everyone.
fn sunk(m: &Model, b: &Battle, f: &Live) -> Option<(usize, usize)> {
    if f.ship_weights.is_empty() {
        return None;
    }
    let has = |t: &Team, a: i64| t.players.iter().any(|p| account(p) == Some(a));
    let mut lost = (0, 0);
    for p in m.did.iter().filter(|p| !afloat(f, p.account)) {
        if has(&b.allies, p.account) {
            lost.0 += 1;
        } else if has(&b.enemies, p.account) {
            lost.1 += 1;
        } else {
            return None;
        }
    }
    Some(lost)
}

fn mates(m: &Model, b: &Battle, f: &Live) -> Option<f64> {
    f.sec.filter(|s| *s >= MATES_FROM)?;
    m.named.first().copied().flatten().filter(|n| *n >= MATES_NAMED)?;
    let me = b.allies.players.iter().find(|p| p.is_self).and_then(account)?;
    let division = f.divisions.iter().find(|d| d.ally && d.accounts.contains(&me));
    // a log from before 2026-12-16 says that there is a division, not who is in it
    if division.is_none() && f.own.as_ref().is_some_and(|o| o.division) {
        return None;
    }
    let (mut dealt, mut due) = (0.0, 0.0);
    for p in &b.allies.players {
        let id = match account(p) {
            Some(id) if id == me || division.is_some_and(|d| d.accounts.contains(&id)) => continue,
            Some(id) => id,
            None if p.status == "bot" => continue,
            // a player not found, or not yet: he would be missing from the figure
            None => return None,
        };
        let now = m.did.iter().find(|x| x.account == id)?;
        // none of a ship without an expected value
        // it grows on after he sank, as his colour has it: what he no longer deals is what the side is short of
        due += now.due.filter(|d| d.is_finite() && *d >= 0.0)?;
        dealt += now.dealt();
    }
    let share = dealt / due;
    (due > 0.0 && share.is_finite()).then(|| (share.max(0.0) * 10.0).round() * 10.0)
}

impl Deficit {
    /// As long as the reasons get: twelve a side, a thousand points, six zones.
    pub fn longest() -> Deficit {
        Deficit { at: None, reasons: vec![Reason::Sunk(12, 10), Reason::Score(999.0), Reason::Zones(6)], mates: None }
    }

    /// The teammates dealt what they usually do or more: no part of the reasons, on a line of its own.
    pub fn mates_apart(&self) -> bool {
        self.mates.is_some_and(|share| share >= 100.0)
    }

    /// In the window's language, with the snapshot time or 劣势来自 before the reasons, the teammates last.
    pub fn said(&self) -> Vec<String> {
        let mut said: Vec<String> = self.reasons.iter().map(|r| match r {
            Reason::Factor(name, v) => format!("{} {}", t(name), points(*v)),
            Reason::Sunk(ours, theirs) => fmt("沉船 {} 比 {}", &[&ours.to_string(), &theirs.to_string()]),
            Reason::Score(gap) => fmt("落后 {} 分", &[&format!("{gap:.0}")]),
            Reason::Zones(n) => fmt("敌方占 {} 点", &[&n.to_string()]),
        }).collect();
        if let Some(sec) = self.at {
            said.insert(0, mmss(sec.into()));
        } else if let Some(first) = said.first_mut() {
            *first = fmt("劣势来自：{}", &[first]);
        }
        said.extend(self.mates.map(|share| fmt("队友输出约为平时的 {}%", &[&format!("{share:.0}")])));
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;
    use radar_core::live::divisions as div;

    /// Three a side at 10:00, allies 1 (the user), 2 and 3, enemies 11 to 13, all afloat and level; everyone is due
    /// 40,000 and has dealt it, all of it with a name on it.
    fn level() -> Model {
        let player = |id: i64| serde_json::json!({"name": id.to_string(), "account_id": id.to_string(), "is_self": id == 1, "status": "ready", "flags": {},
            "ship": {"id": "1", "name": "Ship", "kind": "Cruiser", "tier": 10}});
        let team = |ids: [i64; 3]| serde_json::json!({"players": ids.map(player)});
        let battle = serde_json::json!({"map": "x", "date_time": "", "win": {}, "allies": team([1, 2, 3]), "enemies": team([11, 12, 13])});
        let ids = [1, 2, 3, 11, 12, 13];
        let frame = Live {
            sec: Some(600.0),
            my_team: Some(1),
            p: Some(0.2),
            score: vec![Some(500.0), Some(500.0)],
            ship_weights: ids.map(|account| ShipWeight { account, ally: account < 10, hp: 1.0, seen: true, dp: 0.0 }).into(),
            zone_weights: ["ally", "enemy", "neutral"].into_iter().enumerate().map(|(zone, owner)| ZoneWeight { zone, owner: owner.into(), if_ours: None, if_theirs: None }).collect(),
            ..Default::default()
        };
        Model {
            battle: Some(serde_json::from_value(battle).unwrap()),
            frame: Some(frame),
            did: ids.map(|account| PlayerNow { account, damage: 40_000.0, due: Some(40_000.0), ..Default::default() }).into(),
            named: vec![Some(1.0), Some(1.0)],
            ..Default::default()
        }
    }
    fn frame(m: &mut Model) -> &mut Live {
        m.frame.as_mut().unwrap()
    }
    fn sink(m: &mut Model, account: i64, at: Option<f64>) {
        frame(m).ship_weights.retain(|w| w.account != account);
        m.did.iter_mut().find(|p| p.account == account).unwrap().sunk = at;
    }
    fn own(division: bool) -> Option<Own> {
        Some(Own { with: 0.3, without: 0.2, target: 1e5, dealt: 0.0, division, even: Some(1e5), sure: Some(2e5), credit: 0.0 })
    }

    #[test]
    fn each_reason_counts_only_against_us_and_from_its_threshold_on() {
        let reasons = |m: &Model| of(m).reasons;
        let mut m = level();
        assert_eq!(reasons(&m), []);
        // ships: the same number lost is none, more of ours is; ours first
        sink(&mut m, 2, Some(300.0));
        assert_eq!(reasons(&m), [Reason::Sunk(1, 0)]);
        sink(&mut m, 11, Some(310.0));
        assert_eq!(reasons(&m), []);
        sink(&mut m, 12, Some(320.0));
        assert_eq!(reasons(&m), []);
        // the score: 99 behind is none, 100 is, ahead never; we are team 1 here
        for (theirs, want) in [(599.0, vec![]), (600.0, vec![Reason::Score(100.0)]), (100.0, vec![])] {
            frame(&mut m).score[0] = Some(theirs);
            assert_eq!(reasons(&m), want, "{theirs}");
        }
        // zones: as many as ours is none, more is
        let mut m = level();
        frame(&mut m).zone_weights[2].owner = "enemy".into();
        assert_eq!(reasons(&m), [Reason::Zones(2)]);
        frame(&mut m).zone_weights[1].owner = "ally".into();
        assert_eq!(reasons(&m), []);
    }

    #[test]
    fn the_reasons_keep_their_order_and_the_teammates_come_last() {
        let mut m = level();
        sink(&mut m, 1, Some(300.0));
        frame(&mut m).score = vec![Some(730.0), Some(500.0)];
        frame(&mut m).zone_weights[2].owner = "enemy".into();
        let all = of(&m);
        assert_eq!(all.reasons, [Reason::Sunk(1, 0), Reason::Score(230.0), Reason::Zones(2)]);
        assert_eq!(all.said(), ["劣势来自：沉船 1 比 0", "落后 230 分", "敌方占 2 点", "队友输出约为平时的 100%"]);
        // without a reason the teammates are not made one; with nothing to say there is nothing
        assert_eq!(of(&level()).said(), ["队友输出约为平时的 100%"]);
        assert!(Deficit::default().said().is_empty());
        for (lang, first, last) in [
            (Lang::En, "Behind: ships lost 1 to 0", "Allies' dmg ~100% of usual"),
            (Lang::Ja, "劣勢の理由：沈没 1対0", "味方の与ダメは普段の約100%"),
            (Lang::Tw, "劣勢來自：沉船 1 比 0", "隊友輸出約為平時的 100%"),
        ] {
            crate::lang::set(lang);
            let said = all.said();
            assert_eq!((said[0].as_str(), said[3].as_str()), (first, last));
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn the_teammates_show_late_enough_and_seen_enough() {
        let at = |sec: f64, named: Option<f64>| {
            let mut m = level();
            frame(&mut m).sec = Some(sec);
            m.named[0] = named;
            of(&m).mates
        };
        assert_eq!([at(329.0, Some(0.8)), at(330.0, Some(0.79)), at(330.0, None), at(330.0, Some(f64::NAN))], [None; 4]);
        assert_eq!(at(330.0, Some(0.8)), Some(100.0));
    }

    #[test]
    fn the_teammates_are_added_up_without_the_user_and_his_division() {
        let mut m = level();
        // what the user dealt changes nothing; the surplus of one makes up for the shortfall of another
        m.did[0].damage = 900_000.0;
        (m.did[1].damage, m.did[2].damage, m.did[2].credit) = (0.0, 50_000.0, 7_000.0);
        assert_eq!(of(&m).mates, Some(70.0)); // 57 of 80
        frame(&mut m).own = own(true);
        let mate = |accounts| vec![div::Division { ally: true, accounts, points: 0.0, record: None, kind: div::Kind::Plain, core: None }];
        frame(&mut m).divisions = mate(vec![1, 2]);
        assert_eq!(of(&m).mates, Some(140.0)); // 57 of 40
        // the whole side in the division, and a log that does not say who is in it
        frame(&mut m).divisions = mate(vec![1, 2, 3]);
        assert_eq!(of(&m).mates, None);
        frame(&mut m).divisions = Vec::new();
        assert_eq!(of(&m).mates, None);
    }

    /// The figure is of all the teammates or of none: one without a due is not left out of it unsaid.
    #[test]
    fn one_teammate_without_a_due_takes_the_figure_and_leaves_the_reasons() {
        let mut m = level();
        frame(&mut m).score = vec![Some(730.0), Some(500.0)];
        m.did[1].damage = 0.0;
        assert_eq!(of(&m).mates, Some(50.0));
        let broken: [fn(&mut Model); 5] = [
            |m| m.did[1].due = None,
            |m| m.did[1].due = Some(f64::NAN),
            |m| m.did[1].due = Some(f64::INFINITY),
            |m| m.did[1].due = Some(-1.0),
            |m| m.did.retain(|p| p.account != 2),
        ];
        for (n, broken) in broken.into_iter().enumerate() {
            let mut m = Model { battle: m.battle.clone(), frame: m.frame.clone(), did: m.did.clone(), named: m.named.clone(), ..Default::default() };
            broken(&mut m);
            assert_eq!(of(&m), Deficit { at: None, reasons: vec![Reason::Score(230.0)], mates: None }, "{n}");
        }
        // the user and his division are not in it, so nothing is asked of theirs
        (m.did[0].due, m.did[1].due) = (None, None);
        frame(&mut m).divisions = vec![div::Division { ally: true, accounts: vec![1, 2], points: 0.0, record: None, kind: div::Kind::Plain, core: None }];
        assert_eq!(of(&m).mates, Some(100.0));
        frame(&mut m).divisions.clear();
        // a player whose account is not known is one of them; a bot is not
        m.battle.as_mut().unwrap().allies.players[1].account_id = None;
        for (status, mates) in [("not_found", None), ("ready", None), ("bot", Some(100.0))] {
            m.battle.as_mut().unwrap().allies.players[1].status = status.into();
            assert_eq!(of(&m).mates, mates, "{status}");
        }
    }

    #[test]
    fn a_sunk_teammate_is_short_of_what_he_no_longer_deals() {
        let mut m = level();
        m.did[1].damage = 20_000.0;
        assert_eq!(of(&m).mates, Some(80.0)); // 60 of 80
        // sunk at 5:00: his due by then would make it 100% of a side that lost for sinking early (user, 2026-12-25)
        sink(&mut m, 2, Some(300.0));
        assert_eq!(of(&m).mates, Some(80.0));
        // sunk before a reconnect, at a second nobody knows
        m.did[1].sunk = None;
        assert_eq!(of(&m).mates, Some(80.0));
    }

    #[test]
    fn what_is_missing_says_nothing() {
        let m = Model::default();
        assert_eq!(of(&m), Deficit::default());
        let broken: [fn(&mut Model); 8] = [
            |m| (m.did, m.named) = (Vec::new(), Vec::new()),
            |m| m.did.iter_mut().for_each(|p| p.due = None),
            |m| m.did.iter_mut().for_each(|p| p.due = Some(0.0)),
            |m| m.did.iter_mut().for_each(|p| p.due = Some(f64::NAN)),
            |m| m.did.iter_mut().for_each(|p| p.damage = f64::NAN),
            |m| m.did.iter_mut().for_each(|p| p.damage = f64::INFINITY),
            |m| m.battle.as_mut().unwrap().allies.players.clear(),
            |m| m.battle.as_mut().unwrap().allies.players.iter_mut().for_each(|p| p.account_id = Some("x".into())),
        ];
        for (n, broken) in broken.into_iter().enumerate() {
            let mut m = level();
            broken(&mut m);
            assert_eq!(of(&m).mates, None, "{n}");
        }
        // no score, half a score, a team there is none of
        for (my_team, score) in [(None, vec![Some(900.0), Some(1.0)]), (Some(1), vec![Some(900.0)]), (Some(1), vec![Some(900.0), None]), (Some(7), vec![Some(900.0), Some(1.0)]), (Some(1), vec![Some(f64::NAN), Some(1.0)])] {
            let mut m = level();
            (frame(&mut m).my_team, frame(&mut m).score) = (my_team, score);
            assert_eq!(of(&m).reasons, []);
        }
        // a sunk ship of nobody in the roster: the count of either side may be short
        let mut m = level();
        m.did.push(PlayerNow { account: 99, ..Default::default() });
        sink(&mut m, 2, Some(300.0));
        assert_eq!(of(&m).reasons, []);
        // no weights at all are no news of the ships, not the loss of all
        let mut m = level();
        frame(&mut m).ship_weights.clear();
        assert_eq!(of(&m).reasons, []);
        // a negative figure is not told as one
        let mut m = level();
        m.did.iter_mut().for_each(|p| p.damage = -5.0);
        assert_eq!(of(&m).mates, Some(0.0));
    }

    #[test]
    fn told_only_under_the_goal_below_30_percent_of_a_running_battle() {
        let even = Some(Goal::Even(1e5));
        let mut m = level();
        for goal in [even, Some(Goal::Base(1e5))] {
            assert!(told(&m, goal, Some(0.29), true).is_some_and(|d| d.mates.is_some()));
        }
        // the room without a word in it
        for chance in [Some(0.30), None] {
            assert_eq!(told(&m, even, chance, true), Some(Deficit::default()));
        }
        for (goal, chance) in [(Some(Goal::Sure(2e5)), Some(0.28)), (Some(Goal::Done), Some(0.2)), (None, Some(0.2))] {
            assert_eq!(told(&m, goal, chance, true), None, "{goal:?} {chance:?}");
        }
        // before 2:00 the chance is the forecast's
        frame(&mut m).sec = Some(119.0);
        sink(&mut m, 2, Some(100.0));
        assert_eq!(told(&m, even, Some(0.2), true), None);
        frame(&mut m).sec = Some(120.0);
        assert_eq!(told(&m, even, Some(0.2), true).unwrap().said(), ["劣势来自：沉船 1 比 0"]);
        m.ended = true;
        assert_eq!(told(&m, even, Some(0.2), true), None);
        (m.ended, m.past) = (false, Some((None, None)));
        assert_eq!(told(&m, even, Some(0.2), true), None);
    }
}
