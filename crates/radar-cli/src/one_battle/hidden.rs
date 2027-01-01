//! What this computer has seen of the hidden profiles, and what the server says of each player, put into what the
//! window is served: the rows, the teams' 均分 and the win chance. The log and the upload keep the raw view.
use crate::joint::JointDisplay;
use crate::serve::{parse_replay_stamp, Recent};
use radar_core::{
    battle::{self, BattleView, Guess},
    expected::ExpectedMap,
    fetch::Status,
    hidden::{self, Estimate},
    recorder,
    relay::{RecordingSeat, ShipClass},
    seen,
    ships::{Catalog, Ship},
    win,
};
use radar_model_sys::prepared as model;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

#[cfg(test)]
mod tests;

/// Require a unique recording seat and a live roster id. Never infer it from list order or a cached name.
pub(super) fn recording_account(
    arena: &radar_core::arena::Arena,
    accounts: &std::collections::HashMap<String, super::Roster>,
    region: radar_core::game::Region,
    personal: bool,
    catalog: &Catalog,
) -> Option<RecordingSeat> {
    use radar_core::game::Region;
    if !personal || region != Region::Eu || arena.match_group.as_deref() != Some("pvp") {
        return None;
    }
    let mut own = arena.vehicles.iter().filter(|v| v.relation == 0);
    let me = own.next()?;
    if own.next().is_some()
        || radar_core::arena::is_bot_name(&me.name)
        || arena.player_name.as_ref().is_some_and(|name| !name.eq_ignore_ascii_case(&me.name))
        || arena.vehicles.iter().filter(|v| v.name == me.name).count() != 1
    {
        return None;
    }
    let entry = accounts.get(&me.name)?;
    let id = entry.human?;
    if entry.has_bot || Region::from_account(id) != Some(region) || accounts.values().filter(|e| e.human == Some(id)).count() != 1 {
        return None;
    }
    Some(RecordingSeat { id: id.try_into().ok()?, class: eligible(&catalog.get(&me.ship_id))? })
}

fn eligible(ship: &Ship) -> Option<ShipClass> {
    hidden::prior(1, ship, None)?;
    match seen::class(&ship.kind)? {
        "bb" => Some(ShipClass::Bb),
        "ca" => Some(ShipClass::Ca),
        "cv" => Some(ShipClass::Cv),
        _ => None,
    }
}

/// What the server says of each by place in the roster, ours first, as log odds for our side. Never of the recorder, even if it
/// should say something: his own estimate and 个人修正 do.
pub(super) fn biases(ids: Vec<i64>, bias: Vec<f64>, ours: usize, me: Option<i64>) -> Vec<(i64, f64)> {
    let each = ids.into_iter().zip(bias).enumerate().filter(|(_, (id, _))| Some(*id) != me);
    each.map(|(i, (id, d))| (id, if i < ours { d } else { -d })).collect()
}

#[derive(Default)]
pub(super) struct Overlay {
    pub self_prior: Arc<OnceLock<(RecordingSeat, u16)>>,
    /// the recorder, so it stands in for what this computer has seen of the others hidden (`gap`).
    pub server: Arc<OnceLock<Vec<(i64, f64)>>>,
    // The battle second each ship sank, from the live lines: from there on its player adds nothing.
    sunk: RefCell<HashMap<i64, f64>>,
    history: Option<Arc<Recent>>,
    encounters: HashMap<i64, seen::Seen>,
    map: String,
    // How many of the server's two answers what is on screen has in it.
    rendered: Cell<u8>,
    non_pvp: Cell<bool>,
    own: RefCell<Option<(i64, String, Option<Estimate>)>>,
    // What the personal correction added to the forecast, and its sample size.
    personal: Cell<Option<(f64, f64)>>,
    // What it adds to the frames: the forecast counts everyone as solo, they know the divisions.
    aboard: Cell<Option<f64>>,
    carried: OnceCell<Option<(f64, f64)>>,
    // What the estimates of the others hidden add, and what the recorder's own does.
    gap: Cell<f64>,
    mine: Cell<Option<f64>>,
    own_battles: Option<OwnBattles>,
}

