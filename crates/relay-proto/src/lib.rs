pub mod check;
pub mod vortex;

pub use radar_model_sys::{ClanInfo, DeepStats, PlayerClan};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One kind of battles' totals, as both vortex and the public API give them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combat {
    pub battles: u64,
    pub wins: u64,
    pub damage: u64,
    pub frags: u64,
    pub survived: u64,
}

/// Every ship's random battles, by ship id; ships never played are left out.
pub type Ships = HashMap<String, Combat>;

/// Cumulative `pvp.original_exp` by ship in the same snapshot. A missing key means unknown.
pub type ShipBaseXp = HashMap<String, u64>;

/// The XP extension is optional even on a mixed or damaged row. Keep the old
/// counters usable, including other players in the same cache file or reply.
pub fn read_ship_base_xp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ShipBaseXp, D::Error> {
    let serde_json::Value::Object(values) = serde_json::Value::deserialize(d)? else {
        return Ok(ShipBaseXp::new());
    };
    Ok(values.into_iter().filter_map(|(id, v)| v.as_u64().map(|xp| (id, xp))).collect())
}

fn read_delta_base_xp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_u64())
}

/// What the cache keeps of vortex `/{id}/`. A hidden profile is only the flag.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub hidden: bool,
    pub pvp: Combat,
    pub solo: Combat,
    pub karma: Option<i64>,
    /// `pvp.original_exp`: base experience, without the premium bonus.
    pub base_xp: Option<u64>,
    pub deep: Option<DeepStats>,
    /// `statistics.basic.last_battle_time` (Unix seconds): where Yuyuko's daily batch and our snapshots meet.
    #[serde(default)]
    pub last_battle: Option<u64>,
}

/// The regions the cache serves, by their wire name; the index is the region byte of every stored key (asia stays 0,
/// as before the other four came, 2026-12-19).
pub const REGIONS: [&str; 5] = ["asia", "eu", "na", "ru", "cn"];

pub fn region_code(region: &str) -> Option<u8> {
    REGIONS.iter().position(|r| *r == region).map(|i| i as u8)
}

/// WG realms which can face each other in clan battles.
pub fn wg_realm(id: u64) -> Option<&'static str> {
    match id {
        500_000_000..=999_999_999 => Some("eu"),
        1_000_000_000..=1_999_999_999 => Some("na"),
        2_000_000_000..=6_999_999_999 => Some("asia"),
        _ => None,
    }
}

/// One player's stats: vortex `/{id}/` and `/{id}/ships/pvp/` (no ships when hidden).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub account: Account,
    pub ships: Ships,
    #[serde(default, skip_serializing_if = "ShipBaseXp::is_empty", deserialize_with = "read_ship_base_xp")]
    pub ship_base_xp: ShipBaseXp,
}

/// How long a record counts as up to date, in seconds (user, 2026-12-17: vortex 20 minutes, 2026-12-18 an hour: "vortex的
/// 鲜活度增加一些"; clans 3 days). The deep stats come in the same vortex answer as the account, so they are as fresh as
/// it is. The client has its own copy of this in its build: a client from before takes 20–60 minute rows as shown only.
pub const STATS_FRESH: u64 = 60 * 60;
pub const CLAN_FRESH: u64 = 3 * 86_400;
pub const LADDER_FRESH: u64 = 3 * 86_400;
/// Older than fresh but younger than this: shown at once while the client fetches the player itself (the local
pub const SHOWN: u64 = 7 * 86_400;
/// How long a record is kept and shown on lookups, per region (China stays 14 days).
pub fn shown_for(region: u8) -> u64 {
    if Some(region) == region_code("cn") { 14 * 86_400 } else { SHOWN }
}
/// The most ids of each kind one lookup may ask for.
pub const MOST_IDS: usize = 64;
/// How long the client waits for the cache before fetching directly anyway; a late answer only brings its upload ticket.
/// 700 (user, 2026-12-18: "先放宽到700ms，也不慢"): from China the whole round trip to Singapore is 0.6-0.7 s.
pub const HEDGE_MS: u64 = 700;
/// A streamed lookup whose `Received` came within `HEDGE_MS`: the server is looking, so the client waits for its answer
/// up to this long from the start before fetching itself (user, 2026-12-19: the server first answers 收到, then the
/// cached ones packed in one go).
pub const HEARD_MS: u64 = 3_000;
/// At most one verification task per client per this many seconds.
pub const TASK_GAP: u64 = 60;
/// Minimum interval between urgent requests from the same key: 15 minutes (4 an hour at most).
pub const URGENT_WINDOW: u64 = 15 * 60;
/// Shorter urgent window for Lesta (`ru`), where Singapore proxies initial fetches (`ru_assist`).
pub const URGENT_WINDOW_RU: u64 = 2 * 60;

