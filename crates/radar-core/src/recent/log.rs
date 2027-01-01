//! The app's log of a battle (`live-log/<id>.jsonl`) -> `Log`.
use super::{BlameSpared, Log, Mistakes, TierRoom};
use crate::clan::{Kind, Review};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// The mistakes of the player `account` in `told`, a settled clan battle's `live.clan`; None when it does not tell of him.
fn mistakes(told: &Review, account: i64) -> Option<Mistakes> {
    let mut out = Mistakes::default();
    for m in &told.rows.iter().find(|r| r.account == account)?.marks {
        match m.kind {
            Kind::Torpedoed => out.torpedoes = out.torpedoes.saturating_add(u32::try_from(m.n.max(1)).unwrap_or(u32::MAX)),
            Kind::Focused => out.focused += 1,
            Kind::Ap => out.ap += 1,
            _ => {}
        }
    }
    Some(out)
}

/// Matchmaking tier spread from the log's first line (`battle` object).
pub fn room_from_battle(battle: &Value, account: i64) -> Option<TierRoom> {
    let mut my_tier = None;
    let mut all = Vec::new();
    let mut enemies = Vec::new();
    for (side, ally) in [("allies", true), ("enemies", false)] {
        for p in battle[side]["players"].as_array().into_iter().flatten() {
            let t = p["ship"]["tier"].as_u64().unwrap_or(0) as u8;
            if t == 0 {
                continue;
            }
            all.push(t);
            if !ally {
                enemies.push(t);
            }
            let acc = p["account_id"].as_str().and_then(|a| a.parse::<i64>().ok()).or_else(|| p["account_id"].as_i64());
            if p["is_self"] == true || (account > 0 && acc == Some(account)) {
                my_tier = Some(t);
            }
        }
    }
    TierRoom::from_tiers(my_tier?, all, enemies)
}

/// What the log at `path` says about the battle of the player `account`. Lines that cannot be read are skipped; no file,
/// or a first line that cannot be read, gives an empty `Log`.
pub fn facts(path: &Path, account: i64) -> Log {
    try_facts(path, account).unwrap_or_default()
}

