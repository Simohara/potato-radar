//! Typed raw observations. Append complete packets in receipt order.
use crate::Wire;
use alloc::{string::String, vec::Vec};
/// What a shot was, by the salvo or launch that announced it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shot {
    Shell(i64),
    Torpedo,
    /// Its salvo or launch was never announced to this client.
    Unknown,
}

/// One notice. Ships and buildings are entity ids, places are (x, z) in the map's units.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Place {
        id: i64,
        at: (f64, f64),
    },
    Health {
        ship: i64,
        hp: f64,
    },
    MaxHealth {
        ship: i64,
        hp: f64,
    },
    /// `regeneratedHealth`: all it has healed so far.
    Healed {
        ship: i64,
        hp: f64,
    },
    Burning {
        ship: i64,
        flags: i64,
    },
    /// It came into this client's area of interest, or left it.
    Sight {
        ship: i64,
        on: bool,
    },
    Damage {
        ship: i64,
        by: i64,
        amount: f64,
    },
    Death {
        ship: i64,
        by: i64,
        cause: i64,
    },
    /// `aim` is the middle of the shells' targets, `barrel` the first shell's `gunBarrelID`.
    Salvo {
        owner: i64,
        ammo: i64,
        shots: Vec<i64>,
        aim: (f64, f64),
        left: f64,
        from: (f64, f64),
        salvo: i64,
        barrel: Option<i64>,
    },
    Launch {
        owner: i64,
        ammo: i64,
        shots: Vec<i64>,
        from: (f64, f64),
        dir: (f64, f64),
    },
    /// The end of one shell or torpedo, whatever its code.
    End {
        owner: i64,
        at: (f64, f64),
        shot: i64,
        kind: Shot,
        code: i64,
    },
    /// `updateMinimapVisionInfo`: the packed place; both halves 0 = the minimap lost it.
    Map {
        ship: i64,
        packed: i64,
    },
    /// `receiveDamageStat`, the user's own: (weapon, kind) -> hits and total so far. Only kind 0 is damage to the enemy.
    Own {
        weapon: i64,
        kind: i64,
        hits: i64,
        total: f64,
    },
    /// `receiveShellInfo`, about the user's own shells: never what others did.
    OwnShell {
        args: [i64; 10],
    },
    /// A roster entry that names its ship. `kind` is the ship type.
    Row {
        ship: i64,
        team: Option<i64>,
        max: Option<f64>,
        account: Option<i64>,
        bot: bool,
        kind: Option<i64>,
    },
    /// A later roster field: `isAlive`, `fragsCount` or `killedBuildingsCount`.
    Flag {
        ship: i64,
        name: &'static str,
        value: i64,
    },
    Stage {
        stage: Option<i64>,
        winner: Option<i64>,
        reason: Option<i64>,
        left: Option<i64>,
    },
    Key {
        index: usize,
        owner: Option<i64>,
        name: Option<String>,
        now: f64,
        max: f64,
    },
    Building {
        id: i64,
        team: Option<i64>,
        at: (f64, f64),
        max: Option<f64>,
        hp: Option<f64>,
        kind: Option<i64>,
    },
    BuildingHealth {
        id: i64,
        hp: f64,
    },
    BuildingDead {
        id: i64,
    },
    /// `Vehicle.kill`: the wreck, seen from inside the area of interest.
    Wreck {
        ship: i64,
    },
    /// What planes dropped: "bomb", "rocket" or "skip".
    Drops {
        owner: i64,
        weapon: &'static str,
        count: usize,
        at: (f64, f64),
        ammo: i64,
    },
    Depth {
        owner: i64,
        count: usize,
        at: (f64, f64),
    },
    Over,
}

/// An event with when it came.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Replay clock of its packet, to the millisecond.
    pub t: f64,
    /// The packet's number in the stream: entries of one packet share it.
    pub seq: u64,
    /// The battle second (`duration - timeLeft`) and stage (0 = running) the client had then.
    pub second: Option<i64>,
    pub stage: Option<i64>,
    pub event: Event,
}

