//! Ship catalog: ApeRadar's bundled ships.json, online localized catalogs, and encyclopedia lookups for new ids.
use crate::api::Http;
use crate::game::Region;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogShip {
    #[serde(rename = "name_en-us", default)]
    pub name: String,
    #[serde(rename = "name_zh-cn", default, skip_serializing_if = "Option::is_none")]
    pub name_zh: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub names: HashMap<String, String>,
    #[serde(default)]
    pub nation: String,
    pub tier: u8,
    #[serde(rename = "type")]
    pub kind: String,
}

impl CatalogShip {
    fn resolved_names(&self) -> HashMap<String, String> {
        let mut out = self.names.clone();
        if !self.name.trim().is_empty() {
            out.entry("en".to_owned()).or_insert_with(|| self.name.trim().to_owned());
        }
        if let Some(zh) = self.name_zh.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            out.entry("zh-CN".to_owned()).or_insert_with(|| zh.to_owned());
        }
        out
    }

    fn display_name(&self) -> String {
        for candidate in [
            Some(self.name.as_str()),
            self.names.get("en").map(String::as_str),
            self.name_zh.as_deref(),
            self.names.get("zh-CN").map(String::as_str),
        ]
        .into_iter()
        .flatten()
        {
            let trimmed = candidate.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
        String::new()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Ship {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub names: HashMap<String, String>,
    pub tier: u8,
    /// AirCarrier | Battleship | Cruiser | Destroyer | Submarine | Unknown
    pub kind: String,
    pub nation: String,
}

#[derive(Deserialize)]
struct CatalogFile {
    ships: HashMap<String, CatalogShip>,
}

#[derive(Clone)]
pub struct Catalog {
    ships: HashMap<String, CatalogShip>,
    cache_file: Option<PathBuf>,
    /// How strong each ship is among its tier and class (`shiptool`), by the ships known when the catalogue was read:
    /// a ship learned later has none until the next battle.
    strength: std::sync::Arc<crate::shiptool::Strength>,
}

/// An encyclopedia/ships request; Lesta's and the China server have none of their own here: the European and the
/// Asian one answer for them (ships only they have stay unknown).
fn encyclopedia(http: &Http, region: Region, params: &[(&str, &str)]) -> Result<String> {
    let region = match region {
        Region::Ru => Region::Eu,
        Region::Cn => Region::Asia,
        other => other,
    };
    let params: Vec<(&str, &str)> = [("fields", "ship_id,name,nation,tier,type"), ("language", "en")].into_iter().chain(params.iter().copied()).collect();
    http.wg_url(region, "encyclopedia/ships", &params)
}

fn bundled() -> HashMap<String, CatalogShip> {
    serde_json::from_str::<CatalogFile>(include_str!("../resources/ships.json")).expect("bundled ships.json").ships
}

impl Catalog {
    /// `cache_file` keeps ships fetched from the encyclopedia between runs.
    /// Any validated online catalog caches beside `cache_file` are also merged in.
    pub fn load(cache_file: Option<PathBuf>) -> Self {
        let mut ships = bundled();
        if let Some(dir) = cache_file.as_deref().and_then(Path::parent) {
            for client in ["lesta", "wg"] {
                if let Some(raw) = std::fs::read_to_string(online_cache_file(dir, client)).ok() {
                    if let Ok(extra) = serde_json::from_str::<HashMap<String, CatalogShip>>(&raw) {
                        ships.extend(extra);
                    }
                }
            }
        }
        if let Some(extra) = cache_file.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            if let Ok(extra) = serde_json::from_str::<HashMap<String, CatalogShip>>(&extra) {
                for (id, ship) in extra {
                    ships.entry(id).or_insert(ship);
                }
            }
        }
        // ShipTool's table lies beside the catalogue file (`shiptool::refresh` puts it there); without one, the built-in
        let table = crate::shiptool::load(cache_file.as_deref().and_then(|p| p.parent()).map(crate::shiptool::file).as_deref());
        let strength = crate::shiptool::strength(&table, |id| ships.get(id).map(|s| (s.tier, s.kind.clone())));
        Self { ships, cache_file, strength: std::sync::Arc::new(strength) }
    }

    /// Points of win rate the ship stands above its tier and class at low, medium, high skill and for everybody.
    pub fn strength(&self, id: &str) -> Option<[Option<f64>; 4]> {
        self.strength.get(id).copied()
    }

    pub fn get(&self, id: &str) -> Ship {
        match self.ships.get(id) {
            Some(s) => {
                let name = s.display_name();
                Ship {
                    id: id.into(),
                    name: if name.is_empty() { id.into() } else { name },
                    names: s.resolved_names(),
                    tier: s.tier,
                    kind: s.kind.clone(),
                    nation: s.nation.clone(),
                }
            }
            None => Ship { id: id.into(), name: "Unknown ship".into(), names: HashMap::new(), tier: 0, kind: "Unknown".into(), nation: "unknown".into() },
        }
    }

    pub fn tier(&self, id: &str) -> Option<u8> {
        self.ships.get(id).map(|s| s.tier)
    }

    /// The ids among `ids` that are in no table yet.
    pub fn missing<'a>(&self, ids: &'a [String]) -> Vec<&'a String> {
        let mut missing: Vec<&String> = ids.iter().filter(|id| !self.ships.contains_key(*id)).collect();
        missing.sort();
        missing.dedup();
        missing
    }

    /// One encyclopedia entry; false when it is no ship (an id WG does not know answers with null) or known already.
    fn take(&mut self, id: &str, s: &serde_json::Value) -> bool {
        let (Some(name), Some(tier), false) = (s["name"].as_str(), s["tier"].as_u64(), self.ships.contains_key(id)) else { return false };
        let ship = CatalogShip {
            name: name.into(),
            name_zh: None,
            names: HashMap::new(),
            nation: s["nation"].as_str().unwrap_or("unknown").into(),
            tier: tier as u8,
            kind: s["type"].as_str().unwrap_or("Unknown").into(),
        };
        self.ships.insert(id.into(), ship);
        true
    }

    /// Fetches unknown ids from the encyclopedia (ApeRadar `getShips`), then persists them.
    pub async fn fill_missing(&mut self, http: &Http, region: Region, ids: &[String]) -> Result<()> {
        let mut added = 0;
        for batch in self.missing(ids).chunks(100) {
            let joined = batch.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");
            let url = encyclopedia(http, region, &[("ship_id", &joined), ("limit", "100")])?;
            let data = http.wg_json(&url).await?["data"].clone();
            added += batch.iter().filter(|id| self.take(id, &data[id.as_str()])).count();
        }
        if added > 0 {
            self.save()?;
        }
        Ok(())
    }

    /// Every ship of the encyclopedia that is in no table yet, page by page; returns how many were new. The file is
    /// written even when nothing was: its age says when this last succeeded.
    pub async fn fill_all(&mut self, http: &Http, region: Region) -> Result<usize> {
        let (mut added, mut page, mut pages) = (0, 1, 1);
        while page <= pages {
            let url = encyclopedia(http, region, &[("limit", "100"), ("page_no", &page.to_string())])?;
            let answer = http.wg_json(&url).await?;
            pages = answer["meta"]["page_total"].as_u64().unwrap_or(1);
            for (id, ship) in answer["data"].as_object().into_iter().flatten() {
                added += self.take(id, ship) as usize;
            }
            page += 1;
        }
        self.save()?;
        Ok(added)
    }

    /// The ships the bundled table lacks, to the file: these and the ones already there, which another task may have
    /// added since this catalogue was read.
    fn save(&self) -> Result<()> {
        let Some(path) = &self.cache_file else { return Ok(()) };
        let base = bundled();
        let mut known: std::collections::HashSet<String> = base.keys().cloned().collect();
        if let Some(dir) = path.parent() {
            for client in ["lesta", "wg"] {
                if let Some(raw) = std::fs::read_to_string(online_cache_file(dir, client)).ok() {
                    if let Ok(extra) = serde_json::from_str::<HashMap<String, CatalogShip>>(&raw) {
                        known.extend(extra.into_keys());
                    }
                }
            }
        }
        let mut extra: HashMap<String, CatalogShip> = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        extra.extend(self.ships.iter().filter(|(id, _)| !known.contains(*id)).map(|(id, ship)| (id.clone(), ship.clone())));
        Ok(crate::cache::replace(path, serde_json::to_vec_pretty(&extra)?)?)
    }
}

