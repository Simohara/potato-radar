//! zip merged into the data folder of this running server. What the program can fetch again is not in it.
use crate::learn::Learner;
use crate::serve::Recent;
use anyhow::{bail, Context, Result};
use radar_core::notes::Notes;
use radar_core::plan_a::personal;
use radar_core::recorder;
use radar_core::recent::store::replay_id;
use radar_core::recent::Row;
use radar_core::zip::{Archive, Writer};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const RECENT: &str = "recent.jsonl";
const RESULTS: &str = "history-results.json";
/// The table of everyone met (radar_core::seen, another package's): one line per battle, by its `id`.
const SEEN: &str = "seen.jsonl";
const UI: &str = "ui.json";
/// 玩家备注 (radar_core::notes; user, 2026-12-17: "备份的时候也能一起备份").
const NOTES: &str = radar_core::notes::FILE;
/// The roster's layout (the layout page writes it): 设置 as ui.json is.
const LAYOUT: &str = "layout.json";
/// Every file below it goes along, in whatever format the logs are kept.
const LOGS: &str = "live-log";

pub(crate) struct Backup {
    data: PathBuf,
    recent: Arc<Recent>,
    /// Held by whoever rewrites history-results.json: /history and an import.
    results: Arc<Mutex<()>>,
    learner: Option<Learner>,
    /// One export or import at a time.
    busy: Mutex<()>,
}

/// Ownership and logs are checked together before any battle data is published.
struct Incoming<'a> {
    theirs: Vec<Row>,
    result_rows: Map<String, Value>,
    logs: Vec<(&'a str, String, Staged)>,
    settings: Vec<(&'static str, Staged)>,
    conflicts: HashSet<String>,
}

/// Count only completed writes. If a disk error occurs after publication starts, a retry merges
/// what is left. Replacing files with old copies could undo edits made meanwhile by the game or UI.
#[derive(Default)]
struct Imported {
    battles: usize,
    logs: usize,
    rows: usize,
    results: usize,
    seen: usize,
    notes: usize,
    notes_changed: bool,
    personal: usize,
    ui: bool,
}

impl Imported {
    fn other(&self) -> bool {
        self.results + self.seen + self.personal > 0 || self.notes_changed || self.ui
    }

    fn report(&self) -> Value {
        json!({ "battles": self.battles, "logs": self.logs, "rows": self.rows, "results": self.results,
                "seen": self.seen, "notes": self.notes, "personal": self.personal, "ui": self.ui, "other": self.other() })
    }
}

/// A checked zip entry, kept beside the destination until every required entry has passed its CRC.
/// Keep only paths in memory, and remove the temporary names on early returns too.
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = radar_core::own::remove_file(&self.0);
    }
}

/// Whether a `hard_link` error means the filesystem does not support hard links.
/// On Windows FAT32/exFAT/network shares `CreateHardLinkW` yields `ERROR_INVALID_FUNCTION` (1)
/// or `ERROR_NOT_SUPPORTED` (50), both mapped to `ErrorKind::Uncategorized` by Rust std.
fn hard_link_unsupported(e: &std::io::Error) -> bool {
    if e.kind() == ErrorKind::Unsupported {
        return true;
    }
    #[cfg(windows)]
    if matches!(e.raw_os_error(), Some(1 | 50)) {
        return true;
    }
    false
}

impl Backup {
    pub(crate) fn new(data: PathBuf, recent: Arc<Recent>, results: Arc<Mutex<()>>, learner: Option<Learner>) -> Self {
        Self { data, recent, results, learner, busy: Mutex::new(()) }
    }

