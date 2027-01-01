//! The single requests a lookup is made of, beyond vortex's own (`progressive::Vortex`).
use super::parse::{parse_clan_info, parse_recent, parse_vortex_ship_modes, parse_wg_ships, parse_yuyuko_ship_modes};
use super::{ClanInfo, Combat, Recent, ShipModes};
use crate::api::{self, clans_base, vortex_base, Http};
use crate::game::Region;
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::HashMap;

pub const YUYUKO_URL: &str = "https://v3-api.wows.shinoaki.com/public/wows/account/day/list/info";
const YUYUKO_SHIP_URL: &str = "https://v3-api.wows.shinoaki.com/public/wows/account/ship/info";

/// account/list of the public API: the account ids of a comma-separated list of names.
pub(super) async fn account_list(http: &Http, region: Region, names: &str) -> Result<Value> {
    http.wg_json(&http.wg_url(region, "account/list", &[("type", "exact"), ("search", names)])?).await
}

/// account/info of the public API for a comma-separated list of account ids; `full` adds what `parse_deep` reads.
pub(super) async fn accounts(http: &Http, region: Region, ids: &str, full: bool) -> Result<Value> {
    if full {
        let extra = "statistics.pvp_solo,statistics.pvp_div2,statistics.pvp_div3,statistics.rank_solo,statistics.club";
        http.wg_json(&http.wg_url(region, "account/info", &[("account_id", ids), ("extra", extra)])?).await
    } else {
        let fields = "hidden_profile,statistics.pvp.battles,statistics.pvp.wins,statistics.pvp.damage_dealt,statistics.pvp.frags,statistics.pvp.survived_battles,statistics.pvp_solo.battles,statistics.pvp_solo.wins";
        http.wg_json(&http.wg_url(region, "account/info", &[("account_id", ids), ("extra", "statistics.pvp_solo"), ("fields", fields)])?).await
    }
}

/// WG clans portal `clanbase/<clan_id>/claninfo/` (one call per distinct clan).
pub async fn clan_info(http: &Http, region: Region, clan_id: i64) -> Result<Option<ClanInfo>> {
    let Some(base) = clans_base(region) else { return Ok(None) };
    let v = http.json(&format!("{base}{clan_id}/claninfo/"), &[], false).await?;
    Ok(parse_clan_info(clan_id, &v))
}

/// ships/stats of the public API: every ship of one account.
pub(super) async fn ship_stats(
    http: &Http, region: Region, id: &str, ship_id: Option<u64>, zero_battles: bool, replacing: bool,
) -> Result<(HashMap<String, Combat>, super::evidence::ShipEvidence)> {
    let fields = "ship_id,pvp.battles,pvp.wins,pvp.damage_dealt,pvp.frags,pvp.survived_battles";
    let v = http.wg_json(&http.wg_url(region, "ships/stats", &[("account_id", id), ("fields", fields)])?).await?;
    let at = super::evidence::now();
    let unavailable = || api::busy("单舰战绩暂不可用");
    let records = v["data"].get(id).ok_or_else(unavailable)?;
    // For a new account WG can return an explicit null instead of an empty fleet.
    if zero_battles && records.is_null() {
        return Ok((HashMap::new(), super::evidence::ShipEvidence::read(None, at, true)));
    }
    let list = records.as_array().ok_or_else(unavailable)?;
    let mut seen = std::collections::HashSet::new();
    let bounded = list.len() <= 2048;
    let mut complete = bounded;
    for row in list {
        let id = row["ship_id"].as_u64().filter(|&n| n > 0).ok_or_else(unavailable)?;
        let pvp = &row["pvp"];
        if !pvp["battles"].is_u64() && !pvp["battles_count"].is_u64() {
            return Err(unavailable());
        }
        complete = complete && seen.insert(id) && super::evidence::five(pvp);
    }
    // Sparse counters can still supply a first row, but must not overwrite a known fleet.
    if replacing && !complete {
        return Err(unavailable());
    }
    let ship = ship_id.and_then(|n| {
        // A malformed or ambiguous reply must not fall back to the last duplicate as a known ship.
        if !bounded {
            return Some(&Value::Null);
        }
        let mut rows = list.iter().filter(|s| s["ship_id"].as_u64() == Some(n));
        let row = rows.next()?;
        Some(if rows.next().is_none() { row } else { &Value::Null })
    });
    Ok((parse_wg_ships(records), super::evidence::ShipEvidence::read(ship, at, complete)))
}

