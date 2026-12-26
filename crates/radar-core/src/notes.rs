//! The window edits it (read, change, write back, so an import in between is kept); 导入数据 merges a backup's in;
//! 导入好友分组 puts the game's contact groups on as tags. A note's tags also carry 自动标记's 海猴 / 脏车 / 大佬 marks,
//! whose switches and lines live here; `hidden_tags` says whether an import from the game or from ApeRadar brought
//! someone in, without showing it.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

pub const FILE: &str = "notes.json";
/// Offered to every player before the user's own (user, 2026-12-17; "骂人的词不用"; "默认标签再加上脏车，白字").
pub const QUICK: [&str; 9] = ["大佬", "好队友", "海猴", "演员", "坑", "挂机", "脏车", "白字", "黑名单"];
/// The tag group of blacklisted players: game import and manual picks put this tag on them.
pub const BLACKLIST: &str = "黑名单";
/// The hidden tag on people imported from the game's contact list (so the imports can be filtered out later);
/// never drawn as a chip, a sticker or counted as a tag.
pub const FROM_GAME: &str = "from_game";
/// The hidden tag on people imported from an ApeRadar WatchList.json: a different source from `FROM_GAME`.
pub const FROM_APERADAR: &str = "from_aperadar";
/// Characters of a line, and of a tag the user makes.
pub const TEXT_MAX: usize = 100;
pub const TAG_MAX: usize = 8;

/// The three tags 自动标记 puts on, in the order of `AutoMark`'s rules.
pub const AUTO_TAGS: [&str; 3] = ["海猴", "脏车", "大佬"];

pub const MONKEY_XP: f64 = 1000.0;
pub const DIRTY_DIV3: f64 = 80.0;
/// 脏车 needs a win rate strictly above this percent too (not adjustable).
pub const DIRTY_WIN: f64 = 50.0;
pub const BOSS_XP: f64 = 1300.0;

/// Hybrid ships that can spot with a player-controlled aircraft squadron (`ships.json` 15.11.0 ids). Carriers and
/// submarines are recognized by their ship kind instead.
pub const DIRTY_HYBRIDS: [&str; 18] = [
    "3743364816", // Ise 伊势
    "3750705136", // Kearsarge 奇尔沙治
    "3666819056", // Kearsarge B 奇尔沙治B
    "3362732016", // AL Kearsarge AL奇尔沙治
    "4076812272", // Nebraska 内布拉斯加
    "4075763696", // Delaware 特拉华
    "4074715120", // Louisiana 路易斯安那
    "3341760496", // Bird Cry 鸟啸
    "3539941072", // Aki 安艺
    "3330225872", // Aki Golden 金色安艺
    "4276008656", // Tone 利根
    "3540956880", // Chikuma II 筑摩II
    "3530471120", // Chikuma II Golden 金色筑摩II
    "3320755920", // Chikuma Shō-Gō 筑摩·捷号
    "3550394160", // Hildebrand 希尔德布兰德
    "3445536208", // Komissar 科米萨尔
    "3529422672", // Amiral Lartigue 拉蒂格上将
    "3750639600", // Halford 哈尔福德
];

/// What 自动标记 looks at in one player's account stats.
#[derive(Clone, Copy, Default, Debug)]
pub struct AutoStats {
    pub avg_xp: Option<f64>,
    pub battles: Option<f64>,
    pub win_rate: Option<f64>,
    pub div3_battles: Option<f64>,
    /// This battle: whether he is in a three-player division. None until that is known.
    pub in_three: Option<bool>,
    /// This battle: whether his ship is an aircraft carrier, a submarine, or one of `DIRTY_HYBRIDS`.
    pub dirty_ship: bool,
}