struct OwnBattles {
    id: String,
    openings: PathBuf,
    /// 共享个人修正.
    shared: bool,
    /// Log odds for our side at the opening; None until the user's own record is in.
    part: Cell<Option<f64>>,
    /// How often `part` has changed: each time the same joint numbers are other ones on screen.
    turns: Cell<u64>,
    hidden: Cell<bool>,
    kept: Cell<bool>,
}

fn logit(p: f64) -> Option<f64> {
    model::get(model::number(35, &[p]))
}

/// `p` moved by `d` log odds.
fn shift(p: f64, d: f64) -> f64 {
    if d == 0. || !d.is_finite() || !(p > 0. && p < 1.) {
        return p;
    }
    p / (p + (1. - p) * (-d).exp())
}

fn margin(tokens: &[win::Token], map: &str) -> Option<f64> {
    use radar_model_sys::{call, op};
    call::<_, Option<f64>>(op::MARGIN, &(tokens.to_vec(), map.to_owned())).flatten().and_then(logit)
}

fn put(t: &mut win::Token, pr: f64) {
    for field in ["pr", "score"] {
        t.vals.insert(field.into(), Some(model::number(17, &[pr])));
    }
}

impl Overlay {
    pub fn new(history: Option<Arc<Recent>>, encounters: HashMap<i64, seen::Seen>, map: &str) -> Self {
        Self { history, encounters, map: map.to_owned(), personal: Cell::new(Some((0., 0.))), ..Self::default() }
    }

    /// With 个人修正 for this battle: `data` is the folder with the openings.
    pub fn with_own(mut self, id: String, data: &Path, shared: bool) -> Self {
        self.own_battles = self.history.is_some().then(|| OwnBattles {
            id, openings: data.join(recorder::FILE), shared, part: Cell::default(), turns: Cell::default(), hidden: Cell::default(), kept: Cell::default(),
        });
        self
    }

    /// `part` anew for this lineup.
    fn measure(&self, view: &BattleView, known: &[(usize, Guess)], expected: &ExpectedMap) {
        let Some((own, history)) = self.own_battles.as_ref().zip(self.history.as_ref()) else { return };
        let mut seats = view.allies.players.iter().filter(|p| p.is_self);
        let me = seats.next().filter(|p| seats.next().is_none() && view.mode == "pvp" && p.ship.stand_in.is_none());
        own.hidden.set(me.is_some_and(|p| p.status == Status::Hidden));
        let who = me.and_then(|p| {
            let win_rate = match p.status {
                Status::Hidden => None,
                Status::Ready => Some(p.overall.as_ref()?.win_rate),
                _ => return None,
            };
            // what his own hidden record has added already, which the same battles are not to add again
            let estimate = known.iter().find(|(i, _)| view.allies.players.get(*i).is_some_and(|p| p.is_self)).filter(|_| self.mine.get().is_some());
            let estimate = estimate.and_then(|(_, guess)| Some((guess.pr, logit(self.local_moved(0.5, 0., (0., 0.)))? - logit(self.others_moved(0.5))?)));
            Some(recorder::Who { region: view.region, account: p.account_id.as_deref()?.parse().ok()?, win_rate, estimate })
        });
        let part = who.map(|who| {
            // only a hidden profile's results are held against the openings
            let openings = if who.win_rate.is_none() { recorder::openings(&own.openings) } else { HashMap::new() };
            let table = history.seen_table();
            let padded = |id: &str| table.as_ref().is_some_and(|t| t.has_bots(id));
            history.with_rows(|rows| recorder::correction(who, own.shared, &own.id, rows, padded, &openings, expected))
        });
        if own.part.replace(part).unwrap_or(0.) != part.unwrap_or(0.) {
            own.turns.set(own.turns.get() + 1);
        }
    }

