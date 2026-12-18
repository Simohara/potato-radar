mod decrypt;
mod l10n;
mod mo;
mod pickle;
mod unpack;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

use crate::decrypt::{decompress_game_params, extract_root_layer};
use crate::pickle::{parse_pickle, PickleArena, PickleValue, ValueId};
use crate::unpack::{fetch_remote_bundle, ClientKind, LocaleMaps};

const KNOWN_SPECIES: &[&str] = &[
    "Cruiser",
    "AirCarrier",
    "Battleship",
    "Destroyer",
    "Submarine",
];
const SKIPPED_GROUPS: &[&str] = &["unavailable", "disabled", "preserved"];
const MAX_TIER: u8 = 11;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ShipsJson {
    version: String,
    date: String,
    ships: BTreeMap<String, ShipEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ShipEntry {
    #[serde(rename = "name_en-us", default)]
    name_en_us: String,
    #[serde(rename = "name_zh-cn", default)]
    name_zh_cn: String,
    #[serde(default)]
    nation: String,
    tier: u8,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Debug, Clone)]
struct ExtractedShip {
    nation: String,
    tier: u8,
    kind: String,
    en_us: Option<String>,
    zh_cn: Option<String>,
    zh_tw: Option<String>,
    ja_jp: Option<String>,
}

#[derive(Default, Debug, PartialEq, Eq)]
struct MergeStats {
    ships_added: usize,
    ships_filled: usize,
    zh_updated: usize,
    tw_updated: usize,
    ja_updated: usize,
}

fn non_empty<'a>(map: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    map.get(key).map(String::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn is_missing(value: &str, id: &str) -> bool {
    let trimmed = value.trim();
    trimmed.is_empty() || trimmed == id
}

fn extract_ships(
    arena: &PickleArena,
    root_layer: ValueId,
    locales: &LocaleMaps,
) -> Result<BTreeMap<String, ExtractedShip>> {
    let root_dict = arena
        .as_dict(root_layer)
        .context("GameParams root layer is not a dictionary")?;
    let mut ships = BTreeMap::new();

    for &item_id in root_dict.values() {
        let Some(item) = arena.as_dict(item_id) else {
            continue;
        };
        let Some(typeinfo) = item.get("typeinfo").and_then(|&id| arena.as_dict(id)) else {
            continue;
        };
        if typeinfo.get("type").and_then(|&id| arena.as_str(id)) != Some("Ship") {
            continue;
        }
        let ship_id = match item.get("id").map(|&id| arena.get(id)) {
            Some(PickleValue::Int(n)) if *n >= 0 => n.to_string(),
            Some(PickleValue::String(s)) => s.trim().to_string(),
            _ => continue,
        };
        if ship_id.is_empty() || ship_id.len() > 20 || !ship_id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let group = item
            .get("group")
            .and_then(|&id| arena.as_str(id))
            .map(str::trim)
            .unwrap_or("");
        if SKIPPED_GROUPS.contains(&group) {
            continue;
        }
        let species = typeinfo
            .get("species")
            .and_then(|&id| arena.as_str(id))
            .map(str::trim)
            .unwrap_or("");
        if !KNOWN_SPECIES.contains(&species) {
            continue;
        }
        let tier = item
            .get("level")
            .and_then(|&id| arena.as_i64(id))
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&t| (1..=MAX_TIER).contains(&t));
        let Some(tier) = tier else {
            continue;
        };
        let Some(index_id) = item.get("index").and_then(|&id| arena.as_str(id)).map(str::trim) else {
            continue;
        };
        if index_id.is_empty() {
            continue;
        }
        let nation = typeinfo
            .get("nation")
            .and_then(|&id| arena.as_str(id))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("unknown")
            .to_string();

        let ids_key = format!("IDS_{index_id}");
        let en_us = non_empty(&locales.en_us, &ids_key)
            .or_else(|| non_empty(&locales.ru_ru, &ids_key))
            .map(str::to_string);
        let zh_cn = non_empty(&locales.zh_cn, &ids_key).map(str::to_string);
        let zh_tw = non_empty(&locales.zh_tw, &ids_key)
            .or(en_us.as_deref())
            .map(str::to_string);
        let ja_jp = non_empty(&locales.ja_jp, &ids_key)
            .or(en_us.as_deref())
            .map(str::to_string);

        ships.insert(
            ship_id,
            ExtractedShip {
                nation,
                tier,
                kind: species.to_string(),
                en_us,
                zh_cn,
                zh_tw,
                ja_jp,
            },
        );
    }

    Ok(ships)
}

