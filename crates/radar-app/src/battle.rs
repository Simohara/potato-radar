//! What the server sends, and what the page makes of it, in Rust: ported from the web UI's types, analysis and
//! format files (the web UI was removed on 2026-12-15; it is in Git history).
use crate::joint::{DamageFinal, DamageLive, Volatility};
use crate::lang::Lang;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

thread_local! {
    /// 主播模式 while a page is drawn (`streamer`): None off, else account -> the name the streamer mod gives him.
    static STREAMER: RefCell<Option<HashMap<i64, String>>> = const { RefCell::new(None) };
}

/// are the streamer mod's, as the latest frame has them.
pub fn streamer(m: &Model, on: bool) {
    let names = on.then(|| m.frame.as_ref().map(|f| f.streamer.iter().cloned().collect()).unwrap_or_default());
    STREAMER.set(names);
}

/// `Live::streamer` as logged; a list of another shape (the numbers of 2026-12-17's first build) is none.
fn streamer_names<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(i64, String)>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

#[derive(Deserialize, Clone)]
pub struct Ship {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// 0 for a ship the table does not know.
    #[serde(default)]
    pub tier: u8,
    /// A test ship no table has sails as this one (`radar_core::battle::stand_ins`).
    #[serde(default)]
    pub stand_in: Option<String>,
    #[serde(default)]
    pub lesta: bool,
    /// The catalog's nation (empty in old logs): the local game translation key needs it.
    #[serde(default)]
    pub nation: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct RecentMode {
    pub battles: f64,
    pub win_rate: f64,
    pub avg_damage: Option<f64>,
    pub avg_xp: Option<f64>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct RecentWindow {
    pub days: u32,
    pub pvp: RecentMode,
    pub pr: Option<f64>,
    pub solo: Option<RecentMode>,
    pub rank: Option<RecentMode>,
    pub club: Option<RecentMode>,
    pub div2: Option<RecentMode>,
    pub div3: Option<RecentMode>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct RecentShip {
    pub battles: f64,
    pub win_rate: f64,
    pub avg_damage: f64,
    pub pr: Option<f64>,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct ShipModeCombat {
    pub battles: f64,
    pub wins: f64,
    pub damage: f64,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct ShipModes {
    pub solo: ShipModeCombat,
    pub div2: ShipModeCombat,
    pub div3: ShipModeCombat,
    pub rank: Option<ShipModeCombat>,
}

impl ShipModeCombat {
    pub fn win_rate(self) -> Option<f64> {
        (self.battles > 0. && self.battles.fract() == 0. && self.wins.fract() == 0. && (0.0..=self.battles).contains(&self.wins))
            .then(|| self.wins / self.battles * 100.)
    }
}

impl ShipModes {
    /// A click may return cached results. Prefer the detail source on ties, independently for each group.
    pub fn merge_details(&mut self, details: &Self) {
        for (current, direct) in [(&mut self.solo, details.solo), (&mut self.div2, details.div2), (&mut self.div3, details.div3)] {
            if direct.win_rate().is_some() && (current.win_rate().is_none() || direct.battles >= current.battles) {
                *current = direct;
            }
        }
        if details.rank.is_some() { self.rank = details.rank; }
    }
}

fn default_seven() -> u32 {
    7
}

#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Recent {
    #[serde(default = "default_seven")]
    pub days: u32,
    pub battles: f64,
    pub win_rate: f64,
    pub avg_damage: f64,
    pub pr: Option<f64>,
    pub solo: Option<RecentMode>,
    pub rank: Option<RecentMode>,
    pub week: Option<RecentWindow>,
    pub month: Option<RecentWindow>,
    pub ships: HashMap<String, RecentShip>,
}
impl Default for Recent {
    fn default() -> Self {
        Self {
            days: 7,
            battles: 0.0,
            win_rate: 0.0,
            avg_damage: 0.0,
            pr: None,
            solo: None,
            rank: None,
            week: None,
            month: None,
            ships: HashMap::new(),
        }
    }
}

#[derive(Deserialize, Clone)]
pub struct Overall {
    pub battles: f64,
    pub win_rate: f64,
    pub pr: Option<f64>,
    #[serde(default)]
    pub solo_battles: f64,
    pub solo_win_rate: Option<f64>,
    #[serde(default)]
    pub avg_damage: Option<f64>,
    /// In percent, as the win rates.
    #[serde(default)]
    pub survival: Option<f64>,
    /// Base experience a battle; None from the public API and in battles logged before 2026-12-16.
    #[serde(default)]
    pub avg_xp: Option<f64>,
    #[serde(default)]
    pub div2_battles: Option<f64>,
    #[serde(default)]
    pub div2_win_rate: Option<f64>,
    #[serde(default)]
    pub div3_battles: Option<f64>,
    #[serde(default)]
    pub div3_win_rate: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct ShipStats {
    pub battles: f64,
    pub win_rate: Option<f64>,
    pub avg_damage: Option<f64>,
    #[serde(default)]
    pub avg_frags: Option<f64>,
    #[serde(default)]
    pub survival: Option<f64>,
    /// `avg_damage` over the ship's expected damage, raw (missing in logs before 2026-12-18).
    #[serde(default)]
    pub damage_ratio: Option<f64>,
    /// The damage over the server's average for the ship, shrunk towards the account's.
    #[serde(default)]
    pub damage_ratio_adj: Option<f64>,
}

impl ShipStats {
    /// What colours the shown average damage: the raw ratio, the shrunk one for logs that predate it.
    pub fn raw_ratio(&self) -> Option<f64> {
        self.damage_ratio.or(self.damage_ratio_adj)
    }
}

/// What is missing is false: battles logged before 2026-12-12 have `seal_club` and none of the three new marks.
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Flags {
    pub novice: bool,
    pub reroll: bool,
    pub low_tier_monster: bool,
    /// 车队组件 since 2026-12-17 (靠车队 before, by another rule).
    pub division_carried: bool,
    pub super_boss: bool,
    pub afk_bot: bool,
}

#[derive(Deserialize, Clone)]
pub struct Player {
    #[serde(default)]
    pub pending: Vec<String>,
    pub name: String,
    pub account_id: Option<String>,
    pub is_self: bool,
    pub ship: Ship,
    pub status: String,
    pub error: Option<String>,
    pub karma: Option<i64>,
    pub recent: Option<Recent>,
    pub overall: Option<Overall>,
    pub ship_stats: Option<ShipStats>,
    pub score: Option<f64>,
    /// A hidden profile this computer has something on.
    #[serde(default)]
    pub estimate: Option<Guess>,
    /// Signed log-odds adjustment, present only on the current UI snapshot.
    #[serde(default)]
    pub level_bias: Option<f64>,
    /// 个人实力, random battles only; none in a log from before it (never made up from `score`).
    #[serde(default, deserialize_with = "strength_card")]
    pub p13: Option<radar_core::p13::Card>,
    /// 个人实力 (P20 keep_low_now), random battles only; none in logs written before it (falls back to `p13`).
    #[serde(default, deserialize_with = "strength_card")]
    pub p20: Option<radar_core::p20::Card>,
    pub flags: Flags,
    /// Ranked battles only: solo and ranked numbers (`radar_core::fetch::ranked`).
    #[serde(default)]
    pub ranked: Option<Ranked>,
    /// On-demand per-ship division modes (fetched on row click via POST /recent7).
    #[serde(default)]
    pub ship_modes: Option<ShipModes>,
}

/// A public build cannot interpret a saved strength card on its original scale.
fn strength_card<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    if radar_core::p13::is_stub() || radar_core::p20::is_stub() {
        serde::de::IgnoredAny::deserialize(d)?;
        return Ok(None);
    }
    Option::deserialize(d)
}

/// The PR estimated of a hidden profile, in the class he sails now (radar-core `battle::Guess`).
#[derive(Deserialize, Clone, Copy)]
pub struct Guess {
    pub pr: f64,
    /// Its 80 % band; none for the user himself.
    pub band: Option<(f64, f64)>,
    pub games: u32,
}

impl Guess {
    /// To tens: the band is hundreds wide.
    fn tens(v: f64) -> String {
        int(Some((v / 10.0).round() * 10.0))
    }
    /// Where a score would stand.
    pub fn short(&self) -> String {
        format!("约{}", Self::tens(self.pr))
    }
    /// For the opened player; its parts are looked up one by one (lang.rs).
    pub fn long(&self) -> String {
        let pr = Self::tens(self.pr);
        match self.band {
            Some((low, high)) => format!("预估 PR {pr}({}–{}) · 见过 {} 局", Self::tens(low), Self::tens(high), self.games),
            // the server's word alone, before he has a battle of his own on this computer
            None if self.games == 0 => format!("预估 PR {pr}"),
            None => format!("预估 PR {pr} · 按自己的 {} 局", self.games),
        }
    }
}

/// Battles, wins, damage and base experience of one mode.
#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct RankLine {
    pub battles: f64,
    pub wins: f64,
    pub damage: f64,
    pub xp: f64,
}

impl RankLine {
    pub fn win_rate(&self) -> Option<f64> {
        (self.battles > 0.0).then(|| self.wins * 100.0 / self.battles)
    }
    pub fn avg(&self, total: f64) -> Option<f64> {
        (self.battles > 0.0).then(|| total / self.battles)
    }
}

/// This ship's ranked numbers padded with up to 20 solo battles.
#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct RankBlend {
    pub win_rate: f64,
    pub damage: f64,
    pub xp: f64,
    pub rank_battles: f64,
    pub solo_battles: f64,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct League {
    pub league: u8,
    pub battles: f64,
    pub wins: f64,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Season {
    pub name: String,
    pub tier: Option<u8>,
    pub league: Option<u8>,
    pub best_rank: Option<u32>,
    pub battles: f64,
    pub wins: f64,
    pub damage: f64,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Ranked {
    pub solo: RankLine,
    pub rank: RankLine,
    pub ship: Option<RankBlend>,
    pub league: Option<League>,
    pub seasons: Vec<Season>,
    /// The ranked numbers on the random battles' scale, mixed with the random ones (`radar_core::fetch::ranked::Equiv`).
    pub eq: Option<RankEquiv>,
}

#[derive(Deserialize, Clone, Copy, Default)]
#[serde(default)]
pub struct RankEquiv {
    pub win_rate: Option<f64>,
    pub pr: Option<f64>,
    pub score: Option<f64>,
    pub ship_win_rate: Option<f64>,
    pub xp: Option<f64>,
}

/// 1 gold, 2 silver, 3 bronze.
pub fn league_name(league: u8) -> &'static str {
    match league {
        1 => "黄金",
        2 => "白银",
        _ => "青铜",
    }
}

/// One season in the opened player: `第9赛季 · 黄金第3段 · 35局 胜率 54.3% · 场均 6.1万`.
pub fn season_line(s: &Season) -> String {
    // parts joined by " · ": the translation takes each on its own
    let mut parts = vec![s.name.clone()];
    match (s.league, s.best_rank) {
        (Some(l), Some(r)) => parts.push(format!("{}第{r}段", league_name(l))),
        (Some(l), None) => parts.push(league_name(l).into()),
        _ => {}
    }
    let rate = if s.battles > 0.0 { format!("{:.1}%", s.wins * 100.0 / s.battles) } else { "–".into() };
    parts.push(format!("{}局 胜率 {rate}", s.battles));
    if s.battles > 0.0 && s.damage > 0.0 {
        parts.push(format!("场均 {}", wan(Some(s.damage / s.battles))));
    }
    parts.join(" · ")
}

// Older logs or a late source can contain stale values for a now-hidden profile.
fn roster_players<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Player>, D::Error> {
    let mut players = Vec::<Player>::deserialize(d)?;
    for p in players.iter_mut().filter(|p| p.status == "hidden") {
        p.karma = None;
        p.recent = None;
        p.overall = None;
        p.ship_stats = None;
        p.score = None;
        p.p13 = None;
        p.p20 = None;
        p.flags = Flags::default();
        p.ranked = None;
        p.ship_modes = None;
    }
    Ok(players)
}

#[derive(Deserialize, Clone)]
pub struct Team {
    #[serde(deserialize_with = "roster_players")]
    pub players: Vec<Player>,
    pub avg_score: Option<f64>,
    pub avg_win_rate: Option<f64>,
    pub avg_damage_ratio: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct Win {
    pub margin: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct Battle {
    pub map: String,
    pub date_time: String,
    /// `game::Region` as the server writes it, handed back with POST /recent7: a battle of the past may be another server's.
    #[serde(default)]
    pub region: Option<String>,
    pub allies: Team,
    pub enemies: Team,
    pub win: Win,
    #[serde(default)]
    pub pending: Vec<String>,
    #[serde(default)]
    pub imported: bool,
    /// `matchGroup`: "pvp", "ranked".
    #[serde(default)]
    pub mode: String,
}

#[derive(Deserialize, Clone)]
pub struct ShipWeight {
    pub account: i64,
    pub ally: bool,
    pub hp: f64,
    pub seen: bool,
    /// None in an operation, which has no model: worth nothing there.
    #[serde(deserialize_with = "none_is_zero")]
    pub dp: f64,
}

fn none_is_zero<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
}

#[derive(Deserialize, Clone)]
pub struct ZoneWeight {
    pub zone: usize,
    pub owner: String,
    pub if_ours: Option<f64>,
    pub if_theirs: Option<f64>,
}

#[derive(Deserialize, Clone, Default)]
pub struct PlayerNow {
    pub account: i64,
    pub damage: f64,
    /// Not a lower bound: the user's own, and everyone's once the battle is settled.
    #[serde(default)]
    pub exact: bool,
    pub sunk: Option<f64>,
    pub blame: Option<(f64, f64)>,
    /// Base experience, once the battle is settled, and the median one of those sunk around the same time, for a blamed player.
    pub xp: Option<f64>,
    pub usual_xp: Option<f64>,
    /// Spotting damage, once the battle is settled (clients 15.2 to 15.11).
    pub spot: Option<f64>,
    /// Damage for the ships he sank, on top of `damage`: the blow that sinks a ship comes without a damage record.
    #[serde(default)]
    pub credit: f64,
    /// What he should have dealt by now, as far as this client can see it, and the experience due once the battle is
    /// settled; dealt over due; its band, 0 red .. 7 rainbow.
    pub due: Option<f64>,
    pub due_xp: Option<f64>,
    pub ratio: Option<f64>,
    pub band: Option<u8>,
}

impl PlayerNow {
    pub fn dealt(&self) -> f64 {
        self.damage + if self.exact { 0.0 } else { self.credit }
    }
}

/// What a swing of the win chance is put down to: "sink", "health", "zone", "start" (the pre-battle number giving
/// way to the live one), "m5" (the minute-5 model taking over), "pick" (an Arms Race pick-up, `ally` = ours),
/// "capture" (a zone's capturer changing, `ally` = ours, None = nobody now), or "gone" and "back" (his connection).
#[derive(Deserialize, Clone)]
pub struct Cause {
    pub kind: String,
    pub account: Option<i64>,
    pub ally: Option<bool>,
    pub zone: Option<usize>,
    pub owner: Option<String>,
    /// Share of its health the ship had before and after.
    pub hp: Option<(f64, f64)>,
    pub seen: Option<bool>,
}

/// The win chance moved from `p0` to `p1` between two battle seconds.
#[derive(Deserialize, Clone)]
pub struct Swing {
    pub to: f64,
    pub p0: f64,
    pub p1: f64,
    pub causes: Vec<Cause>,
    /// [ours, theirs] at its end.
    pub score: Vec<Option<f64>>,
}

/// The swings a battle is told by: the `most` largest that something on the water caused, oldest first, and how many
/// more there are.
pub fn told(swings: &[Swing], most: usize) -> (Vec<&Swing>, usize) {
    let mut all: Vec<&Swing> = swings.iter().filter(|s| s.causes.first().is_none_or(|c| c.kind != "start")).collect();
    let more = all.len().saturating_sub(most);
    all.sort_by(|a, b| (b.p1 - b.p0).abs().total_cmp(&(a.p1 - a.p0).abs()));
    all.truncate(most);
    all.sort_by(|a, b| a.to.total_cmp(&b.to));
    (all, more)
}

#[derive(Deserialize, Clone)]
pub struct Own {
    pub with: f64,
    pub without: f64,
    pub target: f64,
    pub dealt: f64,
    pub division: bool,
    /// None in a log from before 2026-12-16.
    #[serde(default)]
    pub even: Option<f64>,
    /// Damage to three to one; None in a log from before 2026-12-17.
    #[serde(default)]
    pub sure: Option<f64>,
    /// The user's spotting and potential damage as damage worth as much (0 in a log from before 2026-12-17).
    #[serde(default)]
    pub credit: f64,
}

const GOAL_HYSTERESIS: f64 = 0.03;

/// The damage line the user goes for, by the chance now (user, 2026-12-17: "中大劣势及以下显示还要c多少才能五五开";
/// "小劣势，均势，优势显示打多少能稳赢75%胜率"; "如果胜率跳到下一档，自动适用新的进度条"): even odds below 30%, three
/// to one below 75%, and above that it is done (with 3% hysteresis on step-down to prevent frame-to-frame flicker).
/// Below 30% in a room that was even or better without him it is what his ships usually deal: the even-odds line of
/// such a room is next to nothing, and read 2974% in a battle lost at 7% (user's plan, 2026-12-25).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    Base(f64),
    Even(f64),
    Sure(f64),
    Done,
}
impl Own {
    pub fn goal(&self, base: Option<f64>, chance: Option<f64>) -> Option<Goal> {
        self.goal_with_history(base, std::iter::empty(), chance)
    }

    /// The goal below 30%, and the three-to-one line (0 = none), as the log has them.
    fn logged(&self) -> (Option<Goal>, f64) {
        let known = |line: Option<f64>| line.filter(|l| l.is_finite() && *l > 0.0 && self.target.is_finite() && self.target > 0.0);
        (known(self.even).map(Goal::Even), known(self.sure).unwrap_or(0.0))
    }

    /// The same, none lower than `base`, what the ships of the user and his division deal in an average battle. Without
    /// it, what the win module counts as usual for their classes stands in, read back out of its lines.
    fn lines(&self, base: Option<f64>) -> (Option<Goal>, f64) {
        // a frame from before the forecast is all zeros
        let open_unit = |p: f64| p.is_finite() && p > 0.0 && p < 1.0;
        let (Some(even), Some(sure)) = (self.even, self.sure) else { return self.logged() };
        if !open_unit(self.with) || !open_unit(self.without) || !even.is_finite() || even < 0.0 || !sure.is_finite() || sure < 0.0 {
            return self.logged();
        }
        let logit = |p: f64| (p / (1.0 - p)).ln();
        let (from, apart) = if even > 0.0 { (even, logit(0.75)) } else { (self.target, logit(0.75) - logit(self.with)) };
        let worth = Some((sure - from) / apart).filter(|w| sure > 0.0 && from.is_finite() && from > 0.0 && apart.abs() > 0.05 && w.is_finite() && *w > 0.0);
        let usual = worth.map(|w| sure - w * (logit(0.75) - logit(self.without)));
        let positive = |b: f64| b.is_finite() && b > 0.0;
        let Some(base) = base.filter(|&b| positive(b)).or_else(|| usual.filter(|&b| positive(b))) else { return self.logged() };
        let floor = 1.2 * base;
        if !floor.is_finite() {
            return self.logged();
        }
        if self.without >= 0.5 {
            return (Some(Goal::Base(base)), sure.max(floor));
        }
        let Some(worth) = worth else { return self.logged() };
        let level = base - worth * logit(self.without);
        if !level.is_finite() || level <= 0.0 {
            return self.logged();
        }
        (Some(Goal::Even(level)), sure.max(floor).max(level))
    }

    pub fn goal_with_history(&self, base: Option<f64>, history: impl IntoIterator<Item = f64>, chance: Option<f64>) -> Option<Goal> {
        let (low, sure) = self.lines(base);
        // a log without a three-to-one line has one goal at any chance
        let Some(now) = chance.filter(|p| p.is_finite() && self.sure.is_some_and(|s| s.is_finite() && s >= 0.0) && self.with.is_finite() && self.with > 0.0 && self.with <= 1.0) else { return low };
        let step = |prev: Option<Goal>, p: f64| -> Option<Goal> {
            match prev {
                Some(Goal::Done) if p >= 0.75 - GOAL_HYSTERESIS => Some(Goal::Done),
                Some(Goal::Sure(_)) if (0.30 - GOAL_HYSTERESIS..0.75).contains(&p) => Some(Goal::Sure(sure)),
                _ if p >= 0.75 => Some(Goal::Done),
                _ if p >= 0.30 && sure > 0.0 => Some(Goal::Sure(sure)),
                // a line cut to 0 (nothing needed) is none to go for; the others still stand
                _ => low,
            }
        };
        let prev = history.into_iter().filter(|p| p.is_finite()).fold(None, step);
        step(prev, now)
    }
    /// What counts towards the goal: the damage dealt, and the spotting and potential damage worth as much.
    #[allow(dead_code)]
    pub fn done(&self) -> f64 {
        self.dealt + self.credit
    }
}

#[derive(Deserialize, Clone)]
pub struct Risk {
    pub ours: f64,
    pub theirs: f64,
}

#[derive(Deserialize, Clone)]
pub struct Alert {
    pub account: i64,
    pub ally: bool,
    pub kind: String,
    pub value: f64,
}

impl Alert {
    /// Why he is listed, and the one number that goes with it; None for a kind this build does not know.
    pub fn says(&self) -> Option<(&'static str, String)> {
        Some(match self.kind.as_str() {
            "kill" => ("连杀", format!("{:.0} 艘", self.value)),
            "burst" => ("爆发", wan(Some(self.value))),
            "hot" => ("超常发挥", format!("{:.1}倍", self.value)),
            "fire" => ("点火", format!("{:.0} 把", self.value)),
            "tank" => ("抗线", wan(Some(self.value))),
            "torpedoed" => ("吃雷", format!("{:.0} 条", self.value)),
            "ap" => ("吃AP", format!("{:.0}%", self.value * 100.0)),
            "focused" => ("被集火", format!("{:.0}%", self.value * 100.0)),
            "one_ship" => ("单舰重创", format!("{:.0}%", self.value * 100.0)),
            "sunk_in_one" => ("一波回港", format!("{:.0}%", self.value * 100.0)),
            "hurt" => ("血量骤降", format!("{:.0}%", self.value * 100.0)),
            "fired" => ("输出偏低", format!("命中{:.0}%", self.value * 100.0)),
            _ => return None,
        })
    }
}

impl Live {
    /// `Alert::says` for one of this frame's: whoever a clan battle lists for what has just sunk him is told as sunk,
    /// not by the figure (user, 2026-12-17: "全都要实时+赛后一起报"). A wave keeps the name it was first listed by, so
    /// one that began as a big loss and sank him is told so too.
    pub fn says(&self, a: &Alert) -> Option<(&'static str, String)> {
        let (why, figure) = a.says()?;
        let sunk = matches!(a.kind.as_str(), "torpedoed" | "ap" | "focused" | "one_ship" | "hurt") && self.players.iter().any(|p| p.account == a.account && p.sunk.is_some());
        Some((why, if sunk { "沉了".into() } else { figure }))
    }
}

#[derive(Deserialize, Clone, Default)]
pub struct Live {
    /// Probability paired with the unmodified ship weights from this exact frame.
    #[serde(default)]
    pub level_base: Option<f64>,
    /// The game can switch to running before the first battle second is available.
    pub stage: Option<i64>,
    pub sec: Option<f64>,
    pub my_team: Option<usize>,
    pub p: Option<f64>,
    pub risk: Option<Risk>,
    pub score: Vec<Option<f64>>,
    #[serde(default)]
    pub players: Vec<PlayerNow>,
    /// Of the health [the enemy, our side] is known to have lost, the share with an attacker's name on it: the damage
    /// of [our, their] players is that much short.
    #[serde(default)]
    pub named: Vec<Option<f64>>,
    pub own: Option<Own>,
    pub ship_weights: Vec<ShipWeight>,
    pub zone_weights: Vec<ZoneWeight>,
    /// 主播模式: (account, name) of everyone the streamer mod renames; empty until the stream's roster is read, and in
    /// frames logged before 2026-12-17. Frames of the first build logged a number; they read as none.
    #[serde(default, deserialize_with = "streamer_names")]
    pub streamer: Vec<(i64, String)>,
    /// The most pressing first; none in frames logged before 2026-12-12.
    #[serde(default)]
    pub alerts: Vec<Alert>,
    /// the stream's roster is read, and in frames logged before 2026-12-16.
    #[serde(default)]
    pub pulls: Vec<radar_core::live::divisions::PlayerPull>,
    #[serde(default)]
    pub divisions: Vec<radar_core::live::divisions::Division>,
    /// True once `history::Settler` has closed this battle with final replay results.
    #[serde(default)]
    pub settled: bool,
    /// Post-match recomputed `Own::credit` from settled spotting & potential damage, stored separately from `own.credit`.
    #[serde(default)]
    pub settled_credit: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct Frame {
    pub clock: f64,
    pub live: Live,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Win,
    Loss,
    Draw,
}

/// Personal rewards from a port notice. Earned XP is not team base XP.
#[derive(Deserialize, Clone)]
pub struct Recovery {
    pub killer_weapon: Option<u32>,
    #[serde(default)]
    pub afk: bool,
    #[serde(default)]
    pub leaver: bool,
    pub pre: Option<f64>,
    pub p5: Option<f64>,
    pub without: Option<f64>,
    pub with: Option<f64>,
    pub damage: u64,
    pub kills: u32,
    pub alive: bool,
    pub credits: Option<u64>,
    pub exp: Option<u64>,
    pub elite_xp: Option<u64>,
    pub free_xp: Option<u64>,
    pub crew_xp: Option<u64>,
    #[serde(default)]
    pub achievements: Vec<(u64, u32)>,
}

/// One item of `/history`: a battle with how it ended; None until the finished replay has it.
#[derive(Deserialize, Clone)]
pub struct Past {
    pub id: String,
    pub replay_id: Option<String>,
    pub recovery: Option<Recovery>,
    pub battle: Battle,
    pub result: Option<Outcome>,
    pub duration: Option<f64>,
    #[serde(default)]
    pub account: Option<i64>,
}

impl Past {
    pub fn recent_id(&self) -> &str {
        self.replay_id.as_deref().unwrap_or(&self.id)
    }

    /// What was still pending when the battle was logged will never arrive: "–", not a spinner.
    pub fn settled(mut self) -> Past {
        self.battle.settle();
        self
    }
    pub fn own(&self) -> Option<&Player> {
        let a = &self.battle.allies.players;
        a.iter().find(|p| p.is_self).or(a.first())
    }
}

impl Player {
    pub(crate) fn level_shift(&self) -> Option<f64> {
        self.level_bias.filter(|d| !self.is_self && d.is_finite() && *d != 0.)
    }

    /// Points for this player's own side, at even odds. Hidden profiles have
    /// no public baseline. Never treat a missing-profile placeholder as skill.
    pub(crate) fn support(&self, points: Option<f64>, enemy: bool) -> Option<f64> {
        let base = match self.status.as_str() {
            "hidden" if self.level_shift().is_some() => 0.,
            "ready" if self.overall.is_some() => points.filter(|x| x.is_finite())?,
            _ => return None,
        };
        let Some(d) = self.level_shift() else { return Some(base) };
        let shifted = radar_core::live::away::moved(0.5 + base / 100., if enemy { -d } else { d });
        Some((shifted - 0.5) * 100.)
    }

    pub fn waits(&self, what: &str) -> bool {
        self.pending.iter().any(|p| p == what)
    }

    /// The player's name as it goes beside a ship's, to tell two of the same ship apart (user, 2026-12-12: "船名旁边
    /// 还要小字显示玩家名来区分(长度有上限)不显示公会"): at most 12 columns, a Chinese character taking two. The name
    /// the game gives has no clan tag in it.
    pub fn short_name(&self) -> String {
        let name = self.shown_name();
        let wide = |c: char| if c >= '\u{2e80}' { 2 } else { 1 };
        if name.chars().map(wide).sum::<usize>() <= 12 {
            return name;
        }
        let mut room = 11; // the twelfth column is the …
        let kept: String = name.chars().take_while(|c| room >= wide(*c) && { room -= wide(*c); true }).collect();
        kept + "…"
    }

    /// The name as drawn: under 主播模式 (`streamer`) as the streamer mod shows it, `Player_007`, and `Player_???` for
    /// anyone but the game's bots until the stream's roster tells the names; the real name otherwise. The user is
    /// renamed too when the mod renames him (without TTaroModUtils), and keeps his name till then.
    pub fn shown_name(&self) -> String {
        STREAMER.with_borrow(|s| {
            let Some(names) = s.as_ref().filter(|_| self.status != "bot") else { return self.name.clone() };
            // Already renamed in tempArenaInfo.json by the in-game StreamerMode mod (`Player_000`): keep the exact
            // in-game label directly so it never flashes `Player_???` or drifts from the client's numbering.
            if self.name.strip_prefix("Player_").is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit())) {
                return self.name.clone();
            }
            let hidden = || if self.is_self { self.name.clone() } else { "Player_???".into() };
            if names.is_empty() {
                return hidden();
            }
            // Decoder::streamer() only lists players to rename; excluded ones (self/divmate/clanmate/friend) keep their name,
            // while a player whose account id is unknown cannot be matched and stays hidden (audit a02-3).
            let Some(account) = self.account_id.as_deref().and_then(|a| a.parse::<i64>().ok()) else { return hidden() };
            names.get(&account).cloned().unwrap_or_else(|| self.name.clone())
        })
    }

    /// Game AI bots and likely AFK farming bots alike.
    pub fn is_bot(&self) -> bool {
        self.status == "bot" || self.flags.afk_bot
    }

    /// In the window's language, or the English name when `zh` (设置's local names) is off. With 船名使用游戏本地翻译
    /// on and a local game translation available, the effective game name comes first (and ignores `zh`).
    pub fn ship_name(&self, zh: bool) -> &str {
        if let Some(name) = crate::local_names::for_ship(&self.ship) {
            return name;
        }
        local_ship_name_for(&self.ship.id, zh, self.ship.lesta).unwrap_or(&self.ship.name)
    }

    /// The one figure shown for a player: DD and CV are judged on win rate, BB and CA on damage.
    fn key_figure(&self, compact: bool) -> String {
        match &self.ship_stats {
            Some(s) if s.battles > 0.0 => match self.ship.kind.as_str() {
                "Destroyer" | "AirCarrier" => format!("胜率 {}", pct(s.win_rate, 0)),
                _ => format!("场均 {}", wan(s.avg_damage)),
            },
            _ => self.score.filter(|s| s.is_finite()).map_or_else(
                || "本船暂无记录".into(),
                |s| opening::missing_record(rounded(s) as i64, compact),
            ),
        }
    }
}

impl Battle {
    /// Operations and Co-op have no opposing players. A PvP match with bots still has two sides.
    pub fn allies_only(&self) -> bool {
        radar_core::arena::pve_group(Some(&self.mode)) || self.mode.trim().eq_ignore_ascii_case("cooperative")
    }

    pub fn shown_players(&self) -> impl Iterator<Item = &Player> {
        let enemies = if self.allies_only() { &[][..] } else { &self.enemies.players[..] };
        self.allies.players.iter().chain(enemies)
    }

    pub fn everyone(&self) -> impl Iterator<Item = &Player> {
        self.allies.players.iter().chain(&self.enemies.players)
    }
    /// A battle of the past: nothing is asked for any more, so nothing waits.
    fn settle(&mut self) {
        self.pending.clear();
        for p in self.allies.players.iter_mut().chain(&mut self.enemies.players) {
            p.pending.clear();
        }
    }
    pub fn waits(&self, what: &str) -> bool {
        self.pending.iter().any(|p| p == what)
    }
    /// What `ship` deals in an average battle, by anyone here who sails it and has battles in it.
    pub fn usual_damage(&self, ship: &str) -> Option<f64> {
        self.everyone().filter(|p| p.ship.id == ship).find_map(|p| {
            let s = p.ship_stats.as_ref()?;
            Some(s.avg_damage? / s.damage_ratio?).filter(|d| d.is_finite() && *d > 0.0)
        })
    }
    pub fn player(&self, account: i64) -> Option<&Player> {
        self.everyone().find(|p| p.account_id.as_deref() == Some(account.to_string().as_str()))
    }
    /// The account whose view it is.
    pub fn viewer(&self) -> Option<&str> {
        self.allies.players.iter().find(|p| p.is_self)?.account_id.as_deref()
    }
    /// What the history knows the battle by: "13.12.2026 21:58:11" -> "20261213_215811".
    pub fn id(&self) -> Option<String> {
        let d: Vec<&str> = self.date_time.split(['.', ' ', ':']).collect();
        (d.len() == 6).then(|| format!("{}{}{}_{}{}{}", d[2], d[1], d[0], d[3], d[4], d[5]))
    }
}

/// Ship name table parsed on first access so unused languages stay unparsed.
struct ShipTable {
    json: &'static str,
    map: OnceLock<HashMap<String, String>>,
}
impl ShipTable {
    const fn new(json: &'static str) -> Self {
        Self { json, map: OnceLock::new() }
    }
    fn get(&self) -> &HashMap<String, String> {
        self.map.get_or_init(|| serde_json::from_str(self.json).unwrap_or_default())
    }
}

/// The Chinese name of a ship id, from the game's zh_sg language pack.
static ZH: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-zh.json"));
static JA: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-ja.json"));
static TW: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-tw.json"));
static HANT: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-hant.json"));
static LESTA_ZH: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-lesta-zh.json"));
static LESTA_TW: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-lesta-tw.json"));
static LESTA_JA: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-lesta-ja.json"));
static LESTA_HANT: ShipTable = ShipTable::new(include_str!("../../../ui/fixtures/ship-names-lesta-hant.json"));

/// A Japanese or Traditional Chinese ship's name: said as it is in a sentence of either language.
/// Only loads the tables for the current thread's language (`Ja` or `Tw`); falls back to all six for `Zh`/`En`.
pub fn is_ship_name(s: &str) -> bool {
    match crate::lang::now() {
        Lang::Ja => {
            static JA_NAMES: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
            let names = JA_NAMES.get_or_init(|| [&JA, &LESTA_JA].into_iter().flat_map(|t| t.get().values()).map(String::as_str).collect());
            names.contains(s)
        }
        Lang::Tw => {
            static TW_NAMES: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
            let names = TW_NAMES.get_or_init(|| [&TW, &HANT, &LESTA_TW, &LESTA_HANT].into_iter().flat_map(|t| t.get().values()).map(String::as_str).collect());
            names.contains(s)
        }
        Lang::Zh | Lang::En => {
            static ALL_NAMES: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
            let names = ALL_NAMES.get_or_init(|| [&JA, &TW, &HANT, &LESTA_JA, &LESTA_TW, &LESTA_HANT].into_iter().flat_map(|t| t.get().values()).map(String::as_str).collect());
            names.contains(s)
        }
    }
}

/// A ship's name in the window's language (the game's zh_sg, zh_sg converted to Traditional, ja, or zh_tw pack);
/// None in an English window, when `local` is off (except Traditional Chinese, which falls back to `zh_tw`), or for
/// a ship the pack lacks: the English name then.
/// For a ship of Lesta's battles (`lesta`): Lesta's name tables first (they hold its own
/// ships and the ones it names otherwise), WG's for the rest.
pub fn local_ship_name_for(id: &str, local: bool, lesta: bool) -> Option<&'static str> {
    let pick = |wg: &'static ShipTable, ru: &'static ShipTable| lesta.then(|| ru.get().get(id)).flatten().or_else(|| wg.get().get(id)).map(String::as_str);
    match crate::lang::now() {
        Lang::Tw if local => pick(&HANT, &LESTA_HANT),
        Lang::Tw => pick(&TW, &LESTA_TW),
        _ if !local => None,
        Lang::Zh => pick(&ZH, &LESTA_ZH),
        Lang::Ja => pick(&JA, &LESTA_JA),
        Lang::En => None,
    }
}

/// Which of a map's three names 设置 picks: the ASIA client's Chinese, the China server's, English.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Maps {
    #[default]
    Asia,
    China,
    English,
}
impl Maps {
    /// In the order 设置 lists them.
    pub const ALL: [(Maps, &'static str); 3] = [(Maps::Asia, "亚服中文"), (Maps::China, "国服"), (Maps::English, "英文")];
}
/// plain letters.
static MAP_NAMES: LazyLock<HashMap<String, [String; 4]>> = LazyLock::new(|| serde_json::from_str(include_str!("../assets/map-names.json")).unwrap_or_default());

/// A map's Japanese name, said as it is (`lang`): its kana and kanji are not Chinese left untranslated.
pub fn is_map_name(s: &str) -> bool {
    static NAMES: LazyLock<std::collections::HashSet<&'static str>> = LazyLock::new(|| MAP_NAMES.values().map(|n| n[3].as_str()).collect());
    NAMES.contains(s)
}

pub fn map_name(map: &str, which: Maps) -> String {
    let plain = || map.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('_').replace('_', " ");
    // an English window has English names, as the Traditional client does; a Japanese one Japanese unless English
    // is picked
    let at = match (crate::lang::now(), which) {
        (Lang::En | Lang::Tw, _) | (Lang::Ja, Maps::English) => 2,
        (Lang::Ja, _) => 3,
        (Lang::Zh, w) => w as usize,
    };
    MAP_NAMES.get(&map.to_lowercase()).map_or_else(plain, |n| n[at].clone())
}

pub fn kind_zh(kind: &str) -> &str {
    KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| k.1)
}
/// In the order the page lists them.
const KINDS: [(&str, &str); 6] = [("AirCarrier", "航母"), ("Battleship", "战列"), ("Cruiser", "巡洋"), ("Destroyer", "驱逐"), ("Submarine", "潜艇"), ("Unknown", "未知")];

// ---------- numbers as text ----------

fn or_dash(v: Option<f64>, f: impl Fn(f64) -> String) -> String {
    v.map_or("–".into(), f)
}
fn rounded(v: f64) -> f64 {
    (v + 0.5).floor()
}
pub fn int(v: Option<f64>) -> String {
    or_dash(v, |v| {
        let digits = format!("{:.0}", rounded(v));
        digits.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect::<Vec<_>>().join(",")
    })
}
pub fn pct(v: Option<f64>, digits: usize) -> String {
    or_dash(v, |v| format!("{v:.digits$}%"))
}
/// Damage: 12.3万 in Simplified Chinese, 12.3萬 in Traditional Chinese, and 123k in non-Chinese languages (En/Ja).
pub fn wan(v: Option<f64>) -> String {
    or_dash(v, |v| match crate::lang::now() {
        Lang::En | Lang::Ja => format!("{:.0}k", v / 1e3),
        Lang::Tw => format!("{:.1}萬", v / 1e4),
        Lang::Zh => format!("{:.1}万", v / 1e4),
    })
}
/// A win-chance change (0..1) in percentage points, signed.
pub fn pp(d: f64, digits: usize) -> String {
    format!("{}{:.digits$}%", if d < 0.0 { "−" } else { "+" }, (d * 100.0).abs())
}
pub fn mmss(sec: f64) -> String {
    format!("{}:{:02}", sec as u32 / 60, sec as u32 % 60)
}

// ---------- analysis ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Ally,
    Enemy,
    Even,
}

/// WG偏心率: the pre-battle chance without the user and his division, 50 % as 0 and ±100 % at the two ends.
pub fn lean(without: Option<f64>) -> String {
    or_dash(without, |w| {
        let v = ((w - 0.5) * 200.0).round();
        if v == 0.0 { "0%".into() } else { pp(v / 100.0, 0) }
    })
}

/// A win chance in words, eleven bands (user, 2026-12-13): 45-55 even, then to 60, 70, 80 and 90 on either side, and
/// settled beyond. The opening passes the chance without the user's division: a WG偏心率 of ±10, 20, 40, 60, 80 %.
pub fn verdict(p: Option<f64>) -> (&'static str, Side) {
    let Some(p) = p else { return ("暂无预判", Side::Even) };
    let (up, sure) = (p >= 0.5, p.max(1.0 - p));
    let word = |ours, theirs| if up { (ours, Side::Ally) } else { (theirs, Side::Enemy) };
    match sure {
        s if s < 0.55 => ("胶着", Side::Even),
        s if s < 0.6 => word("微优", "微劣"),
        s if s < 0.7 => word("小优", "小劣"),
        s if s < 0.8 => word("顺风", "逆风"),
        s if s < 0.9 => word("大优", "大劣"),
        _ => word("优势在我", "大势已去"),
    }
}

pub(crate) mod opening;

/// Top and bottom of the enemy's rated humans, which never overlap: the top takes at most half of them.
pub fn threats_and_soft(b: &Battle) -> (Vec<&Player>, Vec<&Player>) {
    let e = rated(&b.enemies);
    let top = e.len().div_ceil(2).min(3);
    (e[..top].to_vec(), e[top..].iter().rev().take(2).copied().collect())
}
fn rated(t: &Team) -> Vec<&Player> {
    let mut v: Vec<_> = t.players.iter().filter(|p| p.score.is_some() && !p.is_bot()).collect();
    v.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
    v
}

/// Average score per ship class, ours and theirs, for the classes in this battle.
pub fn classes(b: &Battle) -> Vec<(&'static str, Option<f64>, Option<f64>)> {
    let mean = |t: &Team, kind: &str| {
        let v: Vec<f64> = rated(t).iter().filter(|p| p.ship.kind == kind).filter_map(|p| p.score).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    KINDS.iter().filter(|k| b.everyone().any(|p| p.ship.kind == k.0)).map(|k| (k.1, mean(&b.allies, k.0), mean(&b.enemies, k.0))).collect()
}

/// The two ships of one side whose sinking would move our win chance most.
pub fn top2(weights: &[ShipWeight], ally: bool) -> Vec<&ShipWeight> {
    let mut v: Vec<_> = weights.iter().filter(|w| w.ally == ally).collect();
    v.sort_by(|a, b| b.dp.abs().total_cmp(&a.dp.abs()));
    v.truncate(2);
    v
}

#[derive(Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct JointDisplay {
    pub rev: u64,
    pub active: bool,
    pub lib_id: String,
    /// Raw Refresh31_s probability: never drawn.
    pub p: Option<f64>,
    /// The probability to show, already damped by the library: drawn as it is.
    pub display_p: Option<f64>,
    /// The library's opening and minute-5 experts: diagnostics, never drawn.
    pub opening: Option<f64>,
    pub five: Option<f64>,
    pub has_credit: bool,
    /// `(second, arrival_ms, p, display_p)`: the curve is drawn from `display_p`.
    pub curve: Vec<(i32, u32, f64, f64)>,
    /// Who was afloat without a connection when: `display_p` has it in it already, `story` does not.
    pub away: Vec<radar_core::live::away::Away>,
    pub damage_est: Vec<(i64, i32)>,
    pub d19_stop: Option<String>,
    /// 沉没风险: "" = this battle has none, "wait" = watching, "on" = numbers come, "stopped".
    pub sink_status: String,
    pub sink_rows: Vec<SinkRow>,
    #[serde(deserialize_with = "or_none")]
    pub sink_dual: Option<SinkLists>,
    /// None = nothing new since the last snapshot.
    pub volatility: Option<Volatility>,
    #[serde(default, deserialize_with = "or_none")]
    pub important: Option<radar_cli::important::Important>,
    /// The chance before the battle starts, as it stands so far.
    pub preview: Option<f64>,
    /// Which battle (`Battle::id`) and whose view it is of.
    pub battle: Option<String>,
    pub viewer: Option<i64>,
    /// The damage estimates while it runs, instead of `damage_est`; and those once it is over.
    pub damage_live: Vec<DamageLive>,
    pub damage_final: Vec<DamageFinal>,
    /// What the opening win chance is made of, once worked out: of the number on screen for the first two minutes.
    pub parts: Option<OpeningParts>,
    /// read is left out, the numbers above stay.
    #[serde(deserialize_with = "or_none")]
    pub story: Option<radar_cli::story::Story>,
    #[serde(default, deserialize_with = "or_none")]
    pub combat: Option<radar_cli::combat::Snapshot>,
    #[serde(default, deserialize_with = "or_none")]
    pub lineup: Option<radar_cli::lineup::Lineup>,
    pub seats: Vec<i64>,
    pub story_seats: Option<Vec<i64>>,
}

fn or_none<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).ok())
}

