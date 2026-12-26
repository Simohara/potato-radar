//! `Vehicle.setConsumables`: what a ship has left of each consumable and how long until the next, told whenever the
//! ship comes into view.
use super::{signals::side, Int, Obj, Trace, Value};
use crate::live::pickle;

/// In the order of the mask's bits and of the columns: the count, then four times.
const FIELDS: [&str; 5] = ["numConsumables", "workTimeLeft", "reloadTimeLeft", "preparationTimeLeft", "workPreparationTimeLeft"];
const CAPACITY: u8 = 32;
const STATE: u8 = 64;

/// A bit of `mask` tells that the game sent the field; its value is None when it could not be used.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Slot {
    kind: u8,
    state: Int,
    /// The count as sent (-1 and 0 are the game's own), the times in milliseconds.
    left: [Int; 5],
    capacity: Option<f64>,
    mask: u8,
}

fn get<'a>(dict: Option<&'a Obj>, key: &str) -> Option<&'a Obj> {
    let Obj::Dict(items) = dict? else { return None };
    items.iter().rfind(|(k, _)| matches!(k, Obj::Bytes(k) if k == key.as_bytes())).map(|(_, v)| v)
}

fn float(value: &Obj) -> Option<f64> {
    match value {
        Obj::Float(v) => Some(*v).filter(|v| v.is_finite()),
        Obj::Int(v) => Some(*v as f64),
        _ => None,
    }
}

/// One slot, and whether it says what no slot has said so far: `enabled` false, `selected` true.
fn slot(item: &Obj) -> Option<(Slot, bool, bool)> {
    let Obj::Seq(pair) = item else { return None };
    let [Obj::Int(kind), dump] = pair.as_slice() else { return None };
    let life = get(Some(dump), "lifecycleDump");
    let context = get(life, "contextDump");
    let mut slot = Slot { kind: u8::try_from(*kind).ok()?, state: None, left: [None; 5], capacity: None, mask: 0 };
    if let Some(state) = get(life, "currentStateId") {
        slot.mask |= STATE;
        slot.state = if let Obj::Int(n) = state { Some(*n) } else { None };
    }
    for (i, key) in FIELDS.into_iter().enumerate() {
        let Some(value) = get(context, key) else { continue };
        slot.mask |= 1 << i;
        slot.left[i] = match value {
            Obj::Int(n) if i == 0 => Some(*n).filter(|n| i32::try_from(*n).is_ok()),
            _ if i == 0 => None,
            _ => float(value).filter(|s| s.abs() <= 86400.).map(|s| (s * 1000.).round() as i64),
        };
    }
    if let Some(capacity) = get(context, "capacity") {
        slot.mask |= CAPACITY;
        slot.capacity = float(capacity);
    }
    Some((slot, get(context, "enabled") == Some(&Obj::Bool(false)), get(context, "selected") == Some(&Obj::Bool(true))))
}

/// The slots in their order; None in place of one that could not be read.
fn slots(blob: &Value) -> Option<Vec<Option<(Slot, bool, bool)>>> {
    let (Value::Bytes(raw) | Value::Str(raw)) = blob else { return None };
    let dump = pickle::roster(raw, true).ok()?;
    let Obj::Seq(items) = get(Some(&dump), "consumablesDict")? else { return None };
    (items.len() <= 16).then(|| items.iter().map(slot).collect())
}

