//! What the server sends and what its rows mean, in Rust: a trimmed copy of `radar-app`'s `battle.rs` (itself
//! ported from the old web UI) for the screens the macOS app shows.
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Deserialize, Clone)]
pub struct Ship {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// 0 for a ship the table does not know.
    #[serde(default)]
    pub tier: u8,
}

#[derive(Deserialize, Clone)]
pub struct Recent {
    pub battles: f64,
    pub win_rate: f64,
    pub avg_damage: f64,
}

#[derive(Deserialize, Clone)]
pub struct Overall {
    pub battles: f64,
    pub win_rate: f64,
    pub pr: Option<f64>,
    pub solo_win_rate: Option<f64>,
    #[serde(default)]
    pub avg_xp: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct ShipStats {
    pub battles: f64,
    pub win_rate: Option<f64>,
    pub avg_damage: Option<f64>,
    pub avg_frags: Option<f64>,
    pub survival: Option<f64>,
    #[serde(default)]
    pub damage_ratio_adj: Option<f64>,
}

/// What is missing is false: battles logged before 2026-12-12 have none of the three new marks.
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Flags {
    pub novice: bool,
    pub reroll: bool,
    pub low_tier_monster: bool,
    pub division_carried: bool,
    pub afk_bot: bool,
}

/// What the local table saw of an account before this battle (radar-core's `seen::Seen`).
#[derive(Deserialize, Clone)]
pub struct Seen {
    pub n: u32,
    /// Mean place by base experience in his team, 0 to 1: small is good.
    pub pct: f64,
    #[serde(default)]
    pub pr: Option<SeenPr>,
}

#[derive(Deserialize, Clone)]
pub struct SeenPr {
    pub estimate: f64,
    pub low: f64,
    pub high: f64,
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
    pub flags: Flags,
    #[serde(default)]
    pub seen: Option<Seen>,
}

#[derive(Deserialize, Clone)]
pub struct Team {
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
    pub allies: Team,
    pub enemies: Team,
    pub win: Win,
    #[serde(default)]
    pub pending: Vec<String>,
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
    /// The win chance (points) that moves if this ship sinks.
    pub dp: f64,
}

/// What a player has done so far: his damage, whether he floats, and whether his numbers are the settled ones.
#[derive(Deserialize, Clone, Default)]
pub struct PlayerNow {
    pub account: i64,
    pub damage: f64,
    #[serde(default)]
    pub exact: bool,
    pub sunk: Option<f64>,
    pub due: Option<f64>,
    pub ratio: Option<f64>,
    pub band: Option<u8>,
}

impl PlayerNow {
    /// Damage dealt so far, with the blows that sank ships counted in once the battle is settled.
    pub fn dealt(&self) -> f64 {
        self.damage
    }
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
            "burst" => ("猛打", wan(Some(self.value))),
            "hot" => ("手热", format!("×{:.1}", self.value)),
            "fire" => ("点火", format!("{:.0} 把", self.value)),
            "tank" => ("抗线", wan(Some(self.value))),
            _ => return None,
        })
    }
}

#[derive(Deserialize, Clone)]
pub struct Own {
    pub with: f64,
    pub without: f64,
    pub target: f64,
    pub dealt: f64,
    pub division: bool,
    #[serde(default)]
    pub even: Option<f64>,
}

#[derive(Deserialize, Clone)]
pub struct Risk {
    pub ours: f64,
    pub theirs: f64,
    pub after: f64,
}

#[derive(Deserialize, Clone)]
pub struct Live {
    pub sec: Option<f64>,
    pub my_team: Option<usize>,
    pub p: Option<f64>,
    pub risk: Option<Risk>,
    pub score: Vec<Option<f64>>,
    #[serde(default)]
    pub players: Vec<PlayerNow>,
    pub own: Option<Own>,
    pub ship_weights: Vec<ShipWeight>,
    /// The most pressing first.
    #[serde(default)]
    pub alerts: Vec<Alert>,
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

/// One item of `/history`: a battle with how it ended; None until the finished replay has it.
#[derive(Deserialize, Clone)]
pub struct Past {
    pub id: String,
    pub battle: Battle,
    pub result: Option<Outcome>,
    pub duration: Option<f64>,
    #[serde(default)]
    pub account: Option<i64>,
}

impl Past {
    /// What was still pending when the battle was logged will never arrive.
    pub fn settled(mut self) -> Past {
        self.battle.pending.clear();
        for p in self.battle.allies.players.iter_mut().chain(&mut self.battle.enemies.players) {
            p.pending.clear();
        }
        self
    }

    /// The recording player, or the first ally when there is none.
    pub fn own(&self) -> Option<&Player> {
        let a = &self.battle.allies.players;
        a.iter().find(|p| p.is_self).or(a.first())
    }
}

impl Player {
    pub fn waits(&self, what: &str) -> bool {
        self.pending.iter().any(|p| p == what)
    }

