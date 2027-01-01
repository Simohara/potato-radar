//! The window edits it (read, change, write back, so an import in between is kept); 导入数据 merges a backup's in;
//! 导入好友分组 puts the game's contact groups on as tags.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub const FILE: &str = "notes.json";
/// Offered to every player before the user's own (user, 2026-12-17; "骂人的词不用"; "默认标签再加上脏车，白字").
pub const QUICK: [&str; 8] = ["大佬", "好队友", "海猴", "演员", "坑", "挂机", "脏车", "白字"];
/// Characters of a line, and of a tag the user makes.
pub const TEXT_MAX: usize = 100;
pub const TAG_MAX: usize = 8;

static NEXT_REV: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Notes {
    /// By account id.
    /// shortcut: the id alone, not the server too: WG's servers hand out ids in ranges of their own; key by server as
    /// well if two servers' ids ever meet.
    pub people: BTreeMap<String, Note>,
    /// The tags the user has made (and the game's groups imported), offered after `QUICK`.
    pub custom: Vec<String>,
    /// The tags offered first, as the user has put them in 标签; None until one is moved, or one of `QUICK` deleted:
    /// `QUICK`. A tag of `custom` that is not in it comes after.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// Monotonic generation bumped on every mutation/parse so UI caches can invalidate in O(1).
    #[doc(hidden)]
    #[serde(skip)]
    pub rev: u64,
}

impl PartialEq for Notes {
    fn eq(&self, other: &Self) -> bool {
        self.people == other.people && self.custom == other.custom && self.order == other.order
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    /// The name he had when last noted, for a person reading the file and for 小本本's list.
    pub name: String,
    pub tags: Vec<String>,
    /// Newest first.
    pub lines: Vec<Line>,
    /// The one line of text before 小本本 (2026-12-17): read, made the first line, never written again.
    #[serde(skip_serializing)]
    text: String,
    /// Unix seconds of the last change.
    pub at: u64,
}

/// A line written about him, and the battle it was written in.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Line {
    /// Unix seconds it was written.
    pub at: u64,
    pub text: String,
    /// The map's key as the game names it (`16_OC_bees_to_honey`), shown in the name 设置 picks; empty when unknown.
    pub map: String,
    /// The ship he had: its id, for its name in the window's language, and its English name to fall back on.
    pub ship: String,
    pub ship_name: String,
    /// A Lesta battle's ship: the same id can be another ship there, with Lesta's names.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lesta: bool,
}

impl Note {
    /// No two lines quite the same, so that each is found again by itself, whatever the others are by then: the newer
    /// of two goes a second later. A file read again comes out the same.
    fn tell_apart(&mut self) {
        for i in (0..self.lines.len()).rev() {
            while self.lines[i + 1..].contains(&self.lines[i]) {
                self.lines[i].at += 1;
            }
        }
    }
}

/// Where a line is written: the battle on show.
#[derive(Clone, Default, Debug)]
pub struct Place {
    pub map: String,
    pub ship: String,
    pub ship_name: String,
    pub lesta: bool,
}

