//! Per-battle display cache. The relay never learns which of these ships is being played.
use radar_core::{api::Http, battle::BattleView, fetch::{self, ShipModes, Status}, game::Region, relay::{Answer, Relay}};
use std::{collections::HashMap, time::Duration};

type Totals = HashMap<String, ShipModes>;

/// An answer can arrive after the normal stats deadline. Refresh only the served view in that case.
#[derive(Default)]
pub(super) struct Snapshot {
    totals: Totals,
    pub(super) changed: bool,
}

impl Snapshot {
    pub(super) fn new(totals: Totals) -> Self {
        Self { totals, changed: false }
    }

    pub(super) fn receive(&mut self, region: Region, answer: &mut Answer) {
        if !answer.ship_modes.is_empty() {
            merge(&mut self.totals, region, answer);
            self.changed = true;
        }
    }

    pub(super) fn display(&mut self, view: &BattleView) -> Option<BattleView> {
        self.changed = false;
        with_totals(view, &self.totals)
    }
}

fn merge(modes: &mut Totals, region: Region, answer: &mut Answer) {
    for (id, rows) in std::mem::take(&mut answer.ship_modes) {
        for (ship, mode, battles, wins, damage) in rows {
            let m = modes.entry(format!("{}:{id}:{ship}", region.code())).or_default();
            let count = match mode {
                0 => &mut m.solo,
                1 => &mut m.div2,
                2 => &mut m.div3,
                _ => continue,
            };
            // A direct detail fetch wins ties. Older observations cannot roll its counters back.
            if battles > count.battles && wins >= count.wins && wins - count.wins <= battles - count.battles {
                *count = radar_core::fetch::Combat { battles, wins, damage, ..Default::default() };
            }
        }
    }
}

/// One ship's counts for a row the user opened: the shared cache, then Yuyuko (user, 2026-12-30:
/// "服务器没有就去请求yuyuko"), then Vortex, which has the accounts Yuyuko does not follow.
pub(crate) async fn of_ship(relay: Option<&Relay>, http: &Http, region: Region, id: &str, ship: &str) -> anyhow::Result<ShipModes> {
    if let (Some(r), Ok(n)) = (relay, id.parse::<u64>()) {
        let heard = tokio::time::timeout(Duration::from_secs(3), r.lookup_heard(region, vec![n], vec![], vec![], 0, None, None, true)).await;
        if let Some(m) = heard.ok().flatten().and_then(|mut a| whole(region, &mut a, n, ship)) {
            return Ok(m);
        }
    }
    if let Ok(Ok(m)) = tokio::time::timeout(Duration::from_secs(6), fetch::yuyuko_ship_modes(http, region, id, ship)).await {
        return Ok(m);
    }
    fetch::ship_modes_with(http, region, id, ship).await
}

/// The cache's counts of `ship`, unless a group is missing that the ship's total says was played.
fn whole(region: Region, answer: &mut Answer, id: u64, ship: &str) -> Option<ShipModes> {
    let total = answer.accounts.iter().find(|h| h.id == id)?.data.ships.get(ship)?.battles;
    let mut modes = Totals::new();
    merge(&mut modes, region, answer);
    let m = modes.remove(&format!("{}:{id}:{ship}", region.code()))?;
    let played = [m.solo.battles, m.div2.battles, m.div3.battles];
    (!played.contains(&0) || played.iter().sum::<u64>() == total).then_some(m)
}

fn with_totals(view: &BattleView, modes: &Totals) -> Option<BattleView> {
    if modes.is_empty() || !matches!(view.mode.as_str(), "" | "pvp") { return None; }
    let mut ui = None;
    for (enemy, team) in [(false, &view.allies), (true, &view.enemies)] {
        for (index, p) in team.players.iter().enumerate() {
            if p.status != Status::Ready || p.ship.stand_in.is_some() { continue; }
            let Some(id) = p.account_id.as_deref() else { continue };
            let region = if view.region.is_wg() {
                id.parse().ok().and_then(Region::from_account).filter(|r| r.is_wg()).unwrap_or(view.region)
            } else { view.region };
            let Some(m) = modes.get(&format!("{}:{id}:{}", region.code(), p.ship.id)) else { continue };
            let copy = ui.get_or_insert_with(|| view.clone());
            let dest = if enemy { &mut copy.enemies } else { &mut copy.allies };
            dest.players[index].ship_modes = Some(m.clone());
        }
    }
    ui
}