impl JointDisplay {
    /// The curve as it is drawn: (battle second, our win chance).
    fn points(&self) -> Vec<(f64, f64)> {
        self.curve.iter().map(|&(s, _, _, shown)| (f64::from(s), shown)).collect()
    }
}

/// Points of win chance from 50 %, unrounded: the classes' and the rest add up to `p`.
#[derive(Deserialize, Clone, Default, Debug, PartialEq)]
pub struct OpeningParts {
    pub p: f64,
    pub classes: Vec<(String, f64)>,
    pub rest: f64,
    pub joint: bool,
    /// What 个人修正 adds; with it too they add up.
    #[serde(default)]
    pub personal: f64,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct SinkLists {
    pub version: u8,
    pub sec: u32,
    pub rows: Vec<SinkRow>,
    // A missing field is malformed, while explicit null means no small-window target.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    pub mini: Option<SinkRow>,
}

/// A ship 沉没风险 names: ours first (two at most), then theirs (one), as the server picked and ordered them.
#[derive(Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct SinkRow {
    pub account: i64,
    /// 0 ours, 1 theirs.
    pub side: u8,
    /// Above 0.5, unrounded.
    pub probability: f64,
    /// Optional EU text from the matching session. Never used for selection.
    pub display_probability: Option<f64>,
    /// Which warning of the battle named it first, 0 = none to light up.
    pub alert: u64,
}
impl SinkRow {
    /// Never "50%": what is on the list is above it.
    pub fn odds(&self, m: &Model) -> String {
        let eu = m.battle.as_ref().and_then(|b| b.region.as_deref()).is_some_and(|r| r.eq_ignore_ascii_case("eu"))
            && m.joint.as_ref().is_some_and(|j| j.lib_id == radar_cli::LIVE_LIBRARY && j.sink_dual.is_none());
        let p = self.display_probability.filter(|&p| eu && p > 0.5 && p <= 1.0).unwrap_or(self.probability);
        match (p * 100.0).round() {
            p if p <= 50.0 => ">50%".into(),
            p if p >= 100.0 => ">99%".into(),
            p => format!("{p:.0}%"),
        }
    }
}