impl Notes {
    /// None of it there yet: no notes. One that cannot be read is an error, so that nothing writes over it.
    pub fn read(dir: &Path) -> std::io::Result<Notes> {
        match std::fs::read(dir.join(FILE)) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Notes::default()),
            read => Ok(Notes::parse(&read?)?),
        }
    }

    /// Held across a read, change and write of `notes.json`: the window and an import (the server, another process)
    /// take turns, so neither loses the other's change. Let go when the file it returns is dropped.
    pub fn lock(dir: &Path) -> std::io::Result<std::fs::File> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("notes.lock");
        if !crate::own::absent(&path) && !crate::own::file(&path) {
            return Err(std::io::Error::new(ErrorKind::InvalidInput, format!("{} 不是普通文件", path.display())));
        }
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path)?;
        file.lock()?;
        Ok(file)
    }

    /// A file's notes, the old one line of text made the first line.
    pub fn parse(bytes: &[u8]) -> std::io::Result<Notes> {
        let mut notes: Notes = serde_json::from_slice(bytes).map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;
        for n in notes.people.values_mut() {
            let text = std::mem::take(&mut n.text);
            if !text.is_empty() {
                n.lines.insert(0, Line { at: n.at, text, ..Line::default() });
            }
            n.tell_apart();
        }
        notes.bump();
        Ok(notes)
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    fn bump(&mut self) {
        self.rev = NEXT_REV.fetch_add(1, Ordering::Relaxed);
    }

    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        crate::cache::replace(&dir.join(FILE), serde_json::to_vec(self).map_err(std::io::Error::other)?)
    }

    pub fn get(&self, account: &str) -> Option<&Note> {
        self.people.get(account)
    }

    /// Everyone noted, the last changed first: 小本本's list.
    pub fn recent(&self) -> Vec<(&str, &Note)> {
        let mut all: Vec<_> = self.people.iter().map(|(a, n)| (a.as_str(), n)).collect();
        all.sort_by(|a, b| b.1.at.cmp(&a.1.at).then(a.0.cmp(b.0)));
        all
    }

    /// The tags to offer: in the user's order, or the quick ones; then the user's own not among them.
    pub fn offered(&self) -> impl Iterator<Item = &str> {
        let first: Vec<&str> = self.order.as_ref().map_or_else(|| QUICK.to_vec(), |o| o.iter().map(String::as_str).collect());
        let rest: Vec<&str> = self.custom.iter().map(String::as_str).filter(|t| !first.contains(t)).collect();
        first.into_iter().chain(rest)
    }

    /// The one of his tags that is offered first: what his sticker says. One offered no more only if he has no other.
    pub fn top_tag<'a>(&'a self, note: &'a Note) -> Option<&'a str> {
        self.offered().find(|t| note.tags.iter().any(|g| g == t)).or_else(|| note.tags.first().map(String::as_str))
    }

    /// Offers `tag` right before `before`, or last when that one is not offered (any more).
    pub fn move_tag(&mut self, tag: &str, before: Option<&str>) {
        let mut all: Vec<String> = self.offered().map(String::from).collect();
        let Some(from) = all.iter().position(|t| t == tag) else { return };
        let tag = all.remove(from);
        let to = before.and_then(|b| all.iter().position(|t| t == b)).unwrap_or(all.len());
        all.insert(to, tag);
        self.order = Some(all);
        self.bump();
    }

    /// A tag of the user's own, offered from now on and put on nobody yet. Blank: nothing.
    pub fn new_tag(&mut self, tag: &str) {
        let tag = clean(tag, TAG_MAX);
        if !tag.is_empty() {
            self.offer(&tag);
        }
    }

    /// The tags shown on him to tick, in this order: the offered ones, then any of his that are neither.
    pub fn choices(&self, account: &str) -> Vec<&str> {
        let mut all: Vec<&str> = self.offered().collect();
        for tag in self.get(account).into_iter().flat_map(|n| &n.tags) {
            if !all.contains(&tag.as_str()) {
                all.push(tag);
            }
        }
        all
    }

    /// Puts `tag` on him, or takes it off.
    pub fn toggle(&mut self, account: &str, name: &str, tag: &str, now: u64) {
        self.change(account, name, now, |n| match n.tags.iter().position(|t| t == tag) {
            Some(i) => drop(n.tags.remove(i)),
            None => n.tags.push(tag.into()),
        });
    }

    /// A tag of the user's own: kept to be offered again, and put on him. Blank: nothing.
    pub fn make(&mut self, account: &str, name: &str, tag: &str, now: u64) {
        let tag = clean(tag, TAG_MAX);
        if tag.is_empty() {
            return;
        }
        self.offer(&tag);
        self.change(account, name, now, |n| {
            if !n.tags.contains(&tag) {
                n.tags.push(tag);
            }
        });
    }

    fn offer(&mut self, tag: &str) {
        if !self.offered().any(|t| t == tag) {
            self.custom.push(tag.into());
            self.bump();
        }
    }

    /// A new line on him, first. Blank: nothing.
    pub fn add(&mut self, account: &str, name: &str, text: &str, place: &Place, now: u64) {
        let text = clean(text, TEXT_MAX);
        if text.is_empty() {
            return;
        }
        let line = Line { at: now, text, map: place.map.clone(), ship: place.ship.clone(), ship_name: place.ship_name.clone(), lesta: place.lesta };
        self.change(account, name, now, |n| n.lines.insert(0, line));
    }

    /// His line `old` said anew; blank takes it away. Its time and battle stay. By the line, not its place: the file may
    /// not have the lines the window showed (a write failed, a backup came in). Not here any more: blank is nothing, and
    /// what was typed comes in as a line of its own, so it is not lost.
    pub fn edit(&mut self, account: &str, name: &str, old: &Line, text: &str, now: u64) {
        let text = clean(text, TEXT_MAX);
        let at = self.get(account).and_then(|n| n.lines.iter().position(|l| l == old));
        if at.is_none() && text.is_empty() {
            return;
        }
        self.change(account, name, now, |n| match at {
            Some(i) if text.is_empty() => drop(n.lines.remove(i)),
            Some(i) => n.lines[i].text = text,
            None => n.lines.insert(n.lines.partition_point(|l| l.at > old.at), Line { text, ..old.clone() }),
        });
    }

    /// One with neither tags nor lines is gone.
    fn change(&mut self, account: &str, name: &str, now: u64, f: impl FnOnce(&mut Note)) {
        let note = self.people.entry(account.into()).or_default();
        f(note);
        note.tell_apart();
        if !name.is_empty() {
            note.name = name.into();
        }
        note.at = now;
        if note.tags.is_empty() && note.lines.is_empty() {
            self.people.remove(account);
        }
        self.bump();
    }

    /// Removes a person entirely from 小本本.
    pub fn remove(&mut self, account: &str) {
        if self.people.remove(account).is_some() {
            self.bump();
        }
    }

    /// Drops `tag` from everyone and offers it no more, a quick one too, until it is made again; people left with no tag
    /// and no line leave 小本本. Returns `(people_who_lost_tag, people_who_left)`.
    pub fn drop_tag(&mut self, tag: &str) -> (usize, usize) {
        let (mut lost, mut left) = (0, 0);
        let listed = self.offered().any(|t| t == tag);
        self.people.retain(|_, n| {
            let before = n.tags.len();
            n.tags.retain(|t| t != tag);
            let had = n.tags.len() < before;
            if had {
                lost += 1;
            }
            let gone = n.tags.is_empty() && n.lines.is_empty();
            if had && gone {
                left += 1;
            }
            !gone
        });
        self.custom.retain(|t| t != tag);
        if self.offered().any(|t| t == tag) {
            self.order = Some(self.offered().filter(|t| *t != tag).map(String::from).collect());
        }
        if lost > 0 || listed {
            self.bump();
        }
        (lost, left)
    }

    /// offered from then on. Only adds: one taken off a group in the game keeps the tag until it is taken off here.
    /// Returns how many people changed.
    pub fn import(&mut self, groups: &[Group], now: u64) -> usize {
        let mut changed: HashSet<&str> = HashSet::new();
        let mut touched = false;
        for g in groups {
            // TAG_MAX limits typing a new tag. Imported names and existing targets need their full key:
            // dropping "Division-A" must never remove "Division-B" or an older "Division" tag.
            let tag = single_line(&g.tag);
            if tag.is_empty() {
                continue;
            }
            self.offer(&tag);
            for (account, name) in &g.people {
                if let Some(n) = self.people.get_mut(account) {
                    if n.tags.contains(&tag) {
                        // put on before the mod knew the names
                        if n.name.is_empty() && !name.is_empty() {
                            n.name = name.clone();
                            n.at = now;
                            touched = true;
                        }
                        continue;
                    }
                    n.tags.push(tag.clone());
                    if !name.is_empty() {
                        n.name = name.clone();
                    }
                    n.at = now;
                } else {
                    self.people.insert(account.clone(), Note { name: name.clone(), tags: vec![tag.clone()], lines: Vec::new(), text: String::new(), at: now });
                }
                touched = true;
                changed.insert(account.as_str());
            }
        }
        if touched {
            self.bump();
        }
        changed.len()
    }

    /// gain the backup's, his empty name takes the backup's, and its lines that are not here (by time and text) come in,
    /// in time order. The tags' order is the backup's only when none was made here. Returns how many people changed, at
    /// least 1 when only the tags offered did (so it is written).
    pub fn merge(&mut self, theirs: Notes) -> usize {
        let (offered, ordered) = (self.custom.len(), self.order.is_some());
        // before their tags: a quick one deleted there and made again is in their `custom` alone
        if !ordered {
            self.order = theirs.order;
        }
        // and those worn there: one deleted here would come back on people who are then in no group of 小本本
        let worn: std::collections::BTreeSet<String> = theirs.people.values().flat_map(|n| n.tags.iter().cloned()).collect();
        for tag in theirs.custom.into_iter().chain(worn) {
            self.offer(&tag);
        }
        let mut changed = 0;
        for (account, their) in theirs.people {
            let Some(mine) = self.people.get_mut(&account) else {
                self.people.insert(account, their);
                changed += 1;
                continue;
            };
            let before = mine.clone();
            if mine.name.is_empty() {
                mine.name = their.name;
            }
            for tag in their.tags {
                if !mine.tags.contains(&tag) {
                    mine.tags.push(tag);
                }
            }
            for line in their.lines {
                if !mine.lines.iter().any(|l| l.at == line.at && l.text == line.text) {
                    mine.lines.push(line);
                }
            }
            mine.lines.sort_by_key(|l| std::cmp::Reverse(l.at));
            if *mine != before {
                mine.at = mine.at.max(their.at);
                changed += 1;
            }
        }
        let out = changed.max(usize::from(self.custom.len() != offered || self.order.is_some() != ordered));
        if out > 0 {
            self.bump();
        }
        out
    }
}

