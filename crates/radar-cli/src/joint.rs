//! Drives the joint library through a battle: win chance, damage, sinking warning, and their telemetry.
mod engagement;
use crate::capture::Capture;
use crate::damage::live::{Answer, Candidates, Row, D19};
use crate::sink::{Sink, SinkRow};
use radar_core::{
    battle::BattleView,
    game::Region,
    live::{
        away::{self, Away},
        decoder::{JointCursor, JointWatermark},
        Decoder,
    },
    ships::Catalog,
};
use radar_joint::{story::Story, DamageSnapshot, Prediction, Session, Start, Update, Volatility};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The first second the model has no number for.
const LAST_SEC: i64 = 1200;

/// Display-only side channel of the joint model: win probability, damage estimates, sinking warning.
/// Never written back into `LiveModel`, `Capture`, `Served.live`, `stakes`, or upload packs.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct JointDisplay {
    pub rev: u64,
    pub active: bool,
    pub lib_id: String,
    /// Raw `Prediction.p` of the newest second: for evaluation and diagnostics, never drawn.
    pub p: Option<f64>,
    /// `Prediction.display_p` of the newest second, moved by whoever is `away`: the one number the win-rate readout shows.
    pub display_p: Option<f64>,
    pub opening: Option<f64>,
    pub five: Option<f64>,
    pub has_credit: bool,
    /// Ordered by battle second, the last prediction of each: `(second, arrival_ms, p, display_p)`.
    pub curve: Vec<(i32, u32, f64, f64)>,
    pub away: Vec<Away>,
    /// D19 positive estimates (`points > 0`) keyed by unique non-zero `account_id`, excluding self (`-1`) and `0`.
    pub damage_est: Vec<(i64, i32)>,
    pub d19_stop: Option<String>,
    /// 沉没预警 (crate::sink): empty = not of this battle, "wait" = no numbers yet, "on", "stopped".
    pub sink_status: &'static str,
    /// The battle second of the numbers in `sink_rows`.
    pub sink_sec: u32,
    pub sink_rows: Vec<SinkRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) sink_dual: Option<crate::sink::dual::Projection>,
    /// The battle and the account whose view it is all of: the window drops a snapshot of another.
    pub battle: Option<String>,
    pub viewer: Option<i64>,
    /// How likely the win chance is to move much within a minute: the last one said.
    pub volatility: Option<Volatile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub important: Option<crate::important::Important>,
    /// The win chance by what is known during the countdown.
    pub preview: Option<f64>,
    /// What everybody but the user has dealt so far (`damage::live`). It does not hang on `active` or `d19_stop`.
    pub damage_live: Vec<Row>,
    /// The same of the whole battle, once it is over.
    pub damage_final: Vec<Candidates>,
    /// What the opening win chance is made of (`crate::opening`).
    pub parts: Option<crate::opening::Opening>,
    #[serde(serialize_with = "within")]
    pub story: Option<Arc<Story>>,
    pub seats: Vec<i64>,
    /// Decoder order bound at receipt of the asynchronous explanation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story_seats: Option<Vec<i64>>,
    /// Per-seat observations, with the battle and viewer above. No dependence on story preferences.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "within")]
    pub combat: Option<Arc<radar_joint::combat::Snapshot>>,
    /// Two independent opening estimates. No raw loadouts or player records are serialized.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "within")]
    pub lineup: Option<Arc<radar_joint::lineup::Lineup>>,
    /// How many of `rev` were its: nothing else moved with them (`http::swings_key`).
    #[serde(skip)]
    pub beside: u64,
}

fn within<S: serde::Serializer, T: Serialize>(v: &Option<Arc<T>>, s: S) -> Result<S::Ok, S::Error> {
    v.as_deref().serialize(s)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Volatile {
    pub second: i32,
    pub probability: f64,
    /// 0 low .. 3 very high.
    pub level: u8,
    pub first_alert: bool,
}

impl From<Volatility> for Volatile {
    fn from(v: Volatility) -> Self {
        Self { second: v.second, probability: v.probability, level: v.level, first_alert: v.first_alert }
    }
}

impl JointDisplay {
    /// The win chance and curve on screen are the joint model's; else the original model's (radar-app `Model::joint_p`).
    pub fn on_show(&self) -> bool {
        self.active && self.display_p.is_some() && !self.curve.is_empty()
    }

    pub fn clear_damage(&mut self) -> bool {
        if self.damage_est.is_empty() && self.damage_live.is_empty() && self.damage_final.is_empty() {
            return false;
        }
        self.damage_est.clear();
        self.damage_live.clear();
        self.damage_final.clear();
        self.rev = self.rev.wrapping_add(1).max(1);
        true
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default, Serialize)]
pub struct LatencySummary {
    pub count: usize,
    pub p50_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
    pub max_us: u64,
}

#[derive(Default)]
pub struct LatencyTracker {
    samples_us: Vec<u64>,
}

impl LatencyTracker {
    fn record(&mut self, us: u64) {
        if self.samples_us.len() < 100_000 {
            self.samples_us.push(us);
        }
    }

    #[allow(dead_code)]
    pub fn summary(&self) -> LatencySummary {
        if self.samples_us.is_empty() {
            return LatencySummary::default();
        }
        let mut s = self.samples_us.clone();
        s.sort_unstable();
        let at = |q: f64| -> u64 {
            let idx = ((s.len() - 1) as f64 * q).round() as usize;
            s[idx.min(s.len() - 1)]
        };
        LatencySummary {
            count: s.len(),
            p50_us: at(0.50),
            p95_us: at(0.95),
            p99_us: at(0.99),
            max_us: *s.last().unwrap_or(&0),
        }
    }
}

/// Non-identifying telemetry counters for J04 + D19 acceptance and runtime diagnostics.
#[derive(Default)]
pub struct JointTelemetry {
    pub open_attempts: u64,
    pub open_ok: u64,
    pub open_rejected_by_reason: BTreeMap<String, u64>,
    /// The sinking warning: packets in, five-second marks with numbers, why it stopped.
    pub sink_packets: u64,
    pub sink_issues: u64,
    pub sink_stops: BTreeMap<String, u64>,
    /// Its time on packets without and with numbers.
    pub lat_sink: LatencyTracker,
    pub lat_sink_issue: LatencyTracker,
    /// Sessions by the `[duration_limit, win_score, lose_score]` their header went out with: the library reads them
    /// there alone, and anything but `[1200,1000,0]` is a battle of other rules to it.
    pub open_rules: BTreeMap<String, u64>,
    /// Every `Prediction` handed back, and how `display_p` relates to the raw `p`.
    pub predictions: u64,
    pub predictions_same_second: u64,
    pub display_adjusted: u64,
    pub display_direction_mismatch: u64,
    pub push_calls: u64,
    pub finish_calls: u64,
    pub opening_battles: u64,
    pub window_297_300_battles: u64,
    pub five_battles: u64,
    pub credit_battles: u64,
    pub d19_eligible_battles: u64,
    pub d19_stage0_frames: u64,
    pub d19_complete_24_panels: u64,
    pub d19_missing_team_panels: u64,
    pub d19_observer_extra_panels: u64,
    pub d19_snapshots: u64,
    pub d19_eligible_zero_step_battles: u64,
    pub d19_positive_seats: u64,
    pub d19_stop_reasons: BTreeMap<String, u64>,
    pub fallbacks_by_reason: BTreeMap<String, u64>,
    pub lat_open: LatencyTracker,
    pub lat_push: LatencyTracker,
    pub lat_finish: LatencyTracker,
    /// The live damage estimates (`damage::live`): how often, how long, what was passed over for a newer one, and each
    /// player's number by where it came from and why it fell back.
    pub damage_answers: u64,
    pub damage_passed_over: u64,
    pub damage_sources: BTreeMap<String, u64>,
    pub damage_reasons: BTreeMap<String, u64>,
    pub lat_damage: LatencyTracker,
}

static GLOBAL_TELEMETRY: OnceLock<Mutex<JointTelemetry>> = OnceLock::new();

pub fn global_telemetry() -> &'static Mutex<JointTelemetry> {
    GLOBAL_TELEMETRY.get_or_init(|| Mutex::new(JointTelemetry::default()))
}

fn inc(map: &mut BTreeMap<String, u64>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

/// Strict calendar date validation + Windows local timezone -> UTC Unix seconds.
/// Returns `None` on malformed dates, invalid calendar days (e.g. Feb 30), or timezone conversion failure.
pub fn parse_local_battle_time_utc(s: &str, tz_override: Option<i64>) -> Option<u64> {
    let s = s.trim();
    let (y, m, d, hh, mm, ss): (i32, u32, u32, u32, u32, u32) =
        if s.len() == 15 && s.as_bytes()[8] == b'_' && s.bytes().enumerate().all(|(i, b)| i == 8 || b.is_ascii_digit()) {
            (
                s[0..4].parse().ok()?,
                s[4..6].parse().ok()?,
                s[6..8].parse().ok()?,
                s[9..11].parse().ok()?,
                s[11..13].parse().ok()?,
                s[13..15].parse().ok()?,
            )
        } else {
            let p: Vec<&str> = s.split(['.', ' ', ':']).collect();
            if p.len() != 6 || p.iter().any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            (
                p[2].parse().ok()?,
                p[1].parse().ok()?,
                p[0].parse().ok()?,
                p[3].parse().ok()?,
                p[4].parse().ok()?,
                p[5].parse().ok()?,
            )
        };

    if !(1970..=2100).contains(&y) || !(1..=12).contains(&m) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
    let max_day = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=max_day).contains(&d) {
        return None;
    }

    if let Some(bias_sec) = tz_override {
        let civil = civil_secs(y as i64, m as i64, d as i64, hh as i64, mm as i64, ss as i64)?;
        return u64::try_from(civil - bias_sec).ok();
    }

    windows_local_to_utc(y as u16, m as u16, d as u16, hh as u16, mm as u16, ss as u16)
}

fn civil_secs(y: i64, m: i64, d: i64, hh: i64, mm: i64, ss: i64) -> Option<i64> {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

#[cfg(windows)]
fn windows_local_to_utc(y: u16, m: u16, d: u16, hh: u16, mm: u16, ss: u16) -> Option<u64> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};

    let local = SYSTEMTIME {
        wYear: y,
        wMonth: m,
        wDayOfWeek: 0,
        wDay: d,
        wHour: hh,
        wMinute: mm,
        wSecond: ss,
        wMilliseconds: 0,
    };
    let mut utc = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    let mut ft = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: valid stack pointers to Windows structs.
    unsafe {
        if TzSpecificLocalTimeToSystemTime(core::ptr::null(), &local, &mut utc) == 0 {
            return None;
        }
        if SystemTimeToFileTime(&utc, &mut ft) == 0 {
            return None;
        }
    }
    let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    ticks.checked_sub(EPOCH_DIFF_100NS).map(|t| t / 10_000_000)
}

#[cfg(not(windows))]
fn windows_local_to_utc(_y: u16, _m: u16, _d: u16, _hh: u16, _mm: u16, _ss: u16) -> Option<u64> {
    None
}

fn region_upper(region: Region) -> &'static str {
    match region {
        Region::Asia => "ASIA",
        Region::Eu => "EU",
        Region::Na => "NA",
        Region::Cn => "CN",
        Region::Ru => "RU",
    }
}

type JointIdentity = (Option<i64>, Vec<(i64, i64, i64, bool)>);

/// The countdown as the session was given it, put together in one packet, to be asked again with other players in the
/// seats (`crate::opening`).
#[derive(Clone)]
pub struct Lead {
    start: Start,
    clock: f64,
    live: Value,
    /// Every player's seat and record by place, as the revisions so far leave them.
    seats: BTreeMap<u64, Value>,
    records: BTreeMap<u64, Value>,
    applied_utc_ms: Value,
    callbacks: Vec<Value>,
    maxima: Vec<Value>,
}

impl Lead {
    fn new(start: Start) -> Self {
        Self { start, clock: 0.0, live: Value::Null, seats: BTreeMap::new(), records: BTreeMap::new(), applied_utc_ms: Value::Null, callbacks: Vec::new(), maxima: Vec::new() }
    }

    /// Takes in one packet, its revisions as the session does (`radar_joint::stats::Roster::revise`). Of a battle that
    /// runs only those: records may still come in.
    fn take(&mut self, clock: f64, live: &Value, inputs: &[Value], callbacks: &[Value], maxima: &[Value]) {
        if live["stage"] == 1 {
            (self.clock, self.live) = (clock, live.clone());
            self.callbacks.extend_from_slice(callbacks);
            self.maxima.extend_from_slice(maxima);
        }
        let rows = |v: &Value| -> Vec<(u64, Value)> { v.as_array().into_iter().flatten().filter_map(|r| Some((r[0].as_u64()?, r[1].clone()))).collect() };
        for v in inputs {
            if v["stats_missing"] == true {
                self.records.clear();
            }
            self.seats.extend(rows(&v["seats"]));
            self.records.extend(rows(&v["stats"]));
            for (i, change) in rows(&v["seat_floats"]) {
                if let (Some(seat), Some(change)) = (self.seats.get_mut(&i), change.as_object()) {
                    change.iter().for_each(|(k, x)| seat[k] = x.clone());
                }
            }
            self.applied_utc_ms = v["applied_utc_ms"].clone();
        }
    }

    /// Refresh31_s's chance for this countdown with each player of `partner` in the other's seat, given what the old
    /// model says of that.
    pub fn again(&self, partner: &std::collections::HashMap<i64, i64>, own: &radar_model_sys::Own, divisions: &impl Serialize) -> Option<f64> {
        use crate::opening::{exchanged, RECORD_KEYS, SEAT_KEYS};
        let mut live = self.live.clone();
        (live["p"], live["own"], live["divisions"]) = (json!(own.with), json!(own), json!(divisions));
        let packet = json!({
            "clock": self.clock, "live": live, "callbacks": self.callbacks, "maxima": self.maxima,
            "inputs": [{
                "input_revision": 0, "before_frame": 0, "applied_sec": null, "prediction_sec": null, "applied_utc_ms": self.applied_utc_ms,
                "seats": exchanged(&self.seats, partner, &SEAT_KEYS), "stats": exchanged(&self.records, partner, &RECORD_KEYS),
            }],
        });
        let mut session = Session::open(&self.start)?;
        session.push(1, packet.to_string())?;
        session.preview()?
    }
}

struct FrozenFrame {
    /// Frozen when the observation arrived, before waiting for the joint header.
    lineup: Option<Vec<u8>>,
    _frame_idx: usize,
    clock: f64,
    live_subset: Value,
    watermark: Option<JointWatermark>,
    inputs: Vec<(Value, Vec<String>)>,
    identity: JointIdentity,
    header_roster: Option<Vec<Value>>,
    header_rules: Option<Value>,
    /// `Decoder::joint_away`.
    away: Vec<(i64, bool)>,
}

enum State {
    WaitingForHeader { buffered: Vec<FrozenFrame> },
    Active {
        /// None once the win chance is out: the sinking warning goes on without it.
        session: Option<Session>,
        /// The countdown, for the parts of the opening win chance.
        lead: Option<Lead>,
        sink: Option<Sink>,
        seq: u64,
        roster_accounts: Vec<i64>,
        initial_identity: JointIdentity,
        ended: bool,
        d19_eligible: bool,
        d19_had_step: bool,
        saw_opening: bool,
        saw_297_300: bool,
        saw_five: bool,
        saw_credit: bool,
    },
    Disabled { _reason: &'static str },
}

pub struct JointConfig {
    pub region: Region,
    pub start_utc: Option<u64>,
    pub battle_meta_base: Value,
    pub arena_vehicles: Vec<radar_core::arena::Vehicle>,
}

impl JointConfig {
    /// `battle_meta` is the capture's. The session opens during the countdown, before the stream tells the battle's
    /// length, so the arena's goes in for the header.
    pub fn new(region: Region, start_utc: Option<u64>, battle_meta: &Value, arena: &radar_core::arena::Arena) -> Self {
        let mut battle_meta_base = battle_meta.clone();
        if let Some(secs) = arena.duration.as_ref().and_then(Value::as_i64).filter(|s| (1..=86400).contains(s)) {
            battle_meta_base["duration_limit"] = json!(secs);
        }
        Self { region, start_utc, battle_meta_base, arena_vehicles: arena.vehicles.clone() }
    }
}

/// Which of its two a runner drives. A replay gives each a runner and a thread of its own (replay_joint.rs).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Lanes {
    #[default]
    Both,
    /// The win forecast, the damage estimate and 胜率解读: no sinking warning.
    Forecast,
    /// The sinking warning alone.
    Sinking,
}

pub struct JointRunner {
    engagement: engagement::Tracker,
    cfg: JointConfig,
    state: State,
    frame_idx: usize,
    // The most recent estimate can be unavailable even with an earlier eligible frame.
    lineup_pending: bool,
    obs_cursor: JointCursor,
    input_cursor: usize,
    curve_map: BTreeMap<i32, (u32, f64, f64)>,
    damage_cache: BTreeMap<i64, i32>,
    /// The live model's last numbers, zeros too, while it runs.
    d19: Option<D19>,
    display: JointDisplay,
    important: crate::important::Observer,
    /// When the last packet came, and the last sinking numbers.
    last_packet: Instant,
    last_issue: Instant,
    /// Monotonic high-water `battle_sec` observed by `note_away`.
    away_sec: i64,
    pub lanes: Lanes,
}

/// The numbers come every five battle seconds: closer together than this, an old battle is being read again.
const CATCHING_UP: Duration = Duration::from_secs(2);
/// With nothing from the game for so long, the ships on the list may be gone.
const SILENT: Duration = Duration::from_secs(10);

const MAX_HEADER_BUFFER: usize = 64;

impl JointRunner {
    pub fn new(cfg: JointConfig) -> Self {
        let mut display = JointDisplay {
            lib_id: radar_joint::LIB_ID.to_string(),
            ..Default::default()
        };
        let state = if cfg.region == Region::Ru {
            Self::record_fallback("ru_unsupported");
            State::Disabled { _reason: "ru_unsupported" }
        } else if cfg.battle_meta_base.get("match_group").and_then(Value::as_str) == Some("clan") {
            Self::record_fallback("cw_unsupported");
            State::Disabled { _reason: "cw_unsupported" }
        } else if !crate::preload::ready() && !radar_joint::warm_up() {
            Self::record_fallback("not_ready");
            State::Disabled { _reason: "not_ready" }
        } else if cfg.start_utc.is_none() {
            Self::record_fallback("invalid_start_utc");
            State::Disabled {
                _reason: "invalid_start_utc",
            }
        } else {
            State::WaitingForHeader {
                buffered: Vec::new(),
            }
        };
        display.active = false;
        Self {
            cfg,
            state,
            engagement: Default::default(),
            frame_idx: 0,
            lineup_pending: false,
            obs_cursor: JointCursor::default(),
            input_cursor: 0,
            curve_map: BTreeMap::new(),
            damage_cache: BTreeMap::new(),
            d19: None,
            display,
            important: crate::important::Observer::negotiated(),
            last_packet: Instant::now(),
            last_issue: Instant::now(),
            away_sec: -1,
            lanes: Lanes::Both,
        }
    }

    /// The battle has ended, as the forecast was told.
    pub fn over(&self) -> bool {
        matches!(self.state, State::Active { ended: true, .. })
    }

    /// 胜率解读 for a replay, without its details, said before each frame is given: on, and every answer is kept until
    /// `explain_taken` reads it, however far the frames run ahead. `more` = the frame after this is of the same second,
    /// which is then the one explained.
    pub fn explain_replay(&mut self, more: bool) {
        if let State::Active { session: Some(session), ended: false, .. } = &mut self.state {
            session.explain_replay(more);
        }
    }

    /// What 胜率解读 has come to since the last call, in order (a replay's are kept until read); whether more is to come.
    pub fn explain_taken(&mut self, into: &mut Vec<Arc<Story>>) -> bool {
        let State::Active { session: Some(session), .. } = &mut self.state else { return false };
        loop {
            let (story, busy) = session.told();
            match story.filter(|s| into.last().is_none_or(|l| !Arc::ptr_eq(l, s))) {
                Some(new) => into.push(new),
                None => return busy,
            }
        }
    }

    /// 胜率解读 says something of the battle as it is now.
    pub fn explains(&self) -> bool {
        matches!(self.state, State::Active { session: Some(_), ended: false, .. })
    }

    pub(super) fn save_engagement(&self, logs: &std::path::Path) {
        if let Some(id) = self.display.battle.as_deref().filter(|_| self.display.active) {
            self.engagement.save(logs, id);
        }
    }

    pub fn display(&self) -> &JointDisplay {
        &self.display
    }

    /// The countdown as Refresh31_s was given it; None in a battle it does not read.
    pub fn lead(&self) -> Option<&Lead> {
        match &self.state {
            State::Active { session: Some(_), lead, .. } => lead.as_ref(),
            _ => None,
        }
    }

    /// 胜率解读 off (0), on (1), or on with its details open (2), at any time; whether that is news. The forecasts are the
    /// same either way.
    pub fn explain(&mut self, level: u8) -> bool {
        if let State::Active { session: Some(session), ended: false, .. } = &mut self.state {
            session.explain(level > 0, level > 1);
        }
        self.explained()
    }

    /// Shows what 胜率解读 has come to since: it works beside the forecast, on a thread of its own.
    pub fn explained(&mut self) -> bool {
        let story = match &mut self.state {
            State::Active { session: Some(session), ended: false, .. } => session.story(),
            _ => None,
        };
        if self.display.story == story {
            return false;
        }
        self.display.story_seats = story.as_ref().map(|_| self.display.seats.clone());
        self.display.story = story;
        self.bump_rev();
        self.display.beside += 1;
        true
    }

    /// Shows `parts` from now on; whether that is news.
    pub fn show_parts(&mut self, parts: Option<&crate::opening::Opening>) -> bool {
        if self.display.parts.as_ref() == parts {
            return false;
        }
        self.display.parts = parts.cloned();
        self.bump_rev();
        true
    }

    #[allow(dead_code)]
    pub fn is_disabled(&self) -> bool {
        matches!(self.state, State::Disabled { .. })
    }

    fn record_fallback(reason: &str) {
        if let Ok(mut g) = global_telemetry().lock() {
            inc(&mut g.fallbacks_by_reason, reason);
        }
    }

    fn bump_rev(&mut self) {
        self.display.rev = self.display.rev.wrapping_add(1).max(1);
    }

    fn disable(&mut self, reason: &'static str) -> bool {
        self.state = State::Disabled { _reason: reason };
        self.clear_win(reason);
        self.stop_sink(reason);
        self.bump_rev();
        true
    }

    /// Ends the win chance and the damage estimates alone; the window goes back to the original model, number and curve
    /// together.
    fn drop_win(&mut self, reason: &'static str) -> bool {
        match &mut self.state {
            State::Active { session, sink: Some(_), .. } => *session = None,
            _ => return self.disable(reason),
        }
        self.clear_win(reason);
        self.bump_rev();
        true
    }

    fn clear_win(&mut self, reason: &'static str) {
        Self::record_fallback(reason);
        self.curve_map.clear();
        self.damage_cache.clear();
        self.away_sec = -1;
        self.display = JointDisplay {
            rev: self.display.rev,
            lib_id: std::mem::take(&mut self.display.lib_id),
            d19_stop: Some(reason.to_string()),
            sink_status: self.display.sink_status,
            sink_sec: self.display.sink_sec,
            sink_rows: std::mem::take(&mut self.display.sink_rows),
            sink_dual: self.display.sink_dual.take(),
            battle: self.display.battle.take(),
            viewer: self.display.viewer,
            damage_live: std::mem::take(&mut self.display.damage_live),
            damage_final: std::mem::take(&mut self.display.damage_final),
            parts: self.display.parts.take(),
            seats: std::mem::take(&mut self.display.seats),
            beside: self.display.beside,
            ..Default::default()
        };
        self.d19 = None;
    }

    /// Names the battle as the history and the window do: "20261213_215811".
    pub fn of(mut self, arena: &radar_core::arena::Arena) -> Self {
        let parts: Vec<&str> = arena.date_time.as_deref().unwrap_or_default().split(['.', ' ', ':']).collect();
        if let [d, mo, y, h, mi, s] = parts[..] {
            self.display.battle = Some(format!("{y}{mo}{d}_{h}{mi}{s}"));
        }
        self
    }