    /// POST /backup/import or /backup/export with the zip's path as the body: the JSON to answer with, `{error}` when
    /// it did not work. `at` is the local time, [year, month, day, hour, minute, second], for a new zip's entries.
    pub(crate) fn run(&self, import: bool, zip: &Path, at: [u16; 6]) -> String {
        let _busy = match self.busy.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return json!({ "error": "上一次还没做完" }).to_string(),
        };
        let mut added = Imported::default();
        let done = if import { self.import(zip, &mut added).map(|()| added.report()) } else { self.export(zip, at) };
        done.unwrap_or_else(|e| {
            eprintln!("{}没成 {}: {e:#}", if import { "导入" } else { "导出" }, zip.display());
            if added.battles != 0 || added.other() {
                let mut report = added.report();
                report["partial"] = json!(true);
                report["error"] = json!(format!("已导入部分记录，可重新导入补齐（{e}）"));
                return report;
            }
            json!({ "error": e.to_string() }) // the outermost reason, which is worded for the user
        })
        .to_string()
    }

    /// Everything of the user's own into a new zip at `zip`: `{battles, files, bytes}`. Only reads the data folder:
    /// its files are swapped in whole or appended to, so no lock is taken.
    /// shortcut: a battle being played goes in as far as its log has been written, and an import never replaces a log;
    /// leave out the battle on show if such half logs turn up on a second machine.
    fn export(&self, zip: &Path, at: [u16; 6]) -> Result<Value> {
        // the path comes over HTTP: a new .zip may be written, nothing else overwritten
        if !safe_export_zip(zip) {
            bail!("备份要存成 .zip");
        }
        let (Some(parent), Some(fname)) = (zip.parent(), zip.file_name().and_then(|n| n.to_str())) else {
            bail!("备份要存成 .zip");
        };
        if !radar_core::own::absent(zip) && !radar_core::own::file(zip) {
            bail!("这个位置写不了");
        }
        let mut names: Vec<String> = [RECENT, RESULTS, SEEN, UI, LAYOUT, NOTES, recorder::FILE].map(String::from).into();
        names.extend(export_files(&self.data, "", |n| account(n).is_some()).context("无法列出数据目录，未导出备份")?);
        let mut logs = export_logs(&self.data).context("无法列出对局日志目录，未导出备份")?;
        // Prefer `.pack` over `.jsonl` if both exist transiently during `Settler::pack`.
        logs.sort();
        let mut seen_stems = HashSet::new();
        let mut deduped = Vec::with_capacity(logs.len());
        for log in logs.into_iter().rev() {
            if seen_stems.insert(stem(&log).to_string()) {
                deduped.push(log);
            }
        }
        deduped.reverse();
        let logs = deduped;
        let mut battles: BTreeSet<String> = logs.iter().filter_map(|n| battle(n)).collect();
        let (part, part_file) = unique_tmp(parent, fname).context("这个位置写不了")?;
        let written = (|| {
            let mut out = Writer::new(std::io::BufWriter::new(part_file), at);
            let mut files = 0;
            for name in names.iter().chain(&logs) {
                let (entry, bytes) = match read_for_export(&self.data, name) {
                    Err(e) if e.kind() == ErrorKind::NotFound && !is_log(name) => continue,
                    read => read.with_context(|| format!("{name} 读不了"))?,
                };
                if entry == RECENT {
                    battles.extend(ids(&bytes));
                }
                out.add(&entry, &bytes)?;
                files += 1;
            }
            out.finish()?.into_inner().map_err(|e| e.into_error()).and_then(|f| f.sync_all()).context("备份没写完")?;
            anyhow::Ok(files)
        })();
        let files = written.and_then(|files| std::fs::rename(&part, zip).context("这个位置写不了").map(|()| files)).inspect_err(|_| drop(radar_core::own::remove_file(&part)))?;
        Ok(json!({ "battles": battles.len(), "files": files, "bytes": std::fs::metadata(zip)?.len() }))
    }

    fn incoming<'a>(&self, names: &'a [String], mut read: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Incoming<'a>> {
        // An id is a local timestamp. A different recording account rules out the whole
        // battle, including observations and openings that carry no owner.
        let mut theirs = Vec::new();
        if names.iter().any(|n| n == RECENT) {
            theirs = read(RECENT)?
                .split(|b| *b == b'\n')
                .filter_map(|l| serde_json::from_slice::<Row>(l).ok())
                .filter(|r| radar_core::history::is_id(&r.id))
                .collect();
        }
        let result_rows: Map<String, Value> = if names.iter().any(|n| n == RESULTS) {
            serde_json::from_slice(&read(RESULTS)?).unwrap_or_default()
        } else {
            Map::new()
        };
        let log_dir = self.data.join(LOGS);
        let mut files = Vec::new();
        walk(&log_dir, LOGS, &mut files);
        let have: HashSet<String> = files.iter().filter(|n| is_log(n)).filter_map(|n| battle(n)).collect();
        let local_log_owner = |id: &str| {
            radar_core::history::try_read_head(&log_dir, id).map(|head| head.and_then(|h| radar_core::history::battle_owner(&h["battle"]).0))
        };
        let mut owners: HashMap<String, i64> = self.recent.with_rows(|rows| rows.iter().filter_map(|r| Some((r.id.clone(), confirmed(r)?))).collect());
        let mut conflicts = HashSet::new();
        let mut checked = HashSet::new();
        let from_rows = theirs.iter().filter_map(|r| Some((&r.id, confirmed(r)?)));
        let from_results = result_rows.iter().filter_map(|(id, v)| Some((id, v["account"].as_i64().filter(|a| *a > 0)?)));
        for (id, owner) in from_rows.chain(from_results) {
            let mut local = owners.insert(id.clone(), owner);
            if have.contains(id) {
                checked.insert(id.as_str());
                if local.is_none() {
                    let Ok(account) = local_log_owner(id) else {
                        conflicts.insert(id.clone());
                        continue;
                    };
                    local = account;
                }
            }
            if local.is_some_and(|a| a != owner) {
                conflicts.insert(id.clone());
            }
        }

        // If both sides already have logs and their rows agreed, don't decompress them again.
        // Otherwise a log can be the only evidence of who recorded a battle.
        let mut logs = Vec::new();
        let mut taken = HashSet::new();
        for name in names.iter().filter(|n| is_log(n)) {
            let Some(id) = battle(name) else { continue };
            if conflicts.contains(&id) || checked.contains(id.as_str()) {
                continue;
            }
            let exists = have.contains(&id);
            // a second copy in the zip (.jsonl and .pack) is no log of this machine: the first one is enough
            if !exists && !taken.insert(id.clone()) {
                continue;
            }
            let mut local = owners.get(&id).copied();
            if exists && local.is_none() {
                let Ok(account) = local_log_owner(&id) else {
                    conflicts.insert(id);
                    continue;
                };
                local = account;
                if local.is_none() {
                    continue;
                }
            }
            // A duplicate log is only opened to compare owners. If this optional copy
            // is damaged, keep the local log and still import the rest of the backup.
            let bytes = match read(name) {
                Ok(bytes) => bytes,
                Err(_) if exists => continue,
                Err(e) => return Err(e),
            };
            if local.is_some_and(|a| log_owner(name, &bytes).is_some_and(|b| a != b)) {
                conflicts.insert(id);
                continue;
            }
            if exists {
                continue;
            }
            logs.push((name.as_str(), id, self.stage(name, &bytes)?));
        }
        // The UI belongs to this machine. Ignore even a broken saved copy when a local file exists.
        let mut settings = Vec::new();
        for file in [UI, LAYOUT] {
            if names.iter().any(|n| n == file) {
                let path = self.data.join(file);
                if radar_core::own::absent(&path) {
                    settings.push((file, self.stage(file, &read(file)?)?));
                } else if !radar_core::own::file(&path) {
                    bail!("{} 不是普通文件", path.display());
                }
            }
        }
        Ok(Incoming { theirs, result_rows, logs, settings, conflicts })
    }

    /// Taking the same zip in twice changes nothing the second time. `battles` counts those new to 历史 or 战绩.
    fn import(&self, zip: &Path, added: &mut Imported) -> Result<()> {
        let mut zip = std::fs::File::open(zip).context("打不开这个文件").and_then(|f| Archive::open(f).context("不是 zip 文件"))?;
        let names = zip.names();
        let known = |n: &str| [RECENT, RESULTS, SEEN, UI, LAYOUT, NOTES, recorder::FILE].contains(&n) || account(n).is_some() || is_log(n);
        if !names.iter().any(|n| known(n)) {
            // a zip of the game's replays, taken for a backup (seen 2026-12-16)
            if names.iter().any(|n| radar_core::live::replay::is_replay(std::path::Path::new(n))) {
                bail!("这是录像压缩包，不是备份；解压到游戏的 replays 目录，再点「导入录像」");
            }
            bail!("不是海猴通鉴的备份");
        }
        let mut read = |name: &str| zip.read(name).with_context(|| format!("备份里的 {name} 坏了"));
        let Incoming { mut theirs, result_rows, logs, settings, conflicts } = self.incoming(&names, &mut read)?;
        let mut battles = BTreeSet::new();

        let extra = self.stage_other(&names, known, &mut read)?;
        let read = |name: &str| extra.get(name).with_context(|| format!("导入临时文件 {name} 找不到"))?.read();

        // logs first: by the time a row or a result is here, so is the log it goes with
        // Notes have their own cross-process lock. Merge first so a locked or unreadable local
        // notebook leaves all the battles untouched, without holding the lock during other writes.
        if names.iter().any(|n| n == NOTES) {
            (added.notes, added.notes_changed) = self.merge_notes(&read(NOTES)?)?;
        }
        for (name, id, file) in logs {
            if !conflicts.contains(&id) && self.publish(name, file)? {
                battles.insert(id);
                added.logs += 1;
                added.battles = battles.len();
            }
        }
        if !result_rows.is_empty() {
            added.results = self.merge_results(result_rows, &conflicts)?;
        }
        if names.iter().any(|n| n == RECENT) {
            theirs.retain(|r| !conflicts.contains(&r.id));
            let ids = self.recent.merge(theirs).context("近期战绩没存上")?;
            added.rows = ids.len();
            battles.extend(ids);
            added.battles = battles.len();
        }
        if names.iter().any(|n| n == SEEN) {
            added.seen = self.merge_seen(&read(SEEN)?, &conflicts)?;
        }

        // the openings 个人修正 holds the results against; those of another model are left out (`recorder::add`)
        if names.iter().any(|n| n == recorder::FILE) {
            let mut new = recorder::parse(&read(recorder::FILE)?);
            new.retain(|o| !conflicts.contains(&o.id));
            let openings = recorder::add(&self.data.join(recorder::FILE), new).context("个人修正没存上")?;
            added.personal += usize::from(openings > 0);
        }
        let adapters: Vec<&String> = names.iter().filter(|n| account(n).is_some()).collect();
        let mut swap = || {
            for name in &adapters {
                added.personal += self.merge_personal(name, &read(name)?)?;
            }
            anyhow::Ok(())
        };
        match &self.learner {
            Some(learner) if !adapters.is_empty() => learner.swapping(swap),
            _ => swap(),
        }?;

        for (name, staged) in settings {
            added.ui |= self.publish(name, staged)?;
        }
        Ok(())
    }

    /// The backup's 玩家备注 merged into the ones here (`Notes::merge`). Returns how many people changed and whether
    /// anything in `notes.json` (including custom tags alone) changed. Notes here that cannot be read are not written
    /// over. The window reads the file again once told of the import.
    fn merge_notes(&self, theirs: &[u8]) -> Result<(usize, bool)> {
        let Ok(theirs) = Notes::parse(theirs) else { return Ok((0, false)) };
        let _lock = Notes::lock(&self.data).context("本机的玩家备注读不了")?;
        let mut mine = Notes::read(&self.data).context("本机的玩家备注读不了")?;
        let before = mine.clone();
        let changed = mine.merge(theirs);
        let wrote = mine != before;
        if wrote {
            mine.write(&self.data).context("玩家备注没存上")?;
        }
        Ok((changed, wrote))
    }

    fn stage(&self, name: &str, bytes: &[u8]) -> Result<Staged> {
        let to = self.data.join(name);
        let parent = to.parent().unwrap_or(&self.data);
        if !radar_core::own::under(&self.data, parent) {
            bail!("{} 不是本程序自己的目录", parent.display());
        }
        std::fs::create_dir_all(&self.data).context("数据目录写不了")?;
        let (path, mut file) = unique_tmp(&self.data, "backup-import").context("导入临时文件写不了")?;
        let staged = Staged(path);
        let saved = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        saved.with_context(|| format!("{name} 写不进数据目录"))?;
        Ok(staged)
    }

    /// Link the complete file without replacing a log or settings saved while the zip was being read.
    fn publish(&self, name: &str, staged: Staged) -> Result<bool> {
        match self.publish_with(name, staged, |a, b| std::fs::hard_link(a, b)) {
            Ok(()) => Ok(true),
            Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|io| io.kind() == ErrorKind::AlreadyExists) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn publish_with(&self, name: &str, staged: Staged, link: impl FnOnce(&Path, &Path) -> std::io::Result<()>) -> Result<()> {
        let to = self.data.join(name);
        let parent = to.parent().unwrap_or(&self.data);
        let not_own = || std::io::Error::new(ErrorKind::InvalidInput, format!("{} 不是本程序自己的目录", parent.display()));
        let res = (|| -> std::io::Result<()> {
            if !radar_core::own::under(&self.data, parent) {
                return Err(not_own());
            }
            std::fs::create_dir_all(parent)?;
            if !radar_core::own::under(&self.data, parent) {
                return Err(not_own());
            }
            match link(&staged.0, &to) {
                Err(e) if hard_link_unsupported(&e) => {
                    let mut source = std::fs::File::open(&staged.0)?;
                    let mut dest = std::fs::OpenOptions::new().write(true).create_new(true).open(&to)?;
                    if let Err(e) = std::io::copy(&mut source, &mut dest).and_then(|_| dest.sync_all()) {
                        drop(dest);
                        let _ = radar_core::own::remove_file(&to);
                        return Err(e);
                    }
                    Ok(())
                }
                result => result,
            }
        })();
        res.with_context(|| format!("{name} 写不进数据目录"))
    }

    /// The results of battles that have none here. Returns how many.
    fn merge_results(&self, theirs: Map<String, Value>, conflicts: &HashSet<String>) -> Result<usize> {
        let _held = self.results.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.data.join(RESULTS);
        let mut mine = match std::fs::read(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
            // as `history::list`: results that cannot be read now are not written over
            read => match read.ok().and_then(|b| serde_json::from_slice::<Map<String, Value>>(&b).ok()) {
                Some(mine) => mine,
                None => {
                    eprintln!("本机的 {RESULTS} 现在读不了，备份里的对局结果没有并进来");
                    return Ok(0);
                }
            },
        };
        let before = mine.len();
        for (id, result) in theirs {
            if radar_core::history::is_id(&id) && !conflicts.contains(&id) {
                mine.entry(id).or_insert(result);
            }
        }
        let added = mine.len() - before;
        if added > 0 {
            radar_core::cache::replace(&path, Value::Object(mine).to_string()).context("对局结果没存上")?;
        }
        Ok(added)
    }

    /// The lines of battles that have none here, added at the end of the table as its owner adds them. Returns how many.
    fn merge_seen(&self, theirs: &[u8], conflicts: &HashSet<String>) -> Result<usize> {
        let filtered;
        let theirs = if conflicts.is_empty() {
            theirs
        } else {
            filtered = theirs
                .split_inclusive(|&b| b == b'\n')
                .filter(|line| serde_json::from_slice::<radar_core::seen::Battle>(line).is_ok_and(|b| !conflicts.contains(&b.id)))
                .collect::<Vec<_>>()
                .concat();
            &filtered
        };
        match self.recent.seen_table() {
            Some(table) => table.merge_bytes(theirs).context("观察表没存上"),
            None => radar_core::seen::merge_file(&self.data.join(SEEN), theirs).context("观察表没存上"),
        }
    }

    /// The backup's personal correction for one account takes the place of the one here when it has learned from more
    /// battles (or there is none here). Returns 1 when it did. One learned under older rules is left out: the
    /// program would start it afresh anyway.
    fn merge_personal(&self, name: &str, theirs: &[u8]) -> Result<usize> {
        let learned = |bytes: &[u8]| personal::parse(bytes).ok().map(|p| (p.pre.n_battles, p.m5.n_battles));
        let Some(their) = learned(theirs) else { return Ok(0) };
        let path = self.data.join(name);
        let mine = match std::fs::read(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            // one that does not parse, or is from older rules, counts as having learned nothing, as `personal::read` takes it
            read => learned(&read.context("本机的个人修正读不了")?),
        };
        if mine.is_some_and(|mine| mine >= their) {
            return Ok(0);
        }
        radar_core::cache::replace(&path, theirs).context("个人修正没存上")?;
        Ok(1)
    }
}