const ONLINE_MANIFEST_BASE: &str = "https://ok-meta.vulpestela.dev/openkorabli/tomatoradar/ships/";
const ONLINE_ARCHIVE_BASE: &str = "https://dl.vulpestela.dev/openkorabli/tomatoradar/ships/";
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_ARCHIVE_BYTES: usize = 16 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 32;
const MAX_SHIPS: usize = 100_000;
const MAX_TIER: u8 = 11;

pub fn online_client(region: Region) -> &'static str {
    match region {
        Region::Ru => "lesta",
        _ => "wg",
    }
}

pub fn online_cache_file(dir: &Path, client: &str) -> PathBuf {
    dir.join(format!("ships-online-{client}.json"))
}

/// Downloads and validates the online ship catalog for `region`, writing it to `cache_dir`.
pub async fn refresh_online(region: Region, cache_dir: &Path) -> Result<usize> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let client = online_client(region);
    let manifest_url = format!("{ONLINE_MANIFEST_BASE}{client}.json");
    let manifest_bytes = download_limited(&http, &manifest_url, MAX_MANIFEST_BYTES).await?;
    let (archive_url, sha256) = parse_online_manifest(client, &manifest_bytes)?;
    let archive_bytes = download_limited(&http, &archive_url, MAX_ARCHIVE_BYTES).await?;
    let ships = parse_online_archive(&archive_bytes, client, &sha256)?;
    let count = ships.len();
    crate::cache::replace(&online_cache_file(cache_dir, client), serde_json::to_vec(&ships)?)?;
    Ok(count)
}