    pub fn d19(&self) -> Option<&D19> {
        self.d19.as_ref()
    }

    /// The newest live estimates, or with `over` those of the whole battle.
    pub fn show_damage(&mut self, answer: Answer, over: bool) -> bool {
        #[cfg(test)]
        perf_tap::record_damage_answer(over, &answer);
        if let Ok(mut g) = global_telemetry().lock() {
            g.damage_answers += 1;
            g.damage_passed_over += answer.passed_over;
            g.lat_damage.record(answer.took.as_micros() as u64);
            answer.failed.iter().for_each(|why| inc(&mut g.damage_reasons, why));
            for r in &answer.rows {
                inc(&mut g.damage_sources, &serde_json::to_string(&r.source).unwrap_or_default());
                r.reason.iter().for_each(|why| inc(&mut g.damage_reasons, why));
            }
        }
        let after = if over { answer.candidates } else { Vec::new() };
        if self.display.damage_live == answer.rows && self.display.damage_final == after {
            return false;
        }
        (self.display.damage_live, self.display.damage_final) = (answer.rows, after);
        self.bump_rev();
        true
    }

    /// The stream broke off: what it said last is no number of now.
    pub fn drop_damage(&mut self) -> bool {
        self.d19 = None;
        self.display.clear_damage()
    }

    fn stop_sink(&mut self, reason: &str) {
        if let State::Active { sink, .. } = &mut self.state {
            *sink = None;
        }
        self.display.sink_dual = None;
        self.display.sink_rows.clear();
        if !matches!(self.display.sink_status, "" | "stopped") {
            self.display.sink_status = "stopped";
            if let Ok(mut g) = global_telemetry().lock() {
                inc(&mut g.sink_stops, reason);
            }
        }
    }

    /// The list of a stream that went quiet: its clock stands still, so its rows would never grow old by themselves.
    pub fn idle(&mut self) -> bool {
        let quiet = self.last_packet.elapsed();
        self.idle_for(quiet) || (quiet < SILENT && self.opening_ready())
    }

    /// Read the same packet again when the opening worker finishes between two live packets.
    fn opening_ready(&mut self) -> bool {
        let Some(old) = self.display.combat.as_mut().filter(|s| s.opening.is_none()) else { return false };
        let State::Active { session: Some(session), ended: false, .. } = &mut self.state else { return false };
        let Some(next) = session.combat(old.sequence, old.second) else { return false };
        if next.opening.is_none() || !next.players.iter().zip(&old.players)
            .all(|(a, b)| (a.account, a.ship, a.ally) == (b.account, b.ship, b.ally))
        {
            return false;
        }
        // An idle timeout may already have hidden a stale engagement. Only add the opening.
        Arc::make_mut(old).opening = next.opening;
        self.bump_rev();
        self.display.beside += 1;
        true
    }

    fn idle_for(&mut self, quiet: Duration) -> bool {
        if !matches!(self.state, State::Active { ended: false, .. }) {
            return false;
        }
        if quiet > Duration::from_secs(5) { self.engagement.gap(); }
        let mut stale = quiet > Duration::from_secs(5) && self.close_engagements(radar_joint::combat::State::Gap);
        stale |= self.important.idle(&mut self.display, quiet);
        let cleared = quiet >= SILENT
            && match &mut self.state {
                State::Active { sink: Some(sink), .. } => sink.clear(),
                _ => false,
            };
        let cleared = (quiet >= SILENT && self.display.sink_dual.take().is_some()) || cleared;
        if cleared {
            self.display.sink_rows.clear();
        }
        if stale || cleared {
            self.bump_rev();
            self.display.beside += 1;
        }
        stale || cleared
    }

    /// Before a frame of a recording: it is read faster than it was played, and none of it is late.
    pub fn on_time(&mut self) {
        // of_log recreates a live header. A seek must not recreate a live alert.
        self.important.stop(&mut self.display);
        self.last_issue = Instant::now().checked_sub(CATCHING_UP).unwrap_or(self.last_issue);
    }

    /// The packet's part of the sinking warning. Its callbacks are the ones the win chance gets: drained once for both.
    fn advance_sink(&mut self, clock: f64, live: &Value, callbacks: &[Value], inputs: &[Value], decoder: &Decoder, wm: Option<&JointWatermark>, maxima: &[Value]) -> bool {
        use crate::sink::dual::{Projection, Update as Lists};
        let State::Active { sink: Some(sink), .. } = &mut self.state else { return false };
        let fresh = self.last_issue.elapsed() >= CATCHING_UP;
        let issued = sink.issued;
        let t0 = Instant::now();
        sink.stats(inputs);
        let out = sink.step(clock, live, callbacks, fresh);
        let took = t0.elapsed().as_micros() as u64;
        let (issued, mut rows) = (sink.issued != issued, sink.rows());
        if let Ok(mut g) = global_telemetry().lock() {
            g.sink_packets += 1;
            g.sink_issues += u64::from(issued);
            if issued { &mut g.lat_sink_issue } else { &mut g.lat_sink }.record(took);
        }
        let changed = match out {
            Ok(changed) => changed,
            Err(e) => {
                eprintln!("沉没预警停了: {e:?}");
                self.stop_sink(&format!("{e:?}"));
                return true;
            }
        };
        if issued {
            self.last_issue = Instant::now();
            self.display.sink_sec = live["sec"].as_u64().unwrap_or(0) as u32;
        }
        let first = issued && self.display.sink_status == "wait";
        if first {
            self.display.sink_status = "on";
        }
        let mut updated = false;
        if let Some(runtime) = &mut sink.dual {
            let next = runtime.take(decoder, wm, clock, live, callbacks, inputs, maxima, fresh, issued, &rows);
            let dual = match next {
                Some(Lists::Replace { version, rows, mini, .. }) => Some(Projection { version, sec: self.display.sink_sec, rows, mini }),
                Some(Lists::Clear) => Some(Projection { version: 2, sec: self.display.sink_sec, rows: vec![], mini: None }),
                Some(Lists::Unchanged) => self.display.sink_dual.clone(),
                _ => {
                    sink.dual = None;
                    None
                }
            };
            updated = dual != self.display.sink_dual;
            self.display.sink_dual = dual;
        }
        sink.first_reports(self.display.sink_dual.as_ref(), &mut rows, fresh && issued);
        self.display.sink_rows = rows;
        changed || first || updated
    }

    fn live_subset(raw_live: &Value) -> Value {
        let mut out = serde_json::Map::new();
        for key in [
            "stage",
            "sec",
            "p",
            "score",
            "my_team",
            "zones",
            "ship_weights",
            "players",
            "named",
            "divisions",
            "own",
        ] {
            if let Some(v) = raw_live.get(key) {
                if !v.is_null() {
                    out.insert(key.to_string(), v.clone());
                }
            }
        }
        Value::Object(out)
    }

    /// Whether a header built now holds the battle's rules. Without its length from either side, the session waits for
    /// the battle to run.
    fn rules_ready(battle_meta_base: &Value, r: &Value) -> bool {
        let length = !r["duration_limit"].is_null() || !battle_meta_base["duration_limit"].is_null();
        let has_rule = !r["duration_limit"].is_null() || !r["win_score"].is_null();
        let zones_ready = r.get("zones").and_then(Value::as_array).is_none_or(|zs| {
            zs.is_empty()
                || zs
                    .iter()
                    .any(|z| z.get(1).is_some_and(|v| !v.is_null()) || z.get(3).is_some_and(|v| !v.is_null()))
        });
        length && has_rule && zones_ready
    }

    /// Validates that `roster` has 1..=12 unique non-zero accounts per side, valid ship/team/vehicle, and 1 self.
    fn build_header(
        battle_meta_base: &Value,
        roster: &[Value],
        rules: &Value,
        catalog: &Catalog,
    ) -> Option<(String, Vec<i64>)> {
        let mut allies = Vec::new();
        let mut enemies = Vec::new();
        let mut roster_accounts = Vec::with_capacity(roster.len());
        let mut seen_acc = BTreeSet::new();
        let mut seen_veh = BTreeSet::new();
        let mut self_team = None;
        let mut self_count = 0usize;

        for row in roster {
            let vid = row.get("vehicle_id").and_then(Value::as_i64).filter(|&v| v > 0)?;
            let acc = row.get("account_id").and_then(Value::as_i64).filter(|&a| a > 0)?;
            let team = row.get("team_id").and_then(Value::as_i64).filter(|&t| t == 0 || t == 1)?;
            let _ship_id = row.get("ship_id").and_then(Value::as_i64).filter(|&s| s > 0)?;
            let is_self = row.get("is_self").and_then(Value::as_bool)?;
            if !seen_acc.insert(acc) || !seen_veh.insert(vid) {
                return None;
            }
            if is_self {
                self_count += 1;
                self_team = Some(team);
            }
            roster_accounts.push(acc);
        }
        let my_team = self_team.filter(|_| self_count == 1)?;

        let mut clean_roster = Vec::with_capacity(roster.len());
        for row in roster {
            let _vid = row["vehicle_id"].as_i64()?;
            let acc = row["account_id"].as_i64()?;
            let team = row["team_id"].as_i64()?;
            let ship_id = row["ship_id"].as_i64()?;
            let is_self = row["is_self"].as_bool()?;
            let info = catalog.get(&ship_id.to_string());
            let tier = row.get("tier").and_then(Value::as_u64).unwrap_or(u64::from(info.tier));
            let kind = row
                .get("kind")
                .and_then(Value::as_str)
                .filter(|k| !k.is_empty())
                .unwrap_or(info.kind.as_str());
            if !matches!(
                kind,
                "Destroyer" | "Cruiser" | "Battleship" | "AirCarrier" | "Submarine"
            ) {
                return None;
            }
            let player_entry = json!({
                "account_id": acc,
                "ship": { "id": ship_id, "tier": tier, "kind": kind },
                "is_self": is_self
            });
            if team == my_team {
                allies.push(player_entry);
            } else {
                enemies.push(player_entry);
            }
            let mut item = serde_json::Map::new();
            for k in [
                "vehicle_id",
                "account_id",
                "team_id",
                "is_self",
                "ship_id",
                "prebattle_id_start",
            ] {
                item.insert(k.to_string(), row.get(k).cloned().unwrap_or(Value::Null));
            }
            item.insert("tier".to_string(), json!(tier));
            item.insert("kind".to_string(), json!(kind));
            clean_roster.push(Value::Object(item));
        }
        if !(1..=12).contains(&allies.len()) || !(1..=12).contains(&enemies.len()) {
            return None;
        }

        let mut meta = battle_meta_base.clone();
        if let (Some(m_obj), Some(r_obj)) = (meta.as_object_mut(), rules.as_object()) {
            for (k, v) in r_obj {
                // a rule the stream has not told yet does not erase the arena's
                if !v.is_null() || !m_obj.contains_key(k) {
                    m_obj.insert(k.clone(), v.clone());
                }
            }
            m_obj.insert(
                "team_size_actual".to_string(),
                json!([
                    roster.iter().filter(|r| r["team_id"] == 0).count(),
                    roster.iter().filter(|r| r["team_id"] == 1).count(),
                ]),
            );
        }

        let header = json!({
            "battle": {
                "allies": { "players": allies },
                "enemies": { "players": enemies }
            },
            "research": {
                "battle_meta": meta,
                "roster": clean_roster,
                "inputs": []
            }
        })
        .to_string();
        Some((header, roster_accounts))
    }

    /// The auxiliary channel snapshots both identity and configuration at observation time.
    /// Hydrating it later, when the full roster arrives, could change an earlier estimate.
    fn freeze_lineup(
        &mut self,
        decoder: &Decoder,
        catalog: &Catalog,
        live: &Value,
        clock: f64,
        idx: usize,
        inputs: &[(Value, Vec<String>)],
    ) -> Option<Vec<u8>> {
        if !self.is_random() || self.display.lineup.as_ref().is_some_and(|s| s.locked) {
            return None;
        }
        let stage = live["stage"].as_i64();
        if stage == Some(0) || !live["sec"].is_null() {
            if !self.lineup_pending {
                return None;
            }
            // Never send battle data or revisions. The timer can follow the stage change.
            let start = decoder.opening_start_ms();
            self.lineup_pending = start.is_none();
            return serde_json::to_vec(&json!({
                "idx":idx, "live":{"stage":0}, "start_ms":start
            })).ok();
        }
        let setup = decoder.opening_loadout(catalog)?;
        let updates = Self::hydrate_inputs_accounts(inputs.to_vec(), decoder.players(), &self.cfg.arena_vehicles)?;
        self.lineup_pending = true;
        serde_json::to_vec(&json!({
            "idx":idx, "clock":clock, "inputs":updates, "setup":setup,
            "live":{"stage":stage,"sec":null,"p":live["p"],"my_team":live["my_team"]}
        })).ok()
    }

    pub fn on_frame(
        &mut self,
        base_line: &Value,
        decoder: &Decoder,
        catalog: &Catalog,
        capture: &Capture,
        _view: &BattleView,
    ) -> bool {
        self.display.viewer = self.display.viewer.or_else(|| decoder.me().and_then(|p| p.account).filter(|a| *a > 0));
        if matches!(self.state, State::Disabled { .. }) {
            return false;
        }
        if capture.has_prediction_gap() {
            return self.disable("input_prediction_gap");
        }
        let clock = base_line.get("clock").and_then(Value::as_f64).unwrap_or(0.0);
        let raw_live = &base_line["live"];
        if raw_live.is_null() || raw_live["settled"] == true {
            return false;
        }
        self.last_packet = Instant::now();
        let frame_idx = self.frame_idx;
        self.frame_idx = self.frame_idx.saturating_add(1);

        let live_subset = Self::live_subset(raw_live);
        let inputs = capture.inputs_with_names_until(&mut self.input_cursor, frame_idx);

        let frozen = FrozenFrame {
            lineup: self.freeze_lineup(decoder, catalog, &live_subset, clock, frame_idx, &inputs),
            _frame_idx: frame_idx,
            clock,
            live_subset,
            watermark: decoder.joint_watermark(),
            inputs,
            identity: decoder.joint_identity(),
            header_roster: decoder.joint_roster(catalog),
            header_rules: decoder.joint_rules(),
            away: decoder.joint_away(),
        };

        if let State::WaitingForHeader { buffered } = &mut self.state {
            buffered.push(frozen);
            let latest = buffered.last().unwrap();
            let stage = latest.live_subset.get("stage").and_then(Value::as_i64);
            let rules_ready = latest.header_rules.as_ref().is_some_and(|r| Self::rules_ready(&self.cfg.battle_meta_base, r));
            let built = latest
                .header_roster
                .as_deref()
                .zip(latest.header_rules.as_ref())
                .and_then(|(r, rules)| {
                    Self::build_header(&self.cfg.battle_meta_base, r, rules, catalog)
                });

            if let Some((header, roster_accounts)) = built.filter(|_| rules_ready || stage == Some(0)) {
                let sent: Value = serde_json::from_str(&header).unwrap_or_default();
                let limits = json!(["duration_limit", "win_score", "lose_score"].map(|k| &sent["research"]["battle_meta"][k])).to_string();
                let start = Start {
                    start_utc: self.cfg.start_utc.unwrap(),
                    region: region_upper(self.cfg.region).to_string(),
                    modern: true,
                    header,
                };
                #[cfg(test)]
                perf_tap::record_open(&start, region_upper(self.cfg.region), &sent["research"]);
                let t0 = Instant::now();
                let session = if self.lanes == Lanes::Sinking { None } else { Session::open(&start) };
                let elapsed_us = t0.elapsed().as_micros() as u64;
                if let Ok(mut g) = global_telemetry().lock() {
                    g.open_attempts += 1;
                    inc(&mut g.open_rules, &limits);
                    g.lat_open.record(elapsed_us);
                }
                let sink = if self.lanes == Lanes::Forecast { None } else { Sink::new(region_upper(self.cfg.region), &sent["research"]).map_err(|why| eprintln!("这局没有沉没预警: {why}")).ok() };
                self.display.sink_status = if sink.is_some() { "wait" } else { "" };
                if session.is_none() {
                    if let Ok(mut g) = global_telemetry().lock() {
                        inc(&mut g.open_rejected_by_reason, "session_open_none");
                    }
                    if sink.is_none() {
                        return self.disable("open_rejected");
                    }
                    Self::record_fallback("open_rejected");
                }
                let opened = session.is_some();
                let lead = opened.then(|| Lead::new(start));
                let d19_stop_init = session.as_ref().map_or(Some("open_rejected"), |s| s.reason()).map(str::to_string);
                let d19_eligible = d19_stop_init.is_none();
                if let Ok(mut g) = global_telemetry().lock() {
                    g.open_ok += u64::from(opened);
                    if d19_eligible {
                        g.d19_eligible_battles += 1;
                    } else if let Some(r) = d19_stop_init.as_deref() {
                        inc(&mut g.d19_stop_reasons, r);
                    }
                }
                let initial_identity = latest.identity.clone();
                let to_replay = match std::mem::replace(
                    &mut self.state,
                    State::Active {
                        session,
                        lead,
                        sink,
                        seq: 1,
                        roster_accounts,
                        initial_identity,
                        ended: false,
                        d19_eligible,
                        d19_had_step: false,
                        saw_opening: false,
                        saw_297_300: false,
                        saw_five: false,
                        saw_credit: false,
                    },
                ) {
                    State::WaitingForHeader { buffered } => buffered,
                    _ => unreachable!(),
                };
                self.display.active = opened;
                self.display.seats = ["allies", "enemies"].iter().flat_map(|side| sent["battle"][side]["players"].as_array().into_iter().flatten()).filter_map(|p| p["account_id"].as_i64()).collect();
                self.display.d19_stop = d19_stop_init;
                let mut changed = true;
                for item in to_replay {
                    if self.push_frozen(item, decoder, false) {
                        changed = true;
                    }
                    if matches!(self.state, State::Disabled { .. }) {
                        return true;
                    }
                }
                return changed;
            }
            if stage == Some(0) || buffered.len() >= MAX_HEADER_BUFFER {
                if let Ok(mut g) = global_telemetry().lock() {
                    g.open_attempts += 1;
                    inc(&mut g.open_rejected_by_reason, "incomplete_roster");
                }
                return self.disable("incomplete_roster");
            }
            return false;
        }

        self.push_frozen(frozen, decoder, true)
    }

    fn hydrate_inputs_accounts(
        inputs: Vec<(Value, Vec<String>)>,
        players: &[radar_core::live::decoder::Player],
        arena: &[radar_core::arena::Vehicle],
    ) -> Option<Vec<Value>> {
        use std::collections::HashMap;
        let mut by_name: HashMap<&str, Option<i64>> = HashMap::new();
        let mut by_roster_id: HashMap<i64, Option<i64>> = HashMap::new();
        for p in players {
            if p.list == 2 {
                continue;
            }
            let Some(acc) = p.account.filter(|&a| a > 0) else {
                continue;
            };
            by_roster_id
                .entry(p.id)
                .and_modify(|slot| {
                    if *slot != Some(acc) {
                        *slot = None;
                    }
                })
                .or_insert(Some(acc));
            if let Some(name) = p.name.as_deref() {
                by_name
                    .entry(name)
                    .and_modify(|slot| {
                        if *slot != Some(acc) {
                            *slot = None;
                        }
                    })
                    .or_insert(Some(acc));
            }
        }
        let mut arena_id_counts: HashMap<i64, usize> = HashMap::new();
        for v in arena {
            *arena_id_counts.entry(v.id).or_default() += 1;
        }
        let mut alias_roster_id: HashMap<&str, Option<i64>> = HashMap::new();
        for v in arena {
            if !radar_core::arena::is_streamer_alias(&v.name) {
                continue;
            }
            let vid = (arena_id_counts.get(&v.id) == Some(&1)).then_some(v.id);
            alias_roster_id
                .entry(v.name.as_str())
                .and_modify(|slot| *slot = None)
                .or_insert(vid);
        }
        let resolve_alias_by_name = |name: &str| -> Option<i64> {
            let rid = alias_roster_id.get(name).copied().flatten()?;
            by_roster_id.get(&rid).copied().flatten()
        };
        let resolve_alias_by_idx = |idx: usize| -> Option<i64> {
            let v = arena.get(idx)?;
            (arena_id_counts.get(&v.id) == Some(&1))
                .then_some(v.id)
                .and_then(|rid| by_roster_id.get(&rid).copied().flatten())
        };
        let valid_acc = |v: Option<&Value>| -> Option<i64> {
            match v {
                Some(Value::Number(n)) => n.as_i64().filter(|&a| a > 0),
                Some(Value::String(s)) => s.parse::<i64>().ok().filter(|&a| a > 0),
                _ => None,
            }
        };
        let mut out = Vec::with_capacity(inputs.len());
        for (mut rev, seat_names) in inputs {
            for is_seats in [true, false] {
                let field = if is_seats { "seats" } else { "stats" };
                let Some(arr) = rev.get_mut(field).and_then(Value::as_array_mut) else {
                    continue;
                };
                for item in arr {
                    let Some(pair) = item.as_array_mut() else { continue };
                    let idx = pair.first().and_then(Value::as_u64).and_then(|u| usize::try_from(u).ok())?;
                    let Some(obj) = pair.get_mut(1).and_then(Value::as_object_mut) else {
                        continue;
                    };
                    let name = if is_seats {
                        seat_names.get(idx).map(String::as_str)
                    } else {
                        arena.get(idx).map(|v| v.name.as_str())
                    };
                    let is_alias = name.is_some_and(radar_core::arena::is_streamer_alias);
                    let alias_acc = if is_alias {
                        if is_seats {
                            name.and_then(resolve_alias_by_name)
                        } else {
                            resolve_alias_by_idx(idx)
                        }
                    } else {
                        None
                    };
                    if let Some(existing) = valid_acc(obj.get("account_id")) {
                        if is_alias && alias_acc.is_some_and(|exp| exp != existing) {
                            return None;
                        }
                        continue;
                    }
                    let acc = if is_alias {
                        alias_acc?
                    } else {
                        let name = name?;
                        by_name.get(name).copied().flatten()?
                    };
                    obj.insert("account_id".to_string(), json!(acc.to_string()));
                }
            }
            out.push(rev);
        }
        Some(out)
    }

    /// Pre-header buffered frames may have an incomplete `me` or roster; reject only contradictions.
    fn pre_header_identity_consistent(item: &JointIdentity, initial: &JointIdentity) -> bool {
        if item.0.is_some() && item.0 != initial.0 {
            return false;
        }
        item.1.iter().all(|&(vid, acc, team, is_self)| {
            initial.1.iter().any(|&(ivid, iacc, iteam, iis_self)| {
                ivid == vid && iacc == acc && iteam == team && (!is_self || iis_self)
            })
        })
    }