/// 自动标记: reading a battle tags 海猴 (avg XP under its line), 脏车 (three-division share above its line, win rate
/// above `DIRTY_WIN`, in a three-player division this battle and sailing a carrier, submarine or spotting hybrid) and
/// 大佬 (avg XP above its line), each rule switched on its own.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct AutoMark {
    pub monkey: bool,
    /// Average base experience strictly under this grants 海猴; 1000 by default.
    pub monkey_below: f64,
    pub dirty: bool,
    /// Triple-division share, percent, strictly over this grants 脏车; 80 by default.
    pub dirty_div3: f64,
    pub boss: bool,
    /// Average base experience strictly over this grants 大佬; 1300 by default.
    pub boss_above: f64,
}
impl Default for AutoMark {
    fn default() -> Self {
        Self { monkey: false, monkey_below: MONKEY_XP, dirty: false, dirty_div3: DIRTY_DIV3, boss: false, boss_above: BOSS_XP }
    }
}
impl AutoMark {
    /// The tags this player's stats earn from the rules that are switched on.
    pub fn tags(&self, s: AutoStats) -> Vec<&'static str> {
        let mut tags = Vec::new();
        if self.monkey && s.avg_xp.is_some_and(|xp| xp.is_finite() && xp < self.monkey_below) {
            tags.push(AUTO_TAGS[0]);
        }
        if self.dirty && s.in_three == Some(true) && s.dirty_ship {
            if let (Some(battles), Some(win_rate), Some(div3)) = (s.battles, s.win_rate, s.div3_battles) {
                if battles > 0.0 && div3.is_finite() && div3 / battles * 100.0 > self.dirty_div3 && win_rate > DIRTY_WIN {
                    tags.push(AUTO_TAGS[1]);
                }
            }
        }
        if self.boss && s.avg_xp.is_some_and(|xp| xp.is_finite() && xp > self.boss_above) {
            tags.push(AUTO_TAGS[2]);
        }
        tags
    }
    pub fn enabled(&self, rule: usize) -> bool {
        match rule {
            0 => self.monkey,
            1 => self.dirty,
            2 => self.boss,
            _ => false,
        }
    }
    pub fn set_enabled(&mut self, rule: usize, on: bool) {
        match rule {
            0 => self.monkey = on,
            1 => self.dirty = on,
            2 => self.boss = on,
            _ => {}
        }
    }
    pub fn threshold(&self, rule: usize) -> f64 {
        match rule {
            0 => self.monkey_below,
            1 => self.dirty_div3,
            2 => self.boss_above,
            _ => 0.0,
        }
    }
    pub fn set_threshold(&mut self, rule: usize, value: f64) {
        match rule {
            0 => self.monkey_below = value,
            1 => self.dirty_div3 = value,
            2 => self.boss_above = value,
            _ => {}
        }
    }
    pub fn any_enabled(&self) -> bool {
        self.monkey || self.dirty || self.boss
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Notes {
    /// By account id.
    /// shortcut: the id alone, not the server too: WG's servers hand out ids in ranges of their own; key by server as
    /// well if two servers' ids ever meet.
    pub people: BTreeMap<String, Note>,
    /// The tags the user has made (and the game's groups imported), offered after `QUICK`.
    pub custom: Vec<String>,
    /// 自动标记's switch and line: kept in the same file so 小本本 and its tags are one thing.
    pub auto_mark: AutoMark,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Note {
    /// The name he had when last noted, for a person reading the file and for 小本本's list.
    pub name: String,
    pub tags: Vec<String>,
    /// Hidden tags: where a tag came from (`FROM_GAME`): kept for filtering, never offered or drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_tags: Vec<String>,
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
        }
        Ok(notes)
    }

    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        crate::cache::replace(&dir.join(FILE), serde_json::to_string_pretty(self).map_err(std::io::Error::other)?)
    }

    pub fn get(&self, account: &str) -> Option<&Note> {
        self.people.get(account)
    }

    /// Whether the visible `tag` is ticked on him.
    pub fn has_tag(&self, account: &str, tag: &str) -> bool {
        self.get(account).is_some_and(|n| n.tags.iter().any(|t| t == tag))
    }

    /// Puts hidden tag `tag` on someone already here, without touching his visible tags or order. A hidden tag on
    /// its own never keeps someone in 小本本. Returns whether it was new.
    pub fn hide(&mut self, account: &str, tag: &str) -> bool {
        let Some(n) = self.people.get_mut(account) else { return false };
        if n.hidden_tags.iter().any(|h| h == tag) {
            return false;
        }
        n.hidden_tags.push(tag.into());
        true
    }

    pub fn has_hidden(&self, account: &str, tag: &str) -> bool {
        self.get(account).is_some_and(|n| n.hidden_tags.iter().any(|h| h == tag))
    }

    /// Everyone with hidden tag `tag`, for filtering (account order).
    pub fn with_hidden(&self, tag: &str) -> Vec<(&str, &Note)> {
        self.people.iter().filter(|(_, n)| n.hidden_tags.iter().any(|h| h == tag)).map(|(a, n)| (a.as_str(), n)).collect()
    }

    /// Everyone noted, the last changed first: 小本本's list.
    pub fn recent(&self) -> Vec<(&str, &Note)> {
        let mut all: Vec<_> = self.people.iter().map(|(a, n)| (a.as_str(), n)).collect();
        all.sort_by(|a, b| b.1.at.cmp(&a.1.at).then(a.0.cmp(b.0)));
        all
    }

    /// The tags to offer: the quick ones, then the user's (one he made before it became a quick one, once).
    pub fn offered(&self) -> impl Iterator<Item = &str> {
        QUICK.into_iter().chain(self.custom.iter().map(String::as_str).filter(|t| !QUICK.contains(t)))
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

    /// His line `i` (newest first) said anew; blank takes it away. Its time and battle stay.
    pub fn edit(&mut self, account: &str, name: &str, i: usize, text: &str, now: u64) {
        let text = clean(text, TEXT_MAX);
        self.change(account, name, now, |n| {
            if i < n.lines.len() {
                if text.is_empty() {
                    n.lines.remove(i);
                } else {
                    n.lines[i].text = text;
                }
            }
        });
    }

    /// One with neither tags nor lines is gone.
    fn change(&mut self, account: &str, name: &str, now: u64, f: impl FnOnce(&mut Note)) {
        let note = self.people.entry(account.into()).or_default();
        f(note);
        if !name.is_empty() {
            note.name = name.into();
        }
        note.at = now;
        if note.tags.is_empty() && note.lines.is_empty() {
            self.people.remove(account);
        }
    }

    /// Removes a person entirely from 小本本.
    pub fn remove(&mut self, account: &str) {
        self.people.remove(account);
    }

    /// Drops `tag` from everyone and from `custom`; people left with no tag and no line leave 小本本.
    /// Returns `(people_who_lost_tag, people_who_left)`.
    pub fn drop_tag(&mut self, tag: &str) -> (usize, usize) {
        let (mut lost, mut left) = (0, 0);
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
        (lost, left)
    }

    /// offered from then on. Only adds: one taken off a group in the game keeps the tag until it is taken off here.
    /// Returns how many people changed.
    pub fn import(&mut self, groups: &[Group], now: u64) -> usize {
        let mut changed = std::collections::BTreeSet::new();
        for g in groups {
            let tag = clean(&g.tag, TAG_MAX);
            if tag.is_empty() {
                continue;
            }
            self.offer(&tag);
            for (account, name) in &g.people {
                if let Some(n) = self.get(account).filter(|n| n.tags.contains(&tag)) {
                    // put on before the mod knew the names
                    if n.name.is_empty() && !name.is_empty() {
                        self.change(account, name, now, |_| {});
                    }
                    continue;
                }
                self.change(account, name, now, |n| n.tags.push(tag.clone()));
                changed.insert(account.clone());
            }
        }
        changed.len()
    }

    /// gain the backup's, his empty name takes the backup's, and its lines that are not here (by time and text) come in,
    /// in time order. Returns how many people changed, at least 1 when only a tag of the user's own is new (so it is
    /// written).
    pub fn merge(&mut self, theirs: Notes) -> usize {
        let offered = self.custom.len();
        for tag in theirs.custom {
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
            for hidden in their.hidden_tags {
                if !mine.hidden_tags.contains(&hidden) {
                    mine.hidden_tags.push(hidden);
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
        changed.max(usize::from(self.custom.len() != offered))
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

/// One line, trimmed, at most `max` characters.
fn clean(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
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
        n.edit("2", "b", 1, "会报点", 30);
        assert_eq!((n.get("2").unwrap().lines[1].text.as_str(), n.get("2").unwrap().lines[1].at), ("会报点", 13));
        n.edit("2", "b", 9, "", 31); // past the end: nothing
        n.edit("2", "b", 0, "", 32);
        n.edit("2", "b", 0, " ", 33);
        assert!(n.people.is_empty());
        n.add("3", "c", &"字".repeat(150), &at(""), 15);
        assert_eq!(n.get("3").unwrap().lines[0].text.chars().count(), TEXT_MAX);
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
        assert_eq!(n.custom, ["好友"], "黑名单 is built in now: one group with what is marked here");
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
        assert_eq!(QUICK.len(), 9);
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
    fn aperadar_watchlist_parses_statuses_bom_and_imports_into_notes() {
        let json = "\u{feff}{\
            \"RU\": {},\
            \"EU\": {\"100\": {\"name\": \"GoodMate\", \"status\": \"Positive\"}},\
            \"NA\": {\"200\": {\"name\": \"AltSpell\", \"status\": \"Negative\"}},\
            \"ASIA\": {\
                \"3006189049\": {\"name\": \"reggame_05\", \"status\": \"Cheater\"},\
                \"2025245964\": {\"name\": \"Poseidon_153\", \"status\": \"Negtive\"},\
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
                Group { tag: "负面".into(), people: vec![("200".into(), "AltSpell".into()), ("2025245964".into(), "Poseidon_153".into())] },
                Group { tag: "外挂/脚本".into(), people: vec![("3006189049".into(), "reggame_05".into())] },
            ]
        );
        let mut notes = Notes::default();
        assert_eq!(notes.import(&groups, 42), 4);
        assert_eq!(notes.get("3006189049").unwrap().tags, ["外挂/脚本"]);
        assert_eq!(notes.get("2025245964").unwrap().tags, ["负面"]);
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

    #[test]
    fn auto_mark_rules_default_to_1000_80_1300_and_keep_strict_bounds() {
        let n = Notes::default();
        assert!(!n.auto_mark.any_enabled());
        assert_eq!((n.auto_mark.monkey_below, n.auto_mark.dirty_div3, n.auto_mark.boss_above), (1000.0, 80.0, 1300.0));
        assert!(n.auto_mark.tags(AutoStats { avg_xp: Some(1.0), ..AutoStats::default() }).is_empty(), "off: nothing is marked");
        let old = Notes::parse(br#"{"people":{},"custom":[]}"#).unwrap();
        assert_eq!(old.auto_mark, AutoMark::default());

        let monkey = AutoMark { monkey: true, ..AutoMark::default() };
        let xp = |v| AutoStats { avg_xp: Some(v), ..AutoStats::default() };
        assert_eq!(monkey.tags(xp(999.9)), ["海猴"]);
        assert!(monkey.tags(xp(1000.0)).is_empty());
        assert!(monkey.tags(AutoStats::default()).is_empty());
        assert!(monkey.tags(xp(f64::NAN)).is_empty());

        let boss = AutoMark { boss: true, ..AutoMark::default() };
        assert_eq!(boss.tags(xp(1300.1)), ["大佬"]);
        assert!(boss.tags(xp(1300.0)).is_empty());

        let dirty = AutoMark { dirty: true, ..AutoMark::default() };
        let stats = |b: f64, d: f64, w: f64| AutoStats { battles: Some(b), div3_battles: Some(d), win_rate: Some(w), in_three: Some(true), dirty_ship: true, ..AutoStats::default() };
        assert_eq!(dirty.tags(stats(100.0, 81.0, 50.1)), ["脏车"]);
        assert!(dirty.tags(stats(100.0, 80.0, 51.0)).is_empty(), "strictly over 80%");
        assert!(dirty.tags(stats(100.0, 90.0, 50.0)).is_empty(), "strictly over 50%");
        assert!(dirty.tags(stats(0.0, 0.0, 60.0)).is_empty());
        assert!(dirty.tags(AutoStats { battles: Some(100.0), win_rate: Some(60.0), ..AutoStats::default() }).is_empty(), "no three-division data");
        assert!(dirty.tags(AutoStats { in_three: None, ..stats(100.0, 81.0, 50.1) }).is_empty(), "this battle's division is not known yet");
        assert!(dirty.tags(AutoStats { in_three: Some(false), ..stats(100.0, 81.0, 50.1) }).is_empty(), "not in a three-player division this battle");
        assert!(dirty.tags(AutoStats { dirty_ship: false, ..stats(100.0, 81.0, 50.1) }).is_empty(), "not a carrier, submarine or spotting hybrid this battle");
        assert_eq!(DIRTY_HYBRIDS.len(), 18);
        assert!(DIRTY_HYBRIDS.contains(&"3750705136") && DIRTY_HYBRIDS.contains(&"3539941072") && DIRTY_HYBRIDS.contains(&"3750639600"));

        let mut mark = AutoMark { monkey: true, boss: true, dirty: true, ..AutoMark::default() };
        assert_eq!(mark.tags(AutoStats { avg_xp: Some(1400.0), ..AutoStats::default() }), ["大佬"]);
        mark.set_enabled(0, false);
        mark.set_enabled(2, false);
        mark.set_threshold(1, 90.0);
        assert_eq!((mark.enabled(0), mark.enabled(2), mark.threshold(1)), (false, false, 90.0));
        let notes = Notes { auto_mark: mark, ..Notes::default() };
        let back = Notes::parse(&serde_json::to_vec(&notes).unwrap()).unwrap();
        assert_eq!(back.auto_mark, mark);
        let serialized = serde_json::to_value(&notes).unwrap();
        assert_eq!(serialized["auto_mark"]["monkey_below"], 1000.0);
        assert_eq!(serialized["auto_mark"]["dirty_div3"], 90.0);
        assert_eq!(serialized["auto_mark"]["boss_above"], 1300.0);
    }

    #[test]
    fn hidden_tags_are_not_visible_tags_and_do_not_keep_a_note() {
        let mut n = Notes::default();
        let groups = [Group { tag: BLACKLIST.into(), people: vec![("1".into(), "a".into()), ("2".into(), "b".into())] }];
        assert_eq!(n.import(&groups, 1), 2);
        assert!(!n.has_hidden("1", FROM_GAME));
        assert!(n.hide("1", FROM_GAME) && !n.hide("1", FROM_GAME));
        assert!(n.hide("1", FROM_APERADAR));
        assert!(!n.hide("missing", FROM_GAME), "a hidden tag alone does not create a note");
        assert_eq!(n.get("1").unwrap().tags, [BLACKLIST], "hidden tag is not a visible tag");
        assert_eq!(n.with_hidden(FROM_GAME).iter().map(|r| r.0).collect::<Vec<_>>(), ["1"]);
        assert_eq!(n.with_hidden(FROM_APERADAR).iter().map(|r| r.0).collect::<Vec<_>>(), ["1"]);
        assert_eq!(n.choices("1").iter().filter(|t| **t == FROM_GAME || **t == FROM_APERADAR).count(), 0);
        // the hidden mark is where an import came from, not part of a visible tag: dropping a tag leaves it
        n.toggle("1", "a", BLACKLIST, 2); // the only visible tag goes: so does the note
        assert!(n.get("1").is_none());
        n.import(&groups, 3);
        n.hide("2", FROM_GAME);
        n.toggle("2", "b", "大佬", 4);
        n.drop_tag(BLACKLIST);
        assert!(n.get("2").is_some_and(|x| x.tags == ["大佬"]));
        assert!(n.has_hidden("2", FROM_GAME), "hidden source stays while the note stays");
        n.toggle("2", "b", "大佬", 5);
        assert!(n.get("2").is_none(), "the last visible tag gone: the note and its hidden marks go");
        // a backup merge keeps the hidden tag
        let mut mine = Notes::default();
        mine.toggle("8", "h", "好队友", 1);
        let mut theirs = mine.clone();
        theirs.hide("8", FROM_GAME);
        assert_eq!(mine.merge(theirs), 1);
        assert!(mine.has_hidden("8", FROM_GAME));
    }

    #[test]
    fn blacklist_is_a_quick_tag_shared_by_import_and_manual_picks() {
        assert!(QUICK.contains(&BLACKLIST));
        assert_eq!(QUICK.len(), 9);
        let mut n = Notes::default();
        let groups = [Group { tag: BLACKLIST.into(), people: vec![("1".into(), "a".into())] }];
        n.import(&groups, 1);
        assert_eq!(n.custom, Vec::<String>::new(), "黑名单 is built in, not a user tag");
        n.hide("1", FROM_GAME);
        assert!(n.has_tag("1", BLACKLIST) && n.has_hidden("1", FROM_GAME));
        assert_eq!(n.recent().iter().map(|r| r.0).collect::<Vec<_>>(), ["1"]);
    }
}