/// One battle as it stands: the newest `/battle`, and what is kept of the live frames.
#[derive(Default)]
pub struct Model {
    pub battle: Option<Battle>,
    /// The newest frame with a win chance: the game stops sending it at the end.
    pub frame: Option<Live>,
    /// What every player has done: a settled battle has one more frame after the end, with the real damage.
    pub did: Vec<PlayerNow>,
    /// Last live players snapshot before settlement, used when a settled frame lacks `settled_credit`.
    pub live_did: Vec<PlayerNow>,
    /// `Live::named` of the frame `did` is from; empty once the battle is settled.
    pub named: Vec<Option<f64>>,
    /// Where the win chance swung so far, and why.
    pub swings: Vec<Swing>,
    pub ended: bool,
    /// True once a settled frame (`live.settled == true`) has been applied.
    pub settled: bool,
    /// Recomputed final `Own::credit` from settlement, stored separately from `frame.own.credit`.
    pub settled_credit: Option<f64>,
    /// (battle second, our win chance)
    pub curve: Vec<(f64, f64)>,
    /// The chance of the last frame with `own` before 2:00: 开局预判 of the live battle.
    pub pre: Option<f64>,
    pub clock: f64,
    /// Of a battle from the history: how it ended and how long it took. None = the live one.
    pub past: Option<(Option<Outcome>, Option<f64>)>,
    /// Of a battle from the history: it is the one being played right now (`Radar::mark_playing`).
    pub playing: bool,
    /// Of an opened live battle from history: the live battle has started (countdown ended or live frame/did arrived).
    pub playing_started: bool,
    /// Of a battle from the history: its line in /recent, once that is known.
    pub brief: Option<crate::recent::Brief>,
    pub recovery: Option<Recovery>,
    /// Of a battle that is over: what it is told by, once the server has worked it out.
    pub review: Option<crate::review::Review>,
    /// Display-only overlay of the joint model (win chance, damage estimates, sinking warning); never modifies `p()`, `forecast()`, `pre`, `curve`, or `PlayerNow::dealt()`.
    pub joint: Option<JointDisplay>,
    /// The live stream stands still (`app::STALL`): what is said of the next minute or two no longer holds.
    pub stalled: bool,
}