    fn push_frozen(&mut self, item: FrozenFrame, decoder: &Decoder, strict_identity: bool) -> bool {
        if let State::Active {
            initial_identity,
            ended,
            ..
        } = &self.state
        {
            if *ended {
                return false;
            }
            let identity_ok = if strict_identity {
                &item.identity == initial_identity
            } else {
                Self::pre_header_identity_consistent(&item.identity, initial_identity)
            };
            if !identity_ok {
                return self.disable("viewpoint_changed");
            }
        }
        let inputs = if item.inputs.is_empty() {
            Vec::new()
        } else {
            let Some(hydrated) = Self::hydrate_inputs_accounts(
                item.inputs,
                decoder.players(),
                &self.cfg.arena_vehicles,
            ) else {
                return self.disable("incomplete_input_account_id");
            };
            hydrated
        };
        let battle_sec = item.live_subset.get("sec").and_then(Value::as_i64);
        let stage = item.live_subset.get("stage").and_then(Value::as_i64);
        let (callbacks, maxima, break_ms) = decoder.joint_drain_packet(
            &mut self.obs_cursor,
            item.clock,
            battle_sec,
            item.watermark.as_ref(),
        );
        let sink_changed = self.advance_sink(item.clock, &item.live_subset, &callbacks, &inputs, decoder, item.watermark.as_ref(), &maxima);
        if sink_changed {
            self.bump_rev();
        }
        if matches!(self.state, State::Active { session: None, sink: None, .. }) {
            return self.disable("stopped");
        }
        // a battle played to its last second: the model refuses 20:00 itself, and its last number stands
        if battle_sec.is_some_and(|sec| sec >= LAST_SEC) {
            if self.important.stop(&mut self.display) {
                self.bump_rev();
                return true;
            }
            return sink_changed;
        }

        if let State::Active { lead: Some(lead), .. } = &mut self.state {
            lead.take(item.clock, &item.live_subset, &inputs, &callbacks, &maxima);
        }

        let mut pkt = serde_json::Map::new();
        pkt.insert("clock".to_string(), json!(item.clock));
        pkt.insert("live".to_string(), item.live_subset.clone());
        pkt.insert("callbacks".to_string(), json!(callbacks));
        pkt.insert("inputs".to_string(), json!(inputs));
        pkt.insert("maxima".to_string(), json!(maxima));
        if let Some(b) = break_ms {
            pkt.insert("break_ms".to_string(), json!(b));
        }
        let pkt_str = Value::Object(pkt).to_string();

        let (
            seq_used,
            d19_eligible,
            saw_297_300_flag,
            res,
            d19_reason_after,
            roster_accounts,
            volatility,
            preview,
            combat,
            lineup,
        ) = match &mut self.state {
            State::Active {
                session: Some(session),
                seq,
                roster_accounts,
                ended,
                d19_eligible,
                saw_297_300,
                ..
            } => {
                if *ended {
                    return sink_changed;
                }
                if stage == Some(0) {
                    if let Some(sec) = battle_sec {
                        if (297..300).contains(&sec) && !*saw_297_300 {
                            *saw_297_300 = true;
                            if let Ok(mut g) = global_telemetry().lock() {
                                g.window_297_300_battles += 1;
                            }
                        }
                    }
                    if *d19_eligible {
                        if let Ok(mut g) = global_telemetry().lock() {
                            g.d19_stage0_frames += 1;
                            let players_len = item
                                .live_subset
                                .get("players")
                                .and_then(Value::as_array)
                                .map_or(0, Vec::len);
                            if players_len == 24 {
                                g.d19_complete_24_panels += 1;
                            } else if players_len > 24 {
                                g.d19_observer_extra_panels += 1;
                            }
                            if item.live_subset.get("my_team").is_none_or(Value::is_null) {
                                g.d19_missing_team_panels += 1;
                            }
                        }
                    }
                }
                let s = *seq;
                *seq += 1;
                #[cfg(test)]
                perf_tap::record_push(s, &pkt_str, item.lineup.as_deref());
                let t0 = Instant::now();
                let out = session.push(s, pkt_str);
                let combat = out.as_ref().and_then(|(u, _)| {
                    let t = u.predictions.last()?.second;
                    (stage == Some(0) && battle_sec == Some(i64::from(t)) && u.sequence == s)
                        .then(|| session.combat(s, t)).flatten()
                });
                let elapsed_us = t0.elapsed().as_micros() as u64;
                if let Ok(mut g) = global_telemetry().lock() {
                    g.push_calls += 1;
                    g.lat_push.record(elapsed_us);
                }
                let lineup = if out.is_some() {
                    item.lineup.as_deref().map(|payload| session.lineup(s, payload))
                } else {
                    None
                };
                let reason = session.reason().map(str::to_string);
                let volatility = session.volatility().map(Volatile::from);
                let preview = if stage == Some(0) { None } else { session.preview().flatten().filter(|p| p.is_finite()) };
                (
                    s,
                    *d19_eligible,
                    *saw_297_300,
                    out,
                    reason,
                    roster_accounts.clone(),
                    volatility,
                    preview,
                    combat,
                    lineup,
                )
            }
            _ => return sink_changed,
        };
        let _ = saw_297_300_flag;

        let Some((update, maybe_dmg)) = res else {
            return self.drop_win("push_rejected");
        };

        let mut changed = false;
        if let Some(sec) = battle_sec.filter(|sec| stage == Some(0) && *sec >= 0 && self.is_random()) {
            changed = self.note_away(&item.identity, &item.away, sec);
        }
        let ended = update.ended;
        let predicted = !update.predictions.is_empty();
        let bound = strict_identity && !ended && update.sequence == seq_used;
        let receipt = update.predictions.last().map(|p| (p.second, p.arrival_ms));
        changed |= self.apply_update(update);
        let mut observation_changed = false;
        if let Some(value) = lineup {
            let value = value.filter(|l| self.display.active && self.is_random()
                && l.first.iter().chain(&l.latest).all(|frame|
                    frame.players.iter().map(|p| p.account as i64).eq(self.display.seats.iter().copied())));
            if value.as_ref() != self.display.lineup.as_deref() {
                self.display.lineup = value.map(Arc::new);
                observation_changed = true;
            }
        } else if self.display.lineup.as_ref().is_some_and(|s| !s.locked) {
            // A missing or rejected countdown packet cannot leave a provisional estimate on screen.
            self.display.lineup = None;
            observation_changed = true;
        }
        if predicted && self.display.active {
            let combat = combat.filter(|snap| self.is_random()
                && snap.players.iter().map(|p| p.account as i64).eq(self.display.seats.iter().copied()));
            if let Some(snap) = &combat {
                self.engagement.observe(self.display.viewer, snap);
            } else if stage == Some(0) && !ended && battle_sec.is_some() {
                self.engagement.gap();
            }
            if combat.as_ref() != self.display.combat.as_deref() {
                self.display.combat = combat.map(Arc::new);
                observation_changed = true;
            }
        }
        if ended {
            observation_changed |= self.close_engagements(radar_joint::combat::State::Ended);
        }
        if volatility.is_some() && volatility != self.display.volatility {
            self.display.volatility = volatility;
            changed = true;
        }
        if let State::Active { session: Some(session), .. } = &self.state {
            if bound && receipt.is_some() && receipt == self.display.curve.last().map(|r| (r.0, r.1)) {
                observation_changed |= self.important.observe(&mut self.display, session, &self.cfg.battle_meta_base, &item.live_subset, seq_used, item.clock);
            } else if bound && stage == Some(0) {
                observation_changed |= self.important.missing(&mut self.display, battle_sec);
            } else if ended || (strict_identity && !bound) {
                observation_changed |= self.important.stop(&mut self.display);
            }
        }
        if preview != self.display.preview {
            self.display.preview = preview;
            changed = true;
        }
        if matches!(self.state, State::Active { ended: true, .. }) {
            self.stop_sink("finished");
            changed = true;
        }

        if let Some(reason) = d19_reason_after {
            let prev_stop = self.display.d19_stop.as_deref() == Some(reason.as_str());
            if !prev_stop {
                if let Ok(mut g) = global_telemetry().lock() {
                    inc(&mut g.d19_stop_reasons, &reason);
                }
            }
            if !self.damage_cache.is_empty() || !self.display.damage_est.is_empty() || !prev_stop {
                self.damage_cache.clear();
                self.d19 = None;
                self.display.damage_est.clear();
                self.display.d19_stop = Some(reason);
                changed = true;
            }
        } else if d19_eligible {
            if let Some(snap) = maybe_dmg {
                if self.apply_damage(&roster_accounts, snap) {
                    changed = true;
                }
            }
        }

        if changed || observation_changed {
            self.bump_rev();
            if !changed {
                self.display.beside += 1;
            }
        }
        changed || observation_changed || sink_changed
    }

    /// A completed fight has no current score. Keep the last cumulative reading of this battle.
    fn close_engagements(&mut self, state: radar_joint::combat::State) -> bool {
        let Some(snap) = &mut self.display.combat else { return false };
        if snap.players.iter().all(|p| p.engagement.state == state) {
            return false;
        }
        let snap = Arc::make_mut(snap);
        for row in &mut snap.players {
            let e = &mut row.engagement;
            e.state = state;
            e.score = None;
            e.quality = if state == radar_joint::combat::State::Gap { "gap" } else { "ended" }.into();
            e.at = snap.second;
            e.round_id = None;
            e.start = None;
            e.last_contact = None;
        }
        true
    }

    fn is_random(&self) -> bool {
        self.cfg.battle_meta_base.get("match_group").and_then(Value::as_str) == Some("pvp")
    }

    /// Who has no connection from `sec` on. Before the start it says who still loads, after the end who has left.
    fn note_away(&mut self, identity: &JointIdentity, now: &[(i64, bool)], sec: i64) -> bool {
        if sec < self.away_sec {
            return false;
        }
        let Some(mine) = identity.1.iter().find(|s| s.3).map(|s| s.2) else { return false };
        self.away_sec = sec;
        let before = self.display.away.clone();
        let spells = &mut self.display.away;
        for a in spells.iter_mut().filter(|a| a.to.is_none()) {
            let still = now.iter().find(|n| n.0 == a.account);
            if still.is_none_or(|n| !n.1) {
                (a.to, a.back) = (Some(sec), still.is_none());
            }
        }
        // gone and back in one second: the curve has one value for it
        spells.retain(|a| a.to.is_none_or(|to| to > a.from));
        for &(_, account, team, _) in &identity.1 {
            if now.contains(&(account, true)) && spells.iter().all(|a| a.account != account || a.to.is_some()) {
                spells.push(Away { account, ally: team == mine, from: sec, to: None, back: false });
            }
        }
        *spells != before
    }

    fn apply_update(&mut self, u: Update) -> bool {
        let mut changed = false;
        if let Some(op) = u.opening {
            if self.display.opening != Some(op) {
                self.display.opening = Some(op);
                changed = true;
            }
            if let State::Active { saw_opening, .. } = &mut self.state {
                if !*saw_opening {
                    *saw_opening = true;
                    if let Ok(mut g) = global_telemetry().lock() {
                        g.opening_battles += 1;
                    }
                }
            }
        }
        if let Some(five) = u.five {
            if self.display.five != Some(five) {
                self.display.five = Some(five);
                changed = true;
            }
            if let State::Active { saw_five, .. } = &mut self.state {
                if !*saw_five {
                    *saw_five = true;
                    if let Ok(mut g) = global_telemetry().lock() {
                        g.five_battles += 1;
                    }
                }
            }
        }
        if u.has_credit && !self.display.has_credit {
            self.display.has_credit = true;
            changed = true;
            if let State::Active { saw_credit, .. } = &mut self.state {
                if !*saw_credit {
                    *saw_credit = true;
                    if let Ok(mut g) = global_telemetry().lock() {
                        g.credit_battles += 1;
                    }
                }
            }
        }
        // In the order returned: a later prediction of the same second replaces the earlier one (same-second
        // critical updates), a late one for an older second only fills that second. The map keeps the library's
        // own `display_p`, `away` comes on top.
        for Prediction {
            second,
            arrival_ms,
            p,
            display_p,
        } in u.predictions
        {
            if let Ok(mut g) = global_telemetry().lock() {
                g.predictions += 1;
                if self.curve_map.contains_key(&second) {
                    g.predictions_same_second += 1;
                }
                if display_p.to_bits() != p.to_bits() {
                    g.display_adjusted += 1;
                }
                if (display_p >= 0.5) != (p >= 0.5) {
                    g.display_direction_mismatch += 1;
                }
            }
            let replace = self
                .curve_map
                .get(&second)
                .is_none_or(|&(prev_ms, ..)| arrival_ms >= prev_ms);
            if replace && self.curve_map.insert(second, (arrival_ms, p, display_p)) != Some((arrival_ms, p, display_p)) {
                changed = true;
            }
        }
        let new_curve: Vec<(i32, u32, f64, f64)> = self
            .curve_map
            .iter()
            .map(|(&sec, &(ms, p, shown))| (sec, ms, p, away::moved(shown, away::shift(&self.display.away, sec.into()))))
            .collect();
        if let Some(&(_, _, latest_p, latest_shown)) = new_curve.last() {
            if self.display.curve != new_curve {
                self.display.curve = new_curve;
                changed = true;
            }
            if self.display.p != Some(latest_p) || self.display.display_p != Some(latest_shown) {
                self.display.p = Some(latest_p);
                self.display.display_p = Some(latest_shown);
                changed = true;
            }
        }
        if u.ended {
            if let State::Active { ended, .. } = &mut self.state {
                *ended = true;
            }
        }
        changed
    }

    fn apply_damage(&mut self, roster_accounts: &[i64], snap: DamageSnapshot) -> bool {
        if let State::Active { d19_had_step, .. } = &mut self.state {
            *d19_had_step = true;
        }
        self.d19 = radar_joint::live_damage::from_snapshot(&snap, roster_accounts).ok();
        let mut next = BTreeMap::new();
        let mut pos_count = 0u64;
        for (i, &acc) in roster_accounts.iter().enumerate().take(24) {
            if acc <= 0 {
                continue;
            }
            let pts = snap.points[i];
            if pts > 0 {
                next.insert(acc, pts);
                pos_count += 1;
            }
        }
        if let Ok(mut g) = global_telemetry().lock() {
            g.d19_snapshots += 1;
            g.d19_positive_seats += pos_count;
        }
        let next_vec: Vec<(i64, i32)> = next.iter().map(|(&a, &p)| (a, p)).collect();
        self.damage_cache = next;
        if self.display.damage_est != next_vec {
            self.display.damage_est = next_vec;
            return true;
        }
        false
    }

    /// Consumes the active session at normal battle end / EOF unless `ended` was already seen.
    pub fn finish(&mut self) -> bool {
        self.opening_ready();
        let prev = std::mem::replace(
            &mut self.state,
            State::Disabled { _reason: "finished" },
        );
        let State::Active {
            session,
            ended,
            d19_eligible,
            d19_had_step,
            saw_opening,
            saw_five,
            saw_credit,
            ..
        } = prev
        else {
            self.state = prev;
            return false;
        };
        // the battle is over: nothing is left to warn of, or to explain
        let provisional = self.display.lineup.as_ref().is_some_and(|l| !l.locked);
        if provisional {
            self.display.lineup = None;
        }
        let had_combat = self.close_engagements(radar_joint::combat::State::Ended) || provisional;
        let had_notice = self.important.stop(&mut self.display);
        let had_strip = self.display.story.take().is_some() || had_notice || had_combat || matches!(self.display.sink_status, "wait" | "on");
        self.stop_sink("finished");
        if had_strip {
            self.bump_rev();
        }
        let Some(session) = session else { return had_strip };
        if d19_eligible && !d19_had_step {
            if let Ok(mut g) = global_telemetry().lock() {
                g.d19_eligible_zero_step_battles += 1;
            }
        }
        if ended {
            return had_strip;
        }
        let t0 = Instant::now();
        let out = session.finish();
        let elapsed_us = t0.elapsed().as_micros() as u64;
        if let Ok(mut g) = global_telemetry().lock() {
            g.finish_calls += 1;
            g.lat_finish.record(elapsed_us);
        }
        let Some(u) = out else {
            // what was on screen was sound: the number does not jump to the other model as the battle ends
            Self::record_fallback("finish_rejected");
            return had_strip;
        };
        if u.opening.is_some() && !saw_opening {
            if let Ok(mut g) = global_telemetry().lock() {
                g.opening_battles += 1;
            }
        }
        if u.five.is_some() && !saw_five {
            if let Ok(mut g) = global_telemetry().lock() {
                g.five_battles += 1;
            }
        }
        if u.has_credit && !saw_credit {
            if let Ok(mut g) = global_telemetry().lock() {
                g.credit_battles += 1;
            }
        }
        let changed = self.apply_update(u);
        if changed {
            self.bump_rev();
        }
        changed || had_strip
    }

