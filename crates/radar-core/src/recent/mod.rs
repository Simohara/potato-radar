//! Recent battles of the recording player: one `Row` per battle, taken from the results packet of its replay
//! (`digest`) and from what the app logged while it ran (`log`), kept in a file of our own because the game
//! deletes old replays (`store`); `summary` adds them up by day and by period, `verdict` gives each battle and
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub mod digest;
pub mod log;
pub mod portrait;
pub mod profile;
pub mod store;
pub mod summary;
pub mod verdict;

/// One battle as the recording player's row of the results packet has it. Random, ranked and clan battles are kept;
/// `summary_of` counts one mode at a time (`summary` counts `"pvp"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The replay's name prefix, `yyyymmdd_hhmmss` in the machine's local time; the app's log of the battle has the same name.
    pub id: String,
    /// The same moment as `2026-12-12T02:55:30`.
    pub start: String,
    /// `matchGroup` of the arena block: "pvp", "ranked", "cooperative", ...
    pub mode: String,
    /// Client version, major and minor: "15.11".
    pub version: String,
    pub map: String,
    /// Ship id, a string as everywhere else (the keys of `ExpectedMap`).
    pub ship: String,
    pub win: bool,
    pub draw: bool,
    /// Battle length in seconds.
    pub duration: f64,
    pub damage: f64,
    /// Base experience without the winners' bonus (`raw_exp`).
    pub xp: f64,
    /// Base experience with the winners' 1.5 (`exp`): what the bots' cards and Vortex's `original_exp` show.
    pub xpw: f64,
    pub kills: u32,
    pub alive: bool,
    /// Seconds until sunk, or the battle length.
    pub life: f64,
    /// Main battery shells fired and hit, all shell types.
    pub shots: u32,
    pub hits: u32,
    /// Size of the player's division: 1 = solo.
    pub div: u8,
    /// Ships sunk by weapon: "main", "atba", "torpedo", "plane", "ram", "dbomb", "fire", "flood", or "other:<id>".
    pub kills_by: BTreeMap<String, u32>,
    /// Place by base experience (`xp`) in the player's own team, 1 = most.
    pub rank: u32,
    pub team_n: u32,
    /// Ships afloat at the end: the player's team, the other team.
    pub left: [u32; 2],
    /// Ships sunk in the first seven minutes: the player's team, the other team.
    pub lost7: [u32; 2],
    /// Recording player's account id, region, and in-game name; backfilled on sync for older rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<i64>,
    /// Legacy UI fallback to the most recent owner. Never use that guess to learn another player's skill.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub owner_inferred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<crate::game::Region>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Matchmaking tier spread of the battle (`None` for clan battles or older rows without replay/log).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<TierRoom>,
    #[serde(flatten)]
    pub log: Log,
}

impl Row {
    /// What /recent tells ships apart by: the id, with an `L` after it for a battle of Lesta's client, where the same
    /// id can be another ship than WG's (`Catalog::load_for`) and a player of both has rows of both.
    pub fn ship_key(&self) -> Cow<'_, str> {
        if crate::live::lesta::is_client(&self.version) { format!("{}L", self.ship).into() } else { self.ship.as_str().into() }
    }

    fn support(&self) -> Option<crate::support::Support> {
        let s = self.log.support?;
        (self.mode == "pvp" && !self.owner_inferred && self.account? > 0 && self.ship.parse::<u64>().ok()? == s.ship && s.notable()).then_some(s)
    }
}

/// Matchmaking tier spread of a battle from the player's perspective (1..=11, 11 = supership ★).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierRoom {
    /// Player's ship tier (1..=11).
    pub my: u8,
    /// Highest ship tier in the battle (1..=11).
    pub top: u8,
    /// Lowest ship tier in the battle (1..=11).
    pub min: u8,
    /// Number of enemy ships strictly higher tier than `my`.
    pub higher: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierRole {
    /// `top >= my + 3` (fail-division pulled into +3 room).
    Pulled,
    /// `top >= my + 2 && higher >= 3` (true big bottom-tier; fewer than 3 higher enemies is mild).
    BigBottom,
    /// `top == my + 1 && my == min` (small bottom-tier, including T10 in supership ★ room).
    SmallBottom,
    /// `my == top && top >= min + 2` (big top-tier).
    BigTop,
    /// `my == top && top == min + 1` (small top-tier).
    SmallTop,
    /// Equal-tier room (`top == min`), middle tier (`min < my < top`), or mild +2 with `< 3` higher enemies.
    Same,
}

impl TierRoom {
    pub fn from_tiers(my: u8, all_tiers: impl IntoIterator<Item = u8>, enemy_tiers: impl IntoIterator<Item = u8>) -> Option<Self> {
        if my == 0 {
            return None;
        }
        let (mut top, mut min) = (my, my);
        for t in all_tiers.into_iter().filter(|&t| t > 0) {
            top = top.max(t);
            min = min.min(t);
        }
        let higher = enemy_tiers.into_iter().filter(|&t| t > my).count().min(255) as u8;
        Some(Self { my, top, min, higher })
    }