async fn download_limited(http: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut resp = http.get(url).send().await?.error_for_status()?;
    if let Some(len) = resp.content_length() {
        if len > limit as u64 {
            bail!("response from {url} exceeds size limit");
        }
    }
    let mut data = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if data.len().saturating_add(chunk.len()) > limit {
            bail!("response from {url} exceeds size limit");
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

fn validate_version(value: &str) -> Result<()> {
    let parts: Vec<&str> = value.split('.').collect();
    if value.is_empty()
        || value.len() > 32
        || value.trim() != value
        || parts.len() > 4
        || parts.iter().any(|p| p.is_empty() || p.len() > 6 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        bail!("invalid catalog version: {value}");
    }
    Ok(())
}

fn validate_date(value: &str) -> Result<()> {
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
        bail!("invalid catalog date: {value}");
    }
    Ok(())
}

fn parse_online_manifest(client: &str, bytes: &[u8]) -> Result<(String, String)> {
    let val: Value = serde_json::from_slice(strip_bom(bytes)).context("parse online manifest")?;
    let obj = val.as_object().context("manifest root must be an object")?;
    let str_field = |k: &str| -> Result<String> {
        let s = obj.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).with_context(|| format!("missing manifest field {k}"))?;
        Ok(s.to_owned())
    };
    let version = str_field("shiplist_latest_version")?;
    validate_version(&version)?;
    let date = str_field("shiplist_latest_date")?;
    validate_date(&date)?;
    let url = str_field("shiplist_latest_url")?;
    let sha = str_field("shiplist_latest_sha256")?.to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("invalid manifest sha256");
    }
    let expected = format!("{ONLINE_ARCHIVE_BASE}{client}/{version}-{}.zip", &sha[..12]);
    if url != expected {
        bail!("untrusted catalog archive url: {url}");
    }
    Ok((url, sha))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = String::with_capacity(64);
    for b in digest.as_ref() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn parse_online_archive(archive: &[u8], client: &str, expected_sha256: &str) -> Result<HashMap<String, CatalogShip>> {
    if sha256_hex(archive) != expected_sha256.to_ascii_lowercase() {
        bail!("catalog archive SHA-256 mismatch");
    }
    let mut ar = crate::zip::Archive::open(Cursor::new(archive))?;
    if ar.names().len() > MAX_ARCHIVE_ENTRIES {
        bail!("catalog archive has too many entries");
    }
    let member = format!("ships_{client}.json");
    let size = ar.size(&member).with_context(|| format!("archive missing {member}"))?;
    if size > MAX_ARCHIVE_BYTES as u64 {
        bail!("catalog json exceeds size limit");
    }
    let data = ar.read(&member)?;
    parse_online_catalog(&data)
}