    pub fn abort(&mut self, reason: &'static str) -> bool {
        if matches!(self.state, State::Disabled { .. }) {
            return false;
        }
        self.disable(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_utc_parser_handles_timezones_and_rejects_invalid_dates() {
        // 2026-12-20 00:00:00 UTC == 1797724800
        assert_eq!(parse_local_battle_time_utc("20.12.2026 00:00:00", Some(0)), Some(1_797_724_800));
        // JST (UTC+9): 2026-12-20 09:00:00 JST == 1797724800
        assert_eq!(
            parse_local_battle_time_utc("20.12.2026 09:00:00", Some(9 * 3600)),
            Some(1_797_724_800)
        );
        // UTC+8: 2026-12-20 08:00:00 UTC+8 == 1797724800
        assert_eq!(
            parse_local_battle_time_utc("20261220_080000", Some(8 * 3600)),
            Some(1_797_724_800)
        );
        // 2026-12-20 08:59:59 JST == 1797724799 (cutoff - 1)
        assert_eq!(
            parse_local_battle_time_utc("20.12.2026 08:59:59", Some(9 * 3600)),
            Some(1_797_724_799)
        );
        // Invalid calendar dates
        assert_eq!(parse_local_battle_time_utc("30.02.2026 12:00:00", Some(0)), None);
        assert_eq!(parse_local_battle_time_utc("29.02.2026 12:00:00", Some(0)), None);
        assert_eq!(parse_local_battle_time_utc("29.02.2024 12:00:00", Some(0)), Some(1_709_208_000));
        assert_eq!(parse_local_battle_time_utc("31.04.2026 12:00:00", Some(0)), None);
        assert_eq!(parse_local_battle_time_utc("bad-date", Some(0)), None);
        assert_eq!(parse_local_battle_time_utc("", Some(0)), None);
        // Native Windows timezone conversion on valid date succeeds
        assert!(parse_local_battle_time_utc("20.12.2026 09:00:00", None).is_some());
    }

    fn make_24_roster_and_live(my_team: i64, with_observer: bool) -> (Vec<Value>, Value, Value) {
        let mut roster = Vec::new();
        let mut players = Vec::new();
        for i in 0..24 {
            let acc = 100 + i as i64;
            let vid = 1000 + i as i64;
            let team = i as i64 / 12;
            roster.push(json!({
                "vehicle_id": vid,
                "account_id": acc,
                "team_id": team,
                "is_self": i == 0,
                "ship_id": 9000 + i,
                "tier": 8,
                "kind": "Cruiser",
                "prebattle_id_start": null
            }));
            players.push(json!({
                "account": acc,
                "damage": 0,
                "credit": 0,
                "exact": i == 0,
                "sunk": null
            }));
        }
        if with_observer {
            players.push(json!({
                "account": 99999,
                "damage": 0,
                "credit": 0,
                "exact": false,
                "sunk": null
            }));
        }
        let rules = json!({
            "duration_limit": 1200,
            "win_score": 1000,
            "lose_score": 0,
            "zones": [[1, 0.0, 0.0, 500.0]]
        });
        let live = json!({
            "stage": 0,
            "sec": 0,
            "my_team": my_team,
            "score": [300, 300],
            "zones": [[null, null, 0]],
            "players": players,
            "p": 0.5,
            "named": [0.8, 0.2]
        });
        (roster, rules, live)
    }

    #[test]
    fn cutoff_boundary_rejects_before_1797724800_and_accepts_from_cutoff() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, _) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, _) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        for (ts, expect_ok) in [(1_797_724_778, false), (1_797_724_780, true), (1_797_724_800, true), (1_797_724_801, true)] {
            let s = Start {
                start_utc: ts,
                region: "ASIA".into(),
                modern: true,
                header: header.clone(),
            };
            let opened = Session::open(&s);
            assert_eq!(opened.is_some(), expect_ok, "ts={ts}");
            if let Some(sess) = opened {
                assert_eq!(sess.reason(), None);
            }
        }
    }

    #[test]
    fn personal_cache_and_openings_share_the_forecast_version() {
        assert!(!radar_joint::LIB_ID.is_empty());
        assert_eq!(radar_joint::LIB_ID, radar_joint::PORTABLE_LIB_ID);
        let version = radar_model_sys::stamp_lib_id();
        assert!(radar_core::plan_a::personal::stamp().ends_with(&format!("/{version}")));
        assert_eq!(radar_core::recorder::Opening::new("20261228_010203", 0.5).model, version);
    }

    #[test]
    fn note_away_ignores_non_monotonic_battle_sec() {
        let mut runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: None,
            battle_meta_base: json!({"match_group":"pvp"}),
            arena_vehicles: vec![],
        });
        let id: JointIdentity = (Some(1), vec![(1, 100, 0, true), (2, 101, 0, false), (3, 201, 1, false)]);
        assert!(runner.note_away(&id, &[(101, true)], 65));
        assert_eq!(runner.display.away, vec![Away { account: 101, ally: true, from: 65, to: None, back: false }]);
        // A rewound sec must neither erase the active spell nor change anything.
        assert!(!runner.note_away(&id, &[], 64));
        assert_eq!(runner.display.away, vec![Away { account: 101, ally: true, from: 65, to: None, back: false }]);
        // Close the spell at 70, then rewind to 66 with the player away: must not open a duplicate overlapping spell.
        assert!(runner.note_away(&id, &[], 70));
        assert_eq!(runner.display.away, vec![Away { account: 101, ally: true, from: 65, to: Some(70), back: true }]);
        assert!(!runner.note_away(&id, &[(101, true)], 66));
        assert_eq!(runner.display.away, vec![Away { account: 101, ally: true, from: 65, to: Some(70), back: true }]);
        // Same-second update at 70 still applies.
        assert!(runner.note_away(&id, &[(201, true)], 70));
        assert_eq!(runner.display.away.len(), 2);
        assert_eq!(runner.display.away[1], Away { account: 201, ally: false, from: 70, to: None, back: false });
    }

    #[test]
    fn capture_inputs_until_preserves_order_stats_only_and_seat_floats() {
        let arena = radar_core::arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1,"name":"me","relation":0,"shipId":3248404240}],"matchGroup":"pvp","playersPerTeam":12}"#,
        )
        .unwrap();
        let cat = Catalog::load_for(None, false);
        let exp = radar_core::expected::ExpectedMap::new();
        let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        let plan0 = json!({"players":[{"score":999.0,"ship_stats":[42,0.999,null,0.5],"status":0}]}).to_string();
        let plan1 = json!({"players":[{"score":999.000000000001,"ship_stats":[42,0.999,null,0.5],"status":0}]}).to_string();
        cap.snapshot(&plan0, vec![json!({"battles":50})], Some(0.55), None, 0, "full");
        cap.snapshot(&plan0, vec![json!({"recent":1})], None, Some(1), 0, "stats_only");
        cap.snapshot(&plan1, vec![json!({"recent":1})], Some(0.56), Some(2), 1, "full");

        let mut cursor = 0;
        let b0 = cap.inputs_until(&mut cursor, 0);
        assert_eq!(b0.len(), 2);
        assert_eq!(b0[0]["input_revision"], 0);
        assert_eq!(b0[0]["before_frame"], 0);
        assert_eq!(b0[1]["input_revision"], 1);
        assert!(b0[1]["prediction_sec"].is_null());

        let b1 = cap.inputs_until(&mut cursor, 1);
        assert_eq!(b1.len(), 1);
        assert_eq!(b1[0]["input_revision"], 2);
        assert!(b1[0]["seats"].as_array().unwrap().is_empty());
        assert!(!b1[0]["seat_floats"].as_array().unwrap().is_empty());
        assert!(cap.inputs_until(&mut cursor, 1).is_empty());
    }

    #[test]
    fn session_lifecycle_duplicate_second_observer_and_boundary_fallback() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, mut live0) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, _) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        let start = Start {
            start_utc: 1_798_000_000,
            region: "ASIA".into(),
            modern: true,
            header,
        };
        let mut s = Session::open(&start).unwrap();
        assert_eq!(s.reason(), None);

        // Stage 0 sec 0 -> D19 snapshot
        let (u2, d2) = s.push(1, json!({"clock":40.0,"live":live0,"callbacks":[],"inputs":[],"maxima":[]}).to_string()).unwrap();
        assert!(!u2.ended);
        assert_eq!(d2.unwrap().second, 0);

        // Duplicate same-second panel (sec 0 again) -> no duplicate D19 step
        let (_, d3) = s.push(2, json!({"clock":40.5,"live":live0,"callbacks":[],"inputs":[],"maxima":[]}).to_string()).unwrap();
        assert!(d3.is_none());

        // Team-1 asymmetric named + 25th observer panel -> D19 skips without setting stop reason
        let (_, _, live_obs) = make_24_roster_and_live(1, true);
        live0["players"] = live_obs["players"].clone();
        live0["sec"] = json!(1);
        let (_, d4) = s.push(3, json!({"clock":41.0,"live":live0,"callbacks":[],"inputs":[],"maxima":[]}).to_string()).unwrap();
        assert!(d4.is_none());
        assert_eq!(s.reason(), None);

        // Boundary (break_ms) stops D19 immediately while J04 continues
        let (u5, d5) = s.push(4, json!({"clock":42.0,"live":live0,"callbacks":[],"inputs":[],"maxima":[],"break_ms":41500}).to_string()).unwrap();
        assert!(d5.is_none());
        assert_eq!(s.reason(), Some("boundary"));
        assert!(!u5.ended);

        let end = s.finish().unwrap();
        assert!(end.ended);
    }

    #[test]
    fn rollback_boundary_from_follower_stops_d19_and_keeps_j04_active() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, mut live) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, _) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        let start = Start {
            start_utc: 1_798_000_000,
            region: "ASIA".into(),
            modern: true,
            header,
        };
        let mut s = Session::open(&start).unwrap();

        // Build a minimal decoder with research trace and advance to 120.0s (via <=5s steps so no reason-1 boundary).
        let defs: radar_core::live::defs::Defs = serde_json::from_str(
            r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
        )
        .unwrap();
        let mut dec = Decoder::new(defs);
        dec.enable_research();
        for t in (0..=120).step_by(4) {
            dec.clock = t as f64;
            let _ = dec.packet(0x7, &[]);
        }

        // Step 1: produce a valid D19 snapshot at sec 0.
        let mut cursor = JointCursor::default();
        let wm0 = dec.joint_watermark().unwrap();
        let (cb0, mx0, brk0) = dec.joint_drain_packet(&mut cursor, 40.0, Some(0), Some(&wm0));
        assert!(brk0.is_none());
        let (_, d0) = s.push(1, json!({"clock":40.0,"live":live,"callbacks":cb0,"inputs":[],"maxima":mx0,"break_ms":brk0}).to_string()).unwrap();
        assert_eq!(d0.unwrap().second, 0);

        // Step 2: real clock rollback 120.0 -> 1.0 with clamped Follower.clock = 120.0 and an eligible damage event.
        dec.clock = 1.0;
        let _ = dec.packet(0x7, &[]);
        let wm_rb = dec.joint_watermark().unwrap();
        let (cb1, mx1, brk1) = dec.joint_drain_packet(&mut cursor, 120.0, Some(1), Some(&wm_rb));
        assert_eq!(brk1, Some(120_000));

        live["sec"] = json!(1);
        let (u1, d1) = s.push(2, json!({"clock":120.0,"live":live,"callbacks":cb1,"inputs":[],"maxima":mx1,"break_ms":brk1}).to_string()).unwrap();
        assert!(d1.is_none());
        assert_eq!(s.reason(), Some("boundary"));
        assert!(!u1.ended);

        // Step 3: subsequent frames produce no D19 snapshots while J04 keeps running.
        live["sec"] = json!(2);
        let (u2, d2) = s.push(3, json!({"clock":121.0,"live":live,"callbacks":[],"inputs":[],"maxima":[]}).to_string()).unwrap();
        assert!(d2.is_none());
        assert_eq!(s.reason(), Some("boundary"));
        assert!(!u2.ended);

        let end = s.finish().unwrap();
        assert!(end.ended);
    }

    fn test_player(id: i64, name: &str, account: i64) -> radar_core::live::decoder::Player {
        radar_core::live::decoder::Player {
            id,
            ship: Some(3761190608),
            avatar: Some(id),
            team: Some(0),
            account: Some(account),
            name: Some(name.to_string()),
            list: 0,
            vehicle: Some(1000 + id),
            max_hp: Some(40_000),
            ..Default::default()
        }
    }

    fn test_vehicle(id: i64, name: &str, relation: i64) -> radar_core::arena::Vehicle {
        radar_core::arena::Vehicle {
            id,
            name: name.to_string(),
            ship_id: "3761190608".to_string(),
            relation,
        }
    }

    #[test]
    fn hydrate_inputs_accounts_fills_missing_and_disables_unresolvable() {
        let players = vec![test_player(1, "PlayerA", 123456)];
        let arena = vec![test_vehicle(1, "PlayerA", 0)];
        let inputs = vec![(
            json!({
                "input_revision": 0,
                "before_frame": 0,
                "seats": [[0, {"account_id": null, "status": 4, "score": null}]],
                "stats": [[0, {"account_id": null, "status": "unavailable"}]]
            }),
            vec!["PlayerA".to_string()],
        )];
        let hydrated = JointRunner::hydrate_inputs_accounts(inputs, &players, &arena).unwrap();
        assert_eq!(hydrated[0]["seats"][0][1]["account_id"], "123456");
        assert_eq!(hydrated[0]["stats"][0][1]["account_id"], "123456");
        assert_eq!(hydrated[0]["seats"][0][1]["status"], 4);

        let bad_inputs = vec![(
            json!({
                "input_revision": 0,
                "before_frame": 0,
                "seats": [[0, {"account_id": null, "status": 4}]],
                "stats": [[0, {"account_id": null, "status": "unavailable"}]]
            }),
            vec!["UnknownBot".to_string()],
        )];
        assert!(JointRunner::hydrate_inputs_accounts(
            bad_inputs,
            &players,
            &[test_vehicle(2, "UnknownBot", 1)],
        )
        .is_none());
    }

    #[test]
    fn hydrate_inputs_accounts_resolves_streamer_mode_aliases_by_roster_id() {
        // Real replay names ("Alice", "Bob", and a third player literally named "Player_001") vs anonymized arena.
        let players = vec![
            test_player(10, "Alice", 2001),
            test_player(20, "Bob", 2002),
            test_player(30, "Player_001", 9999),
        ];
        // Arena order: [A (Player_000, id 10), B (Player_001, id 20), C (Real_30, id 30)]
        let arena = vec![
            test_vehicle(10, "Player_000", 0),
            test_vehicle(20, "Player_001", 1),
            test_vehicle(30, "Real_30", 2),
        ];
        // Model seats are reordered [B, A], while stats follow arena order [A, B].
        let inputs = vec![
            (
                json!({
                    "input_revision": 0,
                    "before_frame": 0,
                    "seats": [[0, {"account_id": null}], [1, {"account_id": null}]],
                    "stats": [[0, {"account_id": null}], [1, {"account_id": null}]]
                }),
                vec!["Player_001".to_string(), "Player_000".to_string()],
            ),
            // Stats-only revision with empty seats.
            (
                json!({
                    "input_revision": 1,
                    "before_frame": 1,
                    "seats": [],
                    "stats": [[1, {"account_id": null}]]
                }),
                vec![],
            ),
        ];
        let hydrated = JointRunner::hydrate_inputs_accounts(inputs, &players, &arena).unwrap();
        assert_eq!(hydrated[0]["seats"][0][1]["account_id"], "2002");
        assert_eq!(hydrated[0]["seats"][1][1]["account_id"], "2001");
        assert_eq!(hydrated[0]["stats"][0][1]["account_id"], "2001");
        assert_eq!(hydrated[0]["stats"][1][1]["account_id"], "2002");
        assert_eq!(hydrated[1]["stats"][0][1]["account_id"], "2002");

        // Unresolved alias must NEVER fall back to real player named "Player_001".
        let unresolved_arena = vec![test_vehicle(999, "Player_001", 1)];
        let unresolved_inputs = vec![(
            json!({"seats": [[0, {"account_id": null}]], "stats": [[0, {"account_id": null}]]}),
            vec!["Player_001".to_string()],
        )];
        assert!(JointRunner::hydrate_inputs_accounts(unresolved_inputs, &players, &unresolved_arena).is_none());

        // Conflicting existing account_id on an alias fails closed.
        let conflict_inputs = vec![(
            json!({"seats": [[0, {"account_id": "9999"}]], "stats": []}),
            vec!["Player_001".to_string()],
        )];
        assert!(JointRunner::hydrate_inputs_accounts(conflict_inputs, &players, &arena).is_none());

        // Observer/bot/non-positive account cannot supply alias identity.
        let mut obs = test_player(20, "Bob", 2002);
        obs.list = 2;
        assert!(JointRunner::hydrate_inputs_accounts(
            vec![(json!({"seats": [[0, {"account_id": null}]], "stats": []}), vec!["Player_001".to_string()])],
            &[obs],
            &arena,
        )
        .is_none());
    }

    #[test]
    fn lesta_region_disables_cleanly_without_panic() {
        let runner = JointRunner::new(JointConfig {
            region: Region::Ru,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp","source_kind":"live","service":"lesta"}),
            arena_vehicles: vec![],
        });
        assert!(runner.is_disabled());
        assert_eq!(runner.display().d19_stop.as_deref(), None);
        assert!(!runner.display().active);
    }

    #[test]
    fn clan_battle_disables_cleanly_without_panic() {
        let runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"clan","source_kind":"live","service":"wg"}),
            arena_vehicles: vec![],
        });
        assert!(runner.is_disabled());
        assert!(!runner.display().active);
    }

    #[test]
    fn viewpoint_change_aborts_and_clears_joint_display() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, live0) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, roster_accounts) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        let start = Start {
            start_utc: 1_798_000_000,
            region: "ASIA".into(),
            modern: true,
            header,
        };
        let init_id = (Some(10), vec![(1000, 100, 0, true)]);
        let mut runner = JointRunner {
            lanes: Lanes::Both,
            engagement: Default::default(),
            cfg: JointConfig {
                region: Region::Asia,
                start_utc: Some(1_798_000_000),
                battle_meta_base: meta,
                arena_vehicles: vec![],
            },
            state: State::Active {
                session: Session::open(&start),
                lead: None,
                sink: None,
                seq: 1,
                roster_accounts,
                initial_identity: init_id,
                ended: false,
                d19_eligible: true,
                d19_had_step: false,
                saw_opening: false,
                saw_297_300: false,
                saw_five: false,
                saw_credit: false,
            },
            frame_idx: 0,
            lineup_pending: false,
            obs_cursor: JointCursor::default(),
            input_cursor: 0,
            curve_map: BTreeMap::from([(5, (0, 0.6, 0.58))]),
            damage_cache: BTreeMap::new(),
            d19: None,
            important: crate::important::Observer::negotiated(),
            last_packet: Instant::now(),
            last_issue: Instant::now(),
            away_sec: -1,
            display: JointDisplay {
                active: true,
                p: Some(0.6),
                display_p: Some(0.58),
                curve: vec![(5, 0, 0.6, 0.58)],
                opening: Some(0.55),
                damage_est: vec![(101, 20000)],
                lib_id: radar_joint::LIB_ID.to_string(),
                ..Default::default()
            },
        };
        let defs: radar_core::live::defs::Defs = serde_json::from_str(
            r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
        )
        .unwrap();
        let d = Decoder::new(defs);
        let changed = runner.push_frozen(
            FrozenFrame {
                lineup: None,
                _frame_idx: 1,
                clock: 41.0,
                live_subset: live0,
                watermark: None,
                inputs: vec![],
                identity: (Some(20), vec![(1000, 100, 0, false)]),
                header_roster: None,
                header_rules: None,
                away: vec![],
            },
            &d,
            true,
        );
        assert!(changed);
        assert!(runner.is_disabled());
        assert!(!runner.display().active);
        assert_eq!(runner.display().p, None);
        assert_eq!(runner.display().display_p, None);
        assert!(runner.display().curve.is_empty());
        assert!(runner.display().damage_est.is_empty());
        assert_eq!(runner.display().d19_stop.as_deref(), Some("viewpoint_changed"));
    }

    fn bare_decoder() -> Decoder {
        Decoder::new(
            serde_json::from_str(r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#).unwrap(),
        )
    }

    /// A battle with both lanes running; None without the three-model library. Its viewer sails for the raw team `home`.
    fn both_lanes(home: usize) -> Option<JointRunner> {
        radar_joint::warm_up().then_some(())?;
        let research = crate::sink::tests::research(home);
        let (header, roster_accounts) = JointRunner::build_header(
            &json!({"match_group":"pvp","source_kind":"live","service":"wg"}),
            research["roster"].as_array().unwrap(),
            &json!({"duration_limit": 1200, "win_score": 1000, "lose_score": 0, "zones": [[1, 0.0, 0.0, 500.0]]}),
            &Catalog::load_for(None, false),
        )
        .unwrap();
        let sent: Value = serde_json::from_str(&header).unwrap();
        let mut runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp"}),
            arena_vehicles: vec![],
        });
        runner.state = State::Active {
            session: Session::open(&Start { start_utc: 1_798_000_000, region: "ASIA".into(), modern: true, header }),
            lead: None,
            sink: Some(Sink::new("ASIA", &sent["research"]).unwrap()),
            seq: 1,
            roster_accounts,
            initial_identity: (None, vec![]),
            ended: false,
            d19_eligible: true,
            d19_had_step: false,
            saw_opening: false,
            saw_297_300: false,
            saw_five: false,
            saw_credit: false,
        };
        runner.display.active = true;
        runner.display.seats = ["allies", "enemies"].iter().flat_map(|side| sent["battle"][side]["players"].as_array().into_iter().flatten()).filter_map(|p| p["account_id"].as_i64()).collect();
        runner.display.sink_status = "wait";
        // as if the numbers before came five seconds ago
        runner.last_issue = Instant::now() - CATCHING_UP;
        Some(runner)
    }

    fn alert_runner() -> JointRunner {
        let mut r = both_lanes(0).unwrap();
        r.cfg.battle_meta_base = json!({"match_group":"pvp","source_kind":"live","service":"wg","game_version_xml":"15, 11, 0, 13699633"});
        r.display.viewer = Some(r.display.seats[0]);
        r.display.battle = Some("fixture".into());
        r
    }

    #[test]
    fn important_native_heavy_from_live_history() {
        if !radar_joint::HEAVY_V1 { return; }
        let low: Vec<i64> = (100..124).collect();
        for risky in [true, false] {
            let mut r = alert_runner();
            r.display.viewer = Some(123);
            for sec in 210..=300 {
                let injured = if risky && sec >= 299 { &low[..] } else { &[] };
                feed(&mut r, crate::sink::tests::live(0, sec, injured));
            }
            let State::Active { session: Some(s), .. } = &r.state else { panic!("session"); };
            let (sec, ms, ..) = *r.display.curve.last().unwrap();
            assert_eq!(sec, 300);
            let seats = &r.display.seats;
            let seq = 91;
            let flag = s.heavy(seq, ms, 123, seats);
            assert_eq!(flag, Some(risky), "seq {seq}, ms {ms}");
            assert_eq!(s.heavy(seq-1, ms, 123, seats), None);
            assert_eq!(s.heavy(seq, ms-1, 123, seats), None);
            assert_eq!(s.heavy(seq, ms, 112, seats), None);
            let mut reordered = seats.clone();
            reordered.swap(0,1);
            assert_eq!(s.heavy(seq, ms, 123, &reordered), None);
            assert!(r.display.important.is_none_or(|f| f.heavy.is_none()));
            feed(&mut r, crate::sink::tests::live(0, 301, &[]));
            assert_eq!(r.display.important.is_some_and(|f| f.urgent && f.heavy == Some(301)), risky);
            let State::Active { session: Some(s), .. } = &r.state else { panic!() };
            assert_eq!(s.heavy(seq, ms, 123, &r.display.seats), None);
        }
    }

    #[test]
    fn important_native_revision_wins_and_missing_input_withdraws() {
        if !radar_joint::HEAVY_V1 { return; }
        let low: Vec<i64> = (100..124).collect();
        for missing in [true, false] {
            let mut r = alert_runner();
            r.display.viewer = Some(123);
            for sec in 210..=299 {
                feed(&mut r, crate::sink::tests::live(0, sec, &[]));
            }
            feed(&mut r, crate::sink::tests::live(0, 300, &[]));
            let mut revised = crate::sink::tests::live(0, 300, &low);
            feed(&mut r, revised.clone());
            if missing {
                revised["ship_weights"].as_array_mut().unwrap().pop();
                feed(&mut r, revised);
            }
            feed(&mut r, crate::sink::tests::live(0, 302, &[]));
            assert_eq!(r.display.important.and_then(|f| f.heavy), (!missing).then_some(302));
        }
    }

    #[test]
    fn important_receipts_through_joint_do_not_change_predictions_or_sink() {
        if !radar_joint::warm_up() { return; }
        for provider in 0..3 {
            let mut r = alert_runner();
            let mut control = alert_runner();
            if provider > 0 { r.important.fixture(provider == 2); }
            for sec in 295..=307 {
                let live = crate::sink::tests::live(0, sec, &[]);
                feed(&mut r, live.clone());
                feed(&mut control, live);
                assert_eq!(r.display.curve, control.display.curve);
                assert_eq!(r.display.sink_rows, control.display.sink_rows);
                assert_eq!(r.display.important.is_some_and(|f|f.urgent), provider == 1 && (301..306).contains(&sec), "{provider}/{sec} {:?}",r.display.curve.last());
            }
            r.finish();
            assert!(r.display.important.is_none());
        }
    }

    #[test]
    fn important_stall_replay_or_version_mismatch_cannot_report() {
        if !radar_joint::warm_up() { return; }
        for fault in 0..11 {
            let mut r = alert_runner();
            r.important.fixture(false);
            if fault == 1 { r.cfg.battle_meta_base["game_version_xml"] = json!("old"); }
            if fault == 2 { r.cfg.battle_meta_base["source_kind"] = json!("replay"); }
            feed(&mut r, crate::sink::tests::live(0, 300, &[]));
            match fault {
                0 => { r.idle_for(Duration::from_millis(2001)); }
                3 => { feed(&mut r, crate::sink::tests::live(0, 299, &[])); }
                4 => { r.abort("viewpoint_changed"); }
                5 => r.on_time(),
                7 => r.display.viewer = Some(r.display.seats[1]),
                8 => r.display.battle = Some("another".into()),
                9 => r.display.seats.swap(1, 2),
                10 => r.cfg.battle_meta_base["game_version_xml"] = json!("15, 11, 0, 13699747"),
                6 => {
                    let mut live = crate::sink::tests::live(0, 300, &[]);
                    live["players"][0].as_object_mut().unwrap().remove("sunk");
                    feed(&mut r, live);
                }
                _ => {}
            }
            feed(&mut r, crate::sink::tests::live(0,301,&[]));
            assert!(r.display.important.is_none(), "{fault}");
        }
    }

    #[test]
    fn important_race_real_push_and_idle() {
        if !radar_joint::warm_up() { return; }
        let mut r = alert_runner();
        for sec in 600..604 {
            let mut live = crate::sink::tests::live(0, sec, &[]);
            let d = (sec - 600) as f64 / 100.;
            live["zones"] = json!([[0,1,0.84+d],[1,0,0.90+d]]);
            feed(&mut r, live);
        }
        assert_eq!(r.display.important.and_then(|x| x.home), Some([7, 13]), "{:?}", r.display.curve);
        assert!(r.idle_for(Duration::from_millis(2001)));
        assert!(r.display.important.is_none());
    }

    fn feed(runner: &mut JointRunner, live: Value) -> bool {
        let clock = 40.0 + live["sec"].as_f64().unwrap_or(0.0);
        runner.push_frozen(FrozenFrame { lineup: None, _frame_idx: 0, clock, live_subset: live, watermark: None, inputs: vec![], identity: (None, vec![]), header_roster: None, header_rules: None, away: vec![] }, &bare_decoder(), true)
    }

    #[test]
    fn opening_lineup_waits_for_the_clock_even_if_the_last_reading_is_missing() {
        let Some(mut runner) = both_lanes(0) else { return };
        let live = json!({"stage":0,"sec":null,"my_team":0,"p":0.86});
        let decoder = bare_decoder();
        let catalog = Catalog::load_for(None, false);
        assert!(runner.display.lineup.is_none());
        assert!(runner.freeze_lineup(&decoder, &catalog, &live, 2., 3, &[]).is_none());
        runner.lineup_pending = true;
        for idx in 3..=4 {
            let packet = runner.freeze_lineup(&decoder, &catalog, &live, 2., idx, &[]).unwrap();
            let msg: Value = serde_json::from_slice(&packet).unwrap();
            assert_eq!(msg, json!({"idx":idx, "start_ms":null, "live":{"stage":0}}));
            assert!(runner.lineup_pending);
        }
    }

    #[test]
    fn opening_lineup_is_delivered_separately_and_only_a_confirmed_view_survives() {
        if !radar_joint::warm_up() { return }
        let mut runner = both_lanes(0).unwrap();
        let (mut roster, rules, start_frame) = make_24_roster_and_live(0, false);
        let mut seats = Vec::new();
        let mut stats = Vec::new();
        for (i, row) in roster.iter_mut().enumerate() {
            row["ship_id"] = json!(3_256_792_848_u64);
            row["tier"] = json!(10);
            row["is_bot"] = json!(false);
            seats.push(json!([i,{"account_id":100+i,"ship_id":"3256792848","ally":i<12,"is_self":i==0,"status":1}]));
            stats.push(json!([23-i,{"account_id":100+i,"ship_id":"3256792848","status":"hidden"}]));
        }
        let meta=json!({"match_group":"pvp","source_kind":"live","service":"wg","region":"asia",
            "game_version_xml":"15,11,0,13699633","map_name":"spaces/14_Atlantic"});
        let (header,accounts) = JointRunner::build_header(&meta,&roster,&rules,&Catalog::load_for(None,false)).unwrap();
        let State::Active { session, roster_accounts, sink, .. } = &mut runner.state else {unreachable!()};
        *session = Session::open(&Start { start_utc:1_800_000_000, region:"ASIA".into(), modern:true, header });
        *roster_accounts=accounts;
        *sink=None;
        runner.display.seats=(100..124).collect();
        runner.display.viewer=Some(100);
        runner.display.battle=Some("20261227_000000".into());
        let live=json!({"stage":1,"p":0.5,"my_team":0});
        let revisions=json!([{"input_revision":0,"applied_utc_ms":1_800_000_000_000_i64,"before_frame":0,"seats":seats,"stats":stats}]);
        let frozen = |idx:usize, live: Value, payload: Value| FrozenFrame {
            _frame_idx:idx, lineup:Some(serde_json::to_vec(&payload).unwrap()),clock:idx as f64 + 1.0,
            live_subset:live,watermark:None,inputs:vec![],identity:(None,vec![]),
            header_roster:None,header_rules:None,away:vec![]
        };
        let data=json!({"idx":0,"clock":1.,"live":live,"inputs":revisions,"setup":{"roster":roster}});
        let decoder=bare_decoder();
        assert!(runner.push_frozen(frozen(0,live,data),&decoder,true));
        let sent=serde_json::to_value(&runner.display).unwrap();
        assert_eq!(sent["lineup"]["first"]["players"].as_array().unwrap().len(),24);
        assert!(!sent.to_string().contains("setup_changes") && !sent.to_string().contains("applied_utc_ms"));
        assert!(runner.display.lineup.as_ref().unwrap().valid());
        assert!(runner.push_frozen(frozen(1,start_frame,json!({"idx":1,"start_ms":2000,"live":{"stage":0}})),&decoder,true));
        let locked=runner.display.lineup.clone().unwrap();
        assert!(locked.locked && locked.current().is_some());
        runner.finish();
        assert_eq!(runner.display.lineup.as_ref(),Some(&locked));
        runner.clear_win("viewpoint_changed");
        assert!(runner.display.lineup.is_none());
    }

    #[test]
    fn combat_is_in_poll_without_story_and_finishes_independently() {
        for side in [0, 1] {
            let Some(mut runner) = both_lanes(side) else { return };
            runner.display.battle = Some("20261227_110000".into());
            runner.display.viewer = Some(123);
            for sec in 0..=15 {
                feed(&mut runner, crate::sink::tests::live(side, sec, &[]));
            }
            let poll = serde_json::to_value(&runner.display).unwrap();
            assert!(poll["story"].is_null());
            assert_eq!(poll["battle"], "20261227_110000");
            assert_eq!(poll["viewer"], 123);
            assert_eq!(poll["combat"]["second"], 15);
            let snap = runner.display.combat.clone().unwrap();
            assert!(snap.valid());
            assert!(snap.players.iter().map(|p| p.account as i64).eq(runner.display.seats.iter().copied()));
            let key = runner.display.rev - runner.display.beside;
            assert!(!runner.idle_for(Duration::from_secs(5)));
            assert!(runner.idle_for(Duration::from_secs(6)));
            assert!(!runner.idle_for(Duration::from_secs(7)));
            assert_eq!(runner.display.rev - runner.display.beside, key);
            assert!(runner.display.combat.as_ref().unwrap().players.iter().all(|p|
                p.engagement.state == radar_joint::combat::State::Gap && p.engagement.score.is_none()));
            runner.finish();
            let after = runner.display.combat.as_ref().unwrap();
            assert!(after.valid());
            for (a, b) in after.players.iter().zip(&snap.players) {
                assert_eq!(a.cumulative, b.cumulative);
                assert_eq!(a.engagement.state, radar_joint::combat::State::Ended);
                assert!(a.engagement.score.is_none());
            }
            runner.clear_win("push_rejected");
            assert!(runner.display.combat.is_none());
        }
    }

    fn to_the_first_warning(home: usize) -> Option<JointRunner> {
        let mut runner = both_lanes(home)?;
        for sec in 0..=90 {
            feed(&mut runner, crate::sink::tests::live(home, sec, &[123, 114, 102]));
        }
        assert!(runner.display.on_show() && runner.display.sink_status == "on" && !runner.display.sink_rows.is_empty(), "{:?}", runner.display.sink_rows);
        Some(runner)
    }


    #[test]
    fn feedback_postmatch_model_to_history_and_recompute() {
        if radar_model_sys::is_stub() { return; }
        use std::fmt::Write;
        let mut runner = both_lanes(0).unwrap();
        let id = "20261227_110000";
        runner.display.battle = Some(id.into());
        runner.display.viewer = Some(123);
        let team = |start: u64| (start..start+12).rev().map(|i| json!({
            "account_id": (100+i).to_string(), "ship": {"id": (9000+i).to_string()}, "is_self": i == 23
        })).collect::<Vec<_>>();
        let battle = json!({"date_time":"27.12.2026 11:00:00","mode":"pvp",
            "allies":{"players":team(12)},"enemies":{"players":team(0)}});
        let mut log = format!("{}\n",json!({"battle":battle}));
        for sec in 0..=65 {
            let mut live = crate::sink::tests::live(0, sec, &[]);
            if sec >= 8 { live["ship_weights"][23]["hp"] = json!(0.72); }
            if sec >= 58 { live["ship_weights"][23]["hp"] = json!(0.48); }
            writeln!(log,"{}",json!({"live":live})).unwrap();
            feed(&mut runner,live);
        }
        let snap = runner.display.combat.clone().unwrap();
        let me = snap.players.iter().find(|p|p.account == 123).unwrap();
        assert!(me.cumulative.score.is_some() && me.engagement.round_id == Some(2));
        runner.finish();
        let dir = std::env::temp_dir().join(format!("radar-bridge-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        runner.save_engagement(&dir);
        writeln!(log,"{}",json!({"live":{"settled":true}})).unwrap();
        std::fs::write(dir.join(format!("{id}.jsonl")),log).unwrap();
        let read = || radar_core::history::review(&dir,id,&[],&dir.join("no-results"),&[],None).unwrap().engagement.unwrap();
        let s = read();
        assert_eq!(s,read());
        assert_eq!(s.observed,2);
        assert_eq!(s.cumulative.unwrap().score,me.cumulative.score.unwrap());
        assert_eq!(s.spans.len(),2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feedback_dual_real_provider_tracks_both_windows_and_retires_on_stall() {
        if radar_model_sys::is_stub() { return; }
        let Some(mut runner) = both_lanes(0) else {panic!("missing base library")};
        let mut header = crate::sink::tests::research(0);
        for p in header["roster"].as_array_mut().unwrap() {
            p["ship_id"] = json!(3246831056u64);
            p["kind"] = json!("Destroyer");
        }
        let mut d = bare_decoder();
        d.synthetic_sink_view();
        let mut sink = Sink::new("ASIA",&header).unwrap();
        assert!(sink.dual.is_some(), "standard private library must support both windows");
        let mut wrong = header.clone();
        wrong["battle_meta"]["game_version_xml"]=json!("15,11,0,1");
        assert!(Sink::new("ASIA",&wrong).unwrap().dual.is_none());
        let State::Active {sink: current,..}=&mut runner.state else{panic!()};
        std::mem::swap(current.as_mut().unwrap(), &mut sink);
        // The stage can flip one packet before the timer appears.
        let wait = json!({"stage":0, "sec":null, "my_team":0});
        runner.advance_sink(39.,&wait,&[],&[],&d,None,&[]);
        assert!(matches!(&runner.state,State::Active{sink:Some(s),..} if s.dual.is_some()));
        let maxima: Vec<_>=(1000..1024).map(|v|json!([v,20000,1,0])).collect();
        for sec in 0..=95 {
            let live=crate::sink::tests::live(0,sec,&[123,114,102]);
            let wm=d.joint_watermark();
            runner.on_time();
            runner.advance_sink(40.+sec as f64,&live,&[],&[],&d,wm.as_ref(),if sec==0 {&maxima} else {&[]});
            assert!(matches!(&runner.state,State::Active{sink:Some(s),..} if s.dual.is_some()),"disabled at {sec}");
            if sec>=90 {
                let rows=runner.display.sink_dual.as_ref().expect("new engine returned a grid");
                assert_eq!(rows.sec,if sec<95 {90}else{95});
                assert!(!rows.rows.is_empty());
                assert!(rows.rows.iter().all(|p|p.sec==rows.sec && p.alert==1));
                assert!(rows.mini.as_ref().is_none_or(|p|p.probability>=0.65 && p.alert==0));
            }
        }
        assert!(runner.idle_for(SILENT));
        assert!(runner.display.sink_dual.is_none() && runner.display.sink_rows.is_empty());
        let live=crate::sink::tests::live(0,100,&[123,114,102]);
        runner.advance_sink(140.,&live,&[],&[],&d,d.joint_watermark().as_ref(),&[]);
        assert!(runner.display.sink_dual.is_none());
        assert!(!runner.display.sink_rows.is_empty());
    }

    #[test]
    fn audit_j1222_2_both_lanes_read_one_battle_whatever_the_viewers_raw_team() {
        for home in [0, 1] {
            let Some(runner) = to_the_first_warning(home) else { return };
            let d = &runner.display;
            assert_eq!((d.sink_sec, d.curve.first().unwrap().0, d.curve.last().unwrap().0), (90, 0, 90));
            assert_eq!(d.display_p, d.curve.last().map(|c| c.3), "the number is the curve's end");
            assert!(d.sink_rows.iter().all(|r| r.alert == 1 && r.sec == 90));
        }
    }

    

    /// A replay of 2026-12-13 that ran its full 20 minutes lost the joint model's number and curve in the last second.
    #[test]
    fn a_battle_played_to_the_last_second_keeps_its_number() {
        let Some(mut runner) = both_lanes(1) else { return };
        for sec in [0, 1, 1198, 1199, 1200, 1201] {
            feed(&mut runner, crate::sink::tests::live(1, sec, &[]));
        }
        assert!(runner.display.on_show() && runner.display.curve.last().unwrap().0 == 1199, "{:?}", runner.display.curve);
        runner.finish();
        assert!(runner.display.on_show() && runner.display.curve.last().unwrap().0 == 1199, "and after the end");
    }

    #[test]
    fn one_lane_failing_leaves_the_other() {
        let Some(mut runner) = to_the_first_warning(1) else { return };
        let rows = runner.display.sink_rows.clone();
        assert!(runner.drop_win("push_rejected"));
        assert!(!runner.display.on_show() && runner.display.curve.is_empty() && runner.display.damage_est.is_empty());
        assert_eq!((runner.display.sink_rows.clone(), runner.display.sink_status), (rows, "on"));
        feed(&mut runner, crate::sink::tests::live(1, 95, &[123, 114, 102]));
        assert_eq!((runner.display.sink_sec, runner.display.on_show(), runner.is_disabled()), (95, false, false));
        // and the other way round
        let mut runner = to_the_first_warning(1).unwrap();
        runner.stop_sink("InvalidFrame");
        assert!(runner.display.sink_rows.is_empty() && runner.display.sink_status == "stopped");
        feed(&mut runner, crate::sink::tests::live(1, 95, &[123]));
        assert!(runner.display.on_show() && runner.display.curve.last().unwrap().0 == 95 && runner.display.sink_rows.is_empty());
    }

    #[test]
    fn the_list_goes_with_a_silent_stream_another_viewer_and_the_end() {
        let Some(mut runner) = to_the_first_warning(0) else { return };
        let rev = runner.display.rev;
        assert!(!runner.idle_for(SILENT / 2) && !runner.display.sink_rows.is_empty());
        assert!(runner.idle_for(SILENT) && runner.display.sink_rows.is_empty() && runner.display.rev > rev);
        assert!(!runner.idle_for(SILENT), "said once");
        // the stream is back: on the list again with the next numbers, not lit up again
        feed(&mut runner, crate::sink::tests::live(0, 95, &[123, 114, 102]));
        assert!(runner.display.sink_rows.iter().any(|r| r.alert == 1));

        for end in [|r: &mut JointRunner| r.abort("stream_interrupted"), |r: &mut JointRunner| r.finish()] {
            let mut runner = to_the_first_warning(0).unwrap();
            assert!(end(&mut runner));
            assert!(runner.display.sink_rows.is_empty() && runner.display.sink_status == "stopped");
        }
        // left with nobody named: the empty strip goes as well, so the window has to hear of it
        let mut runner = both_lanes(0).unwrap();
        for sec in 0..=90 {
            feed(&mut runner, crate::sink::tests::live(0, sec, &[]));
        }
        let rev = runner.display.rev;
        assert!(runner.display.sink_rows.is_empty() && runner.display.sink_status == "on");
        assert!(runner.finish() && runner.display.rev > rev && runner.display.sink_status == "stopped");
        let mut runner = to_the_first_warning(0).unwrap();
        let mut frame = FrozenFrame { lineup: None, _frame_idx: 0, clock: 200.0, live_subset: crate::sink::tests::live(0, 95, &[]), watermark: None, inputs: vec![], identity: (Some(7), vec![]), header_roster: None, header_rules: None, away: vec![] };
        frame.live_subset["sec"] = 95.into();
        assert!(runner.push_frozen(frame, &bare_decoder(), true) && runner.is_disabled());
        assert!(runner.display.sink_rows.is_empty() && !runner.display.on_show());
    }

    /// A replay has the story of every second, in order, however far its frames run ahead of the explaining, and no
    /// number moves for it.
    #[test]
    fn a_replay_has_the_story_of_every_second() {
        let (Some(mut off), Some(mut on)) = (both_lanes(0), both_lanes(0)) else { return };
        let mut stories = Vec::new();
        for sec in 0..=90 {
            // two frames a second: the first is left out for the second
            for more in [true, false] {
                let line = crate::sink::tests::live(0, sec, &[123, 114, 102]);
                feed(&mut off, line.clone());
                on.explain_replay(more);
                feed(&mut on, line);
                on.explain_taken(&mut stories);
                assert!(on.display.story.is_none(), "read by the replay, not shown by the runner");
            }
            assert_eq!((on.display.p, on.display.display_p), (off.display.p, off.display.display_p), "second {sec}");
        }
        let from = Instant::now();
        while on.explain_taken(&mut stories) {
            assert!(from.elapsed() < Duration::from_secs(10), "{} stories", stories.len());
            std::thread::sleep(Duration::from_millis(1));
        }
        // the first frame opens the session, the second of second 0 is the first one explained
        assert_eq!(stories.iter().map(|s| s.t).collect::<Vec<_>>(), (0..=90).collect::<Vec<_>>());
    }

    /// 胜率解读 on, off or turned in the middle: every number is the same, and what it says goes with its switch and with
    /// the battle.
    #[test]
    fn explaining_moves_no_number_and_ends_with_the_battle() {
        let Some(mut off) = both_lanes(0) else { return };
        let (mut on, mut turned) = (both_lanes(0).unwrap(), both_lanes(0).unwrap());
        let numbers = |r: &JointRunner| {
            let d = &r.display;
            let sinking: Vec<_> = d.sink_rows.iter().map(|s| (s.account, s.sec, s.probability)).collect();
            format!("{:?}", (d.p, d.display_p, &d.d19_stop, &d.curve, &d.damage_est, d.opening, d.five, d.has_credit, sinking))
        };
        let told = |r: &mut JointRunner, sec: i32| {
            let from = Instant::now();
            while r.explained() || r.display.story.as_ref().is_none_or(|s| s.t != sec) {
                assert!(from.elapsed() < Duration::from_secs(20), "nothing said of second {sec}");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        on.explain(1);
        for sec in 0..=90 {
            let level = [0, 1, 2, 1][sec as usize / 8 % 4];
            turned.explain(level);
            for r in [&mut off, &mut on, &mut turned] {
                feed(r, crate::sink::tests::live(0, sec, &[123, 114, 102]));
            }
            assert_eq!(numbers(&on), numbers(&off));
            assert_eq!(numbers(&turned), numbers(&off), "second {sec}");
            told(&mut on, sec as i32);
            if level > 0 {
                told(&mut turned, sec as i32);
            }
            assert_eq!(turned.display.story.is_some(), level > 0);
        }
        assert!(off.display.story.is_none() && off.display.beside == 0 && !off.explain(0));
        let story = on.display.story.clone().unwrap();
        assert!(story.stand.is_some() && story.origin.is_none(), "the details are closed");
        assert!(story.live.iter().any(|f| f.ship.as_ref().is_some_and(|h| h.drops > 1)), "{story:?}");
        let sent: Value = serde_json::from_str(&serde_json::to_string(&on.display).unwrap()).unwrap();
        assert_eq!((sent["story"]["t"].as_i64(), sent["beside"].is_null()), (Some(90), true));

        let rev = on.display.rev;
        assert!(on.explain(0) && on.display.story.is_none() && on.display.rev > rev, "off at once");
        for end in [|r: &mut JointRunner| r.abort("stream_interrupted"), |r: &mut JointRunner| r.finish(), |r: &mut JointRunner| r.drop_win("push_rejected")] {
            let mut r = both_lanes(0).unwrap();
            r.explain(1);
            feed(&mut r, crate::sink::tests::live(0, 0, &[]));
            told(&mut r, 0);
            assert!(end(&mut r) && r.display.story.is_none());
            assert!(!r.explain(1) && r.display.story.is_none(), "nothing more of a battle that is over");
        }
    }

    /// Reading an old battle from its start, the marks come within moments of each other: a list, no light.
    #[test]
    fn catching_up_lights_nothing_up() {
        let Some(mut runner) = both_lanes(0) else { return };
        runner.last_issue = Instant::now();
        for sec in 0..=95 {
            feed(&mut runner, crate::sink::tests::live(0, sec, &[123, 114, 102]));
        }
        assert!(!runner.display.sink_rows.is_empty() && runner.display.sink_rows.iter().all(|r| r.alert == 0));
    }

    #[test]
    fn display_p_follows_returned_order_and_keeps_raw_p_apart() {
        let mut runner = JointRunner {
            lanes: Lanes::Both,
            engagement: Default::default(),
            cfg: JointConfig { region: Region::Asia, start_utc: None, battle_meta_base: Value::Null, arena_vehicles: vec![] },
            state: State::Disabled { _reason: "test" },
            frame_idx: 0,
            lineup_pending: false,
            obs_cursor: JointCursor::default(),
            input_cursor: 0,
            curve_map: BTreeMap::new(),
            damage_cache: BTreeMap::new(),
            d19: None,
            important: crate::important::Observer::negotiated(),
            last_packet: Instant::now(),
            last_issue: Instant::now(),
            away_sec: -1,
            display: JointDisplay::default(),
        };
        let pred = |second, arrival_ms, p, display_p| Prediction { second, arrival_ms, p, display_p };
        let update = |predictions| Update { predictions, ..Default::default() };
        // two predictions of one second in one batch: the later one is shown, the raw value stays raw
        assert!(runner.apply_update(update(vec![pred(10, 100, 0.60, 0.58), pred(10, 100, 0.70, 0.70)])));
        assert_eq!((runner.display.p, runner.display.display_p), (Some(0.70), Some(0.70)));
        assert!(runner.apply_update(update(vec![pred(11, 200, 0.62, 0.66)])));
        assert_eq!((runner.display.p, runner.display.display_p), (Some(0.62), Some(0.66)));
        // a late prediction for an older second fills its place on the curve, the readout stays on the newest second
        assert!(runner.apply_update(update(vec![pred(9, 300, 0.40, 0.41)])));
        assert_eq!(runner.display.display_p, Some(0.66));
        assert_eq!(runner.display.curve, vec![(9, 300, 0.40, 0.41), (10, 100, 0.70, 0.70), (11, 200, 0.62, 0.66)]);
        // an earlier arrival never overwrites; no predictions keeps the shown state
        assert!(!runner.apply_update(update(vec![pred(11, 150, 0.10, 0.10)])));
        assert!(!runner.apply_update(update(vec![])));
        assert_eq!(runner.display.display_p, Some(0.66));
    }

    #[test]
    fn pre_header_identity_allows_incomplete_and_rejects_contradictions() {
        let full: JointIdentity = (
            Some(10),
            vec![(1000, 100, 0, true), (1001, 101, 0, false), (1012, 112, 1, false)],
        );
        // Empty pre-BasePlayerCreate / pre-roster frames
        assert!(JointRunner::pre_header_identity_consistent(&(None, vec![]), &full));
        assert!(JointRunner::pre_header_identity_consistent(&(Some(10), vec![]), &full));
        // Partial roster after BasePlayerCreate
        assert!(JointRunner::pre_header_identity_consistent(
            &(Some(10), vec![(1000, 100, 0, true)]),
            &full
        ));
        // Roster before BasePlayerCreate: is_self is false until `me` arrives
        assert!(JointRunner::pre_header_identity_consistent(
            &(None, vec![(1000, 100, 0, false), (1012, 112, 1, false)]),
            &full
        ));
        // Contradictory `me`
        assert!(!JointRunner::pre_header_identity_consistent(&(Some(20), vec![]), &full));
        // Contradictory seat account, team, or flipped is_self
        assert!(!JointRunner::pre_header_identity_consistent(
            &(Some(10), vec![(1000, 999, 0, true)]),
            &full
        ));
        assert!(!JointRunner::pre_header_identity_consistent(
            &(Some(10), vec![(1001, 101, 1, false)]),
            &full
        ));
        assert!(!JointRunner::pre_header_identity_consistent(
            &(Some(10), vec![(1001, 101, 0, true)]),
            &full
        ));
    }

    #[test]
    fn audit_j1222_1_a_header_built_in_the_countdown_has_the_battle_length() {
        let (roster, _, _) = make_24_roster_and_live(0, false);
        let cat = Catalog::load_for(None, false);
        let arena = |duration: &str| {
            radar_core::arena::parse_arena_bytes(
                format!(r#"{{"vehicles":[{{"id":1,"name":"me","relation":0,"shipId":1}}],"matchGroup":"pvp","duration":{duration},"battleDuration":1200}}"#).as_bytes(),
            )
            .unwrap()
        };
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let limits = |cfg: &JointConfig, rules: &Value| {
            let (header, _) = JointRunner::build_header(&cfg.battle_meta_base, &roster, rules, &cat).unwrap();
            let h: Value = serde_json::from_str(&header).unwrap();
            ["duration_limit", "win_score", "lose_score"].map(|k| h["research"]["battle_meta"][k].clone())
        };
        // what the decoder has during the countdown: the scores, no length
        let countdown = json!({"duration_limit": null, "win_score": 1000, "lose_score": 0, "zones": []});
        let running = json!({"duration_limit": 900, "win_score": 1000, "lose_score": 0, "zones": []});
        let cfg = JointConfig::new(Region::Asia, Some(1_798_000_000), &meta, &arena("1200"));
        assert!(JointRunner::rules_ready(&cfg.battle_meta_base, &countdown));
        assert_eq!(limits(&cfg, &countdown), [json!(1200), json!(1000), json!(0)]);
        // the stream's own is the one that counts once it is there
        assert_eq!(limits(&cfg, &running)[0], 900);

        // an arena without a usable length: wait for the battle to run
        let bare = JointConfig::new(Region::Asia, Some(1_798_000_000), &meta, &arena(r#""x""#));
        assert!(!JointRunner::rules_ready(&bare.battle_meta_base, &countdown));
        assert!(JointRunner::rules_ready(&bare.battle_meta_base, &running));
    }

    #[test]
    fn waiting_for_header_replays_pre_roster_frames_without_viewpoint_changed() {
        if !radar_joint::warm_up() {
            return;
        }
        use radar_core::{arena, battle, expected, fetch};

        let make_decoder = || {
            let defs: radar_core::live::defs::Defs = serde_json::from_str(
                r#"{
                    "version":"15_11_0",
                    "types":[{"k":"blob"},{"k":"int32"}],
                    "entities":[
                        {
                            "name":"Avatar",
                            "client":[],
                            "internal":[],
                            "base":[],
                            "methods":[{"name":"onArenaStateReceived","header":0,"args":[[null,0]]}]
                        },
                        {
                            "name":"BattleLogic",
                            "client":[["duration",1],["battleStage",1]],
                            "internal":[],
                            "base":[],
                            "methods":[]
                        }
                    ],
                    "hooks":{"onArenaStateReceived":[0]},
                    "players":{
                        "player":{"0":"id","1":"shipId","2":"accountDBID","3":"teamId","4":"avatarId","5":"shipParamsId"},
                        "bot":{},
                        "observer":{}
                    }
                }"#,
            )
            .unwrap();
            let mut d = Decoder::new(defs);
            d.enable_research();
            d
        };
        let push_base_player = |d: &mut Decoder, avatar_id: i32| {
            let mut pkt = Vec::with_capacity(10);
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0i16.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            d.packet(0x0, &pkt).unwrap();
        };
        let push_roster = |d: &mut Decoder, avatar_id: u32, count: usize| {
            // Protocol 0 pickle: list of [(0, id), (1, shipId), (2, accountDBID), (3, teamId), (4, avatarId), (5, shipParamsId)]
            let mut pickle = vec![b'('];
            for i in 0..count {
                let id = 1 + i as i64;
                let vid = 1000 + i as i64;
                let acc = 100 + i as i64;
                let team = i as i64 / 12;
                let ava = 10 + i as i64;
                pickle.extend_from_slice(
                    format!(
                        "((I0\nI{id}\nt(I1\nI{vid}\nt(I2\nI{acc}\nt(I3\nI{team}\nt(I4\nI{ava}\nt(I5\nI3761190608\ntl"
                    )
                    .as_bytes(),
                );
            }
            pickle.extend_from_slice(b"l.");
            let mut arg = Vec::with_capacity(pickle.len() + 4);
            if pickle.len() < 255 {
                arg.push(pickle.len() as u8);
            } else {
                arg.push(0xff);
                arg.push((pickle.len() & 0xff) as u8);
                arg.push(((pickle.len() >> 8) & 0xff) as u8);
                arg.push(((pickle.len() >> 16) & 0xff) as u8);
            }
            arg.extend_from_slice(&pickle);
            let mut pkt = Vec::with_capacity(12 + arg.len());
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            pkt.extend_from_slice(&(arg.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&arg);
            d.packet(0x8, &pkt).unwrap();
        };
        let push_battle_logic = |d: &mut Decoder, duration: i32| {
            let mut state = vec![2u8, 0];
            state.extend_from_slice(&duration.to_le_bytes());
            state.push(1);
            state.extend_from_slice(&0i32.to_le_bytes());
            let mut pkt = Vec::with_capacity(42 + state.len());
            pkt.extend_from_slice(&500i32.to_le_bytes());
            pkt.extend_from_slice(&2i16.to_le_bytes());
            pkt.extend_from_slice(&[0u8; 32]);
            pkt.extend_from_slice(&(state.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&state);
            d.packet(0x5, &pkt).unwrap();
        };

        let arena = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":1000,"name":"me","relation":0,"shipId":3761190608}],"matchGroup":"pvp","playersPerTeam":12}"#,
        )
        .unwrap();
        let cat = Catalog::load_for(None, false);
        let exp = expected::ExpectedMap::new();
        let cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        let view = battle::build(&arena, Region::Asia, vec![fetch::RawPlayer::new("me")], &cat, &exp);
        let (_, _, mut live0) = make_24_roster_and_live(0, false);

        let live_pre = json!({
            "stage": null,
            "sec": null,
            "my_team": null,
            "score": [null, null],
            "zones": [],
            "players": [],
            "named": [null, null],
            "ship_weights": [],
            "divisions": []
        });
        let mut live_loading = live_pre.clone();
        live_loading["stage"] = json!(2);

        let mut d = make_decoder();
        let mut runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp","source_kind":"live","service":"wg"}),
            arena_vehicles: vec![],
        });

        // Frame 0: before BasePlayerCreate and roster -> identity = (None, [])
        assert_eq!(d.joint_identity(), (None, vec![]));
        assert!(!runner.on_frame(&json!({"clock":1.0,"live":live_pre}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled());

        // Frame 1: BasePlayerCreate arrived, roster still empty -> identity = (Some(10), [])
        push_base_player(&mut d, 10);
        assert_eq!(d.joint_identity(), (Some(10), vec![]));
        assert!(!runner.on_frame(&json!({"clock":2.0,"live":live_pre}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled());

        // Frame 2: partial roster (team 0 only, 2 players) -> still waiting for enemies
        push_roster(&mut d, 10, 2);
        assert_eq!(d.joint_identity().1.len(), 2);
        assert!(!runner.on_frame(&json!({"clock":3.0,"live":live_pre}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled());

        // Frame 3: full 24-player roster + rules arrive -> opens Session and replays frames 0..=3
        push_roster(&mut d, 10, 24);
        push_battle_logic(&mut d, 1200);
        assert_eq!(d.joint_identity().1.len(), 24);
        assert!(runner.on_frame(&json!({"clock":4.0,"live":live_loading}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled(), "pre-roster replay must not trigger viewpoint_changed");
        assert!(runner.display().active);
        assert_eq!(runner.display().d19_stop, None);

        // Frame 4: post-open frame with matching full identity continues normally
        runner.on_frame(&json!({"clock":40.0,"live":live0}), &d, &cat, &cap, &view);
        assert!(!runner.is_disabled(), "stop={:?}", runner.display().d19_stop);
        assert!(runner.display().active);

        // Frame 5: post-open viewpoint change still triggers strict disable
        push_base_player(&mut d, 20);
        live0["sec"] = json!(1);
        assert!(runner.on_frame(&json!({"clock":41.0,"live":live0}), &d, &cat, &cap, &view));
        assert!(runner.is_disabled());
        assert_eq!(runner.display().d19_stop.as_deref(), Some("viewpoint_changed"));

        // Roster arriving before BasePlayerCreate (`identity = (None, [is_self=false...])`) must also replay cleanly
        let mut d_rev = make_decoder();
        let mut runner_rev = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp","source_kind":"live","service":"wg"}),
            arena_vehicles: vec![],
        });
        let mut cell_pkt = Vec::with_capacity(40);
        cell_pkt.extend_from_slice(&10i32.to_le_bytes());
        cell_pkt.extend_from_slice(&[0u8; 32]);
        cell_pkt.extend_from_slice(&0u32.to_le_bytes());
        d_rev.packet(0x1, &cell_pkt).unwrap();
        push_roster(&mut d_rev, 10, 24);
        assert_eq!(d_rev.joint_identity().0, None);
        assert_eq!(d_rev.joint_identity().1.len(), 24);
        assert!(d_rev.joint_identity().1.iter().all(|r| !r.3));
        assert!(!runner_rev.on_frame(&json!({"clock":1.0,"live":live_pre}), &d_rev, &cat, &cap, &view));
        assert!(!runner_rev.is_disabled());
        push_base_player(&mut d_rev, 10);
        push_battle_logic(&mut d_rev, 1200);
        assert!(runner_rev.on_frame(&json!({"clock":2.0,"live":live_loading}), &d_rev, &cat, &cap, &view));
        assert!(!runner_rev.is_disabled(), "stop={:?}", runner_rev.display().d19_stop);
        assert!(runner_rev.display().active);
        let mut seats = runner_rev.display().seats.clone();
        assert_eq!(seats.len(), 24, "whose seat is whose, for 胜率解读");
        seats.dedup();
        assert_eq!(seats.len(), 24);

        // Contradictory pre-header `me` buffered before open still disables with viewpoint_changed
        let mut d2 = make_decoder();
        let mut runner2 = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp","source_kind":"live","service":"wg"}),
            arena_vehicles: vec![],
        });
        push_base_player(&mut d2, 99);
        assert!(!runner2.on_frame(&json!({"clock":1.0,"live":live_pre}), &d2, &cat, &cap, &view));
        push_base_player(&mut d2, 10);
        push_roster(&mut d2, 10, 24);
        push_battle_logic(&mut d2, 1200);
        assert!(runner2.on_frame(&json!({"clock":2.0,"live":live_loading}), &d2, &cat, &cap, &view));
        assert!(runner2.is_disabled());
        assert_eq!(runner2.display().d19_stop.as_deref(), Some("viewpoint_changed"));
    }

    #[test]
    fn waiting_for_header_hydrates_pre_roster_inputs_from_resolved_roster() {
        if !radar_joint::warm_up() {
            return;
        }
        use radar_core::{arena, battle, expected, fetch};

        let make_decoder = || {
            let defs: radar_core::live::defs::Defs = serde_json::from_str(
                r#"{
                    "version":"15_11_0",
                    "types":[{"k":"blob"},{"k":"int32"}],
                    "entities":[
                        {
                            "name":"Avatar",
                            "client":[],
                            "internal":[],
                            "base":[],
                            "methods":[{"name":"onArenaStateReceived","header":0,"args":[[null,0]]}]
                        },
                        {
                            "name":"BattleLogic",
                            "client":[["duration",1],["battleStage",1]],
                            "internal":[],
                            "base":[],
                            "methods":[]
                        }
                    ],
                    "hooks":{"onArenaStateReceived":[0]},
                    "players":{
                        "player":{"0":"id","1":"shipId","2":"accountDBID","3":"teamId","4":"avatarId","5":"shipParamsId","6":"name","7":"maxHealth","8":"preBattleIdOnStart"},
                        "bot":{},
                        "observer":{}
                    }
                }"#,
            )
            .unwrap();
            let mut d = Decoder::new(defs);
            d.enable_research();
            d
        };
        let push_base_player = |d: &mut Decoder, avatar_id: i32| {
            let mut pkt = Vec::with_capacity(10);
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0i16.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            d.packet(0x0, &pkt).unwrap();
        };
        let push_roster = |d: &mut Decoder, avatar_id: u32, count: usize| {
            let mut pickle = vec![b'('];
            for i in 0..count {
                let id = 1 + i as i64;
                let vid = 1000 + i as i64;
                let acc = 100 + i as i64;
                let team = i as i64 / 12;
                let ava = 10 + i as i64;
                pickle.extend_from_slice(
                    format!(
                        "((I0\nI{id}\nt(I1\nI{vid}\nt(I2\nI{acc}\nt(I3\nI{team}\nt(I4\nI{ava}\nt(I5\nI3761190608\nt(I6\nS'Player{i}'\nt(I7\nI97300\nt(I8\nI0\ntl"
                    )
                    .as_bytes(),
                );
            }
            pickle.extend_from_slice(b"l.");
            let mut arg = Vec::with_capacity(pickle.len() + 4);
            if pickle.len() < 255 {
                arg.push(pickle.len() as u8);
            } else {
                arg.push(0xff);
                arg.push((pickle.len() & 0xff) as u8);
                arg.push(((pickle.len() >> 8) & 0xff) as u8);
                arg.push(((pickle.len() >> 16) & 0xff) as u8);
            }
            arg.extend_from_slice(&pickle);
            let mut pkt = Vec::with_capacity(12 + arg.len());
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            pkt.extend_from_slice(&(arg.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&arg);
            d.packet(0x8, &pkt).unwrap();
        };
        let push_battle_logic = |d: &mut Decoder, duration: i32| {
            let mut state = vec![2u8, 0];
            state.extend_from_slice(&duration.to_le_bytes());
            state.push(1);
            state.extend_from_slice(&0i32.to_le_bytes());
            let mut pkt = Vec::with_capacity(42 + state.len());
            pkt.extend_from_slice(&500i32.to_le_bytes());
            pkt.extend_from_slice(&2i16.to_le_bytes());
            pkt.extend_from_slice(&[0u8; 32]);
            pkt.extend_from_slice(&(state.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&state);
            d.packet(0x5, &pkt).unwrap();
        };

        let vehicles: Vec<Value> = (0..24)
            .map(|i| {
                json!({
                    "id": 1 + i,
                    "name": format!("Player{i}"),
                    "relation": if i == 0 { 0 } else if i < 12 { 1 } else { 2 },
                    "shipId": 3761190608u64
                })
            })
            .collect();
        let arena_bytes = serde_json::to_vec(&json!({
            "vehicles": vehicles,
            "matchGroup": "pvp",
            "playersPerTeam": 12,
            "mapName": "spaces/15_NE_north",
            "dateTime": "20.12.2026 12:00:00",
            "clientVersionFromXml": "15, 11, 0, 123456"
        }))
        .unwrap();
        let arena = arena::parse_arena_bytes(&arena_bytes).unwrap();
        let cat = Catalog::load_for(None, false);
        let mut exp = expected::ExpectedMap::new();
        exp.insert(
            "3761190608".into(),
            expected::Expected {
                damage: 85_000.0,
                frags: 0.9,
                win_rate: 50.0,
            },
        );
        let raws: Vec<_> = arena
            .vehicles
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if i == 0 || i == 23 {
                    fetch::RawPlayer::new(&v.name)
                } else {
                    fetch::RawPlayer {
                        status: fetch::Status::Ready,
                        overall: fetch::Combat {
                            battles: 1000,
                            wins: 520,
                            damage: 80_000_000,
                            frags: 900,
                            survived: 450,
                        },
                        solo: fetch::Combat {
                            battles: 800,
                            wins: 416,
                            ..Default::default()
                        },
                        ships: std::collections::HashMap::from([(
                            "3761190608".into(),
                            fetch::Combat {
                                battles: 50,
                                wins: 26,
                                damage: 4_250_000,
                                frags: 45,
                                survived: 22,
                            },
                        )]),
                        ..fetch::RawPlayer::new(&v.name)
                    }
                }
            })
            .collect();
        let view = battle::build(&arena, Region::Asia, raws.clone(), &cat, &exp);
        let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        let seats_str = serde_json::to_string(&radar_core::plan_a::seat::plan_view(&view, &Default::default())).unwrap();
        cap.snapshot(&seats_str, crate::capture::history(&raws, &arena, &cat), view.win.margin, None, 0, "full");
        // Verify revision 0 indeed carries missing account_id in both seats and stats.
        assert!(cap.data["inputs"][0]["seats"][0][1]["account_id"].is_null());
        assert!(cap.data["inputs"][0]["stats"][0][1]["account_id"].is_null());

        let live_pre = json!({
            "stage": null,
            "sec": null,
            "my_team": null,
            "score": [null, null],
            "zones": [],
            "players": [],
            "named": [null, null],
            "ship_weights": [],
            "divisions": []
        });
        let (_, _, live0) = make_24_roster_and_live(0, false);
        let mut live_countdown = live0.clone();
        live_countdown["stage"] = json!(1);
        live_countdown["sec"] = json!(null);
        live_countdown["divisions"] = json!([]);
        live_countdown["own"] = json!({"with": 0.52, "without": 0.50});

        let mut d = make_decoder();
        let mut runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: cap.data["battle_meta"].clone(),
            arena_vehicles: arena.vehicles.clone(),
        });

        // Frame 0: before onArenaStateReceived -> decoder.players is empty, Capture rev 0 drained into buffer.
        assert!(d.players().is_empty());
        assert!(!runner.on_frame(&json!({"clock":1.0,"live":live_pre}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled());

        // Frame 1: BasePlayerCreate + partial 2-player roster, plus a revision 1 missing account_id for Player23.
        push_base_player(&mut d, 10);
        push_roster(&mut d, 10, 2);
        let mut stats1 = crate::capture::history(&raws, &arena, &cat);
        stats1[23]["status"] = json!("hidden");
        cap.snapshot(&seats_str, stats1, view.win.margin, None, 1, "stats_only");
        assert!(!runner.on_frame(&json!({"clock":2.0,"live":live_pre}), &d, &cat, &cap, &view));
        assert!(!runner.is_disabled());

        // Frame 2: full 24-player roster + rules arrive -> opens Session and replays frames 0..=2 with hydrated accounts.
        push_roster(&mut d, 10, 24);
        push_battle_logic(&mut d, 1200);
        assert_eq!(d.players().len(), 24);
        assert!(runner.on_frame(&json!({"clock":3.0,"live":live_countdown}), &d, &cat, &cap, &view));
        assert!(
            !runner.is_disabled(),
            "pre-roster input replay must hydrate from resolved roster, stop={:?}",
            runner.display().d19_stop
        );
        assert!(runner.display().active);
        assert_eq!(runner.display().d19_stop, None);
        assert!(!runner.display().on_show() && runner.display().opening.is_none(), "before the battle the number is 方案 A's");

        // Frame 3: post-open stage 0 continues normally.
        runner.on_frame(&json!({"clock":40.0,"live":live0}), &d, &cat, &cap, &view);
        assert!(!runner.is_disabled(), "stop={:?}", runner.display().d19_stop);
        assert!(runner.display().active);

        // Negative case: unresolvable name buffered at frame 0 still fails closed with incomplete_input_account_id.
        let mut bad_vehicles = arena.vehicles.clone();
        bad_vehicles[0].name = "GhostPlayer".to_string();
        let mut d_bad = make_decoder();
        let mut runner_bad = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: cap.data["battle_meta"].clone(),
            arena_vehicles: bad_vehicles,
        });
        assert!(!runner_bad.on_frame(&json!({"clock":1.0,"live":live_pre}), &d_bad, &cat, &cap, &view));
        push_base_player(&mut d_bad, 10);
        push_roster(&mut d_bad, 10, 24);
        push_battle_logic(&mut d_bad, 1200);
        assert!(runner_bad.on_frame(&json!({"clock":2.0,"live":live_countdown}), &d_bad, &cat, &cap, &view));
        assert!(runner_bad.is_disabled());
        assert_eq!(runner_bad.display().d19_stop.as_deref(), Some("incomplete_input_account_id"));
    }

    #[test]
    fn reordered_seats_across_revisions_hydrate_correct_accounts() {
        use radar_core::{arena, expected};
        let arena = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":501,"name":"Alice","relation":0,"shipId":3761190608},{"id":502,"name":"Bob","relation":1,"shipId":3761190608}],"matchGroup":"pvp","playersPerTeam":12}"#,
        )
        .unwrap();
        let cat = Catalog::load_for(None, false);
        let exp = expected::ExpectedMap::new();
        let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        let plan0 = json!({"players":[{"name":"Alice","account_id":null,"status":4},{"name":"Bob","account_id":null,"status":4}]}).to_string();
        let plan1 = json!({"players":[{"name":"Bob","account_id":null,"status":0},{"name":"Alice","account_id":null,"status":0}]}).to_string();
        cap.snapshot(&plan0, vec![json!({"account_id":null}), json!({"account_id":null})], None, None, 0, "full");
        cap.snapshot(&plan1, vec![json!({"account_id":null}), json!({"account_id":null})], Some(0.55), Some(1), 1, "full");

        let mut cur = 0;
        let revs = cap.inputs_with_names_until(&mut cur, 1);
        let players = vec![test_player(501, "Alice", 111), test_player(502, "Bob", 222)];
        let arena_vehicles = vec![test_vehicle(501, "Alice", 0), test_vehicle(502, "Bob", 1)];
        let hydrated = JointRunner::hydrate_inputs_accounts(revs, &players, &arena_vehicles).unwrap();
        // Rev 0: seat 0 = Alice (111), seat 1 = Bob (222)
        assert_eq!(hydrated[0]["seats"][0][1]["account_id"], "111");
        assert_eq!(hydrated[0]["seats"][1][1]["account_id"], "222");
        // Rev 1 (reordered seats): seat 0 = Bob (222), seat 1 = Alice (111)
        assert_eq!(hydrated[1]["seats"][0][1]["account_id"], "222");
        assert_eq!(hydrated[1]["seats"][1][1]["account_id"], "111");
    }

    #[test]
    fn prediction_gap_disables_joint_runner() {
        if !radar_joint::warm_up() {
            return;
        }
        use radar_core::{arena, battle, expected, fetch};
        let arena = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":501,"name":"Alice","relation":0,"shipId":3761190608}],"matchGroup":"pvp","playersPerTeam":12}"#,
        )
        .unwrap();
        let cat = Catalog::load_for(None, false);
        let exp = expected::ExpectedMap::new();
        let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        cap.data["quality"]["prediction_gap"] = json!({"reason":"revisions"});
        let raws = vec![fetch::RawPlayer::new("Alice")];
        let view = battle::build(&arena, Region::Asia, raws, &cat, &exp);
        let d = Decoder::new(
            serde_json::from_str(
                r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
            )
            .unwrap(),
        );
        let mut runner = JointRunner::new(JointConfig {
            region: Region::Asia,
            start_utc: Some(1_798_000_000),
            battle_meta_base: json!({"match_group":"pvp","source_kind":"live","service":"wg"}),
            arena_vehicles: vec![test_vehicle(501, "Alice", 0)],
        });
        let changed = runner.on_frame(&json!({"clock":1.0,"live":{"stage":1,"sec":null}}), &d, &cat, &cap, &view);
        assert!(changed);
        assert!(runner.is_disabled());
        assert_eq!(runner.display().d19_stop.as_deref(), Some("input_prediction_gap"));
    }

    #[test]
    fn d19_ineligible_reason_counted_once() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, live0) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, roster_accounts) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        let start = Start {
            start_utc: 1_798_000_000,
            region: "RU".into(), // the damage model has no Lesta battles
            modern: true,
            header,
        };
        let session = Session::open(&start).unwrap();
        assert_eq!(session.reason(), Some("ineligible"));
        let mut runner = JointRunner {
            lanes: Lanes::Both,
            engagement: Default::default(),
            cfg: JointConfig {
                region: Region::Asia,
                start_utc: Some(1_798_000_000),
                battle_meta_base: meta,
                arena_vehicles: vec![],
            },
            state: State::Active {
                session: Some(session),
                lead: None,
                sink: None,
                seq: 1,
                roster_accounts,
                initial_identity: (None, vec![]),
                ended: false,
                d19_eligible: false,
                d19_had_step: false,
                saw_opening: false,
                saw_297_300: false,
                saw_five: false,
                saw_credit: false,
            },
            frame_idx: 0,
            lineup_pending: false,
            obs_cursor: JointCursor::default(),
            input_cursor: 0,
            curve_map: BTreeMap::new(),
            damage_cache: BTreeMap::new(),
            d19: None,
            important: crate::important::Observer::negotiated(),
            last_packet: Instant::now(),
            last_issue: Instant::now(),
            away_sec: -1,
            display: JointDisplay {
                active: true,
                d19_stop: Some("ineligible".into()),
                lib_id: radar_joint::LIB_ID.to_string(),
                ..Default::default()
            },
        };
        let d = Decoder::new(
            serde_json::from_str(
                r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
            )
            .unwrap(),
        );
        let before = global_telemetry()
            .lock()
            .unwrap()
            .d19_stop_reasons
            .get("ineligible")
            .copied()
            .unwrap_or(0);
        runner.push_frozen(
            FrozenFrame {
                lineup: None,
                _frame_idx: 0,
                clock: 40.0,
                live_subset: live0,
                watermark: None,
                inputs: vec![],
                identity: (None, vec![]),
                header_roster: None,
                header_rules: None,
                away: vec![],
            },
            &d,
            true,
        );
        let after = global_telemetry()
            .lock()
            .unwrap()
            .d19_stop_reasons
            .get("ineligible")
            .copied()
            .unwrap_or(0);
        assert_eq!(after, before, "initial ineligible reason must not be incremented again on push");
    }

    #[test]
    fn tier1_prefix_parity_matches_reference_pack_rules() {
        use radar_core::{arena, expected, fetch, live::defs::Defs};
        let defs: Defs = serde_json::from_str(
            r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
        )
        .unwrap();
        let mut d = Decoder::new(defs);
        d.enable_research();
        // Mirror reference/pack.rs: position_flush, callback head-of-line, maxima, boundary reason==2
        let arena = arena::parse_arena_bytes(
            br#"{"vehicles":[{"id":501,"name":"p1","relation":0,"shipId":3761190608}],"matchGroup":"pvp","playersPerTeam":12}"#,
        )
        .unwrap();
        let cat = Catalog::load_for(None, false);
        let exp = expected::ExpectedMap::new();
        let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        let plan0 = json!({"players":[{"account_id":"101","score":1200.0,"ship_stats":[50,0.52,1.0,1.0],"status":0}]}).to_string();
        let raws = vec![fetch::RawPlayer::new("p1")];
        cap.snapshot(&plan0, crate::capture::history(&raws, &arena, &cat), Some(0.55), None, 0, "full");

        // Verify live_subset strips UI-only keys (alerts, risk, streamer, etc.) and keeps exact 11 model keys
        let raw_live = json!({
            "stage": 0, "sec": 1, "p": 0.52, "score": [300, 300], "my_team": 0,
            "zones": [[0, null, 0.0]], "ship_weights": [], "players": [],
            "named": [null, null], "divisions": {}, "own": {"with": 0.55},
            "alerts": ["ignored"], "risk": {"x": 1}, "streamer": true
        });
        let subset = JointRunner::live_subset(&raw_live);
        assert!(subset.get("alerts").is_none());
        assert!(subset.get("risk").is_none());
        assert!(subset.get("streamer").is_none());
        assert_eq!(subset.as_object().unwrap().len(), 11);

        let mut cur = 0;
        let in0 = cap.inputs_with_names_until(&mut cur, 0);
        assert_eq!(in0.len(), 1);
        assert_eq!(in0[0].0["before_frame"], 0);
        let players = vec![test_player(1, "p1", 101)];
        let hydrated = JointRunner::hydrate_inputs_accounts(in0, &players, &[test_vehicle(1, "p1", 0)]).unwrap();
        assert_eq!(hydrated[0]["stats"][0][1]["account_id"], "101");

        let mut obs_cur = JointCursor::default();
        let (cb, mx, brk) = d.joint_drain_packet(&mut obs_cur, 1.0, Some(1), None);
        assert!(cb.is_empty() && mx.is_empty() && brk.is_none());
    }

    #[test]
    fn tier2_inference_parity_matches_direct_radar_joint_session() {
        if !radar_joint::warm_up() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let (roster, rules, mut live0) = make_24_roster_and_live(0, false);
        let meta = json!({"match_group":"pvp","source_kind":"live","service":"wg"});
        let (header, roster_accounts) = JointRunner::build_header(&meta, &roster, &rules, &cat).unwrap();
        let start = Start {
            start_utc: 1_798_000_000,
            region: "ASIA".into(),
            modern: true,
            header: header.clone(),
        };
        let mut direct = Session::open(&start).unwrap();
        let mut runner = JointRunner {
            lanes: Lanes::Both,
            engagement: Default::default(),
            cfg: JointConfig {
                region: Region::Asia,
                start_utc: Some(1_798_000_000),
                battle_meta_base: meta,
                arena_vehicles: vec![],
            },
            state: State::Active {
                session: Session::open(&start),
                lead: None,
                sink: None,
                seq: 1,
                roster_accounts,
                initial_identity: (None, vec![]),
                ended: false,
                d19_eligible: true,
                d19_had_step: false,
                saw_opening: false,
                saw_297_300: false,
                saw_five: false,
                saw_credit: false,
            },
            frame_idx: 0,
            lineup_pending: false,
            obs_cursor: JointCursor::default(),
            input_cursor: 0,
            curve_map: BTreeMap::new(),
            damage_cache: BTreeMap::new(),
            d19: None,
            important: crate::important::Observer::negotiated(),
            last_packet: Instant::now(),
            last_issue: Instant::now(),
            away_sec: -1,
            display: JointDisplay {
                active: true,
                lib_id: radar_joint::LIB_ID.to_string(),
                ..Default::default()
            },
        };
        let defs: radar_core::live::defs::Defs = serde_json::from_str(
            r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
        )
        .unwrap();
        let d = Decoder::new(defs);

        for sec in 0..5i64 {
            live0["sec"] = json!(sec);
            let clock = 40.0 + sec as f64;
            let pkt = json!({"clock":clock,"live":live0,"callbacks":[],"inputs":[],"maxima":[]}).to_string();
            let (u_dir, d_dir) = direct.push(sec as u64 + 1, pkt).unwrap();
            let frozen = FrozenFrame {
                lineup: None,
                _frame_idx: sec as usize,
                clock,
                live_subset: live0.clone(),
                watermark: None,
                inputs: vec![],
                identity: (None, vec![]),
                header_roster: None,
                header_rules: None,
                away: vec![],
            };
            runner.push_frozen(frozen, &d, true);
            if let Some(snap) = d_dir {
                let want_pos: Vec<(i64, i32)> = snap
                    .points
                    .iter()
                    .enumerate()
                    .filter(|&(_, &pts)| pts > 0)
                    .map(|(i, &pts)| (100 + i as i64, pts))
                    .collect();
                assert_eq!(runner.display().damage_est, want_pos);
            }
            if let Some(last_p) = u_dir.predictions.last() {
                assert_eq!(runner.display().p, Some(last_p.p));
                assert_eq!(runner.display().display_p, Some(last_p.display_p));
            }
        }
        let end_dir = direct.finish().unwrap();
        runner.finish();
        assert_eq!(runner.display().opening, end_dir.opening.or(runner.display().opening));
        assert_eq!(runner.display().five, end_dir.five.or(runner.display().five));
        assert_eq!(runner.display().has_credit, end_dir.has_credit || runner.display().has_credit);
    }

    #[test]
    fn isolation_joint_enabled_vs_disabled_produces_identical_base_live_and_capture() {
        let d1 = radar_core::live::Decoder::new(
            serde_json::from_str(
                r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
            )
            .unwrap(),
        );
        let mut d2 = radar_core::live::Decoder::new(
            serde_json::from_str(
                r#"{"version":"15_11_0","types":[],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[]}],"hooks":{},"players":{"player":{},"bot":{},"observer":{}}}"#,
            )
            .unwrap(),
        );
        d2.enable_research();
        // Neither joint_watermark nor joint_drain_packet mutates Decoder or Capture
        assert!(d1.joint_watermark().is_none());
        assert!(d2.joint_watermark().is_some());
        let mut cur = JointCursor::default();
        let (cb, mx, brk) = d2.joint_drain_packet(&mut cur, 10.0, Some(0), None);
        assert!(cb.is_empty() && mx.is_empty() && brk.is_none());
    }

    #[cfg(windows)]
    fn peak_rss_mb() -> f64 {
        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(process: isize, ppsmemCounters: *mut ProcessMemoryCounters, cb: u32) -> i32;
        }
        let mut pmc = std::mem::MaybeUninit::<ProcessMemoryCounters>::zeroed();
        let cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        unsafe {
            (*pmc.as_mut_ptr()).cb = cb;
            if K32GetProcessMemoryInfo(GetCurrentProcess(), pmc.as_mut_ptr(), cb) != 0 {
                let pmc = pmc.assume_init();
                return pmc.peak_working_set_size as f64 / (1024.0 * 1024.0);
            }
        }
        0.0
    }

    #[cfg(not(windows))]
    fn peak_rss_mb() -> f64 {
        0.0
    }

    /// The live damage estimate goes on without a session: before one, after one stopped, in an operation.
    #[test]
    fn damage_does_not_hang_on_the_session() {
        use crate::damage::live::Source;
        let cfg = JointConfig { region: Region::Asia, start_utc: None, battle_meta_base: Value::Null, arena_vehicles: vec![] };
        let arena = radar_core::arena::Arena { date_time: Some("13.12.2026 21:58:11".into()), ..radar_core::arena::parse_arena_bytes(br#"{"vehicles":[{"id":1,"name":"a","relation":0,"shipId":1}]}"#).unwrap() };
        let mut runner = JointRunner::new(cfg).of(&arena);
        assert_eq!(runner.display().battle.as_deref(), Some("20261213_215811"));
        let row = Row { account: 7, value: Some(12_000.0), source: Source::Split, second: 60, reason: Some("no_d19") };
        let end = Candidates { account: 7, final3: None, decided_guarded: None, pvp_final: None };
        let answer = |second| Answer { second, rows: vec![Row { second, ..row.clone() }], candidates: vec![end], ..Default::default() };
        let rev = runner.display().rev;
        assert!(runner.show_damage(answer(60), false) && !runner.show_damage(answer(60), false));
        assert!(runner.display().rev > rev && runner.display().damage_final.is_empty());
        runner.clear_win("boundary");
        assert_eq!((runner.display().damage_live.len(), runner.display().battle.is_some()), (1, true));
        assert!(runner.show_damage(answer(65), true) && runner.display().damage_final == [end]);
        assert_eq!(serde_json::to_value(&runner.display().damage_live[0]).unwrap(), json!({"account": 7, "value": 12000.0, "source": "split", "second": 65, "reason": "no_d19"}));
        assert!(runner.drop_damage() && !runner.drop_damage());
        assert!(runner.display().damage_live.is_empty() && runner.display().damage_final.is_empty());
    }

    #[test]
    #[ignore = "runs real replays from the game folder and replays/"]
    fn replay_acceptance_20261220() {
        use radar_core::{arena, battle, expected, fetch, live};
        use std::path::{Path, PathBuf};

        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(async { crate::preload::start().await.unwrap() }));
        let st = crate::preload::stats().unwrap();
        assert_eq!(st.lib_id, radar_joint::PORTABLE_LIB_ID);
        assert!(st.ready);
        eprintln!("ACCEPT_PRELOAD lib_id={} ready={} warm_up_ms={:.2}", st.lib_id, st.ready, st.elapsed_ms);

        let data = radar_core::data::dir();
        // RADAR_DEFS: the entity definitions, when they are not in this data folder
        let defs_dir = std::env::var_os("RADAR_DEFS")
            .map(PathBuf::from)
            .into_iter()
            .chain([data.join("model").join("export").join("defs"), data.join("model").join("defs")])
            .find(|p| p.exists())
            .expect("defs directory not found: set RADAR_DEFS");
        let models_root = defs_dir.parent().unwrap();
        let expected_file = data.join("expected.json");
        let expected = expected::cached(&expected_file).unwrap_or_default();

        let mut all_wow: Vec<PathBuf> = std::fs::read_dir(r"D:\World_of_Warships\replays")
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("wowsreplay"))
            .collect();
        all_wow.sort();

        let mut replay_files: Vec<PathBuf> = all_wow
            .iter()
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("20261220_")))
            .cloned()
            .collect();
        // RADAR_JOINT_EXTRA: how many more of the newest 12-v-12 random battles to replay (default 6)
        let extra_wanted: usize = std::env::var("RADAR_JOINT_EXTRA").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
        let mut extra_12v12 = 0usize;
        for p in all_wow.iter().rev() {
            if extra_12v12 >= extra_wanted { break; }
            if replay_files.contains(p) { continue; }
            if let Ok((raw_arena, _)) = live::replay::read(p) {
                if let Ok(a) = arena::parse_arena_bytes(&serde_json::to_vec(&raw_arena).unwrap()) {
                    if a.match_group.as_deref() == Some("pvp") && a.vehicles.len() == 24 {
                        replay_files.push(p.clone());
                        extra_12v12 += 1;
                    }
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(r"replays\clan") {
            replay_files.extend(rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("wowsreplay")).take(2));
        }
        if let Ok(rd) = std::fs::read_dir(r"replays\lesta") {
            replay_files.extend(rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().and_then(|e| e.to_str()) == Some("wowsreplay")).take(2));
        }

        // RADAR_JOINT_ONLY: just the replays with this in their names
        if let Ok(only) = std::env::var("RADAR_JOINT_ONLY") {
            replay_files.retain(|p| p.to_string_lossy().contains(&only));
        }

        let (mut authentic_open, mut authentic_reject, mut skipped_no_defs) = (0usize, 0usize, 0usize);
        let (mut live_open, mut live_opening, mut live_297, mut live_five, mut live_credit, mut live_d19_steps) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);

        for file in &replay_files {
            let Ok((raw_arena, stream)) = live::replay::read(file) else { continue };
            let Ok(arena) = arena::parse_arena_bytes(&serde_json::to_vec(&raw_arena).unwrap()) else { continue };
            let region = if arena.lesta() { Region::Ru } else { Region::Asia };
            let cat = Catalog::load_for(None, arena.lesta());
            let raws: Vec<_> = arena.vehicles.iter().map(|v| fetch::RawPlayer::new(&v.name)).collect();
            let view = battle::build(&arena, region, raws.clone(), &cat, &expected);
            let auth_utc = arena.date_time.as_deref().and_then(|dt| parse_local_battle_time_utc(dt, None));

            // Pass 1: authentic timestamp cutoff check
            if let Ok(mut feed) = crate::feed::LiveFeed::open(&arena, &view, models_root, None, &expected_file, None) {
                let mut cap = Capture::new(&arena, region, "live", None, false, &cat, &expected);
                let seats_str = serde_json::to_string(&radar_core::plan_a::seat::plan_view(&view, &Default::default())).unwrap();
                cap.snapshot(&seats_str, crate::capture::history(&raws, &arena, &cat), view.win.margin, None, 0, "full");
                feed.enable_joint(JointConfig::new(region, auth_utc, &cap.data["battle_meta"], &arena), &arena);
                let mut pos = 0;
                let mut from = 0;
                let mut due = 1.0f32;
                while let Some(p) = live::replay::next_packet(&stream, &mut pos) {
                    if p.time >= due {
                        if let Ok(crate::feed::Poll::Line(line)) = feed.push(&stream[from..pos]) {
                            let _ = feed.advance_joint(&line, &cat, &cap, &view);
                        }
                        from = pos;
                        due = p.time.floor() + 1.0;
                    }
                    if p.time >= 50.0 { break; }
                }
                feed.finish_joint();
                if feed.joint_display().is_some_and(|j| j.active) { authentic_open += 1; } else { authentic_reject += 1; }
            }
        }
        // Reset global telemetry so Pass 2 reflects only controlled live-mode simulation
        *global_telemetry().lock().unwrap() = JointTelemetry::default();
        // stats as the app would have them without a network: the local player cache, however old
        let cached = radar_core::cache::PlayerCache::load(Some(data.join("players.json")));
        let (mut stats_ready, mut stats_hidden, mut stats_total) = (0usize, 0usize, 0usize);
        // J05-B on the final curves (the last prediction of each second, as the readout draws them)
        let (mut rev_raw, mut rev_shown, mut seconds, mut adjusted_secs, mut max_dev, mut dir_flips) = (0usize, 0usize, 0usize, 0usize, 0f64, 0usize);
        let (mut critical_secs, mut critical_through) = (0usize, 0usize);
        // [raw p, display_p]
        let (mut travel, mut jitter, mut jumps) = ([0f64; 2], [0usize; 2], [0usize; 2]);
        let mut widest = (0f64, String::new());
        // what the readout does over a battle: when the joint model takes over from the original and by how much the number
        // moves then, the longest wait between two seconds of its curve, where the two stand on opposite sides of 50 by 10
        // points each, whether the last numbers point to the side that won
        let (mut handover, mut gap, mut opposite, mut compared) = (Vec::<(i32, f64)>::new(), 0i32, 0usize, 0usize);
        let (mut ends, mut ends_right, mut ends_right_orig, mut brier) = (0usize, 0usize, 0usize, [0f64; 2]);
        // 沉没预警: first warnings, those whose ship sank within two minutes, sinkings from 1:30 on, those warned of before
        let (mut warned, mut warned_sank, mut sinkings, mut sinkings_warned, mut listed) = (0usize, 0usize, 0usize, 0usize, 0usize);

        for file in &replay_files {
            let Ok((raw_arena, stream)) = live::replay::read(file) else { continue };
            let Ok(arena) = arena::parse_arena_bytes(&serde_json::to_vec(&raw_arena).unwrap()) else { continue };
            let region = if arena.lesta() { Region::Ru } else { Region::Asia };
            let cat = Catalog::load_for(None, arena.lesta());
            let names: Vec<String> = arena.vehicles.iter().map(|v| v.name.clone()).collect();
            let raws = cached.plan(region, &names, fetch::Options::default(), u64::MAX).players;
            let view = battle::build(&arena, region, raws.clone(), &cat, &expected);
            let auth_utc = arena.date_time.as_deref().and_then(|dt| parse_local_battle_time_utc(dt, None));

            // Pass 2: controlled live-mode simulation with post-cutoff timestamp (only if defs exist)
            let Some(ver) = arena.client_version_from_xml.as_deref() else { continue };
            if live::Defs::load(&defs_dir, ver).is_err() {
                skipped_no_defs += 1;
                continue;
            }
            let mut feed = match crate::feed::LiveFeed::open(&arena, &view, models_root, None, &expected_file, None) {
                Ok(f) => f,
                Err(_) => continue,
            };
            feed.capture(std::env::var_os("RADAR_COMPARE_SIGNALS").is_some());
            stats_total += raws.len();
            stats_ready += raws.iter().filter(|r| matches!(r.status, fetch::Status::Ready)).count();
            stats_hidden += raws.iter().filter(|r| matches!(r.status, fetch::Status::Hidden)).count();
            let mut cap = Capture::new(&arena, region, "live", None, false, &cat, &expected);
            let seats_str = serde_json::to_string(&radar_core::plan_a::seat::plan_view(&view, &Default::default())).unwrap();
            cap.snapshot(&seats_str, crate::capture::history(&raws, &arena, &cat), view.win.margin, None, 0, "full");
            let sim_utc = auth_utc.map_or(1_798_000_000, |t| t.max(1_797_724_800));
            feed.enable_joint(JointConfig::new(region, Some(sim_utc), &cap.data["battle_meta"], &arena), &arena);

            let mut pos = 0;
            let mut from = 0;
            let mut due = 1.0f32;
            let mut pieces = Vec::new();
            while let Some(p) = live::replay::next_packet(&stream, &mut pos) {
                if p.time >= due {
                    pieces.push(&stream[from..pos]);
                    from = pos;
                    due = p.time.floor() + 1.0;
                }
            }
            if from < stream.len() { pieces.push(&stream[from..]); }

            let mut saw_297 = false;
            // seconds whose frame changed the score, a sinking or a zone owner: J05-B passes those through
            let mut critical = BTreeSet::new();
            let mut before: Option<(Value, usize, Vec<Value>)> = None;
            let mut original: BTreeMap<i32, f64> = BTreeMap::new();
            let mut sunk_at: BTreeMap<i64, i32> = BTreeMap::new();
            let mut first_warned: BTreeMap<i64, i32> = BTreeMap::new();
            let mut frames: Vec<Value> = Vec::new();
            let mut sinks: Vec<Value> = Vec::new();
            for piece in pieces {
                if let Ok(crate::feed::Poll::Line(line)) = feed.push(piece) {
                    let q = &line["live"];
                    if let Some(sec) = q["sec"].as_i64() {
                        if (297..300).contains(&sec) { saw_297 = true; }
                        if let Some(p) = q["p"].as_f64() {
                            original.insert(sec as i32, p);
                        }
                        for p in q["players"].as_array().into_iter().flatten().filter(|p| !p["sunk"].is_null()) {
                            sunk_at.entry(p["account"].as_i64().unwrap()).or_insert(sec as i32);
                        }
                        if q["stage"] == 0 {
                            frames.push(q.clone());
                            let sunk = q["players"].as_array().map_or(0, |v| v.iter().filter(|p| !p["sunk"].is_null()).count());
                            let owners: Vec<Value> = q["zones"].as_array().map_or(vec![], |z| z.iter().map(|z| z[0].clone()).collect());
                            let now = (q["score"].clone(), sunk, owners);
                            if before.as_ref().is_some_and(|b| *b != now) {
                                critical.insert(sec as i32);
                            }
                            before = Some(now);
                        }
                    }
                    feed.advance_joint(&line, &cat, &cap, &view);
                    sinks.push(json!(feed.joint_display().map(|d| &d.sink_rows)));
                    for r in feed.joint_display().iter().flat_map(|d| &d.sink_rows) {
                        assert!(r.probability > 0.5 && !sunk_at.contains_key(&r.account), "{r:?}");
                        first_warned.entry(r.account).or_insert(r.sec as i32);
                        listed += 1;
                    }
                }
            }
            feed.finish_joint();
            assert!(feed.joint_display().is_none_or(|d| d.sink_rows.is_empty()), "nothing stays on the list after the battle");
            warned += first_warned.len();
            warned_sank += first_warned.iter().filter(|(a, at)| sunk_at.get(a).is_some_and(|s| (0..=120).contains(&(s - **at)))).count();
            if !first_warned.is_empty() {
                let late: Vec<_> = sunk_at.iter().filter(|(_, s)| **s >= 90).collect();
                sinkings += late.len();
                sinkings_warned += late.iter().filter(|(a, s)| first_warned.get(a).is_some_and(|at| at <= s)).count();
            }
            if let Some(d) = feed.joint_display() {
                let shown: BTreeMap<i32, f64> = d.curve.iter().map(|c| (c.0, c.3)).collect();
                if let Some((&at, &first)) = shown.first_key_value() {
                    let was = original.range(..=at).next_back().or_else(|| original.first_key_value()).map_or(first, |o| *o.1);
                    handover.push((at, (first - was) * 100.0));
                    gap = shown.keys().zip(shown.keys().skip(1)).map(|(a, b)| b - a).max().unwrap_or(0).max(gap);
                    for (at, j) in &shown {
                        let Some(o) = original.get(at) else { continue };
                        compared += 1;
                        opposite += usize::from((j - 0.5) * (o - 0.5) < 0.0 && (j - 0.5).abs() >= 0.1 && (o - 0.5).abs() >= 0.1);
                    }
                    if let Some(won) = live::replay::results(&stream).and_then(|r| live::replay::outcome(&r)).filter(|r| r.0 != "draw").map(|r| r.0 == "win") {
                        let (j, o) = (*shown.last_key_value().unwrap().1, *original.last_key_value().unwrap().1);
                        ends += 1;
                        ends_right += usize::from((j > 0.5) == won);
                        ends_right_orig += usize::from((o > 0.5) == won);
                        let y = f64::from(u8::from(won));
                        for (k, curve) in [&shown, &original].into_iter().enumerate() {
                            let v: Vec<f64> = shown.keys().filter_map(|s| curve.get(s)).map(|p| (p - y).powi(2)).collect();
                            brier[k] += v.iter().sum::<f64>() / v.len().max(1) as f64;
                        }
                    }
                }
                if d.active { live_open += 1; }
                if d.opening.is_some() { live_opening += 1; }
                if saw_297 { live_297 += 1; }
                if d.five.is_some() { live_five += 1; }
                if d.has_credit { live_credit += 1; }
                if !d.damage_est.is_empty() { live_d19_steps += 1; }
                // the library's own two numbers: whoever was away is taken out again
                let at: BTreeMap<i32, (f64, f64)> = d.curve.iter().map(|&(s, _, p, shown)| (s, (p, away::moved(shown, -away::shift(&d.away, s.into()))))).collect();
                let me = view.allies.players.iter().find(|p| p.is_self).and_then(|p| p.account_id.as_ref()?.parse::<i64>().ok());
                for a in &d.away {
                    assert_ne!(Some(a.account), me, "whoever records the battle is there");
                    let near = |s: i64| d.curve.iter().rev().find(|c| i64::from(c.0) <= s).map_or(0., |c| c.3 * 100.);
                    eprintln!(
                        "ACCEPT_AWAY {} {} {}..{:?} back={} sunk={:?} shown {:.0}->{:.0}, at the end {:.0}->{:.0}",
                        file.file_name().unwrap().to_string_lossy(), if a.ally { "ours" } else { "theirs" }, a.from, a.to, a.back, sunk_at.get(&a.account),
                        near(a.from - 1), near(a.from), a.to.map_or(0., |t| near(t - 1)), a.to.map_or(0., near)
                    );
                }
                // RADAR_JOINT_CURVES: a folder for the curves, to compare two builds, and the frames beside them (`swings_along`)
                if let Some(dir) = std::env::var_os("RADAR_JOINT_CURVES").map(PathBuf::from) {
                    std::fs::create_dir_all(&dir).unwrap();
                    let name = Path::new(file.file_name().unwrap()).with_extension("json");
                    std::fs::write(dir.join(name), json!({"curve": d.curve, "damage": d.damage_est, "frames": frames, "sink": sinks}).to_string()).unwrap();
                }
                let turns = |pick: fn(&(f64, f64)) -> f64| {
                    at.keys()
                        .filter(|&&s| {
                            let (Some(a), Some(b), Some(c)) = (at.get(&s), at.get(&(s + 1)), at.get(&(s + 2))) else { return false };
                            let (d1, d2) = (pick(b) - pick(a), pick(c) - pick(b));
                            d1 * d2 < 0.0 && d1.abs() >= 0.05 && d2.abs() >= 0.05
                        })
                        .count()
                };
                let (r, s) = (turns(|v| v.0), turns(|v| v.1));
                rev_raw += r;
                rev_shown += s;
                // per consecutive second: total movement, 2-point back-and-forth (jitter) and 5-point single-second jumps
                let moves = |pick: fn(&(f64, f64)) -> f64| {
                    let d: Vec<f64> = at.iter().zip(at.iter().skip(1)).filter(|((a, _), (b, _))| **b == **a + 1).map(|((_, x), (_, y))| pick(y) - pick(x)).collect();
                    let jitter = d.windows(2).filter(|w| w[0] * w[1] < 0.0 && w[0].abs() >= 0.02 && w[1].abs() >= 0.02).count();
                    (d.iter().map(|x| x.abs()).sum::<f64>(), jitter, d.iter().filter(|x| x.abs() >= 0.05).count())
                };
                for (k, m) in [moves(|v| v.0), moves(|v| v.1)].into_iter().enumerate() {
                    travel[k] += m.0;
                    jitter[k] += m.1;
                    jumps[k] += m.2;
                }
                if let Some((&s, &(p, shown))) = at.iter().max_by(|a, b| (a.1 .1 - a.1 .0).abs().total_cmp(&(b.1 .1 - b.1 .0).abs())) {
                    if (shown - p).abs() > widest.0 {
                        let window: Vec<String> = at.range(s - 4..=s + 4).map(|(t, (p, d))| format!("{t}:{:.1}/{:.1}", p * 100.0, d * 100.0)).collect();
                        widest = ((shown - p).abs(), format!("{} {}", file.file_name().unwrap().to_string_lossy(), window.join(" ")));
                    }
                }
                seconds += at.len();
                for &(p, shown) in at.values() {
                    if p.to_bits() != shown.to_bits() { adjusted_secs += 1; }
                    max_dev = max_dev.max((shown - p).abs());
                    if (p >= 0.5) != (shown >= 0.5) { dir_flips += 1; }
                }
                let hits: Vec<_> = critical.iter().filter_map(|s| at.get(s)).collect();
                critical_secs += hits.len();
                critical_through += hits.iter().filter(|v| v.0.to_bits() == v.1.to_bits()).count();
                eprintln!(
                    "ACCEPT_BATTLE {} cached={}/{} secs={} reversals_raw={r} reversals_shown={s} critical={} through={}",
                    file.file_name().unwrap().to_string_lossy(),
                    raws.iter().filter(|r| matches!(r.status, fetch::Status::Ready | fetch::Status::Hidden)).count(),
                    raws.len(),
                    at.len(),
                    hits.len(),
                    hits.iter().filter(|v| v.0.to_bits() == v.1.to_bits()).count()
                );
            }
        }
        eprintln!(
            "ACCEPT_J05B seconds={seconds} adjusted_secs={adjusted_secs} max_dev_pp={:.3} direction_flips={dir_flips} reversals_raw={rev_raw} reversals_shown={rev_shown} critical_secs={critical_secs} critical_through={critical_through} stats_ready={stats_ready} stats_hidden={stats_hidden} stats_total={stats_total}",
            max_dev * 100.0
        );
        eprintln!(
            "ACCEPT_J05B_MOVES travel_pp raw={:.1} shown={:.1} jitter2pp raw={} shown={} jumps5pp raw={} shown={}",
            travel[0] * 100.0, travel[1] * 100.0, jitter[0], jitter[1], jumps[0], jumps[1]
        );
        eprintln!("ACCEPT_J05B_WIDEST (second:raw/shown) {}", widest.1);
        let mut moved: Vec<f64> = handover.iter().map(|h| h.1.abs()).collect();
        moved.sort_by(f64::total_cmp);
        eprintln!(
            "ACCEPT_HANDOVER battles={} latest_sec={} median_pp={:.1} p95_pp={:.1} max_pp={:.1} longest_gap_s={gap} opposite_secs={opposite}/{compared}",
            handover.len(),
            handover.iter().map(|h| h.0).max().unwrap_or(0),
            moved.get(moved.len() / 2).unwrap_or(&0.0),
            moved.get(moved.len() * 95 / 100).unwrap_or(&0.0),
            moved.last().unwrap_or(&0.0)
        );
        eprintln!("ACCEPT_ENDS battles={ends} right={ends_right} right_original={ends_right_orig} brier={:.4} brier_original={:.4}", brier[0] / ends.max(1) as f64, brier[1] / ends.max(1) as f64);
        eprintln!("ACCEPT_SINK warned={warned} sank_within_120s={warned_sank} sinkings_from_90s={sinkings} warned_before={sinkings_warned} rows_seen={listed}");
        assert!(ends_right * 10 >= ends * 8, "the last number points to the winner: {ends_right} of {ends}");
        {
            let g = global_telemetry().lock().unwrap();
            eprintln!(
                "ACCEPT_PREDICTIONS total={} same_second={} adjusted={} direction_mismatch={}",
                g.predictions, g.predictions_same_second, g.display_adjusted, g.display_direction_mismatch
            );
            assert_eq!(g.display_direction_mismatch, 0, "display_p must keep the raw win/lose direction");
        }
        assert_eq!(dir_flips, 0);
        assert!(max_dev <= 0.05 + 1e-12, "display_p strays at most 5 points from p, got {max_dev}");
        let g = global_telemetry().lock().unwrap();
        eprintln!("ACCEPT_RULES {:?}", g.open_rules);
        assert!(g.open_rules.keys().all(|k| k == "[1200,1000,0]"), "every replay here is a 20-minute random battle");
        eprintln!(
            "ACCEPT_SUMMARY files={} skipped_no_defs={} auth_open={} auth_reject={} live_open={} opening={} w297={} five={} credit={} d19_nonempty={} d19_eligible={} d19_stage0={} d19_24p={} d19_obs={} d19_miss_team={} d19_snaps={} d19_pos_seats={} d19_zero_step={} stop_reasons={:?} fallbacks={:?} open_reject={:?} lat_open={:?} lat_push={:?} lat_finish={:?} peak_rss_mb={:.1}",
            replay_files.len(), skipped_no_defs, authentic_open, authentic_reject, live_open, live_opening, live_297, live_five, live_credit, live_d19_steps,
            g.d19_eligible_battles, g.d19_stage0_frames, g.d19_complete_24_panels, g.d19_observer_extra_panels, g.d19_missing_team_panels,
            g.d19_snapshots, g.d19_positive_seats, g.d19_eligible_zero_step_battles,
            g.d19_stop_reasons, g.fallbacks_by_reason, g.open_rejected_by_reason,
            g.lat_open.summary(), g.lat_push.summary(), g.lat_finish.summary(),
            peak_rss_mb()
        );
        eprintln!("ACCEPT_SINK_LAT packets={} issues={} quiet={:?} issue={:?} stops={:?}", g.sink_packets, g.sink_issues, g.lat_sink.summary(), g.lat_sink_issue.summary(), g.sink_stops);
        assert!(live_open >= 10, "expected >= 10 live_open, got {live_open}");
        assert!(live_opening >= 10, "expected >= 10 live_opening, got {live_opening}");
        assert!(live_five >= 10, "expected >= 10 live_five, got {live_five}");
        assert!(live_d19_steps >= 5, "expected >= 5 d19 battles, got {live_d19_steps}");
        assert_eq!(g.d19_eligible_zero_step_battles, 0);
        assert!(g.sink_stops.keys().all(|k| k == "finished"), "{:?}", g.sink_stops);
    }

    #[test]
    fn p20_display_card_does_not_affect_win_models_or_inputs() {
        use radar_core::{arena, battle, expected, fetch, history, live, p13, p20, plan_a, win};
        if p13::is_stub() || p20::is_stub() {
            return;
        }
        let cat = Catalog::load_for(None, false);
        let exp = expected::ExpectedMap::from([
            ("3761190608".to_string(), expected::Expected { damage: 60_000.0, frags: 0.8, win_rate: 50.0 }),
        ]);
        let (_, _, live0) = make_24_roster_and_live(0, false);
        let mut vehicles = Vec::with_capacity(24);
        for i in 0..24 {
            let relation = if i == 0 { 0 } else if i < 12 { 1 } else { 2 };
            vehicles.push(json!({
                "id": 1 + i,
                "name": format!("Player{i}"),
                "relation": relation,
                "shipId": 3761190608u64,
            }));
        }
        let arena: arena::Arena = serde_json::from_value(json!({
            "matchGroup": "pvp",
            "playersPerTeam": 12,
            "mapName": "spaces/16_OC_bees_to_honey",
            "dateTime": "27.12.2026 12:00:00",
            "vehicles": vehicles,
        }))
        .unwrap();
        let raws: Vec<fetch::RawPlayer> = (0..24)
            .map(|i| {
                let mut ships = std::collections::HashMap::new();
                ships.insert(
                    "3761190608".to_string(),
                    fetch::Combat { battles: 80 + i as u64, wins: 45 + (i % 15) as u64, damage: (80 + i as u64) * 70_000, frags: 90, survived: 40 },
                );
                fetch::RawPlayer {
                    account_id: Some((100 + i as u64).to_string()),
                    status: fetch::Status::Ready,
                    overall: fetch::Combat { battles: 1000 + i as u64 * 50, wins: 540 + i as u64 * 20, damage: 70_000_000, frags: 1000, survived: 450 },
                    solo: fetch::Combat { battles: 500, wins: 270, ..Default::default() },
                    ships,
                    ..fetch::RawPlayer::new(&format!("Player{i}"))
                }
            })
            .collect();

        let view_p20 = battle::build(&arena, Region::Asia, raws.clone(), &cat, &exp);
        assert!(view_p20.allies.players.iter().all(|p| p.p20.is_some()));
        let mut view_none = view_p20.clone();
        let mut view_flipped = view_p20.clone();
        for p in view_none.allies.players.iter_mut().chain(&mut view_none.enemies.players) {
            p.p20 = None;
        }
        for p in &mut view_flipped.allies.players {
            p.p20 = Some(p20::Card { band: 0, display: 100 });
        }
        for p in &mut view_flipped.enemies.players {
            p.p20 = Some(p20::Card { band: 6, display: 3500 });
        }

        let plan_base = serde_json::to_string(&plan_a::seat::plan_view(&view_p20, &Default::default())).unwrap();
        let mut cap_base = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
        cap_base.snapshot(&plan_base, crate::capture::history(&raws, &arena, &cat), None, None, 0, "full");
        let margin_base = win::predict(&view_p20, "16_OC_bees_to_honey").margin;
        let opening_base = plan_a::forecast(plan_a::Mode::NoApi, &view_p20, &Default::default(), None);
        assert!(margin_base.is_some() && opening_base.is_some());

        let sess = plan_a::seat::Session::from_battles(
            &[history::PastBattle {
                id: "20261226_000000".into(),
                start_secs: 0,
                end_secs: 600,
                players: vec![history::PastPlayer {
                    account: 100,
                    ship: "3761190608".into(),
                    won: true,
                    damage: Some(150_000),
                }],
            }],
            &exp,
        );
        let personal_noapi = radar_model_sys::Personal::new(plan_a::Mode::NoApi.hyper());
        let opening_personal_base = plan_a::forecast(plan_a::Mode::NoApi, &view_p20, &sess, Some(personal_noapi.clone()));
        assert!(opening_personal_base.is_some());
        let full_avail = plan_a::Mode::Full.available();
        let opening_full_base = full_avail.then(|| {
            let p = plan_a::forecast(plan_a::Mode::Full, &view_p20, &Default::default(), None);
            assert!(p.is_some());
            p
        });
        let opening_full_pers_base = full_avail.then(|| {
            let p = plan_a::forecast(
                plan_a::Mode::Full,
                &view_p20,
                &sess,
                Some(radar_model_sys::Personal::new(plan_a::Mode::Full.hyper())),
            );
            assert!(p.is_some());
            p
        });

        let strip_ts = |mut inputs: Value| {
            if let Some(arr) = inputs.as_array_mut() {
                for row in arr {
                    if let Some(obj) = row.as_object_mut() {
                        obj.remove("applied_utc_ms");
                    }
                }
            }
            inputs
        };
        let base_inputs = strip_ts(cap_base.data["inputs"].clone());
        for variant in [&view_none, &view_flipped] {
            let plan_var = serde_json::to_string(&plan_a::seat::plan_view(variant, &Default::default())).unwrap();
            assert_eq!(plan_var, plan_base);
            let mut cap_var = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
            cap_var.snapshot(&plan_var, crate::capture::history(&raws, &arena, &cat), None, None, 0, "full");
            assert_eq!(strip_ts(cap_var.data["inputs"].clone()), base_inputs);
            assert_eq!(cap_var.data["battle_meta"], cap_base.data["battle_meta"]);
            assert_eq!(win::predict(variant, "16_OC_bees_to_honey").margin.map(f64::to_bits), margin_base.map(f64::to_bits));
            assert_eq!(plan_a::forecast(plan_a::Mode::NoApi, variant, &Default::default(), None).map(f64::to_bits), opening_base.map(f64::to_bits));
            assert_eq!(
                plan_a::forecast(plan_a::Mode::NoApi, variant, &sess, Some(personal_noapi.clone())).map(f64::to_bits),
                opening_personal_base.map(f64::to_bits)
            );
            if full_avail {
                assert_eq!(
                    plan_a::forecast(plan_a::Mode::Full, variant, &Default::default(), None).map(f64::to_bits),
                    opening_full_base.flatten().map(f64::to_bits)
                );
                assert_eq!(
                    plan_a::forecast(
                        plan_a::Mode::Full,
                        variant,
                        &sess,
                        Some(radar_model_sys::Personal::new(plan_a::Mode::Full.hyper())),
                    )
                    .map(f64::to_bits),
                    opening_full_pers_base.flatten().map(f64::to_bits)
                );
            }
        }

        // 2. Fallback LiveModel estimate & alerts are identical across P20 variants.
        let make_decoder = || {
            let defs: live::defs::Defs = serde_json::from_str(
                r#"{"version":"15_11_0","types":[{"k":"blob"},{"k":"int32"}],"entities":[{"name":"Avatar","client":[],"internal":[],"base":[],"methods":[{"name":"onArenaStateReceived","header":0,"args":[[null,0]]}]},{"name":"BattleLogic","client":[["duration",1],["battleStage",1],["timeLeft",1]],"internal":[],"base":[],"methods":[]}],"hooks":{"onArenaStateReceived":[0]},"players":{"player":{"0":"id","1":"shipId","2":"accountDBID","3":"teamId","4":"avatarId","5":"shipParamsId","6":"name","7":"maxHealth","8":"preBattleIdOnStart"},"bot":{},"observer":{}}}"#,
            )
            .unwrap();
            let mut d = Decoder::new(defs);
            d.enable_research();
            d
        };
        let push_base_player = |d: &mut Decoder, avatar_id: i32| {
            let mut pkt = Vec::with_capacity(10);
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0i16.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            d.packet(0x0, &pkt).unwrap();
        };
        let push_roster = |d: &mut Decoder, avatar_id: u32, count: usize| {
            let mut pickle = vec![b'('];
            for i in 0..count {
                let (id, vid, acc, team, ava) = (1 + i as i64, 1000 + i as i64, 100 + i as i64, i as i64 / 12, 10 + i as i64);
                pickle.extend_from_slice(
                    format!("((I0\nI{id}\nt(I1\nI{vid}\nt(I2\nI{acc}\nt(I3\nI{team}\nt(I4\nI{ava}\nt(I5\nI3761190608\nt(I6\nS'Player{i}'\nt(I7\nI97300\nt(I8\nI0\ntl").as_bytes(),
                );
            }
            pickle.extend_from_slice(b"l.");
            let mut arg = Vec::with_capacity(pickle.len() + 4);
            arg.push(0xff);
            arg.push((pickle.len() & 0xff) as u8);
            arg.push(((pickle.len() >> 8) & 0xff) as u8);
            arg.push(((pickle.len() >> 16) & 0xff) as u8);
            arg.extend_from_slice(&pickle);
            let mut pkt = Vec::with_capacity(12 + arg.len());
            pkt.extend_from_slice(&avatar_id.to_le_bytes());
            pkt.extend_from_slice(&0u32.to_le_bytes());
            pkt.extend_from_slice(&(arg.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&arg);
            d.packet(0x8, &pkt).unwrap();
        };
        let push_battle_logic = |d: &mut Decoder, duration: i32, time_left: i32| {
            let mut state = vec![3u8, 0];
            state.extend_from_slice(&duration.to_le_bytes());
            state.push(1);
            state.extend_from_slice(&0i32.to_le_bytes());
            state.push(2);
            state.extend_from_slice(&time_left.to_le_bytes());
            let mut pkt = Vec::with_capacity(42 + state.len());
            pkt.extend_from_slice(&500i32.to_le_bytes());
            pkt.extend_from_slice(&2i16.to_le_bytes());
            pkt.extend_from_slice(&[0u8; 32]);
            pkt.extend_from_slice(&(state.len() as u32).to_le_bytes());
            pkt.extend_from_slice(&state);
            d.packet(0x5, &pkt).unwrap();
        };

        let run_live_model = |view: &battle::BattleView| {
            let mut d = make_decoder();
            push_base_player(&mut d, 10);
            push_roster(&mut d, 10, 24);
            push_battle_logic(&mut d, 1200, 1070);
            let mut lm = live::LiveModel::new().unwrap();
            let seats = live::due::seats(&serde_json::to_value(view).unwrap(), &exp);
            let who = live::alerts::seats(view, &exp);
            lm.players(&win::players(view), &seats, &who).unwrap();
            lm.plan(plan_a::Mode::NoApi, false);
            lm.plan_view(plan_a::seat::plan_view(view, &Default::default()));
            let (est, events) = lm.estimate(&d, &[]).unwrap();
            assert!(est.p.is_some(), "LiveModel estimate missing p");
            (
                serde_json::to_value(&est).unwrap(),
                events.iter().map(|e| (e.kind, e.x.map(f64::to_bits))).collect::<Vec<_>>(),
            )
        };
        let base_live = run_live_model(&view_p20);
        assert_eq!(run_live_model(&view_none), base_live);
        assert_eq!(run_live_model(&view_flipped), base_live);

        // 3. JointRunner outputs (opening, live p, display_p, volatility, damage_est, sinks) are identical across variants.
        if !radar_joint::warm_up() {
            return;
        }
        let run_joint = |view: &battle::BattleView| {
            let mut cap = Capture::new(&arena, Region::Asia, "live", None, false, &cat, &exp);
            let plan = serde_json::to_string(&plan_a::seat::plan_view(view, &Default::default())).unwrap();
            cap.snapshot(&plan, crate::capture::history(&raws, &arena, &cat), None, None, 0, "full");
            let mut d = make_decoder();
            push_base_player(&mut d, 10);
            push_roster(&mut d, 10, 24);
            push_battle_logic(&mut d, 1200, 1070);
            let mut runner = JointRunner::new(JointConfig {
                region: Region::Asia,
                start_utc: Some(1_798_000_000),
                battle_meta_base: cap.data["battle_meta"].clone(),
                arena_vehicles: arena.vehicles.clone(),
            });
            let mut live_cd = live0.clone();
            live_cd["stage"] = json!(1);
            live_cd["sec"] = json!(null);
            live_cd["divisions"] = json!([]);
            live_cd["own"] = json!({"with": 0.52, "without": 0.50});
            assert!(runner.on_frame(&json!({"clock": 1.0, "live": live_cd}), &d, &cat, &cap, view));
            assert!(runner.display().active);
            let cd_disp = serde_json::to_value(runner.display()).unwrap();
            let mut live_mid = live0.clone();
            live_mid["stage"] = json!(0);
            live_mid["sec"] = json!(130);
            runner.on_frame(&json!({"clock": 130.0, "live": live_mid}), &d, &cat, &cap, view);
            let live_disp = serde_json::to_value(runner.display()).unwrap();
            assert!(live_disp["opening"].is_number(), "missing opening: {live_disp}");
            assert!(live_disp["p"].is_number(), "missing live p: {live_disp}");
            assert!(live_disp["display_p"].is_number(), "missing display_p: {live_disp}");
            (cd_disp, live_disp)
        };
        let base_out = run_joint(&view_p20);
        assert_eq!(run_joint(&view_none), base_out);
        assert_eq!(run_joint(&view_flipped), base_out);
    }
}

