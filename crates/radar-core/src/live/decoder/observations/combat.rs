//! What the other ships show of their weapons, squadrons, anti-aircraft fire and special skills. The player's own ship
//! is left out: the game says more of it than of anyone else.
use super::{signals::side, Decoder, Entity, Trace, Value};

/// Properties of a ship, and the channel of each.
const STATES: [(&str, &str); 3] =
    [("selectedWeapon", "weapon"), ("hasAirTargetsInRange", "air_targets"), ("hasActiveMainSquadron", "main_squadron")];

/// `uniqueSkillId` after `UniqueSkillTrigger`, as `special` numbers it: its place here, from 1. Append only. Any other
/// is counted and its text is not kept.
const SKILLS: [&str; 20] = [
    "Damage1", "FireFloodDamage", "FirstKill", "Flood1", "Health1", "InstantKill1", "Kills1", "PotentialDamage1", "RageMode1", "Ribbon",
    "Ribbon1", "RibbonFrag1", "Ribbons1", "Ribbons2", "Ribbons3", "Ribbons4", "TorpedoDamage1", "TorpedoHits", "TorpedoesHit1", "UniqueDamage1",
];

/// Within this of coming into view, a call tells the state the ship is in and not that it just did something.
const SYNC: u32 = 1000;

const FIRST: u8 = 0;
const CHANGED: u8 = 1;
const BACK: u8 = 2;

pub(super) fn channel_of(property: &str) -> Option<&'static str> {
    STATES.iter().find(|(name, _)| *name == property).map(|(_, channel)| *channel)
}

impl Trace {
    /// `changed`: the one property a packet brought, None when the ship came with all of them.
    pub(super) fn ship_states(&mut self, d: &Decoder, ent: &Entity, id: i64, changed: Option<&str>, clock: u32) {
        for (n, (name, channel)) in STATES.into_iter().enumerate() {
            if changed.is_some_and(|c| c != name) {
                continue;
            }
            let Some(value) = ent.get(&d.defs, name).and_then(Value::int) else { continue };
            self.ship_state(id, n, channel, value, clock);
        }
    }

    fn ship_state(&mut self, id: i64, n: usize, channel: &'static str, value: i64, clock: u32) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        let Some(ship) = signals.ships.get_mut(&id) else { return };
        let why = match ship.states[n] {
            Some(old) if old == value => return self.channels.count(channel, "same"),
            Some(_) => CHANGED,
            None if ship.segment > 1 => BACK,
            None => FIRST,
        };
        let segment = ship.segment;
        let kept = match n {
            0 => side!(self, signals, clock, state.weapon, id, segment, why, value),
            1 => side!(self, signals, clock, state.air_targets, id, segment, why, value),
            _ => side!(self, signals, clock, state.main_squadron, id, segment, why, value),
        };
        if kept {
            ship.states[n] = Some(value);
        }
    }

    pub(super) fn combat(&mut self, id: i64, clock: u32, channel: &'static str, args: &[Value]) {
        let Some(signals) = self.signals.as_deref_mut() else { return };
        let (segment, sync) = signals.ships.get(&id).map_or((0, 0), |s| (s.segment, u8::from(clock.checked_sub(s.created).is_some_and(|t| t <= SYNC))));
        match (channel, args) {
            ("weapon_state", [Value::Int(a), Value::Int(b)]) => side!(self, signals, clock, events.weapon_state, id, segment, *a, *b, sync),
            ("ammo", [Value::Int(weapon), Value::Int(params), Value::Int(reload)]) => {
                side!(self, signals, clock, events.ammo, id, segment, *weapon, *params, *reload, sync)
            }
            // the number that comes with it is of no known meaning and not kept
            ("manual_aa", [_]) => side!(self, signals, clock, events.manual_aa, id, segment),
            ("aimed_aa", [Value::Int(charge), Value::Int(source)]) => side!(self, signals, clock, events.aimed_aa, id, segment, *charge, *source),
            ("special", [Value::Str(name) | Value::Bytes(name), Value::List(_, items), Value::Int(sort)]) => {
                let known = std::str::from_utf8(name).ok().and_then(|n| n.strip_prefix("UniqueSkillTrigger")).and_then(|n| SKILLS.iter().position(|s| *s == n));
                let Some(known) = known else { return self.channels.count("special", "unknown") };
                side!(self, signals, clock, events.special, id, segment, known as u8 + 1, *sort, items.len())
            }
            _ => {
                self.channels.fail_as(channel, "message");
                false
            }
        };
    }

