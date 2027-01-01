//! Pair a live log with its replay before import. Keep port notices separate from
//! complete rows: neither missing base XP nor missing ranks are zero.
use crate::serve::Recent;
use radar_core::history;
use radar_core::live::replay;
use radar_core::recent::{log, store, Row};
use radar_core::{arena, cache, own, reports, research, ships};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Link {
    account: i64,
    replay_id: String,
    report: Option<reports::Report>,
    #[serde(skip)]
    facts: radar_core::recent::Log,
}

pub(crate) type Links = HashMap<String, Link>;
pub(crate) const FILE: &str = "history-recovery.json";

#[derive(Clone, Copy)]
pub(crate) enum Scan<'a> {
    Startup,
    Import { since: Option<&'a str>, current: &'a str },
    Login,
}

impl Scan<'_> {
    fn repair(self, id: &str) -> bool {
        match self {
            Self::Startup => true,
            Self::Import { current, .. } => current != id,
            Self::Login => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct Recovery {
    pub revision: std::sync::atomic::AtomicU64,
    writer: Mutex<()>,
    links: Mutex<Links>,
}

impl Recovery {
    pub fn replay_id(&self, id: &str) -> String {
        self.links.lock().unwrap().get(id).map(|link| link.replay_id.clone()).unwrap_or_else(|| id.to_owned())
    }

    pub fn accounts(&self) -> Vec<(i64, String)> {
        self.links.lock().unwrap().iter().filter(|(_, l)| l.report.is_some()).map(|(id, l)| (l.account, id.clone())).collect()
    }

    pub fn aliases(&self) -> HashSet<String> {
        self.links.lock().unwrap().iter().filter(|(id, l)| **id != l.replay_id).map(|(_, l)| l.replay_id.clone()).collect()
    }

    pub(crate) fn saved(data: &Path) -> anyhow::Result<Links> {
        let path = data.join(FILE);
        if own::absent(&path) {
            return Ok(Links::new());
        }
        anyhow::ensure!(own::file(&path), "本机补发战报读不了");
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    /// Publish restored reports under the same lock as the login scan. Only add missing links.
    pub(crate) fn restore(&self, data: &Path, incoming: Links, recent: &Recent, conflicts: &HashSet<String>) -> anyhow::Result<bool> {
        if incoming.is_empty() {
            return Ok(false);
        }
        let _writer = self.writer.lock().unwrap();
        let mut saved = Self::saved(data)?;
        let logs = data.join("live-log");
        let by_id: HashMap<_, _> = recent.with_rows(|rows| {
            rows.iter().filter(|r| !r.owner_inferred)
                .filter_map(|r| Some((r.id.clone(), r.account?))).collect()
        });
        let mut added = Links::new();
        for (id, mut link) in incoming {
            if !history::is_id(&id) || !history::is_id(&link.replay_id) || link.account <= 0
                || saved.contains_key(&id) || conflicts.contains(&id) || conflicts.contains(&link.replay_id)
                || [&id, &link.replay_id].iter().any(|key| by_id.get(*key).is_some_and(|&account| account != link.account))
            {
                continue;
            }
            let path = logs.join(format!("{id}.jsonl"));
            if own::absent(&path) && own::absent(&path.with_extension("pack")) {
                continue;
            }
            let Some(head) = history::try_read_head(&logs, &id)? else { continue };
            if history::battle_owner(&head["battle"]).0.is_some_and(|owner| owner != link.account) {
                continue;
            }
            if by_id.contains_key(&link.replay_id) {
                link.report = None;
            }
            if link.report.is_some() {
                link.facts = log::facts(&path, link.account);
            } else if id == link.replay_id {
                continue;
            }
            added.insert(id, link);
        }
        if added.is_empty() {
            return Ok(false);
        }
        saved.extend(added.clone());
        cache::replace(&data.join(FILE), serde_json::to_vec(&saved)?)?;
        self.links.lock().unwrap().extend(added);
        self.revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(true)
    }

    pub fn decorate(&self, items: &mut Vec<Value>, rows: &[Row]) {
        let links = self.links.lock().unwrap();
        if links.is_empty() {
            return;
        }
        let by_id: HashMap<_, _> = rows.iter().map(|row| (row.id.as_str(), row)).collect();
        let mut redundant = HashSet::new();
        for item in items.iter_mut() {
            let Some(id) = item["id"].as_str() else { continue };
            let Some(link) = links.get(id) else { continue };
            if item["account"].as_i64().is_some_and(|n| n != link.account) {
                continue;
            }
            let row = by_id.get(link.replay_id.as_str());
            if row.is_some_and(|r| r.account.is_some_and(|a| a != link.account)) {
                continue;
            }
            if id != link.replay_id {
                redundant.insert(link.replay_id.as_str());
                item["replay_id"] = json!(link.replay_id);
            }
            item["account"] = json!(link.account);
            if let Some(row) = row {
                item["result"] = json!(if row.draw {
                    "draw"
                } else if row.win {
                    "win"
                } else {
                    "loss"
                });
                item["duration"] = json!(row.duration);
            } else if let Some(report) = &link.report {
                let result = match report.win {
                    Some(true) => "win",
                    Some(false) => "loss",
                    None => "draw",
                };
                if !item["result"].is_null() && item["result"] != result {
                    continue;
                }
                item["result"] = json!(result);
                item["recovery"] = json!(report);
                for (key, v) in [("pre", link.facts.forecast()), ("p5", link.facts.p5), ("without", link.facts.without), ("with", link.facts.with)] {
                    item["recovery"][key] = json!(v);
                }
            }
        }
        // A previous import may already have reconstructed a second copy. Keep the actual live prediction.
        items.retain(|v| !(v["battle"]["imported"] == true && v["id"].as_str().is_some_and(|id| redundant.contains(id))));
    }

    pub fn correct_players(&self, id: &str, players: &mut Value) {
        let links = self.links.lock().unwrap();
        let Some(link) = links.get(id) else { return };
        let Some(report) = &link.report else { return };
        if let Some(me) = players.as_array_mut().into_iter().flatten().find(|p| p["account"].as_i64() == Some(link.account)) {
            if me["xp"].is_null() {
                me["damage"] = json!(report.damage);
                me["exact"] = json!(true);
                me["credit"] = json!(0);
            }
        }
    }

    // Called off the HTTP and battle loops. Login may follow the radar's initial scan.
    pub fn sync(&self, recent: &Recent, data: &Path, dirs: &[PathBuf], defs: &Path, scan: Scan<'_>) {
        let _writer = self.writer.lock().unwrap();
        let floor = recent.read_floor(data);
        let since = match scan {
            Scan::Import { since, .. } => since.max(floor.as_deref()),
            _ => floor.as_deref(),
        };
        let logs = data.join("live-log");
        let saved = data.join(FILE);
        let old = Self::saved(data).ok();
        let mut links = old.clone().unwrap_or_else(|| self.links.lock().unwrap().clone());
        let rows = recent.rows();
        let by_id: HashMap<_, _> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
        let all: BTreeMap<_, _> = history::log_ids(&logs).into_iter().filter_map(|id| Some((history::parse_battle_time(&id)?, id))).collect();
        links.retain(|id, l| {
            if !history::is_id(&l.replay_id) || !history::is_id(id) || l.account <= 0 {
                return false;
            }
            if by_id.contains_key(l.replay_id.as_str()) {
                l.report = None;
            }
            (id != &l.replay_id || l.report.is_some()) && history::parse_battle_time(id).is_some_and(|t| all.contains_key(&t))
        });
        let mut files = Vec::new();
        for dir in dirs {
            store::replays(dir, &mut files);
        }
        let mut notices = None;
        let read_reports = || dirs.first().and_then(|p| p.parent()).map(|game| reports::read(&game.join("profile"))).unwrap_or_default();
        let mut catalog = None;
        let mut claimed = HashSet::new();
        for file in files {
            let Some(rid) = file.file_name().and_then(|n| n.to_str()).and_then(store::replay_id) else { continue };
            if since.is_some_and(|bound| rid < bound) {
                continue;
            }
            let Some(time) = history::parse_battle_time(rid) else { continue };
            let nearby = all.range(time - 5..=time + 5).map(|(_, id)| id.as_str()).collect::<Vec<_>>();
            if nearby.is_empty() {
                continue;
            }
            let row = by_id.get(rid).copied();
            if let (Some(row), [only]) = (row, nearby.as_slice()) {
                if *only == rid {
                    if scan.repair(rid) && history::needs_settlement(&logs, rid) {
                        repair_one(recent, &logs, rid, &file, defs, row);
                    }
                    continue;
                }
            }
            let Some((account, arena_id)) =
                std::fs::File::open(&file).ok().and_then(research::identity).and_then(|(a, b)| Some((a.parse::<i64>().ok()?, b.parse::<u64>().ok()?)))
            else {
                continue;
            };
            let Some(header) = replay::header_arena(&file) else { continue };
            if !arena::recorded_json(&header) || row.is_some_and(|r| r.account.is_some_and(|a| a != account)) {
                continue;
            }
            let mut matches = nearby
                .into_iter()
                .filter_map(|id| {
                    if id != rid && by_id.contains_key(id) {
                        return None;
                    }
                    let head = history::read_head(&logs, id)?;
                    let battle = &head["battle"];
                    (history::matches_replay(battle, id, &header, account) && (id == rid || same_roster(battle, &header))).then_some((id, battle["imported"] == true))
                })
                .collect::<Vec<_>>();
            if matches.iter().any(|(_, imported)| !imported) {
                matches.retain(|(_, imported)| !imported);
            }
            let [(id, _)] = matches.as_slice() else { continue };
            let id = *id;
            if id != rid && all.contains_key(&time) && !history::read_head(&logs, rid).is_some_and(|h| h["battle"]["imported"] == true) {
                continue;
            }
            if !claimed.insert(id.to_owned()) {
                continue;
            }
            let mut link = Link { account, replay_id: rid.to_string(), report: None, facts: Default::default() };
            if let Some(r) = row {
                if scan.repair(id) && history::needs_settlement(&logs, id) {
                    repair_one(recent, &logs, id, &file, defs, r);
                }
                if id != rid {
                    let facts = log::facts(&logs.join(format!("{id}.jsonl")), account);
                    if facts != r.log && facts != Default::default() {
                        recent.relog(rid, facts);
                    }
                }
            } else {
                if catalog.get_or_insert_with(|| ships::Catalog::load_for(Some(data.join("ships-extra.json")), false)).plays_test_ship(&header) {
                    continue;
                }
                let reports = notices.get_or_insert_with(read_reports);
                let previous = links.get(id).filter(|l| l.account == account && l.replay_id == rid).and_then(|l| l.report.as_ref());
                link.report = reports
                    .get(&arena_id)
                    .map_or(previous, Option::as_ref)
                    .filter(|r| {
                        r.arena_id == arena_id
                            && header["mapId"].as_u64() == Some(r.map_id)
                            && header["vehicles"].as_array().is_some_and(|vs| vs.iter().any(|v| v["relation"] == 0 && v["shipId"].as_u64() == Some(r.ship_id)))
                    })
                    .cloned();
            }
            if rid != id || link.report.is_some() {
                links.insert(id.to_string(), link);
            } else {
                links.remove(id);
            }
        }
        // The packed head can retain the verified replay identity after the game has pruned the file.
        for id in all.values() {
            if claimed.contains(id) || by_id.contains_key(id.as_str()) || !store::read_now(id, since) {
                continue;
            }
            let Some(head) = history::read_head(&logs, id) else { continue };
            let meta = &head["research_replay"]["battle_meta"];
            let Some(key) = meta["arena_unique_id"].as_str().and_then(|s| s.parse::<u64>().ok()) else { continue };
            let Some(entry) = notices.get_or_insert_with(read_reports).get(&key) else { continue };
            let Some(report) = entry else {
                links.remove(id);
                continue;
            };
            let battle = &head["battle"];
            let Some(account) = history::battle_owner(battle).0 else { continue };
            let ship = report.ship_id.to_string();
            if meta["perspective_account_id"].as_str().and_then(|s| s.parse::<i64>().ok()) != Some(account)
                || meta["map_id"] != report.map_id
                || meta["match_group"] != battle["mode"]
                || !matches!(battle["mode"].as_str(), Some("pvp" | "ranked" | "clan"))
                || history::battle_has_bots(battle)
                || !battle["allies"]["players"].as_array().is_some_and(|ps| ps.iter().any(|p| p["is_self"] == true && p["ship"]["id"] == ship))
                || catalog.get_or_insert_with(|| ships::Catalog::load_for(Some(data.join("ships-extra.json")), false)).is_test(&ship)
            {
                continue;
            }
            links.insert(id.clone(), Link { account, replay_id: id.clone(), report: Some(report.clone()), facts: Default::default() });
        }
        if old.as_ref().is_some_and(|o| o != &links) {
            if let Err(e) = cache::replace(&saved, json!(links).to_string()) {
                eprintln!("补发战报保存失败: {e}");
            }
        }
        for (id, link) in &mut links {
            if link.report.is_some() {
                link.facts = log::facts(&logs.join(format!("{id}.jsonl")), link.account);
            }
        }
        let mut current = self.links.lock().unwrap();
        if *current != links {
            *current = links;
            self.revision.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }
}

// A small clock difference alone is never a match. Require the same ships on both sides.
fn same_roster(battle: &Value, header: &Value) -> bool {
    let mut logged = Vec::new();
    for side in ["allies", "enemies"] {
        let Some(players) = battle[side]["players"].as_array().filter(|p| !p.is_empty()) else { return false };
        for p in players {
            let Some(ship) = p["ship"]["id"].as_str().and_then(|v| v.parse::<u64>().ok()) else { return false };
            logged.push((side == "enemies", ship));
        }
    }
    let Some(vehicles) = header["vehicles"].as_array() else { return false };
    let mut replayed = Vec::new();
    for v in vehicles {
        let (Some(team), Some(ship)) = (v["relation"].as_u64(), v["shipId"].as_u64()) else { return false };
        replayed.push((team == 2, ship));
    }
    logged.sort_unstable();
    replayed.sort_unstable();
    logged == replayed
}

fn repair_one(recent: &Recent, logs: &Path, id: &str, file: &Path, defs: &Path, row: &Row) {
    match history::repair_settlement(logs, id, file, defs, &logs.with_file_name("expected.json")) {
        Ok(true) => {
            recent.relog(&row.id, log::facts(&logs.join(format!("{id}.jsonl")), row.account.unwrap_or(0)));
            recent.recovery.revision.fetch_add(1, std::sync::atomic::Ordering::Release);
            eprintln!("{id}: 从完整录像补齐结算");
        }
        Ok(false) => {}
        Err(e) => eprintln!("{id}: 结算未补齐: {e:#}"),
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use radar_core::recent::store::Store;

    #[test]
    fn recovery_login_after_start_rotation_and_full_row_priority() {
        let data = std::env::temp_dir().join(format!("port-recovery-{}", std::process::id()));
        let logs = data.join("live-log");
        let profile = data.join("profile");
        let dirs = [data.join("replays")];
        for dir in [&profile, &logs, &dirs[0]] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let id = "20261210_064245";
        let ship = 4276041424u64;
        let battle = json!({"map":"A","mode":"pvp","date_time":"10.12.2026 06:42:45","win":{"margin":0.62},
            "allies":{"players":[{"name":"Solo","is_self":true,"account_id":"7","ship":{"id":ship.to_string()}}]}});
        let arena = json!({"vehicles":[{"id":1,"relation":0,"shipId":ship,"name":"Solo"}],"matchGroup":"pvp",
            "mapDisplayName":"A","mapId":13,"playersPerTeam":12,"dateTime":"10.12.2026 06:42:45"});
        let mut bytes = vec![0x12, 0x32, 0x34, 0x11, 3, 0, 0, 0];
        for block in [arena.to_string().as_bytes(), b"", b"7.123"] {
            bytes.extend_from_slice(&(block.len() as u32).to_le_bytes());
            bytes.extend_from_slice(block);
        }
        let file = dirs[0].join(format!("{id}_ship.wowsreplay"));
        std::fs::write(&file, bytes).unwrap();
        let original = format!("{}\n{}\n", json!({"battle":battle}), json!({"live":{"sec":300,"p":0.71,"players":[{"account":7,"damage":123}]}}));
        let log_file = logs.join(format!("{id}.jsonl"));
        std::fs::write(&log_file, &original).unwrap();
        let service = || Recent::open(Store::open(data.join("recent.jsonl")));
        let first = service();
        let list = |recent: &Recent| {
            recent.recovery.sync(recent, &data, &dirs, &data, Scan::Login);
            let mut items = vec![json!({"id":id,"battle":battle,"account":7})];
            recent.recovery.decorate(&mut items, &recent.rows());
            items.remove(0)
        };
        assert!(list(&first)["result"].is_null());
        let notice = concat!(
            "2026-12-11 08:00:00.000: INFO: [Script] [SysMessagesFactory] Got message: ",
            "{'typeId': 5, 'postponed': True, 'data': {'arenaUniqueID': 123L, 'mapTypeId': 13, 'shipId': 4276041424L, ",
            "'teamId': 1, 'winnerTeamId': 1, 'damage': 42001, 'shipsKilled': 0, 'killerWeapon': 1, 'gameMode': 7, ",
            "'battleCreateTime': 1796852595, 'isAFK': False, 'isLeaver': False, 'isTShooter': False, 'expPenalty': 0, ",
            "'creditsPenalty': 0, 'creditsCompensation': 0, 'achievements': (), 'economicCurrency': ()}}, builder: x.BattleResultsMessageBuilder;\n"
        );
        let py = profile.join("python_2.log");
        std::fs::write(&py, notice.replace("123L", "124L")).unwrap();
        assert!(list(&first)["recovery"].is_null());
        std::fs::write(&py, notice).unwrap();
        first.hold_from(Some("20261211_000000".into()));
        assert!(list(&first)["result"].is_null());
        first.hold_from(None);
        let got = list(&first);
        assert_eq!(first.recovery.accounts(), vec![(7, id.to_string())]);
        std::fs::write(&py, format!("{notice}{}", notice.replace("42001", "123"))).unwrap();
        assert!(list(&first)["recovery"].is_null());
        std::fs::write(&py, notice).unwrap();
        assert_eq!(list(&first), got);
        assert_eq!(got["result"], "win");
        assert_eq!(got["recovery"]["damage"], 42001);
        assert_eq!(got["recovery"]["p5"], 0.71);
        assert!(got["duration"].is_null());
        assert!(first.rows().is_empty());
        let mut players = json!([{"account":7,"damage":123},{"account":8,"damage":77}]);
        first.recovery.correct_players(id, &mut players);
        assert_eq!(players[0]["damage"], 42001);
        assert_eq!(players[1], json!({"account":8,"damage":77}));
        // The game may prune a replay after packing. Its verified identity and the port notice still suffice.
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_file(data.join("history-recovery.json")).unwrap();
        let meta = research::metadata(&arena, "7", "123");
        let archived = original.replacen("}\n", &format!(",\"research_replay\":{{\"battle_meta\":{meta}}}}}\n"), 1);
        for invalid in [archived.replace(r#""map_id":13"#, r#""map_id":14"#), archived.replace(r#""perspective_account_id":"7""#, r#""perspective_account_id":"8""#)] {
            std::fs::write(&log_file, invalid).unwrap();
            assert!(list(&service())["recovery"].is_null());
        }
        std::fs::write(&log_file, &archived).unwrap();
        assert_eq!(list(&service()), got);
        std::fs::write(&py, "").unwrap();
        let second = service();
        assert_eq!(list(&second), got);
        let mut fixture: Value = serde_json::from_str(include_str!("../../radar-core/tests/fixtures/recent_rows.json")).unwrap();
        let row = &mut fixture["rows"][0];
        row["id"] = json!(id);
        row["account"] = json!(7);
        row["ship"] = json!(ship.to_string());
        second.merge(vec![serde_json::from_value(row.clone()).unwrap()]).unwrap();
        assert!(list(&second)["recovery"].is_null());
        assert_eq!(std::fs::read_to_string(log_file).unwrap(), archived);
        std::fs::remove_dir_all(data).unwrap();
    }
}
