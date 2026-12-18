use anyhow::{bail, Context, Result};
use reqwest::Client;
use std::collections::HashMap;

use crate::mo::parse_mo_ship_strings;

#[derive(Debug, Clone, Copy)]
pub struct RemoteLocaleSpec {
    pub locale: &'static str,
    pub main_repo: &'static str,
    pub fallback_mirrors: &'static [&'static str],
}

pub const LESTA_REMOTE_SPECS: &[RemoteLocaleSpec] = &[
    RemoteLocaleSpec {
        locale: "zh_sg",
        main_repo: "LocalizedKorabli/Korabli-LESTA-L10N",
        fallback_mirrors: &[
            "https://gitlab.com/localizedkorabli/korabli-lesta-l10n/-/raw/main/Localizations/latest/global.mo",
            "https://gitee.com/localized-korabli/Korabli-LESTA-L10N/raw/main/Localizations/latest/global.mo",
        ],
    },
    RemoteLocaleSpec {
        locale: "zh_tw",
        main_repo: "LocalizedKorabli/Korabli-L10n-CHT",
        fallback_mirrors: &[],
    },
    RemoteLocaleSpec {
        locale: "ja",
        main_repo: "LocalizedKorabli/Korabli-I18n-JA",
        fallback_mirrors: &[],
    },
    RemoteLocaleSpec {
        locale: "en",
        main_repo: "LocalizedKorabli/Korabli-LESTA-I18N",
        fallback_mirrors: &[],
    },
];

async fn download_repo_mo(
    client: &Client,
    repo: &str,
    fallback_mirrors: &[&str],
) -> Result<Vec<u8>> {
    let mut urls = vec![
        format!("https://raw.githubusercontent.com/{repo}/main/Localizations/latest/global.mo"),
        format!("https://github.com/{repo}/raw/main/Localizations/latest/global.mo"),
    ];
    for &mirror in fallback_mirrors {
        urls.push(mirror.to_string());
    }

    let mut last_err = None;
    for url in &urls {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(bytes) => return Ok(bytes.to_vec()),
                Err(e) => last_err = Some(anyhow::anyhow!("{url}: {e}")),
            },
            Ok(resp) => {
                last_err = Some(anyhow::anyhow!("{url}: HTTP {}", resp.status()));
            }
            Err(e) => {
                last_err = Some(anyhow::anyhow!("{url}: {e}"));
            }
        }
    }

    bail!(
        "Failed to download global.mo from {repo}: {}",
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown error".to_string())
    )
}

/// Fetches a Lesta remote locale directly from `LocalizedKorabli`'s main repository.
pub async fn fetch_lesta_remote_locale(
    client: &Client,
    spec: &RemoteLocaleSpec,
) -> Result<HashMap<String, String>> {
    let mo_bytes = download_repo_mo(client, spec.main_repo, spec.fallback_mirrors).await?;
    parse_mo_ship_strings(&mo_bytes)
        .with_context(|| format!("parsing global.mo from {}", spec.main_repo))
}
