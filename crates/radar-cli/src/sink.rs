use radar_joint::s120::{Error, Session};
use serde_json::Value;
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct SinkRow {
    pub account: i64,
    pub side: u8,
    pub side_rank: u8,
    pub probability: f64,
    pub sec: u32,
    pub alert: u64,
}
pub struct Sink {
    handle: Session,
    pending: Vec<Value>,
    display: Vec<SinkRow>,
    pub issued: u64,
}
impl Sink {
    pub fn new(region: &str, research: &Value) -> Result<Self, &'static str> {
        let data = serde_json::to_vec(&(region, research)).map_err(|_| "invalid")?;
        Ok(Self { handle: Session::new(&data)?, pending: Vec::new(), display: Vec::new(), issued: 0 })
    }
    pub fn stats(&mut self, updates: &[Value]) {
        self.pending.extend_from_slice(updates)
    }
    fn apply(&mut self, bytes: &[u8]) -> Result<bool, Error> {
        let mut buf = [0; 2048];
        let result = self.handle.apply(bytes, &mut buf)?;
        self.issued = self.handle.issued();
        if let Some(b) = result {
            self.display = serde_json::from_slice(b).map_err(|_| Error::Internal)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn step(&mut self, clock: f64, live: &Value, events: &[Value], fresh: bool) -> Result<bool, Error> {
        let b = serde_json::to_vec(&(clock, live, &self.pending, events, fresh)).map_err(|_| Error::InvalidFrame)?;
        self.pending.clear();
        self.apply(&b)
    }
    pub fn clear(&mut self) -> bool {
        self.apply(&[]).unwrap_or_else(|_| {
            let old = !self.display.is_empty();
            self.display.clear();
            old
        })
    }
    pub fn rows(&self) -> Vec<SinkRow> {
        self.display.clone()
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// 24 cruisers as the header has them, the enemy first in the raw order; account 100 + i in vehicle 1000 + i, ours the
    /// raw team `home`, the viewer the last of ours.
    pub(crate) fn research(home: usize) -> Value {
        let roster: Vec<Value> = (0..24)
            .map(|i| {
                let team = if i < 12 { 1 - home } else { home };
                json!({"account_id": 100 + i, "vehicle_id": 1000 + i, "team_id": team, "is_self": i == 23, "ship_id": 9000 + i, "tier": 8, "kind": "Cruiser"})
            })
            .collect();
        json!({"roster": roster, "battle_meta": {"match_group": "pvp", "source_kind": "live", "map_name": "spaces/52_Britain",
            "game_version_xml": "15, 11, 0, 13699633", "duration_limit": 1200, "win_score": 1000, "lose_score": 0}})
    }

    /// Second `sec` with every ship seen, those of the accounts in `low` nearly gone.
    pub(crate) fn live(home: usize, sec: i64, low: &[i64]) -> Value {
        let players: Vec<Value> = (0..24).map(|i| json!({"account": 100 + i, "damage": 0, "credit": 0, "exact": i == 23, "sunk": null})).collect();
        let hp = |a: i64| if low.contains(&a) { (1.0 - sec as f64 / 95.0).max(0.02) } else { 0.91 };
        let weights: Vec<Value> = (100..124).map(|a| json!({"account": a, "ally": a >= 112, "hp": hp(a), "seen": true})).collect();
        let mut score = [310, 310];
        score[home] = 300;
        json!({"sec": sec, "stage": 0, "my_team": home, "score": score, "zones": [[null, null, 0]], "players": players, "p": 0.5, "named": [null, null], "ship_weights": weights})
    }
}
