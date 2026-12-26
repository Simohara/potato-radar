//!
//! Two parts are packed and sealed independently with `seal::seal`:
//! 1. `PRFEED1\n` + UTF-8 JSON (`kind: "text"`, typed message and metadata)
//! 2. `PRFEED1\n` + zip containing ONLY the explicit allowlist (`serve.log` tail, `ui.json`, `layout.json`).
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAGIC: &[u8] = b"PRFEED1\n";
pub const MAX_CHARS: usize = 500;
pub const MAX_LINES: usize = 30;
pub const MAX_TEXT_PLAIN: usize = 8 * 1024;
pub const MAX_LOGS_PLAIN: usize = 512 * 1024;
pub const LOG_TAIL_BYTES: usize = 384 * 1024;
pub const DAILY_LIMIT: usize = 3;
pub const COOLDOWN_SECS: u64 = 30;
pub const QUOTA_FILE: &str = "feedback-sent.json";
pub const REPLIES_FILE: &str = "feedback-replies.json";
pub const MAX_REPLY_CHARS: usize = 2000;
pub const MAX_REPLY_LINES: usize = 100;
pub const MAX_REPLY_BYTES: usize = 8 * 1024;
const MAX_STORED_REPLIES: usize = 50;
const MAX_STORED_READ: usize = MAX_STORED_REPLIES;
const MAX_STORED_DAYS: usize = 7;
const MAX_REPLIES_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackError {
    Limit(String),
    Seal,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FeedbackMeta {
    pub app_version: Option<String>,
    pub exe_sha256: Option<String>,
    pub os: Option<String>,
    pub ui_lang: Option<String>,
    pub ship_name_lang: Option<String>,
    pub data_dir_kind: String,
    pub game_client_version: Option<String>,
    pub region: Option<String>,
    pub player_name: Option<String>,
    pub account_id: Option<String>,
    pub sent_at_utc: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct QuotaLog {
    #[serde(default)]
    dates: Vec<String>,
    #[serde(default)]
    last_sent_unix: u64,
}

#[derive(Serialize)]
struct TextPayload<'a> {
    kind: &'static str,
    text: String,
    app_version: &'a Option<String>,
    exe_sha256: &'a Option<String>,
    os: &'a Option<String>,
    ui_lang: &'a Option<String>,
    ship_name_lang: &'a Option<String>,
    data_dir_kind: &'a str,
    game_client_version: &'a Option<String>,
    region: &'a Option<String>,
    player_name: Option<String>,
    account_id: &'a Option<String>,
    sent_at_utc: &'a str,
}

/// Normalizes line endings, trims surrounding whitespace, and enforces char and line caps.
pub fn normalize_text(raw: &str) -> Result<String, &'static str> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err("内容不能为空");
    }
    if trimmed.chars().count() > MAX_CHARS {
        return Err("字数不能超过 500 字");
    }
    if trimmed.lines().count() > MAX_LINES {
        return Err("行数不能超过 30 行");
    }
    Ok(trimmed.to_string())
}

fn compile_ci(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern).case_insensitive(true).build().ok()
}

#[cfg(windows)]
fn win_path_query(path: &str, query: unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32) -> Option<String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is null-terminated; passing null/0 queries the required buffer length in UTF-16 units.
    let need = unsafe { query(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if need == 0 {
        return None;
    }
    let mut buf = vec![0u16; need as usize];
    // SAFETY: `buf` is allocated with `need` UTF-16 code units.
    let written = unsafe { query(wide.as_ptr(), buf.as_mut_ptr(), need) };
    if written == 0 || written >= need {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&buf[..written as usize]).to_string_lossy().into_owned())
}

#[cfg(windows)]
fn short_path(path: &str) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetShortPathNameW(lpszLongPath: *const u16, lpszShortPath: *mut u16, cchBuffer: u32) -> u32;
    }
    win_path_query(path, GetShortPathNameW)
}

#[cfg(windows)]
fn long_path(path: &str) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLongPathNameW(lpszShortPath: *const u16, lpszLongPath: *mut u16, cchBuffer: u32) -> u32;
    }
    win_path_query(path, GetLongPathNameW)
}

