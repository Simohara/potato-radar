//! The local countdown reads just the equipment and skills through setup.rs without enabling these channels.
//!
//! These rows take no sequence number. `Trace::seq` decides when motion and positions are thinned, and the live win
//! model reads those: a row here must not move that moment. Each carries the number of the older row before it.
use super::{ms, setup::Setup, stock::Slot, Decoder, Entity, Trace, Value, MAX_SEATS};
use crate::live::defs::Type;
use std::collections::BTreeMap;

/// Every channel of this kind, and whether WG 15.11 and Lesta 26.12 have it.
const CHANNELS: &[(&str, bool, bool)] = &[
    ("config", true, true),
    ("skills", true, true),
    ("setup_changes", true, true),
    ("stock", true, false),
    ("consumable_targets", true, false),
    ("minimap", true, false),
    ("weapon", true, false),
    ("weapon_state", true, false),
    ("ammo", true, false),
    ("air_targets", true, false),
    ("main_squadron", true, false),
    ("manual_aa", true, false),
    ("aimed_aa", true, false),
    ("special", true, false),
];

/// What one ship last said, so that a repeat of it is not a row.
#[derive(Default)]
pub(super) struct Ship {
    /// How many times it has come into view.
    pub(super) segment: u32,
    pub(super) created: u32,
    pub(super) stock: Vec<Option<Slot>>,
    /// `combat::STATES`.
    pub(super) states: [Option<i64>; 3],
}

#[derive(Default)]
pub(super) struct Signals {
    /// Exact versions, each compared with its replays packet by packet: a new client is added once that has been done.
    pub(super) wg: bool,
    /// Rows written so far: together with `Trace::seq` they count against the pack's limit.
    pub(super) rows: u32,
    pub(super) setups: BTreeMap<i64, Setup>,
    pub(super) ships: BTreeMap<i64, Ship>,
    /// Of every ship on the minimap: lit or dark, and when its next place is due.
    pub(super) maps: BTreeMap<i64, (bool, u32)>,
    /// `Trace::breaks` as `maps` has it.
    pub(super) map_breaks: u32,
}

impl Signals {
    /// The ship came into view: whatever it says next is said again, changed or not.
    pub(super) fn comes(&mut self, id: i64, clock: u32) {
        if self.ships.len() < MAX_SEATS || self.ships.contains_key(&id) {
            let ship = self.ships.entry(id).or_default();
            *ship = Ship { segment: ship.segment + 1, created: clock, ..Ship::default() };
        }
    }
}

/// `row!` for these channels: true when the row was written. A full trace is told in the channel alone.
macro_rules! side {
    ($trace:ident, $signals:ident, $clock:expr, $group:ident.$key:ident, $($value:expr),+) => {{
        let room = $trace.channels.allow(stringify!($key), $trace.seq + $signals.rows, $clock, $trace.sec);
        if room {
            $signals.rows += 1;
            $trace.$group.$key.push(($trace.sec, $clock, $trace.seq, $($value),+));
        }
        room
    }};
}
pub(super) use side;

impl Decoder {
    /// `enable_research` and these channels with it, before the first packet.
    pub fn enable_signals(&mut self) {
        self.enable_research();
        let (wg, lesta) = (self.defs.version == "15_11_0", self.defs.version == "26_12_0");
        let Some(trace) = self.research.as_deref_mut() else { return };
        for &(key, in_wg, in_lesta) in CHANNELS {
            trace.channels.support(key, wg && in_wg || lesta && in_lesta);
        }
        if wg || lesta {
            trace.signals = Some(Box::new(Signals { wg, ..Signals::default() }));
        }
    }
}

impl Trace {
    /// A ship in view was created, or one of its properties came.
    pub(super) fn ship_signals(&mut self, d: &Decoder, ent: &Entity, id: i64, kind: u32, data: &[u8], clock: u32) {
        let shared = self.reads_wg();
        if !shared && self.opening.is_none() {
            return;
        }
        if shared && kind == 5 {
            self.signals.as_mut().expect("read above").comes(id, clock);
        }
        let index = data.get(4..8).filter(|_| kind == 7).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")) as usize);
        let changed = index.and_then(|i| d.defs.entities[ent.def].client.get(i)).map(|(name, _)| name.as_str());
        if kind != 7 || changed == Some("crewModifiersCompactParams") {
            self.ship_skills(d, ent, id, clock);
        }
        if shared && kind != 0x23 && d.me().and_then(|p| p.vehicle) != Some(id) {
            self.ship_states(d, ent, id, changed.filter(|_| kind == 7), clock);
        }
    }

    /// The channel a method call belongs to while these channels are recorded. `own`: it is the player's own ship's.
    pub(in super::super) fn signal_of(&self, entity: &str, method: &str, own: bool) -> Option<&'static str> {
        self.reads_wg().then_some(())?;
        Self::signal_named(entity, method, own)
    }

    /// `signal_of` by the names alone.
    pub(in super::super) fn signal_named(entity: &str, method: &str, own: bool) -> Option<&'static str> {
        Some(match (entity, method) {
            ("Vehicle", "setConsumables") => "stock",
            ("Avatar", "updateMinimapVisionInfo") => "minimap",
            ("Vehicle", _) if own => return None,
            ("Vehicle", "onWeaponStateSwitched") => "weapon_state",
            ("Vehicle", "setAmmoForWeapon") => "ammo",
            ("Vehicle", "onManualAirFireSet") => "manual_aa",
            ("Vehicle", "onAirDefenseAimedFireStateChanged") => "aimed_aa",
            ("Vehicle", "uniqueTriggerActivated") => "special",
            _ => return None,
        })
    }

    /// `args`: None when they could not be read.
    pub(in super::super) fn signal(&mut self, clock: f64, id: i64, channel: &'static str, args: Option<&[Value]>, types: &[Type]) {
        let (Some(clock), Some(args)) = (ms(clock), args) else { return self.channels.fail_as(channel, "message") };
        match (channel, args) {
            ("stock", [blob]) => self.stock(id, clock, blob),
            // the second list has come empty every time
            ("minimap", [ships, _]) => self.minimap(clock, ships, types),
            ("stock" | "minimap", _) => self.channels.fail_as(channel, "message"),
            _ => self.combat(id, clock, channel, args),
        }
    }

    /// `signals` where the client is the WG version all of them were checked on.
    pub(super) fn reads_wg(&self) -> bool {
        self.signals.as_ref().is_some_and(|s| s.wg)
    }
}
