//! wows-numbers expected values for PR, cached on disk for a day.
use crate::api::Http;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub const URL: &str = "https://api.wows-numbers.com/personal/rating/expected/json/";

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Expected {
    #[serde(rename = "average_damage_dealt")]
    pub damage: f64,
    #[serde(rename = "average_frags")]
    pub frags: f64,
    /// percent, e.g. 51.2
    pub win_rate: f64,
}

pub type ExpectedMap = HashMap<String, Expected>;

/// Ships without data come back as `[]`; those entries are dropped.
pub fn parse(text: &str) -> Result<ExpectedMap> {
    let raw: serde_json::Value = serde_json::from_str(text)?;
    let data = raw["data"].as_object().context("期望值数据缺少 data")?;
    Ok(data.iter().filter_map(|(id, v)| serde_json::from_value::<Expected>(v.clone()).ok().map(|e| (id.clone(), e))).collect())
}

/// What the last download left, however old.
pub fn cached(cache: &Path) -> Result<ExpectedMap> {
    parse(&std::fs::read_to_string(cache)?)
}

// Serialize the compare-and-replace step, never the network request.
static UPDATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn timestamp(text: &str) -> Option<f64> {
    serde_json::from_str::<serde_json::Value>(text).ok()?.get("time")?.as_f64()
}

fn usable(text: &str) -> Result<ExpectedMap> {
    let map = parse(text)?;
    anyhow::ensure!(!map.is_empty(), "期望值数据为空");
    Ok(map)
}

/// The table the release's zip carries beside the exe (`from`) into the data folder (`cache`), unless the one there is
/// as new (by the table's own `time`); `from` is removed unless writing it failed (it is tried again at the next start).
/// The file taken is dated by that `time`, so `load` still downloads a newer one when it is older than a day. True when
/// it was taken.
pub fn adopt(from: &Path, cache: &Path) -> Result<bool> {
    if !crate::own::absent(from) && !crate::own::file(from) {
        anyhow::bail!("{} 不是普通文件", from.display());
    }
    let text = std::fs::read_to_string(from)?;
    let _guard = UPDATE.lock().unwrap_or_else(|e| e.into_inner());
    let parsed = parse(&text);
    let made = timestamp(&text);
    let current = std::fs::read_to_string(cache).ok().filter(|s| usable(s).is_ok()).and_then(|s| timestamp(&s));
    if !(parsed.as_ref().is_ok_and(|m| !m.is_empty()) && current < made) {
        // a broken one too: it would only be read and refused again at every start
        crate::own::remove_file(from).ok();
        return parsed.map(|_| false);
    }
    if let Some(dir) = cache.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::cache::replace(cache, &text)?;
    let at = made.and_then(|t| Duration::try_from_secs_f64(t).ok()).and_then(|d| SystemTime::UNIX_EPOCH.checked_add(d));
    if let Some(at) = at {
        std::fs::File::options().write(true).open(cache).and_then(|f| f.set_modified(at)).ok();
    }
    crate::own::remove_file(from).ok();
    Ok(true)
}

