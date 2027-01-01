//! out the numbers, radar_core::live::LiveModel; what it tells is written to the log here).
use anyhow::{bail, Context, Result};
use crate::damage;
use radar_core::plan_a::{self, personal, seat};
use radar_core::seal::{self, ClosingStake, Origin, Stake, Stakes};
use radar_core::live::probe;
use radar_core::{arena, battle, expected, fetch, live, win};
use radar_model_sys::{event, Event};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(crate) enum Poll {
    /// The game emptied the stream: the battle is over.
    Ended,
    Idle,
    /// `clock` (replay seconds) plus `live::model::Estimate`.
    Line(serde_json::Value),
}

pub(crate) struct LiveFeed {
    model: live::LiveModel,
    players: win::Players,
    /// Who is in a division, by account: empty until the stream's roster is read, then the players are read by their
    /// division win rate (the arena file does not say, so the pre-battle number counts everyone as solo).
    divisions: HashMap<i64, bool>,
    /// The roster `divisions` was last read from (`Decoder::roster_stamp`).
    divisions_at: Option<(u64, u64, Option<i64>)>,
    /// What every player should deal in a whole battle (`live::due`), by the expected values on disk when the feed opened.
    expected: expected::ExpectedMap,
    seats: HashMap<i64, live::due::Seat>,
    /// What the alerts know of each player, by account (`live::alerts::seats`).
    who: HashMap<i64, live::alerts::Who>,
    follower: live::Follower,
    /// The game's growing stream; None when the caller hands the bytes over itself (`push`: the replay import).
    file: Option<std::fs::File>,
    read: u64,
    buf: Vec<u8>,
    pub(crate) plan: Option<PlanFeed>,
    /// stake has failed: such a log cannot be uploaded.
    stakes: Option<Stakes>,
    /// Every ship's place goes in each line: a clan or ranked battle (`live::model::Estimate::places`).
    places: bool,
    one_sided: bool,
    research_events: Option<Vec<serde_json::Value>>,
    frames: usize,
    joint: Option<crate::joint::JointRunner>,
    /// What everybody has dealt so far, for the window alone: random battles and operations of WG's client.
    damage: Option<damage::live::Live>,
    opening: crate::opening::Job,
    stake_buf: Vec<u8>,
    /// What every frame's stake was given, when a test sets it to Some: the speed benchmark's proof that it is unchanged.
    #[cfg(test)]
    pub(crate) staked: Option<Vec<StakedFrame>>,
}

/// (line digest, battle second, stage, bits of the win chance) of a `LoggedFrame`.
#[cfg(test)]
pub(crate) type StakedFrame = ([u8; 32], Option<i64>, Option<i64>, Option<u64>);

#[derive(Clone, Copy)]
pub(crate) struct Plans {
    pub(crate) mode: plan_a::Mode,
}

impl Plans {
    pub(crate) fn load(mode: plan_a::Mode) -> Result<Self> {
        if !mode.available() {
            bail!("{} 版的模型不在", mode.arg());
        }
        Ok(Self { mode })
    }
}

pub(crate) struct PlanFeed {
    mode: plan_a::Mode,
    session: seat::Session,
    personal: Option<(PathBuf, Option<i64>)>,
    hidden: Option<bool>,
}

// One extra slot distinguishes an exactly full trace from a dropped event.
const MODEL_EVENTS: usize = 32;

fn division_rows(map: &HashMap<i64, bool>) -> Option<Vec<(i64, bool)>> {
    if map.len() > 64 {
        return None;
    }
    let mut rows: Vec<_> = map.iter().filter(|(id, _)| **id > 0).map(|(&id, &grouped)| (id, grouped)).collect();
    rows.sort_unstable();
    Some(rows)
}

impl LiveFeed {
    pub(crate) fn streamer(&mut self, rule: radar_core::streamer::Rule) {
        self.follower.decoder.streamer_rule = rule;
    }

    pub(crate) fn open(arena: &arena::Arena, view: &battle::BattleView, models: &Path, stream: Option<&Path>, expected: &Path, plan: Option<(Plans, seat::Session, Option<PathBuf>)>) -> Result<Self> {
        let map = expected::cached(expected).unwrap_or_default();
        Self::open_with_expected(arena, view, models, stream, expected, map, plan)
    }

    /// A stream attached later (CN roster check, or WG alias battle whose replay file is not on disk yet).
    pub(crate) fn waiting_with_expected(
        arena: &arena::Arena,
        view: &battle::BattleView,
        models: &Path,
        expected_file: &Path,
        expected: expected::ExpectedMap,
        plan: Option<(Plans, seat::Session, Option<PathBuf>)>,
    ) -> Result<Self> {
        Self::open_with_expected_inner(arena, view, models, None, expected_file, expected, plan, Origin::Live)
    }

    /// A CN stream is attached only after its open handle has passed the roster check.
    pub(crate) fn waiting_for_cn(arena: &arena::Arena, view: &battle::BattleView, models: &Path, expected: &Path, plan: Option<(Plans, seat::Session, Option<PathBuf>)>) -> Result<Self> {
        let map = expected::cached(expected).unwrap_or_default();
        Self::waiting_with_expected(arena, view, models, expected, map, plan)
    }

    pub(crate) fn open_with_expected(
        arena: &arena::Arena,
        view: &battle::BattleView,
        models: &Path,
        stream: Option<&Path>,
        expected_file: &Path,
        expected: expected::ExpectedMap,
        plan: Option<(Plans, seat::Session, Option<PathBuf>)>,
    ) -> Result<Self> {
        let origin = if stream.is_some() { Origin::Live } else { Origin::ImportedReplay };
        Self::open_with_expected_inner(arena, view, models, stream, expected_file, expected, plan, origin)
    }