#[cfg(test)]
mod tests {
    use super::*;
    use radar_core::{arena, battle, fetch::{Combat, RawPlayer}, relay, ships};
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn an_opened_row_asks_the_shared_cache_then_yuyuko_then_vortex() {
        let mut server = radar_core::test_http::Server::start().await;
        let dir = std::env::temp_dir().join(format!("potato-radar-of-ship-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(relay::PLACE_FILE), json!({"urls": [format!("http://{}", server.addr)], "ca": "", "issued": 1, "public": false}).to_string()).unwrap();
        std::fs::write(dir.join("relay-key.txt"), "1.secret\n").unwrap();
        let cache = Relay::new_plain_for_test(&dir).unwrap();
        let (id, ship) = (2_000_000_042_u64, 3_248_404_240_u32);

        // who was asked after the cache, and the solo wins shown
        let asked = Arc::new(Mutex::new(Vec::new()));
        let http = |yuyuko: Value| {
            let (mut h, asked) = (fetch::vortex_http().unwrap(), asked.clone());
            h.answer = Some(Arc::new(move |url: &str| {
                let (who, v) = if url.contains("shinoaki") {
                    assert!(url.ends_with(&format!("/account/ship/info?server=asia&accountId={id}&shipId={ship}")), "{url}");
                    ("yuyuko", yuyuko.clone())
                } else {
                    ("vortex", json!({"status": "ok", "data": {id.to_string(): {"statistics": {ship.to_string(): {"pvp_solo": {"battles_count": 30, "wins": 3}}}}}}))
                };
                asked.lock().unwrap().push(who);
                (Duration::ZERO, Some(v))
            }));
            h
        };
        let follows = json!({"code": 200, "data": {"typeInfo": {"PVP_SOLO": {"battleInfo": {"battleInfo": {"battle": 30, "wins": 2}}}}}});
        let has = |rows: Value| {
            let mut a = serde_json::to_value(Answer::default()).unwrap();
            let total = |battles| json!({"battles": battles, "wins": 1, "damage": 900, "frags": 0, "survived": 0});
            a["accounts"] = json!([{"id": id, "age": 60, "trusted": true, "data": {
                "account": {"hidden": false, "pvp": total(99), "solo": total(0), "karma": null, "base_xp": null, "deep": null},
                "ships": {ship.to_string(): total(30), (ship + 1).to_string(): total(30)}}}]);
            a["ship_modes"] = json!({id.to_string(): rows});
            a.to_string()
        };
        // all three groups or their whole sum; a group it never saw is not a group never played
        let (every, sum, part) = (json!([[ship, 0, 9, 1, 9], [ship, 1, 9, 1, 9], [ship, 2, 9, 1, 9]]), json!([[ship, 0, 30, 1, 9]]), json!([[ship, 0, 9, 1, 9]]));
        let other = json!([[ship + 1, 0, 30, 1, 9]]);
        for (rows, yuyuko, wins, who) in [
            (every, &follows, 1, &[][..]),
            (sum, &follows, 1, &[]),
            (part, &follows, 2, &["yuyuko"]),
            (other, &follows, 2, &["yuyuko"]),
            (json!([]), &json!({"code": 405}), 3, &["yuyuko", "vortex"]),
        ] {
            let (http, (id, ship)) = (http(yuyuko.clone()), (id.to_string(), ship.to_string()));
            let (got, body) = tokio::join!(of_ship(Some(&cache), &http, Region::Asia, &id, &ship), async {
                let r = server.next().await;
                let body = r.body.clone();
                r.respond("200 OK", has(rows));
                body
            });
            assert_eq!((got.unwrap().solo.wins, &std::mem::take(&mut *asked.lock().unwrap())[..]), (wins, who));
            let q: Value = serde_json::from_slice(&relay::gunzip_for_test(&body).unwrap()).unwrap();
            assert_eq!((&q["accounts"], &q["ship_modes"]), (&json!([2_000_000_042_u64]), &json!(true)));
            assert!(!q.to_string().contains(&ship), "the cache is not told which ship: {q}");
        }
        // without the cache
        assert_eq!(of_ship(None, &http(follows), Region::Asia, &id.to_string(), &ship.to_string()).await.unwrap().solo.wins, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ship_modes_match_ship_realm_and_public_status_without_changing_the_saved_view() {
        if radar_model_sys::is_stub() { return; }
        let arena = arena::parse_arena_bytes(br#"{"vehicles":[{"id":1,"name":"Alpha","relation":2,"shipId":3248404240}],"matchGroup":"pvp"}"#).unwrap();
        let total = Combat { battles: 100, wins: 50, damage: 5_000_000, ..Default::default() };
        let mut row = RawPlayer::new("Alpha");
        row.account_id = Some("2000000042".into());
        row.status = Status::Ready;
        row.overall = total;
        row.ships.insert("3248404240".into(), total);
        let mut view = battle::build(&arena, Region::Asia, vec![row], &ships::Catalog::load(None), &Default::default());
        let mut answer = Answer::default();
        let id = 2_000_000_042;
        let ship = 3_248_404_240;
        let mut modes = Totals::new();
        answer.ship_modes.insert(id, vec![(ship, 0, 19, 7, 999)]);
        merge(&mut modes, Region::Ru, &mut answer);
        answer.ship_modes.insert(id, vec![(ship + 1, 0, 29, 15, 999)]);
        merge(&mut modes, Region::Asia, &mut answer);
        assert!(with_totals(&view, &modes).is_none());
        let local = ShipModes { solo: Combat { battles: 10, wins: 7, ..Default::default() }, ..Default::default() };
        modes.insert(format!("asia:{id}:{ship}"), local);
        answer.ship_modes.insert(id, vec![(ship, 0, 8, 4, 99), (ship, 1, 12, 0, 25), (ship, 2, 9, 6, 32)]);
        let mut snapshot = Snapshot::new(modes);
        snapshot.receive(Region::Asia, &mut answer);
        assert!(snapshot.changed);
        let ui = snapshot.display(&view).unwrap();
        assert!(!snapshot.changed);
        let p = &ui.enemies.players[0];
        let m = p.ship_modes.as_ref().unwrap();
        assert_eq!((m.solo.battles, m.solo.wins, m.div2.battles, m.div2.wins, m.div3.battles, m.div3.wins), (10, 7, 12, 0, 9, 6));
        assert_eq!(p.score, view.enemies.players[0].score);
        assert!(serde_json::to_value(&view).unwrap()["enemies"]["players"][0].get("ship_modes").is_none());
        view.mode = "ranked".into();
        assert!(snapshot.display(&view).is_none());
        view.mode = "pvp".into();
        view.enemies.players[0].status = Status::Hidden;
        assert!(snapshot.display(&view).is_none());
    }
}