fn parse_online_catalog(bytes: &[u8]) -> Result<HashMap<String, CatalogShip>> {
    let val: Value = serde_json::from_slice(strip_bom(bytes)).context("parse online catalog")?;
    let obj = val.as_object().context("catalog root must be an object")?;
    validate_version(obj.get("version").and_then(Value::as_str).context("missing catalog version")?)?;
    validate_date(obj.get("date").and_then(Value::as_str).context("missing catalog date")?)?;
    let entries = obj.get("ships").and_then(Value::as_object).context("missing ships object")?;
    if entries.is_empty() || entries.len() > MAX_SHIPS {
        bail!("invalid ships count: {}", entries.len());
    }
    let mut ships = HashMap::with_capacity(entries.len());
    for (id, entry) in entries {
        if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
            bail!("invalid ship id: {id}");
        }
        let ship_obj = entry.as_object().with_context(|| format!("ship {id} is not an object"))?;
        let translations = ship_obj.get("translations").and_then(Value::as_object).with_context(|| format!("ship {id} missing translations"))?;
        let mut names = HashMap::new();
        for (locale, field) in [
            ("zh-CN", "zh-cn"),
            ("zh-TW", "zh-tw"),
            ("en", "en-us"),
            ("ja", "ja-jp"),
            ("de", "de-de"),
            ("ru", "ru-ru"),
            ("es", "es-es"),
            ("es", "es-mx"),
        ] {
            if let Some(s) = translations.get(field).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                names.entry(locale.to_owned()).or_insert_with(|| s.to_owned());
            }
        }
        let internal = ship_obj.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let name = names.get("en").map(String::as_str).or_else(|| names.get("zh-CN").map(String::as_str)).or(internal).unwrap_or(id).to_owned();
        let name_zh = names.get("zh-CN").cloned();
        let tier = ship_obj.get("tier").and_then(Value::as_u64).and_then(|t| u8::try_from(t).ok()).filter(|t| *t <= MAX_TIER).unwrap_or(0);
        let kind = ship_obj.get("type").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Unknown").to_owned();
        let nation = ship_obj.get("nation").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("unknown").to_owned();
        ships.insert(id.clone(), CatalogShip { name, name_zh, names, nation, tier, kind });
    }
    Ok(ships)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bundled_catalog() {
        let c = super::Catalog::load(None);
        assert_eq!(c.get("3248404240").name, "Statenland");
        assert_eq!(c.get("1").tier, 0);
        assert_eq!(c.get("3340711632").tier, 10); // Tōgasa Golden, added from the encyclopedia on 2026-12-12
    }

    /// The whole encyclopedia in two pages: new ships are added, a ship the tables have keeps its entry, the file holds
    /// only what the bundled table lacks, and a second catalogue read before this one wrote does not lose its ships.
    #[test]
    fn the_whole_encyclopedia_is_merged_in() {
        let file = std::env::temp_dir().join(format!("potato-radar-ships-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut http = Http::new(Default::default()).unwrap();
        http.answer = Some(std::sync::Arc::new(|url: &str| {
            let ship = |name: &str, tier: u8| serde_json::json!({"name": name, "nation": "usa", "tier": tier, "type": "Cruiser"});
            let data = if url.contains("ship_id=7") {
                serde_json::json!({"7": ship("Seven", 7)})
            } else if url.contains("page_no=1") {
                serde_json::json!({"1": ship("One", 9), "3248404240": ship("Renamed", 1), "2": null})
            } else {
                serde_json::json!({"3": ship("Three", 10)})
            };
            (Duration::ZERO, Some(serde_json::json!({"status": "ok", "meta": {"page_total": 2}, "data": data})))
        }));
        let run = async {
            let (mut all, mut other) = (Catalog::load(Some(file.clone())), Catalog::load(Some(file.clone())));
            assert_eq!(all.fill_all(&http, Region::Asia).await.unwrap(), 2);
            assert_eq!((all.get("1").tier, all.get("3").name.as_str(), all.get("3248404240").name.as_str(), all.get("2").tier), (9, "Three", "Statenland", 0));
            other.fill_missing(&http, Region::Asia, &["7".to_string()]).await.unwrap();
        };
        tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build().unwrap().block_on(run);
        let saved: HashMap<String, CatalogShip> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let mut ids: Vec<&str> = saved.keys().map(String::as_str).collect();
        ids.sort();
        assert_eq!(ids, ["1", "3", "7"]);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn online_manifest_and_archive_round_trip() {
        let catalog_json = serde_json::json!({
            "version": "15.11",
            "date": "20261217",
            "ships": {
                "9990001": {
                    "name": "PRSB001",
                    "tier": 10,
                    "type": "Battleship",
                    "nation": "ussr",
                    "translations": {
                        "zh-cn": "测试战列",
                        "en-us": "Test BB"
                    }
                },
                "9990002": {
                    "name": "PCSB002",
                    "tier": 8,
                    "type": "Cruiser",
                    "translations": {
                        "zh-cn": "仅简中巡洋"
                    }
                }
            }
        });
        let mut w = crate::zip::Writer::new(Vec::new(), [2026, 12, 17, 0, 0, 0]);
        w.add("ships_lesta.json", serde_json::to_vec(&catalog_json).unwrap().as_slice()).unwrap();
        let archive = w.finish().unwrap();
        let sha = sha256_hex(&archive);
        let manifest = serde_json::json!({
            "shiplist_latest_version": "15.11",
            "shiplist_latest_date": "20261217",
            "shiplist_latest_url": format!("https://dl.vulpestela.dev/openkorabli/tomatoradar/ships/lesta/15.11-{}.zip", &sha[..12]),
            "shiplist_latest_sha256": sha,
        });
        let (url, parsed_sha) = parse_online_manifest("lesta", serde_json::to_vec(&manifest).unwrap().as_slice()).unwrap();
        assert!(url.ends_with(".zip"));
        let parsed = parse_online_archive(&archive, "lesta", &parsed_sha).unwrap();
        assert_eq!(parsed["9990001"].name, "Test BB");
        assert_eq!(parsed["9990001"].name_zh.as_deref(), Some("测试战列"));
        assert_eq!(parsed["9990002"].name, "仅简中巡洋");
        assert!(parse_online_archive(&archive, "lesta", &"0".repeat(64)).is_err());

        let dir = std::env::temp_dir().join(format!("potato-radar-online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(online_cache_file(&dir, "lesta"), serde_json::to_vec(&parsed).unwrap()).unwrap();
        let cat = Catalog::load(Some(dir.join("ships-extra.json")));
        let s1 = cat.get("9990001");
        let s2 = cat.get("9990002");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((s1.name.as_str(), s1.names.get("zh-CN").map(String::as_str)), ("Test BB", Some("测试战列")));
        assert_eq!((s2.name.as_str(), s2.names.get("zh-CN").map(String::as_str)), ("仅简中巡洋", Some("仅简中巡洋")));
    }
}