impl Model {
    /// The curve and what the players did come separately.
    pub fn of_past(p: &Past) -> Model {
        Model { battle: Some(p.battle.clone()), past: Some((p.result, p.duration)), recovery: p.recovery.clone(), ..Default::default() }
    }

    pub fn add(&mut self, f: Frame) {
        let is_settled = f.live.settled;
        if !f.live.players.is_empty() {
            if !is_settled && !self.settled {
                self.live_did.clone_from(&f.live.players);
            }
            self.did.clone_from(&f.live.players);
            self.named.clone_from(&f.live.named);
        }
        self.clock = f.clock;
        if is_settled {
            self.settled = true;
            // Overwrite idempotently on repeated settled frames; never accumulate.
            self.settled_credit = f.live.settled_credit.filter(|c| c.is_finite() && *c >= 0.0);
        }
        let allies_only = self.battle.as_ref().is_some_and(Battle::allies_only);
        let running_live = !is_settled && (f.live.p.is_some() || (allies_only && f.live.sec.is_some()));
        self.ended = (!running_live && self.frame.is_some()) || is_settled;
        if running_live {
            if let Some(p) = f.live.p {
                // the same frame /recent takes 开局预判 from (recent::log::facts): the last before 2:00 with the roster read
                if f.live.own.is_some() && f.live.sec.is_none_or(|s| s < 120.0) {
                    self.pre = Some(p);
                }
                self.curve.extend(f.live.sec.map(|sec| (sec, p)));
            }
            self.frame = Some(f.live);
        }
    }

