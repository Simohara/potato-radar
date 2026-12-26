//! user's language. Seats count our ships 0..=11 and theirs 12..=23, in the order of the battle's lists.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Story {
    /// The battle second all of it is of.
    pub t: i32,
    /// At most three, each keeps its line while it stays.
    pub rows: Vec<Row>,
    /// What came up in this very second and found no line.
    pub extra: Vec<Row>,
    /// What was worth a warning lately, newest first, each as it stands now.
    pub recent: Vec<Fact>,
    /// The ships and zones something is going on with.
    pub live: Vec<Fact>,
    pub window: Option<Window>,
    pub stand: Option<Stand>,
    /// Only while the details are open.
    pub origin: Option<Source>,
}

/// One line: one ship, one zone, one front or one side of the board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// 0..=23 a ship, 24 the other ships, 25 the points, 26..=30 a zone, 31..=34 a front, 35..=37 the rest of a change; 50
    /// and up: the amount of `Stand` it is.
    pub key: u8,
    pub fact: Option<Fact>,
    /// Its part in a change of the chance, or in what it stands on, and the second that is of.
    pub part: Option<(i32, Part)>,
}

/// One thing going on, from its first sign: a ship under fire until it is left alone, a zone being taken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// 0..=23 a ship, 26..=30 a zone.
    pub key: u8,
    pub start: i32,
    pub t: i32,
    /// When it last was worth a warning, -1000 never.
    pub alert: i32,
    /// What came up in second `t`.
    pub flags: Vec<Flag>,
    pub rev: u32,
    /// 0 left, 1 middle, 2 right, 3 not known.
    pub front: u8,
    /// The zones it is in.
    pub zones: Vec<u8>,
    pub ship: Option<Hit>,
    pub zone: Option<Hold>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flag {
    Sink,
    Flip,
    Burst,
    Focus,
    Contest,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Second and health before the first loss, and the newest reading.
    pub base: Option<(i32, f64)>,
    pub hp: Option<(i32, f64)>,
    pub drops: u32,
    pub healed: bool,
    pub last_hit: Option<i32>,
    /// Several ships did damage within 8 s: when, and their seats.
    pub focus: Option<(i32, Vec<u8>)>,
    pub sunk: Option<i32>,
}

/// Owner and taker as 1 ours, -1 theirs, 0 nobody's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hold {
    /// The owner before, when it began with a change of hands; then as it began.
    pub was: Option<i32>,
    pub began: [i32; 2],
    pub share: Option<f64>,
    pub stopped: Option<(i32, Stop)>,
    pub flip: Option<(i32, i32, i32)>,
    pub now: Option<(i32, i32, i32, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stop {
    /// Nobody takes it any more.
    Off,
    /// The taking lost ground.
    Back(f64),
}

/// Points of our win chance and what they are down to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub kind: Kind,
    /// Of a change or the past as `Row::key`, of `Stand` its amount.
    pub i: u8,
    pub v: f64,
    pub what: What,
    /// The points that jumped in the same second, told with it.
    pub score: Option<[[i32; 2]; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Change,
    Now,
    /// Between these two seconds.
    Past(i32, i32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// The amount says it all.
    Rest,
    Sunk { at: i32, front: u8 },
    Health { from: f32, to: f32, front: u8 },
    /// Its health was read for the first time.
    Read { front: u8 },
    Fight { front: u8 },
    /// The other ships together.
    Others,
    Score { from: [i32; 2], to: [i32; 2] },
    /// The points did not move: what the other zones did.
    Zones,
    Zone { at: i32, from: [i32; 2], to: [i32; 2] },
    Progress { from: f32, to: f32 },
    Reading,
    /// The enemy ships whose place came to be known there.
    Front { found: Vec<u8> },
}

/// A change of the chance on screen by a point and more: `main` and `parts` and `rest` add up to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub from: i32,
    pub t: i32,
    /// The chance before and after, in points.
    pub p: [f64; 2],
    /// None: no single thing moved it that way.
    pub main: Option<Part>,
    /// Every other one of half a point and more, largest first.
    pub parts: Vec<Part>,
    pub rest: f64,
}

/// What the chance on screen stands on: 50 and the amounts, `hidden` and `personal` are it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stand {
    pub t: i32,
    pub p: f64,
    /// Ships and fighting, points, zones, places, the rest of the board, the battle as a whole, the records, the rest of the
    /// opening, what went before, what is smoothed off.
    pub amounts: [f64; 10],
    /// What the estimates of the hidden records add: the library knows nothing of them (`Overlay::joint` of the server).
    #[serde(default)]
    pub hidden: f64,
    /// What 个人修正 adds, from the same place.
    #[serde(default)]
    pub personal: f64,
    /// The battle as a whole taken apart, largest first: what each ship, zone and front has done to it since the battle
    /// began. With `lineup`, the opening's line-ups, they add up. None where it cannot be told; nothing in it where the board
    /// is the opening's still.
    pub since: Option<Vec<Since>>,
    pub lineup: f64,
    pub alive: [i32; 2],
    pub score: [i32; 2],
    /// Zone, owner, taker, of those anyone holds or takes.
    pub held: Vec<(u8, i32, i32)>,
    /// Ships known to be on each front, ours and theirs.
    pub fronts: [[u8; 3]; 2],
    /// What still acts from before, taken back one at a time: no parts of a sum.
    pub past: Vec<Part>,
}

/// One ship, zone or front (`Row::key`) in the battle as a whole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Since {
    pub key: u8,
    /// A ship's health, 0 = sunk; None where it is not known.
    pub hp: Option<f32>,
    pub v: f64,
}

/// Whose records are in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub stand: Stand,
    /// Each seat's record, and how far it depends on the order they are taken in.
    pub seats: Vec<[f64; 2]>,
}
