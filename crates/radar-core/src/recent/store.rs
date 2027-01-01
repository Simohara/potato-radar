//! The rows on disk (`recent.jsonl`), and filling in battles that have a replay but no row yet.
use super::{digest, log, Row, TierRoom};
use crate::live::replay;
use anyhow::Result;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// (arena JSON, results packet or None while the battle is not over) of a replay file.
pub type Reader<'a> = dyn Fn(&Path) -> Result<(Value, Option<Value>)> + 'a;

/// Derived cache of skipped replay stamps beside `recent.jsonl`.
const TRIED_FILE: &str = "recent-tried.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct FileStamp(u64, u64, u32);

type TestStamp = (FileStamp, (Option<FileStamp>, Option<FileStamp>));

#[derive(serde::Serialize, serde::Deserialize)]
struct TriedDisk {
    // Older skip lists may include failed writes to seen.jsonl. Retry those once on upgrade.
    #[serde(default)]
    retryable_writes: bool,
    columns: String,
    entries: HashMap<PathBuf, FileStamp>,
    #[serde(default)]
    test_entries: HashMap<PathBuf, TestStamp>,
}

fn to_file_stamp((len, time): (u64, SystemTime)) -> Option<FileStamp> {
    let d = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(FileStamp(len, d.as_secs(), d.subsec_nanos()))
}

fn replay_stamp(path: &Path) -> Option<FileStamp> {
    file_stamp(path).and_then(to_file_stamp)
}

fn load_tried(recent_path: &Path) -> (HashMap<PathBuf, FileStamp>, HashMap<PathBuf, TestStamp>) {
    let path = recent_path.with_file_name(TRIED_FILE);
    if !crate::own::file(&path) {
        return (HashMap::new(), HashMap::new());
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return (HashMap::new(), HashMap::new());
    };
    let Ok(disk) = serde_json::from_slice::<TriedDisk>(&bytes) else {
        return (HashMap::new(), HashMap::new());
    };
    if !disk.retryable_writes || disk.columns != digest::columns_fingerprint() {
        return (HashMap::new(), HashMap::new());
    }
    (disk.entries, disk.test_entries)
}

pub struct Store {
    path: PathBuf,
    rows: Vec<Row>,
    unsaved: usize,
    retry_read: bool,
    /// Replays that gave no row, as they were (size, written): decrypting one again only helps once the game rewrites it.
    tried: HashMap<PathBuf, FileStamp>,
    /// Replays skipped as test ships, keyed with `(replay_stamp, (ships_extra_stamp, ships_testing_stamp))` so updating either file retries them.
    tried_test: HashMap<PathBuf, TestStamp>,
    /// A log is read again when the file changes or the recording account becomes known.
    log_seen: HashMap<String, (LogStamp, Option<i64>)>,
    progress: Arc<Progress>,
    /// Every replay read here also goes into this table; one it lacks is read for that alone.
    seen: Option<Arc<crate::seen::Table>>,
    /// Suppress expensive seen-only decodes while an earlier write is still blocked.
    seen_blocked: bool,
    /// The entity definitions (`live::Defs::load`): with them a Lesta battle tells the seen table some enemies' damage.
    defs: Option<PathBuf>,
    /// Stands in for `unread-before.txt` while that has nothing readable (`held`).
    held: Arc<Mutex<Option<String>>>,
}

/// Prefer the confirmed row. Legacy rows can instead be anchored by the log's own player.
fn matches_recorder(logs: &Path, id: &str, confirmed: Option<i64>, recorder: Option<i64>, player: Option<&str>) -> Result<bool> {
    if let Some(owner) = confirmed {
        return Ok(recorder.is_none_or(|a| a == owner));
    }
    let path = logs.join(format!("{id}.jsonl"));
    if crate::own::absent(&path) && crate::own::absent(&path.with_extension("pack")) {
        return Ok(true);
    }
    let Some(head) = crate::history::try_read_head(logs, id)? else { return Ok(true) };
    let (owner, _, name) = crate::history::battle_owner(&head["battle"]);
    if let Some((expected, actual)) = owner.zip(recorder) {
        return Ok(expected == actual);
    }
    Ok(name.as_deref().zip(player).is_none_or(|(a, b)| a == b))
}

/// How far the running sync is, readable without the store's lock: replays opened so far, and to open.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

impl Store {
    /// The rows in `path`; lines that do not parse are skipped, no file is no rows.
    pub fn open(path: PathBuf) -> Self {
        let rows = Self::read(&path);
        let (tried, tried_test) = load_tried(&path);
        Self {
            path,
            retry_read: rows.is_err(),
            rows: rows.unwrap_or_default(),
            unsaved: 0,
            tried,
            tried_test,
            log_seen: HashMap::new(),
            progress: Arc::default(),
            seen: None,
            seen_blocked: false,
            defs: None,
            held: Arc::default(),
        }
    }

    fn save_tried(&self) {
        let path = self.path.with_file_name(TRIED_FILE);
        if !crate::own::absent(&path) && !crate::own::file(&path) {
            return;
        }
        let disk = TriedDisk {
            retryable_writes: true,
            columns: digest::columns_fingerprint(),
            entries: self.tried.clone(),
            test_entries: self.tried_test.clone(),
        };
        match serde_json::to_string(&disk).map_err(std::io::Error::from).and_then(|text| crate::cache::replace(&path, text)) {
            Ok(()) => {}
            Err(e) => eprintln!("跳过录像缓存保存失败: {e}"),
        }
    }

    pub fn with_defs(mut self, defs: PathBuf) -> Self {
        self.defs = Some(defs);
        self
    }

    pub fn with_seen(mut self, seen: Arc<crate::seen::Table>) -> Self {
        self.seen = Some(seen);
        self
    }

    /// While `unread-before.txt` cannot be read, replays from before the moment in here stay out: the start of an import.
    /// To keep beside the store, as `progress`: it is set without waiting for a sync.
    pub fn held(&self) -> Arc<Mutex<Option<String>>> {
        self.held.clone()
    }

    pub fn seen_table(&self) -> Option<Arc<crate::seen::Table>> {
        self.seen.clone()
    }

    fn read(path: &Path) -> Result<Vec<Row>> {
        let bytes = match std::fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result?,
        };
        Ok(bytes
            .split(|b| *b == b'\n')
            .filter_map(|l| serde_json::from_slice::<Row>(l).ok())
            .filter(|r| crate::history::is_id(&r.id))
            .collect())
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The progress of this store's syncs, to keep beside it.
    pub fn progress(&self) -> Arc<Progress> {
        self.progress.clone()
    }

    /// Adds a row for every finished replay in `replay_dirs` (and their subfolders) that has none yet, with what the log of
    /// the same name in `log_dir` adds. Returns how many were added.
    pub fn sync(&mut self, replay_dirs: &[PathBuf], log_dir: &Path) -> Result<usize> {
        self.sync_since(replay_dirs, log_dir, None)
    }

    /// `sync` restricted to replays whose `replay_id` is at or after `since` (when `Some`), in addition to any
    /// `unread-before.txt` lower bound on disk.
    pub fn sync_since(&mut self, replay_dirs: &[PathBuf], log_dir: &Path, since: Option<&str>) -> Result<usize> {
        self.sync_sighted_since(replay_dirs, log_dir, since, crate::live::lesta::add_sighted)
    }

    #[cfg(test)]
    fn sync_sighted(&mut self, replay_dirs: &[PathBuf], log_dir: &Path, add_sighted: impl Fn(&Path, &Value, &[u8], &mut Value)) -> Result<usize> {
        self.sync_sighted_since(replay_dirs, log_dir, None, add_sighted)
    }

    fn sync_sighted_since(&mut self, replay_dirs: &[PathBuf], log_dir: &Path, since: Option<&str>, add_sighted: impl Fn(&Path, &Value, &[u8], &mut Value)) -> Result<usize> {
        let defs = self.defs.clone();
        let seen = self.seen.clone();
        self.sync_with_since(replay_dirs, log_dir, since, &|p| {
            let need_sighted = seen.as_ref().is_some_and(|s| {
                p.file_name().and_then(|n| n.to_str()).and_then(replay_id).is_some_and(|id| !s.has(id))
            });
            read_replay(p, defs.as_deref().filter(|_| need_sighted), &add_sighted)
        })
    }

    /// `sync` with another way to read a replay.
    pub fn sync_with(&mut self, replay_dirs: &[PathBuf], log_dir: &Path, read: &Reader) -> Result<usize> {
        self.sync_with_since(replay_dirs, log_dir, None, read)
    }