    pub fn p(&self) -> Option<f64> {
        self.frame.as_ref().and_then(|f| f.p).or_else(|| self.forecast())
    }

    /// 开局预判 (user, 2026-12-15: one number wherever it is shown): the chance before 2:00 once the roster is read;
    /// of a battle from the history, what its line in /recent says. Until then the margin made before the roster.
    pub fn forecast(&self) -> Option<f64> {
        let logged = if self.past.is_some() { self.brief.as_ref().and_then(|b| b.margin) } else { self.pre };
        logged.or_else(|| self.recovery.as_ref()?.pre).or_else(|| self.battle.as_ref()?.win.margin)
    }

    /// The opening win chance of Refresh31_s, once it is worked out: the same number as on 开局胜率拆解 (user, 2026-12-23:
    /// "换成 Refresh31_s 的，和卡片一致"). Only of the battle being played: the logs and the history keep `forecast()`.
    pub fn opening_p(&self) -> Option<f64> {
        self.joint.as_ref().filter(|_| self.past.is_none())?.parts.as_ref().filter(|o| o.joint).map(|o| o.p)
    }

    /// The live frame once its weights say something: for the first two minutes they are all 0.
    pub fn weighed(&self) -> Option<&Live> {
        self.frame.as_ref().filter(|f| !self.ended && f.sec.unwrap_or(0.0) >= 120.0)
    }

