//! What the live damage estimate reads of a battle: every single notice, in the order it arrived, none merged. For any
//! battle, and only for this computer: nothing of it goes into a log or an upload (that is `observations::Trace`).
//!
//! It reads each packet after the decoder has played it, by hooks of its own, so what it cannot read never stops the
//! battle: it is counted in `Tap::missing` under its name, and never becomes a zero.
use super::super::ids::IdMap;
use super::{pickle, Cur, Decoder, Obj, Value};
use crate::live::value::decode;
use std::collections::{BTreeMap, HashMap};

/// Seconds between two kept places of one entity, and of one ship on the minimap.
const PLACE_EVERY: f64 = 2.0;
const MAP_EVERY: f64 = 1.0;

pub use radar_model_sys::live_damage::{Entry, Event, Shot};

/// The tap itself. `take` hands over what came since the last call.
#[derive(Debug, Default)]
pub struct Tap {
    seq: u64,
    fresh: Vec<Entry>,
    kind_of: IdMap<(i64, i64), Shot>,
    place_due: IdMap<i64, f64>,
    /// Ship -> (when the next place is due, on the map).
    map: IdMap<i64, (f64, bool)>,
    /// (bot, player id) -> ship: later rosters leave the ship out.
    seats: HashMap<(bool, i64), i64>,
    own: IdMap<(i64, i64), (i64, f64)>,
    keys: IdMap<usize, (Option<i64>, Option<String>, f64, f64)>,
    /// Per entity of the definitions, once one of its methods has been called: the hook of each method.
    hooks: Vec<Option<Vec<Option<&'static str>>>>,
    stage: Option<(Option<i64>, Option<i64>)>,
    logic: Option<i64>,
    /// `logic` has been read since the last packet that could change the battle logic.
    logic_read: bool,
    /// Replay clock at battle second 0, once the battle runs.
    pub start: Option<f64>,
    /// The user's own ship.
    pub me: Option<i64>,
    /// What came but could not be read, by name.
    pub missing: BTreeMap<&'static str, u64>,
}

fn tenth(v: f64) -> f64 {
    let x = v * 10.0;
    if (x.fract().abs() - 0.5).abs() < 1e-6 { format!("{v:.1}").parse().unwrap_or(v) } else { x.round() / 10.0 }
}

fn milli(t: f64) -> f64 {
    (t * 1000.0).round_ties_even() / 1000.0
}

fn num(v: &Value) -> Option<f64> {
    v.float().or_else(|| v.int().map(|i| i as f64)).filter(|x| x.is_finite())
}

fn xz(v: &Value) -> Option<(f64, f64)> {
    if let Value::Vec3(x, _, z) = v { Some((tenth(*x), tenth(*z))) } else { None }
}

fn middle(points: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    // summed exactly, as whole tenths
    let (n, x, z) = points.fold((0, 0.0, 0.0), |(n, x, z), p| (n + 1, x + (p.0 * 10.0).round(), z + (p.1 * 10.0).round()));
    (n > 0).then(|| (tenth(x / 10.0 / n as f64), tenth(z / 10.0 / n as f64)))
}

/// The methods it reads, as (entity, method); a failure is counted under the method's name.
const HOOKS: [(&str, &str); 18] = [
    ("Vehicle", "receiveDamagesOnShip"),
    ("Vehicle", "kill"),
    ("Building", "kill"),
    ("Avatar", "receiveVehicleDeath"),
    ("Avatar", "receiveArtilleryShots"),
    ("Avatar", "receiveTorpedoes"),
    ("Avatar", "receiveShotKills"),
    ("Avatar", "updateMinimapVisionInfo"),
    ("Avatar", "onArenaStateReceived"),
    ("Avatar", "onNewPlayerSpawnedInBattle"),
    ("Avatar", "onGameRoomStateChanged"),
    ("Avatar", "receiveDamageStat"),
    ("Avatar", "receiveShellInfo"),
    ("Avatar", "receivePlaneProjectilePack"),
    ("Avatar", "receivePlaneRocketPacks"),
    ("Avatar", "receivePlaneSkipBombPacks"),
    ("Avatar", "receiveDepthChargesPacks"),
    ("Avatar", "onBattleEnd"),
];

