//! Read-only review DTO. Never persist the panel to the battle log or expose raw results.
use super::results;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub date: String,
    pub viewer: i64,
    pub rows: Vec<Row>,
    // Bind the on-demand calculation to this exact settlement. No raw packet in the review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packet: Option<[u8; 32]>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Row {
    pub account: i64,
    pub ship: u64,
    pub ally: bool,
    pub raw: Option<u64>,
    pub xp: Option<u64>,
    pub damage: Option<u64>,
    pub spot: Option<u64>,
    pub kills: Option<u64>,
    pub detected: Option<u64>,
    pub captured: Option<u64>,
    pub defended: Option<u64>,
    pub planes: Option<u64>,
    pub potential: Option<u64>,
    pub hp: Option<u64>,
    /// None means unverifiable. Some([]) means no damage, spotting or kill.
    pub targets: Option<Vec<Target>>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub account: i64,
    pub damage: u64,
    pub spot: Option<u64>,
    pub killed: bool,
}

fn id(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|&x| x > 0)
}
fn count(v: &Value) -> Option<u64> {
    v.as_f64()
        .filter(|n| n.fract() == 0. && (0.0..=u32::MAX as f64).contains(n))
        .map(|n| n as u64)
}
fn pair(v: &Value) -> Option<u64> {
    let [a, b] = v.as_array()?.as_slice() else {
        return None;
    };
    Some(count(a)? + count(b)?)
}

pub(crate) fn from_review(
    battle: &Value,
    settled: &Value,
    replay: Option<(&Value, &Value)>,
    saved: Option<&Value>,
) -> Option<Panel> {
    if settled["settled"] != true || !matches!(battle["mode"].as_str()?, "pvp" | "ranked") {
        return None;
    }
    let date = battle["date_time"].as_str()?.to_owned();
    if date.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    let mut seats = HashMap::new();
    let mut viewer = None;
    for (side, ally) in [("allies", true), ("enemies", false)] {
        let players = battle[side]["players"].as_array()?;
        if players.is_empty() || players.len() > 12 {
            return None;
        }
        for p in players {
            let account = id(&p["account_id"])?;
            let ship = id(&p["ship"]["id"])? as u64;
            if p["is_self"] == true && (!ally || viewer.replace(account).is_some()) {
                return None;
            }
            if seats.insert(account, rows.len() as i64 + 1).is_some() {
                return None;
            }
            rows.push(Row {
                account,
                ship,
                ally,
                ..Row::default()
            });
        }
    }
    let mut panel = Panel {
        date,
        viewer: viewer?,
        packet: None,
        rows,
    };
    let mut present = HashSet::new();
    for p in settled["players"].as_array()? {
        let account = id(&p["account"])?;
        if !present.insert(account) {
            return None;
        }
        let row = &mut panel.rows[*seats.get(&account)? as usize - 1];
        row.raw = count(&p["xp"]);
        row.damage = (p["exact"] == true).then(|| count(&p["damage"])).flatten();
        row.spot = count(&p["spot"]);
    }
    // A current packet takes precedence. Never mix revisions or revive old labels after a mismatch.
    let projection;
    let data = if let Some((arena, packet)) = replay {
        if id(&packet["accountDBID"]) != Some(panel.viewer) {
            return None;
        }
        if arena["matchGroup"]
            .as_str()
            .is_some_and(|g| battle["mode"] != g)
        {
            return None;
        }
        projection = results::extract(arena, packet, &seats);
        projection.as_ref()
    } else {
        saved
    };
    if let Some(x) = data {
        let mut rich = panel.clone();
        if enrich(&mut rich, x, &seats).is_some() {
            if battle["mode"] == "pvp"
                && rich.rows.len() == 24
                && rich.rows.iter().all(|r| {
                    r.targets.is_some()
                        && r.hp.is_some()
                        && r.spot.is_some()
                        && r.raw.is_some()
                        && r.xp.is_some()
                })
            {
                rich.packet =
                    replay.and_then(|(arena, packet)| super::local::fingerprint(arena, packet));
            }
            return Some(rich);
        }
    }
    panel
        .rows
        .iter()
        .any(|r| r.raw.is_some() || r.damage.is_some() || r.spot.is_some())
        .then_some(panel)
}