    /// Keep every other seat fixed. Apply the original ship's odds ratio to the
    /// displayed chance, then remove only this player's adjustment.
    pub(crate) fn sinking_change(&self, f: &Live, w: &ShipWeight) -> f64 {
        let Some(b) = self.battle.as_ref().filter(|b| b.mode == "pvp" && !b.imported && self.past.is_none()) else { return w.dp };
        let Some(base) = f.level_base.filter(|p| *p > 0. && *p < 1.) else { return w.dp };
        let Some(now) = self.joint_p().or(f.p).filter(|p| *p > 0. && *p < 1.) else { return w.dp };
        let team = if w.ally { &b.allies } else { &b.enemies };
        let Some(player) = team.players.iter().find(|p| p.account_id.as_deref().and_then(|s| s.parse::<i64>().ok()) == Some(w.account)) else { return w.dp };
        let delta = player.level_shift().unwrap_or(0.);
        let lost = (base + w.dp).clamp(0., 1.);
        if lost == 0. || lost == 1. { return lost - now; }
        let odds = (lost * (1. - base)) / (base * (1. - lost));
        if !odds.is_finite() || odds <= 0. { return w.dp; }
        radar_core::live::away::moved(now, odds.ln() - delta) - now
    }

    pub(crate) fn priority(&self, f: &Live, ally: bool) -> Vec<ShipWeight> {
        if f.level_base.is_none() || !self.random() || self.past.is_some() {
            return top2(&f.ship_weights, ally).into_iter().cloned().collect();
        }
        let mut ships: Vec<_> = f.ship_weights.iter().filter(|w| w.ally == ally)
            .filter(|w| !f.players.iter().chain(&self.did).any(|p| p.account == w.account && p.sunk.is_some()))
            .filter_map(|w| {
                let dp = self.sinking_change(f, w);
                // Don't recommend a ship with a large effect in the wrong direction.
                (if ally { dp < 0. } else { dp > 0. }).then(|| ShipWeight { dp, ..w.clone() })
            }).collect();
        ships.sort_by(|a,b| b.dp.abs().total_cmp(&a.dp.abs()));
        ships.truncate(2);
        ships
    }