    /// Rows of the player's own ship from before the roster said which one it is.
    pub(super) fn drop_own(&mut self, own: i64) {
        macro_rules! drop { ($($group:ident.$key:ident),+) => { $(self.$group.$key.retain(|r| r.3 != own);)+ }; }
        drop!(state.weapon, state.air_targets, state.main_squadron);
        drop!(events.weapon_state, events.ammo, events.manual_aa, events.aimed_aa, events.special);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn trace() -> Trace {
        let mut t = Trace { signals: Some(Box::default()), ..Default::default() };
        t.signals.as_deref_mut().unwrap().comes(9, 0);
        t
    }

    #[test]
    fn combat_states_say_first_change_and_return() {
        let mut t = trace();
        for (clock, value) in [(0, 0), (100, 0), (200, 1), (300, 0)] {
            t.ship_state(9, 0, "weapon", value, clock);
        }
        t.signals.as_deref_mut().unwrap().comes(9, 400);
        t.ship_state(9, 0, "weapon", 0, 400);
        t.ship_state(9, 1, "air_targets", 1, 400);
        t.ship_state(8, 1, "air_targets", 1, 400); // never came into view
        assert_eq!(json!(t.state.weapon), json!([[null, 0, 0, 9, 1, 0, 0], [null, 200, 0, 9, 1, 1, 1], [null, 300, 0, 9, 1, 1, 0], [null, 400, 0, 9, 2, 2, 0]]));
        assert_eq!(t.state.air_targets.len(), 1);
        assert_eq!(json!(t.channels)["weapon"]["counts"], json!({"same": 1}));
    }

    #[test]
    fn combat_calls_keep_their_codes_and_mark_what_comes_with_the_ship() {
        let mut t = trace();
        let int = |n: &[i64]| n.iter().map(|n| Value::Int(*n)).collect::<Vec<_>>();
        t.combat(9, 0, "ammo", &int(&[0, 4_000_000_001, 0]));
        t.combat(9, 1000, "ammo", &int(&[0, 7, 0]));
        t.combat(9, 1001, "ammo", &int(&[2, 7, 1]));
        t.combat(9, 1001, "weapon_state", &int(&[3, 255]));
        t.combat(9, 2000, "aimed_aa", &int(&[1, 2]));
        t.combat(9, 2000, "manual_aa", &[Value::Float(1.5)]);
        t.combat(9, 2000, "aimed_aa", &int(&[1]));
        let e = &t.events;
        assert_eq!(json!(e.ammo), json!([[null, 0, 0, 9, 1, 0, 4_000_000_001u32, 0, 1], [null, 1000, 0, 9, 1, 0, 7, 0, 1], [null, 1001, 0, 9, 1, 2, 7, 1, 0]]));
        assert_eq!(json!(e.weapon_state), json!([[null, 1001, 0, 9, 1, 3, 255, 0]]));
        assert_eq!((json!(e.aimed_aa), json!(e.manual_aa)), (json!([[null, 2000, 0, 9, 1, 1, 2]]), json!([[null, 2000, 0, 9, 1]])));
        assert_eq!(json!(t.channels)["aimed_aa"]["errors"], 1);
        t.drop_own(9);
        assert!(t.events.ammo.is_empty() && t.events.manual_aa.is_empty());
    }

    #[test]
    fn combat_special_skills_are_numbers_and_an_unknown_one_leaves_no_text() {
        let mut t = trace();
        let told = |name: &str, items: usize| [Value::Str(name.into()), Value::List(0, vec![Value::None; items]), Value::Int(1)];
        t.combat(9, 5, "special", &told("UniqueSkillTriggerDamage1", 2));
        t.combat(9, 6, "special", &told("UniqueSkillTriggerUniqueDamage1", 0));
        t.combat(9, 7, "special", &told("UniqueSkillTriggerNew", 1));
        t.combat(9, 8, "special", &told("Ribbon", 1));
        assert_eq!(json!(t.events.special), json!([[null, 5, 0, 9, 1, 1, 1, 2], [null, 6, 0, 9, 1, 20, 1, 0]]));
        let q = json!(t.channels);
        assert_eq!((&q["special"]["counts"], &q["special"]["errors"]), (&json!({"unknown": 2}), &json!(0)));
        assert!(!q.to_string().contains("New"));
    }
}