    pub fn role(self) -> TierRole {
        if self.my == 0 || self.top == 0 || self.min == 0 || self.top == self.min {
            TierRole::Same
        } else if self.top >= self.my.saturating_add(3) {
            TierRole::Pulled
        } else if self.top >= self.my.saturating_add(2) && self.higher >= 3 {
            TierRole::BigBottom
        } else if self.my == self.top && self.top >= self.min.saturating_add(2) {
            TierRole::BigTop
        } else if self.my == self.top && self.top == self.min.saturating_add(1) {
            TierRole::SmallTop
        } else if self.top == self.my.saturating_add(1) && self.my == self.min {
            TierRole::SmallBottom
        } else {
            TierRole::Same
        }
    }

    pub fn is_underdog(self) -> bool {
        matches!(self.role(), TierRole::Pulled | TierRole::BigBottom)
    }

    pub fn is_big_top(self) -> bool {
        self.role() == TierRole::BigTop
    }

    pub fn is_supership_room(self) -> bool {
        self.top >= 11
    }
}

/// Evidence that a big bottom-tier player's early sinking was caused by focus fire / tanking rather than throwing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BlameSpared {
    /// Distinct enemy ships that damaged this player.
    pub by: u32,
    /// Potential damage absorbed.
    pub potential: f64,
}

/// What the app's own log of the battle adds (`live-log/<id>.jsonl`); all empty when the app was not running.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Log {
    /// The forecast before the battle, 0 to 1 (`win.margin` of the first line): made before the roster is read, so
    /// everyone counts as solo. `forecast` is what is shown.
    pub margin: Option<f64>,
    /// with 个人修正 when ticked. Rows stored before this existed lack it until the next sync reads their log again.
    #[serde(default)]
    pub pre: Option<f64>,
    /// The forecast with the player and his division replaced by average players of the same ships, and with them
    /// as they are (`live.own.without` / `.with` of the first frame that has `own`).
    pub without: Option<f64>,
    pub with: Option<f64>,
    /// Lowest and highest live chance from the fourth minute on (frames with `live.sec >= 240`): before that the
    /// live chance only repeats the forecast.
    pub pmin: Option<f64>,
    pub pmax: Option<f64>,
    /// The live chance four fifths into the logged frames.
    pub late: Option<f64>,
    /// The live chance five minutes in (the first frame with `live.sec >= 300`). Rows stored before this existed lack it.
    #[serde(default)]
    pub p5: Option<f64>,
    /// The app marked the player as the one to blame in some frame.
    #[serde(default)]
    pub blame: bool,
    /// Big bottom-tier player spared from blame after settlement due to focus fire / tanking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spared: Option<BlameSpared>,
    /// Recorder's verified support, independent of a place on the podium.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<crate::support::Support>,
    /// 执行 of a clan battle: the player's own mistakes in its settled frame (`live.clan`). None = not known (another
    /// mode, no log, or a log without that frame), which is not the same as none made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mistakes: Option<Mistakes>,
}

/// How often the player was marked for each of `clan::Kind::mistake`'s three; 吃雷, marked once for the whole battle,
/// counts the torpedoes that hit him, as the opened battle tells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mistakes {
    pub torpedoes: u32,
    pub focused: u32,
    pub ap: u32,
}

impl Log {
    /// 开局预判 (user, 2026-12-15: one number wherever it is shown).
    pub fn forecast(&self) -> Option<f64> {
        self.pre.or(self.margin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_room_roles_and_superships() {
        let mk = |my, top, min, higher| TierRoom { my, top, min, higher };
        assert_eq!(mk(10, 10, 10, 0).role(), TierRole::Same);
        assert_eq!(mk(8, 10, 8, 3).role(), TierRole::BigBottom);
        assert!(!mk(8, 10, 8, 2).is_underdog());
        assert_eq!(mk(8, 10, 8, 2).role(), TierRole::Same);
        assert_eq!(mk(7, 10, 7, 1).role(), TierRole::Pulled);
        assert!(mk(7, 10, 7, 1).is_underdog());
        assert_eq!(mk(9, 10, 9, 4).role(), TierRole::SmallBottom);
        assert_eq!(mk(10, 11, 10, 2).role(), TierRole::SmallBottom);
        assert!(mk(10, 11, 10, 2).is_supership_room());
        assert_eq!(mk(10, 10, 8, 0).role(), TierRole::BigTop);
        assert_eq!(mk(11, 11, 9, 0).role(), TierRole::BigTop);
        assert_eq!(mk(10, 10, 9, 0).role(), TierRole::SmallTop);

        let built = TierRoom::from_tiers(8, [8, 9, 10, 10, 10], [9, 10, 10, 10]).unwrap();
        assert_eq!(built, mk(8, 10, 8, 4));
        assert_eq!(TierRoom::from_tiers(0, [8, 10], [10]), None);
    }
}