    /// The player's name as it goes beside a ship's, to tell two of the same ship apart: at most 12 columns, a
    /// Chinese character taking two.
    pub fn short_name(&self) -> String {
        let wide = |c: char| if c >= '\u{2e80}' { 2 } else { 1 };
        if self.name.chars().map(wide).sum::<usize>() <= 12 {
            return self.name.clone();
        }
        let mut room = 11;
        let kept: String = self.name.chars().take_while(|c| room >= wide(*c) && { room -= wide(*c); true }).collect();
        kept + "…"
    }

    /// Game AI bots and likely AFK farming bots alike.
    pub fn is_bot(&self) -> bool {
        self.status == "bot" || self.flags.afk_bot
    }

    /// The ship's name in Chinese when the table has it, else the server's English name.
    pub fn ship_label(&self) -> String {
        zh_ship_name(&self.ship.id).map(str::to_owned).unwrap_or_else(|| self.ship.name.clone())
    }

    /// The one figure shown for a player: DD and CV are judged on win rate, BB and CA on damage.
    pub fn key_figure(&self) -> String {
        match &self.ship_stats {
            Some(s) if s.battles > 0.0 => match self.ship.kind.as_str() {
                "Destroyer" | "AirCarrier" => format!("胜率 {}", pct(s.win_rate, 0)),
                _ => format!("场均 {}", wan(s.avg_damage)),
            },
            _ => "没开过".into(),
        }
    }

    /// What the local table has seen of a hidden profile; None for anyone else or one never seen.
    pub fn seen_text(&self, short: bool) -> Option<String> {
        let s = (self.status == "hidden").then_some(self.seen.as_ref()?)?;
        let (side, p) = if s.pct <= 0.5 { ("前", s.pct) } else { ("后", 1.0 - s.pct) };
        let pct = (p * 100.0).round().max(1.0) as u32;
        let tens = |v: f64| int(Some((v / 10.0).round() * 10.0));
        Some(match (&s.pr, short) {
            (Some(pr), true) => format!("约{}", tens(pr.estimate)),
            (None, true) => format!("见{}局 {side}{pct}%", s.n),
            (Some(pr), false) => format!("预估 PR {}({}–{}) · 见过 {} 局 · 队内经验{side} {pct}%", tens(pr.estimate), tens(pr.low), tens(pr.high), s.n),
            (None, false) => format!("见过 {} 局 · 队内经验{side} {pct}%", s.n),
        })
    }
}

impl Battle {
    pub fn everyone(&self) -> impl Iterator<Item = &Player> {
        self.allies.players.iter().chain(&self.enemies.players)
    }

    pub fn waits(&self, what: &str) -> bool {
        self.pending.iter().any(|p| p == what)
    }

    pub fn player(&self, account: i64) -> Option<&Player> {
        let id = account.to_string();
        self.everyone().find(|p| p.account_id.as_deref() == Some(id.as_str()))
    }

    /// What the history knows the battle by: "13.12.2026 21:58:11" -> "20261213_215811".
    pub fn id(&self) -> Option<String> {
        let d: Vec<&str> = self.date_time.split(['.', ' ', ':']).collect();
        (d.len() == 6).then(|| format!("{}{}{}_{}{}{}", d[2], d[1], d[0], d[3], d[4], d[5]))
    }

    /// The recording player, or the first ally when there is none.
    pub fn own(&self) -> Option<&Player> {
        let a = &self.allies.players;
        a.iter().find(|p| p.is_self).or(a.first())
    }
}

/// The Chinese name of a ship id, from the game's zh_sg language pack.
pub fn zh_ship_name(id: &str) -> Option<&'static str> {
    static NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| serde_json::from_str(include_str!("../../../ui/fixtures/ship-names-zh.json")).unwrap_or_default());
    NAMES.get(id).map(String::as_str)
}

/// The map name in Chinese when the table has it, else the name as plain words.
pub fn map_name(map: &str) -> String {
    static NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| serde_json::from_str(include_str!("../../../ui/fixtures/map-names-zh.json")).unwrap_or_default());
    let plain = || map.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('_').replace('_', " ");
    NAMES.get(&map.to_lowercase()).cloned().unwrap_or_else(plain)
}

pub fn kind_zh(kind: &str) -> &str {
    KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| k.1)
}

/// In the order the page lists them.
const KINDS: [(&str, &str); 6] = [("AirCarrier", "航母"), ("Battleship", "战列"), ("Cruiser", "巡洋"), ("Destroyer", "驱逐"), ("Submarine", "潜艇"), ("Unknown", "未知")];

pub fn roman(tier: u8) -> &'static str {
    ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "★"].get(usize::from(tier)).copied().unwrap_or("")
}

// ---------- numbers as text ----------

fn or_dash(v: Option<f64>, f: impl Fn(f64) -> String) -> String {
    v.map_or_else(|| "–".into(), f)
}

pub fn int(v: Option<f64>) -> String {
    or_dash(v, |x| format!("{}", x.round() as i64))
}

pub fn pct(v: Option<f64>, digits: usize) -> String {
    or_dash(v, |x| format!("{:.digits$}%", x))
}