#[cfg(not(windows))]
fn short_path(_path: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn long_path(_path: &str) -> Option<String> {
    None
}

fn scrub_with_candidates(s: &str, candidates: &[&str]) -> String {
    let mut unique: Vec<String> = candidates
        .iter()
        .map(|c| c.trim().trim_end_matches(['\\', '/']).to_string())
        .filter(|c| c.len() >= 3)
        .collect();
    unique.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    unique.dedup();
    let mut out = s.to_string();
    for pat in unique {
        let parts: Vec<&str> = pat.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 {
            continue;
        }
        let regex_str = parts.iter().map(|p| regex::escape(p)).collect::<Vec<_>>().join(r"[\\/]+");
        if let Some(re) = compile_ci(&regex_str) {
            out = re.replace_all(&out, "%USERPROFILE%").into_owned();
        }
    }
    out
}

/// Replaces `%USERPROFILE%` (case-insensitive, Windows 8.3 short and long path forms, mixed and doubled `\` / `/` forms) with literal `%USERPROFILE%`.
pub fn scrub_profile(s: &str, profile: Option<&str>) -> String {
    let Some(raw) = profile else { return s.to_string() };
    let short = short_path(raw);
    let long = long_path(raw);
    let mut candidates = vec![raw];
    if let Some(sp) = short.as_deref() {
        candidates.push(sp);
    }
    if let Some(lp) = long.as_deref() {
        candidates.push(lp);
    }
    scrub_with_candidates(s, &candidates)
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// Reads at most the last `max_bytes` of a regular file, advancing past a cut first line when truncated.
pub fn read_log_tail(path: &Path, max_bytes: usize) -> Option<String> {
    if !is_regular_file(path) {
        return None;
    }
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let truncated = len > max_bytes as u64;
    if truncated {
        f.seek(SeekFrom::Start(len - max_bytes as u64)).ok()?;
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let slice = if truncated {
        match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => &buf[pos + 1..],
            None => &buf,
        }
    } else {
        &buf
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// Builds the `PRFEED1\n` + JSON text plaintext, enforcing `MAX_TEXT_PLAIN`.
pub fn build_text_part(raw_text: &str, meta: &FeedbackMeta, profile: Option<&str>) -> Result<Vec<u8>, FeedbackError> {
    let text = normalize_text(raw_text).map_err(|e| FeedbackError::Limit(e.to_string()))?;
    let payload = TextPayload {
        kind: "text",
        text: scrub_profile(&text, profile),
        app_version: &meta.app_version,
        exe_sha256: &meta.exe_sha256,
        os: &meta.os,
        ui_lang: &meta.ui_lang,
        ship_name_lang: &meta.ship_name_lang,
        data_dir_kind: &meta.data_dir_kind,
        game_client_version: &meta.game_client_version,
        region: &meta.region,
        player_name: meta.player_name.as_deref().map(|n| scrub_profile(n, profile)),
        account_id: &meta.account_id,
        sent_at_utc: &meta.sent_at_utc,
    };
    let mut plain = MAGIC.to_vec();
    serde_json::to_writer(&mut plain, &payload).map_err(|_| FeedbackError::Limit("内容序列化失败".into()))?;
    if plain.len() > MAX_TEXT_PLAIN {
        return Err(FeedbackError::Limit("内容超出大小限制".into()));
    }
    Ok(plain)
}

/// Builds the `PRFEED1\n` + zip logs plaintext from an explicit allowlist (`serve.log` tail, `ui.json`, `layout.json`).
pub fn build_logs_part(data_dir: &Path, local_at: [u16; 6], profile: Option<&str>) -> Result<Vec<u8>, FeedbackError> {
    let mut writer = crate::zip::Writer::new(Vec::new(), local_at);
    if let Some(log) = read_log_tail(&data_dir.join("serve.log"), LOG_TAIL_BYTES) {
        let scrubbed = scrub_profile(&log, profile);
        writer.add("serve.log", scrubbed.as_bytes()).map_err(|_| FeedbackError::Limit("日志打包失败".into()))?;
    }
    for name in ["ui.json", "layout.json"] {
        let path = data_dir.join(name);
        if is_regular_file(&path) {
            if let Ok(bytes) = fs::read(&path) {
                let text = scrub_profile(&String::from_utf8_lossy(&bytes), profile);
                writer.add(name, text.as_bytes()).map_err(|_| FeedbackError::Limit("配置打包失败".into()))?;
            }
        }
    }
    let zip_bytes = writer.finish().map_err(|_| FeedbackError::Limit("日志打包失败".into()))?;
    let mut plain = Vec::with_capacity(MAGIC.len() + zip_bytes.len());
    plain.extend_from_slice(MAGIC);
    plain.extend_from_slice(&zip_bytes);
    if plain.len() > MAX_LOGS_PLAIN {
        return Err(FeedbackError::Limit("日志超出大小限制".into()));
    }
    Ok(plain)
}

/// Seals both plaintext parts independently using the existing upload seal.
pub fn seal_parts(text_plain: &[u8], logs_plain: &[u8]) -> Result<(radar_seal_sys::SealedPack, radar_seal_sys::SealedPack), FeedbackError> {
    let text = crate::seal::seal(text_plain).ok_or(FeedbackError::Seal)?;
    let logs = crate::seal::seal(logs_plain).ok_or(FeedbackError::Seal)?;
    Ok((text, logs))
}

fn read_quota(data_dir: &Path) -> QuotaLog {
    fs::read(data_dir.join(QUOTA_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn prune_dates(dates: &mut Vec<String>, local_today: &str) {
    let mut distinct: Vec<String> = dates.clone();
    distinct.sort();
    distinct.dedup();
    if distinct.len() > MAX_STORED_DAYS {
        let keep_from = distinct.len() - MAX_STORED_DAYS;
        let oldest = distinct[keep_from].clone();
        dates.retain(|d| d >= &oldest || d == local_today);
    }
}

fn write_quota(data_dir: &Path, mut log: QuotaLog, local_today: &str) -> anyhow::Result<()> {
    prune_dates(&mut log.dates, local_today);
    let body = serde_json::to_string(&log)?;
    crate::cache::replace(&data_dir.join(QUOTA_FILE), body)?;
    Ok(())
}

/// Remaining feedback sends allowed today in local calendar time.
pub fn quota_remaining(data_dir: &Path, local_today: &str) -> usize {
    let log = read_quota(data_dir);
    let used = log.dates.iter().filter(|d| d.as_str() == local_today).count();
    DAILY_LIMIT.saturating_sub(used)
}

/// Seconds remaining in the 30-second client cooldown (0 = ready).
pub fn cooldown_remaining(data_dir: &Path, now_unix: u64) -> u64 {
    let log = read_quota(data_dir);
    if log.last_sent_unix == 0 || now_unix < log.last_sent_unix {
        return 0;
    }
    log.last_sent_unix.saturating_add(COOLDOWN_SECS).saturating_sub(now_unix)
}

/// Records one successful send for `local_today` at `now_unix`.
pub fn record_sent(data_dir: &Path, local_today: &str, now_unix: u64) -> anyhow::Result<()> {
    let mut log = read_quota(data_dir);
    log.dates.push(local_today.to_string());
    log.last_sent_unix = now_unix;
    write_quota(data_dir, log, local_today)
}

/// Marks `local_today` as having exhausted `DAILY_LIMIT` (e.g. after server 429).
pub fn mark_today_full(data_dir: &Path, local_today: &str, now_unix: u64) -> anyhow::Result<()> {
    let mut log = read_quota(data_dir);
    let used = log.dates.iter().filter(|d| d.as_str() == local_today).count();
    for _ in used..DAILY_LIMIT {
        log.dates.push(local_today.to_string());
    }
    log.last_sent_unix = log.last_sent_unix.max(now_unix);
    write_quota(data_dir, log, local_today)
}

/// Locally saved feedback text snippet so replies can show what the player originally sent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SentRecord {
    pub id: String,
    pub text: String,
    pub sent_at_utc: String,
}

/// An author reply fetched from the relay server (`GET /v1/feedback/replies`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthorReply {
    pub id: String,
    pub rev: u32,
    pub text: String,
    pub replied_at_utc: String,
}

/// Reply enriched with optional local original message and unread state for the desktop UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplyEntry {
    pub id: String,
    pub rev: u32,
    pub text: String,
    pub replied_at_utc: String,
    #[serde(default)]
    pub orig_text: Option<String>,
    #[serde(default)]
    pub unread: bool,
}

/// Local cache of sent feedback snippets, fetched author replies, and highest read `rev` per ID.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepliesStore {
    #[serde(default)]
    pub sent: Vec<SentRecord>,
    #[serde(default)]
    pub replies: Vec<AuthorReply>,
    #[serde(default)]
    pub read: std::collections::BTreeMap<String, u32>,
}

/// Validates `F<yyyymmdd>-<8 lowercase hex>` strictly (ASCII-only).
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    if b.len() != 18 || b[0] != b'F' || b[9] != b'-' {
        return false;
    }
    if !b[1..9].iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let month: u8 = id[5..7].parse().unwrap_or(0);
    let day: u8 = id[7..9].parse().unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return false;
    }
    b[10..18].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// Normalizes and bounds an incoming author reply before caching or displaying it.
pub fn normalize_reply_text(raw: &str) -> Option<String> {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.chars().any(|c| {
        (c.is_control() && !matches!(c, '\n' | '\t'))
            || matches!(c, '\u{2028}' | '\u{2029}')
            || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    }) {
        return None;
    }
    let trimmed = normalized.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_REPLY_CHARS
        || trimmed.lines().count() > MAX_REPLY_LINES
        || trimmed.len() > MAX_REPLY_BYTES
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Validates `replied_at_utc` as non-empty visible ASCII (no spaces or controls) up to 32 bytes.
pub fn valid_replied_at_utc(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_graphic())
}

static REPLIES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn read_replies_unlocked(data_dir: &Path) -> anyhow::Result<RepliesStore> {
    let path = data_dir.join(REPLIES_FILE);
    if crate::own::absent(&path) {
        return Ok(RepliesStore::default());
    }
    if !crate::own::file(&path) {
        anyhow::bail!("feedback replies path is not a regular file");
    }
    let f = fs::File::open(&path)?;
    let meta = f.metadata()?;
    if !meta.is_file() || meta.len() > MAX_REPLIES_FILE_BYTES {
        anyhow::bail!("feedback replies file is not a regular file or exceeds size limit");
    }
    let mut buf = Vec::new();
    f.take(MAX_REPLIES_FILE_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_REPLIES_FILE_BYTES {
        anyhow::bail!("feedback replies file exceeds size limit");
    }
    Ok(serde_json::from_slice(&buf)?)
}

fn save_replies_unlocked(data_dir: &Path, store: &RepliesStore) -> anyhow::Result<()> {
    let path = data_dir.join(REPLIES_FILE);
    if !crate::own::absent(&path) && !crate::own::file(&path) {
        anyhow::bail!("{} is not a plain file", path.display());
    }
    let body = serde_json::to_string(store)?;
    crate::cache::replace(&path, body)?;
    Ok(())
}

pub fn load_replies(data_dir: &Path) -> RepliesStore {
    let _guard = REPLIES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_replies_unlocked(data_dir).unwrap_or_default()
}

/// Whether this installation has ever sent feedback (or already cached replies), gating reply polls.
pub fn has_sent_feedback(data_dir: &Path) -> bool {
    if !read_quota(data_dir).dates.is_empty() {
        return true;
    }
    let st = load_replies(data_dir);
    !st.sent.is_empty() || !st.replies.is_empty()
}

/// Saves the scrubbed text of a just-sent feedback ID locally so future replies can quote it.
pub fn record_sent_note(data_dir: &Path, id: &str, text: &str, sent_at_utc: &str) -> anyhow::Result<()> {
    if !valid_id(id) {
        return Ok(());
    }
    let _guard = REPLIES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = read_replies_unlocked(data_dir)?;
    store.sent.retain(|s| s.id != id);
    store.sent.push(SentRecord { id: id.to_string(), text: text.to_string(), sent_at_utc: sent_at_utc.to_string() });
    store.sent.sort_by(|a, b| b.sent_at_utc.cmp(&a.sent_at_utc).then_with(|| b.id.cmp(&a.id)));
    store.sent.truncate(MAX_STORED_REPLIES);
    save_replies_unlocked(data_dir, &store)
}

fn sort_replies(replies: &mut [AuthorReply]) {
    replies.sort_by(|a, b| b.replied_at_utc.cmp(&a.replied_at_utc).then_with(|| b.id.cmp(&a.id)));
}

fn prune_read(store: &mut RepliesStore) -> bool {
    let cap = MAX_STORED_REPLIES.min(MAX_STORED_READ);
    let mut changed = false;
    let replies_dirty = store.replies.len() > cap || {
        let mut seen = std::collections::HashSet::with_capacity(store.replies.len());
        store.replies.iter().any(|r| {
            !valid_id(&r.id)
                || r.rev == 0
                || !valid_replied_at_utc(&r.replied_at_utc)
                || normalize_reply_text(&r.text).is_none()
                || !seen.insert(r.id.as_str())
        })
    };
    if replies_dirty {
        store.replies.retain(|r| {
            valid_id(&r.id)
                && r.rev > 0
                && valid_replied_at_utc(&r.replied_at_utc)
                && normalize_reply_text(&r.text).is_some()
        });
        store.replies.sort_by(|a, b| {
            a.id.cmp(&b.id)
                .then_with(|| b.rev.cmp(&a.rev))
                .then_with(|| b.replied_at_utc.cmp(&a.replied_at_utc))
        });
        store.replies.dedup_by(|a, b| a.id == b.id);
        sort_replies(&mut store.replies);
        store.replies.truncate(cap);
        changed = true;
    }

    let known: std::collections::HashMap<&str, u32> = store.replies.iter().map(|r| (r.id.as_str(), r.rev)).collect();
    store.read.retain(|id, rev| {
        if *rev == 0 {
            changed = true;
            return false;
        }
        let Some(&known_rev) = known.get(id.as_str()) else {
            changed = true;
            return false;
        };
        if *rev > known_rev {
            *rev = known_rev;
            changed = true;
        }
        true
    });
    changed
}

/// Merges replies returned by the relay into `feedback-replies.json`, keeping the highest `rev` per ID.
pub fn merge_replies(data_dir: &Path, incoming: Vec<AuthorReply>) -> anyhow::Result<(RepliesStore, bool)> {
    let _guard = REPLIES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = read_replies_unlocked(data_dir)?;
    let mut changed = prune_read(&mut store);
    let mut merged = false;
    for item in incoming {
        if !valid_id(&item.id) || item.rev == 0 || !valid_replied_at_utc(&item.replied_at_utc) {
            continue;
        }
        let Some(text) = normalize_reply_text(&item.text) else { continue };
        let clean = AuthorReply { id: item.id, rev: item.rev, text, replied_at_utc: item.replied_at_utc };
        if let Some(cur) = store.replies.iter_mut().find(|r| r.id == clean.id) {
            if clean.rev > cur.rev || (clean.rev == cur.rev && (clean.text != cur.text || clean.replied_at_utc != cur.replied_at_utc)) {
                *cur = clean;
                merged = true;
            }
        } else {
            store.replies.push(clean);
            merged = true;
        }
    }
    if merged {
        sort_replies(&mut store.replies);
        store.replies.truncate(MAX_STORED_REPLIES);
        prune_read(&mut store);
        changed = true;
    }
    if changed {
        save_replies_unlocked(data_dir, &store)?;
    }
    Ok((store, changed))
}

/// Marks the given `(id, rev)` pairs as read (never moving `read[id]` backwards).
/// Only IDs currently present in `store.replies` are accepted, and `store.read` is bounded to `MAX_STORED_READ`.
pub fn mark_replies_read(data_dir: &Path, items: &[(String, u32)]) -> anyhow::Result<RepliesStore> {
    let _guard = REPLIES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = read_replies_unlocked(data_dir)?;
    let mut changed = prune_read(&mut store);
    for (id, rev) in items {
        if !valid_id(id) || *rev == 0 {
            continue;
        }
        let Some(known_rev) = store.replies.iter().find(|r| r.id == *id).map(|r| r.rev) else {
            continue;
        };
        let target_rev = (*rev).min(known_rev);
        let cur = store.read.get(id).copied().unwrap_or(0);
        if target_rev > cur {
            store.read.insert(id.clone(), target_rev);
            changed = true;
        }
    }
    if changed {
        save_replies_unlocked(data_dir, &store)?;
    }
    Ok(store)
}

/// Builds the UI-facing reply list (newest first) and unread count.
pub fn replies_view(store: &RepliesStore) -> (Vec<ReplyEntry>, usize) {
    let mut items: Vec<ReplyEntry> = store
        .replies
        .iter()
        .filter_map(|r| {
            if !valid_id(&r.id) || r.rev == 0 || !valid_replied_at_utc(&r.replied_at_utc) {
                return None;
            }
            let text = normalize_reply_text(&r.text)?;
            let orig_text = store.sent.iter().find(|s| s.id == r.id).map(|s| s.text.clone());
            let unread = r.rev > store.read.get(&r.id).copied().unwrap_or(0);
            Some(ReplyEntry {
                id: r.id.clone(),
                rev: r.rev,
                text,
                replied_at_utc: r.replied_at_utc.clone(),
                orig_text,
                unread,
            })
        })
        .collect();
    items.sort_by(|a, b| b.replied_at_utc.cmp(&a.replied_at_utc).then_with(|| b.id.cmp(&a.id)));
    let unread = items.iter().filter(|r| r.unread).count();
    (items, unread)
}

pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn utc_now_iso() -> String {
    crate::civil::utc_iso(unix_now())
}

pub fn os_version() -> Option<String> {
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok()?;
    let build: String = key.get_value("CurrentBuildNumber").or_else(|_| key.get_value("CurrentBuild")).ok()?;
    if let (Ok(major), Ok(minor)) = (key.get_value::<u32, _>("CurrentMajorVersionNumber"), key.get_value::<u32, _>("CurrentMinorVersionNumber")) {
        return Some(format!("Windows {major}.{minor}.{build}"));
    }
    let ver: String = key.get_value("CurrentVersion").ok()?;
    Some(format!("Windows {ver}.{build}"))
}

pub fn exe_sha256() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let bytes = fs::read(exe).ok()?;
    let sum = Sha256::digest(&bytes);
    Some(sum.iter().map(|b| format!("{b:02x}")).collect())
}

/// Extracts the game client version from `game_info.xml` (`<version name="client" installed="...">`),
/// falling back to the newest `bin/<build>` folder name.
pub fn game_client_version(game_dir: &Path) -> Option<String> {
    if let Ok(xml) = fs::read_to_string(game_dir.join("game_info.xml")) {
        let re = Regex::new(r#"<version\b[^>]*\bname\s*=\s*"client"[^>]*\binstalled\s*=\s*"([^"]+)"|<version\b[^>]*\binstalled\s*=\s*"([^"]+)"[^>]*\bname\s*=\s*"client""#).ok()?;
        if let Some(caps) = re.captures(&xml) {
            if let Some(ver) = caps.get(1).or_else(|| caps.get(2)) {
                let v = ver.as_str().trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    crate::contacts::newest_build(game_dir).and_then(|p| p.file_name()?.to_str().map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("potato-radar-feedback-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalize_text_enforces_empty_char_and_line_caps() {
        assert!(normalize_text("").is_err());
        assert!(normalize_text(" \r\n\t ").is_err());
        assert_eq!(normalize_text("  a\r\nb\r c  ").unwrap(), "a\nb\n c");
        let ok_chars = "中".repeat(MAX_CHARS);
        assert_eq!(normalize_text(&ok_chars).unwrap().chars().count(), MAX_CHARS);
        let too_many_chars = "中".repeat(MAX_CHARS + 1);
        assert!(normalize_text(&too_many_chars).is_err());
        let ok_lines = vec!["x"; MAX_LINES].join("\n");
        assert!(normalize_text(&ok_lines).is_ok());
        let too_many_lines = vec!["x"; MAX_LINES + 1].join("\n");
        assert!(normalize_text(&too_many_lines).is_err());
    }

    #[test]
    fn scrub_profile_replaces_all_slash_and_case_forms() {
        let profile = r"C:\Users\AliceSmith";
        let text = r#"path1=c:\users\alicesmith\AppData\log; path2=C:/USERS/AliceSmith/game; json="C:\\Users\\AliceSmith\\ui.json""#;
        let out = scrub_profile(text, Some(profile));
        assert!(!out.to_lowercase().contains("alicesmith"), "leaked profile: {out}");
        assert_eq!(out, r#"path1=%USERPROFILE%\AppData\log; path2=%USERPROFILE%/game; json="%USERPROFILE%\\ui.json""#);
    }

    #[test]
    fn read_log_tail_cuts_at_line_start() {
        let dir = temp_dir("tail");
        let log = dir.join("serve.log");
        let mut content = String::new();
        for i in 0..400 {
            content.push_str(&format!("line {i:04}: {}\n", "x".repeat(40)));
        }
        fs::write(&log, &content).unwrap();
        let tail = read_log_tail(&log, 1024).unwrap();
        assert!(tail.len() <= 1024);
        assert!(tail.starts_with("line "), "cut mid-line: {:?}", &tail[..20.min(tail.len())]);
        assert!(tail.ends_with("line 0399: xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn build_logs_part_keeps_only_allowlisted_files_and_scrubs_profile() {
        let dir = temp_dir("logs");
        fs::write(dir.join("serve.log"), "ok C:\\Users\\Bob\\Desktop\\test\n").unwrap();
        fs::write(dir.join("ui.json"), r#"{"game":"C:\\Users\\Bob\\Games"}"#).unwrap();
        fs::write(dir.join("layout.json"), r#"{"ape":false}"#).unwrap();
        fs::write(dir.join("relay-key.txt"), "1.secret").unwrap();
        fs::write(dir.join("notes.json"), "private notes").unwrap();
        fs::write(dir.join("contacts.json"), "private contacts").unwrap();
        fs::write(dir.join("personal-123.json"), "private personal").unwrap();
        fs::write(dir.join("20261218.wowsreplay"), "replay").unwrap();

        let plain = build_logs_part(&dir, [2026, 12, 18, 12, 0, 0], Some(r"C:\Users\Bob")).unwrap();
        assert!(plain.starts_with(MAGIC));
        let mut ar = crate::zip::Archive::open(Cursor::new(&plain[MAGIC.len()..])).unwrap();
        let names = ar.names();
        assert_eq!(names, vec!["serve.log", "ui.json", "layout.json"]);
        let serve = String::from_utf8(ar.read("serve.log").unwrap()).unwrap();
        let ui = String::from_utf8(ar.read("ui.json").unwrap()).unwrap();
        assert_eq!(serve, "ok %USERPROFILE%\\Desktop\\test\n");
        assert_eq!(ui, r#"{"game":"%USERPROFILE%\\Games"}"#);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn client_quota_cooldown_and_mark_full_behave_accurately() {
        let dir = temp_dir("quota");
        assert_eq!(quota_remaining(&dir, "2026-12-18"), 3);
        assert_eq!(cooldown_remaining(&dir, 1000), 0);

        record_sent(&dir, "2026-12-18", 1000).unwrap();
        assert_eq!(quota_remaining(&dir, "2026-12-18"), 2);
        assert_eq!(cooldown_remaining(&dir, 1010), 20);
        assert_eq!(cooldown_remaining(&dir, 1030), 0);
        assert_eq!(quota_remaining(&dir, "2026-12-19"), 3);

        mark_today_full(&dir, "2026-12-18", 1050).unwrap();
        assert_eq!(quota_remaining(&dir, "2026-12-18"), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn game_client_version_reads_xml_and_falls_back_to_bin() {
        let dir = temp_dir("gamever");
        fs::write(
            dir.join("game_info.xml"),
            r#"<protocol><game><part_versions><version name="client" installed="15.11.0.0.13699633" available="15.11.0.0.13699633"/></part_versions></game></protocol>"#,
        )
        .unwrap();
        assert_eq!(game_client_version(&dir).as_deref(), Some("15.11.0.0.13699633"));
        fs::remove_file(dir.join("game_info.xml")).unwrap();
        fs::create_dir_all(dir.join("bin").join("13699633")).unwrap();
        assert_eq!(game_client_version(&dir).as_deref(), Some("13699633"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feedback_r1_7_scrub_profile_mixed_doubled_and_short_path() {
        let profile = r"C:\Users\AliceSmith";
        let text = r#"m=C:/Users\AliceSmith\a; d="C:\\\\Users\\\\AliceSmith\\\\b"; f=C://Users//AliceSmith//c"#;
        let out = scrub_profile(text, Some(profile));
        assert!(!out.to_lowercase().contains("alicesmith"), "{out}");
        assert_eq!(out, r#"m=%USERPROFILE%\a; d="%USERPROFILE%\\\\b"; f=%USERPROFILE%//c"#);

        let with_short = scrub_with_candidates(
            r#"s=C:\Users\ALICES~1\AppData\Local\Temp\x; j="C:\\\\Users\\\\ALICES~1\\\\Temp""#,
            &[r"C:\Users\AliceSmith", r"C:\Users\ALICES~1"],
        );
        assert!(!with_short.contains("ALICES~1"), "{with_short}");
        assert_eq!(with_short, r#"s=%USERPROFILE%\AppData\Local\Temp\x; j="%USERPROFILE%\\\\Temp""#);

        let dir = temp_dir("short");
        let long_dir = dir.join("Alice Long Profile");
        fs::create_dir_all(&long_dir).unwrap();
        let long_str = long_dir.to_string_lossy().into_owned();
        if let Some(sp) = short_path(&long_str) {
            let line = format!("log={sp}\\serve.log");
            assert_eq!(scrub_profile(&line, Some(&long_str)), "log=%USERPROFILE%\\serve.log");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feedback_r1_12_clock_rollback_does_not_lock_cooldown() {
        let dir = temp_dir("rollback");
        record_sent(&dir, "2026-12-18", 10_000).unwrap();
        assert_eq!(cooldown_remaining(&dir, 6_400), 0);
        assert_eq!(cooldown_remaining(&dir, 9_999), 0);
        assert_eq!(cooldown_remaining(&dir, 10_010), 20);
        assert_eq!(cooldown_remaining(&dir, 10_030), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feedback_r1_16_text_and_logs_caps_and_symlink_refusal() {
        let mut meta = FeedbackMeta {
            data_dir_kind: "portable".into(),
            player_name: Some(r"C:\Users\Bob\Player".into()),
            sent_at_utc: "2026-12-18T12:00:00Z".into(),
            ..Default::default()
        };
        let tp = build_text_part(r"from C:\Users\Bob\here", &meta, Some(r"C:\Users\Bob")).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&tp[MAGIC.len()..]).unwrap();
        assert_eq!(v["text"], r"from %USERPROFILE%\here");
        assert_eq!(v["player_name"], r"%USERPROFILE%\Player");

        meta.game_client_version = Some("x".repeat(MAX_TEXT_PLAIN));
        assert!(matches!(build_text_part("hi", &meta, None), Err(FeedbackError::Limit(_))));

        // Incompressible pseudo-random ASCII > 512 KiB compressed -> MAX_LOGS_PLAIN refusal
        let dir = temp_dir("caps");
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let mut big = Vec::with_capacity(800 * 1024);
        for _ in 0..(800 * 1024) {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            big.push(ALPHABET[((rng >> 58) as usize) & 63]);
        }
        fs::write(dir.join("ui.json"), &big).unwrap();
        assert!(matches!(build_logs_part(&dir, [2026, 12, 18, 12, 0, 0], None), Err(FeedbackError::Limit(_))));
        fs::remove_file(dir.join("ui.json")).unwrap();

        // Junction in allowlist slot (ui.json) must not be treated as regular file or packed
        let outside = dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let junc = dir.join("ui.json");
        let mk = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&junc).arg(&outside).output().unwrap();
        assert!(mk.status.success(), "{mk:?}");
        fs::write(dir.join("serve.log"), "ok\n").unwrap();
        let plain = build_logs_part(&dir, [2026, 12, 18, 12, 0, 0], None).unwrap();
        let ar = crate::zip::Archive::open(Cursor::new(&plain[MAGIC.len()..])).unwrap();
        assert_eq!(ar.names(), vec!["serve.log"]);
        fs::remove_dir(&junc).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feedback_r5_5_scrub_profile_expands_short_to_long_path() {
        let dir = temp_dir("r5-5-long");
        let sub = dir.join("Alice Long Profile");
        fs::create_dir_all(&sub).unwrap();
        let canon = fs::canonicalize(&sub).unwrap().to_string_lossy().into_owned();
        let full_long = canon.strip_prefix(r"\\?\").unwrap_or(&canon).to_string();
        let sp = short_path(&full_long).expect("short_path");
        let mut checked = false;
        if !sp.eq_ignore_ascii_case(&full_long) {
            assert_eq!(long_path(&sp).as_deref(), Some(full_long.as_str()));
            let escaped = full_long.replace('\\', r"\\");
            let line = format!(r#"log={full_long}\serve.log; json="{escaped}\\ui.json""#);
            let out = scrub_profile(&line, Some(&sp));
            assert!(!out.to_lowercase().contains("alice long profile"), "leaked long path: {out}");
            assert_eq!(out, r#"log=%USERPROFILE%\serve.log; json="%USERPROFILE%\\ui.json""#);
            checked = true;
        }
        if Path::new(r"C:\PROGRA~1").is_dir() && Path::new(r"C:\Program Files").is_dir() {
            let out = scrub_profile(r"p=C:\Program Files\tool", Some(r"C:\PROGRA~1"));
            assert_eq!(out, r"p=%USERPROFILE%\tool");
            checked = true;
        }
        #[cfg(windows)]
        assert!(checked, "expected at least one 8.3 short->long path case on Windows");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_merge_read_and_revision_retrigger_unread() {
        let dir = temp_dir("replies");
        assert!(!has_sent_feedback(&dir));
        let id = "F20261226-0123abcd";
        record_sent_note(&dir, id, "测试原文", "2026-12-26T01:00:00Z").unwrap();
        assert!(has_sent_feedback(&dir));

        let (st, changed) = merge_replies(
            &dir,
            vec![AuthorReply {
                id: id.into(),
                rev: 1,
                text: " 收到啦\r\n下版修 ".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
        )
        .unwrap();
        assert!(changed);
        let (list, unread) = replies_view(&st);
        assert_eq!(unread, 1);
        assert_eq!(list[0].orig_text.as_deref(), Some("测试原文"));
        assert_eq!(list[0].text, "收到啦\n下版修");

        let st_read = mark_replies_read(&dir, &[(id.into(), 1)]).unwrap();
        assert_eq!(replies_view(&st_read).1, 0);

        // Older rev ignored; newer rev re-triggers unread.
        let (_, changed_old) = merge_replies(
            &dir,
            vec![AuthorReply { id: id.into(), rev: 1, text: "收到啦\n下版修".into(), replied_at_utc: "2026-12-26T02:00:00Z".into() }],
        )
        .unwrap();
        assert!(!changed_old);

        let (st_v2, changed_v2) = merge_replies(
            &dir,
            vec![AuthorReply { id: id.into(), rev: 2, text: "已修复请更新".into(), replied_at_utc: "2026-12-26T03:00:00Z".into() }],
        )
        .unwrap();
        assert!(changed_v2);
        let (list_v2, unread_v2) = replies_view(&st_v2);
        assert_eq!(unread_v2, 1);
        assert_eq!(list_v2[0].rev, 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_reject_invalid_replied_at_utc() {
        let dir = temp_dir("replies-utc");
        let over_32 = "2026-12-26T02:00:00.000000000000Z";
        let exact_32 = "2026-12-26T02:00:00.00000000000Z";
        assert_eq!(over_32.len(), 33);
        assert_eq!(exact_32.len(), 32);

        let bad_times = [
            "2026-12-26T中文中文",
            "2026-12-26T02:00:00Z\n",
            "2026-12-26T02:00:00Z\r",
            "2026-12-26T02:00:00\0Z",
            "2026-12-26T\x1b[31m02Z",
            "2026-12-26T02:00:00\x7f",
            "   ",
            "          T     ",
            " 2026-12-26T02:00:00Z ",
            over_32,
            "",
        ];
        for ts in bad_times {
            assert!(!valid_replied_at_utc(ts), "expected invalid: {ts:?}");
        }
        assert!(valid_replied_at_utc("2026-12-26T02:00:00Z"));
        assert!(valid_replied_at_utc(exact_32));

        let bad_incoming: Vec<AuthorReply> = bad_times
            .iter()
            .enumerate()
            .map(|(i, &ts)| AuthorReply {
                id: format!("F20261226-{:08x}", i + 1),
                rev: 1,
                text: "reply".into(),
                replied_at_utc: ts.into(),
            })
            .collect();
        let (st, changed) = merge_replies(&dir, bad_incoming).unwrap();
        assert!(!changed);
        assert!(st.replies.is_empty());
        assert!(crate::own::absent(&dir.join(REPLIES_FILE)));

        let (st, changed) = merge_replies(
            &dir,
            vec![
                AuthorReply { id: "F20261226-0000000a".into(), rev: 1, text: "ok-20".into(), replied_at_utc: "2026-12-26T02:00:00Z".into() },
                AuthorReply { id: "F20261226-0000000b".into(), rev: 1, text: "ok-32".into(), replied_at_utc: exact_32.into() },
                AuthorReply { id: "F20261226-0000000c".into(), rev: 1, text: "bad".into(), replied_at_utc: over_32.into() },
            ],
        )
        .unwrap();
        assert!(changed);
        assert_eq!(st.replies.len(), 2);
        let persisted = load_replies(&dir);
        assert_eq!(persisted.replies.len(), 2);
        assert!(persisted.replies.iter().any(|r| r.id == "F20261226-0000000a" && r.replied_at_utc == "2026-12-26T02:00:00Z"));
        assert!(persisted.replies.iter().any(|r| r.id == "F20261226-0000000b" && r.replied_at_utc == exact_32));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_concurrent_read_write_modify_no_loss() {
        let dir = temp_dir("replies-concurrent");
        const N: u32 = 20;
        // Pre-seed replies that thread C will concurrently mark read while threads A and B
        // concurrently record sent notes and merge additional replies (total 2*N <= MAX_STORED_REPLIES).
        let seed: Vec<AuthorReply> = (0..N)
            .map(|i| AuthorReply {
                id: format!("F20261226-1000{i:04x}"),
                rev: 1,
                text: format!("seed-reply-{i}"),
                replied_at_utc: format!("2026-12-26T02:00:{i:02}Z"),
            })
            .collect();
        merge_replies(&dir, seed).unwrap();

        let barrier = std::sync::Barrier::new(3);
        std::thread::scope(|s| {
            s.spawn(|| {
                barrier.wait();
                for i in 0..N {
                    let id = format!("F20261226-2000{i:04x}");
                    record_sent_note(&dir, &id, &format!("sent-{i}"), &format!("2026-12-26T01:00:{i:02}Z")).unwrap();
                }
            });
            s.spawn(|| {
                barrier.wait();
                for i in 0..N {
                    let id = format!("F20261226-3000{i:04x}");
                    merge_replies(
                        &dir,
                        vec![AuthorReply {
                            id,
                            rev: 1,
                            text: format!("reply-{i}"),
                            replied_at_utc: format!("2026-12-26T03:00:{i:02}Z"),
                        }],
                    )
                    .unwrap();
                }
            });
            s.spawn(|| {
                barrier.wait();
                for i in 0..N {
                    let id = format!("F20261226-1000{i:04x}");
                    mark_replies_read(&dir, &[(id, 1)]).unwrap();
                }
            });
        });

        let store = load_replies(&dir);
        assert_eq!(store.sent.len(), N as usize);
        assert_eq!(store.replies.len(), (2 * N) as usize);
        assert_eq!(store.read.len(), N as usize);
        for i in 0..N {
            let seed_id = format!("F20261226-1000{i:04x}");
            let sent_id = format!("F20261226-2000{i:04x}");
            let reply_id = format!("F20261226-3000{i:04x}");
            assert!(store.sent.iter().any(|r| r.id == sent_id && r.text == format!("sent-{i}")), "missing sent {sent_id}");
            assert!(store.replies.iter().any(|r| r.id == seed_id && r.text == format!("seed-reply-{i}")), "missing seed reply {seed_id}");
            assert!(store.replies.iter().any(|r| r.id == reply_id && r.text == format!("reply-{i}")), "missing reply {reply_id}");
            assert_eq!(store.read.get(&seed_id).copied(), Some(1), "missing read {seed_id}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_refuse_junction_and_oversized_file() {
        #[cfg(windows)]
        {
            let dir = temp_dir("replies-junc");
            let outside = dir.join("outside");
            fs::create_dir_all(&outside).unwrap();
            let marker = outside.join("keep.txt");
            fs::write(&marker, b"untouched").unwrap();
            let data = dir.join("data");
            fs::create_dir_all(&data).unwrap();
            let junc = data.join(REPLIES_FILE);
            crate::own::junction(&junc, &outside).unwrap();

            assert_eq!(load_replies(&data), RepliesStore::default());
            assert!(record_sent_note(&data, "F20261226-0123abcd", "hi", "2026-12-26T01:00:00Z").is_err());
            assert!(merge_replies(
                &data,
                vec![AuthorReply {
                    id: "F20261226-0123abcd".into(),
                    rev: 1,
                    text: "reply".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                }],
            )
            .is_err());
            assert!(mark_replies_read(&data, &[("F20261226-0123abcd".into(), 1)]).is_err());
            assert!(outside.is_dir());
            assert_eq!(fs::read(&marker).unwrap(), b"untouched");

            fs::remove_dir(&junc).unwrap();
            fs::remove_dir_all(&dir).unwrap();

            // Dangling junction (target removed after junction creation).
            let dir = temp_dir("replies-dangling-junc");
            let outside = dir.join("outside");
            fs::create_dir_all(&outside).unwrap();
            let data = dir.join("data");
            fs::create_dir_all(&data).unwrap();
            let junc = data.join(REPLIES_FILE);
            crate::own::junction(&junc, &outside).unwrap();
            fs::remove_dir_all(&outside).unwrap();

            assert!(!crate::own::absent(&junc) && !crate::own::file(&junc));
            assert_eq!(load_replies(&data), RepliesStore::default());
            assert!(record_sent_note(&data, "F20261226-0123abcd", "hi", "2026-12-26T01:00:00Z").is_err());
            assert!(merge_replies(
                &data,
                vec![AuthorReply {
                    id: "F20261226-0123abcd".into(),
                    rev: 1,
                    text: "reply".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                }],
            )
            .is_err());
            assert!(mark_replies_read(&data, &[("F20261226-0123abcd".into(), 1)]).is_err());
            assert!(!crate::own::absent(&junc));

            fs::remove_dir(&junc).unwrap();
            fs::remove_dir_all(&dir).unwrap();
        }

        let dir = temp_dir("replies-oversize");
        let valid_store = RepliesStore {
            sent: vec![],
            replies: vec![AuthorReply {
                id: "F20261226-deadbeef".into(),
                rev: 1,
                text: "ok".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
            read: std::collections::BTreeMap::new(),
        };
        let json = serde_json::to_vec(&valid_store).unwrap();
        let mut oversized = vec![b' '; MAX_REPLIES_FILE_BYTES as usize + 16];
        oversized.extend_from_slice(&json);
        assert!(oversized.len() as u64 > MAX_REPLIES_FILE_BYTES);
        assert_eq!(serde_json::from_slice::<RepliesStore>(&oversized).unwrap().replies.len(), 1);
        let path = dir.join(REPLIES_FILE);
        fs::write(&path, &oversized).unwrap();
        assert!(load_replies(&dir).replies.is_empty());
        assert!(record_sent_note(&dir, "F20261226-0123abcd", "hi", "2026-12-26T01:00:00Z").is_err());
        assert!(merge_replies(
            &dir,
            vec![AuthorReply {
                id: "F20261226-0123abcd".into(),
                rev: 1,
                text: "reply".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
        )
        .is_err());
        assert!(mark_replies_read(&dir, &[("F20261226-deadbeef".into(), 1)]).is_err());
        assert_eq!(fs::read(&path).unwrap(), oversized);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_refuse_corrupt_json() {
        let dir = temp_dir("replies-corrupt");
        let path = dir.join(REPLIES_FILE);
        let corrupt = b"{corrupt json";
        fs::write(&path, corrupt).unwrap();

        assert_eq!(load_replies(&dir), RepliesStore::default());
        assert!(record_sent_note(&dir, "F20261226-0123abcd", "hi", "2026-12-26T01:00:00Z").is_err());
        assert!(merge_replies(
            &dir,
            vec![AuthorReply {
                id: "F20261226-0123abcd".into(),
                rev: 1,
                text: "reply".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
        )
        .is_err());
        assert!(mark_replies_read(&dir, &[("F20261226-0123abcd".into(), 1)]).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replies_view_filters_corrupt_on_disk_entries() {
        let dir = temp_dir("replies-view-filter");
        let dirty = RepliesStore {
            sent: vec![],
            replies: vec![
                AuthorReply {
                    id: "not-a-valid-id".into(),
                    rev: 1,
                    text: "bad id".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                },
                AuthorReply {
                    id: "F20261226-00000001".into(),
                    rev: 0,
                    text: "zero rev".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                },
                AuthorReply {
                    id: "F20261226-00000002".into(),
                    rev: 1,
                    text: "utf8 time".into(),
                    replied_at_utc: "2026-12-26T中文中文".into(),
                },
                AuthorReply {
                    id: "F20261226-00000003".into(),
                    rev: 1,
                    text: "ctrl time".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z\n".into(),
                },
                AuthorReply {
                    id: "F20261226-00000004".into(),
                    rev: 1,
                    text: "space time".into(),
                    replied_at_utc: " 2026-12-26T02:00:00Z ".into(),
                },
                AuthorReply {
                    id: "F20261226-00000005".into(),
                    rev: 1,
                    text: "bad\x1b[31mreply".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                },
                AuthorReply {
                    id: "F20261226-0123abcd".into(),
                    rev: 1,
                    text: "  合法内容\r\n第二行  ".into(),
                    replied_at_utc: "2026-12-26T04:00:00Z".into(),
                },
            ],
            read: std::collections::BTreeMap::new(),
        };
        fs::write(dir.join(REPLIES_FILE), serde_json::to_vec(&dirty).unwrap()).unwrap();

        let (list, unread) = replies_view(&load_replies(&dir));
        assert_eq!(list.len(), 1);
        assert_eq!(unread, 1);
        assert_eq!(list[0].id, "F20261226-0123abcd");
        assert_eq!(list[0].rev, 1);
        assert_eq!(list[0].text, "合法内容\n第二行");
        assert_eq!(list[0].replied_at_utc, "2026-12-26T04:00:00Z");
        assert!(list[0].unread);

        let cleaned = mark_replies_read(
            &dir,
            &[("F20261226-00000002".into(), 1), ("F20261226-00000005".into(), 1)],
        )
        .unwrap();
        assert_eq!(cleaned.replies.len(), 1);
        assert_eq!(cleaned.replies[0].id, "F20261226-0123abcd");
        assert!(cleaned.read.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mark_replies_read_ignores_unknown_ids_and_caps_rev() {
        let dir = temp_dir("replies-unknown-id");
        let real_id = "F20261226-0123abcd";
        let fake_a = "F20261226-deadbeef";
        let fake_b = "F20261226-cafebabe";

        merge_replies(
            &dir,
            vec![AuthorReply {
                id: real_id.into(),
                rev: 2,
                text: "已收到".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
        )
        .unwrap();

        // Only unknown/invalid IDs must not be recorded in store.read.
        let st1 = mark_replies_read(&dir, &[(fake_a.into(), 1), ("not-a-valid-id".into(), 1)]).unwrap();
        assert!(st1.read.is_empty());
        assert!(load_replies(&dir).read.is_empty());

        // Mixed real + fake IDs: fake ignored, real recorded and capped at known rev.
        let st2 = mark_replies_read(&dir, &[(fake_b.into(), 3), (real_id.into(), 99)]).unwrap();
        assert_eq!(st2.read.len(), 1);
        assert!(!st2.read.contains_key(fake_b));
        assert_eq!(st2.read.get(real_id).copied(), Some(2));
        assert_eq!(replies_view(&st2).1, 0);
        assert_eq!(load_replies(&dir).read, st2.read);

        // Because rev was capped at 2, a later rev=3 still re-triggers unread.
        let (st3, changed) = merge_replies(
            &dir,
            vec![AuthorReply {
                id: real_id.into(),
                rev: 3,
                text: "补充说明".into(),
                replied_at_utc: "2026-12-26T03:00:00Z".into(),
            }],
        )
        .unwrap();
        assert!(changed);
        assert_eq!(replies_view(&st3).1, 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mark_replies_read_prunes_orphans_and_enforces_read_cap() {
        let dir = temp_dir("replies-read-cap");
        let keep_a = "F20261226-00000001";
        let keep_b = "F20261226-00000002";

        // Case 1: store.read pre-seeded with orphans well above MAX_STORED_READ.
        let mut orphan_read = std::collections::BTreeMap::new();
        orphan_read.insert(keep_a.to_string(), 1);
        for i in 0..(MAX_STORED_READ + 30) {
            orphan_read.insert(format!("F20261201-{i:08x}"), 1);
        }
        let seeded = RepliesStore {
            sent: vec![],
            replies: vec![
                AuthorReply { id: keep_a.into(), rev: 1, text: "a".into(), replied_at_utc: "2026-12-26T01:00:00Z".into() },
                AuthorReply { id: keep_b.into(), rev: 1, text: "b".into(), replied_at_utc: "2026-12-26T02:00:00Z".into() },
            ],
            read: orphan_read,
        };
        fs::write(dir.join(REPLIES_FILE), serde_json::to_vec(&seeded).unwrap()).unwrap();

        let st = mark_replies_read(&dir, &[(keep_b.into(), 1)]).unwrap();
        assert!(st.read.len() <= MAX_STORED_READ);
        assert_eq!(st.read.len(), 2);
        assert_eq!(st.read.get(keep_a).copied(), Some(1));
        assert_eq!(st.read.get(keep_b).copied(), Some(1));
        assert_eq!(load_replies(&dir).read, st.read);

        // Case 2: on-disk replies and read both exceed MAX_STORED_READ (plus invalid/duplicate items);
        // replies and read are truncated in lockstep so no evicted entry remains permanently unread.
        let total = MAX_STORED_READ + 15;
        let mut replies = Vec::with_capacity(total + 3);
        let mut read = std::collections::BTreeMap::new();
        for i in 0..total {
            let id = format!("F20261226-{i:08x}");
            let ts = format!("2026-12-26T{:02}:{:02}:00Z", i / 60, i % 60);
            replies.push(AuthorReply { id: id.clone(), rev: 1, text: format!("msg-{i}"), replied_at_utc: ts });
            if i + 1 < total {
                read.insert(id, 1);
            }
        }
        replies.push(AuthorReply {
            id: "not-a-valid-id".into(),
            rev: 1,
            text: "bad id".into(),
            replied_at_utc: "2026-12-26T23:00:00Z".into(),
        });
        replies.push(AuthorReply {
            id: "F20261226-0000ffff".into(),
            rev: 0,
            text: "zero rev".into(),
            replied_at_utc: "2026-12-26T23:01:00Z".into(),
        });
        let oldest_id = "F20261226-00000000";
        let newest_id = format!("F20261226-{:08x}", total - 1);
        replies.push(AuthorReply {
            id: newest_id.clone(),
            rev: 1,
            text: "dup".into(),
            replied_at_utc: "2026-12-26T00:00:00Z".into(),
        });
        let overflow = RepliesStore { sent: vec![], replies, read };
        fs::write(dir.join(REPLIES_FILE), serde_json::to_vec(&overflow).unwrap()).unwrap();

        let st2 = mark_replies_read(&dir, &[(newest_id.clone(), 1)]).unwrap();
        assert_eq!(st2.replies.len(), MAX_STORED_REPLIES);
        assert!(st2.read.len() <= MAX_STORED_REPLIES);
        assert_eq!(st2.read.len(), MAX_STORED_READ);
        assert_eq!(st2.read.get(&newest_id).copied(), Some(1));
        assert!(!st2.read.contains_key(oldest_id));
        assert!(!st2.replies.iter().any(|r| r.id == oldest_id || !valid_id(&r.id) || r.rev == 0));
        let (view2, unread2) = replies_view(&st2);
        assert_eq!(view2.len(), MAX_STORED_REPLIES);
        assert_eq!(unread2, 0);
        assert!(view2.iter().all(|e| !e.unread));
        let persisted2 = load_replies(&dir);
        assert_eq!(persisted2.replies, st2.replies);
        assert_eq!(persisted2.read, st2.read);

        // No-op write avoidance: once clean on disk, passing evicted/unknown/invalid/already-read IDs must not rewrite the file.
        let sentinel = serde_json::to_vec_pretty(&st2).unwrap();
        fs::write(dir.join(REPLIES_FILE), &sentinel).unwrap();
        let st_noop = mark_replies_read(
            &dir,
            &[
                (oldest_id.into(), 1),
                ("F20261226-deadbeef".into(), 1),
                ("not-a-valid-id".into(), 1),
                (newest_id.clone(), 1),
                (newest_id.clone(), 99),
            ],
        )
        .unwrap();
        assert_eq!(st_noop, st2);
        assert_eq!(fs::read(dir.join(REPLIES_FILE)).unwrap(), sentinel);

        // Case 3: merge_replies evicting oldest reply also prunes its read entry.
        let dir_evict = temp_dir("replies-read-evict");
        let batch: Vec<AuthorReply> = (0..MAX_STORED_REPLIES)
            .map(|i| AuthorReply {
                id: format!("F20261225-{i:08x}"),
                rev: 1,
                text: format!("old-{i}"),
                replied_at_utc: format!("2026-12-25T{:02}:{:02}:00Z", i / 60, i % 60),
            })
            .collect();
        merge_replies(&dir_evict, batch).unwrap();
        let all_pairs: Vec<(String, u32)> = (0..MAX_STORED_REPLIES).map(|i| (format!("F20261225-{i:08x}"), 1)).collect();
        let st_all = mark_replies_read(&dir_evict, &all_pairs).unwrap();
        assert_eq!(st_all.read.len(), MAX_STORED_REPLIES);

        let (st_after, changed) = merge_replies(
            &dir_evict,
            vec![AuthorReply {
                id: "F20261226-ffffffff".into(),
                rev: 1,
                text: "newest".into(),
                replied_at_utc: "2026-12-26T23:59:59Z".into(),
            }],
        )
        .unwrap();
        assert!(changed);
        assert_eq!(st_after.replies.len(), MAX_STORED_REPLIES);
        assert_eq!(st_after.read.len(), MAX_STORED_REPLIES - 1);
        assert!(!st_after.read.contains_key("F20261225-00000000"));
        assert_eq!(st_after.read.get(&format!("F20261225-{:08x}", MAX_STORED_REPLIES - 1)).copied(), Some(1));
        fs::remove_dir_all(&dir_evict).unwrap();

        // Case 4: existing oversized read[id] = 99 (when known rev = 2) is clamped down to 2
        // on both mark_replies_read and merge_replies, so a later rev = 3 triggers unread.
        let dir_clamp = temp_dir("replies-read-clamp");
        let clamp_id = "F20261226-00000099";
        let seed_over_read = |d: &Path| {
            let mut over_read = std::collections::BTreeMap::new();
            over_read.insert(clamp_id.to_string(), 99);
            let dirty = RepliesStore {
                sent: vec![],
                replies: vec![AuthorReply {
                    id: clamp_id.into(),
                    rev: 2,
                    text: "v2".into(),
                    replied_at_utc: "2026-12-26T02:00:00Z".into(),
                }],
                read: over_read,
            };
            fs::write(d.join(REPLIES_FILE), serde_json::to_vec(&dirty).unwrap()).unwrap();
        };
        seed_over_read(&dir_clamp);
        let st_clamped = mark_replies_read(&dir_clamp, &[]).unwrap();
        assert_eq!(st_clamped.read.get(clamp_id).copied(), Some(2));
        assert_eq!(load_replies(&dir_clamp).read.get(clamp_id).copied(), Some(2));
        assert_eq!(replies_view(&st_clamped).1, 0);

        let (st_v3, changed_v3) = merge_replies(
            &dir_clamp,
            vec![AuthorReply {
                id: clamp_id.into(),
                rev: 3,
                text: "v3".into(),
                replied_at_utc: "2026-12-26T03:00:00Z".into(),
            }],
        )
        .unwrap();
        assert!(changed_v3);
        let (view_v3, unread_v3) = replies_view(&st_v3);
        assert_eq!(unread_v3, 1);
        assert!(view_v3[0].unread);

        // Also verify direct merge_replies clamps stale read[id] = 99 to prior known rev = 2 before applying rev = 3.
        seed_over_read(&dir_clamp);
        let (st_v3_direct, changed_direct) = merge_replies(
            &dir_clamp,
            vec![AuthorReply {
                id: clamp_id.into(),
                rev: 3,
                text: "v3".into(),
                replied_at_utc: "2026-12-26T03:00:00Z".into(),
            }],
        )
        .unwrap();
        assert!(changed_direct);
        assert_eq!(st_v3_direct.read.get(clamp_id).copied(), Some(2));
        let (view_direct, unread_direct) = replies_view(&st_v3_direct);
        assert_eq!(unread_direct, 1);
        assert!(view_direct[0].unread);
        fs::remove_dir_all(&dir_clamp).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalize_reply_text_rejects_control_chars_and_keeps_newlines_and_tabs() {
        assert_eq!(
            normalize_reply_text("第一行\r\n第二行\t缩进\r第三行"),
            Some("第一行\n第二行\t缩进\n第三行".to_string())
        );
        assert_eq!(
            normalize_reply_text("  \t前后空白\n\t正文  \r\n"),
            Some("前后空白\n\t正文".to_string())
        );
        for bad in [
            "a\0b",
            "a\x07b",
            "a\x08b",
            "\x0babc",
            "abc\x0c",
            "a\x1b[31mb",
            "a\x7fb",
            "a\u{0085}b",
            "a\u{009f}b",
            "a\u{2028}b",
            "\u{2028}abc",
            "a\u{2029}b",
            "abc\u{2029}",
            "a\u{202a}b",
            "a\u{202b}b",
            "a\u{202c}b",
            "a\u{202d}b",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{2067}b",
            "a\u{2068}b",
            "a\u{2069}b",
        ] {
            assert_eq!(normalize_reply_text(bad), None, "must reject {bad:?}");
        }

        let dir = temp_dir("replies-ctrl-text");
        let (st, changed) = merge_replies(
            &dir,
            vec![AuthorReply {
                id: "F20261226-0123abcd".into(),
                rev: 1,
                text: "bad\x1b[31mreply".into(),
                replied_at_utc: "2026-12-26T02:00:00Z".into(),
            }],
        )
        .unwrap();
        assert!(!changed);
        assert!(st.replies.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