pub fn urgent_window(region: &str) -> u64 {
    if region == "ru" { URGENT_WINDOW_RU } else { URGENT_WINDOW }
}
/// How long `POST /v1/urgent` waits for a worker (or the server itself) to answer before returning what arrived.
pub const URGENT_WAIT_SECS: u64 = 20;

/// `POST /v1/lookup`: what one battle needs. Ids not asked for get no answer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lookup {
    /// Opt in to bounded random-battle mode totals. Never send the current ships or team assignments.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ship_modes: bool,
    /// Local seat from the live roster. Omitted for non-battle lookups and ambiguous identities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "recording_seat")]
    pub pov: Option<RecordingSeat>,
    /// One of `REGIONS`.
    pub region: String,
    /// Stats: account and ships.
    pub accounts: Vec<u64>,
    /// Clan membership.
    pub clans_of: Vec<u64>,
    /// Clan ladder info, by clan id.
    pub ladders: Vec<u64>,
    /// The client takes verification tasks (the setting is on).
    pub help: bool,
    #[serde(default)]
    pub recent: Vec<u64>,
    /// How many verification tasks this client takes at once (with `help`), done straight away with its own battle's
    /// lookups. 0 (a client from before): one in `Answer::task`, done between battles.
    #[serde(default)]
    pub most_tasks: u8,
    /// How many players this client pulls in full for the cache (with `help`), once its own battle's lookups are done
    #[serde(default)]
    pub most_pulls: u8,
    /// Answer as NDJSON: a `Received` line at once, then the `Answer` line. Off (a client from before): one JSON.
    #[serde(default)]
    pub stream: bool,
    /// Other regions whose verification tasks this client takes too (with `help`), each looked up on that region's
    /// vortex, and whose players it pulls (`Answer::pulls_of`). Empty (a client from before): `region`'s only. Which
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

/// The first line of a streamed lookup: the server has the list and is looking.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Received {
    /// How many ids of each kind it took.
    pub n: usize,
}

/// One account's totals at two of the cache's daily snapshots, the older taken from the newer: what it played between
/// `from` and `to` (Unix seconds of the two fetches). Only checked records are snapshotted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub from: u64,
    pub to: u64,
    pub pvp: Combat,
    pub solo: Combat,
    pub base_xp: Option<u64>,
    /// Counters only (two- and three-man divisions, scouting, potential damage, caps, hits, ranked, clan battles);
    /// `created_at` is the account's.
    pub deep: Option<DeepStats>,
    /// The ships played meanwhile.
    pub ships: Ships,
}

/// An account's last week and month, each over the snapshots nearest to it; none where there is no older snapshot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recents {
    pub id: u64,
    pub week: Option<Recent>,
    pub month: Option<Recent>,
}

/// `GET /v1/top?region=asia`: one of the accounts with the best solo win rate over the last month, made once a day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Top {
    pub id: u64,
    pub battles: u64,
    pub wins: u64,
}

/// A cached record: how old it is, and whether it has been checked. An untrusted one is only shown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hit<T> {
    pub id: u64,
    /// Seconds since it was fetched upstream: the client keeps this, not its own clock, so a record never lives
    /// longer than here.
    pub age: u64,
    pub trusted: bool,
    pub data: T,
}

impl<T> Hit<T> {
    /// Up to date and checked: the client need not fetch it.
    pub fn fresh(&self, ttl: u64) -> bool {
        self.trusted && self.age <= ttl
    }
}

/// Only the class of the current ship. The actual ship, local results and history stay on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShipClass {
    Bb,
    Ca,
    Cv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingSeat {
    pub id: u64,
    pub class: ShipClass,
}

/// Account -> (ship, mode index 0/1/2 = solo/div2/div3, battles, wins, damage).
/// No ranked data, per-match history, or observations of other accounts.
pub type ShipModeTotals = HashMap<u64, Vec<(u32, u8, u64, u64, u64)>>;
pub const MODE_SHIPS_PER_ACCOUNT: usize = 64;