    /// What is left of it at `sec`.
    fn own_part(&self, sec: f64) -> f64 {
        self.own_battles.as_ref().and_then(|own| own.part.get()).map_or(0., |whole| model::own_at(whole, sec))
    }

    /// The opening as it is shown but for 个人修正 and the estimate of the user's own record, kept from 2:00 on so that the
    /// result can be held against it. Tried again with the next number when the file cannot be written.
    fn keep_opening(&self, j: &JointDisplay) {
        let Some(own) = &self.own_battles else { return };
        if own.kept.get() || !own.hidden.get() || j.curve.last().is_none_or(|c| c.0 < 120) {
            return;
        }
        // stats that came after the start leave no opening: the first live number says the same
        let opening = j.opening.or(j.parts.as_ref().filter(|p| p.joint).map(|p| p.p)).or(j.curve.first().filter(|c| c.0 <= 120).map(|c| c.2));
        let Some(p) = opening.map(|p| shift(self.others_moved(p), self.told(0.))) else { return };
        match recorder::add(&own.openings, vec![recorder::Opening::new(&own.id, p)]) {
            Ok(_) => own.kept.set(true),
            Err(e) => eprintln!("这一局的开局胜率没存上，下一个数到时再试: {e}"),
        }
    }

    pub fn tables_changed(&self) {
        self.own.replace(None);
    }

    fn answered(&self) -> u8 {
        u8::from(self.self_prior.get().is_some()) + u8::from(self.server.get().is_some())
    }

    pub fn late(&self) -> bool {
        self.rendered.get() < self.answered()
    }

    /// What the server said of those still afloat at `sec`. It does not fade: beside the live number a player's part was
    /// measured at about its full size for as long as he is afloat, and at nothing from when he sinks.
    fn told(&self, sec: f64) -> f64 {
        let sunk = self.sunk.borrow();
        let afloat = |id: &i64| sunk.get(id).is_none_or(|at| *at > sec);
        self.server.get().map_or(0., |all| all.iter().filter(|(id, _)| afloat(id)).map(|(_, d)| d).sum())
    }

    pub fn reset_personal(&self) {
        self.personal.set(Some((0., 0.)));
        self.aboard.set(None);
    }

    pub fn personal(&self, p: f64, base: Option<f64>, n: f64) {
        self.personal.set(logit(p).zip(base.and_then(logit)).map(|(a, b)| (a - b, n)));
    }

    fn owner(&self, view: &BattleView, id: i64, ship: &Ship, catalog: &Catalog, expected: &ExpectedMap) -> Option<Estimate> {
        let local = self.history.as_ref().and_then(|history| {
            let before = parse_replay_stamp(&view.date_time)?;
            let mut cache = self.own.borrow_mut();
            if !cache.as_ref().is_some_and(|(a, s, _)| *a == id && *s == ship.id) {
                let result = history.with_rows(|rows| hidden::learn(rows, view.region, id, &before, ship, catalog, expected));
                *cache = Some((id, ship.id.clone(), result));
            }
            cache.as_ref().and_then(|x| x.2)
        });
        self.self_prior
            .get()
            .filter(|(seat, _)| view.region == radar_core::game::Region::Eu && seat.id == id as u64 && Some(seat.class) == eligible(ship))
            .and_then(|(_, pr)| hidden::prior(*pr, ship, local))
            .or(local)
    }

