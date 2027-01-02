//! Ship names from the player's own game files (`res/texts/<locale>/LC_MESSAGES/global.mo`), with the
//! LocalizationLoader overlays from `res_mods/texts/<locale>` where the loader is installed.
//!
//! The game's mo files carry a squashed metadata entry (no newlines between `Content-Type:` and the rest);
//! this reader never interprets that entry as text, only the key/value tables, so no repair is needed.
//! Parsed results are cached in the program's data directory, keyed by a manifest of SHA-256 file hashes.
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Written through `kit::platform::write_atomic`, which adds `.json`.
pub const CACHE_STEM: &str = "ship-names-local";
pub const CACHE_FILE: &str = "ship-names-local.json";
const CACHE_VERSION: u32 = 1;

/// What 设置's row needs to draw itself.
#[derive(Clone, Copy, Default)]
pub struct Ui<'a> {
    pub available: bool,
    pub notice: &'a str,
}

/// Why the local names cannot be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Problem {
    #[default]
    None,
    NoGame,
    Lesta,
    Region,
    Locale,
    Files,
    Parse,
}
impl Problem {
    /// In the program's own words (translated by `lang::t` where it is drawn).
    pub fn message(self) -> &'static str {
        match self {
            Problem::None => "",
            Problem::NoGame => "未找到游戏目录，无法使用游戏内船名",
            Problem::Lesta => "莱服暂不支持游戏内船名翻译",
            Problem::Region => "无法识别游戏区服，无法使用游戏内船名",
            Problem::Locale => "无法识别游戏界面语言，无法使用游戏内船名",
            Problem::Files => "读取游戏翻译文件失败",
            Problem::Parse => "解析游戏翻译文件失败",
        }
    }
}

pub struct Outcome {
    pub available: bool,
    pub problem: Problem,
    pub names: HashMap<String, String>,
}

impl Outcome {
    fn unavailable(problem: Problem) -> Self {
        Self { available: false, problem, names: HashMap::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Stamp {
    path: String,
    sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Cache {
    version: u32,
    region: String,
    build: String,
    locale: String,
    loader: bool,
    files: Vec<Stamp>,
    names: HashMap<String, String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = String::with_capacity(64);
    for b in digest.as_ref() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The inner text of the first `<tag>...</tag>`.
fn tag<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].trim())
}

/// `preferences.xml`'s `<scriptsPreferences><ui><locale>`: the language the game draws its own UI in.
pub fn locale_from_prefs(text: &str) -> Option<String> {
    let v = tag(text, "locale")?;
    (!v.is_empty()).then(|| v.to_string())
}

fn build_from_prefs(game: &Path, prefs: &str) -> Option<String> {
    let bin = game.join("bin");
    if let Some(v) = tag(prefs, "last_server_version").and_then(|s| s.rsplit(',').next()).map(str::trim).filter(|s| !s.is_empty()) {
        if bin.join(v).join("res").join("texts").is_dir() {
            return Some(v.to_string());
        }
    }
    // Missing or stale last_server_version: the newest versioned folder that has a texts table.
    let mut dirs: Vec<(u64, String)> = std::fs::read_dir(&bin)
        .ok()?
        .flatten()
        .filter(|e| e.path().join("res").join("texts").is_dir())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some((name.parse::<u64>().unwrap_or(0), name))
        })
        .collect();
    dirs.sort();
    dirs.pop().map(|(_, name)| name)
}

fn collect_mo(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        if ft.is_dir() {
            collect_mo(&path, out);
        } else if ft.is_file() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.to_ascii_lowercase().ends_with(".mo") && !name.eq_ignore_ascii_case("global.mo") {
                out.push(path);
            }
        }
    }
}

