//! What everyone brought into the battle: the fitted slots, consumables and exterior out of the roster's
//! shipConfigDump, and the captain's learned skills. The first state stands in the seat's roster row, a later one that
//! differs is a row of `setup_changes`.
use super::{signals::side, Decoder, Entity, Obj, Sec, Trace, Value};
use serde_json::{json, Value as Json};

type Skills = Vec<Vec<u32>>;

const CHANGED: u8 = 1;
/// Slots emptied or ids gone, nothing new.
const CLEARED: u8 = 2;
/// The message before this one could not be read.
const CORRECTED: u8 = 3;
/// The first one since a gap or a step back of the clock.
const RECOVERED: u8 = 4;

#[derive(Clone, PartialEq)]
struct Config {
    ship: u32,
    mods: Vec<u32>,
    /// None: this version's layout is known up to the slots alone.
    carried: Option<Vec<u32>>,
    exterior: Option<Vec<u32>>,
}

struct Kept<T> {
    first: Option<(T, u32, Sec)>,
    now: Option<T>,
    revision: u32,
    failed: u32,
    unread: bool,
    breaks: u32,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self { first: None, now: None, revision: 0, failed: 0, unread: false, breaks: 0 }
    }
}

#[derive(Default)]
pub(super) struct Setup {
    config: Kept<Config>,
    skills: Kept<Skills>,
}

impl<T: Clone + PartialEq> Kept<T> {
    /// A state that was read, or None for one that could not be. Some when it differs from the one before: that one,
    /// the number of the change and why it came.
    fn take(&mut self, new: Option<&T>, clock: u32, sec: Sec, breaks: u32) -> Option<(T, u32, u8)> {
        let Some(new) = new else {
            self.failed = self.failed.saturating_add(1);
            self.unread = true;
            return None;
        };
        let unread = std::mem::take(&mut self.unread);
        let broken = std::mem::replace(&mut self.breaks, breaks) != breaks;
        let Some(old) = self.now.replace(new.clone()) else {
            self.first = Some((new.clone(), clock, sec));
            return None;
        };
        if old == *new {
            return None;
        }
        self.revision += 1;
        Some((old, self.revision, if broken { RECOVERED } else if unread { CORRECTED } else { CHANGED }))
    }
}

fn only_less(old: &[u32], new: &[u32]) -> bool {
    if old.len() == new.len() {
        old.iter().zip(new).all(|(a, b)| a == b || *b == 0)
    } else {
        new.len() < old.len() && new.iter().all(|id| old.contains(id))
    }
}

fn take<'a>(left: &mut &'a [u32], n: usize) -> Option<&'a [u32]> {
    let (head, rest) = left.split_at_checked(n)?;
    *left = rest;
    Some(head)
}

/// A count and that many words.
fn list<'a>(left: &mut &'a [u32]) -> Option<&'a [u32]> {
    let n = take(left, 1)?[0];
    take(left, n as usize)
}

/// `whole`: WG 15.11, read to the last word or not at all. Lesta 26.12 has the slots right after the hull's parts, and
/// what follows them is not known.
fn config(raw: &[u8], whole: bool) -> Option<Config> {
    let (words, rest) = raw.as_chunks::<4>();
    if !rest.is_empty() || words.len() > 1024 {
        return None;
    }
    let words: Vec<u32> = words.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let mut rest = &words[..];
    let left = &mut rest;
    let ship = take(left, 2)?[1]; // after the layout's version
    if take(left, 1)?[0] as usize != left.len() {
        return None;
    }
    list(left)?; // the hull's parts
    if !whole {
        let mods = list(left).filter(|m| m.len() <= 16 && m.iter().all(|id| *id == 0 || id & 0xffff == 0xcfb0))?;
        return Some(Config { ship, mods: mods.to_vec(), carried: None, exterior: None });
    }
    take(left, 1)?; // the external config's id
    let slots = take(left, 1).filter(|n| n[0] <= 16)?[0];
    let mut mods = Vec::with_capacity(slots as usize);
    for _ in 0..slots {
        let fitted = take(left, 1)?[0];
        if !list(left)?.contains(&fitted) && fitted != 0 {
            return None;
        }
        mods.push(fitted);
    }
    let exterior = list(left)?;
    take(left, 1)?; // its resupply
    let colours = take(left, 1)?[0] as usize;
    take(left, colours.checked_mul(2)?)?;
    take(left, 1)?;
    let carried = list(left)?;
    list(left)?; // ensigns
    list(left)?; // economic bonuses, their resupply
    take(left, 1)?;
    list(left)?; // battle cards
    list(left)?;
    take(left, 1)?; // the naval flag
    left.is_empty().then(|| Config { ship, mods, carried: Some(carried.to_vec()), exterior: Some(exterior.to_vec()) })
}