    /// The hidden profiles there is something to say of, by place in the roster: our side, then theirs.
    fn known(&self, view: &BattleView, catalog: &Catalog, expected: &ExpectedMap) -> Vec<(usize, Guess)> {
        if view.mode != "pvp" || view.allies.players.is_empty() || view.enemies.players.is_empty() {
            return Vec::new();
        }
        let roster = || view.allies.players.iter().chain(&view.enemies.players);
        let account = |p: &battle::PlayerView| p.account_id.as_deref().and_then(|id| id.parse::<i64>().ok());
        let mut ids = HashMap::new();
        for id in roster().filter_map(account) {
            *ids.entry(id).or_insert(0) += 1;
        }
        let ship = |id: u64| {
            let s = catalog.get(&id.to_string());
            let expected_damage = expected.get(&s.id).map_or(0.0, |e| e.damage);
            seen::ShipFacts { expected_damage, tier: s.tier as f64, class: seen::class(&s.kind) }
        };
        let guess = |(i, p): (usize, &battle::PlayerView)| {
            let id = account(p).filter(|id| p.status == Status::Hidden && *id > 0 && ids.get(id) == Some(&1))?;
            let guess = if p.is_self {
                if i >= view.allies.players.len() || roster().filter(|q| q.is_self).count() != 1 {
                    return None;
                }
                let e = self.owner(view, id, &p.ship, catalog, expected)?;
                Guess { pr: e.pr, band: None, games: e.games }
            } else {
                let record = self.encounters.get(&id)?;
                let e = seen::models().estimate(&record.facts, seen::class(&p.ship.kind), ship)?;
                Guess { pr: e.estimate, band: Some((e.low, e.high)), games: record.n }
            };
            guess.pr.is_finite().then_some((i, guess))
        };
        roster().enumerate().filter_map(guess).collect()
    }

    /// `gap` and `mine` for this lineup.
    fn correction(&self, view: &BattleView, known: &[(usize, Guess)]) -> Option<(f64, Option<f64>)> {
        if known.is_empty() {
            return None;
        }
        let own = view.allies.players.iter().position(|p| p.is_self);
        let (own, others): (Vec<_>, Vec<_>) = known.iter().partition(|(i, _)| Some(*i) == own);
        // Evaluate matched counterfactuals. Never mark a hidden player as Ready or invent a win rate.
        let mut tokens: Vec<_> = win::players(view).into_iter().map(|(_, t)| t).collect();
        let baseline = margin(&tokens, &self.map)?;
        let peers = if others.is_empty() {
            baseline
        } else {
            for (i, guess) in others {
                put(&mut tokens[i], guess.pr);
            }
            margin(&tokens, &self.map)?
        };
        let mine = match own.first() {
            Some((i, guess)) => {
                put(&mut tokens[*i], guess.pr);
                Some(margin(&tokens, &self.map)? - peers)
            }
            None => None,
        };
        Some((peers - baseline, mine))
    }

    pub fn local(&self, view: &BattleView, raw: &str, catalog: &Catalog, expected: &ExpectedMap) -> anyhow::Result<String> {
        self.rendered.set(self.answered());
        self.non_pvp.set(view.mode != "pvp");
        let known = self.known(view, catalog, expected);
        let (gap, mine) = view.win.margin.and_then(logit).and_then(|_| self.correction(view, &known)).unwrap_or_default();
        let gap = if self.server.get().is_some() { 0. } else { gap };
        self.gap.set(gap);
        self.mine.set(mine);
        self.measure(view, &known, expected);
        // Wait until after correction(): its win tokens still need the original adjusted ship values.
        let unknown = |p: &battle::PlayerView| p.ship_stats.as_ref().is_some_and(|s| s.unconfirmed_zero);
        let missing_ship = matches!(view.mode.as_str(), "" | "pvp")
            && view.allies.players.iter().chain(&view.enemies.players).any(unknown);
        let adjust = !known.is_empty() || self.server.get().is_some();
        if !adjust && !missing_ship {
            return Ok(raw.into());
        }
        let mut ui = view.clone();
        if missing_ship {
            for p in ui.allies.players.iter_mut().chain(&mut ui.enemies.players).filter(|p| unknown(p)) {
                p.ship_stats = None;
            }
            if !adjust {
                return Ok(serde_json::to_string(&ui)?);
            }
        }
        let mut rows: Vec<_> = ui.allies.players.iter_mut().chain(&mut ui.enemies.players).collect();
        for (i, guess) in known {
            rows[i].estimate = Some(guess);
        }
        for team in [&mut ui.allies, &mut ui.enemies] {
            team.avg_score = battle::avg_score(&team.players);
        }
        ui.win.margin = ui.win.margin.map(|p| self.adjust(p, 0.));
        // Only the window's copy carries the already signed adjustment.
        if let Some(seats) = self.server.get().filter(|_| view.mode == "pvp") {
            let mut shown = serde_json::to_value(&ui)?;
            for side in ["allies", "enemies"] {
                for player in shown[side]["players"].as_array_mut().into_iter().flatten() {
                    if player["is_self"].as_bool() == Some(true) { continue; }
                    let Some(id) = player["account_id"].as_str().and_then(|s| s.parse::<i64>().ok()) else { continue };
                    if let Some(&(_, d)) = seats.iter().find(|x| x.0 == id && x.1.is_finite() && x.1 != 0.) {
                        player["level_bias"] = d.into();
                    }
                }
            }
            return Ok(shown.to_string());
        }
        Ok(serde_json::to_string(&ui)?)
    }