crate::wire!(Entry {
    t,
    seq,
    second,
    stage,
    event
});
impl Wire for Shot {
    fn put(&self, w: &mut Vec<u8>) {
        match self {
            Self::Shell(a) => {
                w.push(1);
                a.put(w)
            }
            Self::Torpedo => w.push(2),
            Self::Unknown => w.push(0),
        }
    }
    fn take(r: &mut &[u8]) -> Option<Self> {
        Some(match u8::take(r)? {
            1 => Self::Shell(i64::take(r)?),
            2 => Self::Torpedo,
            0 => Self::Unknown,
            _ => return None,
        })
    }
}
macro_rules! codes {
 ($t:ty,$($v:ident=$n:literal),+) => {
 impl Wire for $t {
 fn put(&self,w:&mut Vec<u8>){w.push(match self {$(Self::$v=>$n,)+});}
 fn take(r:&mut &[u8])->Option<Self>{Some(match u8::take(r)? {$($n=>Self::$v,)+_=>return None})}
 }
 }
}
const WORDS: &[&str] = &[
    "isAlive",
    "fragsCount",
    "killedBuildingsCount",
    "bomb",
    "rocket",
    "skip",
    "no_target",
    "too_large",
    "engine",
    "no_d19",
    "no_estimate",
    "no_evidence",
];
fn short_put(s: &str, w: &mut Vec<u8>) {
    w.push(WORDS.iter().position(|a| *a == s).unwrap_or(254) as u8)
}
fn short_get(r: &mut &[u8]) -> Option<&'static str> {
    WORDS.get(u8::take(r)? as usize).copied()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Random,
    Operations,
}
codes!(Mode, Random = 1, Operations = 2);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Source {
    DecidedGuarded,
    PvpFinal,
    Final3,
    Split,
    D19,
    Records,
}
codes!(
    Source,
    DecidedGuarded = 1,
    PvpFinal = 2,
    Final3 = 3,
    Split = 4,
    D19 = 5,
    Records = 6
);
#[derive(Debug, Clone, Copy)]
pub struct Strategy {
    pub allies: Source,
    pub enemies: Source,
}
impl Default for Strategy {
    fn default() -> Self {
        Self {
            allies: Source::DecidedGuarded,
            enemies: Source::PvpFinal,
        }
    }
}
crate::wire!(Strategy { allies, enemies });
/// An unfiltered joint-session update. Includes zero values. Never supply UI estimates.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct D19 {
    pub clock: f64,
    pub points: Vec<(i64, i32)>,
}
crate::wire!(D19 { clock, points });
#[derive(Debug, Clone)]
pub struct Ask {
    pub clock: f64,
    pub second: i32,
    pub d19: Option<D19>,
    pub last: bool,
}
crate::wire!(Ask {
    clock,
    second,
    d19,
    last
});
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Row {
    pub account: i64,
    pub value: Option<f64>,
    pub source: Source,
    pub second: i32,
    pub reason: Option<&'static str>,
}
impl Wire for Row {
    fn put(&self, w: &mut Vec<u8>) {
        self.account.put(w);
        self.value.put(w);
        self.source.put(w);
        self.second.put(w);
        if let Some(s) = self.reason {
            short_put(s, w)
        } else {
            w.push(255)
        }
    }
    fn take(r: &mut &[u8]) -> Option<Self> {
        Some(Self {
            account: Wire::take(r)?,
            value: Wire::take(r)?,
            source: Wire::take(r)?,
            second: Wire::take(r)?,
            reason: if r.first() == Some(&255) {
                u8::take(r)?;
                None
            } else {
                Some(short_get(r)?)
            },
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Candidates {
    pub account: i64,
    pub final3: Option<f64>,
    pub decided_guarded: Option<f64>,
    pub pvp_final: Option<f64>,
}
crate::wire!(Candidates {
    account,
    final3,
    decided_guarded,
    pvp_final
});
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Answer {
    pub second: i32,
    pub as_of: f64,
    pub rows: Vec<Row>,
    pub candidates: Vec<Candidates>,
}
crate::wire!(Answer {
    second,
    as_of,
    rows,
    candidates
});

impl Wire for Event {
    fn put(&self, w: &mut Vec<u8>) {
        match self {
            Self::Place { id, at } => {
                w.push(0);
                id.put(w);
                at.put(w);
            }
            Self::Health { ship, hp } => {
                w.push(1);
                ship.put(w);
                hp.put(w);
            }
            Self::MaxHealth { ship, hp } => {
                w.push(2);
                ship.put(w);
                hp.put(w);
            }
            Self::Healed { ship, hp } => {
                w.push(3);
                ship.put(w);
                hp.put(w);
            }
            Self::Burning { ship, flags } => {
                w.push(4);
                ship.put(w);
                flags.put(w);
            }
            Self::Sight { ship, on } => {
                w.push(5);
                ship.put(w);
                on.put(w);
            }
            Self::Damage { ship, by, amount } => {
                w.push(6);
                ship.put(w);
                by.put(w);
                amount.put(w);
            }
            Self::Death { ship, by, cause } => {
                w.push(7);
                ship.put(w);
                by.put(w);
                cause.put(w);
            }
            Self::Salvo {
                owner,
                ammo,
                shots,
                aim,
                left,
                from,
                salvo,
                barrel,
            } => {
                w.push(8);
                owner.put(w);
                ammo.put(w);
                shots.put(w);
                aim.put(w);
                left.put(w);
                from.put(w);
                salvo.put(w);
                barrel.put(w);
            }
            Self::Launch {
                owner,
                ammo,
                shots,
                from,
                dir,
            } => {
                w.push(9);
                owner.put(w);
                ammo.put(w);
                shots.put(w);
                from.put(w);
                dir.put(w);
            }
            Self::End {
                owner,
                at,
                shot,
                kind,
                code,
            } => {
                w.push(10);
                owner.put(w);
                at.put(w);
                shot.put(w);
                kind.put(w);
                code.put(w);
            }
            Self::Map { ship, packed } => {
                w.push(11);
                ship.put(w);
                packed.put(w);
            }
            Self::Own {
                weapon,
                kind,
                hits,
                total,
            } => {
                w.push(12);
                weapon.put(w);
                kind.put(w);
                hits.put(w);
                total.put(w);
            }
            Self::OwnShell { args } => {
                w.push(13);
                args.put(w);
            }
            Self::Row {
                ship,
                team,
                max,
                account,
                bot,
                kind,
            } => {
                w.push(14);
                ship.put(w);
                team.put(w);
                max.put(w);
                account.put(w);
                bot.put(w);
                kind.put(w);
            }
            Self::Flag { ship, name, value } => {
                w.push(15);
                ship.put(w);
                short_put(name, w);
                value.put(w);
            }
            Self::Stage {
                stage,
                winner,
                reason,
                left,
            } => {
                w.push(16);
                stage.put(w);
                winner.put(w);
                reason.put(w);
                left.put(w);
            }
            Self::Key {
                index,
                owner,
                name,
                now,
                max,
            } => {
                w.push(17);
                index.put(w);
                owner.put(w);
                name.put(w);
                now.put(w);
                max.put(w);
            }
            Self::Building {
                id,
                team,
                at,
                max,
                hp,
                kind,
            } => {
                w.push(18);
                id.put(w);
                team.put(w);
                at.put(w);
                max.put(w);
                hp.put(w);
                kind.put(w);
            }
            Self::BuildingHealth { id, hp } => {
                w.push(19);
                id.put(w);
                hp.put(w);
            }
            Self::BuildingDead { id } => {
                w.push(20);
                id.put(w);
            }
            Self::Wreck { ship } => {
                w.push(21);
                ship.put(w);
            }
            Self::Drops {
                owner,
                weapon,
                count,
                at,
                ammo,
            } => {
                w.push(22);
                owner.put(w);
                short_put(weapon, w);
                count.put(w);
                at.put(w);
                ammo.put(w);
            }
            Self::Depth { owner, count, at } => {
                w.push(23);
                owner.put(w);
                count.put(w);
                at.put(w);
            }
            Self::Over => {
                w.push(24);
            }
        }
    }
    fn take(r: &mut &[u8]) -> Option<Self> {
        Some(match u8::take(r)? {
            0 => Self::Place {
                id: Wire::take(r)?,
                at: Wire::take(r)?,
            },
            1 => Self::Health {
                ship: Wire::take(r)?,
                hp: Wire::take(r)?,
            },
            2 => Self::MaxHealth {
                ship: Wire::take(r)?,
                hp: Wire::take(r)?,
            },
            3 => Self::Healed {
                ship: Wire::take(r)?,
                hp: Wire::take(r)?,
            },
            4 => Self::Burning {
                ship: Wire::take(r)?,
                flags: Wire::take(r)?,
            },
            5 => Self::Sight {
                ship: Wire::take(r)?,
                on: Wire::take(r)?,
            },
            6 => Self::Damage {
                ship: Wire::take(r)?,
                by: Wire::take(r)?,
                amount: Wire::take(r)?,
            },
            7 => Self::Death {
                ship: Wire::take(r)?,
                by: Wire::take(r)?,
                cause: Wire::take(r)?,
            },
            8 => Self::Salvo {
                owner: Wire::take(r)?,
                ammo: Wire::take(r)?,
                shots: Wire::take(r)?,
                aim: Wire::take(r)?,
                left: Wire::take(r)?,
                from: Wire::take(r)?,
                salvo: Wire::take(r)?,
                barrel: Wire::take(r)?,
            },
            9 => Self::Launch {
                owner: Wire::take(r)?,
                ammo: Wire::take(r)?,
                shots: Wire::take(r)?,
                from: Wire::take(r)?,
                dir: Wire::take(r)?,
            },
            10 => Self::End {
                owner: Wire::take(r)?,
                at: Wire::take(r)?,
                shot: Wire::take(r)?,
                kind: Wire::take(r)?,
                code: Wire::take(r)?,
            },
            11 => Self::Map {
                ship: Wire::take(r)?,
                packed: Wire::take(r)?,
            },
            12 => Self::Own {
                weapon: Wire::take(r)?,
                kind: Wire::take(r)?,
                hits: Wire::take(r)?,
                total: Wire::take(r)?,
            },
            13 => Self::OwnShell {
                args: Wire::take(r)?,
            },
            14 => Self::Row {
                ship: Wire::take(r)?,
                team: Wire::take(r)?,
                max: Wire::take(r)?,
                account: Wire::take(r)?,
                bot: Wire::take(r)?,
                kind: Wire::take(r)?,
            },
            15 => Self::Flag {
                ship: Wire::take(r)?,
                name: short_get(r)?,
                value: Wire::take(r)?,
            },
            16 => Self::Stage {
                stage: Wire::take(r)?,
                winner: Wire::take(r)?,
                reason: Wire::take(r)?,
                left: Wire::take(r)?,
            },
            17 => Self::Key {
                index: Wire::take(r)?,
                owner: Wire::take(r)?,
                name: Wire::take(r)?,
                now: Wire::take(r)?,
                max: Wire::take(r)?,
            },
            18 => Self::Building {
                id: Wire::take(r)?,
                team: Wire::take(r)?,
                at: Wire::take(r)?,
                max: Wire::take(r)?,
                hp: Wire::take(r)?,
                kind: Wire::take(r)?,
            },
            19 => Self::BuildingHealth {
                id: Wire::take(r)?,
                hp: Wire::take(r)?,
            },
            20 => Self::BuildingDead { id: Wire::take(r)? },
            21 => Self::Wreck {
                ship: Wire::take(r)?,
            },
            22 => Self::Drops {
                owner: Wire::take(r)?,
                weapon: short_get(r)?,
                count: Wire::take(r)?,
                at: Wire::take(r)?,
                ammo: Wire::take(r)?,
            },
            23 => Self::Depth {
                owner: Wire::take(r)?,
                count: Wire::take(r)?,
                at: Wire::take(r)?,
            },
            24 => Self::Over,
            _ => return None,
        })
    }
}
#[allow(unused_variables)]
impl Event {
    #[doc(hidden)]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Place { id, at } => at.0.abs() <= 1e7 && at.1.abs() <= 1e7,
            Self::Health { ship, hp } => hp.abs() <= 1e9,
            Self::MaxHealth { ship, hp } => hp.abs() <= 1e9,
            Self::Healed { ship, hp } => hp.abs() <= 1e9,
            Self::Damage { ship, by, amount } => amount.abs() <= 1e9,
            Self::Salvo {
                owner,
                ammo,
                shots,
                aim,
                left,
                from,
                salvo,
                barrel,
            } => {
                shots.len() <= 4096
                    && shots.iter().all(|n| n.unsigned_abs() <= u32::MAX as u64)
                    && aim.0.abs() <= 1e7
                    && aim.1.abs() <= 1e7
                    && left.abs() <= 1e9
                    && from.0.abs() <= 1e7
                    && from.1.abs() <= 1e7
            }
            Self::Launch {
                owner,
                ammo,
                shots,
                from,
                dir,
            } => {
                shots.len() <= 4096
                    && shots.iter().all(|n| n.unsigned_abs() <= u32::MAX as u64)
                    && from.0.abs() <= 1e7
                    && from.1.abs() <= 1e7
                    && dir.0.abs() <= 1e7
                    && dir.1.abs() <= 1e7
            }
            Self::End {
                owner,
                at,
                shot,
                kind,
                code,
            } => at.0.abs() <= 1e7 && at.1.abs() <= 1e7,
            Self::Own {
                weapon,
                kind,
                hits,
                total,
            } => total.abs() <= 1e9,
            Self::Row {
                ship,
                team,
                max,
                account,
                bot,
                kind,
            } => max.is_none_or(|x| x.abs() <= 1e9),
            Self::Flag { ship, name, value } => {
                matches!(*name, "isAlive" | "fragsCount" | "killedBuildingsCount")
            }
            Self::Key {
                index,
                owner,
                name,
                now,
                max,
            } => {
                *index <= 1_000_000
                    && name.as_ref().is_none_or(|s| s.len() <= 4096)
                    && now.abs() <= 1e9
                    && max.abs() <= 1e9
            }
            Self::Building {
                id,
                team,
                at,
                max,
                hp,
                kind,
            } => {
                at.0.abs() <= 1e7
                    && at.1.abs() <= 1e7
                    && max.is_none_or(|x| x.abs() <= 1e9)
                    && hp.is_none_or(|x| x.abs() <= 1e9)
            }
            Self::BuildingHealth { id, hp } => hp.abs() <= 1e9,
            Self::Drops {
                owner,
                weapon,
                count,
                at,
                ammo,
            } => {
                matches!(*weapon, "bomb" | "rocket" | "skip")
                    && *count <= 1_000_000
                    && at.0.abs() <= 1e7
                    && at.1.abs() <= 1e7
            }
            Self::Depth { owner, count, at } => {
                *count <= 1_000_000 && at.0.abs() <= 1e7 && at.1.abs() <= 1e7
            }
            _ => true,
        }
    }
}