impl Trace {
    pub(super) fn stock(&mut self, id: i64, clock: u32, blob: &Value) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        let Some(slots) = slots(blob) else { return self.channels.fail_as("stock", "message") };
        let Some(ship) = signals.ships.get_mut(&id) else { return self.channels.fail_as("stock", "no_ship") };
        ship.stock.resize(slots.len(), None);
        for (n, read) in slots.into_iter().enumerate() {
            let Some((slot, disabled, selected)) = read else {
                self.channels.fail_as("stock", "slot");
                continue;
            };
            for (what, odd) in [("disabled", disabled), ("selected", selected)] {
                if odd {
                    self.channels.count("stock", what);
                }
            }
            if ship.stock[n].as_ref() == Some(&slot) {
                self.channels.count("stock", "same");
                continue;
            }
            let ([count, work, reload, prep, work_prep], capacity) = (slot.left, slot.capacity);
            if side!(self, signals, clock, state.stock, id, ship.segment, n as u8, slot.kind, slot.state, count, work, reload, prep, work_prep, capacity, slot.mask) {
                ship.stock[n] = Some(slot);
            }
        }
    }

    /// The ship an 11 byte onConsumableUsed names, beside the row of `consumables` just written: both have its number.
    pub(super) fn consumable_target(&mut self, clock: u32, id: i64, target: u32) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        let target = i64::from(target);
        if self.roster.contains_key(&target) {
            side!(self, signals, clock, events.consumable_targets, id, target);
        } else {
            self.channels.count("consumable_targets", "unmapped");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{signals::Signals, Player};
    use super::*;
    use serde_json::json;

    fn text(s: &str) -> Vec<u8> {
        [b"U", &[s.len() as u8][..], s.as_bytes()].concat()
    }

    /// One slot as the server pickles it: the type, then (key, opcode and value) of the context.
    fn pickled(slots: &[(u8, &[(&str, &[u8])])]) -> Value {
        let dict = |items: Vec<Vec<u8>>| [b"}(".to_vec(), items.concat(), b"u".to_vec()].concat();
        let slot = |(kind, context): &(u8, &[(&str, &[u8])])| {
            let context = dict(context.iter().map(|(k, v)| [text(k), v.to_vec()].concat()).collect());
            let life = dict(vec![[text("currentStateId"), b"K\x04".to_vec()].concat(), [text("contextDump"), context].concat()]);
            [vec![b'K', *kind], dict(vec![[text("lifecycleDump"), life].concat()]), b"\x86".to_vec()].concat()
        };
        let list = [b"](".to_vec(), slots.iter().map(slot).collect::<Vec<_>>().concat(), b"e".to_vec()].concat();
        Value::Bytes([b"\x80\x02".to_vec(), dict(vec![[text("consumablesDict"), list].concat()]), b".".to_vec()].concat())
    }

    const HALF: &[u8] = b"G\x40\x45\x40\x00\x00\x00\x00\x00"; // 42.5

    #[test]
    fn stock_keeps_zero_minus_one_and_missing_apart() {
        let message = pickled(&[
            (0, &[("numConsumables", b"J\xff\xff\xff\xff"), ("reloadTimeLeft", HALF), ("enabled", b"\x88"), ("selected", b"\x89")]),
            (4, &[("numConsumables", b"K\x00"), ("workTimeLeft", b"K\x00"), ("enabled", b"\x89")]),
            (6, &[("capacity", HALF), ("workTimeLeft", b"N")]),
        ]);
        let read: Vec<_> = slots(&message).unwrap().into_iter().map(Option::unwrap).collect();
        let slot = |kind, left, capacity, mask| Slot { kind, state: Some(4), left, capacity, mask };
        assert_eq!(read, [
            (slot(0, [Some(-1), None, Some(42_500), None, None], None, 64 + 1 + 4), false, false),
            (slot(4, [Some(0), Some(0), None, None, None], None, 64 + 1 + 2), true, false),
            (slot(6, [None; 5], Some(42.5), 64 + 32 + 2), false, false),
        ]);
        assert!(slots(&Value::Bytes(b"\x80\x02K\x01.".to_vec())).is_none());
        assert!(slots(&Value::Bytes(b"\x80\x02cos\nsystem\n(U\x02lstR.".to_vec())).is_none(), "nothing is called");
    }

    #[test]
    fn stock_says_a_value_once_a_visit_and_once_more_on_the_next() {
        let mut t = Trace { signals: Some(Box::default()), ..Default::default() };
        let ready: &[(&str, &[u8])] = &[("numConsumables", b"K\x02")];
        let used: &[(&str, &[u8])] = &[("numConsumables", b"K\x01"), ("reloadTimeLeft", HALF)];
        let mut say = |clock: u32, comes: bool, message: Value| {
            if comes {
                t.signals.as_deref_mut().unwrap().comes(9, clock);
            }
            t.stock(9, clock, &message);
            t.state.stock.len()
        };
        assert_eq!(say(1, true, pickled(&[(0, ready), (4, ready)])), 2);
        assert_eq!(say(2, false, pickled(&[(0, ready), (4, ready)])), 2);
        assert_eq!(say(3, false, pickled(&[(0, used), (4, ready)])), 3);
        assert_eq!(say(4, true, pickled(&[(0, used), (4, ready)])), 5);
        assert_eq!(say(5, false, Value::Int(1)), 5);
        // used out of sight: the next visit has one less, and no use is made up for it
        assert_eq!(say(6, true, pickled(&[(0, ready), (4, used)])), 7);
        assert!(t.events.consumables.is_empty());
        let rows = json!(t.state.stock);
        assert_eq!(rows[2], json!([null, 3, 0, 9, 1, 0, 0, 4, 1, null, 42500, null, null, null, 69]));
        assert_eq!(rows[3], json!([null, 4, 0, 9, 2, 0, 0, 4, 1, null, 42500, null, null, null, 69]));
        assert_eq!(json!(t.channels)["stock"]["counts"], json!({"same": 3, "message": 1}));
    }

    #[test]
    fn stock_consumable_uses_read_their_type_and_target_by_length() {
        let on = |signals: bool| {
            let mut t = Trace { signals: signals.then(Box::<Signals>::default), ..Default::default() };
            t.roster(1., &Player { id: 1, vehicle: Some(913_655), team: Some(0), ..Default::default() }, &[]);
            let mut told = |raw: &[u8]| t.consumable(2., 9, &[Value::Bytes(raw.to_vec()), Value::Float(30.)], "onConsumableUsed");
            told(&[1, 7]);
            told(b"\x03\x3c\x00\xf7\xf0\x0d\x00\x00\x00\x00\x00"); // on a ship of the roster
            told(b"\x03\x3c\x00\x01\x00\x00\x00\x00\x00\x00\x00"); // on one that is not
            told(b"\x02\x05\x00\x00\x00\x00\x00\x00\x00\x00");
            told(&[1, 7, 7]);
            told(&[1, 8]);
            told(&[1, 8]); // twice at the same moment: two uses
            t
        };
        let t = on(true);
        let kinds: Vec<_> = t.events.consumables.iter().map(|r| r.5).collect();
        assert_eq!(kinds, [Some(7), Some(60), Some(60), Some(5), None, Some(8), Some(8)]);
        let parent = t.events.consumables[1].2;
        assert_eq!(json!(t.events.consumable_targets), json!([[null, 2000, parent, 9, 913_655]]));
        let q = json!(t.channels);
        assert_eq!((&q["consumables"]["errors"], &q["consumables"]["counts"]), (&json!(1), &json!({"length": 1})));
        assert_eq!(q["consumable_targets"]["counts"], json!({"unmapped": 1}));
        // not shared: the type is right as well, and nothing else is said
        let t = on(false);
        assert_eq!(t.events.consumables.iter().map(|r| r.5).collect::<Vec<_>>(), kinds);
        assert!(t.events.consumable_targets.is_empty() && json!(t.channels)["consumables"].get("counts").is_none());
    }
}