/// Players of `region`, not the lookup's, to fetch in full there and upload with `ticket`, which is theirs alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pulls {
    pub region: String,
    pub ticket: String,
    pub ids: Vec<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub ship_modes: ShipModeTotals,
    /// Restricted to the recording player's own hidden account. Never a roster-wide list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_prior: Option<u16>,
    pub accounts: Vec<Hit<Stats>>,
    /// `clan_id` None = in no clan.
    pub clans_of: Vec<Hit<PlayerClan>>,
    pub ladders: Vec<Hit<ClanInfo>>,
    /// Lets the client upload what it fetches itself, for the ids the cache had nothing fresh for.
    pub ticket: Option<String>,
    /// One account to look up and report, when the client is idle (for a client that sent `most_tasks: 0`).
    pub task: Option<Task>,
    /// Up to `Lookup::most_tasks` accounts to look up and report now (`task` stays None then).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<Task>,
    /// Up to `Lookup::most_pulls` players of nobody's battle to fetch in full and upload with `ticket`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<u64>,
    /// The same of another region, one of `Lookup::also`, for a client that has none of its own region's to pull.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulls_of: Option<Pulls>,
    /// For the ids of `Lookup::recent` the cache has two snapshots of.
    #[serde(default)]
    pub recent: Vec<Recents>,
    /// The newest release's version, as the release step put it on the server: a hint to look for an update now, which
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    /// Ids of `Lookup::accounts` the cache has nothing for: the client fetches them itself and uploads them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub none: Vec<u64>,
    /// Ids of `Lookup::recent` the cache has no week for: the client asks Yuyuko itself and uploads its answer
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_none: Vec<u64>,
    /// Ids of `Lookup::recent` Yuyuko was lately found to have no week for (not tracked, hidden, or only a career): the
    /// client does not ask it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_empty: Vec<u64>,
    /// Region byte of the lookup that produced this answer (client-side only, never sent on the wire).
    #[serde(skip)]
    pub region: Option<u8>,
}

impl Answer {
    /// Scope after proxy replacements too: an updated hidden hit must drop every mode.
    pub fn scope_ship_modes(&mut self, requested: &[u64], region: u8) {
        self.ship_modes.retain(|id, rows| {
            if !requested.contains(id) || rows.len() > MODE_SHIPS_PER_ACCOUNT * 3 {
                return false;
            }
            let mut hits = self.accounts.iter().filter(|hit| hit.id == *id);
            let Some(hit) = hits.next() else { return false };
            if hits.next().is_some() || !hit.trusted || hit.data.account.hidden || hit.age > shown_for(region) {
                return false;
            }
            rows.retain(|&(ship, mode, battles, wins, damage)| {
                ship > 0 && mode < 3 && battles > 0 && wins <= battles
                    && hit.data.ships.get(&ship.to_string()).is_some_and(|total| {
                        battles <= total.battles && wins <= total.wins && damage <= total.damage
                            && battles - wins <= total.battles.saturating_sub(total.wins)
                    })
            });
            !rows.is_empty()
        });
    }

    /// Apply the same scope at both ends, even if the other side is on an older version. The record's age does not matter:
    /// a battle asks once, and the client uses the estimate only while the account's row in the lineup is a hidden one.
    pub fn scope_self_prior(&mut self, region: &str, requested: &[u64], pov: Option<RecordingSeat>) {
        self.self_prior = self.self_prior.filter(|pr| {
            (1..=3000).contains(pr) && pov.is_some_and(|seat| {
                wg_realm(seat.id) == Some(region) && requested.contains(&seat.id)
                    && self.accounts.iter().any(|h| h.id == seat.id && h.trusted && h.data.account.hidden)
            })
        });
    }
}

pub const YUYUKO_DAYS: usize = 10;
pub const YUYUKO_SHIPS: usize = 300;