    /// `sync_with` restricted to replays whose `replay_id` is at or after `since` (when `Some`), intersected with any
    /// `unread-before.txt` lower bound on disk.
    pub fn sync_with_since(&mut self, replay_dirs: &[PathBuf], log_dir: &Path, since: Option<&str>, read: &Reader) -> Result<usize> {
        // A temporarily locked file can hold battles whose replays have already expired.
        if self.retry_read {
            self.rows = Self::read(&self.path)?;
            self.retry_read = false;
        }
        // A busy cutoff can be newer than both an explicit import window and its marker.
        // Wait for the next sync instead of permanently admitting older battles.
        let before = self.path.parent().map_or(Ok(None), read_bound)?;
        let mut known: HashMap<_, _> = self.rows.iter()
            .map(|r| (r.id.clone(), r.account.filter(|_| !r.owner_inferred))).collect();
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let floor = match (before.as_deref(), since) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b).or(held.as_deref()),
        };
        let seen = self.seen.clone();
        let noted = |id: &str| seen.as_ref().is_none_or(|s| s.has(id));
        if self.seen_blocked {
            self.seen_blocked = seen.as_ref().is_some_and(|s| !s.can_append());
        }
        let mut files = Vec::new();
        for dir in replay_dirs {
            replays(dir, &mut files);
        }
        let existing: HashSet<&PathBuf> = files.iter().collect();
        // Only collisions need an extra allocation. Defer header reads until a row needs backfilling.
        let mut replay_by_id = HashMap::<&str, &Path>::new();
        let mut copies = HashMap::<&str, Vec<&Path>>::new();
        for file in &files {
            if let Some(id) = file.file_name().and_then(|n| n.to_str()).and_then(replay_id) {
                let first = *replay_by_id.entry(id).or_insert(file);
                if first != file.as_path() {
                    copies.entry(id).or_default().push(file);
                }
            }
        }
        let extra_path = self.path.with_file_name("ships-extra.json");
        let catalog_stamp = (replay_stamp(&extra_path), replay_stamp(&self.path.with_file_name("ships-testing.json")));
        // only the replays to open count, so a sync with nothing new shows 0 / 0 rather than 0 / every replay
        let todo: Vec<(PathBuf, FileStamp)> = files
            .iter()
            .filter(|f| f.file_name().and_then(|n| n.to_str()).and_then(replay_id)
                .is_some_and(|id| read_now(id, floor) && (!known.contains_key(id) || (!self.seen_blocked && !noted(id)))))
            .filter_map(|f| {
                let now = replay_stamp(f)?;
                (self.tried.get(f) != Some(&now) && self.tried_test.get(f) != Some(&(now, catalog_stamp))).then(|| (f.clone(), now))
            })
            .collect();
        self.progress.done.store(0, Ordering::Relaxed);
        self.progress.total.store(todo.len(), Ordering::Relaxed);
        // a battle the player sails in a test ship is neither a row nor seen (`Catalog::plays_test_ship`)
        let catalog = crate::ships::Catalog::load_for(Some(extra_path), false);
        let mut tried_dirty = false;
        for (file, now) in todo {
            let id = file.file_name().and_then(|n| n.to_str()).and_then(replay_id).unwrap_or_default();
            if !crate::history::is_id(id) {
                self.progress.done.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            // the same battle can sit in two folders
            let has_row = known.contains_key(id);
            if has_row && (self.seen_blocked || noted(id)) {
                tried_dirty |= self.tried.remove(&file).is_some();
                tried_dirty |= self.tried_test.remove(&file).is_some();
                self.progress.done.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let (arena, results) = match read(&file) {
                Err(e) => {
                    self.progress.done.fetch_add(1, Ordering::Relaxed);
                    if !transient_io(&e) {
                        tried_dirty |= self.tried.insert(file, now) != Some(now);
                    }
                    continue;
                }
                Ok((_, None)) => {
                    self.progress.done.fetch_add(1, Ordering::Relaxed);
                    tried_dirty |= self.tried.insert(file, now) != Some(now);
                    continue;
                }
                Ok((arena, Some(_))) if catalog.plays_test_ship(&arena) => {
                    self.progress.done.fetch_add(1, Ordering::Relaxed);
                    let stamp = (now, catalog_stamp);
                    tried_dirty |= self.tried_test.insert(file, stamp) != Some(stamp);
                    continue;
                }
                Ok((arena, Some(results))) => (arena, results),
            };
            // The startup mode recheck runs before this sync. A different recorder's training
            // battle at the same second must not mark our random battle as non-random in seen.
            let owner = known.get(id).copied().flatten();
            let multiple = copies.contains_key(id);
            if has_row || multiple || !crate::arena::random_json(&arena) {
                let raw = &results["accountDBID"];
                let recorder = raw.as_i64().or_else(|| raw.as_str()?.parse().ok()).filter(|&a| a > 0);
                match matches_recorder(log_dir, id, owner, recorder, arena["playerName"].as_str()) {
                    Ok(true) => {}
                    Ok(false) => {
                        tried_dirty |= self.tried.insert(file, now) != Some(now);
                        self.progress.done.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    Err(_) => {
                        // A locked log can still confirm this replay on the next sync.
                        self.progress.done.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                }
            }
            let noted = seen.as_ref().map_or(Ok(true), |s| s.try_record(&arena, &results, id));
            self.seen_blocked |= noted.is_err();
            let digested = if has_row {
                None
            } else {
                digest::row(&arena, &results, id).map(|mut row| {
                    if row.mode != "clan" {
                        row.room = digest::room_from_results(&results, |sid| catalog.tier(sid)).or_else(|| {
                            crate::history::first_battle(log_dir, id).and_then(|b| log::room_from_battle(&b, row.account.unwrap_or(0)))
                        });
                    }
                    row
                })
            };
            self.progress.done.fetch_add(1, Ordering::Relaxed);
            if digested.is_none() && noted.is_ok_and(|recorded| !has_row || !recorded) {
                tried_dirty |= self.tried.insert(file, now) != Some(now);
            } else {
                tried_dirty |= self.tried.remove(&file).is_some();
                tried_dirty |= self.tried_test.remove(&file).is_some();
            }
            let Some(row) = digested else { continue };
            known.insert(row.id.clone(), row.account);
            self.rows.push(row);
            self.unsaved += 1;
        }
        if !replay_dirs.is_empty() {
            let before_t = self.tried.len();
            self.tried.retain(|p, _| !replay_dirs.iter().any(|d| p.starts_with(d)) || existing.contains(p));
            let before_tt = self.tried_test.len();
            self.tried_test.retain(|p, _| !replay_dirs.iter().any(|d| p.starts_with(d)) || existing.contains(p));
            if self.tried.len() != before_t || self.tried_test.len() != before_tt {
                tried_dirty = true;
            }
        }
        if tried_dirty {
            self.save_tried();
        }
        let mut reread = false;
        // A previous version could have saved a teammate's personal marks for a guessed owner.
        for row in self.rows.iter_mut().filter(|r| r.owner_inferred) {
            if row.log.blame || row.log.spared.is_some() || row.log.mistakes.is_some() {
                (row.log.blame, row.log.spared, row.log.mistakes) = (false, None, None);
                reread = true;
            }
        }
        // Prefer the log's own account over a recording that merely shares its timestamp;
        // rows with neither fall back to the most recent battle's account.
        let confirm = |row: &mut Row, account: Option<i64>| {
            if let Some(id) = account.filter(|_| row.account.is_none() || row.owner_inferred) {
                if row.owner_inferred {
                    row.region = None;
                    row.name = None;
                    row.owner_inferred = false;
                }
                row.account = Some(id);
                return true;
            }
            false
        };
        // Same-second files can be copies or different players' battles. For multiple files
        // require a readable, identical recorder on every header, once per sync for both passes.
        let mut checked = HashMap::new();
        let mut header = |id: &str| {
            let (&id, &path) = replay_by_id.get_key_value(id)?;
            let Some(others) = copies.get(id) else { return replay::header_info(path) };
            checked.entry(id).or_insert_with(|| {
                let (account, name) = replay::header_info(path)?;
                let owner = account?;
                // A local log can identify a different player, or still be locked by the game.
                if !matches_recorder(log_dir, id, None, account, name.as_deref()).ok()? {
                    return None;
                }
                others.iter().all(|p| replay::owner_account(p) == Some(owner)).then_some((account, name))
            }).clone()
        };
        let mut filled_any = false;
        for row in self.rows.iter_mut().filter(|r| r.owner_inferred || r.account.is_none() || r.region.is_none() || r.name.is_none()) {
            if let Some(battle) = crate::history::first_battle(log_dir, &row.id) {
                let (acc, reg, name) = crate::history::battle_owner(&battle);
                if row.owner_inferred || row.account.zip(acc).is_none_or(|(a, b)| a == b) {
                    filled_any |= confirm(row, acc);
                    if row.region.is_none() && reg.is_some() {
                        row.region = reg;
                        filled_any = true;
                    }
                    if row.name.is_none() && name.is_some() {
                        row.name = name;
                        filled_any = true;
                    }
                }
            }
            if let Some((acc, name)) = header(&row.id) {
                if row.owner_inferred || row.account.zip(acc).is_none_or(|(a, b)| a == b) {
                    filled_any |= confirm(row, acc);
                    if row.name.is_none() && name.is_some() {
                        row.name = name;
                        filled_any = true;
                    }
                }
            }
            if row.region.is_none() {
                if let Some(reg) = row.account.and_then(crate::game::Region::from_account) {
                    row.region = Some(reg);
                    filled_any = true;
                }
            }
        }
        if let Some((acc, reg, name)) = self
            .rows
            .iter()
            .filter(|r| r.account.is_some() && !r.owner_inferred)
            .max_by(|a, b| a.id.cmp(&b.id))
            .map(|r| (r.account, r.region.or_else(|| r.account.and_then(crate::game::Region::from_account)), r.name.clone()))
        {
            for row in self.rows.iter_mut().filter(|r| r.account.is_none()) {
                row.account = acc;
                row.owner_inferred = true;
                if row.region.is_none() {
                    row.region = reg;
                }
                if row.name.is_none() {
                    row.name = name.clone();
                }
                filled_any = true;
            }
        }
        // New and existing rows share this read, after the owner has been resolved.
        // A Windows directory listing already carries sizes and write times. For long histories,
        // use one snapshot per sync instead of probing up to two paths per battle on every poll.
        let stamps = (self.rows.len() >= 64).then(|| log_stamps(log_dir)).flatten();
        for row in &mut self.rows {
            if !crate::history::is_id(&row.id) {
                continue;
            }
            // Old rows without 开局预判 can still use their margin if the log is gone.
            if row.log.with.is_some() && row.log.pre.is_none() && row.log.margin.is_some() {
                row.log.pre = row.log.margin;
                reread = true;
            }
            let account = row.account.filter(|_| !row.owner_inferred);
            let stamp = match &stamps {
                Some(index) => index.get(&row.id).cloned(),
                None => log_stamp(log_dir, &row.id),
            };
            let Some(stamp) = stamp else { continue };
            let stamp = (stamp, account);
            if self.log_seen.get(&row.id) == Some(&stamp) {
                continue;
            }
            let jsonl = log_dir.join(format!("{}.jsonl", row.id));
            let Ok(mut fresh) = log::try_facts(&jsonl, account.unwrap_or(0)) else { continue };
            self.log_seen.insert(row.id.clone(), stamp);
            if fresh == super::Log::default() {
                continue;
            }
            if fresh.with.is_some() && fresh.pre.is_none() {
                fresh.pre = fresh.margin;
            }
            if account.is_none() {
                fresh.blame = row.log.blame;
                fresh.spared = row.log.spared;
            }
            // a log that lost its settled frame does not unmake what it once told
            fresh.mistakes = fresh.mistakes.or(row.log.mistakes).filter(|_| !row.owner_inferred);
            if fresh != row.log {
                row.log = fresh;
                reread = true;
            }
        }
        // Backfill room-tier spread for existing non-clan rows from live-log or unencrypted replay header.
        for row in self.rows.iter_mut().filter(|r| r.room.is_none() && r.mode != "clan" && crate::history::is_id(&r.id)) {
            let room = crate::history::first_battle(log_dir, &row.id)
                .and_then(|b| log::room_from_battle(&b, row.account.unwrap_or(0)))
                .or_else(|| {
                    let path = replay_by_id.get(row.id.as_str())?;
                    if copies.contains_key(row.id.as_str()) && header(&row.id)?.0 != row.account {
                        return None;
                    }
                    room_from_arena(&replay::header_arena(path)?, |sid| catalog.tier(sid))
                });
            if let Some(room) = room {
                row.room = Some(room);
                filled_any = true;
            }
        }
        let before = self.rows.len();
        self.rows.retain(|r| matches!(r.mode.as_str(), "ranked" | "clan") || r.mode == "pvp" && !seen.as_ref().is_some_and(|s| s.not_random(&r.id)));
        if self.rows.len() < before {
            let backup = self.path.with_file_name("recent.jsonl.before-modes");
            if crate::own::file(&self.path) && crate::own::absent(&backup) {
                if let Err(e) = std::fs::read(&self.path).and_then(|bytes| crate::cache::replace(&backup, bytes)) {
                    eprintln!("备份 recent.jsonl 失败: {e}");
                }
            }
        }
        if self.unsaved > 0 || reread || filled_any || self.rows.len() < before {
            self.save()?;
        }
        Ok(std::mem::take(&mut self.unsaved))
    }

    /// Gives row `id` what a log written after it says (the replay import), and saves. False when there is no such row.
    pub fn set_log(&mut self, id: &str, log: super::Log) -> Result<bool> {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else { return Ok(false) };
        row.log = log;
        self.save()?;
        Ok(true)
    }

    /// Returns the ids added.
    pub fn merge(&mut self, rows: Vec<Row>) -> Result<Vec<String>> {
        if self.retry_read {
            self.rows = Self::read(&self.path)?;
            self.retry_read = false;
        }
        let mut known: HashSet<String> = self.rows.iter().map(|r| r.id.clone()).collect();
        let new: Vec<Row> = rows.into_iter().filter(|r| crate::history::is_id(&r.id) && known.insert(r.id.clone())).collect();
        let ids: Vec<String> = new.iter().map(|r| r.id.clone()).collect();
        if !new.is_empty() || self.unsaved > 0 {
            self.rows.extend(new);
            // Failed imports can be retried from the zip. Do not let a later, unrelated replay sync
            // silently publish those rows. Keep any unsaved rows from the sync itself.
            if let Err(e) = self.save() {
                let added: HashSet<_> = ids.iter().map(String::as_str).collect();
                self.rows.retain(|r| !added.contains(r.id.as_str()));
                return Err(e);
            }
            self.unsaved = 0;
        }
        Ok(ids)
    }

    fn save(&mut self) -> Result<()> {
        self.rows.sort_by(|a, b| a.id.cmp(&b.id));
        let mut text = String::new();
        for row in &self.rows {
            text += &serde_json::to_string(row)?;
            text.push('\n');
        }
        // a reader never sees half a file: write it whole beside, then swap
        crate::cache::replace(&self.path, text)?;
        Ok(())
    }
}

fn room_from_arena(arena: &Value, tier_of: impl Fn(&str) -> Option<u8>) -> Option<TierRoom> {
    let vehicles = arena["vehicles"].as_array()?;
    let mut my_tier = None;
    let mut all = Vec::new();
    let mut enemies = Vec::new();
    for v in vehicles {
        let Some(ship_id) = v["shipId"].as_str().map(str::to_owned).or_else(|| v["shipId"].as_u64().map(|n| n.to_string())) else { continue };
        let Some(t) = tier_of(&ship_id).filter(|&t| t > 0) else { continue };
        all.push(t);
        match v["relation"].as_i64() {
            Some(0) => my_tier = Some(t),
            Some(2) => enemies.push(t),
            _ => {}
        }
    }
    TierRoom::from_tiers(my_tier?, all, enemies)
}

fn read_replay(p: &Path, defs: Option<&Path>, add_sighted: impl Fn(&Path, &Value, &[u8], &mut Value)) -> Result<(Value, Option<Value>)> {
    replay::read(p).map(|(arena, stream)| {
        let mut results = replay::results(&stream);
        if let (Some(results), Some(defs), true) = (results.as_mut(), defs, crate::arena::random_json(&arena)) {
            add_sighted(defs, &arena, &stream, results);
        }
        (arena, results)
    })
}

type LogStamp = (PathBuf, u64, SystemTime);

fn log_stamp(dir: &Path, id: &str) -> Option<LogStamp> {
    ["jsonl", "pack"].into_iter().find_map(|ext| {
        let path = dir.join(format!("{id}.{ext}"));
        file_stamp(&path).map(|(len, time)| (path, len, time))
    })
}

/// Prefer a plain log while both copies exist. If enumeration is incomplete or a
/// link needs following, fall back to the same per-file checks as a short history.
fn log_stamps(dir: &Path) -> Option<HashMap<String, LogStamp>> {
    let mut stamps = HashMap::new();
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let Some((id, ext)) = name.to_str().and_then(|s| s.rsplit_once('.')) else { continue };
        if !crate::history::is_id(id) || !(ext.eq_ignore_ascii_case("jsonl") || ext.eq_ignore_ascii_case("pack")) {
            continue;
        }
        if ext.eq_ignore_ascii_case("pack") && stamps.contains_key(id) {
            continue;
        }
        let meta = entry.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        stamps.insert(id.to_owned(), (entry.path(), meta.len(), meta.modified().ok()?));
    }
    Some(stamps)
}

/// File `(size, mtime)` for change detection.
fn file_stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let m = path.metadata().ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// Whether `err` wraps a transient OS I/O error (e.g. file locked by the game while flushing).
fn transient_io(err: &anyhow::Error) -> bool {
    err.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|io| {
        matches!(
            io.kind(),
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted | std::io::ErrorKind::TimedOut
        ) || matches!(io.raw_os_error(), Some(32 | 33))
    })
}