    fn open_with_expected_inner(
        arena: &arena::Arena,
        view: &battle::BattleView,
        models: &Path,
        stream: Option<&Path>,
        expected_file: &Path,
        expected: expected::ExpectedMap,
        plan: Option<(Plans, seat::Session, Option<PathBuf>)>,
        origin: Origin,
    ) -> Result<Self> {
        let mut model = live::LiveModel::new()?;
        // bound to the battle as its log's first line keeps it; a stream we follow is live, bytes handed over are a replay
        let stakes = Stakes::open(seal::identity(&serde_json::to_value(view)?), origin);
        // without definitions for this client version there is no live estimate; the pre-battle numbers do not need them
        let defs = live::Defs::load_cached(&models.join("defs"), arena.client_version_from_xml.as_deref().context("阵容文件里没有 clientVersionFromXml")?)?;
        // side being one division to the game, nothing is said of what rests on whom
        let (clan, read) = (win::clan(view), win::alike(view));
        let places = clan || view.mode == "ranked";
        let one_sided = view.allies.players.is_empty() || view.enemies.players.is_empty();
        let (view, plan) = (&*read, plan.filter(|_| !clan && !one_sided));
        if clan {
            // the logs lie beside the expected values, in the data folder
            model.alike(radar_core::history::clan_usual(&expected_file.with_file_name("live-log")));
        }
        let players = win::players(view);
        // std opens with FILE_SHARE_READ | WRITE | DELETE on Windows, so the game's writes and its clean-up never fail on us
        let file = stream.map(|s| std::fs::File::open(s).with_context(|| format!("打不开 {}", s.display()))).transpose()?;
        if let Some(stream) = stream {
            eprintln!("跟随 {}（客户端 {}）", stream.display(), defs.version);
        }
        let seats = live::due::seats(&serde_json::to_value(view)?, &expected);
        let who = live::alerts::seats(view, &expected);
        model.players(&players, &seats, &who)?;
        let plan = plan.and_then(|(plans, session, personal)| {
            model.plan(plans.mode, personal.is_some()).then(|| {
                model.plan_view(seat::plan_view(view, &session));
                PlanFeed { mode: plans.mode, session, personal: personal.map(|d| (d, None)), hidden: personal::source(view) }
            })
        });
        let mut dec = live::Decoder::new_shared(defs);
        dec.track_deeds = clan;
        let mut follower = live::Follower::new(dec);
        // a followed temp file has Lesta's numbers; bytes handed over come from `replay::read`, which has renumbered them
        follower.lesta = stream.is_some() && arena.client_version_from_xml.as_deref().is_some_and(live::lesta::is_client);
        Ok(Self { model, players, divisions: HashMap::new(), divisions_at: None, expected, seats, who, follower, file, read: 0, buf: Vec::new(), plan, stakes, places, one_sided, research_events: None, frames: 0, joint: None, damage: None, opening: Default::default(), stake_buf: Vec::new(), #[cfg(test)] staked: None })
    }

    /// True once the stream's roster packet has populated combatants' account ids (and clan fields).
    pub(crate) fn roster_ready(&self) -> bool {
        radar_core::live::replay::roster_complete(self.follower.decoder.players())
    }

    /// Decoded roster entries keyed by `vehicles[].name` (matching unique entity id first, surviving StreamerMode).
    pub(crate) fn roster(&self, vehicles: &[arena::Vehicle]) -> HashMap<String, radar_core::live::replay::RosterAccount> {
        radar_core::live::replay::accounts_of_for(self.follower.decoder.players(), vehicles)
    }

    /// Before the first byte.
    pub(crate) fn enable_joint(&mut self, cfg: crate::joint::JointConfig, arena: &arena::Arena) {
        self.follower.decoder.enable_research();
        if cfg.region.is_wg() && cfg.battle_meta_base["source_kind"] == "live" && cfg.battle_meta_base["service"] == "wg" {
            self.follower.decoder.enable_opening_loadout(arena);
        }
        // its tables know WG's ships and shells
        self.damage = damage::live::Live::new(arena.match_group.as_deref(), damage::live::strategy_from_env()).filter(|_| !self.follower.lesta);
        if self.damage.is_some() {
            self.follower.decoder.enable_ledger();
        }
        self.joint = Some(crate::joint::JointRunner::new(cfg).of(arena));
    }

    pub(crate) fn advance_joint(&mut self, base_line: &serde_json::Value, catalog: &radar_core::ships::Catalog, capture: &crate::capture::Capture, view: &battle::BattleView) -> bool {
        let Some(runner) = &mut self.joint else { return false };
        let mut changed = runner.on_frame(base_line, &self.follower.decoder, catalog, capture, view);
        if let Some(plan) = &self.plan {
            // the roster tells the divisions, every revision of the inputs may bring records
            let inputs = capture.data["inputs"].as_array().map_or(0, Vec::len);
            let key = (runner.lead().is_some(), inputs, self.divisions.values().filter(|d| **d).count(), base_line["live"]["stage"] == 0);
            self.opening.step(&base_line["live"], &self.follower.decoder, key, || crate::opening::Ask {
                mode: plan.mode,
                view: seat::plan_view(&win::alike(view), &plan.session),
                lead: runner.lead().cloned(),
            });
            changed |= runner.show_parts(self.opening.done.as_ref());
        }
        if let Some(live) = &mut self.damage {
            live.tick(&mut self.follower.decoder, self.follower.clock.into(), runner.d19());
        }
        self.show_damage() | changed
    }

    /// Estimates that have come since the last look.
    fn show_damage(&mut self) -> bool {
        let answer = self.damage.as_mut().and_then(damage::live::Live::latest);
        self.joint.as_mut().zip(answer).is_some_and(|(runner, answer)| runner.show_damage(answer, false))
    }

    #[cfg(test)]
    #[allow(dead_code)] // perf_bench.rs alone calls it, and the public tree leaves that file out
    pub(crate) fn wait_damage(&mut self) -> bool {
        let answer = self.damage.as_mut().and_then(damage::live::Live::wait_sync);
        self.joint.as_mut().zip(answer).is_some_and(|(runner, answer)| runner.show_damage(answer, false))
    }

    #[cfg(test)]
    #[allow(dead_code)] // perf_bench.rs alone calls it, and the public tree leaves that file out
    pub(crate) fn damage_asks_sent(&self) -> u64 {
        self.damage.as_ref().map_or(0, damage::live::Live::asks_sent)
    }

    #[cfg(test)]
    #[allow(dead_code)] // perf_bench.rs alone calls it, and the public tree leaves that file out
    pub(crate) fn has_damage(&self) -> bool {
        self.damage.is_some()
    }

    #[cfg(test)]
    #[allow(dead_code)] // perf_bench.rs alone calls it, and the public tree leaves that file out
    pub(crate) fn joint_d19(&self) -> Option<&radar_joint::live_damage::D19> {
        self.joint.as_ref().and_then(crate::joint::JointRunner::d19)
    }

    /// Nothing new from the game this time round.
    pub(crate) fn idle_joint(&mut self) -> bool {
        self.joint.as_mut().is_some_and(crate::joint::JointRunner::idle) | self.show_damage()
    }

    /// 胜率解读 as the window has it (`Served::explain`), and what it has come to since.
    pub(crate) fn explain(&mut self, level: u8) -> bool {
        self.joint.as_mut().is_some_and(|j| j.explain(level))
    }

    pub(crate) fn finish_joint(&mut self) -> bool {
        let Some(runner) = &mut self.joint else { return false };
        let d19 = runner.d19().cloned();
        let changed = runner.finish();
        let dec = &mut self.follower.decoder;
        let second = dec.ended().and_then(|e| e.1).unwrap_or(0) as i32;
        let answer = self.damage.take().and_then(|live| live.finish(dec, self.follower.clock.into(), second, d19.as_ref()));
        answer.is_some_and(|a| runner.show_damage(a, true)) | changed
    }

    pub(crate) fn abort_joint(&mut self, reason: &'static str) -> bool {
        self.damage = None;
        let Some(runner) = &mut self.joint else { return false };
        runner.drop_damage() | runner.abort(reason)
    }

    pub(crate) fn save_engagement(&self, logs: &std::path::Path) {
        if let Some(runner) = &self.joint { runner.save_engagement(logs); }
    }

    pub(crate) fn joint_display(&self) -> Option<&crate::joint::JointDisplay> {
        self.joint.as_ref().map(crate::joint::JointRunner::display)
    }

    pub(crate) fn capture(&mut self, shared: bool) {
        if shared {
            self.follower.decoder.enable_signals();
        } else {
            self.follower.decoder.enable_research();
        }
        self.research_events = Some(Vec::new());
    }

    pub(crate) fn second(&self) -> Option<i64> {
        self.follower.decoder.running_second().filter(|s| (0..=86400).contains(s))
    }

    pub(crate) fn take_trace(&mut self, interrupted: bool) -> Option<serde_json::Value> {
        let mut trace = self.follower.decoder.take_research()?;
        let mut events = self.research_events.take().unwrap_or_default();
        let partial = self.follower.incomplete_packet();
        let event_limit = events.len() > MODEL_EVENTS || events.iter().any(|e| e["truncated"] == true);
        trace["quality"]["capture_end"] = if interrupted { "interrupted" } else { "closed" }.into();
        trace["quality"]["partial_packet"] = partial.into();
        trace["quality"]["model_events_truncated"] = event_limit.into();
        if interrupted || partial || event_limit {
            trace["quality"]["truncated"] = true.into();
        }
        events.truncate(MODEL_EVENTS);
        trace["model_events"] = serde_json::Value::Array(events);
        trace["quality"]["variant"] = serde_json::json!(self.plan.as_ref().map(|p| p.mode.arg()));
        if let Some((winner @ (-1..=1), seconds)) = self.follower.decoder.ended() {
            if let Some(mine @ (0..=1)) = self.follower.decoder.me().and_then(|p| p.team) {
                trace["results"] = serde_json::json!({"result_source":"BattleLogic","winner_team":winner,
                    "duration_sec":seconds.filter(|s|(0..=86400).contains(s)),
                    "result":if winner == -1 {"draw"} else if winner == mine {"win"} else {"loss"}});
            }
        }
        Some(trace)
    }

    /// Replaces the in-memory expected values and 90-minute session snapshot; follow with `update()` to rebuild seats.
    pub(crate) fn replace_expected(&mut self, expected: expected::ExpectedMap, session: seat::Session) {
        self.expected = expected;
        if let Some(plan) = &mut self.plan {
            plan.session = session;
        }
    }

    /// The full mode's inputs have come in; `missing` pieces were still missing after every try: this battle's minute 5
    /// is then worked out by the no-request model.
    pub(crate) fn full(&mut self, inputs: seat::FullInputs, missing: usize) {
        if self.plan.is_some() {
            let sec = self.second();
            if let Some(events) = self.research_events.as_mut().filter(|v| v.len() <= MODEL_EVENTS) {
                let clans = inputs.clans.iter().take(64).map(|(id,c)| {
                    serde_json::json!([id,c.clan_id,c.league,c.division,c.public_rating,c.max_league,c.max_division,c.max_public_rating])
                }).collect::<Vec<_>>();
                events.push(serde_json::json!({"kind":"full_inputs","applied_sec":sec,"clock":self.follower.clock,"before_frame":self.frames,
                    "now_utc":inputs.now_utc,"missing":missing,"clans":clans,"truncated":inputs.clans.len()>64}));
            }
            let events = self.model.full(&inputs, missing);
            self.tell(&events);
        }
    }

    /// New player stats: the estimates to come start from them.
    pub(crate) fn update(&mut self, view: &battle::BattleView) {
        let read = win::alike(view);
        let view = &*read;
        self.players = win::players(view);
        win::set_divisions(&mut self.players, &self.divisions);
        self.seats = serde_json::to_value(view).map(|v| live::due::seats(&v, &self.expected)).unwrap_or_default();
        self.who = live::alerts::seats(view, &self.expected);
        if let Err(e) = self.model.players(&self.players, &self.seats, &self.who) {
            eprintln!("{e:#}");
        }
        if let Some(plan) = &mut self.plan {
            let source = personal::source(view);
            if plan.hidden != source {
                plan.hidden = source;
                if let Some((_, had)) = &mut plan.personal {
                    *had = None;
                    self.model.personal(None);
                }
            }
            self.model.plan_view(seat::plan_view(view, &plan.session));
        }
    }

    pub(crate) fn cn_roster(&self, arena: &arena::Arena) -> Option<HashMap<String, live::replay::RosterAccount>> {
        live::replay::matched_cn_accounts(&self.follower.decoder, arena)
    }

    pub(crate) fn attached(&self) -> bool {
        self.file.is_some()
    }

    pub(crate) fn idle_offset(&self) -> Option<u64> {
        (self.file.as_ref()?.metadata().ok()?.len() == self.read).then_some(self.read)
    }

    pub(crate) fn follow_verified(&mut self, mut file: std::fs::File) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom};
        if let Some(previous) = &mut self.file {
            // A reconnect can replace a file under the same name. Continue only at the same
            // byte boundary of an identical stream, never mix a new beginning with old frames.
            if previous.metadata()?.len() != self.read || file.metadata()?.len() <= self.read {
                return Ok(());
            }
            let same = (|| -> std::io::Result<bool> {
                previous.rewind()?;
                file.rewind()?;
                let (mut a, mut b) = ([0; 8192], [0; 8192]);
                let mut left = self.read;
                while left > 0 {
                    let n = left.min(a.len() as u64) as usize;
                    previous.read_exact(&mut a[..n])?;
                    file.read_exact(&mut b[..n])?;
                    if a[..n] != b[..n] { return Ok(false); }
                    left -= n as u64;
                }
                Ok(true)
            })();
            previous.seek(SeekFrom::Start(self.read))?;
            if !same? { return Ok(()); }
        }
        file.seek(SeekFrom::Start(self.read))?;
        self.file = Some(file);
        Ok(())
    }