/// Bound the input before expanding each row into five modes. Invalid 200s stay unreadable.
pub fn yuyuko_slim(v: &serde_json::Value) -> serde_json::Value {
    use serde_json::{json, Value};
    fn number(n: &Value) -> Option<Option<u64>> {
        if n.is_null() { Some(None) } else { n.as_u64().map(Some) }
    }
    fn info(b: &Value) -> Option<Value> {
        let i = &b["battleInfo"];
        Some(json!({"battleInfo": {"battle": number(&i["battle"])?, "wins": number(&i["wins"])?,
            "damageDealt": number(&i["damageDealt"])?, "survived": number(&i["survived"])?},
            "fragsInfo": {"frags": number(&b["fragsInfo"]["frags"])?}, "lastBattleTime": number(&b["lastBattleTime"])?}))
    }
    let slim = || {
        let list = v["data"]["recentInfo"].as_array().filter(|l| l.len() <= YUYUKO_DAYS)?;
        let mut left = YUYUKO_SHIPS;
        let mut days = Vec::with_capacity(list.len());
        for r in list {
            let mut types = serde_json::Map::new();
            for t in ["PVP", "PVP_SOLO", "PVP_DIV2", "PVP_DIV3", "RANK_SOLO"] {
                types.insert(t.to_owned(), json!({"battleInfo":info(&r["battleTypeInfoList"][t]["battleInfo"])?}));
            }
            let mut ships = Vec::new();
            if !r["shipInfoBattleList"].is_null() {
                let rows = r["shipInfoBattleList"].as_array()?;
                left = left.checked_sub(rows.len())?;
                for s in rows {
                    let b = &s["typeInfo"]["PVP"]["battleInfo"];
                    if number(&b["battleInfo"]["battle"])?.unwrap_or(0) > 0 {
                        ships.push(json!({"shipInfo":{"shipId":s["shipInfo"]["shipId"].as_u64()?},"typeInfo":{"PVP":{"battleInfo":info(b)?}}}));
                    }
                }
            }
            days.push(json!({"recordTime":r["recordTime"].as_u64()?, "battleTypeInfoList":types, "shipInfoBattleList":ships}));
        }
        Some(json!({"code":200,"data":{"recentInfo":days}}))
    };
    let code = v["code"].as_u64();
    if code == Some(200) {
        if let Some(answer) = slim() {
            return answer;
        }
    }
    json!({"code":code})
}

/// Decompressed limit on the existing relay /v1/upload route (including older relays).
pub const MAX_UPLOAD_BYTES: usize = 2 << 20;
/// Decompressed lookup / urgent budget, including both lines on streamed lookups.
pub const MAX_ANSWER_BYTES: usize = 8 << 20;

/// `POST /v1/upload`: what the client fetched for a ticket's ids, straight from vortex.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Upload {
    pub ticket: String,
    pub stats: Vec<(u64, Stats)>,
    pub clans_of: Vec<(u64, PlayerClan)>,
    /// Players who played only the battle's ship since the cache's record: the account and that one ship, merged into
    /// the record server-side (`check::merge_single_ship`). Each id is in `stats` or here, not both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deltas: Vec<ShipDelta>,
    /// Yuyuko's answers for the ticket's `Answer::recent_none` ids, as `yuyuko_slim` leaves them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub yuyuko: Vec<(u64, serde_json::Value)>,
}

/// The account as vortex gives it now and one ship's totals (`/{id}/ships/{ship}/pvp/`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShipDelta {
    pub id: u64,
    pub account: Account,
    /// None for a hidden profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship: Option<(String, Combat)>,
    /// Only for the ship above, not the account or other ships in the base.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "read_delta_base_xp")]
    pub ship_base_xp: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    /// vortex `/{id}/`
    Stats,
    /// vortex `/{id}/clans/`
    Clan,
}

/// Look this account up and say what vortex answers. Nothing else is told: the verifier cannot copy an answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub region: String,
    pub account: u64,
    pub what: What,
}

/// What a verifier found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Found {
    Stats(Account),
    /// The clan id; None = in no clan. Kept for wire compatibility with older clients.
    Clan(Option<u64>),
    /// Full clan membership (`clan_id`, `tag`, `role`, `joined_at`).
    ClanFull(PlayerClan),
    /// Vortex says there is no such account (404).
    Gone,
    /// The lookup failed: the task goes to someone else.
    Failed,
}

/// `POST /v1/report`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub task: u64,
    pub found: Found,
}

/// `GET /v1/challenge`: a registration's proof of work.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Challenge {
    pub seed: String,
    pub bits: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Beat {
    /// The game's server (`asia`, `eu`, `na`, `ru`, `cn`), only where the user lets it go.
    pub region: Option<String>,
    /// The app's version (`0.1.12`), to see who has not updated; none from the builds before it.
    #[serde(default)]
    pub version: Option<String>,
    /// The window's language (`zh`, `tw`, `en`, `ja`); none from the builds before it.
    #[serde(default)]
    pub lang: Option<String>,
    /// How the calls to this server went since the last beat taken, one entry a kind; none from the builds before it.
    #[serde(default)]
    pub calls: Vec<CallTally>,
}

/// The kinds of call a `CallTally` may name.
pub const CALL_KINDS: [&str; 6] = ["lookup", "urgent", "upload", "battle", "pack", "beat"];
/// The most calls of a kind one tally may count, and the longest time it may name: past these it is not taken.
pub const MOST_CALLS: u32 = 100_000;
pub const MOST_CALL_MS: u32 = 600_000;

