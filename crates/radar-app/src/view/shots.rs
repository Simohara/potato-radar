//! Off-screen renders of 战绩, 历史 and an opened battle from the saved /recent, to set beside the prototype's
//! screenshots. `cargo test -p radar-app -- --ignored`; the PNGs go to `RADAR_SHOTS` (default: target/shots).
use super::tests::{answer, logged, long_day, p13, play};
use super::*;

/// The tests' sample battle with a band of 个人实力 made up to go with each player's figures: it was saved before there was one.
fn fixture() -> Battle {
    let mut b = super::tests::fixture();
    for (players, bands) in [(&mut b.allies.players, [None, Some(5), None, None, Some(3), Some(2)]), (&mut b.enemies.players, [Some(1), Some(3), None, Some(0), Some(4), Some(1)])] {
        for (p, band) in players.iter_mut().zip(bands) {
            p.p13 = band.and_then(p13);
        }
    }
    b
}

/// The ship of the longest Chinese name.
const LONGEST: &str = "3550361328";

/// wide as it is there (figures 0.65, % 1), a point like its comma, the rest 0.54 and Barlow's own % 0.83
pub(crate) struct Approx;
impl TextMeasure for Approx {
    fn width(&self, text: &str, face: Face, size: f32, _: u16) -> f32 {
        let em = |c| match c {
            '0'..='9' | '%' if face.family == "Barlow Big" => if c == '%' { 0.83 } else { 0.54 },
            '0'..='9' | '≈' => 0.58,
            ',' | '.' => 0.22,
            ':' => 0.35,
            '(' | ')' | '（' | '）' | '·' => 0.3,
            ' ' => 0.25,
            '%' => 0.84,
            '\u{2e80}'.. => 1.0,
            _ => 0.54,
        };
        text.chars().map(|c| em(c) * size).sum()
    }
}

/// The language of the pictures: `RADAR_SHOTS_LANG` = zh (default), en, ja or tw. `RADAR_SHOTS_DARK`: in the dark,
/// 石墨黑 or 雾黑 where it is `graphite` or `fog`.
pub(super) fn lang() -> Lang {
    match std::env::var("RADAR_SHOTS_LANG").as_deref() {
        Ok("en") => Lang::En,
        Ok("ja") => Lang::Ja,
        Ok("tw") => Lang::Tw,
        _ => Lang::Zh,
    }
}
fn mini(m: &Model, v: &View, measure: &dyn TextMeasure) -> Page {
    super::mini(m, &View { prefs: Prefs { lang: lang(), ..v.prefs }, ..*v }, measure)
}

/// Captures a page at `h` (default: its full unclipped content height, or `PAGE_H` if it fits without scrolling).
fn shoot(dir: &std::path::Path, name: &str, m: &Model, d: &Lists, v: View, h: Option<f32>) {
    let style = std::env::var("RADAR_SHOTS_DARK");
    let dark = v.prefs.dark || style.is_ok();
    let dark_style = match style.as_deref() {
        Ok("graphite") => DarkStyle::Graphite,
        Ok("fog") => DarkStyle::Fog,
        _ => v.prefs.dark_style,
    };
    let v = View { prefs: Prefs { lang: lang(), dark, dark_style, ..v.prefs }, ..v };
    // a window taller than 440 folds the tables less tightly, so ask from a tall one
    let first = page(m, d, &View { size: (v.size.0, 3000.0), ..v }, &Approx);
    // all of the page when `h` is None: 战绩/设置/小本本 themselves ask for PAGE_H and scroll
    let whole = page(m, d, &View { size: (v.size.0, 441.0), ..v }, &Approx).pane.map(|b| b.content + super::NAV);
    let height = h.unwrap_or(whole.unwrap_or(first.wanted).ceil());
    let p = page(m, d, &View { size: (v.size.0, height), ..v }, &Approx);
    let png = kit::offscreen::png(&p.scene, v.size.0, 1.0, false).unwrap();
    std::fs::write(dir.join(format!("{name}-native.png")), png).unwrap();
    say(dir, &format!("{name}-native"), &p);
}

/// What a page says, beside its picture: to search a language's pages for text left untranslated, and for texts that
/// run into each other. A line each: left, top, width (as `Approx` measures it), size, region, text.
pub(super) fn say(dir: &std::path::Path, name: &str, p: &Page) {
    let said: Vec<String> = p.scene.items.iter().filter_map(|i| match &i.kind {
        Kind::Text { text, x, y, align, size, weight, .. } => {
            let w = Approx.width(text, Style::face(Font::of(*size)), *size, *weight);
            let left = match align {
                Align::Left => *x,
                Align::Center => x - w / 2.0,
                Align::Right => x - w,
            };
            Some(format!("{left:.1}\t{y:.1}\t{w:.1}\t{size}\t{}\t{}", i.id.0, text.replace('\n', "\\n")))
        }
        _ => None,
    }).collect();
    std::fs::write(dir.join(format!("{name}.txt")), said.join("\n")).unwrap();
}

/// `RADAR_SHOTS`, or target/shots; made if missing.
pub(crate) fn shots_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("RADAR_SHOTS").map_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/shots"), std::path::PathBuf::from);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
#[ignore = "writes history and detail previews to RADAR_SHOTS"]
fn render_settlement_recovery() {
    let dir = shots_dir();
    let got = answer();
    let mut history = logged(&got);
    let mut sample = history[0].clone();
    sample.id = "20261212_042200".into();
    sample.battle.date_time = "12.12.2026 04:22:00".into();
    sample.result = Some(Outcome::Win);
    sample.duration = None;
    sample.recovery = Some(serde_json::from_value(serde_json::json!({
        "damage":42001, "kills":0, "alive":false, "killer_weapon":1, "credits":120000,
        "exp":1800, "elite_xp":1900, "free_xp":250, "achievements":[[1,1]],
        "pre":0.64, "p5":0.73, "without":0.52, "with":0.64
    })).unwrap());
    let opened = Model::of_past(&sample);
    history.insert(0, sample);
    let d = Lists { history: Some(&history), recent: Some(&got), ..Lists::default() };
    let v = View { size: (1060.0, 500.0), scale: 1.0, tab: Tab::History, ..Default::default() };
    shoot(&dir, "recovery-history", &Model::default(), &d, v, Some(440.0));
    shoot(&dir, "recovery-detail", &opened, &d, View { tab: Tab::Focus, from: Tab::History, ..v }, Some(440.0));
}

#[test]
#[ignore = "writes PNGs; run by hand to compare with the prototype"]
fn render_the_recent_pages() {
    let dir = shots_dir();
    let got = answer();
    let history = logged(&got);
    let d = Lists { history: Some(&history), recent: Some(&got), me: Some("Player_02"), ..Lists::default() };
    let days: Vec<Day> = got.answer.summary.days.keys().map(|k| Day::of(k)).collect();
    let latest = days.last().copied();
    let card = &got.answer.summary.days[latest.unwrap().as_str()];
    // the prototype's "pick" clicks the second bar: the second newest battle
    let pick = card.rows.iter().rev().nth(1).map(|r| Id::of(&r.id));
    let base = View { tab: Tab::Stats, scale: 1.0, ..Default::default() };
    let day = |open: bool, pick: Option<Id>| View { stats: Stats { day: latest, shown: latest, open: [open; 2], pick, ..Default::default() }, ..base };
    let opened = card.rows.iter().rev().find(|r| recent::openable(r)).unwrap().clone();
    let battle = Model { battle: Some(history[0].battle.clone()), past: Some((Some(Outcome::Win), opened.duration)), brief: Some(opened), ..Default::default() };
    let none = Model::default();
    let syncing = Got { answer: recent::Answer { syncing: true, sync: Some(recent::Sync { done: 312, total: 1024 }), ..got.answer.clone() }, down: false };
    let down = Got { answer: got.answer.clone(), down: true };
    let empty = Got { answer: recent::Answer { now: got.answer.now.clone(), ..Default::default() }, down: false };
    let with = |g| Lists { recent: Some(g), ..d };
    for w in [720.0, 840.0, 1000.0, 1060.0] {
        let at = |v: View| View { size: (w, 440.0), ..v };
        shoot(&dir, &format!("total-{w}"), &none, &d, at(base), None);
        shoot(&dir, &format!("day-{w}"), &none, &d, at(day(false, None)), None);
        shoot(&dir, &format!("open-{w}"), &none, &d, at(day(true, None)), None);
        shoot(&dir, &format!("pick-{w}"), &none, &d, at(day(false, pick)), None);
        shoot(&dir, &format!("hist-{w}"), &none, &d, at(View { tab: Tab::History, ..base }), None);
        shoot(&dir, &format!("battle-{w}"), &battle, &d, at(View { tab: Tab::Focus, from: Tab::Stats, ..base }), None);
        shoot(&dir, &format!("sync-{w}"), &none, &with(&syncing), at(day(false, None)), None);
        shoot(&dir, &format!("down-{w}"), &none, &with(&down), at(day(false, None)), None);
        shoot(&dir, &format!("empty-{w}"), &none, &with(&empty), at(base), None);
    }
    // the day chart: a short day on one line of tiles, a long one wrapped; every seventh battle has no WG偏心率
    for n in [11, 33] {
        let long = long_day(n);
        for w in [720.0, 840.0] {
            shoot(&dir, &format!("tiles-{n}-{w}"), &none, &Lists { recent: Some(&long), ..d }, View { size: (w, 440.0), ..day(false, None) }, None);
        }
    }
    let games = [
        GameRow { path: r"D:\World_of_Warships".into(), note: "WG 游戏中心 · 最近一局：今天 · 自动选的".into() },
        GameRow { path: r"D:\SteamLibrary\steamapps\common\World of Warships".into(), note: "Steam · 最近一局：1 年前".into() },
    ];
    for (n, w) in [(2, 720.0), (2, 840.0), (1, 840.0), (0, 840.0)] {
        let d = Lists { games: &games[..n], game: (n > 0).then_some(0), ..Lists::default() };
        shoot(&dir, &format!("settings-{n}-{w}"), &none, &d, View { size: (w, 440.0), tab: Tab::Settings, topic: Some(Topic::Game), ..base }, None);
    }
    for w in [800.0, 1100.0] {
        shoot(&dir, &format!("hist-{w}"), &none, &d, View { size: (w, 440.0), tab: Tab::History, ..base }, None);
    }
    shoot(&dir, "day-720x440", &none, &d, View { size: (720.0, 440.0), ..day(false, None) }, Some(440.0));
    shoot(&dir, "hist-720x440", &none, &d, View { size: (720.0, 440.0), tab: Tab::History, ..base }, Some(440.0));
    let waiting = waiting_ids(&got.answer);
    let importing = Got { answer: recent::Answer { import: Some(recent::Import { phase: "fill".into(), done: 3, total: 42, waiting }), ..got.answer.clone() }, down: false };
    let replays = View { size: (840.0, 440.0), tab: Tab::Settings, topic: Some(Topic::Replays), ..base };
    shoot(&dir, "settings-import-840", &none, &Lists { recent: Some(&importing), games: &games[..2], game: Some(0), ..Lists::default() }, replays, None);
    // a new install: the older replays wait for 导入录像
    let unread = Got { answer: recent::Answer { unread_before: Some("20261217_120000".into()), ..got.answer.clone() }, down: false };
    shoot(&dir, "settings-unread-840", &none, &Lists { recent: Some(&unread), games: &games[..2], game: Some(0), ..Lists::default() }, replays, None);
    let mut history_imp = history.clone();
    history_imp.last_mut().unwrap().battle.imported = true;
    history_imp[0].battle.imported = true;
    let mut bottom = Scroll::default();
    bottom.fit(0.0, 1e6);
    bottom.jump(1e5);
    shoot(&dir, "hist-waiting-840", &none, &Lists { history: Some(&history_imp), recent: Some(&importing), ..d }, View { size: (840.0, 440.0), tab: Tab::History, list: bottom, ..base }, None);
}