    pub(crate) fn poll(&mut self) -> Result<Poll> {
        // the game empties the file when the battle ends
        let Some(file) = &mut self.file else { return Ok(Poll::Ended) };
        if file.metadata()?.len() < self.read {
            return Ok(Poll::Ended);
        }
        let mut buf = std::mem::take(&mut self.buf);
        buf.clear();
        self.read += file.read_to_end(&mut buf)? as u64;
        let line = self.push(&buf);
        self.buf = buf;
        line
    }

    /// start may have finished after the battle began).
    fn adapters(&mut self) {
        let Some(plan) = &mut self.plan else { return };
        let Some(hidden) = plan.hidden else { return };
        let Some((data, had)) = &mut plan.personal else { return };
        let dec = &self.follower.decoder;
        let me = self.players.iter().find(|p| p.1.me > 0.0).and_then(|p| p.0).or_else(|| dec.me().and_then(|p| p.account)).filter(|a| *a > 0);
        let sec = dec.running_second().map(|s| s as f64);
        let at_m5 = !self.model.m5_done() && sec.is_some_and(|s| s >= plan_a::M5_S);
        if let Some(me) = me.filter(|me| *had != Some(*me) || at_m5) {
            self.model.personal(Some(personal::load(&personal::for_source(data, me, hidden), plan.mode.hyper())));
            *had = Some(me);
        }
    }

