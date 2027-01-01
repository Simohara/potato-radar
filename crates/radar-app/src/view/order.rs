use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What a head of the roster sorts by.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortBy {
    /// 胜率贡献.
    Pull,
    /// The centre figure: 评分, and this battle's damage once it runs.
    Centre,
    Fig(Fig),
}

/// A click on a head: another one sorts from high to low, the same one turns round, then goes back to the game's order.
pub fn next(cur: Option<(SortBy, bool)>, by: SortBy) -> Option<(SortBy, bool)> {
    match cur {
        Some((c, true)) if c == by => Some((by, false)),
        Some((c, false)) if c == by => None,
        _ => Some((by, true)),
    }
}

/// A sort this version does not know (ui.json from a newer one) is none.
pub(super) fn any_sort<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<(SortBy, bool)>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or(None))
}

/// How long an order stands while the figures under it move.
const HOLD: f64 = 10.0;

/// Where every seat goes, ours and theirs. Kept between frames, so that rows do not jump with every figure.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    pub places: [[u8; 12]; 2],
    /// The battle, the sort and the phase it was made for.
    of: u64,
    at: f64,
    /// Nobody's record was still being looked up.
    whole: bool,
}

impl Order {
    /// The order to show now. `held` stays for `HOLD` seconds, and for as long as someone is about to click a player
    /// (`busy`); another sort, battle or phase makes a new one at once, and so does the last record coming in.
    pub fn keep(held: Option<Self>, m: &Model, v: &View, now: f64, busy: bool) -> Option<Self> {
        let sort = v.prefs.sort?;
        let b = m.battle.as_ref()?;
        let mut h = DefaultHasher::new();
        (format!("{sort:?}{:?}", v.prefs.score), roster::begun(m), roster::settled(m, b), &b.date_time).hash(&mut h);
        b.everyone().for_each(|p| (&p.account_id, &p.name).hash(&mut h));
        let (of, whole) = (h.finish(), !b.everyone().any(|p| p.waits("stats")));
        if let Some(held) = held.filter(|held| held.of == of && (busy || now - held.at < HOLD && (held.whole || !whole))) {
            return Some(held);
        }
        let places = [&b.allies, &b.enemies].map(|team| {
            let mut seats: Vec<_> = team.players.iter().take(12).enumerate().map(|(i, p)| (roster::worth(m, p, v.prefs.score, sort.0), i)).collect();
            // no figure last, one from too few battles before those, whichever way it is sorted; ties as in the game
            let rank = |w: &Option<(f64, bool)>| w.map_or(2, |w| u8::from(w.1));
            seats.sort_by(|(a, i), (b, j)| {
                let by_figure = a.map_or(0.0, |a| a.0).total_cmp(&b.map_or(0.0, |b| b.0));
                rank(a).cmp(&rank(b)).then(if sort.1 { by_figure.reverse() } else { by_figure }).then(i.cmp(j))
            });
            let mut places = [u8::MAX; 12];
            seats.iter().zip(0..).for_each(|(&(_, i), at)| places[i] = at);
            places
        });
        Some(Self { places, of, at: now, whole })
    }
}
