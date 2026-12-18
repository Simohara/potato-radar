use anyhow::{bail, Context, Result};
use dspkg_pick::{GamePicker, GameTarget, PickerOptions};
use std::collections::HashMap;

use crate::l10n::{fetch_lesta_remote_locale, LESTA_REMOTE_SPECS};
use crate::mo::parse_mo_ship_strings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    Wg,
    Lesta,
}

impl ClientKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Wg => "wg",
            Self::Lesta => "lesta",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Wg => "World of Warships (WG)",
            Self::Lesta => "Мир кораблей (Lesta)",
        }
    }
}

#[derive(Default)]
pub struct LocaleMaps {
    pub en_us: HashMap<String, String>,
    pub ru_ru: HashMap<String, String>,
    pub zh_cn: HashMap<String, String>,
    pub zh_tw: HashMap<String, String>,
    pub ja_jp: HashMap<String, String>,
}

pub struct RemoteGameBundle {
    pub version: String,
    pub game_params_raw: Vec<u8>,
    pub locales: LocaleMaps,
}

/// Normalizes a GameCenter version string (e.g. `"26.12.0.8873943"`) to `major.minor`.
pub fn normalize_gc_version(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() < 2 {
        bail!("Unexpected GameCenter version format: '{trimmed}'");
    }
    for part in &parts[..2] {
        if part.is_empty() || part.len() > 6 || !part.bytes().all(|b| b.is_ascii_digit()) {
            bail!("Invalid numeric version segment '{part}' in '{trimmed}'");
        }
    }
    Ok(format!("{}.{}", parts[0], parts[1]))
}

async fn extract_game_params(picker: &mut GamePicker) -> Result<Vec<u8>> {
    let candidates = [
        "content/GameParams_py2.data",
        "content/GameParams.data",
        "content/GameParams_py3.data",
    ];
    for path in candidates {
        match picker.extract_file(path).await {
            Ok(file) => {
                println!("  Extracted {} ({} bytes)", file.path, file.data.len());
                return Ok(file.data);
            }
            Err(dspkg_pick::Error::ResourceNotFound(_)) => continue,
            Err(e) => return Err(e).with_context(|| format!("extracting {path}")),
        }
    }
    bail!("No GameParams*.data found in remote GameCenter archive")
}

/// Fetches GameParams and localization dictionaries from official GameCenter CDN via `dspkg-pick`.
pub async fn fetch_remote_bundle(client: ClientKind) -> Result<RemoteGameBundle> {
    let target = match client {
        ClientKind::Wg => GameTarget::Wows { mirror: None },
        ClientKind::Lesta => GameTarget::MirKorabley,
    };

    println!("[{}] Connecting to GameCenter...", client.display_name());
    let mut picker = GamePicker::connect(target, PickerOptions::default())
        .await
        .with_context(|| format!("connecting to GameCenter for {}", client.key()))?;

    let raw_version = picker
        .latest_version()
        .context("GameCenter manifest missing latest_version")?
        .to_string();
    let version = normalize_gc_version(&raw_version)?;
    println!("  Remote version: {raw_version} -> {version}");

    let game_params_raw = extract_game_params(&mut picker).await?;

    let locales = match client {
        ClientKind::Wg => {
            let paths = [
                "texts/en/LC_MESSAGES/global.mo",
                "texts/ru/LC_MESSAGES/global.mo",
                "texts/zh_sg/LC_MESSAGES/global.mo",
                "texts/zh_tw/LC_MESSAGES/global.mo",
                "texts/ja/LC_MESSAGES/global.mo",
            ];
            let path_strings: Vec<String> = paths.iter().map(|s| (*s).to_string()).collect();
            let extracted = picker
                .extract_files(&path_strings)
                .await
                .context("extracting WG localization .mo files")?;

            let mut by_path: HashMap<String, HashMap<String, String>> = HashMap::new();
            for file in extracted.files {
                let map = parse_mo_ship_strings(&file.data)
                    .with_context(|| format!("parsing {}", file.path))?;
                by_path.insert(file.path.to_ascii_lowercase(), map);
            }

            LocaleMaps {
                en_us: by_path.remove("texts/en/lc_messages/global.mo").unwrap_or_default(),
                ru_ru: by_path.remove("texts/ru/lc_messages/global.mo").unwrap_or_default(),
                zh_cn: by_path.remove("texts/zh_sg/lc_messages/global.mo").unwrap_or_default(),
                zh_tw: by_path.remove("texts/zh_tw/lc_messages/global.mo").unwrap_or_default(),
                ja_jp: by_path.remove("texts/ja/lc_messages/global.mo").unwrap_or_default(),
            }
        }
        ClientKind::Lesta => {
            let ru_file = picker
                .extract_file("texts/ru/LC_MESSAGES/global.mo")
                .await
                .context("extracting Lesta Russian global.mo")?;
            let ru_ru = parse_mo_ship_strings(&ru_file.data)
                .context("parsing Lesta Russian global.mo")?;

            let http = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .user_agent("ship-updater/0.1")
                .build()?;

            let mut remote_maps: HashMap<&'static str, HashMap<String, String>> = HashMap::new();
            for spec in LESTA_REMOTE_SPECS {
                match fetch_lesta_remote_locale(&http, spec).await {
                    Ok(map) => {
                        remote_maps.insert(spec.locale, map);
                    }
                    Err(err) => {
                        eprintln!("  [WARN] Failed to fetch Lesta {} locale: {err:#}", spec.locale);
                    }
                }
            }

            LocaleMaps {
                en_us: remote_maps.remove("en").unwrap_or_default(),
                ru_ru,
                zh_cn: remote_maps.remove("zh_sg").unwrap_or_default(),
                zh_tw: remote_maps.remove("zh_tw").unwrap_or_default(),
                ja_jp: remote_maps.remove("ja").unwrap_or_default(),
            }
        }
    };

    Ok(RemoteGameBundle {
        version,
        game_params_raw,
        locales,
    })
}