    /// What the module tells about the battle, in the log.
    fn tell(&mut self, events: &[Event]) {
        let mode = self.plan.as_ref().map(|p| p.mode);
        for e in events {
            let reason = match e.kind {
                event::LATE_INPUTS => Some("late"),
                event::MISSING_INPUTS => Some("missing"),
                event::M5_FAILED => Some("failed"),
                event::M5 => Some("m5"),
                _ => None,
            };
            let sec = self.second();
            if let (Some(kind), Some(rows)) = (reason, self.research_events.as_mut().filter(|a| a.len() <= MODEL_EVENTS)) {
                let mut row = serde_json::json!({"kind":kind,"prediction_sec":sec,"clock":self.follower.clock,"before_frame":self.frames});
                if e.kind == event::M5 {
                    row["m5"] = e.x[0].into();
                    row["personal_delta"] = e.x[1].into();
                    row["live_p"] = e.x[2].into();
                    row["model_variant"] = if e.x[3] > 0.0 { "full" } else { "noapi" }.into();
                } else {
                    row["fallback_reason"] = kind.into();
                }
                rows.push(row);
            }
            let why = match e.kind {
                event::LATE_INPUTS => "到第 5 分钟军团和深层战绩还没到齐".to_owned(),
                event::MISSING_INPUTS => format!("军团和深层战绩重试 {} 次后仍缺 {} 项", fetch::FULL_TRIES.len() - 1, e.x[0]),
                event::M5 => {
                    let m = if e.x[3] > 0.0 { plan_a::Mode::Full } else { plan_a::Mode::NoApi };
                    eprintln!("第 5 分钟 {m:?} 模型 {:.3}（个人修正 {:+.3}），实况模型 {:.3}", e.x[0], e.x[1], e.x[2]);
                    continue;
                }
                event::M5_FAILED => {
                    eprintln!("第 5 分钟模型没算出来，接着用实况模型");
                    continue;
                }
                _ => continue,
            };
            if e.x[1] == 1.0 {
                eprintln!("{why}，这一局第 5 分钟改用不加请求版");
            } else if mode.is_some() {
                eprintln!("{why}，也没有不加请求版的模型，这一局第 5 分钟只用实况模型");
            }
        }
    }