/// 战绩 over 14, 90 and 365 days with the period picker open and shut, and 历史 narrowed to one ship.
#[test]
#[ignore = "writes PNGs; run by hand to inspect the period picker, the trend and the ship filter"]
fn render_the_periods_and_a_ships_history() {
    let dir = shots_dir();
    let none = Model::default();
    let base = View { tab: Tab::Stats, scale: 1.0, ..Default::default() };
    for n in [14u16, 90, 365] {
        let mut got = answer();
        let a = &mut got.answer;
        let sample = a.summary.days.values().next_back().unwrap().clone();
        a.stats_days = Some(n);
        a.summary.days.clear();
        let mut all = recent::Group::default();
        for i in (0..n).filter(|i| i % 5 != 3) {
            let wins = u32::from(i * 7 % 6) + 1;
            let total = recent::Group { battles: 8, wins, win: f64::from(wins) * 12.5, ..sample.total.clone() };
            (all.battles, all.wins) = (all.battles + 8, all.wins + wins);
            a.summary.days.insert(recent::local_date(1_735_689_600 + u64::from(i) * 86_400), recent::Card { total, ..sample.clone() });
        }
        let total = recent::Group { battles: all.battles, wins: all.wins, win: f64::from(all.wins) * 100.0 / f64::from(all.battles), ..sample.total.clone() };
        a.summary.periods.insert("selected".into(), Some(recent::Card { total, ..sample }));
        for w in [480.0, 640.0, 1000.0, 1060.0] {
            for period_open in [false, true] {
                let v = View { size: (w, 440.0), stats: Stats { period_open, ..Default::default() }, ..base };
                shoot(&dir, &format!("period-{n}-{}-{w}", if period_open { "open" } else { "shut" }), &none, &tests::lists(&got, &[]), v, None);
            }
        }
    }
    let got = answer();
    let history = logged(&got);
    let d = Lists { history: Some(&history), recent: Some(&got), me: Some("Player_02"), ..Lists::default() };
    let ship = got.answer.battles.values().find(|b| !b.ship.is_empty()).map(|b| Id::of(&b.ship)).unwrap();
    for w in [480.0, 640.0, 1000.0, 1060.0] {
        let v = View { size: (w, 440.0), tab: Tab::History, ship_filter: Some(ShipFilter { ship, division: None }), ..base };
        shoot(&dir, &format!("ship-{w}"), &none, &d, v, None);
    }
}

/// Not a check: 重点 of finished battles as pictures, from what a server answered about them, saved in a folder
/// RADAR_REVIEW="<folder>|<id>,<id>" cargo test -p radar-app -- --ignored a_finished_battle
#[test]
#[ignore = "writes PNGs from answers saved by hand"]
fn a_finished_battle_as_a_picture() {
    let Ok(arg) = std::env::var("RADAR_REVIEW") else { return };
    let (folder, ids) = arg.split_once('|').expect("RADAR_REVIEW=folder|id,id");
    let read = |name: &str| std::fs::read_to_string(std::path::Path::new(folder).join(name)).ok();
    let history: Vec<Past> = serde_json::from_str(&read("history.json").unwrap()).unwrap();
    let got = Got { answer: recent::parse(&read("recent.json").unwrap()).unwrap(), down: false };
    let active = got.answer.account.and_then(|id| got.answer.accounts.iter().find(|a| a.id == id)).or_else(|| got.answer.accounts.first().filter(|_| got.answer.accounts.len() == 1));
    let me = active.map(|a| a.name.as_str()).filter(|n| !n.is_empty());
    let d = Lists { history: Some(&history), recent: Some(&got), me, ..Lists::default() };
    let dir = shots_dir();
    // 战绩 of the same answer, whole: 长期画像 is at its foot
    let prefs = Prefs { lang: lang(), ..Default::default() };
    let v = View { size: (840.0, 720.0), scale: 1.5, tab: Tab::Stats, prefs, ..Default::default() };
    let tall = page(&Model::default(), &d, &v, &Approx).pane.map_or(720.0, |b| b.content + super::NAV).ceil();
    let p = page(&Model::default(), &d, &View { size: (840.0, tall), ..v }, &Approx);
    std::fs::write(dir.join("stats-840.png"), kit::offscreen::png(&p.scene, 840.0, v.scale, false).unwrap()).unwrap();
    // and each day of it
    for key in got.answer.summary.days.keys() {
        let day = Some(Day::of(key));
        let v = View { stats: Stats { day, shown: day, ..Default::default() }, ..v };
        let tall = page(&Model::default(), &d, &v, &Approx).pane.map_or(720.0, |b| b.content + super::NAV).ceil();
        let p = page(&Model::default(), &d, &View { size: (840.0, tall), ..v }, &Approx);
        std::fs::write(dir.join(format!("stats-{key}-840.png")), kit::offscreen::png(&p.scene, 840.0, v.scale, false).unwrap()).unwrap();
        say(&dir, &format!("stats-{key}"), &p);
    }
    for id in ids.split(',').filter(|id| !id.is_empty()) {
        fn part<T: serde::de::DeserializeOwned>(text: Option<String>) -> Option<T> {
            serde_json::from_str(&text?).ok()
        }
        let past = history.iter().find(|p| p.id == id).unwrap().clone().settled();
        let mut m = Model { brief: got.answer.battles.get(id).cloned(), review: part(read(&format!("{id}.review.json"))), ..Model::of_past(&past) };
        m.curve = part(read(&format!("{id}.curve.json"))).unwrap_or_default();
        m.did = part(read(&format!("{id}.players.json"))).unwrap_or_default();
        m.swings = part(read(&format!("{id}.swings.json"))).unwrap_or_default();
        for w in [720.0, 840.0, 1000.0] {
            let v = View { size: (w, 440.0), scale: 1.5, from: Tab::History, prefs, ..Default::default() };
            let tall = page(&m, &d, &View { size: (w, 441.0), ..v }, &Approx).pane.map_or(440.0, |b| b.content + super::NAV).ceil();
            let p = page(&m, &d, &View { size: (w, tall), ..v }, &Approx);
            std::fs::write(dir.join(format!("{id}-{w}.png")), kit::offscreen::png(&p.scene, w, v.scale, false).unwrap()).unwrap();
            // and what it says, to read against the battle
            say(&dir, id, &p);
        }
    }
}