#[cfg(test)]
#[allow(dead_code)] // perf_bench.rs alone calls it, and the public tree leaves that file out
pub(crate) mod perf_tap {
    use crate::damage::live::Answer as DamageAnswer;
    use radar_joint::live_damage::{Ask, Entry};
    use radar_joint::Start;
    use radar_model_sys::{from_bytes, to_bytes};
    use serde::{Deserialize, Serialize};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    static RECORDING: AtomicBool = AtomicBool::new(false);
    static RECORD_DAMAGE: AtomicBool = AtomicBool::new(false);
    static DATA: OnceLock<Mutex<Vec<BattleTap>>> = OnceLock::new();

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub(crate) struct DamageRowTap {
        pub(crate) account: i64,
        pub(crate) value_bits: Option<u64>,
        pub(crate) source: u8,
        pub(crate) second: i32,
        pub(crate) reason: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub(crate) struct DamageCandTap {
        pub(crate) account: i64,
        pub(crate) final3_bits: Option<u64>,
        pub(crate) decided_guarded_bits: Option<u64>,
        pub(crate) pvp_final_bits: Option<u64>,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub(crate) struct DamageAnswerTap {
        pub(crate) over: bool,
        pub(crate) second: i32,
        pub(crate) last: bool,
        pub(crate) failed: Option<String>,
        pub(crate) rows: Vec<DamageRowTap>,
        pub(crate) candidates: Vec<DamageCandTap>,
    }

    #[derive(Clone, Default, Serialize, Deserialize)]
    pub(crate) struct BattleTap {
        pub(crate) start_utc: u64,
        pub(crate) region: String,
        pub(crate) modern: bool,
        pub(crate) header: String,
        pub(crate) sink_region: String,
        pub(crate) sink_research: String,
        pub(crate) pushes: Vec<(u64, String, Option<Vec<u8>>)>,
        pub(crate) sink_steps: Vec<Vec<u8>>,
        pub(crate) damage_batches: Vec<(Vec<u8>, Option<(i64, u64)>, Option<Vec<u8>>)>,
        pub(crate) damage_answers: Vec<DamageAnswerTap>,
    }

    pub(crate) fn source_code(s: radar_joint::live_damage::Source) -> u8 {
        match s {
            radar_joint::live_damage::Source::DecidedGuarded => 1,
            radar_joint::live_damage::Source::PvpFinal => 2,
            radar_joint::live_damage::Source::Final3 => 3,
            radar_joint::live_damage::Source::Split => 4,
            radar_joint::live_damage::Source::D19 => 5,
            radar_joint::live_damage::Source::Records => 6,
        }
    }

    pub(crate) fn row_tap(r: &radar_joint::live_damage::Row) -> DamageRowTap {
        DamageRowTap {
            account: r.account,
            value_bits: r.value.map(f64::to_bits),
            source: source_code(r.source),
            second: r.second,
            reason: r.reason.map(str::to_owned),
        }
    }

    pub(crate) fn cand_tap(c: &radar_joint::live_damage::Candidates) -> DamageCandTap {
        DamageCandTap {
            account: c.account,
            final3_bits: c.final3.map(f64::to_bits),
            decided_guarded_bits: c.decided_guarded.map(f64::to_bits),
            pvp_final_bits: c.pvp_final.map(f64::to_bits),
        }
    }

    fn store() -> &'static Mutex<Vec<BattleTap>> {
        DATA.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub(crate) fn start_battle(record_damage: bool) {
        store().lock().unwrap().push(BattleTap::default());
        RECORD_DAMAGE.store(record_damage, Ordering::Release);
        RECORDING.store(true, Ordering::Release);
    }

    pub(crate) fn stop_battle() -> Option<BattleTap> {
        RECORDING.store(false, Ordering::Release);
        RECORD_DAMAGE.store(false, Ordering::Release);
        store().lock().unwrap().pop()
    }

    pub(crate) fn record_open(start: &Start, sink_region: &str, research: &serde_json::Value) {
        if !RECORDING.load(Ordering::Acquire) {
            return;
        }
        if let Some(b) = store().lock().unwrap().last_mut() {
            b.start_utc = start.start_utc;
            b.region = start.region.clone();
            b.modern = start.modern;
            b.header = start.header.clone();
            b.sink_region = sink_region.to_owned();
            b.sink_research = research.to_string();
        }
    }

    pub(crate) fn record_push(seq: u64, pkt: &str, lineup: Option<&[u8]>) {
        if !RECORDING.load(Ordering::Acquire) {
            return;
        }
        if let Some(b) = store().lock().unwrap().last_mut() {
            b.pushes.push((seq, pkt.to_owned(), lineup.map(|v| v.to_vec())));
        }
    }

    pub(crate) fn record_sink(bytes: &[u8]) {
        if !RECORDING.load(Ordering::Acquire) {
            return;
        }
        if let Some(b) = store().lock().unwrap().last_mut() {
            b.sink_steps.push(bytes.to_vec());
        }
    }

    pub(crate) fn record_damage_batch(events: &[Entry], from: Option<(i64, f64)>, ask: &Option<Ask>) {
        if !RECORDING.load(Ordering::Acquire) || !RECORD_DAMAGE.load(Ordering::Acquire) {
            return;
        }
        let ev_bytes = to_bytes(&events.to_vec());
        let from_bits = from.map(|(id, st)| (id, st.to_bits()));
        let ask_bytes = ask.as_ref().map(to_bytes);
        if let Some(b) = store().lock().unwrap().last_mut() {
            b.damage_batches.push((ev_bytes, from_bits, ask_bytes));
        }
    }

    pub(crate) fn decode_damage_batch(
        ev_bytes: &[u8],
        from_bits: Option<(i64, u64)>,
        ask_bytes: Option<&[u8]>,
    ) -> (Vec<Entry>, Option<(i64, f64)>, Option<Ask>) {
        let events: Vec<Entry> = from_bytes(ev_bytes).unwrap();
        let from = from_bits.map(|(id, st)| (id, f64::from_bits(st)));
        let ask: Option<Ask> = ask_bytes.map(|b| from_bytes(b).unwrap());
        (events, from, ask)
    }

    pub(crate) fn record_damage_answer(over: bool, answer: &DamageAnswer) {
        if !RECORDING.load(Ordering::Acquire) || !RECORD_DAMAGE.load(Ordering::Acquire) {
            return;
        }
        if let Some(b) = store().lock().unwrap().last_mut() {
            b.damage_answers.push(DamageAnswerTap {
                over,
                second: answer.second,
                last: answer.last,
                failed: answer.failed.map(str::to_owned),
                rows: answer.rows.iter().map(row_tap).collect(),
                candidates: answer.candidates.iter().map(cand_tap).collect(),
            });
        }
    }
}