/// One kind of call to the server over the hour before a beat, timed by the client from the start to the end (the key,
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CallTally {
    /// One of `CALL_KINDS`.
    pub kind: String,
    pub calls: u32,
    /// Lookups that took longer than `HEDGE_MS`, so the battle went on without them; 0 for the other kinds.
    pub late: u32,
    /// Ran out of time: connecting, the answer, or the call's own deadline.
    pub timed_out: u32,
    /// Could not connect, or broke off for another reason.
    pub failed: u32,
    /// The server answered with something else than what was asked (an HTTP error, 429 among them).
    pub refused: u32,
    pub p50_ms: u32,
    pub p90_ms: u32,
    pub max_ms: u32,
}

impl CallTally {
    /// A tally the server may take: a kind it knows, counts that add up, times in order and in range.
    pub fn sound(&self) -> bool {
        CALL_KINDS.contains(&self.kind.as_str())
            && (1..=MOST_CALLS).contains(&self.calls)
            && [self.late, self.timed_out.saturating_add(self.failed).saturating_add(self.refused)].iter().all(|n| *n <= self.calls)
            && self.p50_ms <= self.p90_ms
            && self.p90_ms <= self.max_ms
            && self.max_ms <= MOST_CALL_MS
    }
}

/// 「防伪造」). Answered 204.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Register {
    /// The roster fingerprint and the start in UTC minutes, as the pack's upload will name them.
    pub battle: String,
    pub start: u64,
    /// `pvp`, `ranked`, `clan` or `pve`.
    pub mode: String,
    pub region: String,
    /// The uploader's own account.
    pub account: u64,
    /// Everyone's (account, ship id); 0 where unknown.
    pub roster: Vec<(u64, u64)>,
}

/// `Register` as sent by a client that reads the answer (`Registered`): with the accounts whose stats are hidden. One
/// from before sends none and is answered 204 as ever.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Starting {
    #[serde(flatten)]
    pub register: Register,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Vec<u64>>,
}

/// What `POST /v1/battle` answers a client that sent `hidden`, when there is something to say (else 204).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Registered {
    /// For each of the roster, in its order: what he adds to his own side's win chance beyond what the models know of
    /// him, in steps of `BIAS_STEP` log odds, `BIAS_MOST` at most either way (four bits). 0 for the one who asks.
    pub bias: Vec<i8>,
}

pub const BIAS_STEP: f64 = 0.04;
pub const BIAS_MOST: i8 = 7;

impl Registered {
    /// `bias` in log odds, for a roster of `n`: None when it is not of that many.
    pub fn each(&self, n: usize) -> Option<Vec<f64>> {
        (self.bias.len() == n).then(|| self.bias.iter().map(|b| f64::from((*b).clamp(-BIAS_MOST, BIAS_MOST)) * BIAS_STEP).collect())
    }
}

/// known already, 404 not registered by this key, 400 not a battle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settled {
    /// As in `Register`.
    pub battle: String,
    pub start: u64,
    pub region: String,
    /// The game's own number of the battle, the same for everyone in it.
    pub arena: u64,
    /// When it started by the game's clock, unix seconds.
    pub at: u64,
    /// The team that won, 0 or 1.
    pub won: u8,
    pub players: Vec<SettledSeat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettledSeat {
    pub id: u64,
    pub team: u8,
    pub ship: u64,
    /// The ship's class as the game names it (`Cruiser`), and its tier.
    pub kind: String,
    pub tier: u8,
    /// The division's number in this battle, 0 for none.
    pub div: u32,
    /// Base experience.
    pub xp: f64,
    /// None where the results do not say (Lesta, everyone but the recorder).
    pub dmg: Option<u32>,
    pub kills: u8,
    pub alive: bool,
    /// The public record the battle was entered with, in the order of `RECORD`; None when hidden or not known, and always
    /// from a client: only what comes out of the sealed packs is taken.
    pub rec: Option<[Option<f64>; 8]>,
}

/// `SettledSeat::rec`: the names these have in the battle log's model inputs; `logb` is ln(1 + battles).
pub const RECORD: [&str; 8] = ["wr", "wr_raw", "dmg_ratio", "frags_ratio", "survival_rate", "logb", "solo_wr", "band_wr"];

/// `POST /v1/hello`: the nonce that solves the challenge; the answer is the client's key, `Authorization: Bearer <key>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub seed: String,
    pub nonce: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Welcome {
    pub key: String,
}