impl Staged {
    fn read(&self) -> Result<Vec<u8>> {
        read_own(&self.0).context("导入临时文件读不了")
    }
}

impl Backup {
    fn stage_other<'a>(
        &self, names: &'a [String], known: impl Fn(&str) -> bool, mut read: impl FnMut(&str) -> Result<Vec<u8>>,
    ) -> Result<HashMap<&'a str, Staged>> {
        // Check the remaining inputs and local destinations before publishing the first battle.
        let mut extra = HashMap::new();
        for name in names.iter().map(String::as_str).filter(|n| known(n) && !is_log(n)) {
            let path = self.data.join(name);
            if matches!(name, UI | LAYOUT) { continue; }
            if !radar_core::own::absent(&path) {
                if !radar_core::own::file(&path) {
                    bail!("{} 不是普通文件", path.display());
                }
                if name != NOTES {
                    check_merge(&path, matches!(name, SEEN | recorder::FILE)).with_context(|| format!("本机的 {name} 无法合并"))?;
                }
            }
            if !matches!(name, RECENT | RESULTS) {
                extra.insert(name, self.stage(name, &read(name)?)?);
            }
        }
        Ok(extra)
    }
}

/// Open without creating, truncating or changing the file. On Windows a readable file can still
/// have a handle that forbids replacement. Ask for the access a rename needs, not just a read.
fn check_merge(path: &Path, append: bool) -> std::io::Result<()> {
    let mut open = std::fs::File::options();
    open.read(true).append(append);
    #[cfg(windows)]
    if !append {
        use std::os::windows::fs::OpenOptionsExt;
        const DELETE: u32 = 0x0001_0000;
        open.access_mode(windows_sys::Win32::Foundation::GENERIC_READ | DELETE);
    }
    open.open(path).map(drop)
}

/// The account of `personal-<account>.json`, the personal correction's file.
fn account(name: &str) -> Option<u64> {
    personal::account_of(name)
}

fn confirmed(row: &Row) -> Option<i64> {
    row.account.filter(|&id| id > 0 && !row.owner_inferred)
}

fn log_owner(name: &str, bytes: &[u8]) -> Option<i64> {
    let packed;
    let line = if name.ends_with(".pack") {
        packed = radar_core::log_pack::head(bytes).ok()?;
        packed.as_slice()
    } else {
        bytes.split(|&b| b == b'\n').next()?
    };
    let head: Value = serde_json::from_slice(line).ok()?;
    radar_core::history::battle_owner(&head["battle"]).0
}

fn read_own(p: &Path) -> std::io::Result<Vec<u8>> {
    if radar_core::own::absent(p) {
        return Err(std::io::Error::new(ErrorKind::NotFound, "文件不存在"));
    }
    if !radar_core::own::file(p) {
        return Err(std::io::Error::new(ErrorKind::InvalidInput, format!("{} 不是普通文件", p.display())));
    }
    std::fs::read(p)
}

/// Reads `name` from `data`, falling back to `.pack` when a `.jsonl` log was packed during `export`.
fn read_for_export(data: &Path, name: &str) -> std::io::Result<(String, Vec<u8>)> {
    let path = data.join(name);
    if is_log(name) {
        let parent = path.parent().unwrap_or(data);
        if !radar_core::own::under(data, parent) {
            return Err(std::io::Error::new(ErrorKind::InvalidInput, format!("{} 不是本程序自己的目录", parent.display())));
        }
    }
    match read_own(&path) {
        Ok(bytes) => Ok((name.to_string(), bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Some(base) = name.strip_suffix(".jsonl") {
                let packed = format!("{base}.pack");
                if let Ok(bytes) = read_own(&data.join(&packed)) {
                    return Ok((packed, bytes));
                }
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}

/// Whether a zip entry is a battle log directly under `live-log`: `live-log/<yyyymmdd_hhmmss>.(jsonl|pack)`.
fn is_log(name: &str) -> bool {
    let Some(file) = name.strip_prefix(LOGS).and_then(|n| n.strip_prefix('/')) else {
        return false;
    };
    file.strip_suffix(".jsonl")
        .or_else(|| file.strip_suffix(".pack"))
        .is_some_and(radar_core::history::is_id)
}

/// A log's path without its extensions: one battle's log has one, whatever format it is kept in.
fn stem(name: &str) -> &str {
    let file = name.rfind('/').map_or(0, |i| i + 1);
    name[file..].find('.').map_or(name, |dot| &name[..file + dot])
}

/// The battle a log is of, when it is named after one.
fn battle(log: &str) -> Option<String> {
    replay_id(&log[log.rfind('/').map_or(0, |i| i + 1)..]).map(str::to_owned)
}

/// The battle ids of recent.jsonl's lines.
fn ids(rows: &[u8]) -> impl Iterator<Item = String> + '_ {
    rows.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice::<Value>(l).ok()?.get("id")?.as_str().map(str::to_owned))
}

/// Only direct children can match account() or is_log(). Never publish a partial
/// archive over a previous backup if listing the directory fails, even mid-scan.
fn export_files(dir: &Path, prefix: &str, wanted: impl Fn(&str) -> bool) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        // Both sets of accepted names are ASCII.
        let Ok(name) = entry.file_name().into_string() else { continue };
        let name = format!("{prefix}{name}");
        if wanted(&name) && entry.file_type()?.is_file() {
            files.push(name);
        }
    }
    Ok(files)
}

fn export_logs(data: &Path) -> std::io::Result<Vec<String>> {
    let dir = data.join(LOGS);
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
        // As before, never follow a link or junction to a different directory.
        Ok(meta) if meta.is_dir() => export_files(&dir, &format!("{LOGS}/"), is_log),
        Ok(meta) if meta.is_file() => Err(ErrorKind::NotADirectory.into()),
        Ok(_) => Ok(Vec::new()),
    }
}

/// Every regular file in `dir` and below as `prefix/…/name`, the way a zip names it; links and junctions are skipped.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    if !radar_core::own::dir(dir) {
        return;
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else { continue };
        let path = format!("{prefix}/{name}");
        if ft.is_dir() {
            walk(&entry.path(), &path, out);
        } else if ft.is_file() {
            out.push(path);
        }
    }
}