    /// The joint session behind the number on screen: running and with a first live prediction. All of the headline, its
    pub(crate) fn shown_joint(&self) -> Option<&JointDisplay> {
        self.joint.as_ref().filter(|j| self.past.is_none() && j.active && j.display_p.is_some() && !j.curve.is_empty())
    }

    /// The live win chance of the joint model, once it has said one.
    pub fn joint_p(&self) -> Option<f64> {
        self.shown_joint()?.display_p
    }

    /// The win chance on screen; `p()` stays the original model's, for the history and the logs.
    #[cfg(test)]
    pub fn display_p(&self) -> Option<f64> {
        self.joint_p().or_else(|| self.p())
    }

    /// The curve on screen, of the same model as `display_p`.
    pub fn display_curve(&self) -> Vec<(f64, f64)> {
        self.shown_joint().map_or_else(|| self.curve.clone(), JointDisplay::points)
    }

    /// Validate the entire replacement. An explicit empty mini is authoritative.
    pub(crate) fn dual_sink(&self) -> Option<&SinkLists> {
        let b = self.battle.as_ref()?;
        let j = self.joint.as_ref()?;
        let d = j.sink_dual.as_ref()?;
        if self.stalled || self.ended || self.past.is_some() || !self.random() || j.sink_status != "on"
            || j.battle.as_ref()? != &b.id()? || j.viewer? != b.viewer()?.parse::<i64>().ok()?
            || j.lib_id != radar_cli::LIVE_LIBRARY || d.version != 2 || d.rows.len() > 3
            || !(90..=1080).contains(&d.sec) || !d.sec.is_multiple_of(5)
            || !(0.0..=5.0).contains(&(self.frame.as_ref()?.sec?.floor() - f64::from(d.sec))) {
            return None;
        }
        let valid = |r: &SinkRow| {
            let team = if r.side == 0 { &b.allies } else { &b.enemies };
            r.side <= 1 && r.account > 0 && r.probability > 0.5 && r.probability <= 1.
                && team.players.iter().any(|p| p.account_id.as_deref().and_then(|a| a.parse().ok()) == Some(r.account))
        };
        let mut count = [0; 2];
        for (i, r) in d.rows.iter().enumerate() {
            if !valid(r) || d.rows[..i].iter().any(|v| v.account == r.account) { return None; }
            count[r.side as usize] += 1;
        }
        (count[0] <= 2 && count[1] <= 1 && d.mini.as_ref().is_none_or(|r| valid(r) && r.probability >= 0.65)).then_some(d)
    }

    /// 沉没风险's list, empty while it names nobody or the stream stands still; None = this battle has no such warning
    /// (any more). It feeds nothing else.
    pub fn sinking(&self) -> Option<&[SinkRow]> {
        let j = self.joint.as_ref().filter(|_| !self.ended && self.past.is_none() && self.random())?;
        if !matches!(j.sink_status.as_str(), "wait" | "on") { return None; }
        if self.stalled { return Some(&[]); }
        match &j.sink_dual {
            Some(d) if d.version == 2 => Some(self.dual_sink().map_or(&[], |d| d.rows.as_slice())),
            _ => Some(&j.sink_rows),
        }
    }
}

/// 录像回放 (实验): a whole battle from its log, and the second on show.
pub struct Playback {
    pub battle: Battle,
    pub frames: Vec<Frame>,
    /// Every swing of the battle, and the whole curve.
    pub swings: Vec<Swing>,
    pub curve: Vec<(f64, f64)>,
    pub end: f64,
    pub at: f64,
    /// The upcoming turn selected on the post-battle page, until the first manual seek.
    pub preview_turn: Option<u32>,
    /// The replay is missing or unreadable: this is only the saved live-log.
    pub no_replay: bool,
    /// What the joint models said along the way; None = a battle they do not read, all of it is the original model's.
    joint: Option<Replayed>,
}

/// What the backend worked out for a replay (radar-cli `replay_joint`).
#[derive(Deserialize)]
struct Replayed {
    /// By the clock of the frame it came with; its curve only from where it differs from the one before.
    steps: Vec<(f64, JointDisplay)>,
    over: JointDisplay,
    /// Along the joint curve, when that is the one on screen.
    swings: Option<Vec<Swing>>,
}

impl Playback {
    /// From a log as live-log keeps it (the battle on its first line, then the frames) and its swings; it opens at the
    /// start of the battle (the user, 2026-12-28).
    pub fn of_log(log: &[u8], swings: Vec<Swing>) -> Option<Playback> {
        let mut lines = log.split(|b| *b == b'\n');
        let mut first: serde_json::Value = serde_json::from_slice(lines.next()?).ok()?;
        let mut battle: Battle = serde_json::from_value(first.get_mut("battle")?.take()).ok()?;
        battle.settle();
        let frames: Vec<Frame> = lines.filter_map(|l| serde_json::from_slice(l).ok()).collect();
        let curve: Vec<(f64, f64)> = frames.iter().filter_map(|f| Some((f.live.sec?, f.live.p?))).collect();
        let end = frames.iter().filter_map(|f| f.live.sec).fold(0.0, f64::max);
        Some(Playback { battle, frames, swings, curve, end, at: 0.0, preview_turn: None, no_replay: false, joint: None })
    }

    /// With the joint models' numbers as the backend handed them over: the strip then has their curve and swings.
    pub fn with_joint(mut self, joint: serde_json::Value) -> Playback {
        self.joint = serde_json::from_value(joint).ok();
        if let Some(j) = &mut self.joint
            && let Some(swings) = j.swings.take()
        {
            (self.swings, self.curve) = (swings, j.over.points());
        }
        self
    }

    /// The snapshot the window had after the frame at `clock`.
    fn joint_at(&self, clock: f64, ended: bool) -> Option<JointDisplay> {
        let j = self.joint.as_ref()?;
        if ended {
            return Some(j.over.clone());
        }
        let steps = &j.steps[..j.steps.partition_point(|s| s.0 <= clock)];
        let mut now = steps.last()?.1.clone();
        now.curve.clear();
        for (_, step) in steps.iter().filter(|_| now.active) {
            if let Some(first) = step.curve.first() {
                now.curve.truncate(now.curve.partition_point(|c| c.0 < first.0));
                now.curve.extend(&step.curve);
            }
        }
        Some(now)
    }

    /// The battle as the window showed it live at `at`.
    pub fn model(&self) -> Model {
        let mut m = Model { battle: Some(self.battle.clone()), ..Default::default() };
        // a frame without a second (the settled one after the end) is passed only once the whole battle is on show
        self.frames
            .iter()
            .take_while(|f| f.live.sec.is_none_or(|s| s <= self.at) && (!f.live.settled || self.at >= self.end))
            .for_each(|f| m.add(f.clone()));
        m.swings = self.swings.iter().filter(|s| s.to <= self.at).cloned().collect();
        if let Some(mut j) = self.joint_at(m.clock, m.ended) {
            j.important = None;
            m.take_joint(j);
        }
        m
    }

    /// The swing on show: the last one up to `at`.
    pub fn current(&self) -> Option<usize> {
        self.swings.iter().rposition(|s| s.to <= self.at)
    }
}