/// The public endpoint behind the "七天" tab of wows.shinoaki.com; no token needed.
/// Untracked accounts answer with a non-200 `code` (seen: 405, 412).
pub(super) async fn yuyuko_recent(http: &Http, region: Region, id: &str) -> Result<Option<Recent>> {
    Ok(parse_recent(&yuyuko_answer(http, region, id).await?))
}

/// Yuyuko's whole answer, for the shared cache (`relay_proto::yuyuko_slim`).
pub(super) async fn yuyuko_answer(http: &Http, region: Region, id: &str) -> Result<Value> {
    yuyuko_answer_at(http, YUYUKO_URL, region, id).await
}

async fn yuyuko_answer_at(http: &Http, base: &str, region: Region, id: &str) -> Result<Value> {
    let mut url = reqwest::Url::parse(base)?;
    url.query_pairs_mut().append_pair("server", region.code()).append_pair("accountId", id);
    let v = http.json(url.as_str(), &[("User-Agent", "potato-radar")], false).await?;
    // 541: a hidden profile, nothing to show (and to keep: the shared cache stops asking for a day)
    anyhow::ensure!(matches!(v["code"].as_i64(), Some(200 | 405 | 412 | 541)), "近期战绩服务返回 {}", v["code"]);
    Ok(v)
}

/// One ship's division modes from Yuyuko's lifetime totals; no token needed. An account it does not follow is an error.
pub(super) async fn yuyuko_ship_modes(http: &Http, region: Region, id: &str, ship_id: &str) -> Result<ShipModes> {
    let mut url = reqwest::Url::parse(YUYUKO_SHIP_URL)?;
    url.query_pairs_mut().append_pair("server", region.code()).append_pair("accountId", id).append_pair("shipId", ship_id);
    let v = http.json(url.as_str(), &[("User-Agent", "potato-radar")], false).await?;
    parse_yuyuko_ship_modes(&v).with_context(|| format!("单船战绩服务返回 {}", v["code"]))
}