    /// The next bytes of the stream, wherever they come from: the line they give, Idle when they complete no packet.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Poll> {
        if probe::time(probe::FOLLOW, || self.follower.feed(bytes)) == 0 {
            return Ok(Poll::Idle);
        }
        // who is in a division is read off the roster alone: asked again only once the roster has changed
        let stamp = Some(self.follower.decoder.roster_stamp());
        let divisions = (stamp != self.divisions_at).then(|| self.follower.decoder.in_division());
        self.divisions_at = stamp;
        if let Some(divisions) = divisions.filter(|d| *d != self.divisions) {
            self.divisions = divisions;
            win::set_divisions(&mut self.players, &self.divisions);
            self.model.players(&self.players, &self.seats, &self.who)?;
            let sec = self.second();
            if let Some(events) = self.research_events.as_mut().filter(|v| v.len() <= MODEL_EVENTS) {
                let players = division_rows(&self.divisions);
                events.push(serde_json::json!({"kind":"divisions","applied_sec":sec,"before_frame":self.frames,
                    "clock":self.follower.clock,"by_account":players,"truncated":players.is_none()}));
            }
            eprintln!("名单读到了，{} 人在队里", self.divisions.values().filter(|d| **d).count());
        }
        self.adapters();
        let (mut live, events) = probe::time(probe::ESTIMATE, || self.model.estimate(&self.follower.decoder, &self.follower.snaps))?;
        self.tell(&events);
        live.alerts = probe::time(probe::ALERTS, || self.model.alerts(&self.follower.decoder, &self.follower.snaps, &self.follower.sights, live.stage))?;
        if self.places {
            live.places = self.follower.decoder.places();
        }
        if self.one_sided {
            live.p = None;
            live.m5 = None;
            live.risk = None;
            live.own = None;
            live.ship_weights.clear();
            live.zone_weights.clear();
            live.pulls.clear();
            live.divisions.clear();
        }
        let mut line = probe::time(probe::LINE, || {
            let mut line = serde_json::json!({ "clock": self.follower.clock, "live": live });
            crate::one_battle::sanitize_live(&mut line);
            line
        });
        probe::time(probe::STAKE, || self.stake(&mut line));
        self.frames = self.frames.saturating_add(1);
        Ok(Poll::Line(line))
    }

    /// The line as it is about to be logged goes into the stakes, as the log will read it back from its text.
    fn stake(&mut self, line: &mut serde_json::Value) {
        let Some(stakes) = &mut self.stakes else { return };
        let Some(frame) = seal::logged_frame_ahead(line, &mut self.stake_buf) else {
            eprintln!("埋桩失败，这一局不能上传");
            self.stakes = None;
            return;
        };
        #[cfg(test)]
        if let Some(staked) = &mut self.staked {
            staked.push((frame.line_digest, frame.battle_second, frame.stage, frame.win_chance.map(f64::to_bits)));
        }
        match probe::time(probe::FFI_STAKE, || stakes.frame(&frame)) {
            Ok(Some(Stake(stake))) => line["stake"] = seal::hex(&stake).into(),
            Ok(None) => {}
            Err(_) => {
                eprintln!("埋桩失败，这一局不能上传");
                self.stakes = None;
            }
        }
    }

    /// The battle is over: the line that closes its stakes, to be logged after the last frame.
    pub(crate) fn close(&mut self) -> Option<String> {
        self.stakes.take()?.close().ok().map(|ClosingStake(stake)| serde_json::json!({ "stake": seal::hex(&stake) }).to_string())
    }
}