/// A contact group of the game's (好友, 黑名单, or one of the user's own) as `PotatoRadarFriends` writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub tag: String,
    /// Account id and name.
    pub people: Vec<(String, String)>,
}

/// Maximum size of an ApeRadar `WatchList.json` accepted for import (16 MiB).
pub const WATCHLIST_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Deserialize, Default)]
#[serde(default)]
struct WatchEntry {
    name: String,
    status: String,
}

/// Parses an ApeRadar `WatchList.json` (`{ "<SERVER>": { "<account_id>": { "name": "...", "status": "..." } } }`)
/// into [`Group`]s ready for [`Notes::import`], one non-empty group per status in Positive / Negative / Cheater order.
/// Handles UTF-8 BOM, ApeRadar's `"Negtive"` spelling as well as `"Negative"`, and skips invalid / non-numeric IDs.
pub fn parse_aperadar_watchlist(bytes: &[u8], positive: &str, negative: &str, cheater: &str) -> std::io::Result<Vec<Group>> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let raw: BTreeMap<String, Option<BTreeMap<String, WatchEntry>>> =
        serde_json::from_slice(bytes).map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e))?;
    const SERVERS: [&str; 5] = ["RU", "EU", "NA", "ASIA", "CN"];
    if !raw.keys().any(|k| SERVERS.iter().any(|s| k.eq_ignore_ascii_case(s))) {
        return Err(std::io::Error::new(ErrorKind::InvalidData, "missing ApeRadar server sections (RU/EU/NA/ASIA/CN)"));
    }
    let mut buckets: [BTreeMap<String, String>; 3] = Default::default();
    for entries in raw.values().flatten() {
        for (id, entry) in entries {
            let id = id.trim();
            if !id.parse::<u64>().is_ok_and(|n| n > 0) {
                continue;
            }
            let idx = match entry.status.trim().to_ascii_lowercase().as_str() {
                "positive" => 0,
                "negtive" | "negative" => 1,
                "cheater" => 2,
                _ => continue,
            };
            let name = entry.name.trim();
            let slot = buckets[idx].entry(id.to_string()).or_default();
            if slot.is_empty() && !name.is_empty() {
                *slot = name.to_string();
            }
        }
    }
    let tags = [positive, negative, cheater];
    Ok(tags
        .into_iter()
        .zip(buckets)
        .filter(|(_, people)| !people.is_empty())
        .map(|(tag, people)| Group { tag: tag.to_string(), people: people.into_iter().collect() })
        .collect())
}