fn enrich(panel: &mut Panel, x: &Value, seats: &HashMap<i64, i64>) -> Option<()> {
    let layout = x["schema_layout"]
        .as_str()
        .or_else(|| x["quality"]["schema_layout"].as_str())?;
    let (lesta, ..) = results::parse_schema_layout(layout)?;
    let players = x["results"]["players"].as_array()?;
    if players.len() != panel.rows.len() {
        return None;
    }
    let mut known = HashMap::new();
    let mut team = None;
    for p in players {
        let a = id(&p["account_id"])?;
        let row = &mut panel.rows[*seats.get(&a)? as usize - 1];
        if known.insert(a, p["seat_id"].as_i64()).is_some() || id(&p["ship_id"])? as u64 != row.ship
        {
            return None;
        }
        let t = p["team_id"].as_u64().filter(|v| *v < 2)?;
        let ours = if row.ally { t } else { 1 - t };
        if *team.get_or_insert(ours) != ours {
            return None;
        }
        for (field, key) in [
            (&mut row.raw, "raw_exp"),
            (&mut row.damage, "damage"),
            (&mut row.spot, "spotting"),
        ] {
            if let Some(v) = count(&p[key]) {
                if field.is_some_and(|old| old != v) {
                    return None;
                }
                *field = Some(v);
            }
        }
        row.xp = count(&p["exp"]);
        row.kills = count(&p["kills"]);
        row.hp = count(&p["hp_max_result"]).filter(|&h| h > 0);
        row.detected = pair(&p["first_ships_spotted"]);
        row.captured = count(&p["cp_capture_points"]);
        row.defended = count(&p["cp_dropped_points"]);
        row.planes = pair(&p["planes_killed"]);
        row.potential = if lesta {
            count(&p["potential"])
        } else {
            results::wg_potential_from_label(Some(layout), p)
                .complete()
                .map(|v| v.round() as u64)
        };
    }
    if let Some(edges) = (!lesta)
        .then(|| verified_edges(x, &panel.rows, seats, &known))
        .flatten()
    {
        for (row, items) in panel.rows.iter_mut().zip(edges) {
            row.targets = Some(items)
        }
    }
    Some(())
}
fn verified_edges(
    x: &Value,
    rows: &[Row],
    seats: &HashMap<i64, i64>,
    known: &HashMap<i64, Option<i64>>,
) -> Option<Vec<Vec<Target>>> {
    let checks = x
        .get("interaction_check")
        .unwrap_or(&x["quality"]["interaction_check"]);
    if ["attacker", "victim", "kills"]
        .iter()
        .any(|k| checks[*k] != true)
    {
        return None;
    }
    let unique = known.values().copied().collect::<Option<HashSet<_>>>()?;
    if unique.len() != rows.len() {
        return None;
    }
    let mut spot_complete = vec![true; rows.len()];
    let mut targets = vec![Vec::new(); rows.len()];
    let mut seen = HashSet::new();
    let mut victims = HashSet::new();
    let mut incoming = vec![0; rows.len()];
    let mut totals = vec![[0; 3]; rows.len()];
    let slot = |account: i64, seat: &Value| {
        if known.get(&account).copied().flatten()? != seat.as_i64()? {
            return None;
        }
        Some(*seats.get(&account)? as usize - 1)
    };
    for e in x["interactions"].as_array()? {
        let a = slot(id(&e["source_account"])?, &e["source_seat"])?;
        let account = id(&e["target_account"])?;
        let b = slot(account, &e["target_seat"])?;
        if !seen.insert((a, b)) {
            return None;
        }
        let damage = count(&e["damage_total"])?;
        let spot = count(&e["spotting"]);
        spot_complete[a] &= spot.is_some();
        let killed = e["killed"].as_bool()?;
        if damage == 0 && spot == Some(0) && !killed {
            continue;
        }
        if rows[a].ally == rows[b].ally || killed && !victims.insert(account) {
            return None;
        }
        incoming[b] += damage;
        for (sum, n) in
            totals[a]
                .iter_mut()
                .zip([damage, spot.unwrap_or_default(), u64::from(killed)])
        {
            *sum += n
        }
        targets[a].push(Target {
            account,
            damage,
            spot,
            killed,
        });
    }
    for p in x["results"]["players"].as_array()? {
        let i = slot(id(&p["account_id"])?, &p["seat_id"])?;
        let row = &rows[i];
        if totals[i][0] != row.damage?
            || totals[i][2] != row.kills?
            || incoming[i] != count(&p["received_damage"])?
        {
            return None;
        }
        // A missing spotting column never turns into a zero, nor does it erase checked direct hits.
        if !spot_complete[i] || row.spot.is_none() {
            for t in &mut targets[i] {
                t.spot = None;
            }
        } else if Some(totals[i][1]) != row.spot {
            return None;
        }
        targets[i].sort_by_key(|t| {
            std::cmp::Reverse((t.damage.max(t.spot.unwrap_or_default()), t.damage))
        });
    }
    Some(targets)
}
