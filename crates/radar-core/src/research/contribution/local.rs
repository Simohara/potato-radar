//! Post-match calls into the pinned XP library. Only the checked, anonymous actions
//! cross the ABI. Actual scores and the choice of winning column remain here.
use super::{panel::Panel, Actions, Detail, Member, Source};
use radar_model_sys::XP_LIB_ID as MODEL;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub raw: u32,
    pub board: u32,
    pub personal: f64,
    pub team: f64,
    pub fixed: f64,
    pub limited: bool,
    pub floor: bool,
    pub fallback: bool,
    pub without_spot: Option<u32>,
}

pub(super) fn fingerprint(arena: &Value, packet: &Value) -> Option<[u8; 32]> {
    Some(Sha256::digest(serde_json::to_vec(&(arena, packet)).ok()?).into())
}

pub struct Ship {
    pub tier: u8,
    pub kind: String,
}

/// Use the same replay search order as the history review. A retained label
/// alone cannot prove uniqueness of the XP columns.
pub fn calculate(
    dirs: &[PathBuf],
    id: &str,
    panel: &Panel,
    ships: &[Ship],
    account: i64,
    generation: u64,
) -> Option<Estimate> {
    let digest = panel.packet?;
    if panel.rows.len() != 24 || ships.len() != 24 || radar_model_sys::is_stub() {
        return None;
    }
    let file = crate::upload::find_replay(dirs, id)?;
    let (arena, stream) = crate::live::replay::read(&file).ok()?;
    let packet = crate::live::replay::results(&stream)?;
    if fingerprint(&arena, &packet)? != digest {
        return None;
    }
    let ours = packet["playersPublicInfo"][panel.viewer.to_string()][6]
        .as_u64()
        .filter(|&v| v <= 1)? as u8;
    let roster = panel
        .rows
        .iter()
        .zip(ships)
        .map(|(p, s)| {
            Some(Member {
                account: p.account,
                ship: p.ship.try_into().ok()?,
                team: if p.ally { ours } else { 1 - ours },
                viewer: p.account == panel.viewer,
                human: true,
                tier: s.tier,
                kind: &s.kind,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let src = Source {
        settled: true,
        session: generation,
        revision: 1,
        arena_id: packet["arenaUniqueID"].as_u64()?,
        arena: &arena,
        results: &packet,
        roster: &roster,
    };
    run(&src, panel.rows.iter().position(|p| p.account == account)?)
}

pub(super) fn run(src: &Source<'_>, slot: usize) -> Option<Estimate> {
    let won = src.results["commonList"][3].as_u64().filter(|&v| v <= 1)? as u8
        == src.roster.get(slot)?.team;
    let mut detail = Detail::open(Some(src.session));
    let (ticket, actions) = detail.request(src, Some(MODEL))?;
    let (values, mut row) = invoke(&actions, slot, won)?;
    if !detail.finish(ticket, MODEL, &actions, Some(values)) || detail.estimates()?[slot] != row.raw
    {
        return None;
    }
    // An independent what-if. Never add these points to either total.
    let mut without = actions.clone();
    let person = without.0["players"]
        .as_array_mut()?
        .iter_mut()
        .find(|p| p["slot"] == slot)?;
    if person["totals"][1].as_u64()? > 0 {
        person["totals"][1] = json!(0);
        for e in without.0["edges"]
            .as_array_mut()?
            .iter_mut()
            .filter(|e| e["source"] == slot)
        {
            e["counts"][1] = json!(0);
        }
        row.without_spot = invoke(&without, slot, won).map(|(values, _)| values[slot]);
    }
    Some(row)
}

/// Little-endian words: six header fields, 24 seats (18 each), then directed
/// pairs (8 each). The sealed operation itself means settled WG random, full human roster.
fn encode(actions: &Actions) -> Option<Vec<u64>> {
    let a = actions.input();
    if a["stage"] != "settled"
        || a["mode"] != "RandomBattle/pvp"
        || a["service"] != "wg"
        || a["complete"] != true
        || a["all_human"] != true
    {
        return None;
    }
    let version = match a["version"].as_str()? {
        "15,11,0,13699633" => 13699633,
        "15,11,0,13699747" => 13699747,
        _ => return None,
    };
    let tag = |v: &Value, names: &[&str]| names.iter().position(|&n| v == n).map(|i| i as u64 + 1);
    let scenario = tag(
        &a["scenario"],
        &[
            "domination_2point",
            "armsrace",
            "domination_3point",
            "domination_4point",
            "domination_4point_alt",
            "domination_localweather_3point_Ocean",
            "domination_localweather_3point",
        ],
    )?;
    let players = a["players"].as_array()?;
    let edges = a["edges"].as_array()?;
    if players.len() != 24 || !(1..=288).contains(&edges.len()) {
        return None;
    }
    let mut data = Vec::with_capacity(438 + 8 * edges.len());
    data.extend([
        a["session"].as_u64()?,
        a["revision"].as_u64()?,
        version,
        scenario,
        a["duration"].as_u64()?,
        edges.len() as u64,
    ]);
    let counts = |data: &mut Vec<u64>, v: &Value| {
        let values = v.as_array()?;
        if values.len() != 6 {
            return None;
        }
        for n in values {
            data.push(n.as_u64()?);
        }
        Some(())
    };
    for p in players {
        for k in ["slot", "side", "ship", "hp", "tier"] {
            data.push(p[k].as_u64()?);
        }
        data.push(tag(
            &p["kind"],
            &[
                "Cruiser",
                "Destroyer",
                "Battleship",
                "AirCarrier",
                "Submarine",
            ],
        )?);
        counts(&mut data, &p["totals"])?;
        data.extend([
            p["cap"].as_u64()?,
            p["defend"].as_u64()?,
            p["potential"].as_f64()?.to_bits(),
            p["drops"].as_u64()?,
            p["torp"].as_u64()?,
            p["planes"].as_u64()?,
        ]);
    }
    for e in edges {
        data.extend([e["source"].as_u64()?, e["target"].as_u64()?]);
        counts(&mut data, &e["counts"])?;
    }
    Some(data)
}

fn invoke(actions: &Actions, slot: usize, won: bool) -> Option<([u32; 24], Estimate)> {
    let request = encode(actions)?;
    let output = radar_model_sys::settled_xp(&request)?;
    decode(&output, slot, won)
}

/// Check every seat before accepting any one. Never reconstruct an actual column
/// from an estimate, or round base experience again to obtain a winner's score.
fn decode(output: &[u64; 266], slot: usize, won: bool) -> Option<([u32; 24], Estimate)> {
    let mut selected = None;
    let mut values = [0; 24];
    for (i, p) in output[2..].as_chunks::<11>().0.iter().enumerate() {
        if p[0] != i as u64 || p[9] > 2 || p[10] > 2 {
            return None;
        }
        let raw = u32::try_from(p[1]).ok()?;
        let win = u32::try_from(p[2]).ok()?;
        let [fixed, personal, team, regular, limit, estimate] =
            <[u64; 6]>::try_from(&p[3..9]).ok()?.map(f64::from_bits);
        if ![fixed, personal, team, regular, limit, estimate]
            .iter()
            .all(|v| v.is_finite())
            || (personal + team + fixed - regular).abs() > 1e-5
            || estimate < 0.
            || (estimate - raw as f64).abs() > 0.500001
            || (estimate
                - match p[9] {
                    0 => regular,
                    1 => limit,
                    _ => 0.,
                })
            .abs()
                > 1e-5
            || win < raw
        {
            return None;
        }
        values[i] = raw;
        if i == slot {
            selected = Some(Estimate {
                raw,
                board: if won { win } else { raw },
                personal,
                team,
                fixed,
                limited: p[9] == 1,
                floor: p[9] == 2,
                fallback: p[10] != 0,
                without_spot: None,
            });
        }
    }
    Some((values, selected?))
}

#[cfg(test)]
pub(super) fn check_edges(src: &Source<'_>) {
    let actions = src.project().unwrap().actions.unwrap();
    let mut input = encode(&actions).unwrap();
    let mut reply = radar_model_sys::settled_xp(&input).unwrap();
    assert_eq!(reply[..2], [src.session, src.revision]);
    reply[2 + 11 * 23] = 0;
    assert!(decode(&reply, 0, true).is_none());
    input[438 + 1] = 1; // replace an enemy with a teammate
    assert!(radar_model_sys::settled_xp(&input).is_none());
    input[438 + 1] = 12;
    input[2] = 1;
    assert!(radar_model_sys::settled_xp(&input).is_none());
    assert!(radar_model_sys::settled_xp(&input[..438]).is_none());
}