/// Uses the cache when it is younger than a day; on download failure falls back to a stale cache.
pub async fn load(http: &Http, cache: &Path) -> Result<ExpectedMap> {
    let age = std::fs::metadata(cache).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if age.is_some_and(|a| a < Duration::from_secs(86_400)) {
        if let Some(map) = cached(cache).ok().filter(|map| !map.is_empty()) {
            return Ok(map);
        }
    }
    let downloaded = http.json(URL, &[], false).await.and_then(|value| {
        let text = value.to_string();
        let map = usable(&text)?;
        Ok((value["time"].as_f64(), text, map))
    });
    let _guard = UPDATE.lock().unwrap_or_else(|e| e.into_inner());
    let local = std::fs::read_to_string(cache).ok().and_then(|s| usable(&s).ok().map(|map| (timestamp(&s), map)));
    let (made, text, map) = match downloaded {
        Ok(update) => update,
        Err(e) => return local.map(|(_, map)| map).ok_or(e).context("下载 wows-numbers 期望值失败且没有缓存"),
    };
    if let Some((time, previous)) = local {
        if time > made {
            return Ok(previous);
        }
    }
    if let Some(dir) = cache.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    crate::cache::replace(cache, text).ok();
    Ok(map)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_drops_empty() {
        let m = super::parse(r#"{"time":1,"data":{"1":[],"2":{"average_damage_dealt":50000.0,"average_frags":0.8,"win_rate":50.5}}}"#).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m["2"].win_rate, 50.5);
    }

    #[test]
    fn adopt_takes_the_zips_table_only_when_newer() {
        let dir = std::env::temp_dir().join(format!("potato-radar-adopt-{}", std::process::id()));
        let (from, cache) = (dir.join("beside-exe.json"), dir.join("data").join("expected.json"));
        std::fs::create_dir_all(&dir).unwrap();
        let table = |time: u32, damage: f64| format!(r#"{{"time":{time},"data":{{"1":{{"average_damage_dealt":{damage},"average_frags":0.8,"win_rate":50}}}}}}"#);
        let held = || super::cached(&cache).unwrap()["1"].damage;
        // nothing in the data folder yet: taken, and gone from beside the exe
        std::fs::write(&from, table(100, 1.0)).unwrap();
        assert!(super::adopt(&from, &cache).unwrap() && held() == 1.0 && !from.exists());
        // an older or as old one is not
        std::fs::write(&from, table(100, 2.0)).unwrap();
        assert!(!super::adopt(&from, &cache).unwrap() && held() == 1.0 && !from.exists());
        // a newer one is
        std::fs::write(&from, table(200, 3.0)).unwrap();
        assert!(super::adopt(&from, &cache).unwrap() && held() == 3.0);
        // a broken one is refused and removed
        std::fs::write(&from, "not json").unwrap();
        assert!(super::adopt(&from, &cache).is_err() && held() == 3.0 && !from.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    async fn expected_case(tag: &str, reply: Option<serde_json::Value>) -> (Option<f64>, Option<f64>, u32) {
        let path = std::env::temp_dir().join(format!("expect-{}-{}.json", tag, std::process::id()));
        let previous = serde_json::json!({"time":200,"data":{"42":{"average_damage_dealt":60000.0,"average_frags":1.0,"win_rate":52.0}}});
        std::fs::write(&path, previous.to_string()).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90000))
            .unwrap();
        let mut http =
            crate::api::Http::new(crate::api::ApiConfig { spacing: std::time::Duration::ZERO, retry_attempts: 0, ..Default::default() })
                .unwrap();
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let h = hits.clone();
        http.answer = Some(std::sync::Arc::new(move |_| {
            h.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            (std::time::Duration::ZERO, reply.clone())
        }));
        let returned = super::load(&http, &path).await.ok().and_then(|m| m.get("42").map(|x| x.damage));
        let disk = super::cached(&path).ok().and_then(|m| m.get("42").map(|x| x.damage));
        let _ = super::load(&http, &path).await;
        let n = hits.load(std::sync::atomic::Ordering::Relaxed);
        (returned, disk, n)
    }

    #[tokio::test]
    async fn expected_control() {
        let (r, d, _) = expected_case("timeout", None).await;
        assert_eq!((r, d), (Some(60000.), Some(60000.)));
        let newer = serde_json::json!({"time":201,"data":{"42":{"average_damage_dealt":70000.0,"average_frags":1.0,"win_rate":52.0}}});
        assert_eq!(expected_case("new", Some(newer)).await, (Some(70000.), Some(70000.), 1));
    }

    #[tokio::test]
    async fn empty_expected_cannot_replace_good_table() {
        let (r, d, _) = expected_case("empty", Some(serde_json::json!({"time":201,"data":{"42":[]}}))).await;
        assert_eq!((r, d), (Some(60000.), Some(60000.)));
    }

    #[tokio::test]
    async fn expected_missing_data_keeps_fallback() {
        let (r, d, _) = expected_case("no-data", Some(serde_json::json!({"status":"not_ready"}))).await;
        assert_eq!((r, d), (Some(60000.), Some(60000.)));
    }

    #[tokio::test]
    async fn older_expected_cannot_replace_newer_table() {
        let older = serde_json::json!({"time":100,"data":{"42":{"average_damage_dealt":30000.0,"average_frags":1.0,"win_rate":50.0}}});
        let (r, d, _) = expected_case("old", Some(older)).await;
        assert_eq!((r, d), (Some(60000.), Some(60000.)));
    }
}