    /// The forecast with the estimates in it.
    fn adjust(&self, p: f64, sec: f64) -> f64 {
        self.moved(p, sec, self.personal.get().unwrap_or((f64::NAN, f64::NAN)))
    }

    /// The personal correction in a frame's number. Until the live model takes over the frame has its number without it
    /// beside it (`own.with`); from then on the last of those is kept.
    /// shortcut: a radar opened after 2:00 has seen none and takes the forecast's, until the library stops at 3:00.
    fn in_frame(&self, live: &serde_json::Value, p: f64, sec: f64) -> Option<(f64, f64)> {
        let known = || {
            self.personal.get().map(|(a, n)| {
                let take = if (a, n) == (0., 0.) { 0. } else { self.aboard.get().unwrap_or(a) };
                (take, n)
            })
        };
        if model::number(34, &[sec]) != 0. {
            return *self.carried.get_or_init(known);
        }
        if self.personal.get() != Some((0., 0.)) {
            if let Some(delta) = live["own"]["with"]
                .as_f64()
                .and_then(logit)
                .zip(logit(p))
                .map(|(without, with)| with - without)
                .filter(|d| d.is_finite())
            {
                self.aboard.set(Some(delta));
            }
        }
        known()
    }

    /// `p` with the local hidden estimates in it; (a, n) is the personal correction it has already.
    fn local_moved(&self, p: f64, sec: f64, (a, n): (f64, f64)) -> f64 {
        model::number(33, &[p, sec, self.gap.get(), model::put(self.mine.get()), a, n])
    }

    /// An opening `p` with the estimates of the others hidden alone in it.
    fn others_moved(&self, p: f64) -> f64 {
        model::number(33, &[p, 0., self.gap.get(), f64::NAN, 0., 0.])
    }

    /// `p` with the local estimates and the server's number in it; (a, n) is the personal correction it has already.
    fn moved(&self, p: f64, sec: f64, personal: (f64, f64)) -> f64 {
        shift(self.local_moved(p, sec, personal), self.told(sec))
    }