/// In the data folder: the moment (a `replay_id`) before which battles are left unread: the first start, then the start
/// of what 导入录像 took in (user, 2026-12-17: "默认不加载历史只有在设置里点击导入最近30天的录像才会"). No file: every
/// replay is read, as for whoever had the program before and has not imported since.
pub const UNREAD_BEFORE: &str = "unread-before.txt";

/// One read-compare-write of it at a time. In this process only, as `cache::FILES`: `serve` alone writes it, and its
/// `serve.lock` lets one run per data folder.
static UNREAD: Mutex<()> = Mutex::new(());

/// The moment `text`, what `unread-before.txt` holds, starts with; None when it is damaged: no `replay_id`, or no date.
fn bound(text: &str) -> Option<&str> {
    // there and back: parsing alone takes a 31 February
    replay_id(text.trim()).filter(|id| crate::history::parse_battle_time(id).and_then(crate::history::format_battle_time).as_deref() == Some(*id))
}

fn read_bound(data: &Path) -> std::io::Result<Option<String>> {
    let path = data.join(UNREAD_BEFORE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(bound(&text).map(str::to_owned)),
        // A directory here can have prevented a legacy install's first import from starting.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound || crate::own::dir(&path) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The moment before which the replays of `data` are left unread.
pub fn unread_before(data: &Path) -> Option<String> {
    read_bound(data).ok().flatten()
}

/// The unread cutoff when the user has not yet clicked 「导入录像」 (for `/recent`'s bold prompt).
pub fn unread_prompt(data: &Path) -> Option<String> {
    let text = std::fs::read_to_string(data.join(UNREAD_BEFORE)).ok()?;
    let mut lines = text.trim().lines();
    let id = replay_id(lines.next()?.trim())?;
    lines.all(|l| l.trim() != "imported").then(|| id.to_owned())
}

/// Moves `unread-before.txt` earlier to `cutoff_id` (never forward) and marks it as imported so `/recent` stops nudging
/// the user while subsequent syncs still ignore replays older than `cutoff_id`. Absent file (an install from before
/// there was one): written, or only the import itself would be bounded. Non-plain file (link/junction/folder), or one that
/// cannot be read now (it may hold an earlier moment): refused without touching it.
pub fn move_unread_earlier(data: &Path, cutoff_id: &str) -> std::io::Result<()> {
    let _one = UNREAD.lock().unwrap_or_else(|e| e.into_inner());
    let path = data.join(UNREAD_BEFORE);
    if !crate::own::absent(&path) && !crate::own::file(&path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a file of the radar's own", path.display()),
        ));
    }
    let existing = match std::fs::read(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => String::from_utf8_lossy(&read?).into_owned(),
    };
    let floor = bound(&existing).filter(|cur| *cur <= cutoff_id).unwrap_or(cutoff_id);
    let text = format!("{floor}\nimported");
    // already so: a file that can only be read is no reason to refuse
    if existing == text {
        return Ok(());
    }
    crate::cache::replace(&path, text)
}

/// Whether the battle of replay `id` is read, under `unread_before`.
pub fn read_now(id: &str, before: Option<&str>) -> bool {
    before.is_none_or(|b| id >= b)
}

/// At the first start (no rows in `data` yet): from now on only.
pub fn start_unread(data: &Path, now: &str) -> std::io::Result<()> {
    let _one = UNREAD.lock().unwrap_or_else(|e| e.into_inner());
    let path = data.join(UNREAD_BEFORE);
    if !crate::own::absent(&data.join("recent.jsonl")) || !crate::own::absent(&path) {
        return Ok(());
    }
    crate::cache::replace(&path, now)
}

/// `yyyymmdd_hhmmss`, the start of a replay's file name.
pub fn replay_id(name: &str) -> Option<&str> {
    let id = name.get(..15)?;
    id.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'_' } else { b.is_ascii_digit() }).then_some(id)
}