fn merge_source(
    catalog: &mut ShipsJson,
    zh_map: &mut BTreeMap<String, String>,
    tw_map: &mut BTreeMap<String, String>,
    ja_map: &mut BTreeMap<String, String>,
    extracted: &BTreeMap<String, ExtractedShip>,
    overwrite: bool,
    stats: &mut MergeStats,
) {
    for (id, ship) in extracted {
        match catalog.ships.get_mut(id) {
            Some(existing) => {
                if existing.tier != ship.tier || existing.kind != ship.kind {
                    eprintln!(
                        "  [WARN] ship {id} metadata differs (existing: T{} {}, incoming: T{} {}), keeping existing tier/type",
                        existing.tier, existing.kind, ship.tier, ship.kind
                    );
                }
                let mut changed = false;
                if let Some(en) = &ship.en_us {
                    if overwrite || is_missing(&existing.name_en_us, id) {
                        if existing.name_en_us != *en {
                            existing.name_en_us = en.clone();
                            changed = true;
                        }
                    }
                }
                if let Some(zh) = &ship.zh_cn {
                    if overwrite || is_missing(&existing.name_zh_cn, id) {
                        if existing.name_zh_cn != *zh {
                            existing.name_zh_cn = zh.clone();
                            changed = true;
                        }
                    }
                }
                if is_missing(&existing.nation, id) || existing.nation == "unknown" {
                    if ship.nation != "unknown" && existing.nation != ship.nation {
                        existing.nation = ship.nation.clone();
                        changed = true;
                    }
                }
                if changed {
                    stats.ships_filled += 1;
                }
            }
            None => {
                let en = ship
                    .en_us
                    .clone()
                    .or_else(|| ship.zh_cn.clone())
                    .unwrap_or_else(|| id.clone());
                let zh = ship.zh_cn.clone().unwrap_or_else(|| en.clone());
                catalog.ships.insert(
                    id.clone(),
                    ShipEntry {
                        name_en_us: en,
                        name_zh_cn: zh,
                        nation: ship.nation.clone(),
                        tier: ship.tier,
                        kind: ship.kind.clone(),
                    },
                );
                stats.ships_added += 1;
            }
        }

        let update_locale = |map: &mut BTreeMap<String, String>, val: &Option<String>, counter: &mut usize| {
            if let Some(text) = val {
                let should_write = match map.get(id) {
                    None => true,
                    Some(cur) => overwrite || is_missing(cur, id),
                };
                if should_write && map.get(id) != Some(text) {
                    map.insert(id.clone(), text.clone());
                    *counter += 1;
                }
            }
        };
        update_locale(zh_map, &ship.zh_cn, &mut stats.zh_updated);
        update_locale(tw_map, &ship.zh_tw, &mut stats.tw_updated);
        update_locale(ja_map, &ship.ja_jp, &mut stats.ja_updated);
    }
}

fn to_pretty_json<T: Serialize>(value: &T, indent: &[u8]) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent);
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    value.serialize(&mut ser)?;
    buf.push(b'\n');
    Ok(buf)
}

fn unpack_bundle(client: ClientKind, raw: &[u8], locales: &LocaleMaps) -> Result<BTreeMap<String, ExtractedShip>> {
    let decompressed = decompress_game_params(raw)?;
    let (arena, root) = parse_pickle(&decompressed)?;
    let root_layer = extract_root_layer(&arena, root)?;
    let ships = extract_ships(&arena, root_layer, locales)?;
    println!("  [{}] Extracted {} valid ships", client.key(), ships.len());
    Ok(ships)
}