    /// the feed.
    pub fn joint(&self, mut j: JointDisplay) -> JointDisplay {
        self.keep_opening(&j);
        if j.rev > 0 {
            j.rev = j.rev.wrapping_add(self.own_battles.as_ref().map_or(0, |own| own.turns.get()));
        }
        if self.gap.get() == 0. && self.mine.get().is_none() && self.server.get().is_none() && self.own_part(0.) == 0. {
            return j;
        }
        let bump = u64::from(self.answered()) + self.sunk.borrow().len() as u64;
        j.rev = j.rev.wrapping_add(bump);
        let without = |p: f64, sec: i32| self.moved(p, f64::from(sec), (0., 0.));
        let at = |p: f64, sec: i32| shift(without(p, sec), self.own_part(f64::from(sec)));
        // `display_p` and `curve[..].3` already carry `j.away` from `JointRunner`: compose in the fixed order
        // `lib -> local hidden -> server bias and 个人修正 -> away`, so they match `story` + `why.rs` even at extreme `p`.
        let with_away = |p: f64, sec: i32| {
            let d = radar_core::live::away::shift(&j.away, i64::from(sec));
            if d == 0. {
                at(p, sec)
            } else {
                radar_core::live::away::moved(at(radar_core::live::away::moved(p, -d), sec), d)
            }
        };
        let now = j.curve.last().map_or(0, |c| c.0);
        j.display_p = j.display_p.map(|p| with_away(p, now));
        j.curve.iter_mut().for_each(|c| c.3 = with_away(c.3, c.0));
        j.opening = j.opening.map(|p| at(p, 0));
        j.preview = j.preview.map(|p| at(p, 0));
        if let Some(parts) = &mut j.parts {
            let (raw, p) = (parts.p, at(parts.p, 0));
            // nobody's class: with the ships, the divisions and the map
            parts.rest += (without(raw, 0) - raw) * 100.;
            parts.personal = (p - without(raw, 0)) * 100.;
            parts.p = p;
        }
        if let Some(told) = j.story.as_mut().map(Arc::make_mut) {
            // in points there: local hidden estimates and 个人修正 have a line each, the server's bias stands with the rest of the opening
            let local_at = |p: f64, sec: i32| self.local_moved(p / 100., f64::from(sec), (0., 0.)) * 100.;
            let without_at = |p: f64, sec: i32| without(p / 100., sec) * 100.;
            let all_at = |p: f64, sec: i32| at(p / 100., sec) * 100.;
            for s in told.stand.iter_mut().chain(told.origin.as_mut().map(|o| &mut o.stand)) {
                let p_local = local_at(s.p, s.t);
                let (p_without, p_all) = (without_at(s.p, s.t), all_at(s.p, s.t));
                s.hidden = p_local - s.p;
                s.amounts[7] += p_without - p_local;
                s.personal = p_all - p_without;
                s.p = p_all;
            }
            if let Some(w) = &mut told.window {
                let p = [all_at(w.p[0], w.from), all_at(w.p[1], w.t)];
                w.rest += (p[1] - p[0]) - (w.p[1] - w.p[0]);
                w.p = p;
            }
        }
        j
    }

    pub fn live(&self, mut line: serde_json::Value, raw: String) -> (String, bool) {
        if self.non_pvp.get() {
            return (raw, false);
        }
        let live = &line["live"];
        let sunk_changed = {
            let mut sunk_map = self.sunk.borrow_mut();
            let before = sunk_map.len();
            let sunk = live["players"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some((p["account"].as_i64()?, p["sunk"].as_f64()?)));
            sunk_map.extend(sunk);
            self.server.get().is_some() && sunk_map.len() > before
        };
        let Some(p) = live["p"].as_f64() else {
            return (raw, sunk_changed);
        };
        // no second yet in the countdown, where the number is the opening one
        let sec = live["sec"].as_f64().unwrap_or(0.);
        let pair = self.in_frame(live, p, sec);
        if self.gap.get() == 0. && self.mine.get().is_none() && self.server.get().is_none() {
            return (raw, sunk_changed);
        }
        let prob = self.moved(p, sec, pair.unwrap_or((f64::NAN, f64::NAN)));
        let weights = self.server.get().is_some() && sec >= 120. && live["ship_weights"].as_array().is_some_and(|w| !w.is_empty());
        if !prob.is_finite() || (p == prob && !weights) {
            return (raw, sunk_changed);
        }
        // Even with a zero sum two individual ships may need opposite adjustments.
        if weights { line["live"]["level_base"] = p.into(); }
        line["live"]["p"] = prob.into();
        (line.to_string(), sunk_changed)
    }
}