/// A sync may cache an empty log, but not a failed read.
pub(super) fn try_facts(path: &Path, account: i64) -> std::io::Result<Log> {
    let Some(text) = crate::history::read_file(path)? else { return Ok(Log::default()) };
    let mut lines = text.split(|b| *b == b'\n');
    let Some(first) = lines.next().and_then(|l| serde_json::from_slice::<Value>(l).ok()) else { return Ok(Log::default()) };
    let battle = Some(&first["battle"]).filter(|b| truthy(b)).unwrap_or(&first);
    let mut out = Log { margin: battle["win"]["margin"].as_f64(), ..Log::default() };
    let clan = battle["mode"] == "clan";
    let support = |labels: &Value| crate::support::personal(battle, labels, account);
    let random = account > 0 && battle["mode"] == "pvp";
    if random {
        out.support = first["research"].get("labels").filter(|l| !l.is_null()).or_else(|| first.get("research_replay")).and_then(support);
    }
    let mut ps = Vec::new();
    let mut m5 = None;
    for frame in lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok()) {
        let live = &frame["live"];
        if random && live["settled"] == true && frame["research_labels"].is_string() {
            out.support = frame["research_labels"].as_str().filter(|t| t.len() <= 1 << 20)
                .and_then(|text| serde_json::from_str(text).ok()).as_ref().and_then(support);
        }
        if truthy(&live["own"]) && out.without.is_none() {
            (out.without, out.with) = (live["own"]["without"].as_f64(), live["own"]["with"].as_f64());
        }
        if m5.is_none() {
            m5 = live["m5"].as_f64();
        }
        // 开局预判: the last chance before 2:00 with the roster read, as the left column showed it last
        if truthy(&live["own"]) && live["sec"].as_f64().is_none_or(|s| s < 120.0) && live["p"].is_number() {
            out.pre = live["p"].as_f64();
        }
        if let (Some(sec), Some(p)) = (live["sec"].as_f64(), live["p"].as_f64()) {
            ps.push((sec, p));
        }
        if let Some(p) = live["players"].as_array().into_iter().flatten().find(|p| p["account"].as_i64() == Some(account)) {
            out.blame = truthy(&p["blame"]);
            out.spared = serde_json::from_value::<BlameSpared>(p["spared"].clone()).ok();
        }
        // the last review that can be read, the one `history::review` opens the battle with
        if let Some(told) = clan.then(|| Review::deserialize(&live["clan"]).ok()).flatten() {
            out.mistakes = mistakes(&told, account);
        }
    }
    // the first minutes only repeat the forecast made before the battle
    let played = ps.iter().filter(|(sec, _)| *sec >= 240.0).map(|(_, p)| *p);
    out.pmin = played.clone().reduce(f64::min);
    out.pmax = played.reduce(f64::max);
    let late_idx = (ps.len() as f64 * 0.8) as usize;
    let p5_idx = ps.iter().position(|(sec, _)| *sec >= 300.0);
    out.late = ps.get(p5_idx.map_or(late_idx, |i| late_idx.max(i))).map(|(_, p)| *p);
    out.p5 = m5.or_else(|| p5_idx.map(|i| ps[i].1));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_from_settled_log_is_personal_and_requires_verified_interactions() {
        use serde_json::json;
        let dir = std::env::temp_dir().join(format!("radar-support-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("20261227_010203.jsonl");
        let head = json!({"battle":{"mode":"pvp",
            "allies":{"players":[{"account_id":"11","is_self":true,"ship":{"id":"1","kind":"Cruiser"}}]},
            "enemies":{"players":[{"account_id":"22","ship":{"id":"2","kind":"Destroyer"}}]}}});
        let mut labels = json!({"schema_layout":"wg-15.11-550", "interaction_check":{"attacker":true,"victim":true,"kills":true},
            "results":{"winner_team":1,"result_source":"commonList","players":[
                {"account_id":11,"ship_id":1,"team_id":0,"raw_exp":1000,"hp_max_result":50000,"damage":0,"spotting":10000,"cp_capture_points":0,"cp_dropped_points":0},
                {"account_id":22,"ship_id":2,"team_id":1,"raw_exp":1200,"hp_max_result":20000,"damage":0,"spotting":0,"cp_capture_points":120,"cp_dropped_points":0}]},
            "interactions":[{"source_account":11,"target_account":22,"damage_total":0,"spotting":10000}]});
        let check = |labels: &Value, account| {
            let end = json!({"live":{"settled":true},"research_labels":labels.to_string()});
            std::fs::write(&file, format!("{head}\n{end}\n")).unwrap();
            serde_json::to_value(facts(&file, account)).unwrap()["support"].clone()
        };
        assert_eq!(check(&labels, 11)["ddspot"], 0.5);
        assert!(check(&labels, 22).is_null());
        labels["interactions"][0]["spotting"] = json!(9999);
        assert!(check(&labels, 11).is_null());
        labels["interactions"][0]["spotting"] = json!(10000);
        labels["interaction_check"]["victim"] = json!(false);
        assert!(check(&labels, 11).is_null());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn facts_of_one_log() {
        let dir = std::env::temp_dir().join(format!("potato-radar-recent-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frame = |sec: &str, p: &str, rest: &str| format!("{{\"clock\":1,\"live\":{{\"sec\":{sec},\"p\":{p}{rest}}}}}\n");
        let log = [
            r#"{"battle":{"win":{"margin":0.62}}}"#.to_string() + "\n",
            frame("null", "0.6", ""),
            frame("10", "0.2", r#","own":{"with":0.62,"without":0.55}"#), // before second 240: not a low
            frame("null", "0.25", r#","own":{"with":0.6,"without":0.5}"#), // 开局预判: the last before 2:00
            frame("240", "0.5", r#","own":{"with":0.1,"without":0.1}"#),
            "not json\n".into(),
            frame("300", "0.7", r#","players":[{"account":1,"blame":null},{"account":2,"blame":[400.0,30000.0]}]"#),
            frame("400", "0.4", ""),
            frame("500", "0.9", r#","players":[{"account":1,"blame":[400.0,30000.0]}]"#),
            "{\"clock\":2,\"live\":{\"sec\":600,\"p\":0.01".into(), // still being written
        ]
        .concat();
        std::fs::write(dir.join("a.jsonl"), log).unwrap();
        std::fs::write(dir.join("b.jsonl"), "{\"win\":{\"margin\":0.4}}\n").unwrap(); // the battle object itself
        std::fs::write(dir.join("c.jsonl"), "{\"batt").unwrap();
        let got = ["a", "b", "c", "none"].map(|n| facts(&dir.join(format!("{n}.jsonl")), 1));
        std::fs::remove_dir_all(&dir).unwrap();
        // five frames with both: four fifths in is the fifth, (500, 0.9)
        // 开局预判 is the chance of the last frame before 2:00 with `own`, not the margin made before the roster
        assert_eq!(got[0], Log { margin: Some(0.62), pre: Some(0.25), without: Some(0.55), with: Some(0.62), pmin: Some(0.4), pmax: Some(0.9), late: Some(0.9), p5: Some(0.7), blame: true, spared: None, support: None, mistakes: None });
        assert_eq!(got[0].forecast(), Some(0.25));
        assert_eq!(got[1], Log { margin: Some(0.4), ..Log::default() });
        assert_eq!(got[2], Log::default());
        assert_eq!(got[3], Log::default());
        assert!(!facts(&std::env::temp_dir().join("potato-radar-no-such-log.jsonl"), 2).blame);
    }

    #[test]
    fn a_clan_battle_tells_the_players_own_mistakes_and_no_log_is_not_none_made() {
        let dir = std::env::temp_dir().join(format!("potato-radar-recent-mistakes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = |kind: &str, n: usize| serde_json::json!({ "kind": kind, "n": n, "share": 0.4 });
        let log = |mode: &str, marks: Vec<Value>| {
            // a teammate and an enemy with marks of their own: never the player's
            let row = |account: i64, own: bool, marks: &[Value]| {
                let row = crate::clan::Row { account, own, ..Default::default() };
                let mut row = serde_json::to_value(row).unwrap();
                row["marks"] = marks.into();
                row
            };
            let others = [mark("torpedoed", 9), mark("focused", 4), mark("ap", 3)];
            let told = serde_json::json!({ "length": 900.0, "my_team": 0, "offset": 0.0, "torpedoes": [0, 0, 0], "rows": [row(2, true, &others), row(1, true, &marks), row(3, false, &others)] });
            let settled = serde_json::json!({ "clock": 2, "live": { "sec": 900, "p": 0.4, "settled": true, "clan": told } });
            format!("{{\"battle\":{{\"mode\":\"{mode}\",\"win\":{{\"margin\":0.6}}}}}}\n{{\"clock\":1,\"live\":{{\"sec\":10,\"p\":0.5}}}}\n{settled}\n")
        };
        let read = |text: &str, account: i64| {
            std::fs::write(dir.join("a.jsonl"), text).unwrap();
            facts(&dir.join("a.jsonl"), account).mistakes
        };
        let made = |torpedoes, focused, ap| Some(Mistakes { torpedoes, focused, ap });
        // a destroyer focused down twice, a cruiser or battleship, a carrier or submarine
        assert_eq!(read(&log("clan", vec![mark("torpedoed", 2), mark("focused", 3), mark("focused", 2)]), 1), made(2, 2, 0));
        assert_eq!(read(&log("clan", vec![mark("torpedoed", 1), mark("ap", 2)]), 1), made(1, 0, 1));
        assert_eq!(read(&log("clan", vec![mark("torpedoed", 3)]), 1), made(3, 0, 0));
        // the other marks are no mistakes, and none is not unknown
        let rest = ["one_ship", "sunk_in_one", "hurt", "early", "fired"].map(|k| mark(k, 2)).to_vec();
        assert_eq!((read(&log("clan", rest), 1), read(&log("clan", vec![]), 1)), (made(0, 0, 0), made(0, 0, 0)));
        // unknown: he is not in it, a kind of a later version, another mode, no settled frame, cut off, unreadable
        let whole = log("clan", vec![mark("ap", 1)]);
        let open: String = whole.lines().take(2).map(|l| format!("{l}\n")).collect();
        assert_eq!([read(&whole, 7), read(&log("clan", vec![mark("new", 1)]), 1), read(&log("pvp", vec![mark("ap", 1)]), 1), read(&log("ranked", vec![mark("ap", 1)]), 1)], [None; 4]);
        assert_eq!([read(&open, 1), read(&whole[..whole.len() - 40], 1), read("{\"batt", 1), read("", 1)], [None; 4]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(facts(&dir.join("a.jsonl"), 1).mistakes, None);
    }

    /// A log of a clan battle settled once for each of `ns`: the torpedoes in player 1's mark, None for a mark of a kind
    /// this version does not know.
    fn settled(ns: &[Option<usize>]) -> String {
        let mut text = "{\"battle\":{\"mode\":\"clan\",\"win\":{\"margin\":0.6}}}\n".to_string();
        for n in ns {
            let mark = serde_json::json!({ "kind": if n.is_some() { "torpedoed" } else { "new" }, "n": n.unwrap_or(5) });
            let mut row = serde_json::to_value(crate::clan::Row { account: 1, own: true, ..Default::default() }).unwrap();
            row["marks"] = vec![mark].into();
            let told = serde_json::json!({ "length": 900.0, "my_team": 0, "offset": 0.0, "torpedoes": [0, 0, 0], "rows": [row] });
            text += &format!("{}\n", serde_json::json!({ "clock": 2, "live": { "sec": 900, "p": 0.4, "settled": true, "clan": told } }));
        }
        text
    }

    #[test]
    fn a_review_that_cannot_be_read_leaves_the_mistakes_of_the_one_before() {
        let dir = std::env::temp_dir().join(format!("potato-radar-recent-unread-review-mistakes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let id = "20261219_200000";
        let path = dir.join(format!("{id}.jsonl"));
        // settled again: the later one counts; one that cannot be read does not
        for (ns, want) in [([Some(2), Some(3)], 3), ([Some(2), None], 2)] {
            std::fs::write(&path, settled(&ns)).unwrap();
            let opened = crate::history::review(&dir, id, &[], &dir.join("history-results.json"), &[], None).unwrap().clan.unwrap();
            assert_eq!((facts(&path, 1).mistakes.map(|m| m.torpedoes), opened.rows[0].marks[0].n), (Some(want), want as usize), "the list and the opened battle");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_torpedo_count_past_u32_is_not_cut_off_in_mistakes() {
        let path = std::env::temp_dir().join(format!("potato-radar-recent-many-torpedoes-{}.jsonl", std::process::id()));
        std::fs::write(&path, settled(&[Some(1 << 32)])).unwrap();
        let got = facts(&path, 1).mistakes;
        std::fs::remove_file(&path).unwrap();
        assert_eq!(got, Some(Mistakes { torpedoes: u32::MAX, ..Mistakes::default() }));
    }

    #[test]
    fn p5_prefers_live_m5_and_survives_log_packing() {
        let dir = std::env::temp_dir().join(format!("potato-radar-recent-m5-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log_with_m5 = concat!(
            r#"{"battle":{"win":{"margin":0.6}}}"#, "\n",
            r#"{"clock":241.0,"live":{"sec":240,"p":0.48}}"#, "\n",
            r#"{"clock":301.0,"live":{"sec":300,"p":0.52,"m5":0.812345}}"#, "\n",
            r#"{"clock":401.0,"live":{"sec":400,"p":0.66}}"#, "\n",
        );
        let log_without_m5 = concat!(
            r#"{"battle":{"win":{"margin":0.6}}}"#, "\n",
            r#"{"clock":241.0,"live":{"sec":240,"p":0.48}}"#, "\n",
            r#"{"clock":301.0,"live":{"sec":300,"p":0.52}}"#, "\n",
            r#"{"clock":401.0,"live":{"sec":400,"p":0.66}}"#, "\n",
        );
        let p_with = dir.join("with_m5.jsonl");
        let p_without = dir.join("without_m5.jsonl");
        let p_unpacked = dir.join("unpacked_m5.jsonl");
        std::fs::write(&p_with, log_with_m5).unwrap();
        std::fs::write(&p_without, log_without_m5).unwrap();
        assert_eq!(facts(&p_with, 1).p5, Some(0.812345));
        assert_eq!(facts(&p_without, 1).p5, Some(0.52));

        let packed = crate::log_pack::pack(log_with_m5.as_bytes()).unwrap();
        let unpacked = crate::log_pack::unpack(&packed).unwrap();
        crate::log_pack::same(log_with_m5.as_bytes(), &unpacked).unwrap();
        std::fs::write(&p_unpacked, &unpacked).unwrap();
        assert_eq!(facts(&p_unpacked, 1).p5, Some(0.812345));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