fn rel(game: &Path, path: &Path) -> String {
    path.strip_prefix(game).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// A parsed mo: the metadata entry's text (for the loader priority) and its ship-name entries.
struct Mo {
    meta: String,
    ships: HashMap<String, String>,
}

fn u32_at(bytes: &[u8], at: usize, big: bool) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    let a = [b[0], b[1], b[2], b[3]];
    Some(if big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
}

/// `IDS_P?S?###` and `_FULL`, nothing else (so ordinary UI strings are not kept).
fn is_ship_key(k: &str) -> bool {
    let b = k.as_bytes();
    if b.len() != 11 && b.len() != 16 {
        return false;
    }
    if b.len() == 16 && &b[11..] != b"_FULL" {
        return false;
    }
    &b[..4] == b"IDS_" && b[4] == b'P' && b[5].is_ascii_uppercase() && b[6] == b'S' && b[7].is_ascii_uppercase() && b[8..11].iter().all(u8::is_ascii_digit)
}

impl Mo {
    fn parse(bytes: &[u8]) -> Result<Self, Problem> {
        let big = match bytes.get(..4) {
            Some([0xde, 0x12, 0x04, 0x95]) => false,
            Some([0x95, 0x04, 0x12, 0xde]) => true,
            _ => return Err(Problem::Parse),
        };
        let u = |at: usize| u32_at(bytes, at, big).ok_or(Problem::Parse);
        let magic = u(0)?;
        if magic != 0x950412de {
            return Err(Problem::Parse);
        }
        let n = u(8)? as usize;
        let (o, t) = (u(12)? as usize, u(16)? as usize);
        if n > (1 << 24) || o.checked_add(n.checked_mul(8).ok_or(Problem::Parse)?).is_none_or(|e| e > bytes.len()) || t.checked_add(n.checked_mul(8).ok_or(Problem::Parse)?).is_none_or(|e| e > bytes.len()) {
            return Err(Problem::Parse);
        }
        let mut me = Self { meta: String::new(), ships: HashMap::new() };
        for i in 0..n {
            let (ol, oo) = (u(o + i * 8)? as usize, u(o + i * 8 + 4)? as usize);
            let (tl, to) = (u(t + i * 8)? as usize, u(t + i * 8 + 4)? as usize);
            if oo.checked_add(ol).is_none_or(|e| e > bytes.len()) || to.checked_add(tl).is_none_or(|e| e > bytes.len()) {
                return Err(Problem::Parse);
            }
            if ol == 0 {
                // Entry 0 is metadata, not a translatable string. Decode it leniently; its newlines may be gone.
                if i == 0 {
                    me.meta = String::from_utf8_lossy(&bytes[to..to + tl]).into_owned();
                }
                continue;
            }
            // Only ship keys are kept; ordinary text entries may be in any encoding the game supports.
            let Ok(k) = std::str::from_utf8(&bytes[oo..oo + ol]) else { continue };
            if !is_ship_key(k) {
                continue;
            }
            let Ok(v) = std::str::from_utf8(&bytes[to..to + tl]) else { return Err(Problem::Parse) };
            me.ships.insert(k.to_string(), v.to_string());
        }
        Ok(me)
    }

    fn priority(&self) -> i32 {
        let Some(i) = self.meta.find("X-LocalizationLoader-Priority:") else { return 50 };
        let rest = self.meta[i + "X-LocalizationLoader-Priority:".len()..].trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
        digits.parse().unwrap_or(50)
    }
}

fn class_letter(kind: &str) -> Option<char> {
    match kind {
        "AirCarrier" => Some('A'),
        "Battleship" => Some('B'),
        "Cruiser" => Some('C'),
        "Destroyer" => Some('D'),
        "Submarine" => Some('S'),
        "Auxiliary" => Some('X'),
        _ => None,
    }
}

fn nation_letter(nation: &str) -> Option<char> {
    match nation.to_ascii_lowercase().as_str() {
        "usa" => Some('A'),
        "uk" | "united_kingdom" => Some('B'),
        "france" => Some('F'),
        "germany" => Some('G'),
        "netherlands" => Some('H'),
        "italy" => Some('I'),
        "japan" => Some('J'),
        "ussr" => Some('R'),
        "spain" => Some('S'),
        "commonwealth" => Some('U'),
        "pan_america" => Some('V'),
        "europe" => Some('W'),
        "events" => Some('X'),
        "pan_asia" => Some('Z'),
        _ => None,
    }
}

/// `IDS_P<nation>S<class><three digits>`: the key the game's gettext files hold a ship's name under.
pub(crate) fn key_for(id: &str, nation: &str, kind: &str) -> Option<String> {
    let n: u64 = id.parse().ok()?;
    let hi = n >> 20;
    if !(1..=4095).contains(&hi) {
        return None;
    }
    let num = 4095 - hi;
    if num > 999 {
        return None;
    }
    let (a, b) = (nation_letter(nation)?, class_letter(kind)?);
    Some(format!("IDS_P{a}S{b}{num:03}"))
}

fn file_name_lower(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Reads the game's own/locally overlaid ship names. `force` ignores a matching cache and parses again.
pub fn refresh(game: Option<&Path>, data_dir: &Path, force: bool) -> Outcome {
    let Some(game) = game else { return Outcome::unavailable(Problem::NoGame) };
    let region = match radar_core::game::detect_region(game) {
        Ok(r) => r,
        Err(_) => return Outcome::unavailable(Problem::Region),
    };
    if region == radar_core::game::Region::Ru {
        return Outcome::unavailable(Problem::Lesta);
    }
    let prefs = match std::fs::read_to_string(game.join("preferences.xml")) {
        Ok(t) => t,
        Err(_) => return Outcome::unavailable(Problem::Locale),
    };
    let locale = match locale_from_prefs(&prefs) {
        Some(l) => l,
        None => return Outcome::unavailable(Problem::Locale),
    };
    let build = match build_from_prefs(game, &prefs) {
        Some(b) => b,
        None => return Outcome::unavailable(Problem::Files),
    };
    let build_dir = game.join("bin").join(&build);
    let official = build_dir.join("res").join("texts").join(&locale).join("LC_MESSAGES").join("global.mo");
    if !official.is_file() {
        return Outcome::unavailable(Problem::Locale);
    }
    let loader = build_dir.join("bin64").join("gettext_x64r_orig.dll").is_file();
    let mod_global = build_dir.join("res_mods").join("texts").join(&locale).join("LC_MESSAGES").join("global.mo");
    let mut mods = Vec::new();
    if loader {
        collect_mo(&build_dir.join("res_mods").join("texts").join(&locale), &mut mods);
        mods.sort();
    }
    let mut sources = vec![official.clone()];
    if loader {
        sources.extend(mods.iter().cloned());
    } else if mod_global.is_file() {
        sources.push(mod_global.clone());
    }
    let mut files = Vec::with_capacity(sources.len());
    for p in &sources {
        let Ok(bytes) = std::fs::read(p) else { return Outcome::unavailable(Problem::Files) };
        files.push(Stamp { path: rel(game, p), sha256: sha256_hex(&bytes) });
    }
    files.sort();
    let region_code = region.code().to_string();
    let cache_path = data_dir.join(CACHE_FILE);
    if !force
        && let Ok(text) = std::fs::read_to_string(&cache_path)
        && let Ok(c) = serde_json::from_str::<Cache>(&text)
        && c.version == CACHE_VERSION
        && c.region == region_code
        && c.build == build
        && c.locale == locale
        && c.loader == loader
        && c.files == files
    {
        return Outcome { available: true, problem: Problem::None, names: c.names };
    }
    let official_mo = match std::fs::read(&official).map_err(|_| Problem::Files).and_then(|b| Mo::parse(&b)) {
        Ok(m) => m,
        Err(p) => return Outcome::unavailable(p),
    };
    let names = if loader {
        let mut parsed: Vec<(i32, String, String, HashMap<String, String>)> = Vec::with_capacity(mods.len());
        for p in &mods {
            let bytes = match std::fs::read(p) {
                Ok(b) => b,
                Err(_) => return Outcome::unavailable(Problem::Files),
            };
            let mo = match Mo::parse(&bytes) {
                Ok(m) => m,
                Err(p) => return Outcome::unavailable(p),
            };
            parsed.push((mo.priority(), file_name_lower(p), rel(game, p), mo.ships));
        }
        // Higher priority wins; equal priority: later file name wins (a.mo then b.mo -> b.mo shows).
        parsed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut names = official_mo.ships;
        for (_, _, _, ships) in parsed {
            for (k, v) in ships {
                if !v.is_empty() {
                    names.insert(k, v);
                }
            }
        }
        names
    } else if mod_global.is_file() {
        let bytes = match std::fs::read(&mod_global) {
            Ok(b) => b,
            Err(_) => return Outcome::unavailable(Problem::Files),
        };
        match Mo::parse(&bytes) {
            Ok(m) => m.ships,
            Err(p) => return Outcome::unavailable(p),
        }
    } else {
        official_mo.ships
    };
    let cache = Cache {
        version: CACHE_VERSION,
        region: region_code,
        build,
        locale,
        loader,
        files: files.clone(),
        names: names.clone(),
    };
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = kit::platform::write_atomic(data_dir, CACHE_STEM, &text);
    }
    Outcome { available: true, problem: Problem::None, names }
}

#[derive(Default)]
struct Runtime {
    pref: bool,
    available: bool,
    names: HashMap<String, &'static str>,
    known: HashSet<&'static str>,
    /// Ids whose key is not in the effective table: shown as the key itself, like the game does.
    missing: HashMap<String, &'static str>,
}

thread_local! {
    /// The window draws on one thread; per-thread keeps tests that run in parallel apart too.
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

/// Makes a refreshed table current; `pref` is the user's remembered tick.
pub fn install(pref: bool, available: bool, names: HashMap<String, String>) {
    RUNTIME.with(|r| {
        let mut g = r.borrow_mut();
        g.pref = pref;
        g.available = available;
        g.names.clear();
        g.known.clear();
        g.missing.clear();
        for (k, v) in names {
            if v.is_empty() {
                continue;
            }
            let s: &'static str = Box::leak(v.into_boxed_str());
            g.names.insert(k, s);
            g.known.insert(s);
        }
    });
}

pub fn set_pref(pref: bool) {
    RUNTIME.with(|r| r.borrow_mut().pref = pref);
}

/// A local ship name for display, or None to use the program's own tables.
/// Only WG/360 ships with a real id, nation and class reach the lookup; Lesta and stand-in ships never do.
pub fn for_parts(id: &str, nation: &str, kind: &str, lesta: bool) -> Option<&'static str> {
    if lesta {
        return None;
    }
    let key = key_for(id, nation, kind)?;
    RUNTIME.with(|r| {
        let mut g = r.borrow_mut();
        if !(g.pref && g.available) {
            return None;
        }
        if let Some(s) = g.names.get(&key)
            && !s.is_empty()
        {
            return Some(*s);
        }
        if let Some(s) = g.missing.get(id) {
            return Some(*s);
        }
        // Missing from the effective translation: whatever the game would show, the key itself.
        let s: &'static str = Box::leak(key.into_boxed_str());
        g.missing.insert(id.to_string(), s);
        Some(s)
    })
}

/// For `Player::ship_name`. Stand-in ships carry another ship's nation and class, so they are not guessed.
pub fn for_ship(ship: &crate::battle::Ship) -> Option<&'static str> {
    if ship.stand_in.is_some() {
        return None;
    }
    for_parts(&ship.id, &ship.nation, &ship.kind, ship.lesta)
}