#[cfg(test)]
mod checkpoints;
/// True when this build's serde_json reads a float back from its text exactly (`float_roundtrip`): the tests of the
/// whole workspace turn it on, a build of this crate alone and the shipped programs do not have it. The stakes take
/// floats as they read back, so what they take can differ between the two.
#[cfg(test)]
pub(crate) fn float_roundtrip() -> bool {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    (0..200_000).all(|_| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let f = f64::from_bits(x);
        !f.is_finite() || serde_json::from_str::<f64>(&serde_json::to_string(&f).unwrap()).ok().map(f64::to_bits) == Some(x)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::RawPlayer;
    use radar_core::{game::Region, ships::Catalog};

    /// `stake` takes a line without writing it and reading it back. What it takes must still be what the log reads
    /// back, to the bit, where a float's last bit decides: at half a step of a rule, between two single-precision
    /// numbers, beside a whole number. `cargo test -p radar-cli --lib the_stake_takes` runs this with the app's
    /// serde_json, which reads floats back a last bit off; the workspace's tests have float_roundtrip on, where it
    /// still checks everything but that.
    #[test]
    fn the_stake_takes_a_line_as_the_log_reads_it_back() {
        use serde_json::{json, Value};
        fn around(floats: &mut Vec<f64>, x: f64) {
            let (mut up, mut down) = (x, x);
            floats.push(x);
            for _ in 0..5 {
                (up, down) = (up.next_up(), down.next_down());
                floats.extend([up, down]);
            }
        }
        let mut floats = vec![0.0, f64::MAX, f64::MIN_POSITIVE, 5e-324, 1e-281, 1e-280, 1e280, 1.1e280, 3.4028235677973366e38, 7e-46, 0.1 + 0.2];
        // half a step of every scale `log_pack` has, near and far from zero
        for scale in [100.0, 10_000.0, 1_000_000.0, 1000.0, 10.0, 1.0, 0.001] {
            for k in [0u64, 1, 2, 7, 12_345, 999_999, 123_456_789, 87_654_321_012, 7_999_999_999_999_999, 8_999_999_999_999_999] {
                around(&mut floats, (k as f64 + 0.5) / scale);
                around(&mut floats, k as f64 / scale);
            }
        }
        // whole numbers and the sizes where the encoding changes
        for x in [1.0, 3.0, 1e6, 4_503_599_627_370_497.0, 9e14, 9e15, 2f64.powi(53), 1e16, 1e22, 1e23] {
            around(&mut floats, x);
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for n in 0..6000usize {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            match n % 3 {
                // the middle between two single-precision numbers
                0 => {
                    let single = f32::from_bits((x >> 32) as u32);
                    around(&mut floats, (single as f64 + single.next_up() as f64) / 2.0);
                }
                1 => floats.push(f64::from_bits(x)),
                // numbers of the sizes a frame has, with all their digits
                _ => floats.push((x >> 11) as f64 / (1u64 << 53) as f64 * [1.0, 100.0, 60_000.0][n / 3 % 3]),
            }
        }
        let (mut scratch, mut moved) = (Vec::new(), 0);
        for f in floats.into_iter().filter(|f| f.is_finite()).flat_map(|f| [f, -f]) {
            let line = json!({"clock": f, "free": f, "rest": {"p": f}, "live": {"p": f, "sec": 7, "stage": 0, "zones": [f, [f]], "other": {"p": f},
                "ship_weights": [{"hp": f, "dp": f, "per_bar": f}], "own": {"with": f, "target": f}, "players": [{"ratio": f, "due": f}], "places": [{"x": f}]}});
            let back = serde_json::from_slice::<Value>(&serde_json::to_vec(&line).unwrap()).ok();
            moved += usize::from(back.as_ref().is_some_and(|b| b["free"].as_f64().map(f64::to_bits) != Some(f.to_bits())));
            let ahead = seal::logged_frame_ahead(&line, &mut scratch).map(|f| (f.line_digest, f.battle_second, f.stage, f.win_chance.map(f64::to_bits)));
            let back = back.as_ref().map(seal::logged_frame).map(|f| (f.line_digest, f.battle_second, f.stage, f.win_chance.map(f64::to_bits)));
            assert!(ahead == back, "{f:e}");
        }
        // either this serde_json reads every float back exactly (float_roundtrip), or enough of these came back a last
        // bit off for the comparison above to have had something to catch
        assert!(if float_roundtrip() { moved == 0 } else { moved > 100 }, "{moved} floats came back changed");
    }

    /// Compare two runs of the same local WG replay with the cache frozen before either run.
    #[test]
    #[ignore = "RADAR_P20_REPLAYS, RADAR_DEFS and a populated local player cache"]
    fn p20_is_display_only_through_replay() {
        use crate::{capture, joint::JointConfig, one_battle::prediction};
        use radar_core::{cache::PlayerCache, p20};
        use serde_json::json;

        let data = radar_core::data::dir();
        let defs = PathBuf::from(std::env::var_os("RADAR_DEFS").unwrap());
        let file = data.join("expected.json");
        let expected = expected::cached(&file).unwrap();
        let cache = PlayerCache::load(Some(data.join("players.json")));
        let cat = Catalog::load(None);
        let mut paths = std::fs::read_dir(std::env::var_os("RADAR_P20_REPLAYS").unwrap()).unwrap()
            .flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wowsreplay")).collect::<Vec<_>>();
        paths.sort();
        for path in paths.iter().rev() {
            let Ok((raw, stream)) = live::replay::read(path) else { continue };
            let Ok(arena) = arena::parse_arena_bytes(&serde_json::to_vec(&raw).unwrap()) else { continue };
            if arena.lesta() || arena.match_group.as_deref() != Some("pvp") || arena.vehicles.len() != 24 { continue; }
            let names = arena.vehicles.iter().map(|v| v.name.clone()).collect::<Vec<_>>();
            let raws = cache.plan(Region::Asia, &names, fetch::Options::default(), u64::MAX).players;
            let original = battle::build(&arena, Region::Asia, raws.clone(), &cat, &expected);
            let mut changed = original.clone();
            let mut rated = 0;
            for p in changed.allies.players.iter_mut().chain(&mut changed.enemies.players) {
                if let Some(card) = p.p20.as_mut() {
                    rated += 1;
                    *card = if card.band == 6 { p20::Card { band: 4, display: 2098 } } else { p20::Card { band: 6, display: 2450 } };
                }
            }
            if rated == 0 { continue; }
            let run = |view: &battle::BattleView| {
                let mode = Some(plan_a::Mode::Full);
                let session = seat::Session::default();
                let seats = serde_json::to_string(&seat::plan_view(view, &session)).unwrap();
                let opening = prediction(mode, view, &view.map, &session, None);
                let fallback = prediction(None, view, &view.map, &session, None);
                assert!(opening.0.margin.is_some() && fallback.0.margin.is_some());
                let mut cap = capture::Capture::new(&arena, Region::Asia, "live", mode, false, &cat, &expected);
                cap.snapshot(&seats, capture::history(&raws, &arena, &cat), opening.0.margin, None, 0, opening.1);
                assert_eq!(cap.data["inputs"].as_array().unwrap().len(), 1);
                // Capture::snapshot stamps live inputs with wall time. Replay both at the same instant.
                cap.data["inputs"][0]["applied_utc_ms"] = json!(1_798_000_000_000_u64);
                let mut feed = LiveFeed::open(&arena, view, defs.parent().unwrap(), None, &file, None).unwrap();
                feed.enable_joint(JointConfig::new(Region::Asia, Some(1_798_000_000), &cap.data["battle_meta"], &arena), &arena);
                let (mut pos, mut from, mut due) = (0, 0, 1.0);
                let mut frames = Vec::new();
                while let Some(packet) = live::replay::next_packet(&stream, &mut pos) {
                    if packet.time < due && pos < stream.len() { continue; }
                    due = packet.time.floor() + 1.0;
                    let piece = &stream[from..pos];
                    from = pos;
                    let Poll::Line(line) = feed.push(piece).unwrap() else { continue };
                    feed.advance_joint(&line, &cat, &cap, view);
                    let players = live::model::frame_players(&feed.follower.decoder).into_iter().map(|p|
                        (p.id, p.account, p.team, p.division, p.ship, p.max_hp, p.vehicle, p.name, p.sunk, p.credit)).collect::<Vec<_>>();
                    let joint = feed.joint_display().unwrap();
                    frames.push((players, line["live"]["p"].clone(), joint.p, joint.display_p));
                }
                assert!(frames.iter().any(|f| f.0.len() >= 24 && f.2.is_some()));
                (json!([seats, opening, fallback, cap.data["inputs"]]), frames)
            };
            let (before, a) = run(&original);
            let (after, b) = run(&changed);
            for (i, label) in ["plan_view", "opening", "fallback", "Capture"].iter().enumerate() {
                assert!(before[i] == after[i], "{label}");
            }
            assert_eq!(a.len(), b.len());
            for (idx, (left, right)) in a.iter().zip(&b).enumerate() {
                assert!(left.0 == right.0, "frame_players at frame {idx}");
                assert_eq!((&left.1, left.2, left.3), (&right.1, right.2, right.3), "probabilities at frame {idx}");
            }
            eprintln!("P20 rated={rated} frames={} joint={} branch={}", a.len(), a.iter().filter(|f| f.2.is_some()).count(), before[1][1]);
            return;
        }
        panic!("no cached 12v12 random replay");
    }

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn packet(kind: u32, time: f32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + payload.len());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&time.to_bits().to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn pickle_roster(players: &[&[(u8, i32)]]) -> Vec<u8> {
        let mut out = vec![b']'];
        for entries in players {
            out.push(b']');
            for &(k, v) in *entries {
                out.push(b'(');
                out.extend_from_slice(&[b'K', k, b'J']);
                out.extend_from_slice(&v.to_le_bytes());
                out.extend_from_slice(b"ta");
            }
            out.push(b'a');
        }
        out.push(b'.');
        out
    }

    fn stream_for(players: &[&[(u8, i32)]], my_avatar: i32) -> Vec<u8> {
        let mut base = Vec::new();
        base.extend_from_slice(&my_avatar.to_le_bytes());
        base.extend_from_slice(&0i16.to_le_bytes());
        base.extend_from_slice(&0u32.to_le_bytes());

        let pickled = pickle_roster(players);
        let mut roster = vec![0u8; 9];
        roster.extend_from_slice(&0u32.to_le_bytes());
        roster.extend_from_slice(&(pickled.len() as u32).to_le_bytes());
        roster.extend_from_slice(&pickled);
        for empty in [b"].".as_slice(), b"].".as_slice()] {
            roster.extend_from_slice(&(empty.len() as u32).to_le_bytes());
            roster.extend_from_slice(empty);
        }

        [packet(0x0, 1.0, &base), packet(live::lesta::ROSTER, 2.0, &roster)].concat()
    }

    #[test]
    fn one_sided_battle_skips_plan_a_and_live_predictions() {
        if radar_model_sys::is_stub() { return; }
        assert!(plan_a::Mode::NoApi.available(), "setup: Plan A models not linked");
        let root = std::env::temp_dir().join(format!("potato-radar-feed-one-sided-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _guard = TempDir(root.clone());
        let models = root.join("models");
        let defs_dir = models.join("defs");
        std::fs::create_dir_all(&defs_dir).unwrap();
        std::fs::write(
            defs_dir.join("15_99_0.json"),
            serde_json::json!({
                "version": "15_99_0",
                "types": [],
                "entities": [{"name": "Avatar", "client": [], "internal": [], "base": [], "methods": []}],
                "hooks": {},
                "players": {
                    "player": {"0": "id", "1": "accountDBID", "2": "teamId", "3": "maxHealth", "4": "avatarId"},
                    "bot": {},
                    "observer": {}
                }
            })
            .to_string(),
        )
        .unwrap();
        let expected = root.join("expected.json");
        let catalog = Catalog::load(None);
        let plans = Plans::load(plan_a::Mode::NoApi).unwrap();
        let make_plan = || Some((plans, seat::Session::default(), None));

        let arena_1v0 = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1,"name":"me","relation":0,"shipId":3248404240}],"matchGroup":"pvp","clientVersionFromXml":"15,99,0,1"}"#,
        )
        .unwrap();
        let view_1v0 = battle::build(
            &arena_1v0,
            Region::Asia,
            vec![RawPlayer { account_id: Some("1".into()), ..RawPlayer::new("me") }],
            &catalog,
            &Default::default(),
        );
        let stream_1v0 = stream_for(&[&[(0, 1), (1, 1), (2, 0), (3, 40_000), (4, 10)]], 10);
        for plan in [make_plan(), None] {
            let mut feed = LiveFeed::open(&arena_1v0, &view_1v0, &models, None, &expected, plan).unwrap();
            assert!(feed.plan.is_none(), "one-sided 1v0 battle must not set up Plan A");
            let Poll::Line(line) = feed.push(&stream_1v0).unwrap() else { panic!("expected Poll::Line for 1v0") };
            assert_eq!(line["live"]["my_team"], 0);
            assert!(line["live"]["p"].is_null(), "expected null live.p for 1v0, got {}", line["live"]["p"]);
            assert!(line["live"]["own"].is_null(), "expected null live.own for 1v0, got {}", line["live"]["own"]);
            assert!(line["live"]["risk"].is_null(), "expected null live.risk for 1v0");
            assert!(line["live"]["m5"].is_null(), "expected null live.m5 for 1v0");
            assert!(line["live"]["pulls"].as_array().unwrap().is_empty(), "expected empty pulls for 1v0");
            assert!(line["live"]["divisions"].as_array().unwrap().is_empty());
            assert!(line["live"]["ship_weights"].as_array().unwrap().is_empty());
            assert!(line["live"]["zone_weights"].as_array().unwrap().is_empty());
        }

        let arena_0v1 = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1,"name":"foe","relation":2,"shipId":3248404240}],"matchGroup":"pvp","clientVersionFromXml":"15,99,0,1"}"#,
        )
        .unwrap();
        let view_0v1 = battle::build(
            &arena_0v1,
            Region::Asia,
            vec![RawPlayer { account_id: Some("2".into()), ..RawPlayer::new("foe") }],
            &catalog,
            &Default::default(),
        );
        let stream_0v1 = stream_for(&[&[(0, 1), (1, 2), (2, 1), (3, 40_000), (4, 10)]], 10);
        let mut feed_0v1 = LiveFeed::open(&arena_0v1, &view_0v1, &models, None, &expected, make_plan()).unwrap();
        assert!(feed_0v1.plan.is_none(), "one-sided 0v1 battle must not set up Plan A");
        let Poll::Line(line_0v1) = feed_0v1.push(&stream_0v1).unwrap() else { panic!("expected Poll::Line for 0v1") };
        assert!(line_0v1["live"]["p"].is_null(), "expected null live.p for 0v1, got {}", line_0v1["live"]["p"]);
        assert!(line_0v1["live"]["own"].is_null(), "expected null live.own for 0v1, got {}", line_0v1["live"]["own"]);
        assert!(line_0v1["live"]["pulls"].as_array().unwrap().is_empty(), "expected empty pulls for 0v1");

        let arena_1v1 = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1,"name":"me","relation":0,"shipId":3248404240},{"id":2,"name":"foe","relation":2,"shipId":3248404240}],"matchGroup":"pvp","clientVersionFromXml":"15,99,0,1"}"#,
        )
        .unwrap();
        let view_1v1 = battle::build(
            &arena_1v1,
            Region::Asia,
            vec![
                RawPlayer { account_id: Some("1".into()), ..RawPlayer::new("me") },
                RawPlayer { account_id: Some("2".into()), ..RawPlayer::new("foe") },
            ],
            &catalog,
            &Default::default(),
        );
        let stream_1v1 = stream_for(
            &[
                &[(0, 1), (1, 1), (2, 0), (3, 40_000), (4, 10)],
                &[(0, 2), (1, 2), (2, 1), (3, 40_000), (4, 20)],
            ],
            10,
        );
        let mut feed_1v1 = LiveFeed::open(&arena_1v1, &view_1v1, &models, None, &expected, make_plan()).unwrap();
        feed_1v1.capture(false);
        assert!(feed_1v1.plan.is_some(), "two-sided 1v1 battle must keep Plan A");
        let Poll::Line(line_1v1) = feed_1v1.push(&stream_1v1).unwrap() else { panic!("expected Poll::Line for 1v1") };
        assert!(line_1v1["live"]["p"].as_f64().is_some_and(f64::is_finite), "expected finite live.p for 1v1");
        assert!(line_1v1["live"]["own"].is_object(), "expected live.own for 1v1");
        assert!(!line_1v1["live"]["pulls"].as_array().unwrap().is_empty(), "expected non-empty pulls for 1v1");
        feed_1v1.full(seat::FullInputs::default(),0);
        let trace = feed_1v1.take_trace(true).unwrap();
        assert_eq!(trace["quality"]["capture_end"], "interrupted");
        assert_eq!(trace["model_events"][1]["kind"], "full_inputs");
        assert_eq!(trace["model_events"][1]["before_frame"], 1);
        assert_eq!(trace["quality"]["truncated"], true);
        assert_eq!(trace["model_events"][0]["kind"], "divisions");
        assert_eq!(trace["model_events"][0]["before_frame"], 0);
        assert_eq!(trace["model_events"][0]["by_account"], serde_json::json!([[1,false],[2,false]]));
        for n in [MODEL_EVENTS, MODEL_EVENTS + 1] {
            feed_1v1.capture(false);
            feed_1v1.research_events = Some(vec![serde_json::json!({}); n]);
            let t = feed_1v1.take_trace(false).unwrap();
            assert_eq!(t["quality"]["truncated"], n > MODEL_EVENTS);
            assert_eq!(t["model_events"].as_array().unwrap().len(), MODEL_EVENTS);
        }
        assert!(division_rows(&(1..=65).map(|id| (id,true)).collect()).is_none());
    }

    #[test]
    fn disk_replacement_does_not_split_feed_and_battle_expected() {
        if radar_model_sys::is_stub() { return; }
        let root = std::env::temp_dir().join(format!("potato-radar-feed-exp-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _guard = TempDir(root.clone());
        let models = root.join("models");
        let defs_dir = models.join("defs");
        std::fs::create_dir_all(&defs_dir).unwrap();
        std::fs::write(
            defs_dir.join("15_99_0.json"),
            serde_json::json!({
                "version": "15_99_0",
                "types": [],
                "entities": [{"name": "Avatar", "client": [], "internal": [], "base": [], "methods": []}],
                "hooks": {},
                "players": {
                    "player": {"0": "id", "1": "accountDBID", "2": "teamId", "3": "maxHealth", "4": "avatarId"},
                    "bot": {},
                    "observer": {}
                }
            })
            .to_string(),
        )
        .unwrap();

        // Disk expected.json has a DIFFERENT value (99,999) from the in-memory snapshot (50,000).
        let expected_file = root.join("expected.json");
        std::fs::write(
            &expected_file,
            r#"{"data":{"3248404240":{"average_damage_dealt":99999.0,"average_frags":0.8,"win_rate":50.0}}}"#,
        )
        .unwrap();
        let mem_exp1 = expected::ExpectedMap::from([("3248404240".into(), expected::Expected { damage: 50_000.0, frags: 0.8, win_rate: 50.0 })]);
        let mem_exp2 = expected::ExpectedMap::from([("3248404240".into(), expected::Expected { damage: 80_000.0, frags: 0.8, win_rate: 50.0 })]);

        let catalog = Catalog::load(None);
        let arena_1v1 = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1,"name":"me","relation":0,"shipId":3248404240},{"id":2,"name":"foe","relation":2,"shipId":3248404240}],"matchGroup":"pvp","clientVersionFromXml":"15,99,0,1"}"#,
        )
        .unwrap();
        let view = battle::build(
            &arena_1v1,
            Region::Asia,
            vec![
                RawPlayer { account_id: Some("1".into()), ..RawPlayer::new("me") },
                RawPlayer { account_id: Some("2".into()), ..RawPlayer::new("foe") },
            ],
            &catalog,
            &mem_exp1,
        );
        let plans = Plans::load(plan_a::Mode::NoApi).unwrap();
        let mut feed = LiveFeed::open_with_expected(&arena_1v1, &view, &models, None, &expected_file, mem_exp1.clone(), Some((plans, seat::Session::default(), None))).unwrap();

        // LiveFeed must use the passed-in snapshot (50,000), NOT re-read disk (99,999)!
        assert_eq!(feed.expected["3248404240"].damage, 50_000.0);

        // Replacing expected + session updates both feed.expected and plan.session without losing LiveModel.
        let past = vec![radar_core::history::PastBattle {
            id: "20261219_110000".into(),
            start_secs: 1000,
            end_secs: 1600,
            players: vec![radar_core::history::PastPlayer { account: 1, ship: "3248404240".into(), damage: Some(100_000), won: true }],
        }];
        let session2 = seat::Session::from_battles(&past, &mem_exp2);
        let expected_dmg_r = (100_000.0 / 80_000.0) - 1.0;
        feed.replace_expected(mem_exp2.clone(), session2);
        feed.update(&view);
        assert_eq!(feed.expected["3248404240"].damage, 80_000.0);
        let stat = feed.plan.as_ref().unwrap().session.get(1);
        assert_eq!(stat.n, 1);
        assert!((stat.dmg - expected_dmg_r).abs() < 1e-9);
    }
}