/// A referee's task (`GET /v1/referee/next`): the same as a verifier's, done by a machine of the author's.
/// It sends back vortex's raw answer (`RefereeReport`), which the server reads itself.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RefereeReport {
    pub task: u64,
    /// The HTTP status vortex answered with; 0 = no answer.
    pub status: u16,
    #[serde(default)]
    pub body: serde_json::Value,
    /// True when the referee declined the task without asking vortex (e.g. that region began resting mid-hold).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub declined: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// `https://<ip>:<port>`, tried in order.
    pub urls: Vec<String>,
    /// PEM of the only CA the client trusts for it.
    pub ca: String,
    /// Unix seconds; the newest signed file wins.
    pub issued: u64,
    /// so the system's roots count too, beside `ca`.
    #[serde(default)]
    pub public: bool,
}

/// One player whose local lookup failed (`POST /v1/urgent`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UrgentPlayer {
    /// Known account id; None when the client only has the player name (e.g. `Status::NotFound`).
    #[serde(default)]
    pub id: Option<u64>,
    /// Player name when `id` is unknown (or for resolving `NotFound`).
    #[serde(default)]
    pub name: Option<String>,
    /// Short failure reason from the client (`timeout`, `connect`, `not_found`, `http_502`, ...).
    pub reason: String,
}

/// `POST /v1/urgent`: ask the shared cache (or a worker) to fetch players the client could not reach.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UrgentRequest {
    pub region: String,
    pub players: Vec<UrgentPlayer>,
}

/// `POST /v1/urgent` 200 answer: records found in the cache or fetched by a worker, plus resolved `name -> id` pairs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrgentAnswer {
    /// True when the region is not served by the cache today (request still logged, nothing fetched).
    #[serde(default)]
    pub unsupported: bool,
    #[serde(default)]
    pub accounts: Vec<Hit<Stats>>,
    /// Lower-cased player names resolved server-side to account ids (when the request carried names without ids).
    #[serde(default)]
    pub names: HashMap<String, u64>,
}

/// `POST /v1/urgent` 429 answer: caller is inside the 15-minute window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UrgentLimit {
    pub retry_after: u64,
}

/// Leading zero bits of `sha256(seed ":" nonce)` a registration has to reach.
pub fn pow_ok(seed: &str, nonce: u64, bits: u32) -> bool {
    let digest = ring::digest::digest(&ring::digest::SHA256, format!("{seed}:{nonce}").as_bytes());
    let mut zeros = 0;
    for b in digest.as_ref() {
        zeros += b.leading_zeros();
        if *b != 0 {
            break;
        }
    }
    zeros >= bits
}

