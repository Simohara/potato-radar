//! The user's own level from his own battles, for when his profile is hidden.
use crate::{
    expected::ExpectedMap,
    game::Region,
    history,
    recent::Row,
    seen,
    ships::{Catalog, Ship},
};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub pr: f64,
    pub games: u32,
    pub class_games: u32,
    pub ship_games: u32,
    pub damage_ratio: Option<f64>,
}

use radar_model_sys::prepared as model;
pub fn prior(base: u16, ship: &Ship, local: Option<Estimate>) -> Option<Estimate> {
    let mut x = local.unwrap_or(Estimate { pr: base as f64, games: 0, class_games: 0, ship_games: 0, damage_ratio: None });
    x.pr = model::get(model::number(
        32,
        &[base as f64, model::kind(seen::class(&ship.kind)), ship.tier as f64, ship.stand_in.is_some() as u8 as f64, x.pr, x.class_games as f64],
    ))?;
    Some(x)
}
pub(crate) fn completed(row: &Row, cutoff: i64) -> bool {
    !row.owner_inferred
        && row.duration.is_finite()
        && row.duration > 0.
        && history::is_id(&row.id)
        && history::parse_battle_time(&row.id).is_some_and(|t| (t as f64 + row.duration) < cutoff as f64)
}

/// The owner's own finished battles before this one, as the library takes them.
pub fn learn(rows: &[Row], region: Region, account: i64, before: &str, ship: &Ship, catalog: &Catalog, expected: &ExpectedMap) -> Option<Estimate> {
    let class = seen::class(&ship.kind)?;
    let cutoff = history::parse_battle_time(before)?;
    if account <= 0 || !history::is_id(before) || ship.stand_in.is_some() {
        return None;
    }
    let mut past: Vec<_> = rows
        .iter()
        .filter(|r| r.mode == "pvp" && r.region == Some(region) && r.account == Some(account) && completed(r, cutoff) && r.damage.is_finite() && r.damage >= 0.)
        .collect();
    past.sort_by(|a, b| a.id.cmp(&b.id));
    past.dedup_by(|a, b| a.id == b.id);
    let mut rows = Vec::new();
    for r in past {
        let Some(e) = expected.get(&r.ship) else { continue };
        let s = catalog.get(&r.ship);
        rows.extend([
            (r.ship == ship.id) as u8 as f64,
            model::kind(seen::class(&s.kind)),
            r.damage,
            f64::from(r.kills),
            r.win as u8 as f64,
            e.damage,
            e.frags,
            e.win_rate,
        ]);
    }
    let z = model::run(31, &[model::kind(Some(class))], &rows);
    Some(Estimate { pr: model::get(z[0])?, games: z[1] as u32, class_games: z[2] as u32, ship_games: z[3] as u32, damage_ratio: model::get(z[4]) })
}