/// Standard base64, as Lesta wraps its config.
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let (mut held, mut bits, mut out) = (0u32, 0, Vec::with_capacity(text.len() / 4 * 3));
    for c in text.iter().take_while(|c| **c != b'=') {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// The six groups of learnedSkills as they came, one a class of ship.
fn six(groups: impl Iterator<Item = Option<Vec<u32>>>) -> Option<Skills> {
    let groups = groups.take(7).collect::<Option<Skills>>()?;
    (groups.len() == 6 && groups.iter().all(|g| g.len() <= 64)).then_some(groups)
}

fn skills_of(value: &Value, types: &[crate::live::defs::Type]) -> Option<Skills> {
    let id = |n: &Value| n.int().and_then(|n| u32::try_from(n).ok());
    six(value.field(types, "learnedSkills")?.list()?.iter().map(|g| g.list()?.iter().map(id).collect()))
}

fn skills_in(crew: &Obj) -> Option<Skills> {
    let Obj::Dict(crew) = crew else { return None };
    let Obj::Seq(groups) = &crew.iter().find(|(k, _)| *k == Obj::Bytes(b"learnedSkills".to_vec()))?.1 else { return None };
    let id = |n: &Obj| if let Obj::Int(n) = n { u32::try_from(*n).ok() } else { None };
    six(groups.iter().map(|g| if let Obj::Seq(g) = g { g.iter().map(id).collect() } else { None }))
}

impl Trace {
    /// One seat of a roster message, after it was found to be the same player's as before.
    pub(super) fn roster_setup(&mut self, id: i64, clock: u32, fields: &[(&str, &Obj)]) {
        let Some(wg) = self.signals.as_ref().map(|s| s.wg) else { return };
        for &(name, value) in fields {
            match (name, value) {
                ("shipConfigDump", Obj::Bytes(raw)) if wg => self.configured(id, clock, config(raw, true)),
                ("k38", Obj::Ext(text)) if !wg => self.configured(id, clock, base64(text).and_then(|raw| config(&raw, false))),
                ("shipConfigDump", _) if wg => self.configured(id, clock, None),
                ("k38", _) if !wg => self.configured(id, clock, None),
                ("k9", crew) if !wg => self.learned(id, clock, skills_in(crew)),
                _ => {}
            }
        }
    }

    /// The ship entity's own copy of the skills: WG sends them no earlier than the ship itself.
    pub(super) fn ship_skills(&mut self, d: &Decoder, ent: &Entity, id: i64, clock: u32) {
        if !self.reads_wg() {
            return;
        }
        if let Some(crew) = ent.get(&d.defs, "crewModifiersCompactParams") {
            self.learned(id, clock, skills_of(crew, &d.defs.types));
        }
    }

    fn configured(&mut self, id: i64, clock: u32, new: Option<Config>) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        if new.is_none() {
            self.channels.fail("config");
        }
        let kept = &mut signals.setups.entry(id).or_default().config;
        let Some((old, revision, reason)) = kept.take(new.as_ref(), clock, self.sec, self.breaks) else { return };
        let Some(new) = new else { return };
        let (mut mask, mut less, mut values) = (0u8, true, serde_json::Map::new());
        let lists = [
            ("mods", Some(&old.mods), Some(&new.mods)),
            ("carried", old.carried.as_ref(), new.carried.as_ref()),
            ("exterior", old.exterior.as_ref(), new.exterior.as_ref()),
        ];
        for (bit, (key, old, new)) in lists.into_iter().enumerate() {
            if old != new {
                mask |= 1 << bit;
                less &= old.zip(new).is_some_and(|(old, new)| only_less(old, new));
                values.insert(key.into(), json!(new));
            }
        }
        if old.ship != new.ship {
            (mask, less) = (mask | 8, false);
            values.insert("config_ship".into(), new.ship.into());
        }
        let reason = if less && reason == CHANGED { CLEARED } else { reason };
        side!(self, signals, clock, state.setup_changes, id, 0, revision, mask, Json::Object(values), reason);
    }

    fn learned(&mut self, id: i64, clock: u32, new: Option<Skills>) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        if new.is_none() {
            self.channels.fail("skills");
        }
        let kept = &mut signals.setups.entry(id).or_default().skills;
        let Some((old, revision, reason)) = kept.take(new.as_ref(), clock, self.sec, self.breaks) else { return };
        let Some(new) = new else { return };
        let less = old.iter().zip(&new).all(|(old, new)| only_less(old, new));
        let reason = if less && reason == CHANGED { CLEARED } else { reason };
        side!(self, signals, clock, state.setup_changes, id, 1, revision, 1, json!({ "skills": new }), reason);
    }

    /// The first states into the finished roster. Only here: `seats` is also what the live model is told.
    pub(super) fn add_setups(&self, seats: &mut [Json]) {
        let Some(signals) = &self.signals else { return };
        let none = Setup::default();
        for seat in seats {
            let own = seat["seat_id"].as_i64().and_then(|id| signals.setups.get(&id)).unwrap_or(&none);
            let config = own.config.first.as_ref();
            seat["mods"] = json!(config.map(|c| &c.0.mods));
            seat["carried"] = json!(config.map(|c| &c.0.carried));
            seat["exterior"] = json!(config.map(|c| &c.0.exterior));
            seat["config_ship"] = json!(config.map(|c| c.0.ship));
            seat["config_clock_ms"] = json!(config.map(|c| c.1));
            seat["config_sec"] = json!(config.and_then(|c| c.2));
            let skills = own.skills.first.as_ref();
            seat["skills"] = json!(skills.map(|s| &s.0));
            seat["skills_clock_ms"] = json!(skills.map(|s| s.1));
            seat["skills_sec"] = json!(skills.and_then(|s| s.2));
            for (key, failed) in [("config_failed", own.config.failed), ("skills_failed", own.skills.failed)] {
                if failed > 0 {
                    seat[key] = failed.into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::decoder::Player;

    const SHIP: u32 = 4_000_000_001;

    /// A 15.11 config of ship `SHIP` with these mods (each slot offers 11, 12 and 13), as the game packs it.
    pub(super) fn packed(mods: &[u32], carried: &[u32]) -> Vec<u8> {
        let list = |ids: &[u32]| [&[ids.len() as u32], ids].concat();
        let slots: Vec<u32> = mods.iter().flat_map(|m| [*m, 3, 11, 12, 13]).collect();
        let body = [
            list(&[901, 902]), vec![0, mods.len() as u32], slots, list(&[801, 802]), vec![1, 1, 5, 6, 0], list(carried), list(&[]),
            list(&[701]), vec![0], list(&[601]), list(&[0; 8]), vec![77],
        ]
        .concat();
        [vec![1, SHIP, body.len() as u32], body].concat().iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn trace() -> Trace {
        Trace { signals: Some(Box::new(super::super::signals::Signals { wg: true, ..Default::default() })), ..Default::default() }
    }

    fn told(t: &mut Trace, player: i64, ship: i64, clock: f64, raw: Vec<u8>) {
        let p = Player { id: player, vehicle: Some(ship), team: Some(0), ..Default::default() };
        t.roster(clock, &p, &[("shipConfigDump", &Obj::Bytes(raw))]);
    }

    #[test]
    fn setup_config_is_read_to_the_last_word_or_not_at_all() {
        let raw = packed(&[11, 0, 13], &[501, 502]);
        let c = config(&raw, true).unwrap();
        assert_eq!((c.ship, c.mods, c.carried, c.exterior), (SHIP, vec![11, 0, 13], Some(vec![501, 502]), Some(vec![801, 802])));
        // one word more and one less, with and without the count in front corrected
        for change in [-1i64, 1] {
            let mut words: Vec<u8> = raw.clone();
            if change > 0 { words.extend([0; 4]) } else { words.truncate(raw.len() - 4) }
            assert!(config(&words, true).is_none());
            words[8..12].copy_from_slice(&((raw.len() as i64 / 4 - 3 + change) as u32).to_le_bytes());
            assert!(config(&words, true).is_none(), "{change}");
        }
        assert!(config(&raw[..raw.len() - 1], true).is_none());
        assert!(config(&[], true).is_none());
        // a fitted id the slot does not offer
        assert!(config(&packed(&[14], &[]), true).is_none());
        // a count larger than what is left
        let mut huge = raw;
        huge[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(config(&huge, true).is_none());
    }

    #[test]
    fn setup_lesta_config_gives_its_slots_alone() {
        assert_eq!(base64(b"AQAAAP/+").unwrap(), [1, 0, 0, 0, 255, 254]);
        assert_eq!(base64(b"AQ==").unwrap(), [1]);
        assert!(base64(b"A*").is_none());
        let words = [1u32, SHIP, 7, 2, 90, 91, 2, 0xf8e2_cfb0, 0, 5];
        let raw: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let c = config(&raw, false).unwrap();
        assert_eq!((c.mods, c.carried, c.exterior), (vec![0xf8e2_cfb0, 0], None, None));
        let mut other = raw;
        other[28..32].copy_from_slice(&0xf8e2_6fb0u32.to_le_bytes());
        assert!(config(&other, false).is_none());
    }

    #[test]
    fn setup_repeats_say_nothing_and_changes_say_what_and_why() {
        let mut t = trace();
        let (a, b, none) = (packed(&[11, 0], &[501]), packed(&[12, 0], &[501]), packed(&[0, 0], &[501]));
        told(&mut t, 1, 9, 1., a.clone());
        told(&mut t, 1, 9, 2., a);
        told(&mut t, 1, 9, 3., b.clone());
        // a message without the field clears nothing
        t.roster(3.5, &Player { id: 1, vehicle: Some(9), ..Default::default() }, &[]);
        told(&mut t, 1, 9, 4., none);
        told(&mut t, 1, 9, 5., vec![1, 2, 3]);
        told(&mut t, 1, 9, 6., b.clone());
        t.breaks += 1;
        told(&mut t, 1, 9, 7., b);
        t.breaks += 1;
        told(&mut t, 1, 9, 8., packed(&[13, 0], &[502]));
        let rows: Vec<_> = t.state.setup_changes.iter().map(|r| (r.1, r.3, r.4, r.5, r.6, r.7.to_string(), r.8)).collect();
        let text = |s: &str| s.to_string();
        assert_eq!(rows, [
            (3000, 9, 0, 1, 1, text(r#"{"mods":[12,0]}"#), CHANGED),
            (4000, 9, 0, 2, 1, text(r#"{"mods":[0,0]}"#), CLEARED),
            (6000, 9, 0, 3, 1, text(r#"{"mods":[12,0]}"#), CORRECTED),
            (8000, 9, 0, 4, 3, text(r#"{"carried":[502],"mods":[13,0]}"#), RECOVERED),
        ]);
        assert!(t.state.setup_changes.iter().all(|r| r.2 == t.seq), "a row here takes no sequence number");
        let mut seats = [json!({"seat_id":9}), json!({"seat_id":10})];
        t.add_setups(&mut seats);
        assert_eq!(seats[0]["mods"], json!([11, 0]));
        assert_eq!((&seats[0]["config_clock_ms"], &seats[0]["config_failed"]), (&json!(1000), &json!(1)));
        assert_eq!(seats[0]["config_ship"], SHIP);
        assert!(seats[1]["mods"].is_null() && seats[1].get("config_failed").is_none(), "not seen is not a failure");
        assert_eq!(json!(t.channels)["config"]["errors"], 1);
    }

    #[test]
    fn setup_twins_of_one_side_keep_their_own_and_a_rebound_ship_keeps_none() {
        let mut t = trace();
        told(&mut t, 1, 9, 1., packed(&[11], &[]));
        told(&mut t, 2, 10, 1., packed(&[12], &[]));
        let mut seats = [json!({"seat_id":9}), json!({"seat_id":10})];
        t.add_setups(&mut seats);
        assert_eq!((&seats[0]["mods"], &seats[1]["mods"]), (&json!([11]), &json!([12])));
        // another player on the same ship id: the seat is out, and nothing of theirs is taken for a change
        told(&mut t, 3, 9, 2., packed(&[13], &[]));
        assert!(t.roster[&9].conflict && t.state.setup_changes.is_empty());
    }

    #[test]
    fn setup_skills_need_all_six_groups() {
        let group = |ids: &[u32]| Some(ids.to_vec());
        assert!(six([group(&[1]), group(&[]), group(&[]), group(&[]), group(&[])].into_iter()).is_none());
        assert!(six([group(&[1]), None, group(&[]), group(&[]), group(&[]), group(&[])].into_iter()).is_none());
        let all = |first: &[u32]| six([group(first), group(&[]), group(&[]), group(&[]), group(&[]), group(&[])].into_iter());
        let mut t = trace();
        for (clock, ids) in [(1000, &[3, 4][..]), (2000, &[3, 4]), (3000, &[3, 5]), (4000, &[3])] {
            t.learned(9, clock, all(ids));
        }
        let rows: Vec<_> = t.state.setup_changes.iter().map(|r| (r.1, r.4, r.5, r.7["skills"][0].to_string(), r.8)).collect();
        assert_eq!(rows, [(3000, 1, 1, "[3,5]".to_string(), CHANGED), (4000, 1, 2, "[3]".to_string(), CLEARED)]);
    }
}