/// Every replay (`.wowsreplay`, Lesta's `.korablireplay`) in `dir` and below, but the one the game is still writing.
pub fn replays(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        if ft.is_dir() {
            replays(&path, out);
        } else if ft.is_file() && replay::is_replay(&path) && path.file_stem().is_some_and(|n| n != "temp") {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recent::digest::tests::{arena, packet, player};
    use anyhow::bail;
    use std::cell::Cell;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("potato-radar-recent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn confirming_the_owner_rechecks_the_same_log_without_a_restart() {
        let dir = temp("owner-change");
        let path = dir.join("recent.jsonl");
        let (me, mate) = (500_000_901, 676_290_578);
        let id = "20261219_200000";
        let mut row = digest::row(&arena("15,11,0,1"), &packet(1, 1, vec![player(1, 0, 0, true, 700.0)]), id).unwrap();
        (row.account, row.owner_inferred) = (Some(mate), true);
        row.log.blame = true; // saved by an older version for the teammate
        row.log.spared = Some(super::super::BlameSpared { by: 9, potential: 500. });
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
        let frame = serde_json::json!({"live":{"sec":700, "p":0.20, "players":[
            {"account":me, "blame":null, "spared":{"by":2,"potential":700.0}}, {"account":mate, "blame":[400.0,30000.0]}
        ]}});
        let log = dir.join(format!("{id}.jsonl"));
        std::fs::write(&log, format!("{{\"battle\":{{\"mode\":\"pvp\",\"win\":{{\"margin\":0.55}}}}}}\n{frame}\n")).unwrap();
        let mut store = Store::open(path.clone());
        let sync = |s: &mut Store| s.sync_with(std::slice::from_ref(&dir), &dir, &|_| bail!("row already exists")).unwrap();
        sync(&mut store);
        let guess = &store.rows()[0];
        assert!(guess.owner_inferred && !guess.log.blame && guess.log.spared.is_none());
        assert_eq!(guess.log.margin, Some(0.55));
        assert!(log::facts(&log, mate).blame);
        let mut replay = vec![0x12, 0x32, 0x34, 0x11];
        replay.extend_from_slice(&3u32.to_le_bytes());
        for block in [&br#"{"playerName":"me"}"#[..], b"{}", b"500000901.12345"] {
            replay.extend_from_slice(&(block.len() as u32).to_le_bytes());
            replay.extend_from_slice(block);
        }
        std::fs::write(dir.join(format!("{id}_x.wowsreplay")), replay).unwrap();
        sync(&mut store);
        let confirmed = &store.rows()[0];
        assert_eq!((confirmed.account, confirmed.owner_inferred), (Some(me), false));
        assert_eq!(confirmed.log, log::facts(&log, me));
        assert_eq!(confirmed.log.spared.unwrap().by, 2);
        sync(&mut store);
        assert_eq!(Store::open(path).rows(), store.rows());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_log_is_retried_without_waiting_for_the_file_to_change() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("retry-log");
        let path = dir.join("recent.jsonl");
        let (new, old) = ("20261212_031000", "20261212_041000");
        let results = || packet(1, 0, vec![player(1, 0, 0, true, 700.0)]);
        let mut row = digest::row(&arena("15,11,0,1"), &results(), old).unwrap();
        row.log.margin = Some(0.43);
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
        std::fs::write(dir.join(format!("{new}_x.wowsreplay")), "done").unwrap();
        let log = dir.join(format!("{new}.jsonl"));
        let pack = dir.join(format!("{old}.pack"));
        let text = b"{\"battle\":{\"mode\":\"pvp\",\"win\":{\"margin\":0.61}}}\n";
        std::fs::write(&log, text).unwrap();
        std::fs::write(&pack, crate::log_pack::pack(text).unwrap()).unwrap();
        // The .jsonl is authoritative even while it is locked and a stale pack exists beside it.
        std::fs::write(log.with_extension("pack"), crate::log_pack::pack(b"{\"win\":{\"margin\":0.1}}\n").unwrap()).unwrap();
        let hold = |p| std::fs::File::options().read(true).share_mode(0).open(p).unwrap();
        let locks = (hold(&log), hold(&pack));
        let mut store = Store::open(path.clone());
        let sync = |s: &mut Store| s.sync_with(std::slice::from_ref(&dir), &dir, &|_| Ok((arena("15,11,0,1"), Some(results())))).unwrap();
        assert_eq!(sync(&mut store), 1);
        assert_eq!(store.rows()[0].log.margin, None);
        assert_eq!(store.rows()[1].log.margin, Some(0.43));
        assert!(store.log_seen.is_empty());
        drop(locks);
        assert_eq!(sync(&mut store), 0);
        assert_eq!(store.log_seen.len(), 2);
        assert!(store.rows().iter().all(|r| r.log.margin == Some(0.61)));
        assert_eq!(Store::open(path).rows(), store.rows());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn large_history_picks_up_new_appended_and_packed_logs() {
        let dir = temp("stamp-index");
        let id = "20261212_010000";
        let mut store = Store::open(dir.join("recent.jsonl"));
        let mut base = digest::row(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.0)]), id).unwrap();
        base.room = Some(TierRoom { my: 9, min: 9, top: 10, higher: 1 });
        let rows = (0..100).map(|n| Row { id: format!("20261212_01{:02}{:02}", n / 60, n % 60), ..base.clone() }).collect();
        store.merge(rows).unwrap();
        let plain = dir.join(format!("{id}.jsonl"));
        let packed = plain.with_extension("pack");
        let head = b"{\"battle\":{\"win\":{\"margin\":0.6}}}\n";
        std::fs::write(&packed, crate::log_pack::pack(head).unwrap()).unwrap();
        let mut sync = || {
            store.sync(&[], &dir).unwrap();
            let row = &store.rows()[0];
            assert_eq!(row.id, id);
            (row.log.margin, row.log.p5)
        };
        assert_eq!(sync(), (Some(0.6), None));
        std::fs::write(&plain, b"{\"battle\":{\"win\":{\"margin\":0.4}}}\n").unwrap();
        assert_eq!(sync(), (Some(0.4), None));
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&plain).unwrap().write_all(b"{\"live\":{\"sec\":300,\"p\":0.7}}\n").unwrap();
        assert_eq!(sync(), (Some(0.4), Some(0.7)));
        std::fs::remove_file(&plain).unwrap();
        assert_eq!(sync(), (Some(0.6), None));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn retry_reading_the_store_before_merging_new_replays() {
        let dir = temp("locked");
        let path = dir.join("recent.jsonl");
        std::fs::create_dir(&path).unwrap();
        let mut store = Store::open(path.clone());
        let read = |_: &Path| Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))));
        let dirs = std::slice::from_ref(&dir);
        assert!(store.sync_with(dirs, &dir, &read).is_err());
        std::fs::remove_dir(&path).unwrap();
        let old = dir.join("20261212_031000_x.wowsreplay");
        std::fs::write(&old, "done").unwrap();
        Store::open(path.clone()).sync_with(dirs, &dir, &read).unwrap();
        std::fs::remove_file(old).unwrap();
        std::fs::write(dir.join("20261212_032000_x.wowsreplay"), "done").unwrap();
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(Store::open(path).rows().len(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn retry_rows_after_a_failed_save() {
        let dir = temp("retry");
        let path = dir.join("recent.jsonl");
        std::fs::write(dir.join("20261212_031000_x.wowsreplay"), "done").unwrap();
        let mut store = Store::open(path.clone());
        let mut sync = || store.sync_with(std::slice::from_ref(&dir), &dir, &|_| {
            Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        });
        std::fs::create_dir(&path).unwrap();
        assert!(sync().is_err());
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
        std::fs::remove_dir(&path).unwrap();
        assert_eq!(sync().unwrap(), 1);
        assert_eq!(Store::open(path).rows().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_backup_merge_keeps_only_the_replay_rows_for_retry() {
        let dir = temp("merge-retry");
        let path = dir.join("recent.jsonl");
        let mut store = Store::open(path.clone());
        std::fs::write(dir.join("20261212_031000_x.wowsreplay"), "done").unwrap();
        std::fs::create_dir(&path).unwrap();
        let read = |_: &Path| Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))));
        assert!(store.sync_with(std::slice::from_ref(&dir), &dir, &read).is_err());
        let pending = store.rows()[0].clone();
        let mut imported = pending.clone();
        imported.id = "20261211_010000".into(); // sorts before the pending row
        assert!(store.merge(vec![pending.clone(), imported.clone()]).is_err());
        assert_eq!(store.rows(), std::slice::from_ref(&pending));
        std::fs::remove_dir(&path).unwrap();
        assert_eq!(store.sync_with(&[], &dir, &read).unwrap(), 1);
        assert_eq!(Store::open(path.clone()).rows(), &[pending]);
        assert_eq!(store.merge(vec![imported]).unwrap(), ["20261211_010000"]);
        assert_eq!(Store::open(path).rows(), store.rows());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rows_are_added_once_and_unfinished_replays_wait_for_a_change() {
        let dir = temp("store");
        let (a, b, logs) = (dir.join("a"), dir.join("b"), dir.join("live-log"));
        for d in [&a, &b.join("15.11"), &logs] {
            std::fs::create_dir_all(d).unwrap();
        }
        // the file's content tells the fake reader what the replay holds
        std::fs::write(a.join("20261212_025530_PASC507-Indianapolis_46_Estuary.wowsreplay"), "done").unwrap();
        std::fs::write(b.join("15.11").join("20261212_025530_PASC507-Indianapolis_46_Estuary.wowsreplay"), "done").unwrap(); // the same one
        std::fs::write(b.join("20261211_200000_x.wowsreplay"), "done").unwrap();
        std::fs::write(b.join("20261212_031000_x.wowsreplay"), "running").unwrap();
        std::fs::write(b.join("20261212_040000_x.wowsreplay"), "broken").unwrap();
        std::fs::write(b.join("temp.wowsreplay"), "done").unwrap();
        std::fs::write(b.join("not-a-replay_000.wowsreplay"), "done").unwrap();
        std::fs::write(logs.join("20261212_025530.jsonl"), "{\"battle\":{\"win\":{\"margin\":0.6}}}\n").unwrap();
        let path = dir.join("recent.jsonl");
        let mut store = Store::open(path.clone());
        let progress = store.progress();
        let counts = || (progress.done.load(Ordering::Relaxed), progress.total.load(Ordering::Relaxed));
        let reads = Cell::new(0);
        let read = |p: &Path| -> Result<(Value, Option<Value>)> {
            let (done, total) = counts();
            assert!(done < total, "{done} / {total} while reading");
            reads.set(reads.get() + 1);
            match std::fs::read_to_string(p)?.as_str() {
                "done" => Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)])))),
                "running" => Ok((arena("15,11,0,1"), None)),
                _ => bail!("broken"),
            }
        };
        assert_eq!(store.sync_with(&[a.clone(), b.clone()], &logs, &read).unwrap(), 2);
        assert_eq!(reads.get(), 4);
        // the second copy of the same battle counts as looked at, though it is not opened
        assert_eq!(counts(), (5, 5));
        let ids: Vec<_> = store.rows().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["20261211_200000", "20261212_025530"]);
        assert_eq!(store.rows()[1].log.margin, Some(0.6));

        // nothing new: no reads, nothing written
        let written = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(store.sync_with(&[a.clone(), b.clone()], &logs, &read).unwrap(), 0);
        assert_eq!(reads.get(), 4);
        assert_eq!(counts(), (0, 0));
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), written);

        // a row an older version stored without 开局预判 reads its log once more; the margin stands in for a log
        // without frames before 2:00
        let old = crate::recent::Log { margin: Some(0.6), with: Some(0.5), ..Default::default() };
        store.set_log("20261212_025530", old.clone()).unwrap();
        store.set_log("20261211_200000", old).unwrap();
        std::fs::write(logs.join("20261212_025530.jsonl"), "{\"battle\":{\"win\":{\"margin\":0.6}}}\n{\"live\":{\"sec\":50,\"p\":0.3,\"own\":{\"with\":0.5}}}\n").unwrap();
        assert_eq!(store.sync_with(&[a.clone(), b.clone()], &logs, &read).unwrap(), 0);
        assert_eq!(store.rows().iter().map(|r| r.log.pre).collect::<Vec<_>>(), [Some(0.6), Some(0.3)]);
        assert_eq!(Store::open(path.clone()).rows()[1].log.pre, Some(0.3));

        // the battle ends: the replay changes and is read again
        std::fs::write(b.join("20261212_031000_x.wowsreplay"), "done").unwrap();
        assert_eq!(store.sync_with(&[a.clone(), b.clone()], &logs, &read).unwrap(), 1);
        assert_eq!(reads.get(), 5);

        // a fresh process reads the file back, a corrupt line and all
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.insert_str(0, "{\"id\":\"half\n");
        let mut bytes = text.into_bytes();
        bytes.push(0xe4); // a torn multibyte character at EOF
        std::fs::write(&path, bytes).unwrap();
        let again = Store::open(path.clone());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(again.rows(), store.rows());
        assert_eq!(again.rows().len(), 3);
    }

    #[test]
    fn a_new_install_reads_the_older_replays_only_once_asked() {
        let dir = temp("unread");
        for id in ["20261212_031000", "20261217_210000"] {
            std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        }
        let read = |_: &Path| -> Result<(Value, Option<Value>)> { Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)])))) };
        start_unread(&dir, "20261217_200000").unwrap();
        assert_eq!(unread_before(&dir).as_deref(), Some("20261217_200000"));
        let mut store = Store::open(dir.join("recent.jsonl"));
        assert_eq!(store.sync_with(std::slice::from_ref(&dir), &dir, &read).unwrap(), 1, "the battle after the first start only");
        // 导入录像 removes the mark; a start with rows on disk never writes one again
        std::fs::remove_file(dir.join(UNREAD_BEFORE)).unwrap();
        start_unread(&dir, "20261218_000000").unwrap();
        assert_eq!(unread_before(&dir), None);
        assert_eq!(store.sync_with(std::slice::from_ref(&dir), &dir, &read).unwrap(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sync_with_since_and_move_unread_earlier_keep_older_replays_out() {
        let dir = temp("unread-move");
        for id in ["20251220_100000", "20261110_100000", "20261201_100000", "20261223_120000"] {
            std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        }
        let read = |_: &Path| -> Result<(Value, Option<Value>)> { Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)])))) };

        // Fresh install on 2026-12-23 10:00:00
        start_unread(&dir, "20261223_100000").unwrap();
        assert_eq!(unread_before(&dir).as_deref(), Some("20261223_100000"));
        assert_eq!(unread_prompt(&dir).as_deref(), Some("20261223_100000"));
        let mut store = Store::open(dir.join("recent.jsonl"));
        assert_eq!(store.sync_with(std::slice::from_ref(&dir), &dir, &read).unwrap(), 1);

        // Click "补近 30 天" -> cutoff moves unread-before.txt back to 20261123_100000 (not deleted!)
        move_unread_earlier(&dir, "20261123_100000").unwrap();
        assert_eq!(unread_before(&dir).as_deref(), Some("20261123_100000"));
        assert_eq!(unread_prompt(&dir), None, "prompt clears after import while floor stays active");
        assert_eq!(store.sync_with_since(std::slice::from_ref(&dir), &dir, Some("20261123_100000"), &read).unwrap(), 1);
        let ids: Vec<&str> = store.rows().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["20261201_100000", "20261223_120000"]);

        // Subsequent normal sync (no explicit since) must NOT silently pull in >30d replays
        assert_eq!(store.sync_with(std::slice::from_ref(&dir), &dir, &read).unwrap(), 0);
        // Moving with a later cutoff never pushes the floor forward
        move_unread_earlier(&dir, "20261210_000000").unwrap();
        assert_eq!(unread_before(&dir).as_deref(), Some("20261123_100000"));

        // Even with no unread-before.txt (upgraded user), explicit `since` limits sync_with_since
        std::fs::remove_file(dir.join(UNREAD_BEFORE)).unwrap();
        let mut upgraded = Store::open(dir.join("upgraded.jsonl"));
        assert_eq!(upgraded.sync_with_since(std::slice::from_ref(&dir), &dir, Some("20261123_100000"), &read).unwrap(), 2);
        let upgraded_ids: Vec<&str> = upgraded.rows().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(upgraded_ids, ["20261201_100000", "20261223_120000"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_bound_that_is_no_real_date_is_a_damaged_one() {
        let dir = temp("unread-no-date");
        for bad in ["00000000_000000", "20260000_000000", "20260231_100000", "20260101_250000"] {
            std::fs::write(dir.join(UNREAD_BEFORE), format!("{bad}\nimported")).unwrap();
            assert_eq!(unread_before(&dir), None, "{bad}");
            move_unread_earlier(&dir, "20261123_100000").unwrap();
            assert_eq!(unread_before(&dir).as_deref(), Some("20261123_100000"), "{bad}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_first_start_cutoff_does_not_let_old_replays_in() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("locked-cutoff");
        let dirs = std::slice::from_ref(&dir);
        let old = "20261218_100000";
        let new = "20261220_110000";
        let path = dir.join("recent.jsonl");
        let seen = dir.join(crate::seen::FILE);
        let open = || Store::open(path.clone()).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        let read = |_: &Path| Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))));
        start_unread(&dir, "20261220_100000").unwrap();
        std::fs::write(dir.join(format!("{old}_x.wowsreplay")), "old").unwrap();
        let mut store = open();
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        std::fs::write(dir.join(format!("{new}_x.wowsreplay")), "new").unwrap();
        let lock = std::fs::File::options().read(true).share_mode(0).open(dir.join(UNREAD_BEFORE)).unwrap();
        assert!(store.sync_with(dirs, &dir, &read).is_err());
        assert!(store.sync_with_since(dirs, &dir, Some(old), &read).is_err());
        assert!(open().sync_with(dirs, &dir, &read).is_err());
        assert!(store.rows().is_empty() && !path.exists() && !seen.exists());
        drop(lock);
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(open().rows()[0].id, new);
        assert!(store.seen_table().unwrap().has(new) && !store.seen_table().unwrap().has(old));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_seen_append_is_retried_but_unreadable_packets_are_not() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("seen-locked");
        let dirs = std::slice::from_ref(&dir);
        let id = "20261212_031000";
        let recent = dir.join("recent.jsonl");
        let path = dir.join(crate::seen::FILE);
        std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        let reads = Cell::new(0);
        let read = |p: &Path| {
            reads.set(reads.get() + 1);
            let results = if p.file_stem().unwrap().to_str().unwrap().ends_with("_bad") {
                Value::Null
            } else {
                packet(1, 0, vec![player(1, 0, 0, true, 700.0)])
            };
            Ok((arena("15,11,0,1"), Some(results)))
        };
        // This old row predates the seen table. Neither replay changes during the retry.
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &read).unwrap(), 1);
        std::fs::write(dir.join("20261212_032000_bad.wowsreplay"), "bad").unwrap();
        std::fs::write(&path, "").unwrap();
        let mut store = Store::open(recent).with_seen(Arc::new(crate::seen::Table::open(path.clone())));
        let lock = std::fs::File::options().read(true).share_mode(0).open(&path).unwrap();
        store.sync_with(dirs, &dir, &read).unwrap();
        assert!(!store.seen_table().unwrap().has(id));
        assert_eq!(reads.get(), 3);
        for _ in 0..12 {
            assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        }
        assert_eq!(reads.get(), 3, "do not decode the same replay while the table is locked");
        drop(lock);
        for _ in 0..3 {
            assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        }
        assert!(store.seen_table().unwrap().has(id));
        assert_eq!((reads.get(), store.rows().len(), crate::seen::read(&path).len()), (4, 1, 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Startup runs the mode recheck, then syncs the same replay roots with the same seen table.
    fn same_second_store_case(foreign_first: bool, guessed: bool) -> (Vec<Option<i64>>, Vec<Option<i64>>, bool) {
        use serde_json::json;
        let dir = temp(&format!("cross-owner-{foreign_first}-{guessed}"));
        let id = "20261218_050200";
        let (logs, own, foreign) = (dir.join("live-log"), dir.join("own"), dir.join("foreign"));
        for folder in [&logs, &own, &foreign] {
            std::fs::create_dir(folder).unwrap();
        }
        let head = json!({"battle":{"mode":"pvp","allies":{"players":[{"is_self":true,"account_id":"7","name":"p7"}]},
            "enemies":{"players":[{"name":"p9"}]}}});
        let log = logs.join(format!("{id}.jsonl"));
        std::fs::write(&log, format!("{head}\n")).unwrap();
        let mut mine = None;
        for (folder, who, mode) in [(&own, 7_i64, 0), (&foreign, 8_i64, 1)] {
            let mut a = arena("26,12,0,8873943");
            a["playerName"] = json!(format!("p{who}"));
            a["playersPerTeam"] = json!(12);
            a["vehicles"] = json!([{"id":1,"name":format!("p{who}"),"relation":0,"shipId":3529455312u64}]);
            let mut public = player(who, 0, 0, true, 700.);
            public.truncate(124); // Lesta 26.12
            let mut full = public.clone();
            full.resize(602, json!(0));
            let mut result = packet(who, 0, vec![public]);
            result["arenaUniqueID"] = json!(who);
            result["commonList"][5] = json!(mode);
            result["fullDataList"] = json!(full);
            let mut bytes = replay::with_results(&a, &result);
            if who == 8 {
                let pos = bytes.windows(5).position(|b| b == b"7.123").unwrap();
                bytes[pos] = b'8';
            } else {
                mine = Some((a, result));
            }
            std::fs::write(folder.join(format!("{id}_{who}.korablireplay")), bytes).unwrap();
        }
        let (a, result) = mine.unwrap();
        let recent = dir.join("recent.jsonl");
        let table = Arc::new(crate::seen::Table::open(dir.join(crate::seen::FILE)));
        let mut row = digest::row(&a, &result, id).unwrap();
        if guessed {
            // Exercise owner backfill separately, with no seen write required.
            row.account = Some(8);
            row.owner_inferred = true;
            assert!(table.record(&a, &result, id));
        }
        std::fs::write(&recent, serde_json::to_vec(&row).unwrap()).unwrap();
        let mut store = Store::open(recent.clone()).with_seen(table.clone());
        let dirs = if foreign_first { [foreign, own] } else { [own, foreign] };
        let report = crate::history::recheck_modes(&logs, &dirs, &table);
        assert!(report.removed.is_empty() && log.exists() && !table.not_random(id));
        store.sync(&dirs, &logs).unwrap();
        let accounts = |s: &Store| s.rows().iter().map(|r| r.account).collect::<Vec<_>>();
        let actual = (accounts(&store), accounts(&Store::open(recent)), table.not_random(id));
        std::fs::remove_dir_all(dir).unwrap();
        actual
    }

    #[test]
    fn same_second_training_must_not_remove_a_recent_row_during_seen_backfill() {
        let control = same_second_store_case(false, false);
        let reversed = same_second_store_case(true, false);
        assert_eq!(control, (vec![Some(7)], vec![Some(7)], false));
        assert_eq!(reversed, control);
    }

    #[test]
    fn same_second_training_must_not_confirm_a_guessed_owner() {
        let control = same_second_store_case(true, true);
        let reversed = same_second_store_case(false, true);
        assert_eq!(control, (vec![Some(7)], vec![Some(7)], false));
        assert_eq!(reversed, control);
    }

    #[test]
    fn same_second_foreign_replay_is_read_once_until_it_changes() {
        let dir = temp("foreign-tried");
        let id = "20261212_031000";
        let file = dir.join(format!("{id}_x.wowsreplay"));
        std::fs::write(&file, "other").unwrap();
        let dirs = std::slice::from_ref(&dir);
        let a = arena("15,11,0,1");
        let result = |who| packet(who, 0, vec![player(who, 0, 0, true, 700.)]);
        let path = dir.join("recent.jsonl");
        let row = digest::row(&a, &result(1), id).unwrap();
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
        let seen = Arc::new(crate::seen::Table::open(dir.join(crate::seen::FILE)));
        let mut store = Store::open(path).with_seen(seen.clone());
        let reads = Cell::new(0);
        let read = |p: &Path| {
            reads.set(reads.get() + 1);
            let who = if std::fs::read(p)? == b"other" { 2 } else { 1 };
            Ok((a.clone(), Some(result(who))))
        };
        for _ in 0..6 {
            assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        }
        assert!(!seen.has(id));
        assert_eq!(reads.get(), 1);
        // Replacing the file with our own recording must still backfill the seen table.
        std::fs::write(&file, "mine").unwrap();
        store.sync_with(dirs, &dir, &read).unwrap();
        assert_eq!(reads.get(), 2);
        assert!(seen.has(id));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_owner_log_does_not_cache_a_recorder_mismatch() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("locked-owner");
        let id = "20261212_031000";
        std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        let log = dir.join(format!("{id}.jsonl"));
        let head = serde_json::json!({"battle":{"allies":{"players":[{"is_self":true,"account_id":"1"}]}}});
        std::fs::write(&log, format!("{head}\n")).unwrap();
        let a = arena("15,11,0,1");
        let r = packet(1, 0, vec![player(1, 0, 0, true, 700.)]);
        let mut row = digest::row(&a, &r, id).unwrap();
        row.account = None;
        let path = dir.join("recent.jsonl");
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
        let seen = Arc::new(crate::seen::Table::open(dir.join(crate::seen::FILE)));
        let mut store = Store::open(path).with_seen(seen.clone());
        let dirs = std::slice::from_ref(&dir);
        let read = |_: &Path| Ok((a.clone(), Some(r.clone())));
        let lock = std::fs::File::options().read(true).share_mode(0).open(&log).unwrap();
        store.sync_with(dirs, &dir, &read).unwrap();
        assert!(!seen.has(id));
        drop(lock);
        store.sync_with(dirs, &dir, &read).unwrap();
        assert!(seen.has(id));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_replay_goes_into_the_seen_table_once() {
        let dir = temp("seen");
        std::fs::write(dir.join("20261212_031000_x.wowsreplay"), "done").unwrap();
        let reads = Cell::new(0);
        let read = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        };
        let (dirs, seen) = (std::slice::from_ref(&dir), dir.join("seen.jsonl"));
        let open = || Store::open(dir.join("recent.jsonl")).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        let mut store = open();
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(reads.get(), 1);
        // a row from before the table existed: its replay is read once more, for the table alone
        std::fs::remove_file(&seen).unwrap();
        let mut store = open();
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(open().sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!((reads.get(), store.rows().len(), crate::seen::read(&seen).len()), (2, 1, 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn store_sync_keeps_clan_replay_row_and_keeps_seen_without_seats() {
        use serde_json::json;
        let dir = temp("clan-keep");
        let id = "20261217_200000";
        std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        let reads = Cell::new(0);
        let read = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            let mut a = arena("15,11,0,1");
            (a["matchGroup"], a["playersPerTeam"]) = (json!("clan"), json!(7));
            Ok((a, Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        };
        let (dirs, recent, seen) = (std::slice::from_ref(&dir), dir.join("recent.jsonl"), dir.join("seen.jsonl"));
        let table = Arc::new(crate::seen::Table::open(seen.clone()));
        let mut store = Store::open(recent.clone()).with_seen(table.clone());
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(reads.get(), 1);
        assert_eq!(store.rows().len(), 1);
        assert_eq!((store.rows()[0].id.as_str(), store.rows()[0].mode.as_str()), (id, "clan"));
        let reopened = Store::open(recent.clone());
        assert_eq!(reopened.rows().len(), 1);
        assert_eq!(reopened.rows()[0].mode, "clan");
        assert!(table.has(id) && table.not_random(id));
        let seen_battles = crate::seen::read(&seen);
        assert_eq!(seen_battles.len(), 1);
        assert!(seen_battles[0].players.is_empty());

        // Second sync does not re-read and keeps the clan row
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(reads.get(), 1);
        assert_eq!(store.rows().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upgrade_rereads_previously_dropped_clan_replay_already_in_seen() {
        use serde_json::json;
        let dir = temp("clan-upgrade");
        let (pvp_id, clan_id) = ("20261217_190000", "20261217_200000");
        let (recent, seen) = (dir.join("recent.jsonl"), dir.join("seen.jsonl"));
        // Simulate state written by an older version: seen has clan with empty players, recent has only pvp
        let pvp_row = crate::recent::digest::row(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.0)]), pvp_id).unwrap();
        std::fs::write(&recent, format!("{}\n", serde_json::to_string(&pvp_row).unwrap())).unwrap();
        std::fs::write(&seen, format!("{{\"id\":\"{clan_id}\",\"win\":true,\"p\":[]}}\n")).unwrap();
        std::fs::write(dir.join(format!("{clan_id}_x.wowsreplay")), "done").unwrap();

        let reads = Cell::new(0);
        let read = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            let mut a = arena("15,11,0,1");
            (a["matchGroup"], a["playersPerTeam"]) = (json!("clan"), json!(7));
            Ok((a, Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        };
        let dirs = std::slice::from_ref(&dir);
        let mut store = Store::open(recent.clone()).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(reads.get(), 1);
        let got: Vec<(&str, &str)> = store.rows().iter().map(|r| (r.id.as_str(), r.mode.as_str())).collect();
        assert_eq!(got, [(pvp_id, "pvp"), (clan_id, "clan")]);

        // Restart: fresh store must not re-read the clan replay and keeps both rows
        let mut store2 = Store::open(recent).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        assert_eq!(store2.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(reads.get(), 1);
        let got2: Vec<(&str, &str)> = store2.rows().iter().map(|r| (r.id.as_str(), r.mode.as_str())).collect();
        assert_eq!(got2, [(pvp_id, "pvp"), (clan_id, "clan")]);
        assert!(crate::seen::read(&seen)[0].players.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rows_of_battles_no_longer_recorded_are_dropped() {
        use serde_json::json;
        let dir = temp("unrecorded");
        let ids = ["20261213_195752", "20261213_200000", "20261213_210000", "20261213_220000"];
        let kind = |id: &str| match &id[9..] {
            "195752" | "012449" => ("pvp", 1),
            "210000" => ("cooperative", 12),
            "220000" => ("ranked", 7),
            _ => ("pvp", 12),
        };
        let results = || packet(1, 0, vec![player(1, 0, 0, true, 700.0)]);
        // the rows as an older version wrote them: one for every kind
        let lines: String = ids
            .iter()
            .map(|id| {
                let mut row = crate::recent::digest::row(&arena("15,11,0,1"), &results(), id).unwrap();
                row.mode = kind(id).0.into();
                format!("{}\n", serde_json::to_string(&row).unwrap())
            })
            .collect();
        std::fs::write(dir.join("recent.jsonl"), lines).unwrap();
        for id in ids {
            std::fs::write(dir.join(format!("{id}_x.wowsreplay")), "done").unwrap();
        }
        let read = |p: &Path| -> Result<(Value, Option<Value>)> {
            let (group, per_team) = kind(replay_id(p.file_name().unwrap().to_str().unwrap()).unwrap());
            let mut a = arena("15,11,0,1");
            (a["matchGroup"], a["playersPerTeam"]) = (json!(group), json!(per_team));
            Ok((a, Some(results())))
        };
        let (dirs, seen) = (std::slice::from_ref(&dir), dir.join("seen.jsonl"));
        let open = || Store::open(dir.join("recent.jsonl")).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        let ids_of = |s: &Store| s.rows().iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let mut store = open();
        store.sync_with(dirs, &dir, &read).unwrap();
        assert_eq!(ids_of(&store), ["20261213_200000", "20261213_220000"]);
        std::fs::write(dir.join("20261214_012449_x.wowsreplay"), "done").unwrap();
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(ids_of(&open()), ["20261213_200000", "20261213_220000"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Rows of before 执行: the clan battles with a log get it at the next sync, once; nothing else is touched.
    #[test]
    fn old_clan_rows_take_their_mistakes_from_the_log_once() {
        use crate::clan::{Kind, Mark, Review};
        use crate::recent::{Log, Mistakes};
        #[derive(serde::Deserialize)]
        struct OldLog {
            blame: bool,
        }
        #[derive(serde::Deserialize)]
        struct OldRow {
            id: String,
            #[serde(flatten)]
            log: OldLog,
        }
        let dir = temp("mistakes");
        let (path, logs) = (dir.join("recent.jsonl"), dir.join("live-log"));
        std::fs::create_dir_all(&logs).unwrap();
        let ids = ["20261219_200000", "20261219_210000", "20261219_220000", "20261219_230000", "20261219_233000", "20261219_235000"];
        let [kept, packed, _lost, corrupt, random, ranked] = ids;
        let marks = |n| vec![Mark { kind: Kind::Torpedoed, n, ..Default::default() }, Mark { kind: Kind::Ap, ..Default::default() }];
        let log = |mode: &str, marks: Vec<Mark>| {
            let told = Review { length: 900.0, my_team: 0, offset: 0.0, rows: vec![crate::clan::Row { account: 1, marks, ..Default::default() }], torpedoes: [0; 3], ammo: Vec::new() };
            let settled = serde_json::json!({ "clock": 2.5, "live": { "p": 0.4, "sec": 900, "clan": told } });
            format!("{{\"battle\":{{\"mode\":\"{mode}\",\"win\":{{\"margin\":0.6}}}}}}\n{settled}\n")
        };
        std::fs::write(logs.join(format!("{kept}.jsonl")), log("clan", marks(2))).unwrap();
        std::fs::write(logs.join(format!("{packed}.pack")), crate::log_pack::pack(log("clan", Vec::new()).as_bytes()).unwrap()).unwrap();
        std::fs::write(logs.join(format!("{corrupt}.pack")), "not a pack").unwrap();
        std::fs::write(logs.join(format!("{random}.jsonl")), log("pvp", marks(1))).unwrap();
        std::fs::write(logs.join(format!("{ranked}.jsonl")), log("ranked", marks(1))).unwrap();
        let lines: Vec<String> = ids
            .iter()
            .map(|id| {
                let mut row = digest::row(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.0)]), id).unwrap();
                row.mode = if *id == random { "pvp" } else if *id == ranked { "ranked" } else { "clan" }.into();
                (row.account, row.region, row.name) = (Some(1), Some(crate::game::Region::Asia), Some("me".into()));
                row.log = Log { mistakes: None, ..log::facts(&logs.join(format!("{id}.jsonl")), 1) };
                serde_json::to_string(&row).unwrap()
            })
            .collect();
        assert!(lines.iter().all(|l| !l.contains("mistakes")), "an unknown is not written");
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let sync = || {
            let mut store = Store::open(path.clone());
            store.sync_with(&[], &logs, &|_| bail!("no replays")).unwrap();
            store.rows().iter().map(|r| r.log.mistakes).collect::<Vec<_>>()
        };
        let want = vec![Some(Mistakes { torpedoes: 2, focused: 0, ap: 1 }), Some(Mistakes::default()), None, None, None, None];
        assert_eq!(sync(), want);
        let text = std::fs::read_to_string(&path).unwrap();
        let now: Vec<&str> = text.lines().collect();
        assert_eq!(now.len(), 6);
        assert_eq!(now[2..], lines[2..], "no log, a corrupt one, random and ranked: byte for byte as they were");
        // an older version still reads every line
        let old: Vec<OldRow> = now.iter().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert!(old.iter().zip(ids).all(|(r, id)| r.id == id && !r.log.blame));
        // the next starts have nothing to fill, also with the logs gone: the file is not written again
        let written = || path.metadata().unwrap().modified().unwrap();
        let at = written();
        assert_eq!(sync(), want);
        std::fs::remove_file(logs.join(format!("{kept}.jsonl"))).unwrap();
        std::fs::write(logs.join(format!("{packed}.pack")), "not a pack").unwrap();
        assert_eq!((sync(), written()), (want.clone(), at));
        // a log that lost its settled frame changes the rest of the row, not this
        std::fs::write(logs.join(format!("{kept}.jsonl")), "{\"battle\":{\"mode\":\"clan\",\"win\":{\"margin\":0.7}}}\n").unwrap();
        assert_eq!(sync(), want);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_guessed_owner_gets_no_mistakes_until_he_is_confirmed() {
        use crate::clan::{Kind, Mark, Review};
        use crate::recent::Mistakes;
        let dir = temp("mistakes-guessed");
        let (path, logs, replays) = (dir.join("recent.jsonl"), dir.join("live-log"), dir.join("replays"));
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&replays).unwrap();
        let (me, mate) = (500_000_901, 676_290_578);
        // the first has its log, the second had one; the newest battle is a teammate's, so both are taken for his
        let ids = ["20261219_200000", "20261219_210000", "20261219_220000"];
        let hit = |account, n| crate::clan::Row { account, marks: vec![Mark { kind: Kind::Torpedoed, n, ..Default::default() }], ..Default::default() };
        let told = Review { length: 900.0, my_team: 0, offset: 0.0, rows: vec![hit(me, 2), hit(mate, 9)], torpedoes: [0; 3], ammo: Vec::new() };
        let settled = serde_json::json!({ "clock": 2.5, "live": { "p": 0.4, "sec": 900, "clan": told } });
        std::fs::write(logs.join(format!("{}.jsonl", ids[0])), format!("{{\"battle\":{{\"mode\":\"clan\",\"win\":{{\"margin\":0.6}}}}}}\n{settled}\n")).unwrap();
        let mut rows = ids.map(|id| {
            let mut row = digest::row(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.0)]), id).unwrap();
            row.mode = "clan".into();
            (row.account, row.region, row.name) = (None, None, None);
            row
        });
        rows[2].account = Some(mate);
        // what an earlier run stored for the guess
        (rows[1].account, rows[1].owner_inferred, rows[1].log.mistakes) = (Some(mate), true, Some(Mistakes { torpedoes: 9, ..Default::default() }));
        std::fs::write(&path, rows.iter().map(|r| format!("{}\n", serde_json::to_string(r).unwrap())).collect::<String>()).unwrap();
        let sync = |store: &mut Store| {
            store.sync_with(std::slice::from_ref(&replays), &logs, &|_| bail!("no replays")).unwrap();
            store.rows()[..2].iter().map(|r| (r.owner_inferred, r.account.unwrap(), r.log.mistakes.map(|m| m.torpedoes))).collect::<Vec<_>>()
        };
        let mut store = Store::open(path.clone());
        assert_eq!(sync(&mut store), [(true, mate, None), (true, mate, None)]);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("mistakes"), "nor in the file");
        // His replay turns up while the app runs: the same log now tells his own mistakes immediately.
        let mut replay = vec![0x12, 0x32, 0x34, 0x11];
        replay.extend_from_slice(&3u32.to_le_bytes());
        for blk in [&br#"{"playerName":"me"}"#[..], b"{}", b"500000901.12345"] {
            replay.extend_from_slice(&(blk.len() as u32).to_le_bytes());
            replay.extend_from_slice(blk);
        }
        let early = dir.join("early.jsonl");
        std::fs::copy(&path, &early).unwrap();
        std::fs::write(replays.join(format!("{}_x.wowsreplay", ids[0])), replay).unwrap();
        assert_eq!(sync(&mut Store::open(early))[0], (false, me, Some(2)), "there at the start: both at once");
        assert_eq!(sync(&mut store)[0], (false, me, Some(2)));
        assert_eq!(sync(&mut Store::open(path.clone()))[0], (false, me, Some(2)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn matching_replay_copies_confirm_the_owner_and_room_only_when_all_headers_agree() {
        let dir = temp("matching-copies");
        let path = dir.join("recent.jsonl");
        let id = "20261214_100000";
        let (me, guess) = (500_000_901, 2_000_000_910);
        let mut row = digest::row(&arena("15,11,0,1"), &packet(1, 1, vec![player(1, 0, 0, true, 700.0)]), id).unwrap();
        (row.account, row.owner_inferred, row.room) = (Some(guess), true, None);
        (row.region, row.name) = (Some(crate::game::Region::Asia), Some("guess".into()));
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();

        let header = |owner: &str| {
            let mut bytes = vec![0x12, 0x32, 0x34, 0x11];
            bytes.extend_from_slice(&3u32.to_le_bytes());
            let arena = br#"{"playerName":"me","vehicles":[{"relation":0,"shipId":3248404240},{"relation":2,"shipId":4276041424}]}"#;
            for block in [arena.as_slice(), b"{}", owner.as_bytes()] {
                bytes.extend_from_slice(&(block.len() as u32).to_le_bytes());
                bytes.extend_from_slice(block);
            }
            bytes
        };
        let first = dir.join(format!("{id}_first.wowsreplay"));
        let second = dir.join(format!("{id}_second.wowsreplay"));
        std::fs::write(&first, header("500000901.1")).unwrap();
        let mut store = Store::open(path.clone());
        let sync = |s: &mut Store| {
            s.sync_with(std::slice::from_ref(&dir), &dir, &|_| panic!("headers suffice for an existing row")).unwrap();
        };
        for other in [header("2000000910.1"), header(""), b"truncated".to_vec()] {
            std::fs::write(&second, other).unwrap();
            sync(&mut store);
            let r = &store.rows()[0];
            assert_eq!((r.account, r.owner_inferred, r.room), (Some(guess), true, None));
        }

        std::fs::copy(first, second).unwrap();
        #[cfg(windows)]
        {
            // Equal headers do not prove ownership while the local log is locked.
            use std::os::windows::fs::OpenOptionsExt;
            let log = dir.join(format!("{id}.jsonl"));
            let head = serde_json::json!({"battle":{"allies":{"players":[{"is_self":true,"account_id":guess}]}}});
            std::fs::write(&log, format!("{head}\n")).unwrap();
            let lock = std::fs::File::options().read(true).share_mode(0).open(&log).unwrap();
            let mut locked = Store::open(path.clone());
            sync(&mut locked);
            let r = &locked.rows()[0];
            assert_eq!((r.account, r.owner_inferred, r.room), (Some(guess), true, None));
            drop(lock);
            sync(&mut locked);
            let r = &locked.rows()[0];
            assert_eq!((r.account, r.owner_inferred, r.room), (Some(guess), false, None));
            std::fs::remove_file(log).unwrap();
        }
        sync(&mut store);
        let reopened = Store::open(path);
        let r = &reopened.rows()[0];
        assert_eq!((r.account, r.owner_inferred), (Some(me), false));
        assert_eq!((r.region, r.name.as_deref()), (Some(crate::game::Region::Eu), Some("me")));
        assert_eq!(r.room, Some(TierRoom { my: 8, top: 10, min: 8, higher: 1 }));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_rows_backfill_account_and_region_from_replay_log_and_latest() {
        let dir = temp("backfill");
        let (replays, logs) = (dir.join("replays"), dir.join("live-log"));
        std::fs::create_dir_all(&replays).unwrap();
        std::fs::create_dir_all(&logs).unwrap();
        let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let mk = |id: &str| {
            let mut r: Row = serde_json::from_value(fixture["rows"][0].clone()).unwrap();
            r.id = id.into();
            (r.account, r.region, r.name) = (None, None, None);
            r
        };
        // 1: has replay header (EU), 2: has live-log only (ASIA), 3: has neither -> falls back to newest (2, ASIA)
        let rows = [mk("20261214_100000"), mk("20261216_120000"), mk("20261210_100000")];
        let text: String = rows.iter().map(|r| format!("{}\n", serde_json::to_string(r).unwrap())).collect();
        std::fs::write(dir.join("recent.jsonl"), text).unwrap();

        let mut rep = vec![0x12, 0x32, 0x34, 0x11];
        rep.extend_from_slice(&3u32.to_le_bytes());
        for blk in [&br#"{"playerName":"gasomeeuro"}"#[..], b"{}", b"500000901.12345"] {
            rep.extend_from_slice(&(blk.len() as u32).to_le_bytes());
            rep.extend_from_slice(blk);
        }
        std::fs::write(replays.join("20261214_100000_x.wowsreplay"), rep).unwrap();
        std::fs::write(
            logs.join("20261216_120000.jsonl"),
            r#"{"battle":{"region":"ASIA","allies":{"players":[{"is_self":true,"account_id":"2000000910","name":"gasome"}]}}}"#.to_string() + "\n",
        )
        .unwrap();

        let mut store = Store::open(dir.join("recent.jsonl"));
        assert_eq!(store.sync_with(&[replays], &logs, &|_| bail!("unused")).unwrap(), 0);
        let got: HashMap<_, _> = store.rows().iter().map(|r| (r.id.as_str(), (r.account, r.region, r.name.as_deref()))).collect();
        assert_eq!(got["20261214_100000"], (Some(500_000_901), Some(crate::game::Region::Eu), Some("gasomeeuro")));
        assert_eq!(got["20261216_120000"], (Some(2_000_000_910), Some(crate::game::Region::Asia), Some("gasome")));
        assert_eq!(got["20261210_100000"], (Some(2_000_000_910), Some(crate::game::Region::Asia), Some("gasome")));
        let reopened = Store::open(dir.join("recent.jsonl"));
        assert_eq!(reopened.rows().iter().filter(|r| r.owner_inferred).map(|r| r.id.as_str()).collect::<Vec<_>>(), ["20261210_100000"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn lesta_replay(mode_code: i64, player_name: &str) -> Vec<u8> {
        const EMPTY_STREAM: [u8; 8] = [0x77, 0x73, 0x6a, 0xe7, 0x42, 0xfc, 0xe1, 0x50];
        let arena = format!(
            r#"{{"clientVersionFromXml":"26,12,0,8873943","playerName":"{player_name}","vehicles":[{{"id":1,"name":"{player_name}","relation":0,"shipId":1}}],"matchGroup":"pvp","playersPerTeam":12}}"#
        );
        let results = format!(r#"{{"arenaUniqueID":1,"accountDBID":7,"commonList":[1,4622,1797344620,0,9,{mode_code}]}}"#);
        let mut out = vec![0x12, 0x32, 0x34, 0x11];
        out.extend_from_slice(&3u32.to_le_bytes());
        for b in [arena.as_bytes(), results.as_bytes(), b"7.123"] {
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&EMPTY_STREAM);
        out
    }

    #[test]
    fn audit_b18_12_store_sync_calls_add_sighted_only_for_random_battles() {
        let dir = temp("b18-12");
        let (training, ranked, random) = (dir.join("training.korablireplay"), dir.join("ranked.korablireplay"), dir.join("random.korablireplay"));
        std::fs::write(&training, lesta_replay(1, "a")).unwrap();
        std::fs::write(&ranked, lesta_replay(4, "a")).unwrap();
        std::fs::write(&random, lesta_replay(0, "a")).unwrap();

        let calls = Cell::new(0);
        let spy = |_: &Path, _: &Value, _: &[u8], _: &mut Value| calls.set(calls.get() + 1);
        read_replay(&training, Some(&dir), spy).unwrap();
        assert_eq!(calls.get(), 0);
        read_replay(&ranked, Some(&dir), spy).unwrap();
        assert_eq!(calls.get(), 0);
        read_replay(&random, Some(&dir), spy).unwrap();
        assert_eq!(calls.get(), 1);
        read_replay(&random, None, spy).unwrap();
        assert_eq!(calls.get(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn audit_b18_23_sync_decodes_no_battle_already_seen() {
        let dir = temp("b18-23");
        std::fs::write(dir.join("seen.jsonl"), "{\"id\":\"20261218_100000\",\"win\":true,\"p\":[[7,1,1,1000,50000,1,600]]}\n").unwrap();
        let table = Arc::new(crate::seen::Table::open(dir.join("seen.jsonl")));
        assert!(table.has("20261218_100000"));
        assert!(!table.has("20261218_110000"));

        std::fs::write(dir.join("20261218_100000_seen.korablireplay"), lesta_replay(0, "already_seen")).unwrap();
        std::fs::write(dir.join("20261218_110000_new.korablireplay"), lesta_replay(0, "new_random")).unwrap();
        std::fs::write(dir.join("20261218_120000_ranked.korablireplay"), lesta_replay(4, "new_ranked")).unwrap();

        let called = std::cell::RefCell::new(Vec::<String>::new());
        let spy = |_: &Path, arena: &Value, _: &[u8], _: &mut Value| {
            called.borrow_mut().push(arena["playerName"].as_str().unwrap_or_default().to_string());
        };

        let mut store = Store::open(dir.join("recent.jsonl")).with_seen(table).with_defs(dir.clone());
        let progress = store.progress();
        store.sync_sighted(std::slice::from_ref(&dir), &dir, spy).unwrap();
        assert_eq!(progress.done.load(Ordering::Relaxed), 3);
        assert_eq!(called.borrow().as_slice(), ["new_random"]);

        called.borrow_mut().clear();
        let mut without_seen = Store::open(dir.join("recent-no-seen.jsonl")).with_defs(dir.clone());
        without_seen.sync_sighted(std::slice::from_ref(&dir), &dir, spy).unwrap();
        assert!(called.borrow().is_empty());

        std::fs::remove_dir_all(dir).unwrap();
    }

    /// main's a2dd96b test on this branch's rule (a Lesta row needs the user's full row, b18-5): given it, the battle has
    /// its row and seats and is not read again after a restart.
    #[test]
    fn lesta_random_replay_without_damage_is_not_reread_on_restart_and_keeps_its_row() {
        use serde_json::json;
        let dir = temp("lesta-seen");
        std::fs::write(dir.join("20261218_050000_x.korablireplay"), "done").unwrap();
        let reads = Cell::new(0);
        let read = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            let mut a = arena("26,12,0,8873943");
            a["playersPerTeam"] = json!(12);
            let row = |account: i64, team: i64| {
                let mut r = vec![json!(0); 124];
                (r[0], r[1], r[6], r[7], r[20], r[29], r[31]) = (json!(account), json!(format!("p{account}")), json!(team), json!(3529455312u64), json!(600.0), json!(true), json!(1000));
                r
            };
            let mut results = packet(1, 0, vec![row(1, 0), row(2, 0), row(3, 1), row(4, 1)]);
            results["fullDataList"] = Value::from(vec![json!(0); 602]);
            Ok((a, Some(results)))
        };
        let (dirs, recent, seen) = (std::slice::from_ref(&dir), dir.join("recent.jsonl"), dir.join("seen.jsonl"));
        let mut store = Store::open(recent.clone()).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        assert_eq!(store.sync_with(dirs, &dir, &read).unwrap(), 1);
        assert_eq!(reads.get(), 1);
        assert_eq!(store.rows().len(), 1);

        let mut store2 = Store::open(recent).with_seen(Arc::new(crate::seen::Table::open(seen.clone())));
        assert_eq!(store2.sync_with(dirs, &dir, &read).unwrap(), 0);
        assert_eq!(reads.get(), 1);
        assert_eq!(store2.rows().len(), 1);

        let table = crate::seen::Table::open(seen.clone());
        assert!(table.has("20261218_050000") && !table.not_random("20261218_050000"));
        let battles = crate::seen::read(&seen);
        assert_eq!(battles.len(), 1);
        // the user's damage from his full row; the others' unknown (nothing sighted)
        assert_eq!(battles[0].players.iter().map(|p| (p.account, p.damage)).collect::<Vec<_>>(), [(1, Some(0)), (2, None), (3, None), (4, None)]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transient_read_errors_are_retried_on_next_sync() {
        let dir = temp("transient");
        std::fs::write(dir.join("20261218_120000_x.wowsreplay"), "done").unwrap();
        let mut store = Store::open(dir.join("recent.jsonl"));
        let dirs = std::slice::from_ref(&dir);
        let fail = |_: &Path| -> Result<(Value, Option<Value>)> { Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "locked").into()) };
        assert_eq!(store.sync_with(dirs, &dir, &fail).unwrap(), 0);
        let ok = |_: &Path| -> Result<(Value, Option<Value>)> { Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)])))) };
        assert_eq!(store.sync_with(dirs, &dir, &ok).unwrap(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_merge_and_sync_drop_unvalidated_battle_ids() {
        let dir = temp("bad-ids");
        let logs = dir.join("live-log");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(
            dir.join("x.jsonl"),
            "{\"battle\":{\"win\":{\"margin\":0.99}}}\n{\"live\":{\"sec\":50,\"p\":0.99,\"own\":{\"with\":0.99}}}\n",
        )
        .unwrap();

        let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let mk = |id: &str| -> Row {
            let mut r: Row = serde_json::from_value(fixture["rows"][0].clone()).unwrap();
            r.id = id.into();
            r
        };
        let bad_ids = [r"..\x", "../x", r"\\host\share\x", r"C:\x", "CON"];
        let mut lines = String::new();
        for id in bad_ids.iter().copied().chain(std::iter::once("20261216_100000")) {
            lines.push_str(&serde_json::to_string(&mk(id)).unwrap());
            lines.push('\n');
        }
        let recent_path = dir.join("recent.jsonl");
        std::fs::write(&recent_path, &lines).unwrap();

        let mut store = Store::open(recent_path);
        assert_eq!(store.rows().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["20261216_100000"]);

        let merged = store.merge(bad_ids.iter().copied().map(mk).collect()).unwrap();
        assert!(merged.is_empty());
        assert_eq!(store.rows().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["20261216_100000"]);

        let mut crafted = mk(r"..\x");
        crafted.log = crate::recent::Log { with: Some(0.5), ..Default::default() };
        store.rows.push(crafted);
        store.sync_with(&[], &logs, &|_| bail!("unused")).unwrap();
        let escaped = store.rows().iter().find(|r| r.id == r"..\x").unwrap();
        assert_eq!((escaped.log.pre, escaped.log.margin), (None, None));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_does_not_use_fixed_tmp_name() {
        let dir = temp("fixed-tmp");
        std::fs::create_dir(dir.join("recent.jsonl.tmp")).unwrap();
        let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let mut r: Row = serde_json::from_value(fixture["rows"][0].clone()).unwrap();
        r.id = "20261216_100000".into();
        let path = dir.join("recent.jsonl");
        let mut store = Store::open(path.clone());
        assert_eq!(store.merge(vec![r]).unwrap(), ["20261216_100000"]);
        assert_eq!(Store::open(path).rows().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn replays_skips_circular_junction() {
        let dir = temp("replays-junc");
        let replays_dir = dir.join("replays");
        std::fs::create_dir_all(&replays_dir).unwrap();
        let rep = replays_dir.join("20261216_100000_x.wowsreplay");
        std::fs::write(&rep, b"done").unwrap();
        crate::own::junction(&replays_dir.join("loop"), &replays_dir).unwrap();

        let mut out = Vec::new();
        replays(&replays_dir, &mut out);
        assert_eq!(out, vec![rep]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn seen_table_rejects_unvalidated_battle_ids() {
        let dir = temp("seen-bad-id");
        let path = dir.join(crate::seen::FILE);
        let table = crate::seen::Table::open(path.clone());
        let arena_val = arena("15,11,0,1");
        let pkt = packet(1, 0, vec![player(1, 0, 0, true, 700.0)]);
        for bad in [r"..\x", "../x", r"\\host\share\x", r"C:\x", "CON"] {
            assert!(!table.record(&arena_val, &pkt, bad), "record {bad}");
            assert!(!table.redo(&arena_val, &pkt, bad), "redo {bad}");
            assert!(!table.mark_not_random(bad), "mark_not_random {bad}");
            assert!(!table.has(bad), "has {bad}");
        }
        assert!(crate::own::absent(&path));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn start_unread_skips_dangling_junction() {
        let dir1 = temp("unread-junc1");
        let (data1, target1) = (dir1.join("data"), dir1.join("target"));
        std::fs::create_dir_all(&data1).unwrap();
        std::fs::create_dir_all(&target1).unwrap();
        crate::own::junction(&data1.join(UNREAD_BEFORE), &target1).unwrap();
        std::fs::remove_dir(&target1).unwrap();
        start_unread(&data1, "20261219_000000").unwrap();
        assert!(!target1.exists());
        assert!(!crate::own::absent(&data1.join(UNREAD_BEFORE)));
        let _ = std::fs::remove_dir_all(&dir1);

        let dir2 = temp("unread-junc2");
        let (data2, target2) = (dir2.join("data"), dir2.join("target"));
        std::fs::create_dir_all(&data2).unwrap();
        std::fs::create_dir_all(&target2).unwrap();
        crate::own::junction(&data2.join("recent.jsonl"), &target2).unwrap();
        std::fs::remove_dir(&target2).unwrap();
        start_unread(&data2, "20261219_000000").unwrap();
        assert!(crate::own::absent(&data2.join(UNREAD_BEFORE)));
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[cfg(windows)]
    #[test]
    fn seen_retry_after_full_restart() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("seen-restart");
        let path = dir.join("recent.jsonl");
        let id = "20261212_031000";
        let row = digest::row(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.)]), id).unwrap();
        std::fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
        std::fs::write(dir.join(format!("{}_x.wowsreplay", row.id)), "done").unwrap();
        let seen = dir.join(crate::seen::FILE);
        std::fs::write(&seen, "").unwrap();
        let reads = Cell::new(0);
        let read = |_: &Path| {
            reads.set(reads.get() + 1);
            Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.)]))))
        };
        for i in 0..3 {
            let t = Arc::new(crate::seen::Table::open(seen.clone()));
            let mut store = Store::open(path.clone()).with_seen(t.clone());
            let _lock = (i == 0).then(|| std::fs::File::options().read(true).share_mode(0).open(&seen).unwrap());
            store.sync_with(std::slice::from_ref(&dir), &dir, &read).unwrap();
        }
        // Control: the exact packet can be written once the file is unlocked.
        let restored = crate::seen::Table::open(seen);
        let on_disk = restored.has(&row.id);
        assert!(restored.record(&arena("15,11,0,1"), &packet(1, 0, vec![player(1, 0, 0, true, 700.)]), &row.id));
        assert!(on_disk);
        assert_eq!(reads.get(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tried_persists_across_restart_and_retries_on_file_change() {
        let dir = temp("tried-persist");
        let rep = dir.join("20261218_120000_x.wowsreplay");
        std::fs::write(&rep, "running").unwrap();
        let recent = dir.join("recent.jsonl");
        let dirs = std::slice::from_ref(&dir);

        let reads = Cell::new(0);
        let unfinished = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            Ok((arena("15,11,0,1"), None))
        };
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &unfinished).unwrap(), 0);
        assert_eq!(reads.get(), 1);
        assert!(dir.join(TRIED_FILE).is_file());

        reads.set(0);
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &unfinished).unwrap(), 0);
        assert_eq!(reads.get(), 0, "skipped replay must not be re-decoded after restart");

        std::fs::write(&rep, "running-updated").unwrap();
        let finished = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            Ok((arena("15,11,0,1"), Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        };
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &finished).unwrap(), 1);
        assert_eq!(reads.get(), 1);
        let disk: TriedDisk = serde_json::from_slice(&std::fs::read(dir.join(TRIED_FILE)).unwrap()).unwrap();
        assert!(disk.entries.is_empty(), "succeeded replay should be removed from tried cache");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tried_invalidates_when_columns_fingerprint_changes() {
        let dir = temp("tried-cols");
        let rep = dir.join("20261218_120000_x.wowsreplay");
        std::fs::write(&rep, "running").unwrap();
        let recent = dir.join("recent.jsonl");
        let dirs = std::slice::from_ref(&dir);

        let reads = Cell::new(0);
        let unfinished = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            Ok((arena("15,11,0,1"), None))
        };
        Store::open(recent.clone()).sync_with(dirs, &dir, &unfinished).unwrap();
        assert_eq!(reads.get(), 1);

        let tried_path = dir.join(TRIED_FILE);
        let mut disk: Value = serde_json::from_slice(&std::fs::read(&tried_path).unwrap()).unwrap();
        disk["columns"] = serde_json::json!("0000000000000000");
        std::fs::write(&tried_path, serde_json::to_string(&disk).unwrap()).unwrap();

        reads.set(0);
        Store::open(recent).sync_with(dirs, &dir, &unfinished).unwrap();
        assert_eq!(reads.get(), 1, "fingerprint change must retry skipped replay");
        let updated: TriedDisk = serde_json::from_slice(&std::fs::read(&tried_path).unwrap()).unwrap();
        assert_eq!(updated.columns, digest::columns_fingerprint());
        assert_eq!(updated.entries.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tried_survives_empty_replay_dirs_sync_and_prunes_deleted_files() {
        let dir = temp("tried-prune");
        let replays_dir = dir.join("replays");
        std::fs::create_dir_all(&replays_dir).unwrap();
        let rep = replays_dir.join("20261218_120000_x.wowsreplay");
        std::fs::write(&rep, "running").unwrap();
        let recent = dir.join("recent.jsonl");

        let unfinished = |_: &Path| -> Result<(Value, Option<Value>)> { Ok((arena("15,11,0,1"), None)) };
        Store::open(recent.clone()).sync_with(std::slice::from_ref(&replays_dir), &dir, &unfinished).unwrap();
        let tried_path = dir.join(TRIED_FILE);
        let read_entries = || -> HashMap<PathBuf, FileStamp> {
            serde_json::from_slice::<TriedDisk>(&std::fs::read(&tried_path).unwrap()).unwrap().entries
        };
        assert_eq!(read_entries().len(), 1);

        // Empty replay_dirs (as backup.rs calls) must not prune cached entries.
        Store::open(recent.clone()).sync_with(&[], &dir, &unfinished).unwrap();
        assert_eq!(read_entries().len(), 1);

        // Deleting the file and scanning its directory prunes the stale entry.
        std::fs::remove_file(&rep).unwrap();
        Store::open(recent).sync_with(std::slice::from_ref(&replays_dir), &dir, &unfinished).unwrap();
        assert!(read_entries().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tried_test_persists_and_retries_on_catalog_change() {
        let dir = temp("tried-test");
        let rep = dir.join("20261218_120000_x.wowsreplay");
        std::fs::write(&rep, "test-ship").unwrap();
        let recent = dir.join("recent.jsonl");
        let testing_file = dir.join("ships-testing.json");
        std::fs::write(&testing_file, r#"["3248437232"]"#).unwrap();
        let dirs = std::slice::from_ref(&dir);

        let reads = Cell::new(0);
        let test_battle = |_: &Path| -> Result<(Value, Option<Value>)> {
            reads.set(reads.get() + 1);
            let mut a = arena("15,11,0,1");
            a["vehicles"] = serde_json::json!([{ "relation": 0, "shipId": 3248437232u64 }]);
            Ok((a, Some(packet(1, 0, vec![player(1, 0, 0, true, 700.0)]))))
        };
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &test_battle).unwrap(), 0);
        assert_eq!(reads.get(), 1);

        reads.set(0);
        assert_eq!(Store::open(recent.clone()).sync_with(dirs, &dir, &test_battle).unwrap(), 0);
        assert_eq!(reads.get(), 0, "test-ship replay must stay skipped across restarts");

        // Changing ships-testing.json invalidates tried_test and retries.
        std::fs::write(&testing_file, r#"["3248437232","999"]"#).unwrap();
        reads.set(0);
        assert_eq!(Store::open(recent).sync_with(dirs, &dir, &test_battle).unwrap(), 0);
        assert_eq!(reads.get(), 1, "catalog change must retry test-ship replay");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "reads the replays and logs of this machine"]
    fn real_replays_match_the_prototype() {
        fn close(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-9,
                (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| close(x, y)),
                (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| close(v, w))),
                _ => a == b,
            }
        }
        let fixture: Value = serde_json::from_str(include_str!("../../tests/fixtures/recent_rows.json")).unwrap();
        let dir = temp("real");
        let logs = crate::data::dir().join("live-log");
        let mut store = Store::open(dir.join("recent.jsonl"));
        store.sync(&[PathBuf::from(r"D:\World_of_Warships\replays")], &logs).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let mine: HashMap<&str, &Row> = store.rows().iter().map(|r| (r.id.as_str(), r)).collect();
        let mut compared = 0;
        for want in fixture["rows"].as_array().unwrap() {
            let Some(got) = mine.get(want["id"].as_str().unwrap()) else { continue };
            let got = serde_json::to_value(got).unwrap();
            assert!(close(&got, want), "\n got {got}\nwant {want}");
            compared += 1;
        }
        assert!(!mine.is_empty(), "the game folder's replays gave no rows");
        // the game keeps its newest replays only: once the prototype's battles are gone there is nothing to compare
        if compared == 0 {
            eprintln!("skipped: none of the prototype's {} battles is in the game folder any more", fixture["rows"].as_array().unwrap().len());
        }
    }
}