/// One point per 5 s is enough for a 230px line; the newest one always stays.
pub fn thin(curve: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut last = -5.0;
    let keep = |(i, (sec, _)): &(usize, &(f64, f64))| {
        let keep = *sec >= last + 5.0 || *i == curve.len() - 1;
        if keep {
            last = *sec;
        }
        keep
    };
    curve.iter().enumerate().filter(keep).map(|(_, p)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_hidden_rows_cannot_restore_stale_stats() {
        let team: Team = serde_json::from_value(serde_json::json!({"players":[{
            "name":"Recorder","ship":{"id":"10","kind":"Battleship","name":"Ship"},"status":"hidden",
            "is_self":true,"flags":{"super_boss":true},"score":2400.,"karma":123,
            "seen":{"n":5,"pct":0.1},"hidden_estimate":{"pr":2400.}
        }]})).unwrap();
        let p=&team.players[0];
        assert!(p.is_self && p.status=="hidden" && p.name=="Recorder" && p.ship.name=="Ship");
        assert!(p.score.is_none() && p.karma.is_none() && !p.flags.super_boss && p.estimate.is_none());
    }

    #[test]
    fn traditional_ship_name_switches_between_hant_and_tw() {
        crate::lang::set(Lang::Tw);
        // non-Chinese ships: OpenCC s2t converted names when on, zh_tw English names when off
        assert_eq!(local_ship_name_for("4074714928", true, false), Some("施里芬"));
        assert_eq!(local_ship_name_for("4074714928", false, false), Some("Schlieffen"));
        assert_eq!(local_ship_name_for("4181669616", true, false), Some("維托里奧·維內托"));
        assert_eq!(local_ship_name_for("4181669616", false, false), Some("Vittorio Veneto"));
        assert_eq!(local_ship_name_for("4074714832", true, false), Some("豐後"));
        assert_eq!(local_ship_name_for("4074714832", false, false), Some("Bungo"));
        // Chinese ship: kept in Traditional characters either way
        assert_eq!(local_ship_name_for("4185797840", true, false), Some("瀋陽"));
        assert_eq!(local_ship_name_for("4185797840", false, false), Some("瀋陽"));
        assert!(is_ship_name("維托里奧·維內托"));
        assert_eq!(crate::lang::t("敌方 維托里奧·維內托 血量 80%→10%(刚点亮)"), "敵方 維托里奧·維內托 血量 80%→10%(剛點亮)");
        // one id, two ships: WG's Rodina Golden, Lesta's Nesokrushimy; and a ship only Lesta has, Veles, converted too
        assert_eq!([local_ship_name_for("3340711376", true, false), local_ship_name_for("3340711376", true, true)], [Some("金色故土"), Some("不破")]);
        assert_eq!(local_ship_name_for("3257808336", true, true), Some("維列斯"));
        assert_eq!(local_ship_name_for("3257808336", true, false), None);
        // Lesta's table names only what it names otherwise: the rest is WG's
        assert_eq!(local_ship_name_for("3248404240", true, true), Some("國土")); // Statenland
        crate::lang::set(Lang::Zh);
        assert_eq!([local_ship_name_for("3340711376", true, false), local_ship_name_for("3340711376", true, true)], [Some("金色故土"), Some("不破")]);
    }

    /// An operation has no model: its frames carry no worth for the ships (`radar-cli watch` on an operation replay,
    /// 2026-12-18), and a frame that did not read was no frame, the damage standing still all battle.
    #[test]
    fn a_frame_without_the_ships_worth_still_reads() {
        let line = r#"{"clock":300.5,"live":{"sec":280,"my_team":0,"p":null,"risk":null,"score":[null,null],"own":null,"zone_weights":[],
            "players":[{"account":-3155687842,"band":null,"blame":null,"credit":0,"damage":0,"due":null,"exact":false,"ratio":null,"sunk":null}],
            "ship_weights":[{"account":2000000940,"ally":true,"dp":null,"hp":0.53,"per_bar":null,"seen":true,"ship":3434526416}]}}"#;
        let f: Frame = serde_json::from_str(line).unwrap();
        assert_eq!((f.live.ship_weights[0].dp, f.live.players[0].account), (0.0, -3155687842));
    }

    #[test]
    fn lazy_single_language_ship_tables_and_missing_ids() {
        let tbl = ShipTable::new(r#"{"123":"TestShip"}"#);
        assert!(tbl.map.get().is_none());
        assert_eq!(tbl.get().get("123").map(String::as_str), Some("TestShip"));
        assert!(tbl.map.get().is_some());
        assert_eq!(tbl.get().get("999"), None);

        for (lang, local, expected) in [
            (Lang::Zh, true, Some("丰后")),
            (Lang::Ja, true, Some("豊後")),
            (Lang::Tw, true, Some("豐後")),
            (Lang::Tw, false, Some("Bungo")),
            (Lang::En, true, None),
            (Lang::Zh, false, None),
            (Lang::Ja, false, None),
        ] {
            crate::lang::set(lang);
            assert_eq!(local_ship_name_for("4074714832", local, false), expected);
            assert_eq!(local_ship_name_for("0", local, false), None);
            assert_eq!(local_ship_name_for("0", local, true), None);
            assert!(!is_ship_name("不存在的船"));
        }
        crate::lang::set(Lang::Ja);
        assert!(is_ship_name("五ヶ瀬"));
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn own_lines_rejects_out_of_range_and_non_finite_inputs() {
        let check_finite = |o: &Own, base: Option<f64>| -> (Option<Goal>, f64) {
            let (low, sure) = o.lines(base);
            assert!(sure.is_finite() && sure >= 0.0, "sure={sure}");
            if let Some(Goal::Base(v) | Goal::Even(v) | Goal::Sure(v)) = low {
                assert!(v.is_finite() && v > 0.0, "low={low:?}");
            }
            (low, sure)
        };
        let template = Own { with: 0.6, without: 0.4, target: 100_000.0, dealt: 0.0, division: false, even: Some(152_000.0), sure: Some(260_000.0), credit: 0.0 };
        let logged = (Some(Goal::Even(152_000.0)), 260_000.0);

        for without in [0.0, -0.1, 1.0, 1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for sure_val in [260_000.0, 100_000.0] {
                let o = Own { without, sure: Some(sure_val), ..template.clone() };
                for base in [Some(80_000.0), None] {
                    assert_eq!(check_finite(&o, base), (Some(Goal::Even(152_000.0)), sure_val), "without={without} sure={sure_val} base={base:?}");
                }
            }
        }
        for with in [0.0, -0.1, 1.0, 1.5, f64::NAN, f64::INFINITY] {
            let o = Own { with, ..template.clone() };
            for base in [Some(80_000.0), None] {
                assert_eq!(check_finite(&o, base), logged, "with={with} base={base:?}");
            }
        }
        // worth == None && without < 0.5 must fall back to logged(), not label base as Even(base)
        for o in [
            Own { sure: Some(152_000.0), ..template.clone() },
            Own { sure: Some(100_000.0), ..template.clone() },
            Own { with: 0.75, even: Some(0.0), ..template.clone() },
        ] {
            let expect = o.logged();
            assert_eq!(check_finite(&o, Some(80_000.0)), expect);
        }
        // non-finite or negative sure/even/target never escape logged() or lines()
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let o_sure = Own { sure: Some(bad), ..template.clone() };
            assert_eq!(check_finite(&o_sure, Some(80_000.0)), (Some(Goal::Even(152_000.0)), 0.0), "sure={bad}");
            assert_eq!(o_sure.goal(Some(80_000.0), Some(0.8)), Some(Goal::Even(152_000.0)), "sure={bad} must not claim Done");
            let o_even = Own { even: Some(bad), ..template.clone() };
            assert_eq!(check_finite(&o_even, Some(80_000.0)), (None, 260_000.0), "even={bad}");
            let o_target = Own { without: 0.0, target: bad, ..template.clone() };
            assert_eq!(check_finite(&o_target, Some(80_000.0)), (None, 0.0), "target={bad}");
        }
        assert_eq!(check_finite(&template, Some(f64::MAX)), logged);
        let huge = Own { without: 1e-300, even: Some(1.0), sure: Some(f64::MAX / 4.0), ..template.clone() };
        assert_eq!(check_finite(&huge, Some(80_000.0)), (Some(Goal::Even(1.0)), f64::MAX / 4.0));
        // non-finite chance returns low; non-finite history items do not break or trigger hysteresis
        for bad_p in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(template.goal_with_history(None, [0.75], Some(bad_p)), Some(Goal::Even(152_000.0)));
        }
        assert_eq!(template.goal_with_history(None, [0.75, f64::NAN, f64::INFINITY, 0.74], Some(0.73)), Some(Goal::Done));
        assert_eq!(template.goal_with_history(None, [f64::INFINITY, 0.25], Some(0.25)), Some(Goal::Even(152_000.0)));
        // sure == Some(0.0) in a strong room keeps Done at 75%+ and never produces Sure(0.0)
        let strong = Own { with: 0.9, without: 0.8, target: 0.0, even: Some(0.0), sure: Some(0.0), ..template };
        assert_eq!(strong.goal(None, Some(0.5)), None);
        assert_eq!(strong.goal(None, Some(0.8)), Some(Goal::Done));
        assert_eq!(strong.goal(Some(80_000.0), Some(0.5)), Some(Goal::Sure(96_000.0)));
    }
}