/// The client's side of `pow_ok`.
/// From a random start: the server takes each (seed, nonce) once, so installs asking in the same hour must not all
/// find the same first one.
pub fn pow_solve(seed: &str, bits: u32) -> u64 {
    let mut start = [0u8; 8];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut start).expect("the system's randomness");
    let start = u64::from_le_bytes(start) >> 1;
    (start..).find(|n| pow_ok(seed, *n, bits)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_of_work() {
        let n = pow_solve("abc", 12);
        assert!(pow_ok("abc", n, 12) && !pow_ok("abd", n, 30));
        // two installs of the same hour find different nonces
        assert_ne!(n, pow_solve("abc", 12));
    }

    #[test]
    fn what_is_said_of_each_is_of_the_whole_roster_and_bounded() {
        let r: Registered = serde_json::from_str(r#"{"bias":[0,3,-7,100]}"#).unwrap();
        assert_eq!(r.each(4), Some(vec![0.0, 0.12, -0.28, 0.28]));
        assert_eq!(r.each(24), None, "not whose they are");
    }

    /// A lookup that offers no other region is what a client from before sent, and one from before reads as offering
    /// none: either side may be the older.
    #[test]
    fn a_lookup_that_takes_no_other_regions_tasks_is_as_before() {
        let mut q = Lookup { accounts: vec![7], region: "asia".into(), help: true, ..Default::default() };
        let before = serde_json::to_value(&q).unwrap();
        assert!(before.get("also").is_none());
        assert!(serde_json::from_value::<Lookup>(before).unwrap().also.is_empty());
        q.also = vec!["cn".into()];
        assert_eq!(serde_json::to_value(&q).unwrap()["also"], serde_json::json!(["cn"]));
    }

    #[test]
    fn ship_modes_omit_legacy_fields_and_recheck_visibility_after_proxy_replacement() {
        let mut q = Lookup { accounts: vec![7], region: "asia".into(), ..Default::default() };
        let legacy = serde_json::to_value(&q).unwrap();
        assert!(legacy.get("ship_modes").is_none());
        assert!(!serde_json::from_value::<Lookup>(legacy).unwrap().ship_modes);
        q.ship_modes = true;
        assert_eq!(serde_json::to_value(&q).unwrap()["ship_modes"], true);
        let old = serde_json::to_value(Answer::default()).unwrap();
        assert!(old.get("ship_modes").is_none());
        let mut a = serde_json::from_value::<Answer>(old).unwrap();
        let mut data = Stats::default();
        data.ships.insert("123".into(), Combat { battles: 5, wins: 3, damage: 9000, ..Default::default() });
        a.accounts.push(Hit { id: 7, age: 0, trusted: true, data });
        let rows = [(7, vec![(123,0,4,2,8000), (123,1,5,0,3000), (123,3,1,0,3), (456,2,1,1,8)])];
        a.ship_modes = rows.clone().into();
        a.scope_ship_modes(&q.accounts, 0);
        assert_eq!(a.ship_modes[&7], vec![(123,0,4,2,8000)]);
        a.accounts[0].data.account.hidden = true;
        a.scope_ship_modes(&q.accounts, 0);
        assert!(a.ship_modes.is_empty());
        a.accounts[0].data.account.hidden = false;
        a.ship_modes = rows.into();
        a.scope_ship_modes(&[8], 0);
        assert!(a.ship_modes.is_empty());
    }

    #[test]
    fn hidden_prior_requires_the_requested_trusted_account_and_region() {
        let id = 900_000_001;
        let mut data = Stats::default();
        data.account.hidden = true;
        let mut a = Answer {
            accounts: vec![Hit { id, age: 0, trusted: false, data }],
            self_prior: Some(2400),
            ..Default::default()
        };
        let seat = |id| RecordingSeat { id, class: ShipClass::Bb };
        let scoped = |a: &Answer, region, ids: &[u64]| {
            let mut result = a.clone();
            result.scope_self_prior(region, ids, Some(seat(id)));
            usize::from(result.self_prior.is_some())
        };
        assert_eq!(scoped(&a, "eu", &[id]), 0);
        a.accounts[0].trusted = true;
        assert_eq!(scoped(&a, "na", &[id]), 0);
        assert_eq!(scoped(&a, "eu", &[id + 1]), 0);
        assert_eq!(scoped(&a, "eu", &[id]), 1);
        // the first battle after a break: the record is from the last session (T-20261226-03)
        a.accounts[0].age = 30 * 24 * 3600;
        assert_eq!(scoped(&a, "eu", &[id]), 1);
        a.accounts[0].data.account.hidden = false;
        assert_eq!(scoped(&a, "eu", &[id]), 0);
        a.accounts[0].data.account.hidden = true;
        for pov in [None, Some(id + 1), Some(0)] {
            let mut response = a.clone();
            response.scope_self_prior("eu", &[id, id + 1], pov.map(seat));
            assert!(serde_json::to_value(&response).unwrap().get("self_prior").is_none());
        }
        assert_eq!(serde_json::to_value(&a).unwrap()["self_prior"], 2400);
        a.self_prior = Some(3001);
        a.scope_self_prior("eu", &[id], Some(seat(id)));
        let old = serde_json::to_value(&a).unwrap();
        assert!(old.get("self_prior").is_none());
        assert!(serde_json::from_value::<Answer>(old).unwrap().self_prior.is_none());
    }

    #[test]
    fn region_codes_keep_asia_at_zero() {
        assert_eq!(REGIONS.map(region_code), [Some(0), Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!((region_code("ASIA"), region_code("")), (None, None));
    }

    #[test]
    fn a_client_from_before_reads_the_new_fields_as_empty() {
        let l: Lookup = serde_json::from_str(r#"{"region":"asia","accounts":[1],"clans_of":[],"ladders":[],"help":false}"#).unwrap();
        assert!(!l.stream);
        let u: Upload = serde_json::from_str(r#"{"ticket":"t","stats":[],"clans_of":[]}"#).unwrap();
        assert!(u.deltas.is_empty());
        let a: Answer = serde_json::from_str(r#"{"accounts":[],"clans_of":[],"ladders":[],"ticket":null,"task":null}"#).unwrap();
        assert!(a.none.is_empty() && !serde_json::to_string(&a).unwrap().contains("none"));
        let acc: Account = serde_json::from_str(r#"{"hidden":false,"pvp":{"battles":1,"wins":1,"damage":1,"frags":0,"survived":1},"solo":{"battles":0,"wins":0,"damage":0,"frags":0,"survived":0},"karma":null,"base_xp":null,"deep":null}"#).unwrap();
        assert_eq!(acc.last_battle, None);
    }

    #[test]
    fn only_a_checked_young_record_is_fresh() {
        let hit = |age, trusted| Hit { id: 1, age, trusted, data: () };
        assert!(hit(60, true).fresh(STATS_FRESH));
        assert!(!hit(60, false).fresh(STATS_FRESH));
        assert!(!hit(STATS_FRESH + 1, true).fresh(STATS_FRESH));
    }

    #[test]
    fn urgent_messages_round_trip() {
        let req = UrgentRequest {
            region: "asia".into(),
            players: vec![
                UrgentPlayer { id: Some(123), name: None, reason: "timeout".into() },
                UrgentPlayer { id: None, name: Some("Alice".into()), reason: "not_found".into() },
            ],
        };
        let req2: UrgentRequest = serde_json::from_slice(&serde_json::to_vec(&req).unwrap()).unwrap();
        assert_eq!(req, req2);
        let ans = UrgentAnswer {
            unsupported: false,
            accounts: vec![Hit { id: 123, age: 5, trusted: true, data: Stats::default() }],
            names: HashMap::from([("alice".into(), 456)]),
        };
        let ans2: UrgentAnswer = serde_json::from_slice(&serde_json::to_vec(&ans).unwrap()).unwrap();
        assert!(!ans2.unsupported && ans2.accounts.len() == 1 && ans2.names.get("alice") == Some(&456));
        let lim: UrgentLimit = serde_json::from_slice(&serde_json::to_vec(&UrgentLimit { retry_after: 42 }).unwrap()).unwrap();
        assert_eq!(lim.retry_after, 42);
    }

    #[test]
    fn found_clan_variants_round_trip_distinctly() {
        let old = Found::Clan(Some(42));
        let old_json = serde_json::to_string(&old).unwrap();
        assert!(old_json.contains(r#""clan""#), "{old_json}");
        assert_eq!(serde_json::from_str::<Found>(&old_json).unwrap(), old);
        assert_eq!(serde_json::from_str::<Found>(r#"{"clan":null}"#).unwrap(), Found::Clan(None));

        let full = Found::ClanFull(PlayerClan { clan_id: Some(42), tag: Some("TAG".into()), role: Some("private".into()), joined_at: Some(1_704_067_200) });
        let full_json = serde_json::to_string(&full).unwrap();
        assert!(full_json.contains(r#""clan-full""#), "{full_json}");
        assert_eq!(serde_json::from_str::<Found>(&full_json).unwrap(), full);
    }

    #[test]
    fn referee_report_declined_is_backward_compatible() {
        let old: RefereeReport = serde_json::from_str(r#"{"task":7,"status":200,"body":null}"#).unwrap();
        assert!(!old.declined);
        let old_wire = serde_json::to_string(&old).unwrap();
        assert!(!old_wire.contains("declined"), "{old_wire}");

        let declined = RefereeReport { task: 8, status: 0, body: serde_json::Value::Null, declined: true };
        let wire = serde_json::to_string(&declined).unwrap();
        assert!(wire.contains(r#""declined":true"#), "{wire}");
        let back: RefereeReport = serde_json::from_str(&wire).unwrap();
        assert!(back.declined && back.task == 8);
    }

    #[test]
    fn shown_for_keeps_china_for_14_days_and_others_for_7_days() {
        let cn = region_code("cn").unwrap();
        assert_eq!(shown_for(cn), 14 * 86_400);
        for name in REGIONS {
            let code = region_code(name).unwrap();
            if name != "cn" {
                assert_eq!(shown_for(code), SHOWN, "region {name}");
            }
        }
        let wire = serde_json::to_value(Answer { region: Some(cn), ..Default::default() }).unwrap();
        assert!(wire.get("region").is_none(), "client-side region leaked on wire: {wire}");
    }
}

#[test]
fn yuyuko_slim_caps_expansion_and_rejects_non_numeric_fields() {
    use serde_json::json;
    let bad = |rows: Vec<serde_json::Value>| {
        let v = yuyuko_slim(&json!({"code":200,"data":{"recentInfo": rows}}));
        assert!(v["data"].is_null() && v["code"] != 405);
    };
    bad(vec![json!({}); 11]);
    let row = json!({"recordTime":1,"shipInfoBattleList":vec![json!({}); 151]});
    bad(vec![row.clone(),row]);
    bad(vec![json!({"recordTime":"x".repeat(20_000)})]);
    assert!(yuyuko_slim(&json!({"code": [1,2]}))["code"].is_null());
}