/// True for a string that is one of the names shown from the local table; `lang::t` leaves it alone.
pub fn is_known_name(s: &str) -> bool {
    RUNTIME.with(|r| {
        let g = r.borrow();
        g.pref && g.available && g.known.contains(s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("potato-radar-local-names-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn mo(meta: &str, entries: &[(&str, &str)]) -> Vec<u8> {
        let mut all: Vec<(&str, &str)> = vec![("", meta)];
        all.extend_from_slice(entries);
        let n = all.len();
        let mut key_data = Vec::new();
        let mut val_data = Vec::new();
        let mut keys = Vec::new();
        let mut vals = Vec::new();
        for (k, _) in &all {
            keys.push((k.len() as u32, key_data.len() as u32));
            key_data.extend_from_slice(k.as_bytes());
            key_data.push(0);
        }
        for (_, v) in &all {
            vals.push((v.len() as u32, val_data.len() as u32));
            val_data.extend_from_slice(v.as_bytes());
            val_data.push(0);
        }
        let key_base = 28 + n * 16;
        let val_base = key_base + key_data.len();
        let mut out = Vec::new();
        for x in [0x950412deu32, 0, n as u32, 28, (28 + n * 8) as u32, 0, 0] {
            out.extend_from_slice(&x.to_le_bytes());
        }
        for (len, off) in keys {
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&((key_base as u32) + off).to_le_bytes());
        }
        for (len, off) in vals {
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&((val_base as u32) + off).to_le_bytes());
        }
        out.extend_from_slice(&key_data);
        out.extend_from_slice(&val_data);
        out
    }

    fn make_game(root: &Path, locale: &str, official: &[u8], mods: &[(&str, &[u8])], loader: bool) {
        let build = "13699633";
        let b = root.join("bin").join(build);
        fs::create_dir_all(b.join("res").join("texts").join(locale).join("LC_MESSAGES")).unwrap();
        fs::write(b.join("res").join("texts").join(locale).join("LC_MESSAGES").join("global.mo"), official).unwrap();
        fs::write(root.join("preferences.xml"), format!("<preferences><scriptsPreferences><ui><locale>{locale}</locale></ui></preferences><net_credentials><active_server>WOWS ASIA</active_server><last_server_version>15,11,0,{build}</last_server_version></net_credentials></preferences>")).unwrap();
        if loader {
            fs::create_dir_all(b.join("bin64")).unwrap();
            fs::write(b.join("bin64").join("gettext_x64r_orig.dll"), b"orig").unwrap();
            fs::write(b.join("bin64").join("gettext_x64r.dll"), b"loader").unwrap();
        }
        for (rel, bytes) in mods {
            let p = b.join("res_mods").join("texts").join(locale).join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        }
    }

    #[test]
    fn key_derivation_matches_the_game_tables() {
        assert_eq!(key_for("3248404240", "netherlands", "Cruiser").as_deref(), Some("IDS_PHSC998"));
        assert_eq!(key_for("4247008528", "events", "Auxiliary").as_deref(), Some("IDS_PXSX045"));
        assert_eq!(key_for("3248437232", "usa", "Battleship").as_deref(), Some("IDS_PASB998"));
        assert_eq!(key_for("1", "usa", "Cruiser"), None);
        assert_eq!(key_for("3248404240", "atlantis", "Cruiser"), None);
        assert_eq!(key_for("3248404240", "netherlands", "Unknown"), None);
    }

    #[test]
    fn squashed_metadata_does_not_stop_the_ship_table() {
        let m = mo("Project-Id-Version: xContent-Type: text/plain; charset=UTF-8Plural-Forms: nplurals=1", &[("IDS_PHSC998", "议会领地"), ("IDS_OTHER", "别的东西")]);
        let parsed = Mo::parse(&m).unwrap();
        assert_eq!(parsed.ships.get("IDS_PHSC998").map(String::as_str), Some("议会领地"));
        assert!(!parsed.ships.contains_key("IDS_OTHER"));
        assert_eq!(parsed.priority(), 50);
    }

    #[test]
    fn loader_overlay_priority_filename_and_empty_rules_and_cache() {
        let game = tmp("overlay-game");
        let data = tmp("overlay-data");
        let official = mo("Content-Type: text/plain; charset=UTF-8", &[("IDS_PHSC998", "官方名"), ("IDS_PASB998", "官方北卡"), ("IDS_PGSB708", "俾斯麦")]);
        let a = mo("X-LocalizationLoader-Priority: 60", &[("IDS_PHSC998", "A名"), ("IDS_PASB998", "")]);
        let b = mo("X-LocalizationLoader-Priority: 60", &[("IDS_PHSC998", "B名"), ("IDS_PGSB708", "高优先？")]);
        make_game(&game, "zh_sg", &official, &[("a.mo", &a), ("b.mo", &b), ("LC_MESSAGES/global.mo", &mo("", &[("IDS_PHSC998", "被忽略")]))], true);
        let out = refresh(Some(&game), &data, false);
        assert!(out.available, "{:?}", out.problem);
        assert_eq!(out.names.get("IDS_PHSC998").map(String::as_str), Some("B名"));
        assert_eq!(out.names.get("IDS_PASB998").map(String::as_str), Some("官方北卡"));
        assert_eq!(out.names.get("IDS_PGSB708").map(String::as_str), Some("高优先？"));
        assert!(data.join(CACHE_FILE).is_file());
        // cache hit and force reparse
        assert!(refresh(Some(&game), &data, false).available);
        assert!(refresh(Some(&game), &data, true).available);
        // change one mod file -> reparse picks it up
        let c = mo("X-LocalizationLoader-Priority: 70", &[("IDS_PHSC998", "C名")]);
        fs::write(game.join("bin").join("13699633").join("res_mods").join("texts").join("zh_sg").join("c.mo"), &c).unwrap();
        let out = refresh(Some(&game), &data, false);
        assert_eq!(out.names.get("IDS_PHSC998").map(String::as_str), Some("C名"));
        fs::remove_dir_all(game).ok();
        fs::remove_dir_all(data).ok();
    }

    #[test]
    fn runtime_uses_local_names_only_when_ticked_missing_key_is_raw_and_lesta_excluded() {
        let mut names = HashMap::new();
        names.insert("IDS_PHSC998".to_string(), "议会领地".to_string());
        install(false, true, names);
        assert_eq!(for_parts("3248404240", "netherlands", "Cruiser", false), None, "unticked: original tables");
        set_pref(true);
        assert_eq!(for_parts("3248404240", "netherlands", "Cruiser", false), Some("议会领地"));
        assert!(is_known_name("议会领地") && !is_known_name("国土"));
        // Even an English interface leaves a local Chinese ship name alone (`lang::t` asks `is_known_name`).
        crate::lang::set(crate::lang::Lang::En);
        assert_eq!(crate::lang::t("议会领地"), "议会领地");
        crate::lang::set(crate::lang::Lang::Zh);
        // A known ship whose key the effective local file lacks shows the key itself.
        assert_eq!(for_parts("3248437232", "usa", "Battleship", false), Some("IDS_PASB998"));
        // Lesta and unknown ships never take this path.
        assert_eq!(for_parts("3248404240", "netherlands", "Cruiser", true), None);
        assert_eq!(for_parts("3248404240", "unknown", "Unknown", false), None);
        // Unticking again returns to the original tables, even with the same table installed.
        set_pref(false);
        assert_eq!(for_parts("3248404240", "netherlands", "Cruiser", false), None);
        install(false, false, HashMap::new());
    }

    #[test]
    fn player_and_recent_name_paths_use_the_local_table_only_when_ticked() {
        let mut names = HashMap::new();
        names.insert("IDS_PHSC998".to_string(), "议会领地".to_string());
        install(false, true, names.clone());
        let mut b = crate::view::tests::fixture();
        let p = &mut b.allies.players[0];
        p.ship = crate::battle::Ship { id: "3248404240".into(), name: "Statenland".into(), kind: "Cruiser".into(), tier: 8, stand_in: None, lesta: false, nation: "netherlands".into() };
        assert_eq!(p.ship_name(true), "国土", "off: built-in table");
        install(true, true, names.clone());
        assert_eq!(p.ship_name(true), "议会领地", "Player::ship_name local");
        assert_eq!(p.ship_name(false), "议会领地", "local names ignore zh while ticked");
        let recent = HashMap::from([("3248404240".to_string(), crate::recent::ShipInfo { name: "Statenland".into(), tier: 8, kind: "Cruiser".into(), nation: "netherlands".into(), lesta: false })]);
        let key = "3248404240".to_string();
        assert_eq!(crate::recent::ship_name(&key, &recent, false), "议会领地");
        let key = format!("{key}L");
        assert_eq!(crate::recent::ship_name(&key, &recent, true), "国土", "Lesta key never uses WG local names");
        // stand-in unknown ships never guess with the stand-in's nation/class
        let p = &mut b.allies.players[0];
        p.ship.stand_in = Some("3248404240".into());
        p.ship.nation = "nowhere".into();
        assert!(!p.ship_name(true).contains("议会领地"));
        install(false, false, HashMap::new());
    }

    #[test]
    fn official_only_is_available_and_forced_disabled_cases_are_told_apart() {
        // No game at all.
        let data = tmp("plain-data");
        assert_eq!(refresh(None, &data, false).problem, Problem::NoGame);
        // A vanilla install with no mods at all: the official mo alone is enough.
        let game = tmp("plain-game");
        let official = mo("squashed metadata", &[("IDS_PHSC998", "官方名")]);
        make_game(&game, "zh_sg", &official, &[], false);
        let out = refresh(Some(&game), &data, false);
        assert!(out.available, "{:?}", out.problem);
        assert_eq!(out.names.get("IDS_PHSC998").map(String::as_str), Some("官方名"));
        // Locale unrecognized.
        fs::write(game.join("preferences.xml"), "<preferences><net_credentials><active_server>WOWS ASIA</active_server></net_credentials></preferences>").unwrap();
        assert_eq!(refresh(Some(&game), &data, true).problem, Problem::Locale);
        // Lesta: never available here.
        fs::write(game.join("preferences.xml"), "<preferences><scriptsPreferences><ui><locale>ru</locale></ui></scriptsPreferences><net_credentials><active_server>WOWS RU</active_server></net_credentials></preferences>").unwrap();
        assert_eq!(refresh(Some(&game), &data, true).problem, Problem::Lesta);
        fs::remove_dir_all(game).ok();
        fs::remove_dir_all(data).ok();
    }

    /// Optional real-game check: set RADAR_TEST_GAME to a WG/360 install. Skipped everywhere else (CI has no game).
    #[test]
    fn real_game_if_installed() {
        let Some(game) = std::env::var_os("RADAR_TEST_GAME").map(PathBuf::from) else {
            return;
        };
        let data = tmp("real-game-data");
        let out = refresh(Some(&game), &data, true);
        assert!(out.available, "real game refresh failed: {:?}", out.problem);
        assert!(data.join(CACHE_FILE).is_file(), "cache written");
        for key in ["IDS_PHSC998", "IDS_PGSB930", "IDS_PXSX045"] {
            assert!(out.names.get(key).is_some_and(|v| !v.is_empty()), "missing {key}");
        }
        eprintln!("real game ships: {} names; PHSC998={:?}, PGSB930={:?}, PXSX045={:?}", out.names.len(), out.names.get("IDS_PHSC998"), out.names.get("IDS_PGSB930"), out.names.get("IDS_PXSX045"));
        let again = refresh(Some(&game), &data, false);
        assert!(again.available);
        fs::remove_dir_all(data).ok();
    }

    #[test]
    fn no_loader_uses_mod_global_wholesale_and_missing_key_is_raw() {
        let game = tmp("naked-game");
        let data = tmp("naked-data");
        let official = mo("", &[("IDS_PHSC998", "官方名")]);
        let modded = mo("", &[("IDS_PASB998", "只改了北卡")]);
        make_game(&game, "zh_sg", &official, &[("LC_MESSAGES/global.mo", &modded), ("other.mo", &mo("", &[("IDS_PHSC998", "不该读")]))], false);
        let out = refresh(Some(&game), &data, false);
        assert!(out.available);
        assert_eq!(out.names.get("IDS_PASB998").map(String::as_str), Some("只改了北卡"));
        assert!(!out.names.contains_key("IDS_PHSC998"));
        fs::remove_dir_all(game).ok();
        fs::remove_dir_all(data).ok();
    }
}