/// Reads an ApeRadar `WatchList.json` file read-only (capped at [`WATCHLIST_MAX_BYTES`]) and parses it into [`Group`]s.
pub fn read_aperadar_watchlist(path: &Path, positive: &str, negative: &str, cheater: &str) -> std::io::Result<Vec<Group>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(WATCHLIST_MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > WATCHLIST_MAX_BYTES {
        return Err(std::io::Error::new(ErrorKind::InvalidData, "WatchList.json exceeds size limit"));
    }
    parse_aperadar_watchlist(&bytes, positive, negative, cheater)
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One line, trimmed, at most `max` characters.
fn clean(text: &str, max: usize) -> String {
    single_line(text).chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(map: &str) -> Place {
        Place { map: map.into(), ship: "PASB018".into(), ship_name: "Iowa".into(), lesta: false }
    }

    #[test]
    fn tags_go_on_and_off_and_an_empty_note_is_gone() {
        let mut n = Notes::default();
        n.toggle("1", "a", "大佬", 10);
        n.toggle("1", "a2", "海猴", 11);
        assert_eq!(n.get("1").map(|x| (x.tags.clone(), x.name.as_str(), x.at)), Some((vec!["大佬".into(), "海猴".into()], "a2", 11)));
        n.toggle("1", "a2", "大佬", 12);
        n.toggle("1", "a2", "海猴", 12);
        assert!(n.people.is_empty());
    }

    #[test]
    fn lines_come_newest_first_and_a_blank_one_goes() {
        let mut n = Notes::default();
        n.add("2", "b", "  会报点\n很稳  ", &at("16_OC_bees_to_honey"), 13);
        n.add("2", "b", "第二局又遇到", &at("17_NA_fault_line"), 20);
        n.add("2", "b", " ", &at(""), 21);
        let lines = &n.get("2").unwrap().lines;
        assert_eq!(lines.iter().map(|l| (l.text.as_str(), l.at, l.map.as_str())).collect::<Vec<_>>(), [("第二局又遇到", 20, "17_NA_fault_line"), ("会报点 很稳", 13, "16_OC_bees_to_honey")]);
        assert_eq!(lines[0].ship_name, "Iowa");
        // a Lesta battle's ship keeps its realm (its name from Lesta's tables), and WG's writes nothing more than before
        let mut l = Notes::default();
        l.add("4", "d", "x", &Place { lesta: true, ..at("") }, 1);
        let back = Notes::parse(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert!(back.get("4").unwrap().lines[0].lesta);
        assert!(!String::from_utf8(serde_json::to_vec(&n).unwrap()).unwrap().contains("lesta"));
        let line = |n: &Notes, i: usize| n.get("2").unwrap().lines[i].clone();
        let (newest, oldest) = (line(&n, 0), line(&n, 1));
        n.edit("2", "b", &oldest, "会报点", 30);
        assert_eq!((n.get("2").unwrap().lines[1].text.as_str(), n.get("2").unwrap().lines[1].at), ("会报点", 13));
        n.edit("2", "b", &oldest, "", 31); // not there any more: nothing
        assert_eq!((n.get("2").unwrap().lines.len(), n.get("2").unwrap().at), (2, 30));
        n.edit("2", "b", &newest, "", 32);
        n.edit("2", "b", &newest, "改过的", 33); // but what was typed is kept, by its time
        assert_eq!((line(&n, 0).text.as_str(), line(&n, 0).at, line(&n, 1).at), ("改过的", 20, 13));
        for l in [line(&n, 0), line(&n, 1)] {
            n.edit("2", "b", &l, " ", 34);
        }
        assert!(n.people.is_empty());
        n.add("3", "c", &"字".repeat(150), &at(""), 15);
        assert_eq!(n.get("3").unwrap().lines[0].text.chars().count(), TEXT_MAX);
    }

    #[test]
    fn no_two_lines_are_quite_the_same() {
        let times = |n: &Notes| n.get("1").unwrap().lines.iter().map(|l| (l.text.clone(), l.at)).collect::<Vec<_>>();
        let same = |at: &[u64]| at.iter().map(|&t| ("x".to_string(), t)).collect::<Vec<_>>();
        let mut n = Notes::default();
        for _ in 0..3 {
            n.add("1", "a", "x", &at(""), 10);
        }
        assert_eq!(times(&n), same(&[12, 11, 10]));
        // one of the same second made to say the same as another
        n.add("1", "a", "y", &at(""), 12);
        let y = n.get("1").unwrap().lines[0].clone();
        n.edit("1", "a", &y, "x", 20);
        assert_eq!(times(&n), same(&[13, 12, 11, 10]));
        // a file with the same line three times, as one written before may have: told apart the same at every reading
        n.people.get_mut("1").unwrap().lines.iter_mut().for_each(|l| l.at = 10);
        let file = serde_json::to_vec(&n).unwrap();
        let read = Notes::parse(&file).unwrap();
        assert_eq!(times(&read), same(&[13, 12, 11, 10]));
        assert_eq!(read, Notes::parse(&file).unwrap());
    }

    #[test]
    fn a_tag_of_ones_own_is_offered_again_once() {
        let mut n = Notes::default();
        n.make("1", "a", " 打野王 ", 1);
        n.make("2", "b", "打野王", 2);
        n.make("2", "b", "大佬", 2); // a quick one is not kept twice
        n.make("2", "b", "   ", 2);
        assert_eq!(n.custom, ["打野王"]);
        assert_eq!(n.offered().count(), QUICK.len() + 1);
        assert_eq!(n.get("2").unwrap().tags, ["打野王", "大佬"]);
        n.make("3", "c", "一二三四五六七八九十", 3);
        assert_eq!(n.custom[1], "一二三四五六七八");
        // a tag of his that is offered no more is still there to take off
        n.people.get_mut("2").unwrap().tags.push("旧的".into());
        assert_eq!(n.choices("2")[QUICK.len()..], ["打野王", "一二三四五六七八", "旧的"]);
        assert_eq!(n.choices("9").len(), QUICK.len() + 2);
        // made before it became a quick one: offered once
        n.custom.push("脏车".into());
        assert_eq!(n.choices("9").iter().filter(|t| **t == "脏车").count(), 1);
        assert_eq!(n.recent().iter().map(|r| r.0).collect::<Vec<_>>(), ["3", "2", "1"]);
    }

    #[test]
    fn the_tags_keep_the_users_order_and_a_deleted_one_stays_away() {
        let said = |n: &Notes| n.offered().map(String::from).collect::<Vec<_>>();
        let mut n = Notes::default();
        n.new_tag(" 打野王 ");
        n.new_tag("  ");
        n.new_tag("大佬"); // offered already
        assert!(n.people.is_empty() && !serde_json::to_string(&n).unwrap().contains("order"), "untouched: written as before");
        n.move_tag("打野王", Some("大佬"));
        n.move_tag("海猴", None);
        n.move_tag("没有的", Some("大佬"));
        assert_eq!(said(&n), ["打野王", "大佬", "好队友", "演员", "坑", "挂机", "脏车", "白字", "海猴"]);
        // his sticker says the one offered first, whichever went on first
        for tag in ["坑", "大佬"] {
            n.toggle("1", "a", tag, 1);
        }
        assert_eq!(n.top_tag(n.get("1").unwrap()), Some("大佬"));
        // a quick one deleted is offered no more, the rest as they were; made again, it comes last
        assert_eq!(n.drop_tag("大佬"), (1, 0));
        n.drop_tag("打野王");
        assert_eq!(n.top_tag(n.get("1").unwrap()), Some("坑"));
        let back = Notes::parse(&serde_json::to_vec(&n).unwrap()).unwrap();
        assert_eq!((back == n, said(&back)), (true, ["好队友", "演员", "坑", "挂机", "脏车", "白字", "海猴"].map(String::from).to_vec()));
        n.make("2", "b", "大佬", 2);
        assert_eq!(said(&n).last().map(String::as_str), Some("大佬"));
        // a new machine takes the backup's order; one with an order of its own keeps it, and only gains the tags
        let mut fresh = Notes::default();
        fresh.new_tag("自己的");
        assert!(fresh.merge(Notes { people: BTreeMap::new(), ..n.clone() }) > 0);
        assert_eq!(said(&fresh), ["好队友", "演员", "坑", "挂机", "脏车", "白字", "海猴", "自己的", "大佬"]);
        let mut mine = Notes::default();
        mine.move_tag("坑", Some("大佬"));
        let before = said(&mine);
        assert_eq!(mine.merge(Notes { people: BTreeMap::new(), ..back }), 0);
        assert_eq!(said(&mine), before);
        // one deleted here that somebody in the backup wears is offered again, or nothing would list him
        mine.drop_tag("坑");
        let mut worn = Notes::default();
        worn.toggle("5", "e", "坑", 1);
        assert_eq!(mine.merge(worn), 1);
        assert_eq!(said(&mine).last().map(String::as_str), Some("坑"));
    }

    #[test]
    fn a_merge_adds_whoever_and_whatever_is_missing() {
        let mut mine = Notes::default();
        mine.toggle("1", "a", "大佬", 1);
        mine.add("1", "a", "我的话", &at("m"), 1);
        mine.toggle("2", "b", "坑", 1);
        let mut theirs = Notes::default();
        theirs.toggle("1", "a", "海猴", 5);
        theirs.add("1", "a", "我的话", &at("m"), 1); // the same line, from this machine before
        theirs.add("1", "a", "他的话", &at("m"), 5);
        theirs.add("2", "b", "补上的", &at("m"), 5);
        theirs.make("3", "c", "打野王", 5);
        assert_eq!(mine.merge(theirs.clone()), 3);
        let one = mine.get("1").unwrap();
        assert_eq!(one.tags, ["大佬", "海猴"]);
        assert_eq!(one.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["他的话", "我的话"]);
        assert_eq!(mine.get("2").unwrap().lines[0].text, "补上的");
        assert_eq!(mine.get("3").unwrap().tags, ["打野王"]);
        assert_eq!(mine.custom, ["打野王"]);
        // the same again changes nothing
        let once = mine.clone();
        assert_eq!(mine.merge(theirs), 0);
        assert_eq!(mine, once);
    }

    #[test]
    fn imported_group_names_that_share_a_prefix_stay_separate() {
        let group = |key: &str, id| crate::contacts::Read { key: format!("group_{key}"), people: vec![(id, format!("P{id}"))] };
        for (first, second, expected) in [
            ("Division-A", "Division-B", "Division-A"),
            ("IDS_CHAT_GROUP_IGNOR_LIST", "Blacklis", "Blacklist"),
            ("一二三四五六七八甲", "一二三四五六七八乙", "一二三四五六七八甲"),
        ] {
            let contacts = crate::contacts::Contacts { groups: vec![group(first, 1), group(second, 2)], ..Default::default() };
            let groups = contacts.groups("Friends", "Blacklist");
            let mut notes = Notes::default();
            // An older import may already have saved the shorter name.
            assert_eq!(notes.import(&groups[1..], 1), 1);
            assert_eq!(notes.import(&groups[..1], 2), 1);
            let mut restored = Notes::parse(&serde_json::to_vec(&notes).unwrap()).unwrap();
            assert_eq!(restored.import(&groups, 3), 0);
            assert_eq!(restored.get("1").unwrap().tags, [expected]);
            assert_eq!(restored.drop_tag(expected), (1, 1));
            assert_eq!(restored.get("2").unwrap().tags, [second]);
        }
    }

    #[test]
    fn watchlist_groups_can_share_an_existing_target() {
        let data = br#"{"EU":{"1":{"status":"Positive"},"2":{"status":"Negative"}}}"#;
        let groups = parse_aperadar_watchlist(data, "Division-A", "Division-A", "").unwrap();
        let mut notes = Notes::default();
        notes.new_tag("Division-A");
        assert_eq!(notes.custom, ["Division"]);
        assert_eq!(notes.import(&groups, 1), 2);
        assert_eq!(notes.custom, ["Division", "Division-A"]);
        assert_eq!(notes.drop_tag("Division-A"), (2, 2));
        assert_eq!(notes.custom, ["Division"]);
    }

    #[test]
    fn the_games_groups_come_in_as_tags() {
        let mut n = Notes::default();
        n.toggle("1", "a", "大佬", 1);
        let groups = [
            Group { tag: "好友".into(), people: vec![("1".into(), "a".into()), ("2".into(), "b".into())] },
            Group { tag: "黑名单".into(), people: vec![("3".into(), "c".into())] },
        ];
        assert_eq!(n.import(&groups, 5), 3);
        assert_eq!(n.get("1").unwrap().tags, ["大佬", "好友"]);
        assert_eq!(n.get("3").map(|x| (x.tags.clone(), x.name.as_str())), Some((vec!["黑名单".into()], "c")));
        assert_eq!(n.custom, ["好友", "黑名单"]);
        assert_eq!(n.import(&groups, 6), 0);
        // put on before the mod knew the names: a later import names them, and nobody's name is emptied
        let nameless = [Group { tag: "好友".into(), people: vec![("4".into(), String::new())] }];
        n.import(&nameless, 7);
        let named = [Group { tag: "好友".into(), people: vec![("4".into(), "d".into()), ("1".into(), String::new())] }];
        assert_eq!(n.import(&named, 8), 0);
        assert_eq!((n.get("4").unwrap().name.as_str(), n.get("1").unwrap().name.as_str()), ("d", "a"));
    }

    #[test]
    fn the_old_one_line_becomes_the_first_line_and_a_bad_file_is_not_none() {
        let old = r#"{"people":{"1":{"name":"a","tags":["大佬"],"text":"会报点","at":7}},"custom":[]}"#;
        let n = Notes::parse(old.as_bytes()).unwrap();
        let one = n.get("1").unwrap();
        assert_eq!((one.lines.len(), one.lines[0].text.as_str(), one.lines[0].at), (1, "会报点", 7));
        assert!(!serde_json::to_value(&n).unwrap()["people"]["1"].as_object().unwrap().contains_key("text"), "the old field is not written again");
        let dir = std::env::temp_dir().join(format!("potato-radar-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Notes::read(&dir).unwrap(), Notes::default());
        n.write(&dir).unwrap();
        assert_eq!(Notes::read(&dir).unwrap(), n);
        std::fs::write(dir.join(FILE), "{ half").unwrap();
        assert!(Notes::read(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn remove_and_drop_tag_clean_up_people_and_custom_tags() {
        let mut n = Notes::default();
        n.toggle("1", "a", "黑名单", 10);
        n.toggle("2", "b", "黑名单", 20);
        n.toggle("2", "b", "大佬", 20);
        n.toggle("3", "c", "黑名单", 30);
        n.add("3", "c", "放行", &at("m"), 30);
        n.make("4", "d", "黑名单", 40);
        n.make("4", "d", "自定义组", 40);

        // removing one person leaves everyone else and their order intact
        n.remove("missing");
        n.remove("4");
        assert!(n.get("4").is_none());
        assert_eq!(n.recent().iter().map(|r| r.0).collect::<Vec<_>>(), ["3", "2", "1"]);

        // dropping a missing tag changes nothing
        assert_eq!(n.drop_tag("不存在"), (0, 0));

        // dropping 黑名单: 1, 2, 3 lose it; only 1 has no other tag or line and leaves
        n.custom.push("黑名单".into());
        assert_eq!(n.drop_tag("黑名单"), (3, 1));
        assert!(n.get("1").is_none());
        assert_eq!(n.get("2").unwrap().tags, ["大佬"]);
        assert!(n.get("3").unwrap().tags.is_empty() && n.get("3").unwrap().lines.len() == 1);
        assert_eq!(n.recent().iter().map(|r| r.0).collect::<Vec<_>>(), ["3", "2"]);
        assert!(!n.custom.iter().any(|t| t == "黑名单"));
        assert!(n.custom.iter().any(|t| t == "自定义组"));
        assert_eq!(QUICK.len(), 8);
    }

    #[cfg(windows)]
    #[test]
    fn lock_refuses_junction_at_notes_lock() {
        let dir = std::env::temp_dir().join(format!("potato-radar-notes-lock-junc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (outside, data) = (dir.join("outside"), dir.join("data"));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        crate::own::junction(&data.join("notes.lock"), &outside).unwrap();
        assert_eq!(Notes::lock(&data).unwrap_err().kind(), ErrorKind::InvalidInput);
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);

        let (gone, data2) = (dir.join("gone"), dir.join("data2"));
        std::fs::create_dir_all(&gone).unwrap();
        std::fs::create_dir_all(&data2).unwrap();
        crate::own::junction(&data2.join("notes.lock"), &gone).unwrap();
        std::fs::remove_dir(&gone).unwrap();
        assert_eq!(Notes::lock(&data2).unwrap_err().kind(), ErrorKind::InvalidInput);
        assert!(!gone.exists());

        let ok_dir = dir.join("ok");
        assert!(Notes::lock(&ok_dir).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_10k_notes_is_compact_and_fast() {
        let dir = std::env::temp_dir().join(format!("potato-radar-notes-10k-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let people: Vec<(String, String)> = (100_000..110_000).map(|i| (i.to_string(), format!("player_{i}"))).collect();
        let groups = [Group { tag: "黑名单".into(), people }];
        let mut n = Notes::default();
        assert_eq!(n.import(&groups, 100), 10_000);
        let t0 = std::time::Instant::now();
        n.write(&dir).unwrap();
        let elapsed = t0.elapsed();
        let raw = std::fs::read(dir.join(FILE)).unwrap();
        assert!(!raw.contains(&b'\n'), "notes.json should be compact JSON, not pretty-printed ({} bytes)", raw.len());
        assert!(raw.len() < 1_200_000, "compact 10k notes.json too large: {} bytes", raw.len());
        assert_eq!(Notes::read(&dir).unwrap(), n);
        assert!(elapsed < std::time::Duration::from_millis(500), "10k Notes::write took {elapsed:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn aperadar_watchlist_parses_statuses_bom_and_imports_into_notes() {
        let json = "\u{feff}{\
            \"RU\": {},\
            \"EU\": {\"100\": {\"name\": \"GoodMate\", \"status\": \"Positive\"}},\
            \"NA\": {\"200\": {\"name\": \"AltSpell\", \"status\": \"Negative\"}},\
            \"ASIA\": {\
                \"9900000000000002\": {\"name\": \"Made_Up_Two\", \"status\": \"Cheater\"},\
                \"9900000000000001\": {\"name\": \"Made_Up_One\", \"status\": \"Negtive\"},\
                \"-1\": {\"name\": \":Bot:\", \"status\": \"Negtive\"},\
                \"0\": {\"name\": \"Zero\", \"status\": \"Cheater\"},\
                \"999\": {\"name\": \"Cleared\", \"status\": \"None\"}\
            },\
            \"CN\": null\
        }";
        let groups = parse_aperadar_watchlist(json.as_bytes(), "正面", "负面", "外挂/脚本").unwrap();
        assert_eq!(
            groups,
            vec![
                Group { tag: "正面".into(), people: vec![("100".into(), "GoodMate".into())] },
                Group { tag: "负面".into(), people: vec![("200".into(), "AltSpell".into()), ("9900000000000001".into(), "Made_Up_One".into())] },
                Group { tag: "外挂/脚本".into(), people: vec![("9900000000000002".into(), "Made_Up_Two".into())] },
            ]
        );
        let mut notes = Notes::default();
        assert_eq!(notes.import(&groups, 42), 4);
        assert_eq!(notes.get("9900000000000002").unwrap().tags, ["外挂/脚本"]);
        assert_eq!(notes.get("9900000000000001").unwrap().tags, ["负面"]);
        assert_eq!(notes.get("100").unwrap().tags, ["正面"]);
        assert!(notes.get("-1").is_none() && notes.get("0").is_none() && notes.get("999").is_none());
        // re-importing is idempotent
        assert_eq!(notes.import(&groups, 43), 0);

        // empty valid WatchList returns empty Vec
        let empty = br#"{"RU":{},"EU":{},"NA":{},"ASIA":{},"CN":{}}"#;
        assert!(parse_aperadar_watchlist(empty, "正面", "负面", "外挂/脚本").unwrap().is_empty());

        // unrelated JSON or broken JSON returns InvalidData
        assert_eq!(parse_aperadar_watchlist(br#"{"people":{},"custom":[]}"#, "正面", "负面", "外挂/脚本").unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(parse_aperadar_watchlist(br#"{"foo":{}}"#, "正面", "负面", "外挂/脚本").unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(parse_aperadar_watchlist(b"{broken", "正面", "负面", "外挂/脚本").unwrap_err().kind(), ErrorKind::InvalidData);
    }
}
