//! `Avatar.updateMinimapVisionInfo`: ships on the minimap, most of them seen by others only. Coarse, and not mixed
//! into `positions` and `visibility`, which are what this client saw itself.
use super::{signals::side, Trace, Value};
use crate::live::defs::Type;

const EVERY: u32 = 2000;

impl Trace {
    pub(super) fn minimap(&mut self, clock: u32, list: &Value, types: &[Type]) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        let Some(list) = list.list() else { return self.channels.fail_as("minimap", "message") };
        // after a gap or a step back of the clock everything is said anew
        if std::mem::replace(&mut signals.map_breaks, self.breaks) != self.breaks {
            signals.maps.clear();
        }
        for item in list {
            let int = |key| item.field(types, key).and_then(Value::int);
            let (Some(id), Some(packed)) = (int("vehicleID"), int("packedData")) else {
                self.channels.fail_as("minimap", "item");
                continue;
            };
            if !self.roster.contains_key(&id) {
                self.channels.count("minimap", "unmapped");
                continue;
            }
            let bits = packed as u32;
            let (x, z, heading, lit) = ((bits & 2047) as u16, (bits >> 11 & 2047) as u16, (bits >> 22) as u8, bits >> 31 == 0);
            let (before, due) = signals.maps.get(&id).map_or((None, 0), |m| (Some(m.0), m.1));
            // a dark ship comes without a place; the few that have one are kept, as dark
            if before == Some(lit) && (lit || (x, z) == (0, 0)) {
                let skip = if !lit {
                    Some("same")
                } else if self.ships.get(&id).is_some_and(|s| s.visible == Some(true)) {
                    Some("in_view")
                } else {
                    (clock < due).then_some("spaced")
                };
                if let Some(why) = skip {
                    self.channels.count("minimap", why);
                    continue;
                }
            }
            if side!(self, signals, clock, state.minimap, id, x, z, heading, u8::from(lit)) {
                signals.maps.insert(id, (lit, clock + EVERY));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Last, Player, MAX_ROWS};
    use super::*;
    use serde_json::json;

    fn trace() -> Trace {
        let mut t = Trace { signals: Some(Box::default()), ..Default::default() };
        t.roster(0., &Player { id: 1, vehicle: Some(9), team: Some(1), ..Default::default() }, &[]);
        t
    }

    fn packed(x: u32, z: u32, h: u32, dark: u32) -> Value {
        Value::Int(i64::from(x | z << 11 | h << 22 | dark << 31))
    }

    fn say(t: &mut Trace, clock: u32, id: i64, bits: Value) {
        let types = [Type::Dict { allow_none: false, fields: vec![("vehicleID".into(), 0), ("packedData".into(), 0)] }];
        t.minimap(clock, &Value::List(0, vec![Value::Dict(0, vec![Value::Int(id), bits])]), &types);
    }

    #[test]
    fn minimap_keeps_every_change_and_a_place_every_two_seconds() {
        let mut t = trace();
        let (here, there, dark) = (|| packed(2047, 0, 255, 0), || packed(3, 2047, 1, 0), || packed(0, 0, 0, 1));
        say(&mut t, 1000, 9, here());
        say(&mut t, 1500, 9, there()); // too soon
        say(&mut t, 3000, 9, there());
        say(&mut t, 3100, 9, dark()); // a change is never too soon
        say(&mut t, 3200, 9, dark());
        say(&mut t, 3300, 9, packed(5, 6, 7, 1)); // dark, with a place
        say(&mut t, 3400, 9, here());
        t.ships.insert(9, Last { visible: Some(true), ..Default::default() });
        say(&mut t, 9000, 9, there()); // this client sees it itself
        say(&mut t, 9100, 9, dark());
        say(&mut t, 9200, 77, here()); // no seat of the roster
        say(&mut t, 9300, 9, Value::Bytes(vec![]));
        let rows: Vec<_> = t.state.minimap.iter().map(|r| (r.1, r.4, r.5, r.6, r.7)).collect();
        assert_eq!(rows, [
            (1000, 2047, 0, 255, 1), (3000, 3, 2047, 1, 1), (3100, 0, 0, 0, 0), (3300, 5, 6, 7, 0), (3400, 2047, 0, 255, 1), (9100, 0, 0, 0, 0),
        ]);
        assert!(t.state.positions.is_empty() && t.state.visibility.is_empty());
        assert_eq!(json!(t.channels)["minimap"]["counts"], json!({"in_view": 1, "item": 1, "same": 1, "spaced": 1, "unmapped": 1}));
        // the clock stepped back: the due time and the state of the segment before it are void
        t.breaks += 1;
        say(&mut t, 100, 9, dark());
        assert_eq!(t.state.minimap.last().unwrap().1, 100);
    }

    #[test]
    fn minimap_of_a_sunk_ship_stays_dark_with_the_place_the_game_gave() {
        let mut t = trace();
        say(&mut t, 1000, 9, packed(100, 200, 0, 0));
        t.ships.insert(9, Last { visible: Some(false), health: Some((Some(0.), Some(0))), ..Default::default() });
        say(&mut t, 1500, 9, packed(0, 0, 0, 1));
        say(&mut t, 2100, 9, packed(140, 200, 0, 1));
        assert_eq!(t.state.minimap.iter().map(|r| (r.4, r.7)).collect::<Vec<_>>(), [(100, 1), (0, 0), (140, 0)]);
    }

    #[test]
    fn minimap_stops_at_its_reserve_before_positions_do() {
        let mut t = trace();
        t.seq = MAX_ROWS - 4096 - 1;
        say(&mut t, 1000, 9, packed(1, 1, 0, 0));
        say(&mut t, 1100, 9, packed(0, 0, 0, 1));
        assert_eq!(t.state.minimap.len(), 1);
        let q = json!(t.channels);
        assert_eq!((&q["minimap"]["reason"], &q["minimap"]["truncated_clock_ms"]), (&json!("reserved"), &json!(1100)));
        assert!(!t.truncated && t.channels.allow("positions", t.seq, 1100, None), "a full channel here is not a full pack");
    }
}