impl Tap {
    pub fn take(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.fresh)
    }

    fn miss(&mut self, what: &'static str) {
        *self.missing.entry(what).or_default() += 1;
    }

    fn put(&mut self, d: &Decoder, event: Event) {
        let logic = self.logic.and_then(|id| d.entities.get(&id));
        let int = |i| logic.and_then(|e| e.get_at(i)).and_then(Value::int);
        let second = int(d.hot.logic_duration).zip(int(d.hot.logic_time_left)).and_then(|(a, b)| a.checked_sub(b));
        if !event.is_valid() {
            return self.miss("invalid"); // the library would refuse everything that came with it
        }
        self.fresh.push(Entry { t: milli(d.clock), seq: self.seq, second, stage: int(d.hot.logic_stage), event });
    }

    /// One packet the decoder has just played; `ok` = it could.
    pub(super) fn packet(&mut self, d: &Decoder, kind: u32, data: &[u8], ok: bool) {
        self.seq += 1;
        let id = |at: usize| data.get(at..at + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()) as i64);
        // What can change the battle logic: a packet that creates it or sets a property of it (played or not), or one
        // of the user's own two, which name their entity themselves. Reading it again after any other finds what the
        // last reading found, and notes nothing.
        if self.logic.is_none() || matches!(kind, 0x0 | 0x1) || (matches!(kind, 0x5 | 0x7 | 0x23) && id(0) == self.logic) {
            self.logic_read = false;
        }
        if !ok {
            return self.miss("packet");
        }
        match kind {
            0x3 | 0x5 => {
                let Some(id) = id(0) else { return };
                if kind == 0x5 {
                    self.created(d, id, data);
                }
                self.entered(d, id, kind == 0x5);
            }
            0x4 => {
                if let Some(id) = id(0).filter(|id| self.is(d, *id, "Vehicle")) {
                    self.put(d, Event::Sight { ship: id, on: false });
                }
            }
            0x7 => {
                if let (Some(id), Some(index)) = (id(0), id(4)) {
                    if let Some(value) = d.entities.get(&id).and_then(|e| e.get_at(Some(index as usize))) {
                        self.property(d, id, index as usize, value);
                    }
                }
            }
            0x8 => {
                if let (Some(id), Some(index)) = (id(0), id(4)) {
                    self.method(d, id, index as usize, data);
                }
            }
            0xa => {
                let f = |at: usize| data.get(at..at + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64);
                if let (Some(id), Some(x), Some(z)) = (id(0), f(8), f(16)) {
                    self.moved(d, id, (x, z));
                }
            }
            0x2c => {
                if let (Some(id), Some(0)) = (id(0), id(4)) {
                    if let Some(at) = d.place.get(&id).copied() {
                        self.moved(d, id, at);
                    }
                }
            }
            _ => {}
        }
        if self.me.is_none() {
            let ship = d.me.and_then(|me| d.entities.get(&me)).and_then(|e| e.get(&d.defs, "ownShipId")).and_then(Value::int);
            self.me = ship.filter(|s| *s != 0);
        }
        if matches!(kind, 0x3 | 0x5 | 0x7 | 0x23) && !self.logic_read {
            self.logic(d);
            self.logic_read = self.logic.is_some();
        }
    }

    fn is(&self, d: &Decoder, id: i64, name: &str) -> bool {
        d.entities.get(&id).is_some_and(|e| d.defs.entities[e.def].name == name)
    }

    fn moved(&mut self, d: &Decoder, id: i64, at: (f64, f64)) {
        let t = milli(d.clock);
        if t >= self.place_due.get(&id).copied().unwrap_or(0.0) {
            self.place_due.insert(id, t + PLACE_EVERY);
            self.put(d, Event::Place { id, at: (tenth(at.0), tenth(at.1)) });
        }
    }

    /// EntityCreate runs the property callbacks for what it carries first, in the packet's order.
    fn created(&mut self, d: &Decoder, id: i64, data: &[u8]) {
        let Some(ent) = d.entities.get(&id) else { return };
        let def = &d.defs.entities[ent.def];
        if !matches!(def.name.as_str(), "Vehicle" | "Building") {
            return;
        }
        // id 4, type 2, vehicle and space 8, position and direction 24, then the state's length
        let mut c = Cur { b: data.get(42..).unwrap_or_default() };
        for _ in 0..c.u8().unwrap_or(0) {
            let Ok(index) = c.u8().map(usize::from) else { return };
            let Some(Ok(value)) = def.client.get(index).map(|(_, ty)| decode(&d.defs.types, *ty, &mut c, 1)) else { return };
            self.property(d, id, index, &value);
        }
    }

    fn entered(&mut self, d: &Decoder, id: i64, created: bool) {
        let Some(ent) = d.entities.get(&id) else { return };
        let get = |name: &str| ent.get(&d.defs, name);
        let at = d.place.get(&id).map(|p| (tenth(p.0), tenth(p.1)));
        match d.defs.entities[ent.def].name.as_str() {
            "Vehicle" => {
                self.put(d, Event::Sight { ship: id, on: true });
                for name in ["maxHealth", "health", "regeneratedHealth", "burningFlags"] {
                    if let Some(value) = get(name).filter(|v| name != "burningFlags" || v.int().is_some_and(|f| f != 0)) {
                        self.ship(d, id, name, value);
                    }
                }
                if let Some(at) = at.filter(|_| created) {
                    self.put(d, Event::Place { id, at });
                }
            }
            "Building" if created => {
                if let Some(at) = at {
                    let int = |name| get(name).and_then(Value::int);
                    let (max, hp) = (get("maxHealth").and_then(num), get("health").and_then(num));
                    self.put(d, Event::Building { id, team: int("teamId"), at, max, hp, kind: int("paramsId") });
                }
            }
            _ => {}
        }
    }

    fn property(&mut self, d: &Decoder, id: i64, index: usize, value: &Value) {
        let Some(ent) = d.entities.get(&id) else { return };
        let def = &d.defs.entities[ent.def];
        let Some((name, _)) = def.client.get(index) else { return };
        match (def.name.as_str(), name.as_str()) {
            ("Vehicle", name) => self.ship(d, id, name, value),
            ("Building", "health") => match num(value) {
                Some(hp) => self.put(d, Event::BuildingHealth { id, hp }),
                None => self.miss("Building.health"),
            },
            _ => {}
        }
    }

    fn ship(&mut self, d: &Decoder, ship: i64, name: &str, value: &Value) {
        let event = match name {
            "health" => num(value).map(|hp| Event::Health { ship, hp }),
            "maxHealth" => num(value).map(|hp| Event::MaxHealth { ship, hp }),
            "regeneratedHealth" => num(value).map(|hp| Event::Healed { ship, hp: tenth(hp) }),
            "burningFlags" => value.int().map(|flags| Event::Burning { ship, flags }),
            _ => return,
        };
        match event {
            Some(event) => self.put(d, event),
            None => self.miss("Vehicle.property"),
        }
    }

    fn logic(&mut self, d: &Decoder) {
        if self.logic.is_none() {
            self.logic = d.order.iter().copied().find(|id| d.entities.get(id).is_some_and(|e| Some(e.def) == d.hot.logic_def));
        }
        let Some(ent) = self.logic.and_then(|id| d.entities.get(&id)) else { return };
        let types = &d.defs.types;
        let int = |i| ent.get_at(i).and_then(Value::int);
        let result = |name| ent.get_at(d.hot.logic_result).and_then(|r| r.field(types, name)).and_then(Value::int);
        let (stage, left) = (int(d.hot.logic_stage), int(d.hot.logic_time_left));
        let now = (stage, result("winnerTeamId"));
        if self.stage != Some(now) {
            self.stage = Some(now);
            self.put(d, Event::Stage { stage, winner: now.1, reason: result("finishReason"), left });
        }
        if self.start.is_none() && stage == Some(0) {
            self.start = int(d.hot.logic_duration).zip(left).map(|(all, left)| milli(d.clock) - (all - left) as f64);
        }
        let list = ent.get_at(d.hot.logic_state).and_then(|s| s.field(types, "keyObjects")).and_then(Value::list).unwrap_or_default();
        for (index, k) in list.iter().enumerate() {
            let real = |name| k.field(types, name).and_then(num).map(tenth);
            let (Some(now), Some(max)) = (real("curValue"), real("maxValue")) else { continue };
            let name = k.field(types, "name").and_then(|v| match v {
                Value::Str(b) | Value::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
                Value::Int(i) => Some(i.to_string()),
                _ => None,
            });
            let cur = (k.field(types, "ownerId").and_then(Value::int), name, now, max);
            if self.keys.get(&index) != Some(&cur) {
                self.keys.insert(index, cur.clone());
                self.put(d, Event::Key { index, owner: cur.0, name: cur.1, now, max });
            }
        }
    }

    /// The hook of a method, by the place of its entity in the definitions and its own among the entity's methods.
    fn hook(&mut self, d: &Decoder, def: usize, index: usize) -> Option<&'static str> {
        if self.hooks.len() <= def {
            self.hooks.resize(def + 1, None);
        }
        let of = |e: &super::super::defs::EntityDef| -> Vec<_> {
            e.methods.iter().map(|m| HOOKS.iter().find(|(entity, name)| *entity == e.name && *name == m.name).map(|h| h.1)).collect()
        };
        self.hooks[def].get_or_insert_with(|| of(&d.defs.entities[def])).get(index).copied().flatten()
    }

    /// `packet`: the whole of it, the entity, the method and the length of the arguments first.
    fn method(&mut self, d: &Decoder, id: i64, index: usize, packet: &[u8]) {
        let Some(ent) = d.entities.get(&id) else { return };
        let Some(name) = self.hook(d, ent.def, index) else { return };
        let (def, data) = (&d.defs.entities[ent.def], packet.get(12..).unwrap_or_default());
        let m = &def.methods[index];
        // the decoder has read the same arguments of the same bytes, where it took the entity and the method for the
        // same as this does and the packet ends with the arguments
        let ends_there = packet.get(8..12).is_some_and(|n| u32::from_le_bytes(n.try_into().unwrap()) as usize == data.len());
        let own;
        let args = match d.called.as_deref().filter(|_| ends_there && d.called_of == (id, index)) {
            Some(args) => Ok(args),
            None => {
                let mut c = Cur { b: data };
                own = m.args.iter().map(|(_, ty)| decode(&d.defs.types, *ty, &mut c, m.header)).collect::<anyhow::Result<Vec<_>>>();
                own.as_deref()
            }
        };
        let read = match args {
            Ok(args) => self.call(d, id, &def.name, name, args),
            Err(_) => None,
        };
        if read.is_none() {
            self.miss(name);
        }
    }

    /// None = something in it could not be read. What could be is kept.
    fn call(&mut self, d: &Decoder, id: i64, entity: &str, name: &'static str, args: &[Value]) -> Option<()> {
        let types = &d.defs.types;
        let int = |v: &Value, name: &str| v.field(types, name).and_then(Value::int);
        let packs = || args.first().and_then(Value::list);
        let mut whole = Some(());
        match name {
            "receiveDamagesOnShip" => {
                for hit in packs()? {
                    match int(hit, "vehicleID").zip(hit.field(types, "damage").and_then(num)) {
                        Some((by, amount)) => self.put(d, Event::Damage { ship: id, by, amount }),
                        None => whole = None,
                    }
                }
            }
            "kill" if entity == "Building" => self.put(d, Event::BuildingDead { id }),
            "kill" => self.put(d, Event::Wreck { ship: id }),
            "receiveVehicleDeath" => {
                let arg = |i: usize| args.get(i).and_then(Value::int);
                self.put(d, Event::Death { ship: arg(0)?, by: arg(1)?, cause: arg(2)? });
            }
            "receiveArtilleryShots" => {
                for k in packs()? {
                    let read = (|| {
                        let (owner, ammo, shells) = (int(k, "ownerID")?, int(k, "paramsID")?, k.field(types, "shots")?.list()?);
                        let Some(first) = shells.first() else { return Some(()) };
                        let shots = shells.iter().map(|x| int(x, "shotID")).collect::<Option<Vec<_>>>()?;
                        self.kind_of.extend(shots.iter().map(|s| ((owner, *s), Shot::Shell(ammo))));
                        let aim = middle(shells.iter().filter_map(|x| x.field(types, "tarPos").and_then(xz)))?;
                        let left = num(first.field(types, "serverTimeLeft")?)?;
                        let left = (left * 100.0).round_ties_even() / 100.0;
                        let from = xz(first.field(types, "pos")?)?;
                        self.put(d, Event::Salvo { owner, ammo, shots, aim, left, from, salvo: int(k, "salvoID")?, barrel: int(first, "gunBarrelID") });
                        Some(())
                    })();
                    whole = whole.and(read);
                }
            }
            "receiveTorpedoes" => {
                for k in packs()? {
                    let read = (|| {
                        let (owner, ammo, fish) = (int(k, "ownerID")?, int(k, "paramsID")?, k.field(types, "torpedoes")?.list()?);
                        let Some(first) = fish.first() else { return Some(()) };
                        let shots = fish.iter().map(|x| int(x, "shotID")).collect::<Option<Vec<_>>>()?;
                        self.kind_of.extend(shots.iter().map(|s| ((owner, *s), Shot::Torpedo)));
                        let (from, dir) = (xz(first.field(types, "pos")?)?, xz(first.field(types, "dir")?)?);
                        self.put(d, Event::Launch { owner, ammo, shots, from, dir });
                        Some(())
                    })();
                    whole = whole.and(read);
                }
            }
            "receiveShotKills" => {
                for k in packs()? {
                    let read = (|| {
                        let (owner, code, ends) = (int(k, "ownerID")?, int(k, "hitType")?, k.field(types, "kills")?.list()?);
                        for x in ends {
                            let (shot, at) = (int(x, "shotID")?, xz(x.field(types, "pos")?)?);
                            let kind = self.kind_of.get(&(owner, shot)).copied().unwrap_or(Shot::Unknown);
                            self.put(d, Event::End { owner, at, shot, kind, code });
                        }
                        Some(())
                    })();
                    whole = whole.and(read);
                }
            }
            "updateMinimapVisionInfo" => {
                let t = milli(d.clock);
                for s in packs()? {
                    let Some((ship, packed)) = int(s, "vehicleID").zip(int(s, "packedData")) else {
                        whole = None;
                        continue;
                    };
                    let (due, on) = self.map.get(&ship).copied().unwrap_or((0.0, false));
                    let there = packed & 0x3F_FFFF != 0;
                    if if there { t >= due || !on } else { on } {
                        self.map.insert(ship, (if there { t + MAP_EVERY } else { due }, there));
                        self.put(d, Event::Map { ship, packed });
                    }
                }
            }
            "receiveDamageStat" => {
                let (Value::Bytes(blob) | Value::Str(blob)) = args.first()? else { return None };
                let Obj::Dict(stats) = pickle::blob(blob).ok()? else { return None };
                for (key, value) in &stats {
                    let real = |o: &Obj| match o {
                        Obj::Int(v) => Some(*v as f64),
                        Obj::Float(v) => Some(*v),
                        _ => None,
                    };
                    let (Obj::Seq(key), Obj::Seq(value)) = (key, value) else { whole = None; continue };
                    let ([Obj::Int(weapon), Obj::Int(kind)], [hits, total]) = (key.as_slice(), value.as_slice()) else { whole = None; continue };
                    let Some((hits, total)) = real(hits).zip(real(total)) else { whole = None; continue };
                    let cur = (hits as i64, tenth(total));
                    if self.own.insert((*weapon, *kind), cur) != Some(cur) {
                        self.put(d, Event::Own { weapon: *weapon, kind: *kind, hits: cur.0, total: cur.1 });
                    }
                }
            }
            "receiveShellInfo" => {
                let mut out = [0; 10];
                for (slot, v) in out.iter_mut().zip(args) {
                    *slot = v.int()?;
                }
                (args.len() >= 10).then(|| self.put(d, Event::OwnShell { args: out }))?;
            }
            "receivePlaneProjectilePack" | "receivePlaneRocketPacks" | "receivePlaneSkipBombPacks" => {
                let weapon = match name {
                    "receivePlaneProjectilePack" => "bomb",
                    "receivePlaneRocketPacks" => "rocket",
                    _ => "skip",
                };
                for k in packs()? {
                    let read = (|| {
                        let drops = k.field(types, "projectiles")?.list()?;
                        if drops.is_empty() {
                            return Some(());
                        }
                        let at = middle(drops.iter().filter_map(|x| x.field(types, "impactPoint").and_then(xz)))?;
                        // the squadron's id carries its ship in the low half
                        let owner = int(k, "squadronId")? & 0xFFFF_FFFF;
                        self.put(d, Event::Drops { owner, weapon, count: drops.len(), at, ammo: int(k, "bombParamsId")? });
                        Some(())
                    })();
                    whole = whole.and(read);
                }
            }
            "receiveDepthChargesPacks" => {
                for k in packs()? {
                    let read = (|| {
                        let charges = k.field(types, "depthCharges")?.list()?;
                        if !charges.is_empty() {
                            let at = middle(charges.iter().filter_map(|x| x.field(types, "pos").and_then(xz)))?;
                            self.put(d, Event::Depth { owner: int(k, "ownerID")?, count: charges.len(), at });
                        }
                        Some(())
                    })();
                    whole = whole.and(read);
                }
            }
            "onBattleEnd" => self.put(d, Event::Over),
            _ => {
                let at = d.defs.hooks.get(name)?;
                let keys = &d.defs.players;
                for ((i, keys), bot) in at.iter().zip([&keys.player, &keys.bot]).zip([false, true]) {
                    let (Value::Bytes(blob) | Value::Str(blob)) = args.get(*i)? else { return None };
                    whole = whole.and(self.roster(d, blob, keys, bot, name != "onGameRoomStateChanged"));
                }
            }
        }
        whole
    }

    fn roster(&mut self, d: &Decoder, blob: &[u8], keys: &HashMap<String, String>, bot: bool, full: bool) -> Option<()> {
        let Obj::Seq(list) = pickle::roster(blob, true).ok()? else { return None };
        for info in list {
            let Obj::Seq(pairs) = info else { return None };
            let fields: HashMap<&str, &Obj> = pairs
                .iter()
                .filter_map(|pair| match pair {
                    Obj::Seq(kv) => match kv.as_slice() {
                        [Obj::Int(k), v] => Some((keys.get(&k.to_string())?.as_str(), v)),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            let int = |name: &str| match fields.get(name)? {
                Obj::Int(v) => Some(*v),
                Obj::Bool(v) => Some(*v as i64),
                _ => None,
            };
            let Some(id) = int("id") else { continue };
            let named = int("shipId").filter(|s| *s != 0);
            if let Some(ship) = named {
                self.seats.insert((bot, id), ship);
            }
            let Some(ship) = self.seats.get(&(bot, id)).copied() else { continue };
            if full && named.is_some() {
                let account = int("accountDBID");
                let colon = matches!(fields.get("name"), Some(Obj::Bytes(n)) if n.first() == Some(&b':'));
                let max = int("maxHealth").map(|v| v as f64);
                self.put(d, Event::Row { ship, team: int("teamId"), max, account, bot: colon || account.unwrap_or(0) <= 0, kind: int("shipParamsId") });
            } else {
                for name in ["isAlive", "fragsCount", "killedBuildingsCount"] {
                    if let Some(value) = int(name) {
                        self.put(d, Event::Flag { ship, name, value });
                    }
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::defs::{Defs, RosterKeys, Type};

    /// Dicts are their fields' names in order; every value's type but a dict's is never looked at.
    fn dict(types: &mut Vec<Type>, fields: Vec<(&str, Value)>) -> Value {
        let (names, vals): (Vec<_>, Vec<_>) = fields.into_iter().map(|(n, v)| ((n.to_string(), 0), v)).unzip();
        types.push(Type::Dict { allow_none: false, fields: names });
        Value::Dict(types.len() - 1, vals)
    }

    /// An ordinary battle: `track_deeds` stays off, and what the live estimate needs comes all the same.
    #[test]
    fn every_notice_of_an_ordinary_battle_is_kept_on_its_own() {
        let (int, at, list) = (Value::Int, |x: f64| Value::Vec3(x, 0.0, 2.0), |v: Vec<Value>| vec![Value::List(0, v)]);
        let mut t = vec![Type::Int32];
        let end = |t: &mut Vec<Type>, code, shot| {
            let kill = dict(t, vec![("shotID", int(shot)), ("pos", at(5.0))]);
            dict(t, vec![("ownerID", int(7)), ("hitType", int(code)), ("kills", Value::List(0, vec![kill]))])
        };
        let ends = list(vec![end(&mut t, 1, 11), end(&mut t, 99, 12), end(&mut t, 2, 12), end(&mut t, 4, 99)]);
        let shell = dict(&mut t, vec![("shotID", int(11)), ("tarPos", at(4.0)), ("serverTimeLeft", Value::Float(6.0)), ("pos", at(1.0)), ("gunBarrelID", int(3))]);
        let salvo = list(vec![dict(&mut t, vec![("ownerID", int(7)), ("paramsID", int(500)), ("salvoID", int(1)), ("shots", Value::List(0, vec![shell]))])]);
        let fish = dict(&mut t, vec![("shotID", int(12)), ("pos", at(1.0)), ("dir", at(0.5))]);
        let launch = list(vec![dict(&mut t, vec![("ownerID", int(7)), ("paramsID", int(600)), ("torpedoes", Value::List(0, vec![fish]))])]);
        let hit = |t: &mut Vec<Type>| dict(t, vec![("vehicleID", int(7)), ("damage", Value::Float(1200.0))]);
        let hits = list(vec![hit(&mut t), hit(&mut t)]);
        let seen = |t: &mut Vec<Type>, packed| list(vec![dict(t, vec![("vehicleID", int(8)), ("packedData", int(packed))])]);
        let (there, lost) = (seen(&mut t, 1 << 11 | 5), seen(&mut t, 0));
        let nobody = list(vec![dict(&mut t, vec![("damage", Value::Float(9.0))])]);

        let players = RosterKeys { player: HashMap::new(), bot: HashMap::new(), observer: HashMap::new() };
        let mut d = Decoder::new(Defs { version: "test".into(), types: t, entities: Vec::new(), hooks: HashMap::new(), players });
        d.clock = 100.0;
        assert!(!d.track_deeds);
        let mut tap = Tap::default();
        for (name, args) in [
            ("receiveArtilleryShots", salvo),
            ("receiveTorpedoes", launch),
            ("receiveShotKills", ends),
            ("receiveDamagesOnShip", hits),
            ("updateMinimapVisionInfo", there),
            ("updateMinimapVisionInfo", lost.clone()),
            ("updateMinimapVisionInfo", lost),
        ] {
            assert_eq!(tap.call(&d, 8, "Avatar", name, &args), Some(()), "{name}");
        }
        assert_eq!(tap.call(&d, 8, "Vehicle", "receiveDamagesOnShip", &nobody), None, "unreadable is no zero");
        let events: Vec<Event> = tap.take().into_iter().map(|e| e.event).collect();
        let ends: Vec<_> = events.iter().filter_map(|e| if let Event::End { shot, kind, code, .. } = e { Some((*shot, *kind, *code)) } else { None }).collect();
        // a torpedo is one by its launch and not by its code; an end nobody announced stays, as unknown
        assert_eq!(ends, [(11, Shot::Shell(500), 1), (12, Shot::Torpedo, 99), (12, Shot::Torpedo, 2), (99, Shot::Unknown, 4)]);
        assert!(events.contains(&Event::Salvo { owner: 7, ammo: 500, shots: vec![11], aim: (4.0, 2.0), left: 6.0, from: (1.0, 2.0), salvo: 1, barrel: Some(3) }));
        assert!(events.contains(&Event::Launch { owner: 7, ammo: 600, shots: vec![12], from: (1.0, 2.0), dir: (0.5, 2.0) }));
        assert_eq!(events.iter().filter(|e| **e == Event::Damage { ship: 8, by: 7, amount: 1200.0 }).count(), 2, "two equal hits of one moment are two");
        // the loss of its place is told once
        assert_eq!(events.iter().filter(|e| matches!(e, Event::Map { packed: 0, .. })).count(), 1);
        assert!(tap.take().is_empty());
    }
}