/// The pages of a battle, to look for text that is cut off or runs into its neighbour: waiting, before the first
/// frame, and the sample battle's last moment on 重点, 阵容 with a player opened, 数据; then 设置 and the small window.
#[test]
#[ignore = "writes PNGs; run by hand after a change of copy"]
fn render_the_battle_pages() {
    let dir = shots_dir();
    let d = Lists::default();
    let before = Model { battle: Some(fixture()), ..Default::default() };
    let mut live = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut live);
    let base = View { scale: 1.0, ..Default::default() };
    for w in [720.0, 840.0, 1000.0, 1060.0] {
        let at = |tab: Tab| View { size: (w, 440.0), tab, ..base };
        shoot(&dir, &format!("wait-{w}"), &Model::default(), &d, at(Tab::Focus), None);
        shoot(&dir, &format!("before-{w}"), &before, &d, at(Tab::Focus), None);
        shoot(&dir, &format!("focus-{w}"), &live, &d, at(Tab::Focus), None);
        shoot(&dir, &format!("roster-{w}"), &live, &d, View { open: Some((true, 0)), ..at(Tab::Roster) }, None);
        shoot(&dir, &format!("roster-pre-{w}"), &before, &d, at(Tab::Roster), None);
        shoot(&dir, &format!("numbers-{w}"), &live, &d, at(Tab::Numbers), None);
        shoot(&dir, &format!("settings-{w}"), &live, &d, at(Tab::Settings), None);
    }
    // over: its results in, before them, one with a single pennant, and opened from the history
    let got = tests::answer();
    let opened = Lists { recent: Some(&got), ..Lists::default() };
    let brief = got.answer.battles.values().find(|b| recent::openable(b) && b.v == "feast").cloned();
    let mut over = Model { battle: Some(fixture()), brief, ended: true, review: Some(tests::podium()), ..Default::default() };
    play(&mut over);
    over.ended = true;
    let foe = |b: &Battle, i: usize| b.enemies.players[i].account_id.as_ref().and_then(|a| a.parse().ok());
    let sank = |to: f64, p0: f64, p1: f64, i: usize| Swing { to, p0, p1, score: vec![], causes: vec![Cause { kind: "sink".into(), account: foe(&fixture(), i), ally: Some(p1 < p0), zone: None, owner: None, hp: Some((0.72, 0.0)), seen: Some(true) }] };
    over.swings = vec![sank(197.0, 0.51, 0.41, 0), sank(556.0, 0.22, 0.33, 1), sank(876.0, 0.61, 0.77, 3)];
    let mut waits = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut waits);
    (waits.ended, waits.review) = (true, Some(crate::review::Review { settled: false, result: None, awards: None, own: None, best: vec![], blamed: vec![], ..tests::told() }));
    let me = waits.battle.as_ref().unwrap().allies.players.iter().find(|p| p.is_self).and_then(|p| p.account_id.as_ref()?.parse().ok()).unwrap();
    waits.did = vec![PlayerNow { account: me, damage: 81_000.0, exact: true, ..Default::default() }];
    waits.swings.clone_from(&over.swings);
    let mut one = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), brief: over.brief.clone(), swings: over.swings.clone(), review: over.review.clone(), ..Default::default() };
    one.review.as_mut().unwrap().awards.as_mut().unwrap().given.truncate(1);
    // the winners' MVP with a hidden profile
    let mut hidden = Model { battle: Some(fixture()), past: one.past, brief: over.brief.clone(), review: over.review.clone(), ..Default::default() };
    let best = over.review.as_ref().unwrap().awards.as_ref().unwrap().mvp[0].account;
    let b = hidden.battle.as_mut().unwrap();
    for p in b.allies.players.iter_mut().chain(&mut b.enemies.players).filter(|p| p.account_id.as_deref() == Some(&best.to_string())) {
        (p.status, p.overall) = ("hidden".into(), None);
    }
    for w in [480.0, 720.0, 840.0, 1000.0, 1060.0] {
        let shut = View { size: (w, 720.0), tab: Tab::Focus, prefs: Prefs { podium: false, ..base.prefs }, ..base };
        shoot(&dir, &format!("over-shut-{w}"), &over, &opened, shut, None);
        let v = View { prefs: Prefs { podium: true, medals: false, ..base.prefs }, ..shut };
        let medals = View { prefs: Prefs { medals: true, ..v.prefs }, ..v };
        shoot(&dir, &format!("over-{w}"), &over, &opened, v, None);
        shoot(&dir, &format!("over-medals-{w}"), &over, &opened, medals, None);
        shoot(&dir, &format!("over-medals-one-{w}"), &one, &opened, View { from: Tab::History, ..medals }, None);
        // every number of them, and the longest name of a ship on the first
        for n in [2, 4, 5, 6] {
            let mut b = fixture();
            let given = tests::podium_of(n);
            let first = given.awards.as_ref().unwrap().given[0].account.to_string();
            for p in b.allies.players.iter_mut().chain(&mut b.enemies.players).filter(|p| p.account_id.as_deref() == Some(&first)) {
                p.ship.id = LONGEST.into();
            }
            let many = Model { battle: Some(b), brief: over.brief.clone(), ended: true, review: Some(given), ..Default::default() };
            shoot(&dir, &format!("over-of-{n}-{w}"), &many, &opened, v, None);
            shoot(&dir, &format!("over-medals-of-{n}-{w}"), &many, &opened, medals, None);
        }
        shoot(&dir, &format!("over-hidden-{w}"), &hidden, &opened, v, Some(720.0));
        shoot(&dir, &format!("over-waits-{w}"), &waits, &d, v, None);
        shoot(&dir, &format!("over-opened-{w}"), &one, &opened, View { from: Tab::History, ..v }, None);
    }
    // 以下克上 and 白当班长 side by side
    let mut tiers = tests::podium_of(2);
    for (a, (kind, figures)) in tiers.awards.as_mut().unwrap().given.iter_mut().zip([("underdog", vec![1.44, 1987.0, 98_400.0]), ("top_fail", vec![0.38, 21_300.0, 312.0])]) {
        (a.kind, a.figures, a.next) = (kind.into(), figures, None);
    }
    let tiers = Model { battle: Some(fixture()), brief: over.brief.clone(), ended: true, review: Some(tiers), ..Default::default() };
    for (medals, look) in [(false, "pennants"), (true, "medals")] {
        let v = View { size: (840.0, 720.0), tab: Tab::Focus, prefs: Prefs { podium: true, medals, ..base.prefs }, ..base };
        shoot(&dir, &format!("over-tiers-{look}"), &tiers, &opened, v, None);
    }
    let mut support = tests::podium_of(6);
    for (a, (kind, figures)) in support.awards.as_mut().unwrap().given.iter_mut().zip([
        ("behind", vec![1129.0, 2.0, 31_828.0, 54_750.0]),
        ("ddspot", vec![0.97, 18_234.0]),
        ("defend", vec![108.0]),
        ("cap", vec![120.0]),
        ("dd", vec![1.34, 28_149.0]),
        ("sail", vec![78.4, 512.0, 9.0]),
    ]) {
        (a.kind, a.figures, a.next) = (kind.into(), figures, None);
    }
    if let Some(own) = &mut support.own {
        own.damage = Some([21_200.0, 51_500.0]);
        own.xp = Some([1062.0, 980.0]);
    }
    let mut brief = over.brief.clone().unwrap_or_default();
    brief.mode = "pvp".into();
    brief.v = "support".into();
    brief.win = 1;
    brief.rank = 6;
    brief.damage = 21_200.0;
    brief.xp = Some(1062.0);
    brief.support = Some(radar_core::support::Support { ddspot: 0.68, dd_spotting: 12_780.0, cap: 120.0, ..Default::default() });
    let support = Model { battle: Some(fixture()), brief: Some(brief), ended: true, review: Some(support), ..Default::default() };
    for (medals, look) in [(false, "pennants"), (true, "medals")] {
        let v = View { size: (840.0, 1000.0), tab: Tab::Focus, prefs: Prefs { podium: true, medals, ..base.prefs }, ..base };
        shoot(&dir, &format!("over-support-{look}"), &support, &opened, v, None);
        if medals {
            for (i, (r, _)) in page(&support, &opened, &v, &Approx).tips.into_iter().filter(|t| t.1 == "award").enumerate() {
                shoot(&dir, &format!("over-support-tip-{i}"), &support, &opened, View { tip: Some(((r.x + r.right()) / 2.0, r.y + 35.0)), ..v }, None);
            }
        }
    }
    // 领奖台 on its way from one look to the other
    for (medals, to) in [(false, "pennants"), (true, "medals")] {
        for ms in [100, 250, 400, 550, 700] {
            let v = View { size: (840.0, 720.0), tab: Tab::Focus, prefs: Prefs { podium: true, medals, ..base.prefs }, fx: Fx { podium: ms as f32 / 1000.0, ..base.fx }, ..base };
            shoot(&dir, &format!("over-turn-{to}-{ms}"), &over, &opened, v, None);
        }
    }
    // the tips of the first MVP and of each pennant, in a window as it opens
    let v = View { size: (840.0, 720.0), scale: 1.0, tab: Tab::Focus, prefs: Prefs { lang: lang(), podium: true, ..base.prefs }, ..base };
    let tips: Vec<_> = page(&over, &opened, &v, &Approx).tips.into_iter().filter(|t| matches!(t.1, "mvp" | "award")).collect();
    for (i, (r, key)) in tips.into_iter().enumerate() {
        shoot(&dir, &format!("over-tip-{key}-{i}"), &over, &opened, View { tip: Some((r.x + 4.0, r.y + 4.0)), ..v }, Some(720.0));
    }
    shoot(&dir, "roster-ships-off-1060", &before, &d, View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { zh: false, ..base.prefs }, ..base }, None);
    // 主播模式: everyone but the user numbered, the first ally kept as a division mate would be
    let mut streamed = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut streamed);
    let accounts: Vec<i64> = live.battle.as_ref().unwrap().everyone().filter(|p| !p.is_self).filter_map(|p| p.account_id.as_deref()?.parse().ok()).collect();
    streamed.frame.as_mut().unwrap().streamer = accounts.into_iter().enumerate().skip(1).map(|(i, a)| (a, format!("Player_{i:03}"))).collect();
    shoot(&dir, "roster-streamer-1060", &streamed, &d, View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { streamer: true, ..base.prefs }, ..base }, None);
    let backed = Lists { backup: ["导出了 115 局 · 38.2 MB", "没导入成：不是海猴通鉴的备份"], ..Lists::default() };
    shoot(&dir, "settings-backup", &live, &backed, View { size: (840.0, 440.0), tab: Tab::Settings, topic: Some(Topic::Replays), ..base }, None);
    // the map under its other two names, beside the clock as in a low window
    for (which, name) in [(Maps::China, "cn"), (Maps::English, "en")] {
        shoot(&dir, &format!("focus-{name}"), &live, &d, View { size: (840.0, 440.0), prefs: Prefs { maps: which, ..Default::default() }, ..base }, None);
    }
    // the first two minutes: WG偏心率 as the big figure, the forecast under it
    let mut opening = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut opening);
    let frame = opening.frame.as_mut().unwrap();
    (frame.sec, frame.p, frame.own) = (Some(60.0), Some(0.46), Some(Own { with: 0.46, without: 0.44, target: 1e5, dealt: 0.0, division: true, even: Some(1.5e5), sure: Some(2.4e5), credit: 0.0 }));
    shoot(&dir, "opening", &opening, &d, View { size: (840.0, 440.0), ..base }, None);
    // 阵容 at the loading screen with made-up pulls and divisions, for the README: two divisions a side
    let mut divided = Model { battle: Some(fixture()), frame: opening.frame.clone(), ..Default::default() };
    {
        use radar_core::live::divisions::{Division, Kind, PlayerPull};
        let b = divided.battle.clone().unwrap();
        let id = |p: &Player| p.account_id.as_ref().and_then(|a| a.parse::<i64>().ok());
        let frame = divided.frame.as_mut().unwrap();
        (frame.stage, frame.sec) = (Some(2), None);
        (frame.ship_weights, frame.alerts) = (Vec::new(), Vec::new());
        frame.pulls = b
            .everyone()
            .filter_map(|p| {
                p.score?;
                let points = match p.name.as_str() {
                    "Player_02" => 14.0,  // band 7 deep purple
                    "Player_08" => 0.5,   // band 3 grey (1-line compact)
                    "Player_04" => -10.0, // band 0 red
                    "Player_01" => -6.0,  // band 1 orange
                    "Player_10" => 5.5,   // band 5 cyan
                    "Player_06" => 9.5,   // band 6 purple
                    "Player_09" => 2.5,   // band 4 green (1-line compact)
                    "Player_05" => -2.5,  // band 2 yellow (1-line compact)
                    "Player_03" => -2.5,  // band 2 yellow
                    "Player_12" => -9.5,  // band 0 red
                    _ => 0.0,
                };
                Some(PlayerPull { account: id(p)?, points })
            })
            .collect();
        let pull = |a: i64| frame.pulls.iter().find(|p| p.account == a).map_or(0.0, |p| p.points);
        // the kind by the two-player cut-offs of radar_core::live::divisions, without a record
        let division = |ally: bool, players: &[&Player]| {
            let accounts: Vec<i64> = players.iter().filter_map(|p| id(p)).collect();
            let core = accounts.iter().copied().max_by(|a, b| pull(*a).total_cmp(&pull(*b)));
            let points = accounts.iter().map(|a| pull(*a)).sum::<f64>() * 1.2;
            let kind = if points >= 15.0 { Kind::Boss } else if points <= -8.0 { Kind::Toy } else { Kind::Plain };
            Division { ally, accounts, points, record: None, kind, core }
        };
        // ours: the two best; theirs: the two best and the two worst
        fn ranked(players: &[Player]) -> Vec<&Player> {
            let mut scored: Vec<&Player> = players.iter().filter(|p| p.score.is_some()).collect();
            scored.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
            scored
        }
        let (a, e) = (ranked(&b.allies.players), ranked(&b.enemies.players));
        let divisions = vec![division(true, &a[..2]), division(false, &e[..2]), division(false, &e[e.len() - 2..])];
        divided.frame.as_mut().unwrap().divisions = divisions;
    }
    // 自定义, said here since 海猴式 is the default: the layout page's now.png is cut from it
    let custom = View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { ape: false, ..base.prefs }, ..base };
    shoot(&dir, "roster-divisions-1060", &divided, &d, custom, None);
    let ape= View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { ape: true, ..base.prefs }, ..base };
    shoot(&dir, "roster-ape-1060", &divided, &d, ape, None);
    // 海猴式 rows with the divisions together, as the layout page can pick
    let grouped = View { prefs: Prefs { group: Some(true), ..ape.prefs }, ..ape };
    shoot(&dir, "roster-ape-grouped-1060", &divided, &d, grouped, None);
    let dark = View { prefs: Prefs { dark: true, ..grouped.prefs }, ..grouped };
    shoot(&dir, "roster-ape-grouped-dark-1060", &divided, &d, dark, None);
    // six other figures, the battle's among them: what the layout page can set
    let figs = [Some(Fig::Pr), Some(Fig::Score), Some(Fig::Dealt), Some(Fig::Pull), Some(Fig::Karma), Some(Fig::Hp)];
    let picked = View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { figs, ..base.prefs }, ..base };
    shoot(&dir, "roster-figs-1060", &divided, &d, picked, None);
    // the battle running, with six of its own (layout.json figs_live)
    let mut running = divided;
    let frame = running.frame.as_mut().unwrap();
    (frame.stage, frame.sec) = (Some(0), Some(60.0));
    let b = running.battle.as_ref().unwrap();
    running.did = b
        .everyone()
        .enumerate()
        .filter_map(|(i, p)| {
            let account = p.account_id.as_ref()?.parse().ok()?;
            Some(PlayerNow { account, damage: 12_000.0 * (i % 7 + 1) as f64, exact: false, band: Some((i % 7) as u8), ..Default::default() })
        })
        .collect();
    shoot(&dir, "roster-ape-live-1060", &running, &d, grouped, None);
    let six = [Some(Fig::Dealt), Some(Fig::Hp), Some(Fig::ShipDamage), Some(Fig::Battles), Some(Fig::Win), Some(Fig::Xp)];
    let ran = View { size: (1060.0, 440.0), tab: Tab::Roster, prefs: Prefs { figs_live: Some(six), ..base.prefs }, ..base };
    shoot(&dir, "roster-figs-live-1060", &running, &d, ran, None);
    // after them the column is at its fullest: the share with its bar, what even odds take, and an
    // English map name that leaves the clock no room beside it
    let frame = opening.frame.as_mut().unwrap();
    (frame.sec, frame.risk) = (Some(600.0), Some(Risk { ours: 0.1, theirs: 0.2 }));
    frame.own.as_mut().unwrap().dealt = 6e4;
    shoot(&dir, "carry", &opening, &d, View { size: (840.0, 440.0), prefs: Prefs { maps: Maps::English, ..Default::default() }, ..base }, None);
    // the small window with all its rows: what even odds still take, and an alert
    let account = opening.battle.as_ref().unwrap().enemies.players[0].account_id.clone().unwrap().parse().unwrap();
    opening.frame.as_mut().unwrap().alerts = vec![Alert { account, ally: false, kind: "burst".into(), value: 52_000.0 }];
    let p = mini(&opening, &View { size: MINI, ..base }, &Approx);
    std::fs::write(dir.join("mini-full-native.png"), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
    say(&dir, "mini-full-native", &p);
    // pinned, and at the ends of what its edges can be dragged to
    for (name, w, locked) in [("locked", MINI.0, true), ("narrow", crate::view::MINI_MIN_W, false), ("wide", crate::view::MINI_MAX_W, false)] {
        let p = mini(&opening, &View { size: (w, MINI.1), locked, ..base }, &Approx);
        std::fs::write(dir.join(format!("mini-{name}-native.png")), kit::offscreen::png(&p.scene, w, 1.0, false).unwrap()).unwrap();
    }
    let p = mini(&live, &View { size: MINI, ..base }, &Approx);
    std::fs::write(dir.join("mini-native.png"), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
}

/// 沉没风险 with made-up chances: three ships, one, none, switched off, a narrow window, 主播模式, and the mini panel.
/// And 胜率解读 with one of everything it can say, and the pages of its details, `why-*`.
#[test]
#[ignore = "writes PNGs; run by hand to inspect 沉没风险"]
fn render_the_sinking_strip() {
    let (dir, d) = (shots_dir(), Lists::default());
    let ours = fixture().allies.players.len();
    let three = [(0, 0.72, 2), (1, 0.503, 1), (ours, 0.64, 1)];
    let base = View { scale: 1.0, tab: Tab::Focus, size: (1060.0, 440.0), fx: Fx { sink: (2, 0.5), ..Fx::default() }, ..Default::default() };
    let one = [three[0]];
    for (name, rows) in [("three", &three[..]), ("one", &one[..]), ("none", &[])] {
        let m = super::tests::sinking(rows);
        shoot(&dir, &format!("sink-{name}-1060"), &m, &d, base, None);
        shoot(&dir, &format!("sink-{name}-480"), &m, &d, View { size: (480.0, 440.0), ..base }, None);
        let p = mini(&m, &View { size: MINI, ..base }, &Approx);
        std::fs::write(dir.join(format!("sink-{name}-mini-native.png")), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
    }
    for w in [720.0, 1060.0] {
        shoot(&dir, &format!("why-{w}"), &super::tests::explained(), &d, View { size: (w, 440.0), ..base }, None);
    }
    for (tab, word) in [(WhyTab::Last, "last"), (WhyTab::Stands, "stands"), (WhyTab::Past, "past"), (WhyTab::Recent, "recent")] {
        shoot(&dir, &format!("why-{word}"), &super::tests::explained(), &d, View { size: (1060.0, 720.0), why: Some(tab), ..base }, None);
    }
    let mut m = super::tests::sinking(&three);
    shoot(&dir, "sink-off-1060", &m, &d, View { prefs: Prefs { sink: false, ..base.prefs }, ..base }, None);
    m.frame.as_mut().unwrap().streamer = m.joint.as_ref().unwrap().sink_rows.iter().enumerate().map(|(i, r)| (r.account, format!("Player_{:03}", i + 7))).collect();
    // the pointer on the third, whose tip says who sails it
    let v = View { prefs: Prefs { streamer: true, ..base.prefs }, fx: Fx::default(), size: (1060.0, 720.0), ..base };
    let at = page(&m, &d, &v, &Approx).tips.iter().rfind(|t| t.1 == "sink_ship").unwrap().0;
    shoot(&dir, "sink-streamer-1060", &m, &d, View { tip: Some((at.x + 60.0, at.y + 24.0)), ..v }, Some(720.0));
}

/// 本场交火, the line on what he did beside the verdict and the page it opens, 贡献面板, with the roster's way in; and the
/// two alerts of 实时预警 that are of the whole battle, in the window and the mini panel.
#[test]
#[ignore = "writes PNGs; run by hand to inspect 贡献面板 and 实时预警"]
fn render_the_contribution_and_the_alerts() {
    let (dir, d) = (shots_dir(), Lists::default());
    let base = View { scale: 1.0, tab: Tab::Focus, size: (1060.0, 720.0), ..Default::default() };
    let mut m = super::tests::contribution_match();
    // Synthetic settlement, including equal damage to two different HP pools.
    let panel = m.review.as_mut().unwrap().contribution.as_mut().unwrap();
    let rows = &mut panel.rows;
    let mut xp = super::tests::contribution_estimate();
    let parts = xp.parts.as_mut().unwrap();
    parts.damage = 240.;
    parts.by_target[6].damage = 1600;
    parts.by_target[8].damage = 800;
    parts.by_target[8].spotting = 760;
    parts.spotting = 76.;
    parts.captured = 120.;
    parts.defended = 14.;
    parts.detected = 2.;
    parts.potential = 8.;
    xp.without_spot = Some(729);
    rows[8].hp = Some(40000);
    let extra = radar_core::research::contribution::panel::Target {
        account: rows[8].account, damage: 16000, spot: Some(18000), killed: false,
    };
    let r = &mut rows[0];
    r.targets.as_mut().unwrap().push(extra);
    r.damage = Some(32000);
    r.spot = Some(18000);
    r.detected = Some(1);
    r.captured = Some(60);
    r.defended = Some(34);
    r.planes = Some(0);
    r.potential = Some(950000);
    r.raw = Some(824);
    r.xp = Some(1236);
    let rows = &m.review.as_ref().unwrap().contribution.as_ref().unwrap().rows;
    let of = |i: usize| contribution::link(contribution::current(&m).unwrap(), rows[i].account);
    for w in [480.0, 720.0, 1060.0] {
        let v = View { size: (w, 720.0), ..base };
        shoot(&dir, &format!("settled-{w}"), &m, &d, v, None);
        shoot(&dir, &format!("settled-roster-{w}"), &m, &d, View { tab: Tab::Roster, open: Some((false, 0)), sections: !0, ..v }, None);
        shoot(&dir, &format!("engaged-{w}"), &super::tests::engaged(), &d, v, None);
        shoot(&dir, &format!("important-{w}"), &super::tests::important_scene(), &d, v, None);
        for (who, i) in [("mine", 1), ("mate", 0), ("foe", 7)] {
            let mut told = View { contribution: of(i), ..v };
            told.estimate.value = (i == 0).then_some(xp);
            shoot(&dir, &format!("contribution-{who}-{w}"), &m, &d, told, Some(if w >= 1060. { 970. } else { 1340. }));
        }
    }
    let m = super::tests::important_scene();
    let p = mini(&m, &View { size: MINI, ..base }, &Approx);
    std::fs::write(dir.join("important-mini-native.png"), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
}

/// The mini window's open padlock in the first minute: on each colour of the head band, hovered, faded, and through its hops.
#[test]
#[ignore = "writes PNGs; run by hand to inspect the padlock that asks to be shut"]
fn render_the_asking_padlock() {
    let dir = shots_dir();
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    super::tests::play(&mut m);
    m.ended = false;
    let shot = |name: &str, m: &Model, v: View| {
        let p = mini(m, &View { size: MINI, scale: 2.0, ..v }, &Approx);
        std::fs::write(dir.join(format!("lock-{name}.png")), kit::offscreen::png(&p.scene, MINI.0, 2.0, false).unwrap()).unwrap();
    };
    let at = |lock: f32| View { fx: Fx { lock, ..Fx::default() }, ..Default::default() };
    for (name, p) in [("ahead", 0.72), ("even", 0.5), ("behind", 0.28)] {
        let f = m.frame.as_mut().unwrap();
        (f.sec, f.p, m.pre) = (Some(10.0), Some(p), Some(p));
        shot(&format!("{name}-before"), &m, at(f32::INFINITY));
        shot(name, &m, at(0.17));
        shot(&format!("{name}-hover"), &m, View { hover: Some(Hit::Lock), ..at(0.7) });
        shot(&format!("{name}-faded"), &m, View { prefs: Prefs { mini_opacity: 0, ..Default::default() }, ..at(0.17) });
        shot(&format!("{name}-locked"), &m, View { locked: true, ..at(0.17) });
    }
    for i in 0..12 {
        shot(&format!("hop-{i:02}"), &m, at(i as f32 * 0.055));
    }
}

/// The made-up scenes of the joint models' fields (ui/fixtures/joint-scenes.json): the page, a narrow window and the mini panel.
#[test]
#[ignore = "writes PNGs; run by hand to inspect 局势易变, 沉没风险 and the damage column"]
fn render_the_joint_scenes() {
    let (dir, d) = (shots_dir(), Lists::default());
    let base = View { scale: 1.0, tab: Tab::Focus, size: (1060.0, 720.0), ..Default::default() };
    for (name, tab) in [("countdown", Tab::Focus), ("random", Tab::Focus), ("random", Tab::Roster), ("two-minutes", Tab::Focus), ("first-alert", Tab::Focus), ("ranked", Tab::Roster), ("operation-after", Tab::Roster), ("random-after", Tab::Roster), ("no-data", Tab::Roster), ("stopped", Tab::Focus)] {
        let mut steps = super::tests::scene(name);
        if name == "stopped" {
            steps[0].stalled = true;
        }
        for (i, m) in steps.iter().enumerate() {
            let what = format!("joint-{name}-{i}-{}", if tab == Tab::Roster { "roster" } else { "focus" });
            // a high 局势易变 on its yellow half second, in 沉没风险's first warning on its dark one
            let fx = if name == "first-alert" && i == 1 { Fx { sink: (1, 0.5), volatile: 0.5, ..Fx::default() } } else { Fx { volatile: 0.0, ..Fx::default() } };
            shoot(&dir, &what, m, &d, View { tab, fx, ..base }, Some(720.0));
            shoot(&dir, &format!("{what}-narrow"), m, &d, View { tab, fx, size: (480.0, 720.0), ..base }, Some(720.0));
            let p = mini(m, &View { size: MINI, fx, ..base }, &Approx);
            std::fs::write(dir.join(format!("{what}-mini-native.png")), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
        }
    }
    // 主播模式, and a player opened for the two rows of damage
    let mut m = super::tests::scene("random").remove(0);
    let open = View { tab: Tab::Roster, open: Some((false, 0)), ..base };
    shoot(&dir, "joint-random-open", &m, &d, open, Some(900.0));
    let accounts: Vec<i64> = m.battle.as_ref().unwrap().everyone().filter_map(|p| p.account_id.as_ref()?.parse().ok()).collect();
    m.frame.as_mut().unwrap().streamer = accounts.iter().enumerate().map(|(i, a)| (*a, format!("Player_{:03}", i + 7))).collect();
    shoot(&dir, "joint-random-streamer", &m, &d, View { prefs: Prefs { streamer: true, ..base.prefs }, ..base }, Some(720.0));
}

#[test]
#[ignore = "writes PNG; run by hand to inspect a hidden player"]
fn render_a_hidden_player() {
    let dir = shots_dir();
    let mut b = fixture();
    b.enemies.players[2].estimate = Some(crate::battle::Guess { pr: 1184.0, band: Some((702.0, 1549.0)), games: 3 });
    let mut m = Model { battle: Some(b), ..Default::default() };
    let v = View { size: (1060.0, 440.0), scale: 1.0, tab: Tab::Roster, open: Some((true, 2)), ..Default::default() };
    shoot(&dir, "roster-seen-before", &m, &Lists::default(), v, None);
    play(&mut m);
    shoot(&dir, "roster-seen", &m, &Lists::default(), v, None);
}
#[test]
#[ignore = "writes PNG; run by hand to inspect 玩家备注"]
fn render_noted_players() {
    let dir = shots_dir();
    let mut b = fixture();
    let mut notes = radar_core::notes::Notes::default();
    for (team, i, id) in [(0, 1, "7001"), (0, 4, "7002"), (1, 0, "7003"), (1, 3, "7004")] {
        let p = &mut if team == 0 { &mut b.allies } else { &mut b.enemies }.players[i];
        p.account_id = Some(id.into());
    }
    let at = |map: &str, ship: &str, name: &str| radar_core::notes::Place { map: map.into(), ship: ship.into(), ship_name: name.into(), lesta: false };
    let day = 1_797_400_000;
    notes.toggle("7001", "a", "好队友", day);
    notes.add("7001", "a", "会报点，跟得上", &at("16_OC_bees_to_honey", "PASB018", "Iowa"), day);
    notes.add("7002", "b", "上次开局就冲", &at("", "", ""), day);
    notes.add("7002", "b", "这次又冲了", &at("17_NA_fault_line", "", ""), day + 86_400);
    notes.toggle("7003", "c", "海猴", day);
    notes.make("7003", "c", "打野王", day);
    for (k, text) in ["开局就冲进 B 点送了", "又是他，打野不推点", "这把居然在报点", "老样子", "压着打了一整局", "最后救了一手", "第七条"].iter().enumerate() {
        notes.add("7003", "c", text, &at("19_OC_prey", "PJSD012", "Shimakaze"), day + k as u64 * 86_400);
    }
    notes.toggle("7004", "d", "大佬", day);
    let mut live = Model { battle: Some(b), ..Default::default() };
    play(&mut live);
    let d = Lists { notes: Some(&notes), contacts: "新贴了 23 人 · 好友 20 · 黑名单 3", ..Lists::default() };
    let v = View { size: (1060.0, 440.0), scale: 1.0, tab: Tab::Roster, open: Some((true, 0)), ..Default::default() };
    shoot(&dir, "roster-notes", &live, &d, v, None);
    let quick = crate::view::Quick { account: "7003".into(), name: "c".into(), at: (760.0, 150.0) };
    shoot(&dir, "roster-quick-tags", &live, &Lists { quick: Some(&quick), ..d }, View { open: None, hover: Some(Hit::QuickTag(2)), ..v }, None);
    let opened_7003 = (BookSec::Recent, 7003);
    shoot(&dir, "notebook", &live, &Lists { book: Some(&opened_7003), ..d }, View { tab: Tab::Notebook, open: None, ..v }, None);
    // 导入好友分组: the groups read, two ticked; and the window that asks before the mod goes in
    let g = |tag: &str, n: usize| radar_core::notes::Group { tag: tag.into(), people: (0..n).map(|i| (i.to_string(), String::new())).collect() };
    let found = [g("好友", 97), g("黑名单", 23), g("DAlao", 12)];
    let picking = Lists { found: &found, contacts: "读到了，选要导入的分组", ..d };
    shoot(&dir, "notebook-groups", &live, &picking, View { tab: Tab::Notebook, open: None, pick: 0b101, ..v }, None);
    let asking = Lists { mod_at: r"D:\World_of_Warships\bin\13699633\res_mods\PnFMods\PotatoRadarFriends", ..d };
    shoot(&dir, "notebook-mod-ask", &live, &asking, View { tab: Tab::Notebook, open: None, mod_ask: Some(crate::view::Ask::Notes), ..v }, Some(440.0));
    // 帮助, the third question opened
    shoot(&dir, "help", &live, &d, View { tab: Tab::Help, open: None, help: Some(2), ..v }, None);
}
/// A ranked battle with all it can say of its players.
pub(super) fn ranked() -> Battle {
    let mut b = fixture();
    b.mode = "ranked".into();
    // made-up numbers: a grinder in gold, a few rows short of ranked games, one without a league, one never asked
    for (i, p) in b.allies.players.iter_mut().chain(b.enemies.players.iter_mut()).enumerate() {
        if i == 5 {
            continue;
        }
        let f = i as f64;
        let league = match i % 4 {
            0 => Some(League { league: 1, battles: 140.0 + f, wins: 78.0 }),
            1 => Some(League { league: 1, battles: 12.0, wins: 4.0 }),
            2 => Some(League { league: 2, battles: 60.0, wins: 31.0 + f }),
            _ => None,
        };
        p.ranked = Some(Ranked {
            solo: RankLine { battles: 3000.0 + 100.0 * f, wins: 1600.0, damage: 2.1e8, xp: 3.6e6 },
            rank: RankLine { battles: 200.0 + 10.0 * f, wins: 110.0, damage: 1.2e7, xp: 2.9e5 },
            ship: Some(RankBlend { win_rate: 48.0 + f, damage: 52_000.0 + 3000.0 * f, xp: 1400.0, rank_battles: if i % 3 == 0 { 6.0 } else { 45.0 }, solo_battles: 20.0 }),
            league,
            seasons: vec![
                Season { name: "第24赛季".into(), tier: Some(10), league: Some(1), best_rank: Some(3), battles: 35.0, wins: 19.0, damage: 2.1e6 },
                Season { name: "第23赛季".into(), tier: Some(8), league: Some(2), best_rank: None, battles: 12.0, wins: 5.0, damage: 0.0 },
            ],
            eq: Some(RankEquiv { win_rate: Some(47.0 + 0.8 * f), pr: Some(900.0 + 90.0 * f), score: p.score, ship_win_rate: Some(46.0 + 0.9 * f), xp: Some(950.0 + 30.0 * f) }),
        });
    }
    b
}
#[test]
#[ignore = "writes PNGs; run by hand to inspect a ranked roster"]
fn render_a_ranked_roster() {
    let dir = shots_dir();
    let before = Model { battle: Some(ranked()), ..Default::default() };
    let v = View { size: (1060.0, 440.0), scale: 1.0, tab: Tab::Roster, ..Default::default() };
    shoot(&dir, "roster-ranked-1060", &before, &Lists::default(), v, None);
    shoot(&dir, "roster-ranked-open", &before, &Lists::default(), View { open: Some((true, 0)), size: (1060.0, 700.0), ..v }, None);
}

/// The ground of a picture of the release notes (crates/radar-app/assets/news): 设置 at twice the size, 收集对局信息
/// ticked and every mode not, as 0.1.14's note on 紧急代查 says to have it for no uploads. Cropped by hand.
#[test]
#[ignore = "writes a PNG; run by hand when a picture of the notes is made again"]
fn render_the_news_ground() {
    let dir = shots_dir();
    for (key, lang) in [("zh", Lang::Zh), ("tw", Lang::Tw), ("en", Lang::En), ("ja", Lang::Ja)] {
        let prefs = Prefs { lang, relay: true, uploads: [false; 4], ..Prefs::default() };
        let v = View { scale: 2.0, size: (840.0, 720.0), tab: Tab::Settings, topic: Some(Topic::Share), prefs, ..Default::default() };
        let p = page(&Model::default(), &Lists::default(), &v, &Approx);
        std::fs::write(dir.join(format!("news-ground-settings-{key}.png")), kit::offscreen::png(&p.scene, v.size.0, v.scale, false).unwrap()).unwrap();
        // where each text is, for the crop (tools: the picture's script reads the rows off it)
        say(&dir, &format!("news-ground-settings-{key}"), &p);
    }
}

/// 设置 with its two update rows, and the window about a newer release: asking, fetching, and refused.
#[test]
#[ignore = "writes PNGs; run by hand after a change of the update window"]
fn render_the_update_window() {
    let dir = shots_dir();
    let notes = ["修了对局结束后伤害不更新的问题", "设置里新增自动更新", "启动更快"];
    let r: crate::update::Release = serde_json::from_value(serde_json::json!({"version": "0.1.1", "exe": "radar-app.exe", "size": 8_252_416, "sha256": "", "notes": notes, "sig": ""})).unwrap();
    let (none, found) = (Lists::default(), Lists { release: Some(&r), ..Lists::default() });
    let base = View { scale: 1.0, size: (840.0, 440.0), ..Default::default() };
    let m = Model::default();
    shoot(&dir, "update-settings-latest", &m, &none, View { tab: Tab::Settings, topic: Some(Topic::Update), update: Update::Latest, ..base }, None);
    shoot(&dir, "update-settings-found", &m, &found, View { tab: Tab::Settings, topic: Some(Topic::Update), update: Update::Found, ..base }, None);
    for (name, update) in [("asking", Update::Asking), ("loading", Update::Loading(3_400_000)), ("broken", Update::Broken(crate::update::BROKEN)), ("stuck", Update::Broken(crate::update::STUCK))] {
        shoot(&dir, &format!("update-{name}"), &m, &found, View { update, fold: 1, ..base }, Some(440.0));
    }
    shoot(&dir, "update-settings-stuck", &m, &found, View { tab: Tab::Settings, topic: Some(Topic::Update), update: Update::Failed(crate::update::STUCK), ..base }, None);
    shoot(&dir, "update-told", &m, &none, View { told: true, ..base }, Some(440.0));
    shoot(&dir, "update-purged", &m, &none, View { purged: true, ..base }, Some(440.0));
    shoot(&dir, "update-share", &m, &none, View { share_ask: true, ..base }, Some(440.0));
    // Argus-style release log dialogs (before update & after update, including smallest window and en/ja)
    let r_log: crate::update::Release = serde_json::from_value(serde_json::json!({
        "version": "0.1.13",
        "exe": "radar-app.exe",
        "size": 8_252_416,
        "sha256": "",
        "notes": notes,
        "sig": "",
        "changelog": crate::changelog::OWN,
    }))
    .unwrap();
    let found_log = Lists { release: Some(&r_log), from_github: true, running: Some("0.1.10"), ..Lists::default() };
    let found_mirror = Lists { from_github: false, ..found_log };
    let news_lists = Lists { running: Some("0.1.13"), ..Lists::default() };
    let render_at = |name: &str, d: &Lists, v: View| {
        let p = page(&m, d, &v, &Approx);
        let png = kit::offscreen::png(&p.scene, v.size.0, 1.0, false).unwrap();
        std::fs::write(dir.join(format!("{name}-native.png")), png).unwrap();
        say(&dir, &format!("{name}-native"), &p);
    };
    let page_v = View { size: (840.0, PAGE_H), ..base };
    render_at("update-log-collapsed", &found_log, View { update: Update::Asking, fold: 1, ..page_v });
    render_at("update-log-expanded", &found_log, View { update: Update::Asking, fold: u64::MAX, ..page_v });
    let mut scrolled = Scroll::default();
    scrolled.fit(0.0, 1e6);
    scrolled.jump(80.0);
    render_at("update-log-smallest", &found_mirror, View { update: Update::Asking, fold: u64::MAX, log: scrolled, size: crate::app::MIN, ..base });
    render_at("update-news", &news_lists, View { news: Some("0.1.10"), fold: u64::MAX, ..page_v });
    render_at("update-news-en", &news_lists, View { news: Some("0.1.10"), fold: u64::MAX, prefs: Prefs { lang: Lang::En, ..base.prefs }, ..page_v });
    render_at("update-news-ja", &news_lists, View { news: Some("0.1.10"), fold: u64::MAX, prefs: Prefs { lang: Lang::Ja, ..base.prefs }, ..page_v });
    // the window after the update with the release's pictures, taken from the assets as from their zip
    let top: &'static [crate::changelog::Entry] = Box::leak(crate::changelog::parse(crate::changelog::OWN).into_boxed_slice());
    let pictured = Lists { running: Some(top[0].version.as_str()), ..Lists::default() };
    crate::news::fetch_over(&[&top[0]], &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/news"), &[]);
    for (name, lang) in [("", Lang::Zh), ("-en", Lang::En), ("-ja", Lang::Ja), ("-tw", Lang::Tw)] {
        let prefs = Prefs { lang, ..base.prefs };
        render_at(&format!("update-news-pictured{name}"), &pictured, View { news: Some(top[1].version.as_str()), fold: u64::MAX, prefs, ..page_v });
        let mut scrolled = Scroll::default();
        scrolled.fit(0.0, 1e6);
        scrolled.jump(260.0);
        render_at(&format!("update-news-pictured{name}-down"), &pictured, View { news: Some(top[1].version.as_str()), fold: u64::MAX, log: scrolled, prefs, ..page_v });
    }
    render_at("update-news-pictured-smallest", &pictured, View { news: Some(top[1].version.as_str()), fold: u64::MAX, size: crate::app::MIN, ..base });
    // 主播模式 being ticked: the window shared with 小本本 asks first; and 设置 with the friends mod's row
    use radar_core::streamer::Link;
    let asking = Lists { mod_at: r"D:\World_of_Warships\bin\13699633\res_mods\PnFMods\PotatoRadarFriends", ..none };
    shoot(&dir, "streamer-ask", &m, &asking, View { tab: Tab::Settings, mod_ask: Some(crate::view::Ask::Streamer), ..base }, Some(560.0));
    let streamer = View { tab: Tab::Settings, topic: Some(Topic::Display), prefs: Prefs { streamer: true, ..base.prefs }, ..base };
    shoot(&dir, "streamer-settings-linked", &m, &Lists { friends: Some(Link::Friends(97)), mod_in: true, ..none }, streamer, None);
    shoot(&dir, "streamer-drop-failed", &m, &Lists { mod_in: true, drop_failed: true, ..none }, View { tab: Tab::Settings, topic: Some(Topic::Display), ..base }, None);
    shoot(&dir, "update-share-smallest", &m, &none, View { share_ask: true, size: crate::app::MIN, ..base }, Some(crate::app::MIN.1));
    let p = mini(&m, &View { size: MINI, update: Update::Found, ..base }, &Approx);
    std::fs::write(dir.join("update-mini-native.png"), kit::offscreen::png(&p.scene, MINI.0, 1.0, false).unwrap()).unwrap();
}

#[test]
#[ignore = "writes PNGs; run by hand after a change of the Store version"]
fn render_the_store_version() {
    let dir = shots_dir();
    let m = Model::default();
    for (key, lang) in [("zh", Lang::Zh), ("tw", Lang::Tw), ("en", Lang::En), ("ja", Lang::Ja)] {
        let prefs = Prefs { lang, stats: false, ..Prefs::default() };
        let base = View { scale: 1.0, size: (840.0, 440.0), store: true, prefs, ..Default::default() };
        let faq = Lists::default();
        for (name, v) in [
            ("window", View { share_ask: true, ..base }),
            ("window-smallest", View { share_ask: true, size: crate::app::MIN, ..base }),
            ("settings", View { tab: Tab::Settings, size: (840.0, PAGE_H), ..base }),
            ("settings-share", View { tab: Tab::Settings, topic: Some(Topic::Share), size: (840.0, 440.0), ..base }),
            ("settings-update", View { tab: Tab::Settings, topic: Some(Topic::Update), size: (840.0, 440.0), ..base }),
            ("help", View { tab: Tab::Help, help: Some(16), help_cat: help::cat_of(16), size: (840.0, 760.0), ..base }),
        ] {
            let p = page(&m, &faq, &v, &Approx);
            std::fs::write(dir.join(format!("store-{name}-{key}.png")), kit::offscreen::png(&p.scene, v.size.0, v.scale, false).unwrap()).unwrap();
            say(&dir, &format!("store-{name}-{key}"), &p);
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
#[ignore = "writes PNGs; run by hand to inspect 小本本分组"]
fn render_the_notebook() {
    let dir = shots_dir();
    let mut notes = radar_core::notes::Notes::default();
    let day = 1_797_400_000u64;
    let place = |map: &str, ship: &str, name: &str| radar_core::notes::Place { map: map.into(), ship: ship.into(), ship_name: name.into(), lesta: false };
    let mut groups = Vec::new();
    groups.push(radar_core::notes::Group {
        tag: "好友".into(),
        people: (1..=97).map(|i| (format!("{}", 10_000 + i), format!("Friend_{i:02}"))).collect(),
    });
    groups.push(radar_core::notes::Group {
        tag: "黑名单".into(),
        people: (1..=23).map(|i| (format!("{}", 20_000 + i), format!("Blacklisted_{i:02}"))).collect(),
    });
    let dalao: Vec<_> = (1..=6)
        .map(|i| (format!("{}", 10_000 + i), format!("Friend_{i:02}")))
        .chain((1..=6).map(|i| (format!("{}", 30_000 + i), format!("DAlao_{i:02}"))))
        .collect();
    groups.push(radar_core::notes::Group { tag: "DAlao".into(), people: dalao });
    notes.import(&groups, day);
    notes.add("20001", "Blacklisted_01", "开局送一血还喷队友", &place("16_OC_bees_to_honey", "PASB018", "Iowa"), day + 10);
    notes.add("10001", "Friend_01", "配合默契，防空护航", &place("19_OC_prey", "PJSD012", "Shimakaze"), day + 20);
    notes.add("30001", "DAlao_01", "会看小地图转场", &place("34_OC_islands", "PASC020", "Des Moines"), day + 30);
    notes.add("40001", "Untagged_01", "没贴标签但记了一条", &place("17_NA_fault_line", "", ""), day + 40);

    let scrolled = |offset: f32| {
        let mut s = Scroll::default();
        s.fit(0.0, 1e6);
        s.jump(offset);
        s
    };
    let d = Lists { notes: Some(&notes), contacts: "新贴了 126 人 · 好友 97 · 黑名单 23 · DAlao 12", ..Lists::default() };
    let base = View { size: (1060.0, PAGE_H), scale: 1.0, tab: Tab::Notebook, ..Default::default() };
    shoot(&dir, "notebook-folded-1060", &Model::default(), &d, View { pane: scrolled(1e5), ..base }, Some(PAGE_H));
    shoot(&dir, "notebook-folded-full-1060", &Model::default(), &d, base, None);

    let black_idx = super::notebook::section_keys(&notes).iter().position(|k| k.as_deref() == Some("黑名单")).unwrap();
    let open_black = [Some("黑名单".to_string())];
    let d_open = Lists { book_open: &open_black, ..d };
    let probe = page(&Model::default(), &d_open, &View { size: (1060.0, 3000.0), ..base }, &Approx);
    let fold_y = probe.hits.iter().find(|h| h.1 == Hit::BookFold(black_idx)).unwrap().0.y;
    let black_view = View { pane: scrolled((fold_y - NAV - 12.0).max(0.0)), ..base };
    shoot(&dir, "notebook-blacklist-open-1060", &Model::default(), &d_open, black_view, Some(PAGE_H));
    shoot(&dir, "notebook-drop-tag-ask-1060", &Model::default(), &Lists { drop_tag: Some("黑名单"), ..d_open }, View { mod_ask: Some(Ask::DropTag), ..black_view }, Some(PAGE_H));
    // 标签: as it is, one on its way up, in the narrowest window, and one deleted
    let tags = View { book_tags: true, ..base };
    shoot(&dir, "notebook-tags-1060", &Model::default(), &d, tags, Some(PAGE_H));
    shoot(&dir, "notebook-tags-dragged-1060", &Model::default(), &d, View { tag_drag: Some((7, -190.0)), ..tags }, Some(PAGE_H));
    shoot(&dir, "notebook-tags-480", &Model::default(), &d, View { size: (480.0, PAGE_H), ..tags }, Some(PAGE_H));
    shoot(&dir, "notebook-tags-drop-ask-1060", &Model::default(), &Lists { drop_tag: Some("挂机"), ..d }, View { mod_ask: Some(Ask::DropTag), ..tags }, Some(PAGE_H));
}

/// 设置: 快捷设置 with nothing to say, on a first start and with every trouble at once, then each category.
#[test]
#[ignore = "writes PNGs; run by hand to inspect 设置"]
fn render_the_settings() {
    let dir = shots_dir();
    let games = [
        GameRow { path: r"D:\World_of_Warships".into(), note: "WG 游戏中心 · 最近一局：今天 · 自动选的".into() },
        GameRow { path: r"D:\SteamLibrary\steamapps\common\World of Warships".into(), note: "Steam · 最近一局：1 年前".into() },
    ];
    let got = answer();
    let read = Got { answer: recent::Answer { unread_before: None, import_last: Some(recent::ImportLast { filled: 115, ..Default::default() }), ..got.answer.clone() }, down: false };
    let fresh = Got { answer: recent::Answer { unread_before: Some("20261217_120000".into()), import_last: None, ..got.answer.clone() }, down: false };
    let r: crate::update::Release = serde_json::from_value(serde_json::json!({"version": "0.1.99", "exe": "radar-app.exe", "size": 8_252_416, "sha256": "", "notes": [], "sig": ""})).unwrap();
    let still = Lists { games: &games, game: Some(0), recent: Some(&read), ..Lists::default() };
    let linked = Lists { friends: Some(radar_core::streamer::Link::Friends(97)), mod_in: true, ..still };
    let key = |vk| Some(HotkeyBind { modifiers: 3, vk });
    for (w, dark) in [(1060.0, false), (1060.0, true), (840.0, false), (480.0, false)] {
        let tag = format!("{w}{}", if dark { "-dark" } else { "" });
        let prefs = Prefs { dark, ..Prefs::default() };
        let base = View { size: (w, PAGE_H), scale: 1.0, tab: Tab::Settings, prefs, hotkeys: [key(0x52), None], ..Default::default() };
        let streamer = View { prefs: Prefs { streamer: true, ..prefs }, ..base };
        let m = Model::default();
        shoot(&dir, &format!("set-quick-{tag}"), &m, &linked, streamer, Some(PAGE_H));
        shoot(&dir, &format!("set-quick-first-{tag}"), &m, &Lists { recent: Some(&fresh), ..still }, base, Some(PAGE_H));
        shoot(&dir, &format!("set-quick-lost-{tag}"), &m, &Lists { release: Some(&r), ..Lists::default() }, View { update: Update::Found, hotkey_conflict: [true, false], ..base }, Some(PAGE_H));
        for topic in Topic::ALL {
            shoot(&dir, &format!("set-{topic:?}-{tag}"), &m, &linked, View { topic: Some(topic), ..streamer }, Some(PAGE_H));
        }
        let shut = View { topic: Some(Topic::Share), prefs: Prefs { relay: false, ..prefs }, ..base };
        shoot(&dir, &format!("set-share-off-{tag}"), &m, &still, shut, Some(PAGE_H));
        // the longest text of a hotkey's row
        shoot(&dir, &format!("set-key-{tag}"), &m, &still, View { topic: Some(Topic::Keys), capturing_hotkey: Some(0), hotkey_conflict: [true, false], ..base }, Some(PAGE_H));
    }
}

/// 船名使用游戏本地翻译: ticked/available, info unfolded, and unavailable with its notice, at three widths.
#[test]
#[ignore = "writes PNGs; run by hand to inspect 船名使用游戏本地翻译"]
fn render_local_game_ship_names_settings() {
    let dir = shots_dir();
    let m = Model::default();
    for w in [1060.0, 840.0, 480.0] {
        let base = View { size: (w, 900.0), scale: 1.0, tab: Tab::Settings, topic: Some(Topic::Display), prefs: Prefs { local_ship_names: true, zh: false, ..Prefs::default() }, ..Default::default() };
        let on = Lists { local_names: crate::local_names::Ui { available: true, notice: "" }, ..Lists::default() };
        shoot(&dir, &format!("local-names-{w}"), &m, &on, base, None);
        shoot(&dir, &format!("local-names-info-{w}"), &m, &on, View { local_names_info: true, ..base }, None);
        let off = Lists { local_names: crate::local_names::Ui { available: false, notice: crate::local_names::Problem::Lesta.message() }, ..Lists::default() };
        shoot(&dir, &format!("local-names-off-{w}"), &m, &off, base, None);
    }
}

#[test]
#[ignore = "writes PNGs; run by hand to inspect 帮助和反馈"]
fn render_help_and_feedback() {
    let dir = shots_dir();
    let shoot_exact = |name: &str, d: &Lists, v: View| {
        let p = page(&Model::default(), d, &v, &Approx);
        let png = kit::offscreen::png(&p.scene, v.size.0, 1.0, false).unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
        say(&dir, name, &p);
    };
    let idle = FeedbackStatus::Idle;
    let sent = FeedbackStatus::Sent("F20261218-a1b2c3d4".into());
    let quota = FeedbackStatus::OverQuota;
    let sample_draft = "希望能加一个按舰种筛选历史战绩的功能\n在 720 宽度下也想看清楚每局的伤害和表现。";
    for (lang, tag) in [(Lang::Zh, "zh"), (Lang::En, "en")] {
        for w in [720.0, 1060.0] {
            let base = View {
                size: (w, PAGE_H),
                scale: 1.0,
                tab: Tab::Help,
                prefs: Prefs { lang, share_asked: true, ..Prefs::default() },
                ..Default::default()
            };
            shoot_exact(&format!("help-{tag}-{w:.0}-closed"), &Lists::default(), base);
            let open_d = Lists { feedback: Some(FeedbackView { open: true, draft: sample_draft, remaining: 3, status: &idle }), ..Lists::default() };
            shoot_exact(&format!("help-{tag}-{w:.0}-open"), &open_d, base);
            let sent_d = Lists { feedback: Some(FeedbackView { open: true, draft: "", remaining: 2, status: &sent }), ..Lists::default() };
            shoot_exact(&format!("help-{tag}-{w:.0}-sent"), &sent_d, base);
            let quota_d = Lists { feedback: Some(FeedbackView { open: true, draft: sample_draft, remaining: 0, status: &quota }), ..Lists::default() };
            shoot_exact(&format!("help-{tag}-{w:.0}-quota"), &quota_d, base);
            shoot_exact(&format!("help-{tag}-{w:.0}-sponsor"), &Lists::default(), View { help_tab: HelpTab::Sponsor, ..base });
        }
    }
    let max_faq = super::help::FAQ.len().saturating_sub(1);
    for (name, w, h, idx) in [
        ("help-zh-720-faq0", 720.0, 1800.0, 0),
        ("help-zh-1060-faq0", 1060.0, 1800.0, 0),
        ("help-zh-1060-faq1", 1060.0, 1200.0, 1),
        ("help-zh-720-faq4", 720.0, 1600.0, 4),
        ("help-zh-720-faq5", 720.0, 1400.0, 5),
    ] {
        let target = idx.min(max_faq);
        let faq_v = View {
            size: (w, h),
            scale: 1.0,
            tab: Tab::Help,
            help_cat: super::help::cat_of(target),
            help: Some(target),
            prefs: Prefs { lang: Lang::Zh, share_asked: true, ..Prefs::default() },
            ..Default::default()
        };
        shoot_exact(name, &Lists::default(), faq_v);
    }
    // the statement, in each window language and at both widths
    for (lang, tag) in [(Lang::Zh, "zh"), (Lang::Tw, "tw"), (Lang::En, "en"), (Lang::Ja, "ja")] {
        for w in [720.0, 1060.0] {
            let base = View {
                size: (w, PAGE_H),
                scale: 1.0,
                tab: Tab::Help,
                help_cat: super::help::CATS.len() - 1,
                prefs: Prefs { lang, share_asked: true, ..Prefs::default() },
                ..Default::default()
            };
            shoot_exact(&format!("help-{tag}-{w:.0}-statement"), &Lists::default(), base);
            if lang == Lang::Zh {
                for (i, of) in [(max_faq - 1, "zh"), (max_faq, "en")] {
                    shoot_exact(&format!("help-{tag}-{w:.0}-statement-{of}"), &Lists::default(), View { size: (w, 3200.0), help: Some(i), ..base });
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
#[ignore = "writes 12 PNGs for 随机/排位/军团战 on 战绩 and 历史 at 720 and 1060"]
fn render_mode_tabs() {
    let dir = shots_dir();
    let got = answer();
    let history = logged(&got);
    let d = Lists { history: Some(&history), recent: Some(&got), me: Some("gasome"), ..Lists::default() };
    for mode in [recent::BattleMode::Pvp, recent::BattleMode::Ranked, recent::BattleMode::Clan] {
        for (tab, tab_name, exact_h) in [(Tab::Stats, "stats", None), (Tab::History, "hist", Some(PAGE_H))] {
            for w in [720.0, 1060.0] {
                let v = View { tab, mode, size: (w, PAGE_H), scale: 1.0, ..Default::default() };
                shoot(&dir, &format!("mode-{}-{tab_name}-{w:.0}", mode.key()), &Model::default(), &d, v, exact_h);
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// 战绩 and 历史 of a player with an account on either realm, 全部账号 and then one picked (the battles are the sample's
/// either way), and the switch's tip. The two newest battles and the two ships on top of the week are of one id, WG's
/// and Lesta's ship.
#[test]
#[ignore = "writes PNGs of 战绩 and 历史 with two accounts"]
fn render_the_accounts() {
    let dir = shots_dir();
    let mut got = answer();
    let account = |id: i64, region: &str, name: &str| recent::Account { id, region: region.into(), name: name.into() };
    got.answer.accounts = vec![account(2_900_000_002, "ASIA", "Player_02"), account(29_000_009, "RU", "Player_09")];
    let ships = [("3340711376", "Rodina Golden", 10, false), ("3340711376L", "Nesokrushimy", 11, true)];
    let newest: Vec<String> = got.answer.battles.values().rev().filter(|b| b.mode == "pvp" || b.mode.is_empty()).take(2).map(|b| b.id.clone()).collect();
    for (i, (key, name, tier, lesta)) in ships.into_iter().enumerate() {
        got.answer.ships.insert(key.into(), recent::ShipInfo { name: name.into(), tier, lesta, ..Default::default() });
        got.answer.battles.get_mut(&newest[i]).unwrap().ship = key.into();
        got.answer.summary.periods.get_mut("7d").unwrap().as_mut().unwrap().ships[i].ship = key.into();
    }
    let history = logged(&got);
    for picked in [None, Some(0), Some(1)] {
        got.answer.account = picked.map(|i: usize| got.answer.accounts[i].id);
        let d = Lists { history: Some(&history), recent: Some(&got), ..Lists::default() };
        let who = picked.map_or("all".into(), |i| i.to_string());
        for (tab, name) in [(Tab::Stats, "stats"), (Tab::History, "hist")] {
            for w in [720.0, 840.0, 1060.0] {
                let v = View { tab, size: (w, PAGE_H), scale: 1.0, ..Default::default() };
                shoot(&dir, &format!("accounts-{who}-{name}-{w:.0}"), &Model::default(), &d, v, (tab == Tab::History).then_some(PAGE_H));
                let tips = page(&Model::default(), &d, &View { prefs: Prefs { lang: lang(), ..v.prefs }, ..v }, &Approx).tips;
                if let Some((r, _)) = tips.iter().find(|t| t.1 == "account").filter(|_| picked.is_none() && tab == Tab::Stats) {
                    shoot(&dir, &format!("accounts-tip-{w:.0}"), &Model::default(), &d, View { tip: Some((r.x + 4.0, r.y + 4.0)), ..v }, Some(PAGE_H));
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
#[ignore = "writes PNGs of 军团战 in 历史 at each step of its 执行 column, with its tips"]
fn render_clan_mistakes() {
    let dir = shots_dir();
    let mut got = answer();
    // one of each: as the sample has them, and the longest there can be
    got.answer.battles.get_mut("20261211_205800").unwrap().mistakes = Some(radar_core::recent::Mistakes { torpedoes: 12, focused: 2, ap: 1 });
    let history = logged(&got);
    let d = Lists { history: Some(&history), recent: Some(&got), me: Some("gasome"), ..Lists::default() };
    for cq in [480.0, 481.0, 641.0, 814.0] {
        let v = View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (cq + SIDE + 26.0, PAGE_H), scale: 1.0, ..Default::default() };
        shoot(&dir, &format!("clan-hist-{cq:.0}"), &Model::default(), &d, v, Some(PAGE_H));
        let tips = page(&Model::default(), &d, &View { prefs: Prefs { lang: lang(), ..v.prefs }, ..v }, &Approx).tips;
        for (i, (r, _)) in tips.iter().filter(|t| t.1 == "mistakes").enumerate().skip(2) {
            shoot(&dir, &format!("clan-hist-{cq:.0}-tip{i}"), &Model::default(), &d, View { tip: Some((r.x + 2.0, r.y + 18.0)), ..v }, Some(PAGE_H));
        }
    }
    crate::lang::set(Lang::Zh);
}

fn waiting_ids(a: &recent::Answer) -> Vec<String> {
    a.battles
        .values()
        .rev()
        .filter(|b| recent::BattleMode::from_key(&b.mode) == Some(recent::BattleMode::Pvp) && !recent::openable(b))
        .take(3)
        .map(|b| b.id.clone())
        .collect()
}

#[test]
fn review_mt2_6_shots_waiting_filters_pvp_only() {
    let got = answer();
    let waiting = waiting_ids(&got.answer);
    assert_eq!(waiting.len(), 3);
    for id in &waiting {
        let b = &got.answer.battles[id];
        assert_eq!(recent::BattleMode::from_key(&b.mode), Some(recent::BattleMode::Pvp), "{id} is {}", b.mode);
    }
    let history = logged(&got);
    let importing = Got {
        answer: recent::Answer { import: Some(recent::Import { phase: "fill".into(), done: 3, total: 42, waiting }), ..got.answer.clone() },
        down: false,
    };
    let mut bottom = Scroll::default();
    bottom.fit(0.0, 1e6);
    bottom.jump(1e5);
    let d = Lists { history: Some(&history), recent: Some(&importing), me: Some("gasome"), ..Lists::default() };
    let p = page(&Model::default(), &d, &View { size: (840.0, 700.0), tab: Tab::History, list: bottom, ..Default::default() }, &Approx);
    let badges = p.scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { text, .. } if text == "待补")).count();
    assert_eq!(badges, 3, "expected 3 待补 badges on pvp history page");
}

/// How each figure of the left column came out, under the pointer. RADAR_SHOTS_LANG picks the language.
#[test]
#[ignore = "writes PNGs; run by hand to look at the tips"]
fn render_the_tips_of_the_left_column() {
    let dir = shots_dir();
    let l = std::env::var("RADAR_SHOTS_LANG").unwrap_or("zh".into());
    let mut cases = super::tests::tip_cases();
    cases.push(("breakdown", "breakdown", super::tests::taken_apart()));
    for (name, key, mut m) in cases {
        let (b, bands) = (m.battle.as_mut().unwrap(), fixture());
        for (p, q) in b.allies.players.iter_mut().chain(&mut b.enemies.players).zip(bands.everyone()) {
            p.p13 = q.p13;
            p.p20 = q.p20;
        }
        for w in [720.0, 1000.0] {
            let v = View { tab: Tab::Focus, size: (w, PAGE_H), scale: 1.0, ..Default::default() };
            let at = super::tests::over(&page(&m, &Lists::default(), &View { prefs: Prefs { lang: lang(), ..v.prefs }, ..v }, &Approx), key);
            assert!(at.is_some(), "no tip in {name} at {w}");
            shoot(&dir, &format!("tip-{l}-{w}-{name}"), &m, &Lists::default(), View { tip: at, ..v }, Some(PAGE_H));
        }
    }
}

#[test]
#[ignore = "writes PNGs; run by hand after a change of the letter, the release log or the links that open them"]
fn render_the_letter() {
    let dir = shots_dir();
    let past = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(945.0))), ..Default::default() };
    let base = View { size: (1060.0, PAGE_H), scale: 1.0, tab: Tab::Numbers, ..Default::default() };
    shoot(&dir, "foot", &past, &Lists::default(), base, Some(PAGE_H));
    shoot(&dir, "foot-low", &past, &Lists::default(), base, Some(440.0));
    // while the clock runs
    for (name, _, m) in super::tests::tip_cases().iter().filter(|c| ["carry-division", "chance-ended"].contains(&c.0)) {
        for h in [1174.0, PAGE_H, 480.0] {
            shoot(&dir, &format!("foot-{name}-{h}"), m, &Lists::default(), View { size: (962.0, h), ..base }, Some(h));
        }
    }
    shoot(&dir, "log", &past, &Lists::default(), View { foot: Some(Foot::Log), fold: 1, ..base }, Some(PAGE_H));
    shoot(&dir, "foot-hover", &past, &Lists::default(), View { hover: Some(Hit::Foot(Foot::Log)), ..base }, Some(PAGE_H));
    shoot(&dir, "foot-waiting", &Model::default(), &Lists::default(), base, Some(PAGE_H));
    // with the newest release's pictures, taken from the assets as from their zip
    let own: &'static [crate::changelog::Entry] = Box::leak(crate::changelog::parse(crate::changelog::OWN).into_boxed_slice());
    crate::news::fetch_over(&[&own[0]], &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/news"), &[]);
    shoot(&dir, "log-whole", &past,&Lists::default(), View { foot: Some(Foot::Log), fold: 1, ..base }, Some(4600.0));
    shoot(&dir, "log-folded", &past, &Lists::default(), View { foot: Some(Foot::Log), ..base }, Some(PAGE_H));
    shoot(&dir, "log-smallest", &past, &Lists::default(), View { foot: Some(Foot::Log), fold: 1, size: crate::app::MIN, ..base }, Some(crate::app::MIN.1));
    for (name, offset) in [("top", 0.0), ("middle", 900.0), ("lower", 1750.0), ("end", 1e5)] {
        let mut log = Scroll::default();
        log.fit(0.0, 1e6);
        log.jump(offset);
        shoot(&dir, &format!("letter-{name}"), &past, &Lists::default(), View { foot: Some(Foot::Letter), log, ..base }, Some(PAGE_H));
    }
    shoot(&dir, "letter-whole", &past, &Lists::default(), View { foot: Some(Foot::Letter), ..base }, Some(3400.0));
    shoot(&dir, "letter-smallest", &past, &Lists::default(), View { foot: Some(Foot::Letter), size: crate::app::MIN, ..base }, Some(crate::app::MIN.1));
}

/// 胜率解读 at the moments radar-joint's `moments_for_the_window` wrote to `RADAR_WHY`: the three lines, each page of the
/// details, one ship tracked, and a narrow window. The players have no names there.
#[test]
#[ignore = "writes PNGs; needs RADAR_WHY"]
fn render_the_story() {
    let Ok(from) = std::env::var("RADAR_WHY") else { return };
    let (dir, d) = (shots_dir(), Lists::default());
    for file in std::fs::read_dir(from).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let mut m = Model { battle: Some(super::tests::seated(&v["battle"])), ..Default::default() };
        for f in v["frames"].as_array().unwrap() {
            // what the study did not keep of a frame is empty
            let mut f = f.clone();
            for k in ["zone_weights", "alerts"] {
                f["live"][k] = serde_json::json!([]);
            }
            for w in f["live"]["ship_weights"].as_array_mut().unwrap() {
                w["dp"] = serde_json::json!(0.0);
            }
            m.add(serde_json::from_value(f).unwrap());
        }
        m.joint = Some(serde_json::from_value(v["joint"].clone()).unwrap());
        let story = m.joint.as_ref().unwrap().story.clone().unwrap();
        let pin = story.rows.iter().map(|r| r.key).find(|k| trackable(*k));
        let mut fx = Fx::default();
        for (slot, (key, ..)) in fx.why.iter_mut().zip(why_news(&story).filter(|n| n.1 == story.t)) {
            *slot = (key, 0.5);
        }
        let base = View { scale: 1.0, tab: Tab::Focus, size: (1060.0, 720.0), fx, ..Default::default() };
        shoot(&dir, &format!("why-{name}"), &m, &d, base, None);
        shoot(&dir, &format!("why-{name}-480"), &m, &d, View { size: (480.0, 720.0), pin, ..base }, None);
        for (tab, word) in [(WhyTab::Last, "last"), (WhyTab::Stands, "stands"), (WhyTab::Past, "past"), (WhyTab::Recent, "recent"), (WhyTab::Origin, "origin")] {
            shoot(&dir, &format!("why-{name}-{word}"), &m, &d, View { why: Some(tab), pin: pin.filter(|_| tab == WhyTab::Recent), ..base }, None);
        }
    }
}

#[test]
#[ignore = "writes a player detail PNG"]
fn render_combat_scores() {
    let dir = shots_dir();
    let m = super::tests::with_combat();
    let v = View { size: (1060.0, 720.0), tab: Tab::Roster, open: Some((false, 0)), ..Default::default() };
    shoot(&dir, "combat", &m, &Lists::default(), v, Some(720.0));
    let m = super::tests::with_lineup();
    shoot(&dir, "opening-six", &m, &Lists::default(), v, Some(720.0));
}

/// The replay button of a finished battle and the strip of a playback without its replay, light and dark.
#[test]
#[ignore = "writes PNGs of the replay button to RADAR_SHOTS"]
fn render_battle_replay_entry() {
    let dir = shots_dir();
    let mut m = Model { battle: Some(fixture()), review: Some(tests::podium()), ..Default::default() };
    play(&mut m);
    m.ended = true;
    let none = Lists::default();
    let busy = Lists { replay_at: Some(48), ..none };
    let failed = Lists { battle_replay_err: "没打开：找不到这局的录像和记录", ..none };
    let mut replay = tests::replayed();
    replay.no_replay = true;
    replay.at = 200.0;
    for (dark, look) in [(false, "light"), (true, "dark")] {
        let at = |size: (f32, f32)| View { size, scale: 1.0, tab: Tab::Focus, prefs: Prefs { dark, ..Prefs::default() }, ..Default::default() };
        for (name, size) in [("normal", (1060.0, 720.0)), ("narrow", (560.0, 720.0)), ("short", (840.0, 440.0))] {
            for (state, d) in [("", &none), ("-busy", &busy), ("-failed", &failed)] {
                shoot(&dir, &format!("replay-entry-{name}{state}-{look}"), &m, d, at(size), Some(size.1));
            }
        }
        let played = Lists { playback: Some(&replay), ..none };
        for w in [1060.0, 480.0] {
            let v = View { replay_from: ReplayFrom::After, ..at((w, 890.0)) };
            shoot(&dir, &format!("replay-strip-no-replay-{w}-{look}"), &replay.model(), &played, v, Some(890.0));
        }
    }
}

#[test]
#[ignore = "writes PNGs of Display font settings, picker modal, and custom-font roster"]
fn render_font_settings() {
    use crate::fonts::FontSlot;

    let dir = shots_dir();
    let list = crate::fonts::system_fonts(Lang::Zh);
    let d = Lists { font_list: &list, ..Lists::default() };
    let render = |name: &str, m: &Model, v: View| {
        let p = page(m, &d, &v, &Approx);
        let png = kit::offscreen::png(&p.scene, v.size.0, 2.0, false).unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
    };

    let custom = Prefs {
        ui_font: crate::fonts::FontFamily(crate::fonts::intern("Microsoft YaHei")),
        ui_font_weight: 480,
        ui_font_size: 100,
        num_font: crate::fonts::FontFamily(crate::fonts::intern("Consolas")),
        font_weight: 760,
        font_size: 108,
        ..Default::default()
    };

    // 1. Light Display settings (all 6 controls + live preview)
    render(
        "v2-fonts-display-light",
        &Model::default(),
        View { tab: Tab::Settings, topic: Some(Topic::Display), size: (1060.0, PAGE_H), scale: 1.0, prefs: custom, ..Default::default() },
    );

    // 2. Dark Display settings + UI font picker modal (showing localized CJK fonts at top + live preview)
    render(
        "v2-fonts-picker-dark",
        &Model::default(),
        View {
            tab: Tab::Settings,
            topic: Some(Topic::Display),
            size: (1060.0, PAGE_H),
            scale: 1.0,
            font_pick: Some(FontSlot::Ui),
            prefs: Prefs { dark: true, dark_style: DarkStyle::Graphite, ..custom },
            ..Default::default()
        },
    );

    // 3. Light UI font picker modal
    render(
        "v2-fonts-picker-light",
        &Model::default(),
        View {
            tab: Tab::Settings,
            topic: Some(Topic::Display),
            size: (1060.0, PAGE_H),
            scale: 1.0,
            font_pick: Some(FontSlot::Ui),
            prefs: custom,
            ..Default::default()
        },
    );

    // 4. Roster with custom UI font vs numeric font in dark theme
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    render(
        "v2-fonts-roster-dark",
        &m,
        View {
            tab: Tab::Roster,
            size: (1060.0, PAGE_H),
            scale: 1.0,
            prefs: Prefs { dark: true, dark_style: DarkStyle::Graphite, ..custom },
            ..Default::default()
        },
    );
}