struct Args {
    root: PathBuf,
    dry_run: bool,
    overwrite: bool,
    wg: bool,
    lesta: bool,
    date: Option<String>,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let mut root = PathBuf::from(".");
    let (mut dry_run, mut overwrite, mut wg, mut lesta) = (false, false, true, true);
    let mut date = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--overwrite" => overwrite = true,
            "--wg-only" => {
                wg = true;
                lesta = false;
            }
            "--lesta-only" => {
                wg = false;
                lesta = true;
            }
            "--root" => {
                let p = args.next().context("--root requires a path")?;
                root = PathBuf::from(p);
            }
            "--date" => {
                date = Some(args.next().context("--date requires YYYYMMDD")?);
            }
            other => bail!("unknown argument: {other}"),
        }
    }
    Ok(Args {
        root,
        dry_run,
        overwrite,
        wg,
        lesta,
        date,
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse_args()?;
    let wg_path = args.root.join("crates/radar-core/resources/ships-wg.json");
    let lesta_path = args.root.join("crates/radar-core/resources/ships-lesta.json");
    let zh_path = args.root.join("ui/fixtures/ship-names-zh.json");
    let tw_path = args.root.join("ui/fixtures/ship-names-tw.json");
    let ja_path = args.root.join("ui/fixtures/ship-names-ja.json");
    let lesta_zh_path = args.root.join("ui/fixtures/ship-names-lesta-zh.json");
    let lesta_tw_path = args.root.join("ui/fixtures/ship-names-lesta-tw.json");
    let lesta_ja_path = args.root.join("ui/fixtures/ship-names-lesta-ja.json");

    let mut wg_catalog: ShipsJson = serde_json::from_slice(&fs::read(&wg_path)?)?;
    let mut lesta_catalog: ShipsJson = serde_json::from_slice(&fs::read(&lesta_path)?)?;
    let mut zh_map: BTreeMap<String, String> = serde_json::from_slice(&fs::read(&zh_path)?)?;
    let mut tw_map: BTreeMap<String, String> = serde_json::from_slice(&fs::read(&tw_path)?)?;
    let mut ja_map: BTreeMap<String, String> = serde_json::from_slice(&fs::read(&ja_path)?)?;
    let read_opt_map = |p: &PathBuf| -> BTreeMap<String, String> {
        fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    };
    let mut lesta_zh_map = read_opt_map(&lesta_zh_path);
    let mut lesta_tw_map = read_opt_map(&lesta_tw_path);
    let mut lesta_ja_map = read_opt_map(&lesta_ja_path);

    let mut stats = MergeStats::default();
    if args.wg {
        let bundle = fetch_remote_bundle(ClientKind::Wg).await?;
        wg_catalog.version = format!("{}.0", bundle.version);
        let ships = unpack_bundle(ClientKind::Wg, &bundle.game_params_raw, &bundle.locales)?;
        merge_source(
            &mut wg_catalog,
            &mut zh_map,
            &mut tw_map,
            &mut ja_map,
            &ships,
            args.overwrite,
            &mut stats,
        );
    }
    if args.lesta {
        let bundle = fetch_remote_bundle(ClientKind::Lesta).await?;
        lesta_catalog.version = format!("{}.0", bundle.version);
        let ships = unpack_bundle(ClientKind::Lesta, &bundle.game_params_raw, &bundle.locales)?;
        // Only store Lesta-specific or Lesta-modified ships in ships-lesta.json / ship-names-lesta-*.json.
        let lesta_only: BTreeMap<String, ExtractedShip> = ships
            .iter()
            .filter(|(id, s)| {
                let en = s.en_us.as_deref().unwrap_or("");
                let zh = s.zh_cn.as_deref().unwrap_or("");
                let tw = s.zh_tw.as_deref().unwrap_or("");
                let ja = s.ja_jp.as_deref().unwrap_or("");
                let cat_differs = match wg_catalog.ships.get(*id) {
                    None => true,
                    Some(w) => w.tier != s.tier || w.kind != s.kind || (!en.is_empty() && w.name_en_us != en) || (!zh.is_empty() && w.name_zh_cn != zh),
                };
                let name_differs = (!zh.is_empty() && zh_map.get(*id).map(String::as_str) != Some(zh))
                    || (!tw.is_empty() && tw_map.get(*id).map(String::as_str) != Some(tw))
                    || (!ja.is_empty() && ja_map.get(*id).map(String::as_str) != Some(ja));
                cat_differs || name_differs
            })
            .map(|(id, s)| (id.clone(), s.clone()))
            .collect();
        merge_source(
            &mut lesta_catalog,
            &mut lesta_zh_map,
            &mut lesta_tw_map,
            &mut lesta_ja_map,
            &lesta_only,
            args.overwrite,
            &mut stats,
        );
    }
    if let Some(date) = args.date {
        wg_catalog.date = date.clone();
        lesta_catalog.date = date;
    }

    println!(
        "Summary: ships +{}/~{}, zh ~{}, tw ~{}, ja ~{}{}",
        stats.ships_added,
        stats.ships_filled,
        stats.zh_updated,
        stats.tw_updated,
        stats.ja_updated,
        if args.dry_run { " (dry-run)" } else { "" }
    );

    if !args.dry_run {
        fs::write(&wg_path, to_pretty_json(&wg_catalog, b"\t")?)?;
        fs::write(&lesta_path, to_pretty_json(&lesta_catalog, b"\t")?)?;
        fs::write(&zh_path, to_pretty_json(&zh_map, b" ")?)?;
        fs::write(&tw_path, to_pretty_json(&tw_map, b" ")?)?;
        fs::write(&ja_path, to_pretty_json(&ja_map, b" ")?)?;
        fs::write(&lesta_zh_path, to_pretty_json(&lesta_zh_map, b" ")?)?;
        fs::write(&lesta_tw_path, to_pretty_json(&lesta_tw_map, b" ")?)?;
        fs::write(&lesta_ja_path, to_pretty_json(&lesta_ja_map, b" ")?)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_adds_new_and_fills_missing_translations() {
        let mut catalog = ShipsJson {
            version: "15.9.0".into(),
            date: "20261217".into(),
            ships: BTreeMap::from([(
                "100".into(),
                ShipEntry {
                    name_en_us: "Old Ship".into(),
                    name_zh_cn: "".into(),
                    nation: "usa".into(),
                    tier: 8,
                    kind: "Cruiser".into(),
                },
            )]),
        };
        let mut zh = BTreeMap::from([("100".into(), "".into())]);
        let mut tw = BTreeMap::new();
        let mut ja = BTreeMap::new();

        let extracted = BTreeMap::from([
            (
                "100".into(),
                ExtractedShip {
                    nation: "usa".into(),
                    tier: 8,
                    kind: "Cruiser".into(),
                    en_us: Some("Old Ship Renamed".into()),
                    zh_cn: Some("老船".into()),
                    zh_tw: Some("Old Ship".into()),
                    ja_jp: Some("オールド".into()),
                },
            ),
            (
                "200".into(),
                ExtractedShip {
                    nation: "ussr".into(),
                    tier: 10,
                    kind: "Battleship".into(),
                    en_us: Some("New BB".into()),
                    zh_cn: Some("新战列".into()),
                    zh_tw: Some("New BB".into()),
                    ja_jp: None,
                },
            ),
        ]);

        let mut stats = MergeStats::default();
        merge_source(&mut catalog, &mut zh, &mut tw, &mut ja, &extracted, false, &mut stats);

        assert_eq!(stats, MergeStats { ships_added: 1, ships_filled: 1, zh_updated: 2, tw_updated: 2, ja_updated: 1 });
        // existing non-empty name_en-us preserved when overwrite=false, missing name_zh-cn filled
        assert_eq!(catalog.ships["100"].name_en_us, "Old Ship");
        assert_eq!(catalog.ships["100"].name_zh_cn, "老船");
        assert_eq!(catalog.ships["200"].name_zh_cn, "新战列");
        assert_eq!(zh["100"], "老船");
        assert_eq!(zh["200"], "新战列");
        assert_eq!(tw["200"], "New BB");
        assert_eq!(ja["100"], "オールド");
    }
}