/// Damage and the like in 万 (ten thousands): `7.4万`, `12.3万`.
pub fn wan(v: Option<f64>) -> String {
    or_dash(v, |x| if x.abs() >= 10_000.0 { format!("{:.1}万", x / 10_000.0) } else { format!("{}", x.round() as i64) })
}

pub fn chance(p: Option<f64>) -> String {
    or_dash(p, |x| format!("{:.0}%", x * 100.0))
}

/// Percentage points, signed.
pub fn pp(d: f64, digits: usize) -> String {
    // ASCII minus: the Unicode minus is not in the Chinese faces, and a fallback glyph sits at a different height
    format!("{}{:.digits$}%", if d < 0.0 { "-" } else { "+" }, (d * 100.0).abs())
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

/// A win chance in words, eleven bands: 45-55 even, then to 60, 70, 80 and 90 on either side, settled beyond.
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
        _ => word("胜局已定", "败局已定"),
    }
}

/// The enemy's rated humans, strongest first.
fn rated(t: &Team) -> Vec<&Player> {
    let mut v: Vec<_> = t.players.iter().filter(|p| p.score.is_some() && !p.is_bot()).collect();
    v.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
    v
}

/// Top and bottom of the enemy's rated humans, which never overlap: the top takes at most half of them.
pub fn threats_and_soft(b: &Battle) -> (Vec<&Player>, Vec<&Player>) {
    let e = rated(&b.enemies);
    let top = e.len().div_ceil(2).min(3);
    (e[..top].to_vec(), e[top..].iter().rev().take(2).copied().collect())
}

/// Average score per ship class, ours and theirs, for the classes in this battle.
pub fn classes(b: &Battle) -> Vec<(&'static str, Option<f64>, Option<f64>)> {
    let mean = |t: &Team, kind: &str| {
        let v: Vec<f64> = rated(t).iter().filter(|p| p.ship.kind == kind).filter_map(|p| p.score).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    KINDS.iter().filter(|k| b.everyone().any(|p| p.ship.kind == k.0)).map(|k| (k.1, mean(&b.allies, k.0), mean(&b.enemies, k.0))).collect()
}

/// The ships of one side whose sinking would move our win chance most.
pub fn top2(weights: &[ShipWeight], ally: bool) -> Vec<&ShipWeight> {
    let mut v: Vec<_> = weights.iter().filter(|w| w.ally == ally).collect();
    v.sort_by(|a, b| b.dp.abs().total_cmp(&a.dp.abs()));
    v.truncate(2);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Battle {
        serde_json::from_str(include_str!("../../../ui/fixtures/battle-with-win.json")).unwrap()
    }

    #[test]
    fn the_battle_fixture_parses() {
        let b = fixture();
        assert_eq!(b.allies.players.len() + b.enemies.players.len(), 12);
        assert_eq!(b.date_time, "10.12.2026 06:47:16");
        assert_eq!(b.id().as_deref(), Some("20261210_064716"));
        assert!(b.win.margin.is_some());
        let (threats, soft) = threats_and_soft(&b);
        assert!(!threats.is_empty() && !soft.is_empty());
        assert!(!classes(&b).is_empty());
        assert!(b.everyone().any(|p| zh_ship_name(&p.ship.id).is_some()));
        let p = b.own().unwrap();
        assert!(!p.ship_label().is_empty());
        assert!(!p.short_name().is_empty());
        assert!(!p.key_figure().is_empty());
    }

    #[test]
    fn the_live_fixture_parses() {
        let text = include_str!("../../../ui/fixtures/live-watch-sample.jsonl");
        let frames: Vec<Frame> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        assert!(frames.len() > 10, "{}", frames.len());
        assert!(frames.iter().any(|f| f.live.p.is_some()));
        let last = frames.last().unwrap();
        assert!(!last.live.ship_weights.is_empty());
        assert!(!top2(&last.live.ship_weights, false).is_empty());
    }

    #[test]
    fn numbers_and_words() {
        assert_eq!(wan(Some(74_000.0)), "7.4万");
        assert_eq!(wan(Some(950.0)), "950");
        assert_eq!(wan(None), "–");
        assert_eq!(pct(Some(54.24), 1), "54.2%");
        assert_eq!(chance(Some(0.427)), "43%");
        assert_eq!(mmss(125.0), "2:05");
        assert_eq!(pp(0.0123, 1), "+1.2%");
        assert_eq!(pp(-0.0123, 1), "-1.2%");
        assert_eq!(lean(Some(0.5)), "0%");
        assert_eq!(lean(Some(0.523)), "+5%");
        assert_eq!(verdict(None), ("暂无预判", Side::Even));
        assert_eq!(verdict(Some(0.5)), ("胶着", Side::Even));
        assert_eq!(verdict(Some(0.42)), ("微劣", Side::Enemy));
        assert_eq!(verdict(Some(0.95)), ("胜局已定", Side::Ally));
        assert_eq!(kind_zh("Battleship"), "战列");
        assert_eq!(roman(10), "X");
        assert_eq!(map_name("42_Neighbors"), map_name("42_neighbors"));
    }
}