/// Per-ship division modes from Vortex `/{id}/ships/{ship_id}/` (~6 KB), falling back to `/{id}/ships/` when
/// Lesta (RU) returns 404/non-200 or an empty per-ship payload.
pub(super) async fn ship_modes(http: &Http, region: Region, id: &str, ship_id: &str) -> Result<ShipModes> {
    let base = vortex_base(region);
    let one_url = format!("{base}{id}/ships/{ship_id}/");
    if let Ok(v) = http.wg_json(&one_url).await {
        if let Some(m) = parse_vortex_ship_modes(&v, id, ship_id) {
            return Ok(m);
        }
    }
    let all_url = format!("{base}{id}/ships/");
    let v = http.wg_json(&all_url).await?;
    if let Some(m) = parse_vortex_ship_modes(&v, id, ship_id) {
        return Ok(m);
    }
    if super::parse::is_hidden(&v["data"][id]) {
        return Ok(ShipModes::default());
    }
    anyhow::bail!("missing ship division stats for {id}/{ship_id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn research_does_not_assign_a_duplicate_wg_ship_to_a_player() {
        let mut http = crate::fetch::tests::quick_http();
        http.answer = Some(Arc::new(|_| {
            let v = serde_json::json!({"status":"ok","data":{"1":[
                {"ship_id":99,"pvp":{"battles":42}},
                {"ship_id":99,"pvp":{"battles":7}}
            ]}});
            (Duration::ZERO, Some(v))
        }));
        let (ships, raw) = crate::fetch::tests::paused().block_on(ship_stats(&http, Region::Asia, "1", Some(99), false, false)).unwrap();
        assert_eq!(ships["99"].battles, 7); // unchanged legacy row
        assert_eq!(raw.raw, Some(Value::Null));
        use crate::fetch::{RawPlayer, Status};
        let mut p=RawPlayer::new("A");
        p.status=Status::Ready;
        p.ships=ships;
        p.evidence.ship_id=Some(99);
        p.evidence.account(&serde_json::json!({"statistics":{"pvp":{"battles":7}}}),"wg",Some(1700000000));
        p.evidence.ships(raw);
        let saved=serde_json::to_string(&p.evidence.hint).unwrap();
        let catalog=crate::ships::Catalog::load(None);
        assert_eq!(p.research("99",&catalog)["solo"]["missing_mask"],(1<<20)-1);
        p.evidence=crate::fetch::Evidence::cached("local",1700000010,Some(10));
        p.evidence.hint=serde_json::from_str(&saved).unwrap();
        let hit=p.research("99",&catalog);
        assert_eq!(hit["ship_status"],"invalid");
        assert!(hit["ship"].is_null());
        assert_eq!(hit["solo"]["default_mask"],31);
        assert_ne!(p.research("100",&catalog)["ship_status"],"invalid");
    }

    #[tokio::test]
    async fn yuyuko_is_told_who_asks() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/list", server.local_addr().unwrap());
        let http = Http::new(crate::api::ApiConfig { retry_attempts: 0, ..Default::default() }).unwrap();
        let heard = async {
            let (mut s, _) = server.accept().await.unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(s.read_u8().await.unwrap());
            }
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\nConnection: close\r\n\r\n{\"code\":405}").await.unwrap();
            String::from_utf8(head).unwrap().to_lowercase()
        };
        let (answer, head) = tokio::join!(yuyuko_answer_at(&http, &base, Region::Asia, "5"), heard);
        assert_eq!(answer.unwrap()["code"], 405);
        assert!(head.starts_with("get /list?server=asia&accountid=5 "), "{head}");
        assert!(head.contains("\r\nuser-agent: potato-radar\r\n") && head.matches("user-agent:").count() == 1, "{head}");
    }

    #[tokio::test]
    async fn ship_modes_falls_back_to_ships_summary_on_lesta_404() {
        let mut http = crate::fetch::tests::quick_http();
        let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = sent.clone();
        http.answer = Some(Arc::new(move |url: &str| {
            log.lock().unwrap().push(url.to_string());
            if url.ends_with("/ships/999/") {
                (Duration::ZERO, None) // simulates HTTP 404 on Lesta
            } else if url.ends_with("/ships/") {
                (
                    Duration::ZERO,
                    Some(serde_json::json!({
                        "status": "ok",
                        "data": {
                            "42": {
                                "statistics": {
                                    "999": {
                                        "pvp_solo": {"battles_count": 15, "wins": 9, "damage_dealt": 900000},
                                        "pvp_div2": {"battles_count": 25, "wins": 16, "damage_dealt": 1600000},
                                        "pvp_div3": {"battles_count": 0, "wins": 0}
                                    }
                                }
                            }
                        }
                    })),
                )
            } else {
                (Duration::ZERO, None)
            }
        }));
        let m = ship_modes(&http, Region::Ru, "42", "999").await.unwrap();
        assert_eq!((m.solo.battles, m.solo.wins, m.div2.battles, m.div2.wins, m.div3.battles), (15, 9, 25, 16, 0));
        let urls = sent.lock().unwrap();
        assert_eq!(urls.len(), 2);
        assert!(urls[0].ends_with("/42/ships/999/"));
        assert!(urls[1].ends_with("/42/ships/"));
    }

    #[tokio::test]
    async fn empty_single_ship_payload_triggers_fallback_and_missing_modes_err() {
        let mut http = crate::fetch::tests::quick_http();
        http.answer = Some(Arc::new(move |url: &str| {
            if url.ends_with("/ships/999/") {
                // Single-ship response has pvp only, no division-mode keys -> must fall back
                (Duration::ZERO, Some(serde_json::json!({"status": "ok", "data": {"42": {"statistics": {"999": {"pvp": {"battles_count": 10, "wins": 5}}}}}})))
            } else if url.ends_with("/ships/") {
                (Duration::ZERO, Some(serde_json::json!({"status": "ok", "data": {"42": {"statistics": {"999": {"pvp": {"battles_count": 10, "wins": 5}}}}}})))
            } else {
                (Duration::ZERO, None)
            }
        }));
        assert!(ship_modes(&http, Region::Asia, "42", "999").await.is_err());
    }
}