fn unique_tmp(dir: &Path, prefix: &str) -> std::io::Result<(PathBuf, std::fs::File)> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let pid = std::process::id();
    for _ in 0..64 {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = dir.join(format!("{prefix}.{pid}.{n}.tmp"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(ErrorKind::AlreadyExists, "临时文件名冲突"))
}

fn is_windows_reserved(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

fn safe_segment(s: &str) -> bool {
    !s.is_empty() && !s.contains(':') && !s.ends_with(['.', ' ']) && !s.bytes().any(|b| b < 0x20) && !is_windows_reserved(s)
}

fn safe_export_zip(zip: &Path) -> bool {
    let Some(raw) = zip.to_str() else { return false };
    // `Path` drops a trailing slash, the rename at the end would not
    if raw.ends_with(['\\', '/']) || !zip.is_absolute() || !zip.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
        return false;
    }
    if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") || raw.starts_with("//?/") || raw.starts_with("//./") {
        return false;
    }
    let mut has_disk = false;
    for c in zip.components() {
        match c {
            std::path::Component::Prefix(p) => match p.kind() {
                std::path::Prefix::Disk(_) => has_disk = true,
                std::path::Prefix::UNC(server, share) => {
                    let (Some(srv), Some(shr)) = (server.to_str(), share.to_str()) else { return false };
                    // mixed-slash device paths like `\\?/...` parse as Prefix::UNC("?", ...)
                    if matches!(srv, "?" | ".") || !safe_segment(srv) || !safe_segment(shr) {
                        return false;
                    }
                }
                _ => return false,
            },
            std::path::Component::RootDir => {}
            std::path::Component::Normal(seg) => {
                let Some(s) = seg.to_str() else { return false };
                if !safe_segment(s) {
                    return false;
                }
            }
            std::path::Component::CurDir | std::path::Component::ParentDir => return false,
        }
    }
    let rest = if has_disk { &raw[2..] } else { raw };
    if rest.contains(':') || rest.split(['\\', '/']).any(|s| s == "." || s == "..") {
        return false;
    }
    let Some(fname) = zip.file_name().and_then(|n| n.to_str()) else { return false };
    safe_segment(fname)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_keeps_the_previous_zip_when_a_directory_cannot_be_listed() {
        let (data, mut backup) = folder("scan-error", &[(NOTES, "{}")]);
        let zip = data.join("previous.zip");
        // A missing log folder is normal before the first battle.
        backup.export(&zip, AT).unwrap();
        let previous = std::fs::read(&zip).unwrap();
        std::fs::write(data.join(NOTES), r#"{"custom":["test"]}"#).unwrap();
        std::fs::write(data.join(LOGS), "not a directory").unwrap();
        assert!(run(&backup, false, &zip)["error"].is_string());
        assert_eq!(std::fs::read(&zip).unwrap(), previous);
        backup.data = data.join("missing");
        assert!(run(&backup, false, &zip)["error"].is_string());
        assert_eq!(std::fs::read(&zip).unwrap(), previous);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn export_refuses_an_unreadable_data_or_log_listing() {
        use std::os::unix::fs::PermissionsExt;
        let (data, backup) = folder("scan-denied", &[("live-log/20261216_120000.jsonl", "one"), ("personal-123.json", "{}")]);
        let zip = data.join("previous.zip");
        backup.export(&zip, AT).unwrap();
        let previous = std::fs::read(&zip).unwrap();
        for dir in [data.join(LOGS), data.clone()] {
            let old = std::fs::metadata(&dir).unwrap().permissions();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o311)).unwrap();
            // A privileged test runner can still list the directory.
            let denied = std::fs::read_dir(&dir).is_err();
            let result = backup.export(&zip, AT);
            std::fs::set_permissions(&dir, old).unwrap();
            if denied {
                assert!(result.is_err());
                assert_eq!(std::fs::read(&zip).unwrap(), previous);
            }
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    fn suffixed(path: &Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    const AT: [u16; 6] = [2026, 12, 13, 21, 30, 0];

    /// A data folder holding `files`, and the backup over it as a server without `--personal` has it.
    fn folder(name: &str, files: &[(&str, &str)]) -> (PathBuf, Backup) {
        let data = std::env::temp_dir().join(format!("potato-radar-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        for (file, text) in files {
            let path = data.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(&data).unwrap();
        let backup = Backup::new(data.clone(), Arc::new(Recent::open(radar_core::recent::store::Store::open(data.join(RECENT)))), Arc::default(), None);
        (data, backup)
    }

    /// Every file below `data` but recent.jsonl with its text, by name; JSON lines as serde_json words them (a file
    /// written back has its keys in another order).
    fn files(data: &Path) -> Vec<(String, String)> {
        let mut names = Vec::new();
        walk(data, "", &mut names);
        names.sort();
        let text = |n: &String| std::fs::read_to_string(data.join(&n[1..])).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).map_or(l.to_string(), |v| v.to_string())).collect::<Vec<_>>().join("\n");
        names.iter().filter(|n| &n[1..] != RECENT).map(|n| (n.clone(), text(n))).collect()
    }

    /// recent.jsonl with a row for each id, all alike but for `damage`.
    fn rows(ids: &[&str], damage: f64) -> String {
        let fixture: Value = serde_json::from_str(include_str!("../../radar-core/tests/fixtures/recent_rows.json")).unwrap();
        let mut row = fixture["rows"][0].clone();
        row["damage"] = json!(damage);
        ids.iter().map(|id| {
            row["id"] = json!(id);
            format!("{row}\n")
        }).collect()
    }

    fn personal(pre: u64, m5: u64) -> String {
        json!({ "learned": personal::stamp(), "pre": { "n_battles": pre, "seen": ["x"] }, "m5": { "n_battles": m5 }, "kept": "as it was" }).to_string()
    }

    fn run(backup: &Backup, import: bool, zip: &Path) -> Value {
        serde_json::from_str(&backup.run(import, zip, AT)).unwrap()
    }

    #[test]
    fn a_backup_holds_the_users_own_files_and_nothing_that_can_be_fetched_again() {
        let (data, backup) = folder("export", &[
            (RECENT, &rows(&["20261212_025530", "20261101_000000"], 2.0)),
            (RESULTS, r#"{"20261212_025530":{"result":"win","duration":900}}"#),
            (UI, r#"{"width":900}"#),
            (NOTES, r#"{"people":{"1":{"tags":["大佬"]}}}"#),
            ("personal-2900000001.json", &personal(3, 2)),
            ("live-log/20261212_025530.jsonl", "{\"battle\":{}}\n"),
            ("live-log/20261213_010203.pack", ""),
            ("players.json", "{}"),
            ("clans.json", "{}"),
            ("expected.json", "{}"),
            ("ships-extra.json", "{}"),
            ("shiptool.json", "{}"),
            ("serve.log", "x"),
            ("personal-2900000001.json.tmp", "x"),
            ("model/app-1/win_live.json", "{}"),
        ]);
        let zip = data.join("海猴通鉴-备份-20261213.zip");
        let said = run(&backup, false, &zip);
        // three battles: two rows, one of them logged, and one log without a row
        assert_eq!((said["battles"].as_u64(), said["files"].as_u64(), said["bytes"].as_u64()), (Some(3), Some(7), Some(std::fs::metadata(&zip).unwrap().len())));
        let mut names = Archive::open(std::fs::File::open(&zip).unwrap()).unwrap().names();
        names.sort();
        assert_eq!(names, [RESULTS, "live-log/20261212_025530.jsonl", "live-log/20261213_010203.pack", NOTES, "personal-2900000001.json", RECENT, UI]);
        assert!(!suffixed(&zip, ".part").exists());
        // only a .zip is written, and a failure leaves nothing behind
        assert_eq!(run(&backup, false, &data.join(UI))["error"], "备份要存成 .zip");
        assert!(run(&backup, false, &data.join("no-such-folder").join("a.zip"))["error"].is_string());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn an_import_adds_what_is_missing_and_keeps_what_is_here() {
        let (from, theirs) = folder("from", &[
            (RECENT, &rows(&["20261201_000000", "20261202_000000"], 2.0)),
            (RESULTS, r#"{"20261201_000000":{"result":"win","duration":1},"20261202_000000":{"result":"loss","duration":2}}"#),
            (SEEN, "{\"id\":\"20261201_000000\",\"p\":[]}\n{\"id\":\"20261202_000000\",\"p\":[]}\n"),
            (UI, r#"{"width":900}"#),
            (NOTES, r#"{"people":{"1":{"tags":["海猴"],"text":"他的话"},"2":{"tags":["坑"]}},"custom":["打野王"]}"#),
            ("personal-2900000001.json", &personal(9, 4)),
            ("personal-2900000002.json", &personal(1, 1)),
            ("personal-2900000003.json", &personal(5, 5)),
            // learned before 2026-12-16, without the owner's own stats: not brought in
            ("personal-2900000004.json", r#"{"pre":{"n_battles":99},"m5":{"n_battles":99}}"#),
            ("live-log/20261201_000000.jsonl", "theirs 1\n"),
            ("live-log/20261202_000000.jsonl", "theirs 2\n"),
            ("live-log/20261203_000000.jsonl", "theirs 3\n"),
        ]);
        let zip = from.join("a.zip");
        assert!(run(&theirs, false, &zip)["error"].is_null());

        let (data, backup) = folder("into", &[
            (RECENT, &rows(&["20261201_000000"], 1.0)),
            (RESULTS, r#"{"20261201_000000":{"result":"draw","duration":7}}"#),
            (SEEN, "{\"id\":\"20261201_000000\",\"p\":[[1,1,1,500,10000,1,600]]}"), // cut off: no newline at its end
            (UI, r#"{"width":720}"#),
            (NOTES, r#"{"people":{"1":{"tags":["大佬"],"text":"我的话"}}}"#),
            ("personal-2900000001.json", &personal(2, 2)),
            ("personal-2900000002.json", &personal(1, 1)),
            ("live-log/20261201_000000.jsonl", "mine 1\n"),
            ("live-log/20261202_000000.pack", "mine 2, packed"),
        ]);
        let said = run(&backup, true, &zip);
        // battle 2 is new to 战绩, battle 3 to 历史; battle 2's log is here in another format
        assert_eq!(said, json!({ "battles": 2, "logs": 1, "rows": 1, "results": 1, "seen": 1, "notes": 2, "personal": 2, "ui": false, "other": true }));
        let read = |name: &str| std::fs::read_to_string(data.join(name)).unwrap();
        assert_eq!((read("live-log/20261201_000000.jsonl"), read("live-log/20261203_000000.jsonl")), ("mine 1\n".into(), "theirs 3\n".into()));
        assert!(!data.join("live-log/20261202_000000.jsonl").exists());
        let results: Value = serde_json::from_str(&read(RESULTS)).unwrap();
        assert_eq!(results, json!({ "20261201_000000": { "result": "draw", "duration": 7 }, "20261202_000000": { "result": "loss", "duration": 2 } }));
        assert_eq!(read(SEEN), "{\"id\":\"20261201_000000\",\"p\":[[1,1,1,500,10000,1,600]]}\n{\"id\":\"20261202_000000\",\"p\":[]}\n");
        assert_eq!(read(UI), r#"{"width":720}"#);
        // his tags gain theirs, their line comes in after his (both files before 小本本); someone new comes in whole
        let notes = Notes::read(&data).unwrap();
        let one = notes.get("1").unwrap();
        assert_eq!((one.tags.clone(), one.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>()), (vec!["大佬".into(), "海猴".into()], vec!["我的话", "他的话"]));
        assert_eq!((notes.get("2").unwrap().tags.clone(), notes.custom.clone()), (vec!["坑".to_string()], vec!["打野王".to_string()]));
        // the one that learned more, byte for byte; the same count keeps the one here; an account new here comes in
        assert_eq!([read("personal-2900000001.json"), read("personal-2900000002.json"), read("personal-2900000003.json")], [personal(9, 4), personal(1, 1), personal(5, 5)]);
        assert!(!data.join("personal-2900000004.json").exists());
        // the row here stays as it was, and the server's own copies have the new one without a restart
        let rows_of = |recent: &Recent| recent.rows().iter().map(|r| (r.id.clone(), r.damage)).collect::<Vec<_>>();
        assert_eq!(rows_of(&backup.recent), [("20261201_000000".to_string(), 1.0), ("20261202_000000".to_string(), 2.0)]);
        assert_eq!(rows_of(&Recent::open(radar_core::recent::store::Store::open(data.join(RECENT)))), rows_of(&backup.recent));

        // the same zip again: nothing comes in, no file changes
        let before = files(&data);
        assert_eq!(run(&backup, true, &zip), json!({ "battles": 0, "logs": 0, "rows": 0, "results": 0, "seen": 0, "notes": 0, "personal": 0, "ui": false, "other": false }));
        assert_eq!(files(&data), before);
        assert!(!data.join("backup-import.tmp").exists());
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn an_import_keeps_different_owners_at_the_same_second_apart() {
        let [log_only, row_only, both, same, guessed] = ["20261201_100000", "20261201_110000", "20261201_120000", "20261201_130000", "20261201_140000"];
        let (a, b) = (2_000_000_001i64, 2_000_000_002i64);
        let row = |id: &str, owner: i64, inferred: bool| {
            let mut r: Row = serde_json::from_str(&rows(&[id], 10000.0)).unwrap();
            (r.account, r.owner_inferred, r.log) = (Some(owner), inferred, Default::default());
            format!("{}\n", serde_json::to_string(&r).unwrap())
        };
        let log = |owner: i64| format!("{}\n", json!({"battle":{"allies":{"players":[{"is_self":true,"account_id":owner.to_string()}]},"win":{"margin":0.91}}}));
        let mine = row(log_only, a, false) + &row(both, a, false) + &row(same, a, false) + &row(guessed, a, true)
            + &row("20261201_150000", a, false);
        let (data, _) = folder("owners", &[(RECENT, &mine), (&format!("{LOGS}/{row_only}.jsonl"), &log(a))]);
        let table = Arc::new(radar_core::seen::Table::open(data.join(SEEN)));
        let store = radar_core::recent::store::Store::open(data.join(RECENT)).with_seen(table.clone());
        let backup = Backup::new(data.clone(), Arc::new(Recent::open(store)), Arc::default(), None);
        let mut out = Writer::new(Vec::new(), AT);
        out.add(RECENT, (row(row_only, b, false) + &row(both, b, false)).as_bytes()).unwrap();
        out.add(&format!("{LOGS}/{log_only}.pack"), &radar_core::log_pack::pack(log(b).as_bytes()).unwrap()).unwrap();
        for (id, owner) in [(both, b), (same, a), (guessed, b)] {
            out.add(&format!("{LOGS}/{id}.jsonl"), log(owner).as_bytes()).unwrap();
        }
        let ids = [log_only, row_only, both, same];
        let mut results: Map<String, Value> = ids.map(|id| (id.to_owned(), json!({"result":"win","duration":500}))).into_iter().collect();
        results.insert("20261201_150000".into(), json!({"result":"loss","duration":600,"account":b}));
        out.add(RESULTS, Value::Object(results).to_string().as_bytes()).unwrap();
        out.add(SEEN, ids.map(|id| format!("{}\n", json!({"id":id,"p":[[a,1,1,500,10000,1,600]]}))).concat().as_bytes()).unwrap();
        out.add(recorder::FILE, ids.map(|id| format!("{}\n", serde_json::to_string(&recorder::Opening::new(id, 0.7)).unwrap())).concat().as_bytes()).unwrap();
        let zip = data.join("accounts.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        for expected in [2, 0] {
            let said = run(&backup, true, &zip);
            assert_eq!(said["logs"], expected, "{said}");
            assert_eq!(said["rows"], 0);
            backup.recent.sync_now(&[], &data.join(LOGS));
        }
        let reopened = radar_core::recent::store::Store::open(data.join(RECENT));
        assert_eq!(reopened.rows(), backup.recent.rows());
        let find = |id: &str| reopened.rows().iter().find(|r| r.id == id);
        assert!(find(row_only).is_none());
        assert_eq!(find(same).unwrap().log.forecast(), Some(0.91));
        assert_eq!(confirmed(find(guessed).unwrap()), Some(b));
        let results: Value = serde_json::from_slice(&std::fs::read(data.join(RESULTS)).unwrap()).unwrap();
        assert!(results.get("20261201_150000").is_none(), "a result may be the only evidence of the foreign owner");
        let openings = recorder::openings(&data.join(recorder::FILE));
        for id in ids {
            assert_eq!((results.get(id).is_some(), table.has(id), openings.contains_key(id)), (id == same, id == same, id == same));
        }
        for id in [log_only, both] {
            assert_eq!(find(id).unwrap().log.forecast(), None);
            assert!(radar_core::history::read_head(&data.join(LOGS), id).is_none());
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_log_does_not_turn_an_unknown_owner_into_a_match() {
        use std::os::windows::fs::OpenOptionsExt;
        let id = "20261201_150000";
        let file = format!("{LOGS}/{id}.jsonl");
        let head = json!({"battle":{"allies":{"players":[{"is_self":true,"account_id":"2000000001"}]}}});
        let (data, backup) = folder("locked-owner", &[(&file, &head.to_string())]);
        let archive = |name: &str, account| {
            let mut r: Row = serde_json::from_str(&rows(&[id], 10000.0)).unwrap();
            r.account = Some(account);
            let mut out = Writer::new(Vec::new(), AT);
            out.add(RECENT, &serde_json::to_vec(&r).unwrap()).unwrap();
            let zip = data.join(name);
            std::fs::write(&zip, out.finish().unwrap()).unwrap();
            zip
        };
        let wrong = archive("other.zip", 2_000_000_002);
        let lock = std::fs::File::options().read(true).share_mode(0).open(data.join(&file)).unwrap();
        let first = run(&backup, true, &wrong);
        drop(lock);
        assert!(backup.recent.rows().is_empty(), "{first}");
        assert_eq!(run(&backup, true, &wrong)["rows"], 0);
        assert_eq!(run(&backup, true, &archive("own.zip", 2_000_000_001))["rows"], 1);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn readable_damaged_logs_allow_missing_rows_and_results_to_be_restored() {
        let ids = ["20261201_100000", "20261201_110000"];
        let (data, backup) = folder("damaged-head", &[("live-log/20261201_100000.jsonl", ""), ("live-log/20261201_110000.jsonl", "{\"battle\":")]);
        let mut out = Writer::new(Vec::new(), AT);
        let mut restored = String::new();
        for id in ids {
            let mut r: Row = serde_json::from_str(&rows(&[id], 12345.0)).unwrap();
            r.account = Some(2_000_000_001);
            restored += &format!("{}\n", serde_json::to_string(&r).unwrap());
        }
        out.add(RECENT, restored.as_bytes()).unwrap();
        let results: Map<String, Value> = ids.map(|id| (id.into(), json!({"result":"loss","duration":600}))).into_iter().collect();
        out.add(RESULTS, &serde_json::to_vec(&results).unwrap()).unwrap();
        let zip = data.join("restore.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();
        let said = run(&backup, true, &zip);
        assert_eq!(said["rows"], 2, "{said}");
        assert_eq!(said["results"], 2);
        assert_eq!(backup.recent.rows().len(), 2);
        assert_eq!(serde_json::from_slice::<Map<String, Value>>(&std::fs::read(data.join(RESULTS)).unwrap()).unwrap(), results);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_bad_crc_on_a_duplicate_log_does_not_abort_the_other_imports() {
        let bad = "live-log/20261201_100000.jsonl";
        let good = "live-log/20261201_110000.jsonl";
        let mine = r#"{"battle":{"allies":{"players":[{"is_self":true,"account_id":"2000000001"}]}}}"#;
        let (data, backup) = folder("duplicate-crc", &[(bad, mine)]);
        let mut out = Writer::new(Vec::new(), AT);
        out.add(bad, b"x").unwrap();
        out.add(good, b"{}\n").unwrap();
        let mut bytes = out.finish().unwrap();
        bytes[30 + bad.len()] ^= 1; // first stored payload, after local header and name
        let mut check = Archive::open(std::io::Cursor::new(&bytes)).unwrap();
        assert!(check.read(bad).unwrap_err().to_string().contains("CRC"));
        let zip = data.join("duplicate.zip");
        std::fs::write(&zip, &bytes).unwrap();
        let said = run(&backup, true, &zip);
        assert_eq!(said["logs"], 1, "{said}");
        assert_eq!(std::fs::read_to_string(data.join(bad)).unwrap(), mine);
        assert_eq!(std::fs::read(data.join(good)).unwrap(), b"{}\n");
        let (fresh, empty) = folder("missing-crc", &[]);
        assert!(run(&empty, true, &zip)["error"].is_string(), "a required log must still pass CRC");
        std::fs::remove_dir_all(fresh).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn an_empty_folder_takes_everything_and_then_equals_the_source() {
        let (from, theirs) = folder("whole", &[
            (RECENT, &rows(&["20261201_000000", "20261202_000000"], 2.0)),
            (RESULTS, r#"{"20261201_000000":{"result":"win","duration":1}}"#),
            (SEEN, "{\"id\":\"20261201_000000\",\"p\":[]}\n"),
            (UI, r#"{"width":900}"#),
            // as the window writes it, so the merged file is the same byte for byte
            (NOTES, &{
                let mut n = Notes::default();
                n.toggle("1", "a", "大佬", 0);
                serde_json::to_string(&n).unwrap()
            }),
            ("personal-2900000001.json", &personal(9, 4)),
            ("live-log/20261201_000000.jsonl", "theirs 1\n"),
            ("live-log/20261202_000000.pack", ""),
        ]);
        let zip = from.join("a.zip");
        run(&theirs, false, &zip);
        let (data, backup) = folder("empty", &[]);
        assert_eq!(run(&backup, true, &zip), json!({ "battles": 2, "logs": 2, "rows": 2, "results": 1, "seen": 1, "notes": 1, "personal": 1, "ui": true, "other": true }));
        std::fs::remove_file(&zip).unwrap();
        // the lock the notes were merged under (Notes::lock) stays, empty
        let mut got = files(&data);
        got.retain(|f| f.0 != "/notes.lock");
        assert_eq!(got, files(&from));
        assert_eq!(backup.recent.rows(), theirs.recent.rows());
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::remove_dir_all(&data).unwrap();
    }

    /// An export made while a log was being packed has it as .jsonl and .pack. Nothing here says who recorded it, and
    /// the second copy is not a log of this machine: the battle was dropped without a word (2026-12-31).
    #[test]
    fn a_battle_whose_log_is_in_the_zip_twice_still_comes_in() {
        let id = "20261215_100000";
        let head = |account: &str| format!("{{\"battle\":{{\"mode\":\"pvp\",\"allies\":{{\"players\":[{{\"is_self\":true,\"account_id\":\"{account}\"}}]}}}}}}\n");
        for owner in [None, Some("7")] {
            let (data, backup) = folder(&format!("log-twice-{}", owner.is_some()), &[]);
            let mut out = Writer::new(Vec::new(), AT);
            out.add(&format!("live-log/{id}.jsonl"), head(owner.unwrap_or_default()).as_bytes()).unwrap();
            out.add(&format!("live-log/{id}.pack"), b"packed").unwrap();
            out.add(RESULTS, format!("{{\"{id}\":{{\"result\":\"win\",\"duration\":600}}}}").as_bytes()).unwrap();
            let zip = data.join("a.zip");
            std::fs::write(&zip, out.finish().unwrap()).unwrap();
            let said = run(&backup, true, &zip);
            assert_eq!((said["battles"].as_u64(), said["logs"].as_u64(), said["results"].as_u64()), (Some(1), Some(1), Some(1)), "{said}");
            assert!(data.join(format!("live-log/{id}.jsonl")).exists() && !data.join(format!("live-log/{id}.pack")).exists());
            std::fs::remove_dir_all(data).unwrap();
        }
    }

    #[test]
    fn a_bad_required_entry_does_not_leave_earlier_logs_or_temp_files() {
        let first = "live-log/20261222_100000.jsonl";
        let (data, backup) = folder("late-crc", &[]);
        let zip = data.join("bad.zip");
        for bad in ["live-log/20261222_110000.jsonl", SEEN, NOTES, recorder::FILE, "personal-2900000001.json", LAYOUT] {
            let mut out = Writer::new(Vec::new(), AT);
            out.add(first, b"first").unwrap();
            out.add(bad, b"second").unwrap();
            out.add(RECENT, rows(&["20261222_100000"], 100.).as_bytes()).unwrap();
            let mut bytes = out.finish().unwrap();
            let pos = bytes.windows(6).position(|w| w == b"second").unwrap();
            bytes[pos] ^= 1;
            let mut check = Archive::open(std::io::Cursor::new(&bytes)).unwrap();
            assert_eq!(check.read(first).unwrap(), b"first");
            assert!(check.read(bad).unwrap_err().to_string().contains("CRC"));
            std::fs::write(&zip, &bytes).unwrap();
            let said = run(&backup, true, &zip);
            assert!(said["error"].as_str().unwrap().contains(bad), "{said}");
            assert!(said.get("partial").is_none());
            assert!(backup.recent.rows().is_empty());
            assert_eq!(std::fs::read_dir(&data).unwrap().count(), 1, "{bad} should leave only the zip");
        }
        std::fs::remove_dir_all(data).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_notebook_stops_before_importing_any_battles() {
        use std::os::windows::fs::OpenOptionsExt;
        let log = "live-log/20261221_120000.jsonl";
        let (from, donor) = folder("locked-note-source", &[
            (RECENT, &rows(&["20261221_120000"], 23456.)),
            (log, "{}\n"),
            (RESULTS, r#"{"20261221_120000":{"result":"win","duration":600}}"#),
            (NOTES, r#"{"people":{"123":{"name":"Synthetic","tags":["Team"]}}}"#),
        ]);
        let zip = from.join("ordinary.zip");
        assert!(run(&donor, false, &zip)["error"].is_null());
        let (data, backup) = folder("locked-note", &[(NOTES, "{}")]);
        let lock = std::fs::File::options().read(true).share_mode(0).open(data.join(NOTES)).unwrap();
        let said = run(&backup, true, &zip);
        drop(lock);
        assert_eq!(said["error"], "本机的玩家备注读不了");
        assert!(said.get("partial").is_none());
        assert!(backup.recent.rows().is_empty());
        assert!([log, RECENT, RESULTS].iter().all(|file| !data.join(file).exists()));
        assert!(std::fs::read_dir(&data).unwrap().flatten().all(|e| matches!(e.file_name().to_str(), Some(NOTES | "notes.lock"))));
        let retry = run(&backup, true, &zip);
        for key in ["battles", "logs", "rows", "results", "notes"] {
            assert_eq!(retry[key], 1, "{retry}");
        }
        std::fs::remove_dir_all(from).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn an_io_error_during_publication_reports_only_completed_writes_and_can_be_retried() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::{Duration, Instant};
        let (data, backup) = folder("locked-swap", &[(RECENT, &rows(&["20261221_120000"], 100.))]);
        let zip = data.join("late.zip");
        let log = "live-log/20261221_130000.jsonl";
        let mut out = Writer::new(Vec::new(), AT);
        out.add(log, b"{}\n").unwrap();
        out.add(RESULTS, br#"{"20261221_130000":{"result":"win","duration":600}}"#).unwrap();
        out.add(RECENT, rows(&["20261221_130000"], 300.).as_bytes()).unwrap();
        std::fs::write(&zip, out.finish().unwrap()).unwrap();
        // Permit reads and writes but not the final rename over recent.jsonl.
        let before = backup.recent.rows();
        let path = data.join(RECENT);
        let lock_for_rename = || std::fs::File::options().read(true).share_mode(3).open(&path).unwrap();
        let lock = lock_for_rename();
        let said = run(&backup, true, &zip);
        drop(lock);
        assert!(said["error"].is_string() && said.get("partial").is_none(), "{said}");
        assert!(!data.join(log).exists() && !data.join(RESULTS).exists());
        assert_eq!(backup.recent.rows(), before);
        assert_eq!(radar_core::recent::store::Store::open(path.clone()).rows(), before);

        // Now take the same lock only after the first log has been published. /history's results
        // lock holds the import between that write and the swap of recent.jsonl.
        let said = std::thread::scope(|s| {
            let held = backup.results.lock().unwrap();
            let import = s.spawn(|| run(&backup, true, &zip));
            let until = Instant::now() + Duration::from_secs(10);
            while !data.join(log).exists() {
                assert!(Instant::now() < until && !import.is_finished());
                std::thread::sleep(Duration::from_millis(5));
            }
            let _lock = lock_for_rename();
            drop(held);
            import.join().unwrap()
        });
        assert_eq!(said["partial"], true, "{said}");
        assert!(said["error"].as_str().unwrap().contains("已导入部分"));
        assert_eq!((said["logs"].as_u64(), said["rows"].as_u64()), (Some(1), Some(0)));
        assert_eq!(said["battles"], 1);
        assert_eq!(said["results"], 1);
        assert_eq!(std::fs::read(data.join(log)).unwrap(), b"{}\n");
        assert_eq!(backup.recent.rows(), before);
        assert_eq!(radar_core::recent::store::Store::open(path.clone()).rows(), before);
        let retry = run(&backup, true, &zip);
        assert_eq!(retry["logs"], 0, "{retry}");
        assert_eq!(retry["rows"], 1, "{retry}");
        assert_eq!(backup.recent.rows().len(), 2);
        assert_eq!(radar_core::recent::store::Store::open(path).rows(), backup.recent.rows());
        assert_eq!(run(&backup, true, &zip)["battles"], 0);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_file_that_is_no_backup_changes_nothing() {
        let (data, backup) = folder("not", &[(RECENT, &rows(&["20261201_000000"], 2.0))]);
        let before = files(&data);
        let other = data.join("other.zip");
        let mut zip = Writer::new(Vec::new(), AT);
        // names that would land outside live-log, and a stranger's file
        for name in ["live-log/../players.json", "live-log//x", "live-log/C:/x", "live-log\\x", "live-logs/x", "readme.txt"] {
            zip.add(name, b"x").unwrap();
            assert!(!is_log(name), "{name}");
        }
        std::fs::write(&other, zip.finish().unwrap()).unwrap();
        assert_eq!(run(&backup, true, &other)["error"], "不是海猴通鉴的备份");
        std::fs::write(&other, "not a zip at all, but long enough to look for a directory in").unwrap();
        assert_eq!(run(&backup, true, &other)["error"], "不是 zip 文件");
        assert_eq!(run(&backup, true, &data.join("none.zip"))["error"], "打不开这个文件");
        std::fs::remove_file(&other).unwrap();
        assert_eq!(files(&data), before);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn logs_are_told_apart_by_battle_not_by_format() {
        assert_eq!((stem("live-log/20261201_000000.jsonl"), stem("live-log/20261201_000000.pack.gz"), stem("live-log/15.11/a")), ("live-log/20261201_000000", "live-log/20261201_000000", "live-log/15.11/a"));
        assert_eq!((battle("live-log/20261201_000000.jsonl"), battle("live-log/notes.txt")), (Some("20261201_000000".into()), None));
        assert_eq!((account("personal-2900000001.json"), account("personal-2900000001.json.tmp"), account("personal-x.json")), (Some(2900000001), None, None));
    }

    #[test]
    fn export_skips_tmp_files_and_reads_packed_fallback() {
        let (data, backup) = folder("export_pack", &[
            ("live-log/20261212_025530.jsonl", "{\"battle\":{}}\n"),
            ("live-log/20261213_010203.pack.tmp", "half"),
        ]);
        let zip = data.join("out.zip");
        let said = run(&backup, false, &zip);
        assert!(said["error"].is_null(), "{said}");
        let names = Archive::open(std::fs::File::open(&zip).unwrap()).unwrap().names();
        assert_eq!(names, ["live-log/20261212_025530.jsonl"]);

        // Simulate `Settler::pack` converting `.jsonl` to `.pack` after listing
        std::fs::remove_file(data.join("live-log/20261212_025530.jsonl")).unwrap();
        std::fs::write(data.join("live-log/20261212_025530.pack"), b"PACKED").unwrap();
        let (entry, bytes) = read_for_export(&data, "live-log/20261212_025530.jsonl").unwrap();
        assert_eq!(entry, "live-log/20261212_025530.pack");
        assert_eq!(bytes, b"PACKED");
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn write_new_falls_back_on_windows_unsupported_hard_link_errors() {
        let (data, backup) = folder("write_new_fallback", &[]);
        let write_new = |name, bytes: &[u8], code| {
            backup.publish_with(name, backup.stage(name, bytes).unwrap(), |_, _| Err(std::io::Error::from_raw_os_error(code)))
        };
        // ERROR_INVALID_FUNCTION (1, FAT32/exFAT) and ERROR_NOT_SUPPORTED (50, SMB/network)
        write_new("live-log/20261215_000001.jsonl", b"first\n", 1)
            .expect("os error 1 should fall back to create_new");
        assert_eq!(std::fs::read_to_string(data.join("live-log/20261215_000001.jsonl")).unwrap(), "first\n");
        assert!(!data.join("backup-import.tmp").exists());

        write_new("live-log/20261215_000002.jsonl", b"second\n", 50)
            .expect("os error 50 should fall back to create_new");
        assert_eq!(std::fs::read_to_string(data.join("live-log/20261215_000002.jsonl")).unwrap(), "second\n");
        assert!(!data.join("backup-import.tmp").exists());

        // Existing file must never be overwritten even on fallback
        let err = write_new("live-log/20261215_000001.jsonl", b"overwrite\n", 1)
            .unwrap_err();
        assert_eq!(err.downcast_ref::<std::io::Error>().map(|io| io.kind()), Some(ErrorKind::AlreadyExists));
        assert_eq!(std::fs::read_to_string(data.join("live-log/20261215_000001.jsonl")).unwrap(), "first\n");
        assert!(!data.join("backup-import.tmp").exists());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn importing_custom_note_tags_only_reports_other_true() {
        let (data, backup) = folder("custom_tags_only", &[]);
        let zip = data.join("tags.zip");
        let mut out = Writer::new(Vec::new(), AT);
        out.add(NOTES, br#"{"custom":["audit-custom-tag"],"people":{}}"#).unwrap();
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let said = run(&backup, true, &zip);
        assert!(said["error"].is_null(), "{said}");
        // Notes::merge counts a new custom tag as one change (audit c03-10)
        assert_eq!(said["notes"], 1);
        assert_eq!(said["other"], true, "custom-tag-only import should set other=true: {said}");
        assert!(Notes::read(&data).unwrap().custom.iter().any(|t| t == "audit-custom-tag"));

        // Re-importing the same zip changes nothing and reports other=false
        let said2 = run(&backup, true, &zip);
        assert_eq!(said2["other"], false, "repeat import should set other=false: {said2}");
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn importing_lesta_uncounted_random_keeps_its_recent_row_across_sync() {
        let id = "20261218_050000";
        let (src, _) = folder("uncounted_src", &[
            (RECENT, &rows(&[id], 12345.0)),
            (SEEN, &format!("{{\"id\":\"{id}\",\"win\":true,\"p\":[],\"uncounted\":true}}\n")),
        ]);
        let zip = src.join("uncounted.zip");
        let mut out = Writer::new(Vec::new(), AT);
        out.add(RECENT, rows(&[id], 12345.0).as_bytes()).unwrap();
        out.add(SEEN, format!("{{\"id\":\"{id}\",\"win\":true,\"p\":[],\"uncounted\":true}}\n").as_bytes()).unwrap();
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let data = std::env::temp_dir().join(format!("potato-radar-backup-uncounted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let table = Arc::new(radar_core::seen::Table::open(data.join(SEEN)));
        let store = radar_core::recent::store::Store::open(data.join(RECENT)).with_seen(table.clone());
        let backup = Backup::new(data.clone(), Arc::new(Recent::open(store)), Arc::default(), None);

        let said = run(&backup, true, &zip);
        assert!(said["error"].is_null(), "{said}");
        assert_eq!(said["rows"], 1);
        assert_eq!(said["seen"], 1);
        assert!(!table.not_random(id), "uncounted Lesta random battle must stay random in memory after import");

        // Syncing right after import (without restart) must NOT delete the Lesta random battle row.
        backup.recent.sync_now(&[], &data.join(LOGS));
        let kept = backup.recent.rows();
        assert_eq!(kept.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec![id]);

        std::fs::remove_dir_all(&src).unwrap();
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn is_log_and_import_reject_valid_battle_names_under_bad_folders() {
        let (data, backup) = folder("bad_dirs", &[(RECENT, &rows(&["20261201_000000"], 2.0))]);
        let before = files(&data);
        let deep = format!("live-log/{}20261216_110000.jsonl", "a/".repeat(200));
        let long_seg = format!("live-log/{}/20261216_110000.jsonl", "a".repeat(300));
        let bad = [
            "live-log/../20261216_110000.jsonl",
            "live-log/./20261216_110000.jsonl",
            "live-log//20261216_110000.jsonl",
            "live-log/C:/20261216_110000.jsonl",
            r"live-log/a\b/20261216_110000.jsonl",
            "live-log/DIR~1/20261216_110000.jsonl",
            "live-log/sub./20261216_110000.jsonl",
            "live-log/sub /20261216_110000.jsonl",
            "live-log/CON/20261216_110000.jsonl",
            "live-log/nul.txt/20261216_110000.jsonl",
            "live-log/a\x01b/20261216_110000.jsonl",
            "live-log/sub/20261216_110000.jsonl",
            &deep,
            &long_seg,
        ];
        let mut out = Writer::new(Vec::new(), AT);
        for name in bad {
            assert!(!is_log(name), "is_log should reject {name}");
            out.add(name, b"evil").unwrap();
        }
        let zip = data.join("bad.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();
        assert_eq!(run(&backup, true, &zip)["error"], "不是海猴通鉴的备份");
        std::fs::remove_file(&zip).unwrap();
        assert_eq!(files(&data), before);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn import_skips_already_exists_log_and_continues_merging() {
        let (data, backup) = folder("already_exists", &[]);
        // A pre-existing directory occupying the target log path triggers AlreadyExists on write_new
        std::fs::create_dir_all(data.join(LOGS).join("20261216_110000.jsonl")).unwrap();
        let mut out = Writer::new(Vec::new(), AT);
        out.add("live-log/20261216_110000.jsonl", b"bad\n").unwrap();
        out.add("live-log/20261216_120000.jsonl", b"good\n").unwrap();
        out.add(RESULTS, br#"{"20261216_120000":{"result":"win","duration":900}}"#).unwrap();
        let zip = data.join("dup.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let said = run(&backup, true, &zip);
        assert!(said["error"].is_null(), "{said}");
        assert_eq!(said["logs"], 1);
        assert_eq!(said["results"], 1);
        assert_eq!(std::fs::read_to_string(data.join(LOGS).join("20261216_120000.jsonl")).unwrap(), "good\n");
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn export_and_import_refuse_junctions_in_live_log() {
        // Export: junction inside live-log pointing outside + circular junction must not leak or recurse infinitely
        let dir = std::env::temp_dir().join(format!("potato-radar-backup-junc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("20261216_120000.jsonl"), "secret\n").unwrap();

        let data = dir.join("data");
        let logs = data.join(LOGS);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("20261216_110000.jsonl"), "mine\n").unwrap();
        radar_core::own::junction(&logs.join("ext"), &outside).unwrap();
        radar_core::own::junction(&logs.join("loop"), &logs).unwrap();

        let backup = Backup::new(data.clone(), Arc::new(Recent::open(radar_core::recent::store::Store::open(data.join(RECENT)))), Arc::default(), None);
        let zip = dir.join("out.zip");
        let said = run(&backup, false, &zip);
        assert!(said["error"].is_null(), "{said}");
        let names = Archive::open(std::fs::File::open(&zip).unwrap()).unwrap().names();
        assert_eq!(names, ["live-log/20261216_110000.jsonl"]);

        // Export when live-log itself is a junction: outside's files are not exported
        let data2 = dir.join("data2");
        std::fs::create_dir_all(&data2).unwrap();
        radar_core::own::junction(&data2.join(LOGS), &outside).unwrap();
        let backup2 = Backup::new(data2.clone(), Arc::new(Recent::open(radar_core::recent::store::Store::open(data2.join(RECENT)))), Arc::default(), None);
        let zip2 = dir.join("out2.zip");
        let said2 = run(&backup2, false, &zip2);
        assert!(said2["error"].is_null(), "{said2}");
        let names2 = Archive::open(std::fs::File::open(&zip2).unwrap()).unwrap().names();
        assert!(names2.is_empty(), "junction at live-log must not export outside files: {names2:?}");

        // Import when live-log is a junction to outside: must fail and write nothing into outside
        let mut out = Writer::new(Vec::new(), AT);
        out.add("live-log/20261216_130000.jsonl", b"injected\n").unwrap();
        let evil = dir.join("evil.zip");
        std::fs::write(&evil, out.finish().unwrap()).unwrap();
        let imp = run(&backup2, true, &evil);
        assert!(imp["error"].is_string(), "import through junction must fail: {imp}");
        assert!(!outside.join("20261216_130000.jsonl").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_rejects_unsafe_zip_paths_and_leaves_preexisting_part_alone() {
        let (data, backup) = folder("export_safe", &[(UI, r#"{"width":900}"#)]);
        for bad in [
            r"C:\x\target.exe:hidden.zip",
            r"C:\x\..\out.zip",
            r"C:\x\.\out.zip",
            r"\\.\C:\out.zip",
            r"\\?\C:\out.zip",
            r"C:\x\out.zip.",
            r"C:\x\out.zip ",
            r"C:\x.\out.zip",
            r"C:\x \out.zip",
            r"C:\x\CON.zip",
            r"C:\x\nul.zip",
            "out.zip",
        ] {
            let said = run(&backup, false, Path::new(bad));
            assert_eq!(said["error"], "备份要存成 .zip", "expected rejection for {bad}: {said}");
        }

        // Pre-existing <zip>.part must not be truncated or deleted on success or error
        let zip = data.join("ok.zip");
        let part = suffixed(&zip, ".part");
        std::fs::write(&part, "keep-part").unwrap();
        let said = run(&backup, false, &zip);
        assert!(said["error"].is_null(), "{said}");
        assert_eq!(std::fs::read_to_string(&part).unwrap(), "keep-part");

        let blocked = data.join("blocked.zip");
        std::fs::create_dir(&blocked).unwrap();
        let blocked_part = suffixed(&blocked, ".part");
        std::fs::write(&blocked_part, "keep-part-on-err").unwrap();
        let err = run(&backup, false, &blocked);
        assert!(err["error"].is_string());
        assert_eq!(std::fs::read_to_string(&blocked_part).unwrap(), "keep-part-on-err");
        assert!(!std::fs::read_dir(&data).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn import_rejects_non_canonical_personal_account_names() {
        assert_eq!(account("personal-2900000001.json"), Some(2_900_000_001));
        for bad in [
            "personal-+123.json",
            "personal-0123.json",
            "personal-0.json",
            "personal-.json",
            "personal-123456789012345678901.json",
        ] {
            assert_eq!(account(bad), None, "{bad}");
        }

        let (data, backup) = folder("personal_strict", &[]);
        let mut out = Writer::new(Vec::new(), AT);
        let p = personal(4, 3);
        out.add("personal-+123.json", p.as_bytes()).unwrap();
        out.add("personal-0123.json", p.as_bytes()).unwrap();
        out.add("personal-2900000001.json", p.as_bytes()).unwrap();
        let zip = data.join("p.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let said = run(&backup, true, &zip);
        assert!(said["error"].is_null(), "{said}");
        assert_eq!(said["personal"], 1);
        assert!(!data.join("personal-+123.json").exists());
        assert!(!data.join("personal-0123.json").exists());
        assert!(data.join("personal-2900000001.json").is_file());
        std::fs::remove_dir_all(&data).unwrap();
    }

    /// The openings 个人修正 holds the results against go with a backup; what is here stays, a battle under way beside the
    /// import loses nothing, and another model's are left out.
    #[test]
    fn a_backup_takes_the_openings_along() {
        let line = |id: &str, p: f64, model: &str| format!("{}\n", json!({ "id": id, "p": p, "model": model }));
        let now = personal::model();
        let theirs = line("20261201_000000", 0.4, now) + &line("20261202_000000", 0.5, now) + &line("20261203_000000", 0.6, "0000000000000000");
        let (from, backup) = folder("openings-from", &[(recorder::FILE, &theirs)]);
        let zip = from.join("a.zip");
        assert_eq!(run(&backup, false, &zip)["files"], 1);
        let (to, backup) = folder("openings-to", &[(recorder::FILE, &line("20261202_000000", 0.9, now))]);
        let file = to.join(recorder::FILE);
        let battle = std::thread::spawn({
            let file = file.clone();
            move || recorder::add(&file, vec![recorder::Opening::new("20261204_000000", 0.7)]).unwrap()
        });
        let said = run(&backup, true, &zip);
        assert_eq!((battle.join().unwrap(), &said["personal"], &said["other"]), (1, &json!(1), &json!(true)));
        let all = recorder::openings(&file);
        assert_eq!(all, [("20261201_000000".to_owned(), 0.4), ("20261202_000000".into(), 0.9), ("20261204_000000".into(), 0.7)].into());
        let said = run(&backup, true, &zip);
        assert_eq!((&said["personal"], &said["other"]), (&json!(0), &json!(false)));
        [from, to].into_iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn safe_export_zip_blocks_mixed_unc_and_reserved_segments_and_allows_normal_unc() {
        let (data, backup) = folder("export_safe_unc", &[(UI, r#"{"width":900}"#)]);
        for bad in [
            r"\\?/GLOBALROOT/Device/HarddiskVolume1/out.zip",
            r"\\?/UNC/127.0.0.1/c$/out.zip",
            r"\\./GLOBALROOT/Device/HarddiskVolume1/out.zip",
            r"\\./C:/out.zip",
            r"//?/C:/out.zip",
            r"//./C:/out.zip",
            r"\\\share\out.zip",
            r"C:\tmp\CON .zip",
            r"C:\tmp\out.zip\",
            "C:/tmp/out.zip/",
            r"C:\tmp\NUL   .zip",
            r"C:\CON\out.zip",
            r"C:\a\nul.txt\out.zip",
            r"C:\a\PRN \out.zip",
        ] {
            assert!(!safe_export_zip(Path::new(bad)), "expected safe_export_zip=false for {bad}");
            assert_eq!(run(&backup, false, Path::new(bad))["error"], "备份要存成 .zip", "{bad}");
        }
        for ok in [
            r"\\server\share\out.zip",
            r"\\192.168.1.10\backup\2026\out.zip",
            r"C:\tmp\out.zip",
            r"C:\tmp\console.zip",
        ] {
            assert!(safe_export_zip(Path::new(ok)), "expected safe_export_zip=true for {ok}");
        }
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn import_drops_non_id_keys_in_history_results() {
        let (data, backup) = folder("results_filter", &[]);
        let mut out = Writer::new(Vec::new(), AT);
        out.add(
            RESULTS,
            br#"{"20261216_120000":{"result":"win","duration":900},"../evil":{"result":"win","duration":1},"not-an-id":{"result":"loss","duration":2},"20261216_120000.jsonl":{"result":"win","duration":3}}"#,
        )
        .unwrap();
        let zip = data.join("r.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let said = run(&backup, true, &zip);
        assert!(said["error"].is_null(), "{said}");
        assert_eq!(said["results"], 1);
        let got: Value = serde_json::from_str(&std::fs::read_to_string(data.join(RESULTS)).unwrap()).unwrap();
        assert_eq!(got, json!({ "20261216_120000": { "result": "win", "duration": 900 } }));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn import_refuses_junction_at_ui_json() {
        let dir = std::env::temp_dir().join(format!("potato-radar-backup-ui-junc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();

        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let ui_link = data.join(UI);
        radar_core::own::junction(&ui_link, &outside).unwrap();

        let mut out = Writer::new(Vec::new(), AT);
        out.add(UI, br#"{"width":900}"#).unwrap();
        let zip = dir.join("ui.zip");
        std::fs::write(&zip, out.finish().unwrap()).unwrap();

        let backup = Backup::new(data.clone(), Arc::new(Recent::open(radar_core::recent::store::Store::open(data.join(RECENT)))), Arc::default(), None);
        let said = run(&backup, true, &zip);
        assert!(said["error"].is_string(), "import must refuse junction at ui.json: {said}");
        assert_eq!(std::fs::read(outside.join("keep.txt")).unwrap(), b"keep");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
        assert!(!radar_core::own::absent(&ui_link));

        // Dangling junction at ui.json must also be refused
        let outside2 = dir.join("outside2");
        std::fs::create_dir_all(&outside2).unwrap();
        let data2 = dir.join("data2");
        std::fs::create_dir_all(&data2).unwrap();
        let ui_dangling = data2.join(UI);
        radar_core::own::junction(&ui_dangling, &outside2).unwrap();
        std::fs::remove_dir(&outside2).unwrap();
        let backup2 = Backup::new(data2.clone(), Arc::new(Recent::open(radar_core::recent::store::Store::open(data2.join(RECENT)))), Arc::default(), None);
        let said2 = run(&backup2, true, &zip);
        assert!(said2["error"].is_string(), "import must refuse dangling junction at ui.json: {said2}");
        assert!(!outside2.exists());
        assert!(!radar_core::own::absent(&ui_dangling));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
