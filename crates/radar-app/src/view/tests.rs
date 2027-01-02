use super::*;

/// Chinese characters as wide as they are high, all others half that.
pub(crate) struct Flat;
impl TextMeasure for Flat {
    fn width(&self, text: &str, _: Face, size: f32, _: u16) -> f32 {
        text.chars().map(|c| if c >= '\u{2e80}' { size } else { size / 2.0 }).sum()
    }
}

fn texts(p: &Page) -> Vec<&str> {
    p.scene.items.iter().filter_map(|i| if let Kind::Text { text, .. } | Kind::Styled { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect()
}

/// The same, the small ≈ of a figure (`Pen::figure`) with its digits.
pub(super) fn written(p: &Page) -> Vec<String> {
    let mut about = false;
    texts(p).into_iter().filter_map(|t| {
        if t == "≈" {
            about = true;
            return None;
        }
        Some(if std::mem::take(&mut about) { format!("≈{t}") } else { t.into() })
    }).collect()
}

/// 个人实力 as the server's core would send it: a band and its mark, the score inside the band.
pub(super) fn p13(band: usize) -> Option<radar_core::p13::Card> {
    use radar_core::p13::{Card, Tag};
    let tag = match band {
        0 | 1 => Some(Tag::LowHistory),
        6 => Some(Tag::Boss),
        _ => None,
    };
    Some(Card { value: [0.2, 0.33, 0.43, 0.52, 0.6, 0.67, 0.8][band], band, tag })
}

/// With every section of an opened player unfolded.
fn view() -> View {
    View { size: (1060.0, 440.0), scale: 1.0, sections: u8::MAX, ..Default::default() }
}
fn page(m: &Model, v: &View) -> Page {
    super::page(m, &Lists::default(), v, &Flat)
}
/// 设置 page by page: 快捷设置, then each category of 全部设置.
fn settings_pages(d: &Lists, v: &View) -> Vec<Page> {
    [None].into_iter().chain(Topic::ALL.map(Some)).map(|topic| super::page(&Model::default(), d, &View { tab: Tab::Settings, topic, ..*v }, &Flat)).collect()
}
#[test]
fn a_map_goes_by_the_name_the_settings_pick() {
    // a settings file from before the choice: the ASIA client's Chinese, as it was
    let old: Prefs = serde_json::from_str(r#"{"zh":true,"karma":false,"yuyuko":true}"#).unwrap();
    assert_eq!((old.maps, old.karma, old.model, old.personal), (Maps::Asia, false, Mode::Full, true));
    let m = Model { battle: Some(Battle { map: "34_OC_islands".into(), ..fixture() }), ..Default::default() };
    for (which, name) in [(Maps::Asia, "岛屿"), (Maps::China, "深渊之锁"), (Maps::English, "Islands")] {
        let v = View { prefs: Prefs { maps: which, ..Default::default() }, ..view() };
        assert!(texts(&page(&m, &v)).contains(&name), "{which:?}");
        // 设置 offers all three
        let at = |topic, lang| page(&m, &View { tab: Tab::Settings, topic: Some(topic), size: (840.0, 1500.0), prefs: Prefs { lang, ..v.prefs }, ..v });
        assert_eq!(at(Topic::Display, Lang::Zh).hits.iter().filter(|h| matches!(h.1, Hit::Maps(_))).count(), 3);
        // a row names the QQ group for feedback in Chinese, the website in English and Japanese
        let p = at(Topic::Update, Lang::Zh);
        assert!(p.hits.iter().filter(|h| h.1 == Hit::Site).count() == 1 && texts(&p).contains(&"反馈二群 1104118837") && texts(&p).contains(&"potatoradar.pages.dev ›"));
        let en = at(Topic::Update, Lang::En);
        assert!(texts(&en).contains(&"Website") && !texts(&en).iter().any(|t| t.contains("1104118837")));
        let p = at(Topic::Replays, Lang::Zh);
        assert!([Hit::Export, Hit::ImportData].iter().all(|h| p.hits.iter().filter(|x| x.1 == *h).count() == 1) && ["导出数据", "导入数据"].iter().all(|t| texts(&p).contains(t)));
        let p = at(Topic::Model, Lang::Zh);
        assert!(["完整版胜率模型", "个人修正", "共享个人修正"].iter().all(|t| texts(&p).contains(t)));
        assert!([Toggle::Full, Toggle::Personal, Toggle::PersonalOperator].iter().all(|t| p.hits.iter().any(|h| h.1 == Hit::Toggle(*t))));
    }
    assert_eq!(map_name("99_Not_Yet", Maps::China), "Not Yet");
}

#[test]
fn settings_list_the_installs_and_every_row_can_be_clicked() {
    let rows = [GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() }, GameRow { path: r"D:\SteamLibrary".into(), note: "Steam".into() }];
    let v = View { tab: Tab::Settings, topic: Some(Topic::Game), size: (840.0, 900.0), ..view() };
    let picks = |n: usize| {
        let d = Lists { games: &rows[..n], game: (n > 0).then_some(0), ..Lists::default() };
        let p = super::page(&Model::default(), &d, &v, &Flat);
        (p.hits.iter().filter(|h| matches!(h.1, Hit::Game(_))).count(), texts(&p).iter().any(|t| t.starts_with("没找到游戏")))
    };
    assert_eq!([picks(2), picks(1), picks(0)], [(2, false), (1, false), (0, true)]);
}

/// 全部设置 lists the categories in their order, down the left in a wide window and in strips on top of a narrow one, and
/// each has its rows with what is seldom wanted last.
#[test]
fn settings_categories_follow_the_grouped_order() {
    let rows = [GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() }, GameRow { path: r"D:\SteamLibrary".into(), note: "Steam".into() }];
    let d = Lists { games: &rows, game: Some(0), mod_in: true, ..Lists::default() };
    let v = View { size: (1060.0, 1100.0), ..view() };
    let toggle = Hit::Toggle;
    let wanted: [(&str, &[Hit]); 8] = [
        ("显示", &[Hit::Lang(Lang::Zh), Hit::UiScale(100), Hit::FontWeight, Hit::FontSize, toggle(Toggle::Dark), Hit::Figs, toggle(Toggle::Zh), Hit::Maps(Maps::Asia), toggle(Toggle::Karma), toggle(Toggle::Yuyuko), toggle(Toggle::Streamer), Hit::DropMod]),
        ("备份与录像", &[Hit::Import, Hit::ImportDays(30), Hit::Export, Hit::ImportData]),
        ("游戏目录", &[Hit::Game(0), Hit::Game(1), Hit::GameDir]),
        ("上传与统计", &[toggle(Toggle::Relay), toggle(Toggle::Upload(0)), toggle(Toggle::Stats)]),
        ("胜率模型", &[toggle(Toggle::Full), toggle(Toggle::Personal), toggle(Toggle::PersonalOperator)]),
        ("更新与反馈", &[toggle(Toggle::Update), Hit::Check, Hit::Site, Hit::ExportLog]),
        ("快捷键", &[Hit::HotkeyRecord(0), Hit::HotkeyRecord(1)]),
        ("实验", &[toggle(Toggle::HardwareAcceleration), Hit::Replay]),
    ];
    for (p, (title, hits)) in settings_pages(&d, &v).iter().skip(1).zip(wanted) {
        let top = |want: Hit| p.hits.iter().find(|h| h.1 == want).map(|h| h.0).unwrap_or_else(|| panic!("{title}: {want:?}"));
        assert!(hits.windows(2).all(|w| top(w[0]).y < top(w[1]).y), "{title}");
        // once in the rail and once over the card
        assert_eq!(texts(p).iter().filter(|t| **t == title).count(), 2, "{title}");
        let rail = Topic::ALL.map(|t| p.hits.iter().rfind(|h| h.1 == Hit::Topic(Some(t))).unwrap().0); // 全部设置 on top is one too
        assert!(rail.windows(2).all(|w| w[0].x == w[1].x && w[0].bottom() <= w[1].y), "{title}: {rail:?}");
        assert!(rail[0].right() <= top(hits[0]).x, "{title}: the rail is left of the rows");
    }
    for p in settings_pages(&d, &View { size: (480.0, PAGE_H), ..v }).iter().skip(1) {
        let strip = Topic::ALL.map(|t| p.hits.iter().rfind(|h| h.1 == Hit::Topic(Some(t))).unwrap().0);
        assert!(strip.windows(2).all(|w| w[0].right() <= w[1].x && w[0].y == w[1].y || w[0].bottom() <= w[1].y), "{strip:?}");
        assert!(strip.iter().all(|r| r.right() <= 480.0 - 26.0) && strip[0].y < strip[7].y, "{strip:?}");
    }
}

/// Everything 设置 had on its one long page before 2026-12-31 is still there, two clicks from the tab at most: on 快捷设置
/// itself or in the category a click on it opens.
#[test]
fn every_setting_is_two_clicks_away() {
    let games = [GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() }];
    let d = Lists { games: &games, game: Some(0), mod_in: true, ..Lists::default() };
    let bind = Some(HotkeyBind { modifiers: 3, vk: 0x52 });
    let v = View { size: (1060.0, PAGE_H), hotkeys: [bind; 2], update: Update::Failed(crate::update::DOWN), prefs: Prefs { streamer: true, ..Default::default() }, ..view() };
    let both = [
        Hit::Lang(Lang::Zh), Hit::Lang(Lang::Tw), Hit::Lang(Lang::En), Hit::Lang(Lang::Ja),
        Hit::Maps(Maps::Asia), Hit::Maps(Maps::China), Hit::Maps(Maps::English),
        Hit::UiScale(80), Hit::UiScale(90), Hit::UiScale(100), Hit::UiScale(110), Hit::UiScale(150), Hit::UiScale(200),
        Hit::Toggle(Toggle::Zh), Hit::Toggle(Toggle::Dark), Hit::Toggle(Toggle::Karma), Hit::Toggle(Toggle::Yuyuko), Hit::Toggle(Toggle::Streamer),
        Hit::Import, Hit::ImportDays(7), Hit::ImportDays(30), Hit::ImportDays(90), Hit::Export, Hit::ImportData,
        Hit::Game(0), Hit::GameDir,
        Hit::Toggle(Toggle::Relay), Hit::Toggle(Toggle::Stats),
        Hit::Toggle(Toggle::Full), Hit::Toggle(Toggle::Personal), Hit::Toggle(Toggle::PersonalOperator),
        Hit::ExportLog, Hit::Site,
        Hit::HotkeyRecord(0), Hit::HotkeyClear(0), Hit::HotkeyRecord(1), Hit::HotkeyClear(1),
        Hit::Toggle(Toggle::HardwareAcceleration), Hit::Replay,
    ];
    let ours = [
        Hit::DropMod, Hit::Toggle(Toggle::Update), Hit::Check, Hit::Manual,
        Hit::Toggle(Toggle::Upload(0)), Hit::Toggle(Toggle::Upload(1)), Hit::Toggle(Toggle::Upload(2)), Hit::Toggle(Toggle::Upload(3)),
    ];
    let stores = [Hit::OpenModFolder, Hit::Privacy];
    for (d, v, has, not) in [(d, v, &ours[..], &stores[..]), (Lists { mod_in: false, ..d }, View { store: true, update: Update::Idle, ..v }, &stores, &ours)] {
        let pages = settings_pages(&d, &View { size: (1060.0, 1200.0), ..v });
        let quick: Vec<Hit> = pages[0].hits.iter().map(|h| h.1).collect();
        assert!(Topic::ALL.iter().all(|t| quick.contains(&Hit::Topic(Some(*t)))), "{quick:?}");
        let all: Vec<Hit> = pages.iter().flat_map(|p| p.hits.iter().map(|h| h.1)).collect();
        for want in both.iter().chain(has) {
            assert!(all.contains(want), "store={}: {want:?} is gone", v.store);
        }
        assert!(!not.iter().any(|h| all.contains(h)), "store={}", v.store);
        // from a category, the way back and the other categories
        assert!(pages[1..].iter().all(|p| p.hits.iter().any(|h| h.1 == Hit::Topic(None)) && Topic::ALL.iter().all(|t| p.hits.iter().any(|h| h.1 == Hit::Topic(Some(*t))))));
    }
}

/// 快捷设置 is all on show in a window 720 high, whatever it has to say, and says nothing twice.
#[test]
fn quick_settings_fit_unscrolled() {
    let games = [GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() }];
    let got = answer();
    let fresh = Got { answer: recent::Answer { unread_before: Some("20261217_200000".into()), import_last: None, import: None, ..got.answer.clone() }, down: false };
    let r: crate::update::Release = serde_json::from_value(serde_json::json!({"version": "9.9.9", "exe": "radar-app.exe", "size": 8_000_000, "sha256": "", "notes": [], "sig": ""})).unwrap();
    let still = Lists { games: &games, game: Some(0), ..Lists::default() };
    let linked = Lists { friends: Some(radar_core::streamer::Link::Friends(97)), mod_in: true, ..still };
    let bind = Some(HotkeyBind { modifiers: 7, vk: 0x52 });
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        for w in [840.0, 1060.0] {
            let v = View { tab: Tab::Settings, size: (w, PAGE_H), hotkeys: [bind; 2], prefs: Prefs { lang, streamer: true, ..Default::default() }, ..view() };
            let clash = View { hotkey_conflict: [true, false], ..v };
            // what the view is, and the rows that ask for something
            let cases: [(Lists, View, &[Hit]); 8] = [
                (linked, v, &[]),
                (still, View { store: true, ..v }, &[]),
                (Lists::default(), v, &[Hit::GameDir]),
                (Lists { recent: Some(&fresh), ..linked }, v, &[Hit::Import]),
                (Lists { drop_failed: true, ..linked }, v, &[Hit::DropMod]),
                (linked, clash, &[Hit::HotkeyRecord(0)]),
                (Lists { release: Some(&r), ..Lists::default() }, View { update: Update::Found, ..clash }, &[Hit::GameDir, Hit::HotkeyRecord(0), Hit::Check]),
                (Lists { recent: Some(&fresh), release: Some(&r), ..linked }, View { update: Update::Failed(crate::update::DOWN), ..clash }, &[Hit::HotkeyRecord(0), Hit::Import, Hit::Check]),
            ];
            for (i, (d, v, asks)) in cases.iter().enumerate() {
                for measure in [&Flat as &dyn TextMeasure, &super::shots::Approx] {
                    let p = super::page(&Model::default(), d, v, measure);
                    assert!(p.pane.is_none(), "case {i} scrolls in {lang:?} at {w}: {:?}", p.pane);
                    let at = |want: Hit| p.hits.iter().filter(|h| h.1 == want && h.0.y >= NAV).map(|h| h.0.y).collect::<Vec<_>>();
                    let scale = at(Hit::UiScale(100))[0];
                    for ask in *asks {
                        let found = at(*ask);
                        assert!(found.len() == 1 && found[0] < scale, "case {i} in {lang:?} at {w}: {ask:?} at {found:?}, the first plain row at {scale}");
                    }
                    let first = p.hits.iter().filter(|h| h.0.y >= NAV && !matches!(h.1, Hit::Topic(_))).map(|h| h.0.y).fold(f32::MAX, f32::min);
                    assert!(!asks.is_empty() || first == scale, "case {i} in {lang:?} at {w}: an empty first card");
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// A row that means something only under a switch is there while the switch is on; one that asks for something stays.
#[test]
fn settings_under_a_switch_come_and_go_with_it() {
    let has = |topic: Topic, d: &Lists, v: &View, hit: Hit| super::page(&Model::default(), d, &View { tab: Tab::Settings, topic: Some(topic), size: (1060.0, 1100.0), ..*v }, &Flat).hits.iter().any(|h| h.1 == hit);
    let v = view();
    let none = Lists::default();
    let with = |change: fn(&mut Prefs)| {
        let mut prefs = Prefs::default();
        change(&mut prefs);
        View { prefs, ..v }
    };
    for i in 0..4 {
        let mode = Hit::Toggle(Toggle::Upload(i));
        assert!(has(Topic::Share, &none, &v, mode) && !has(Topic::Share, &none, &with(|p| p.relay = false), mode));
    }
    let shared = Hit::Toggle(Toggle::PersonalOperator);
    assert!(has(Topic::Model, &none, &v, shared) && !has(Topic::Model, &none, &with(|p| p.personal = false), shared));
    // the friends mod: its row as long as there is a mod to take out, and a failed try is said on 快捷设置 too
    let (off, on) = (with(|p| p.streamer = false), with(|p| p.streamer = true));
    let failed = Lists { drop_failed: true, ..none };
    assert!(!has(Topic::Display, &none, &off, Hit::DropMod) && has(Topic::Display, &Lists { mod_in: true, ..none }, &off, Hit::DropMod));
    for topic in [None, Some(Topic::Display)] {
        let h = if topic.is_some() { 1200.0 } else { PAGE_H };
        let p = super::page(&Model::default(), &failed, &View { tab: Tab::Settings, topic, size: (1060.0, h), ..off }, &Flat);
        assert!(p.hits.iter().any(|h| h.1 == Hit::DropMod) && texts(&p).contains(&"删除失败，游戏开着请先关游戏"), "{topic:?}");
        // a Store build has the folder to copy it from, once 主播模式 is on
        let store = |v: View| super::page(&Model::default(), &none, &View { tab: Tab::Settings, topic, store: true, size: (1060.0, h), ..v }, &Flat).hits.iter().any(|h| h.1 == Hit::OpenModFolder);
        assert!(store(on) && !store(off), "{topic:?}");
    }
}

#[test]
fn settings_hit_rects_do_not_overlap_at_min_width() {
    let games = [
        GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() },
        GameRow { path: r"D:\SteamLibrary".into(), note: "Steam".into() },
    ];
    let d = Lists { games: &games, game: Some(0), mod_in: true, friends: Some(radar_core::streamer::Link::Waiting), ..Lists::default() };
    let overlaps = |a: Rect, b: Rect| a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
    let allowed = |a: Hit, b: Hit| {
        matches!(
            (a, b),
            (Hit::DropMod | Hit::OpenModFolder, Hit::Toggle(Toggle::Streamer)) | (Hit::Toggle(Toggle::Streamer), Hit::DropMod | Hit::OpenModFolder)
        )
    };
    for store in [false, true] {
        for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
            for (topic, pane) in [None].into_iter().chain(Topic::ALL.map(Some)).flat_map(|t| [(t, Scroll::default()), (t, down(1e5))]) {
                let mut d = d;
                if store {
                    d.mod_in = false;
                    d.drop_failed = false;
                }
                let v = View {
                    store,
                    tab: Tab::Settings,
                    topic,
                    size: (crate::app::MIN.0, PAGE_H),
                    pane,
                    prefs: Prefs { lang, streamer: true, ..Default::default() },
                    ..view()
                };
                let p = super::page(&Model::default(), &d, &v, &Flat);
                let hits: Vec<_> = p.hits.iter().copied().filter(|(r, _)| r.y >= NAV).collect();
                for (i, &(ra, ha)) in hits.iter().enumerate() {
                    for &(rb, hb) in &hits[i + 1..] {
                        assert!(
                            !overlaps(ra, rb) || allowed(ha, hb),
                            "overlapping 设置 hits in {lang:?} store={store} {topic:?} at {} (scroll {}): {ha:?} ({ra:?}) vs {hb:?} ({rb:?})",
                            crate::app::MIN.0,
                            pane.offset(),
                        );
                    }
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn the_backup_rows_say_how_the_last_one_went() {
    let v = View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (840.0, 1000.0), ..view() };
    let d = Lists { backup: ["导出了 115 局 · 38.2 MB", ""], ..Lists::default() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let t = texts(&p);
    assert!(t.contains(&"导出了 115 局 · 38.2 MB") && t.iter().filter(|t| **t == "›").count() == 2, "{t:?}"); // the two of the import
}

/// The saved /recent of the 68 battles in radar-core's fixture, as of 2026-12-12 04:30.
pub(crate) fn answer() -> Got {
    Got { answer: recent::parse(include_str!("../../tests/fixtures/recent.json")).unwrap(), down: false }
}
/// A log for every battle of the answer that the app logged, all of them the same battle.
pub(crate) fn logged(a: &Got) -> Vec<Past> {
    let mut v: Vec<Past> = a
        .answer
        .battles
        .values()
        .filter(|b| recent::openable_in(b, false))
        .map(|b| {
            let mut battle = fixture();
            if !b.mode.is_empty() {
                battle.mode = b.mode.clone();
            }
            Past { replay_id: None, recovery: None, id: b.id.clone(), battle, result: Some(if b.win == 1 { Outcome::Win } else { Outcome::Loss }), duration: b.duration, account: None }.settled()
        })
        .collect();
    v.reverse();
    v
}
pub(crate) fn lists<'a>(got: &'a Got, history: &'a [Past]) -> Lists<'a> {
    Lists { history: Some(history), recent: Some(got), me: Some("Player_02"), ..Lists::default() }
}
/// `at` down in something of which there is more than that.
fn down(at: f32) -> Scroll {
    let mut s = Scroll::default();
    s.fit(0.0, 1e6);
    s.jump(at);
    s
}
const BATTLE: &str = include_str!("../../../../ui/fixtures/battle-with-win.json");
pub(crate) fn fixture() -> Battle {
    serde_json::from_str(BATTLE).unwrap()
}
#[derive(serde::Deserialize)]
struct Scenes {
    live: serde_json::Map<String, serde_json::Value>,
    scenes: Vec<Scene>,
}
#[derive(serde::Deserialize)]
struct Scene {
    name: String,
    mode: String,
    steps: Vec<SceneStep>,
}
#[derive(serde::Deserialize)]
struct SceneStep {
    live: serde_json::Map<String, serde_json::Value>,
    joint: Option<crate::battle::JointDisplay>,
}
/// Scene `name` after each of its steps.
pub(crate) fn scene(name: &str) -> Vec<Model> {
    let all: Scenes = serde_json::from_str(include_str!("../../../../ui/fixtures/joint-scenes.json")).unwrap();
    let s = all.scenes.into_iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no scene {name}"));
    let upto = |last: usize| {
        let mut m = Model { battle: Some(Battle { mode: s.mode.clone(), ..fixture() }), ..Default::default() };
        for (i, step) in s.steps[..=last].iter().enumerate() {
            let mut live = all.live.clone();
            live.extend(step.live.clone());
            m.add(serde_json::from_value(serde_json::json!({ "clock": i, "live": live })).unwrap());
            if let Some(j) = &step.joint {
                assert!(m.take_joint(j.clone()), "{name} {i}");
            }
        }
        m
    };
    (0..s.steps.len()).map(upto).collect()
}
const SCENES: [&str; 10] = ["countdown", "random", "two-minutes", "first-alert", "ranked", "operation-after", "random-after", "no-data", "old-backend", "stopped"];

#[test]
fn the_joint_scenes_fit_the_window_in_every_language() {
    let near = |a: &Rect, b: &Rect| (a.y - b.y).abs() < 4.0 && a.x < b.right() - 0.5 && b.x < a.right() - 0.5;
    for name in SCENES {
        for (i, m) in scene(name).iter().enumerate() {
            for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
                let base = View { prefs: Prefs { lang, ..Default::default() }, ..view() };
                // the left column, and the strip on top of a narrow window
                for (size, right, foot) in [((1060.0, 720.0), SIDE, 150.0), ((720.0, 440.0), SIDE, 150.0), ((480.0, 720.0), 480.0, NAV + 40.0)] {
                    let p = page(m, &View { size, tab: Tab::Focus, ..base });
                    let top = if size.0 < 500.0 { NAV } else { 0.0 };
                    // a ranked battle's notice stands where the row would
                    let foot = if name == "ranked" && size.0 > 500.0 { 116.0 } else { foot };
                    let b: Vec<_> = boxes(&p).into_iter().filter(|(_, r)| r.x < right && r.y >= top && r.y < foot).collect();
                    for (k, (t, r)) in b.iter().enumerate() {
                        assert!(r.right() <= right + 0.5, "{name} {i} {lang:?} {size:?}: {t} {r:?}");
                        for (u, s) in &b[k + 1..] {
                            assert!(!near(r, s), "{name} {i} {lang:?} {size:?}: {t} {r:?} runs into {u} {s:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn volatility_stands_still_while_it_counts_and_greys_out_of_date() {
    let of = |probability: f64, size: (f32, f32)| {
        let mut m = scene("random").remove(0);
        m.joint.as_mut().unwrap().volatility.as_mut().unwrap().probability = probability;
        let p = page(&m, &View { size, tab: Tab::Focus, ..view() });
        let word = p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, x, y, .. } if text == "局势易变 · 高" => Some((*x, *y)), _ => None });
        (word.expect("said"), p.tips.iter().find(|t| t.1 == "volatile").unwrap().0)
    };
    for size in [(1060.0, 720.0), (480.0, 720.0)] {
        assert!(of(0.09, size) == of(0.62, size) && of(0.62, size) == of(1.0, size), "{size:?}");
    }
    let [early, first, late, again]: [Model; 4] = scene("two-minutes").try_into().ok().unwrap();
    let faint = |m: &Model| {
        page(m, &View { size: (1060.0, 720.0), tab: Tab::Focus, ..view() }).scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, color, .. } if text.starts_with("局势易变") => Some(color.a < 0.5), _ => None })
    };
    assert_eq!([&early, &first, &late, &again].map(faint), [None, Some(false), Some(true), Some(false)]);
}

#[test]
fn a_ranked_battle_gains_the_win_chance_alone() {
    for (m, want) in scene("ranked").iter().zip(["58%", "62%"]) {
        // the library's own number, as it says it, on either side of 5:00
        assert_eq!(m.display_p(), m.joint.as_ref().unwrap().display_p);
        assert_eq!(m.display_curve().last().map(|c| c.1), m.display_p());
        let (focus, roster) = (page(m, &View { tab: Tab::Focus, size: (1060.0, 720.0), ..view() }), page(m, &View { tab: Tab::Roster, size: (1060.0, 720.0), ..view() }));
        assert!(texts(&focus).contains(&want), "{:?}", texts(&focus));
        assert!(!texts(&focus).iter().chain(&texts(&roster)).any(|t| t.contains("易变") || t.contains("沉没风险")));
        // damage as it was seen, never an estimate
        assert!(m.battle.as_ref().unwrap().everyone().filter_map(|p| Some(m.dealt(p, super::roster::did(m, p)?))).all(|d| !matches!(d, Dealt::Live(_) | Dealt::After(_))));
    }
}

#[test]
fn the_countdown_and_the_forecast_are_two_numbers() {
    let steps = scene("countdown");
    let t = |m: &Model, w: f32| texts(&page(m, &View { size: (w, 720.0), tab: Tab::Focus, ..view() })).into_iter().map(str::to_string).collect::<Vec<_>>();
    let (before, running) = (t(&steps[0], 1060.0), t(&steps[1], 1060.0));
    assert!(["开局预判胜率", "44%", "倒计时预览", "57%"].iter().all(|w| before.iter().any(|t| t == w)), "{before:?}");
    assert!(!running.iter().any(|t| t.contains("倒计时")), "{running:?}");
    assert!(t(&steps[0], 480.0).iter().any(|t| t == "倒计时预览 57%"));
    // the headline has become the new model's own opening chance: not the same number twice
    let mut told = scene("countdown").remove(0);
    told.joint.as_mut().unwrap().parts = Some(crate::battle::OpeningParts { p: 0.57, joint: true, ..Default::default() });
    let told = t(&told, 1060.0);
    assert!(told.iter().any(|t| t == "57%") && !told.iter().any(|t| t.contains("倒计时") || t == "44%"), "{told:?}");
}

#[test]
fn damage_after_a_battle_is_estimated_until_it_is_settled() {
    let said = |m: &Model| written(&page(m, &View { tab: Tab::Roster, size: (1060.0, 720.0), ..view() }));
    let operation = said(&scene("operation-after")[1]);
    assert!(["≈7.1w", "≈3.8w", "8.8w", "—"].iter().all(|w| operation.iter().any(|t| t == w)) && !operation.iter().any(|t| t == "≈9.8w" || t == "≈9.0w"), "{operation:?}");
    let [running, over, settled]: [Model; 3] = scene("random-after").try_into().ok().unwrap();
    assert!(said(&running).iter().any(|t| t == "≈3.2w"));
    let t = said(&over);
    assert!(["≈6.4w", "≈9.8w", "8.8w"].iter().all(|w| t.iter().any(|t| t == w)) && !t.iter().any(|t| t == "≈3.2w"), "{t:?}");
    // the curve ends where it did
    assert_eq!(over.display_curve(), running.display_curve());
    let t = said(&settled);
    assert!(!t.iter().any(|t| t.contains('≈')) && t.iter().any(|t| t == "0.0w"), "{t:?}");
}

/// The sample battle with the 24 ships of `v`, a roster of accounts and ships only.
pub(crate) fn seated(v: &serde_json::Value) -> Battle {
    let mut b = fixture();
    for (team, side) in [(&mut b.allies, "allies"), (&mut b.enemies, "enemies")] {
        let like = team.players[1].clone();
        team.players = v[side]["players"].as_array().unwrap().iter().enumerate().map(|(i, p)| {
            let mut one = like.clone();
            (one.account_id, one.is_self, one.name) = (p["account_id"].as_str().map(Into::into), p["is_self"] == true, format!("{side}{}", i + 1));
            (one.ship.id, one.ship.kind, one.ship.name) = (p["ship"]["id"].as_str().unwrap().into(), p["ship"]["kind"].as_str().unwrap().into(), p["ship"]["id"].as_str().unwrap().into());
            one
        }).collect();
    }
    b.mode = "pvp".into();
    b
}

/// Every frame of the sample battle, in order.
pub(crate) fn play(m: &mut Model) {
    for line in include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines() {
        m.add(serde_json::from_str(line).unwrap());
    }
}

pub(crate) fn with_server_adjustments() -> Model {
    let mut b = fixture();
    b.mode = "pvp".into();
    let mut weights = Vec::new();
    for (i,p) in b.enemies.players.iter_mut().take(3).enumerate() {
        p.account_id = Some((100+i).to_string());
        p.status = "hidden".into();
        p.is_self = false;
        p.level_bias = Some([-0.20,0.20,0.0][i]);
        weights.push(ShipWeight { account: 100+i as i64, ally:false, hp:0.5, seen:true, dp:[0.04,0.045,0.06][i] });
    }
    let a = &mut b.allies.players[0];
    a.is_self = false;
    a.status = "hidden".into();
    a.account_id = Some("103".into());
    a.level_bias = Some(0.20);
    weights.push(ShipWeight {account:103, ally:true, hp:0.5, seen:true, dp:-0.04});
    Model { battle: Some(b), frame: Some(Live {
        sec: Some(180.), p: Some(0.5), level_base: Some(0.5), ship_weights: weights, ..Default::default()
    }), ..Default::default() }
}

#[test]
fn level_estimates_rank_real_sinking_effects_and_display_the_personal_part_separately() {
    if radar_core::p20::is_stub() { return; }
    let mut m = with_server_adjustments();
    let f = m.weighed().unwrap();
    let threats = m.priority(f,false);
    assert_eq!(threats.iter().map(|w| w.account).collect::<Vec<_>>(),[100,102]);
    assert!((threats[0].dp-0.089).abs()<0.001);
    assert!((m.priority(f,true)[0].dp+threats[0].dp).abs()<1e-9);
    assert!(m.sinking_change(f,&f.ship_weights[1])<0.);
    assert_eq!(f.ship_weights[0].dp,0.04);
    assert!(texts(&page(&m,&view())).contains(&pp(threats[0].dp,1).as_str()));
    let open = View { tab: Tab::Roster, open: Some((true,0)), ..view() };
    let p = page(&m,&open);
    assert!(texts(&p).contains(&"水平补正") && texts(&p).contains(&"沉没影响"));
    // contribution shows without the ≈ prefix
    assert!(!texts(&p).contains(&"≈") && texts(&p).contains(&"+5.0") && texts(&p).contains(&"-5.0"));
    m.joint = Some(crate::battle::JointDisplay {
        active: true, display_p: Some(0.8), curve: vec![(180, 0, 0.7, 0.8)], ..Default::default()
    });
    let changed = m.priority(m.weighed().unwrap(), false)[0].dp;
    let odds = 4. * 0.54 / 0.46 * 0.20_f64.exp();
    assert!((changed - (odds / (1. + odds) - 0.8)).abs() < 1e-9);
    assert!(texts(&page(&m, &open)).contains(&pp(changed, 1).as_str()));
    m.joint = None;
    m.did.push(PlayerNow { account: 100, sunk: Some(170.), ..Default::default() });
    assert_eq!(m.priority(m.weighed().unwrap(), false)[0].account, 102);
    assert!(!texts(&page(&m, &open)).contains(&"水平补正"));
    m.did.clear();
    m.frame.as_mut().unwrap().ship_weights.remove(0);
    assert!(!texts(&page(&m,&open)).contains(&"水平补正"));
    m.frame.as_mut().unwrap().level_base = None;
    assert_eq!(m.priority(m.weighed().unwrap(),false)[0].account,102);
}

#[test]
fn pve_allies_only_in_wide_and_compact_rosters() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    for mode in ["pve", "pve_premade", "PVE_TUTORIAL", "cooperative", "pvp", "ranked", "clan", "event"] {
        m.battle.as_mut().unwrap().mode = mode.into();
        let b = m.battle.as_ref().unwrap();
        let allies_only = matches!(mode, "pve" | "pve_premade" | "PVE_TUTORIAL" | "cooperative");
        // Leave room for both teams in the stacked PvP control.
        for size in [view().size, (480.0, 1200.0)] {
            let p = page(&m, &View { tab: Tab::Roster, size, ..view() });
            let rows = |enemy| p.hits.iter().filter(|h| matches!(h.1, Hit::Player(e, _) if e == enemy)).count();
            assert_eq!(rows(false), b.allies.players.len());
            assert_eq!(rows(true), if allies_only { 0 } else { b.enemies.players.len() }, "{mode} {size:?}");
            assert_eq!(texts(&p).contains(&"敌方"), !allies_only);
            if allies_only {
                assert!(p.hits.iter().any(|(r, h)| matches!(h, Hit::Player(false, _)) && r.w > size.0 * 0.6));
            }
        }
    }
}

#[test]
fn pve_allies_only_replaces_battle_comparisons_without_changing_preferences() {
    for mode in ["pve", "cooperative"] {
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        m.battle.as_mut().unwrap().mode = mode.into();
        for live in [false, true] {
            if live {
                play(&mut m);
            }
            for size in [view().size, (480.0, 760.0)] {
                for tab in [Tab::Focus, Tab::Numbers, Tab::Roster] {
                    let p = page(&m, &View { tab, size, ..view() });
                    assert!(p.hits.iter().any(|h| h.1 == Hit::Player(false, 0)));
                    assert!(!p.hits.iter().any(|h| matches!(h.1, Hit::Tab(Tab::Focus | Tab::Numbers))));
                    assert!(!texts(&p).iter().any(|s| s.contains("分房") || s.contains("预判") || s.contains("实时胜率") || s.contains("胜率贡献")));
                    assert!(!p.tips.iter().any(|(_, key)| matches!(*key, "forecast" | "chance" | "without" | "curve")));
                }
            }
            let v = View { size: MINI, ..view() };
            let p = mini(&m, &v, &Flat);
            assert!(p.hits.iter().any(|h| h.1 == Hit::Lock));
            assert!(!texts(&p).iter().any(|s| s.contains('%') || s.contains("敌方") || s.contains("分房") || s.contains("胜率")));
            assert_eq!(side_color(&m), 0x3d4650);
        }
        m.battle.as_mut().unwrap().mode = "pvp".into();
        assert!(texts(&page(&m, &view())).contains(&"重点"));
        assert!(texts(&mini(&m, &View { size: MINI, ..view() }, &Flat)).iter().any(|s| s.contains('%')));
    }
}

#[test]
fn an_answer_becomes_the_page() {
    let mut m = Model::default();
    assert!(texts(&page(&m, &view())).contains(&"等待对局"));

    // a battle of which one enemy is still being looked up
    let mut b = fixture();
    let players = b.everyone().count();
    (b.pending, b.win.margin) = (vec!["stats".into()], None);
    b.enemies.players[0].pending = vec!["stats".into()];
    m.battle = Some(b);
    let roster = View { tab: Tab::Roster, ..view() };
    let p = page(&m, &roster);
    assert!(p.spinning && texts(&p).contains(&"查水表中"));
    assert_eq!(p.hits.iter().filter(|h| matches!(h.1, Hit::Player(..))).count(), players);

    // complete, before the first frame: whom to fear, and the colour of a slight lead
    let b = m.battle.as_mut().unwrap();
    (b.pending, b.win.margin) = (Vec::new(), Some(0.64));
    b.enemies.players[0].pending.clear();
    let p = page(&m, &view());
    assert!(!p.spinning && ["小优", "硬茬", "突破口", "开局预判胜率"].iter().all(|t| texts(&p).contains(t)));
    assert!(p.scene.find(("side-ground", 0)).any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == US)));

    // the whole battle: the curve, what to sink first, and everyone without a weight struck out
    play(&mut m);
    let p = page(&m, &view());
    assert!(["大势已去", "敌方胜率支柱", "我方胜率支柱"].iter().all(|t| texts(&p).contains(t)), "{:?}", texts(&p));
    let curve = p.scene.find(("curve", 0)).find_map(|i| if let Kind::Line { points, dash: None, .. } = &i.kind { Some(points.len()) } else { None });
    assert_eq!(curve, Some(thin(&m.curve).len()));
    let p = page(&m, &roster);
    let struck = p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Styled { style, .. } if style.strike)).count();
    assert_eq!(struck + m.frame.as_ref().unwrap().ship_weights.len(), players);

    // an opened player makes the pane taller; in a short window the pane scrolls and its first rows are out of reach
    let open = View { open: Some((true, 0)), ..roster };
    let tall = page(&m, &open);
    assert_eq!(tall.wanted, PAGE_H);
    assert!(tall.pane.unwrap().content > p.pane.map_or(0.0, |b| b.content));
    let low = page(&m, &View { pane: down(1e5), size: (1060.0, 300.0), ..open });
    // the tab bar stays: only what is under it scrolls
    assert_eq!(low.pane.unwrap().content, tall.pane.unwrap().content);
    assert!(low.hits.iter().all(|(r, h)| r.y >= 0.0 && r.bottom() <= 300.0 && *h != Hit::Player(true, 0)));
    assert!(page(&m, &View { size: (1060.0, low.pane.unwrap().content + NAV), ..open }).pane.is_none());

    // who is to blame: by the damage while the battle runs, by the experience once it is settled
    let account = m.battle.as_ref().unwrap().enemies.players[0].account_id.clone().unwrap().parse().unwrap();
    let kept = std::mem::take(&mut m.did);
    let mut d = PlayerNow { account, damage: 9000.0, exact: false, sunk: Some(200.0), blame: Some((500.0, 60000.0)), ..Default::default() };
    m.did = vec![d.clone()];
    let p = page(&m, &open);
    assert!(["战犯", "≈0.9万", "同水平伤害", "6.0万"].iter().all(|t| written(&p).iter().any(|w| w == t)) && !texts(&p).contains(&"本局经验"), "{:?}", texts(&p));
    (d.exact, d.xp, d.usual_xp) = (true, Some(331.0), Some(619.6));
    m.did = vec![d];
    let p = page(&m, &open);
    assert!(["战犯", "0.9万", "本局经验", "331", "同期沉没经验", "620"].iter().all(|t| texts(&p).contains(t)) && !texts(&p).contains(&"同水平伤害"), "{:?}", texts(&p));
    m.did = kept;

    // what is switched off is not shown, and the names change
    let off = View { prefs: Prefs { zh: false, karma: false, yuyuko: false, ..Default::default() }, ..open };
    let (with, without, name) = (page(&m, &open), page(&m, &off), &m.battle.as_ref().unwrap().enemies.players[0].ship.name);
    assert!(texts(&with).contains(&"人品") && texts(&with).iter().any(|t| t.starts_with("近7天")));
    assert!(!texts(&without).iter().any(|t| *t == "人品" || t.starts_with("近7天")));
    assert!(texts(&without).contains(&name.as_str()) && !texts(&with).contains(&name.as_str()));

    // the mini window: the same battle, with the padlock in the corner and no other button (user, 2026-12-23, of 大窗 there:
    // "这个不要"; 2026-12-31: "小窗没有关闭按钮", "要从大窗关")
    let p = mini(&m, &View { size: MINI, ..view() }, &Flat);
    let does = |p: &Page| p.hits.iter().map(|h| h.1).collect::<Vec<_>>();
    assert_eq!(does(&p), [Hit::Lock]);
    // pinned, the mouse goes through all of it but the padlock, which has not moved: a double click does nothing else
    let pinned = mini(&m, &View { size: MINI, locked: true, ..view() }, &Flat);
    assert!(pinned.hits == p.hits);
    assert!(texts(&p).contains(&"大势已去") && texts(&p).iter().filter(|t| t.starts_with('+')).count() == 2);
    // the tab bar closes it
    assert!(texts(&page(&m, &View { mini_open: true, ..view() })).contains(&"隐藏小窗"));
}

/// Unlocked in the first minute of a battle, the mini window's padlock is red and hops (user, 2026-12-31: "战斗开始后,要是小窗没锁,
/// 那个锁就变成红色并且跳动", "持续一分钟"). Where it is clicked stays put.
#[test]
fn an_open_padlock_asks_to_be_shut_for_the_first_minute() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    assert!(!lock_asks(&m, false), "no frame yet");
    play(&mut m);
    m.ended = false;
    for (sec, asks) in [(None, false), (Some(0.0), true), (Some(59.0), true), (Some(60.0), false), (Some(600.0), false)] {
        m.frame.as_mut().unwrap().sec = sec;
        assert_eq!((lock_asks(&m, false), lock_asks(&m, true)), (asks, false), "{sec:?}");
    }
    m.frame.as_mut().unwrap().sec = Some(10.0);
    m.ended = true;
    assert!(!lock_asks(&m, false), "over");
    (m.ended, m.past) = (false, Some((None, None)));
    assert!(!lock_asks(&m, false), "from the history");
    m.past = None;

    // the shackle's top, and whether it is red
    let look = |t: f32, locked: bool| {
        let p = mini(&m, &View { size: MINI, locked, fx: Fx { lock: t, ..Fx::default() }, ..view() }, &Flat);
        let lock = p.scene.items.iter().find_map(|i| match i.kind {
            Kind::Icon { icon: Icon::Locked | Icon::Unlocked, rect, color, .. } => Some((rect.y, color != WHITE)),
            _ => None,
        });
        (lock.unwrap(), p.hits)
    };
    let ((rest, plain), hits) = look(f32::INFINITY, false);
    assert!(!plain);
    for (t, up) in [(0.0, 0.0), (0.17, 4.0), (0.46, 2.0), (0.6, 0.0), (1.4, 0.0), (1.67, 4.0), (58.67, 4.0)] {
        let ((y, red), there) = look(t, false);
        assert!(red && (rest - y - up).abs() < 0.05, "{t}: {}", rest - y);
        assert!(there == hits, "{t}: it is clicked where it always is");
        // shut, it is white and still at once
        assert_eq!(look(t, true).0, (rest, false), "{t}");
    }
    // every frame while it hops, then none till the next
    assert_eq!([0.0, 0.5, 0.6, 1.0, 1.4999].map(lock_wait), [16, 16, 900, 500, 16]);
}

#[test]
fn the_goal_follows_the_chance_and_turns_gold_when_it_is_done() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    // 20 of the 60 points rest on the user: a third; even odds take 152,000, three to one 260,000; 20,000 dealt and
    // 32,000 worth of spotting and potential damage
    let mut show = |p: f64, dealt: f64, ended: bool| {
        let frame = m.frame.as_mut().unwrap();
        (frame.sec, frame.p) = (Some(600.0), Some(p));
        frame.own = Some(Own { with: 0.6, without: 0.4, target: 100_000.0, dealt, division: false, even: Some(152_000.0), sure: Some(260_000.0), credit: 32_000.0 });
        m.ended = ended;
        let (page, small) = (page(&m, &view()), mini(&m, &View { size: MINI, ..view() }, &Flat));
        let gold = page.scene.items.iter().filter(|i| matches!(i.kind, Kind::Fill { color, .. } | Kind::Text { color, .. } if color == GOLD)).count();
        let (t, s) = (texts(&page).into_iter().map(String::from).collect::<Vec<_>>(), texts(&small).into_iter().map(String::from).collect::<Vec<_>>());
        (gold, t, s)
    };
    let has = |t: &[String], words: &[&str]| words.iter().all(|w| t.iter().any(|x| x == w));
    // behind: even odds, 52,000 of 152,000 done
    let (gold, t, s) = show(0.25, 20_000.0, false);
    assert!(gold == 0 && has(&t, &["我的胜率贡献", "+20.0", "五五开至少打", "15.2万", "个人还要打 10.0万"]) && has(&s, &["五五开至少 个人 15.2万 (34%)"]), "{t:?} {s:?}");
    // from 30% on: three to one
    let (_, t, s) = show(0.5, 20_000.0, false);
    assert!(has(&t, &["稳赢至少打", "26.0万", "个人还要打 20.8万"]) && !t.iter().any(|x| x.contains("胜率75%")) && has(&s, &["稳赢至少 个人 26.0万 (20%)"]), "{t:?} {s:?}");
    // made up: the figure and the bar gold, said so, and the line under it; no "0.0万" in the mini panel
    let (gold, t, s) = show(0.5, 240_000.0, false);
    assert!(gold == 2 && has(&t, &["稳赢已达标", "105%", "目标26.0万"]) && !has(&t, &["稳赢至少打"]), "{t:?}");
    assert!(has(&s, &["稳赢伤害已够", "105%"]), "{s:?}");
    // the even-odds line made up, the same way, and said to be the opening's: at 25% nothing is level again
    let (gold, t, s) = show(0.25, 140_000.0, false);
    assert!(gold == 2 && has(&t, &["开局的五五开线", "已达标", "113%", "目标15.2万"]) && has(&s, &["开局五五开线已够", "113%"]), "{t:?} {s:?}");
    // from 75% on it is done
    let (gold, t, s) = show(0.8, 20_000.0, false);
    assert!(gold == 2 && has(&t, &["稳赢(75%)", "已稳"]) && has(&s, &["已稳"]), "{t:?} {s:?}");
    // a division's line is the division's, in its name and in the mini panel
    let frame = m.frame.as_mut().unwrap();
    frame.p = Some(0.5);
    frame.own.as_mut().unwrap().division = true;
    assert!(texts(&page(&m, &view())).contains(&"车队胜率贡献"));
    assert!(texts(&mini(&m, &View { size: MINI, ..view() }, &Flat)).contains(&"稳赢至少 车队 26.0万 (20%)"));
    // a log from before 2026-12-17 has no three-to-one line: even odds at any chance
    m.frame.as_mut().unwrap().own.as_mut().unwrap().sure = None;
    assert!(texts(&page(&m, &view())).contains(&"五五开至少打"));
    // and one from before 2026-12-16 no even-odds line: what the difference takes, as it was
    m.frame.as_mut().unwrap().own.as_mut().unwrap().even = None;
    let old = page(&m, &view());
    assert!(texts(&old).contains(&"要打 10.0万 · 已打够 20%") && !texts(&old).contains(&"五五开至少打"), "{:?}", texts(&old));
}

/// The sample battle at 10:00 and `p`, with every reason against us, the teammates' damage well seen, and the even-odds
/// line of 152,000 with 32,000 done.
fn behind(p: f64) -> Model {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let ids = |t: &Team| t.players.iter().map(|p| p.account_id.as_ref().unwrap().parse().unwrap()).collect::<Vec<i64>>();
    let b = m.battle.as_ref().unwrap();
    let (allies, enemies) = (ids(&b.allies), ids(&b.enemies));
    let mine = b.allies.players.iter().position(|p| p.is_self).unwrap();
    // three of ours sunk at 5:00, one of theirs
    let sunk: Vec<i64> = allies.iter().enumerate().filter(|(n, _)| *n != mine).map(|(_, a)| *a).take(3).chain([enemies[0]]).collect();
    let everyone = || allies.iter().map(|a| (*a, true)).chain(enemies.iter().map(|a| (*a, false)));
    m.did = everyone().map(|(account, _)| PlayerNow { account, damage: 28_000.0, due: Some(40_000.0), sunk: sunk.contains(&account).then_some(300.0), ..Default::default() }).collect();
    m.named = vec![Some(0.9), Some(0.9)];
    let frame = m.frame.as_mut().unwrap();
    frame.ship_weights = everyone().filter(|(a, _)| !sunk.contains(a)).map(|(account, ally)| ShipWeight { account, ally, hp: 1.0, seen: true, dp: 0.0 }).collect();
    frame.zone_weights = ["enemy", "enemy", "ally"].into_iter().enumerate().map(|(zone, owner)| ZoneWeight { zone, owner: owner.into(), if_ours: None, if_theirs: None }).collect();
    (frame.sec, frame.p, frame.my_team, frame.score) = (Some(600.0), Some(p), Some(0), vec![Some(410.0), Some(640.0)]);
    frame.own = Some(Own { with: 0.3, without: 0.2, target: 1e5, dealt: 0.0, division: false, even: Some(152_000.0), sure: Some(260_000.0), credit: 32_000.0 });
    m
}

/// What the user dealt, as the goal counts it.
fn i_dealt(m: &mut Model, damage: f64) {
    let me = m.battle.as_ref().unwrap().allies.players.iter().find(|p| p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let did = m.did.iter_mut().find(|p| p.account == me).unwrap();
    (did.damage, did.exact) = (damage, true);
}

/// Hits on ships out of sight leave no record: `Own::dealt` stood at 0 while the user had dealt 23,826 (2026-12-24).
#[test]
fn the_goal_counts_exact_damage_and_the_divisions_as_the_roster_shows_it() {
    let mut m = behind(0.2);
    let says = |m: &Model| {
        let small = texts(&mini(m, &View { size: MINI, ..view() }, &Flat)).into_iter().find(|t| t.contains('%') && t.contains("至少")).unwrap().to_string();
        let page = texts(&page(m, &view())).into_iter().find(|t| t.contains("还要打")).unwrap().to_string();
        (small, page)
    };
    let of = |small: &str, page: &str| (small.to_string(), page.to_string());
    // alone: 20,000 of his own and 32,000 worth of spotting and potential damage, to 152,000
    i_dealt(&mut m, 20_000.0);
    assert_eq!(says(&m), of("五五开至少 个人 15.2万 (34%)", "个人还要打 10.0万"));
    // a division: the mate's 28,000 seen, then the estimate once there is one
    let b = m.battle.as_ref().unwrap();
    let id = |p: &crate::view::Player| p.account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let (me, mate) = (id(b.allies.players.iter().find(|p| p.is_self).unwrap()), id(b.allies.players.iter().find(|p| !p.is_self).unwrap()));
    use radar_core::live::divisions as div;
    let frame = m.frame.as_mut().unwrap();
    frame.divisions = vec![div::Division { ally: true, accounts: vec![mate, me], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
    frame.own.as_mut().unwrap().division = true;
    assert_eq!(says(&m), of("五五开至少 车队 15.2万 (53%)", "车队还要打 7.2万"));
    m.joint = Some(crate::battle::JointDisplay { active: true, damage_est: vec![(mate, 48_000), (me, 90_000)], ..Default::default() });
    assert_eq!(says(&m), of("五五开至少 车队 15.2万 (66%)", "车队还要打 5.2万"));
    // who the mates are is not known: what was seen of them all, as before
    m.frame.as_mut().unwrap().divisions.clear();
    assert_eq!(says(&m), of("五五开至少 车队 15.2万 (21%)", "车队还要打 12.0万"));
}

/// A good room (72% without them) lost at 7%: the user and a mate in ships of 120,000 a battle, 387,000 done between
/// them, and an even-odds line of 13,000 (user, 2026-12-25; it read 开局的五五开线 已达标 2974%, 目标1.3万).
fn good_room_lost() -> Model {
    let mut m = behind(0.07);
    let b = m.battle.as_mut().unwrap();
    let me = b.allies.players.iter().position(|p| p.is_self).unwrap();
    let mate = usize::from(me == 0);
    for n in [me, mate] {
        b.allies.players[n].ship_stats = Some(serde_json::from_str(r#"{"battles": 40, "avg_damage": 60000.0, "damage_ratio": 0.5}"#).unwrap());
    }
    let [me, mate] = [me, mate].map(|n| b.allies.players[n].account_id.as_ref().unwrap().parse::<i64>().unwrap());
    for (id, damage) in [(me, 250_000.0), (mate, 100_000.0)] {
        m.did.iter_mut().find(|p| p.account == id).unwrap().damage = damage;
    }
    let frame = m.frame.as_mut().unwrap();
    use radar_core::live::divisions as div;
    frame.divisions = vec![div::Division { ally: true, accounts: vec![me, mate], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
    frame.own = Some(Own { with: 0.8, without: 0.72, target: 60_000.0, dealt: 350_000.0, division: true, even: Some(13_000.0), sure: Some(131_000.0), credit: 37_000.0 });
    m
}

#[test]
fn a_good_room_lost_is_told_by_what_the_ships_usually_deal() {
    let has = |t: &[String], w: &str| t.iter().any(|x| x.contains(w));
    let m = good_room_lost();
    let [wide, compact, small] = chances(&m);
    for w in ["等效伤害", "已达标", "161%", "目标24.0万", "劣势来自"] {
        assert!(has(&wide, w), "{w}: {wide:?}");
    }
    assert!(has(&compact, "等效伤害已达标 161%"), "{compact:?}");
    assert!(has(&small, "等效伤害已够") && has(&small, "161%"), "{small:?}");
    for t in [&wide, &compact, &small] {
        assert!(!has(t, "五五开") && !has(t, "2977%"), "{t:?}");
    }
    // nothing needed for even odds (the line cut to 0): the bar was gone
    let mut m = good_room_lost();
    m.frame.as_mut().unwrap().own.as_mut().unwrap().even = Some(0.0);
    m.did.iter_mut().for_each(|p| p.damage = 40_000.0);
    let [wide, compact, small] = chances(&m);
    assert!(has(&wide, "等效伤害") && has(&wide, "24.0万") && has(&wide, "车队还要打 12.3万"), "{wide:?}");
    assert!(has(&compact, "等效伤害 24.0万 (49%)") && has(&small, "等效伤害 车队 24.0万 (49%)"), "{compact:?} {small:?}");
    // from 30% on three to one, and no less than a fifth over the usual
    m.frame.as_mut().unwrap().p = Some(0.5);
    let wide = &chances(&m)[0];
    assert!(has(wide, "稳赢至少打") && has(wide, "28.8万"), "{wide:?}");
}

/// At 99.5% the column said 已达标 and the mini window did not.
#[test]
fn a_goal_is_made_at_100_percent_and_not_before_wherever_it_is_told() {
    for (done, made, says) in [(258_440.0, false, "99%"), (258_700.0, false, "99%"), (260_000.0, true, "100%"), (2_597_000.0, true, "999%"), (7_740_000.0, true, "999%+")] {
        let mut m = behind(0.5);
        i_dealt(&mut m, done - 32_000.0);
        let [wide, compact, small] = chances(&m);
        let has = |t: &[String], w: &str| t.iter().any(|x| x.contains(w));
        assert_eq!([has(&wide, "稳赢已达标"), has(&compact, "稳赢已达标"), has(&small, "稳赢伤害已够")], [made; 3], "{done}: {wide:?} {compact:?} {small:?}");
        assert_eq!([has(&compact, says), has(&small, says)], [true; 2], "{done}: {compact:?} {small:?}");
        assert_eq!(has(&wide, says), made, "{done}: {wide:?}");
    }
}

/// The same with the teammates at `mates` of their usual.
fn behind_with(p: f64, mates: f64) -> Model {
    let mut m = behind(p);
    // sunk this second: all that is due by now was due when they sank
    m.did.iter_mut().for_each(|p| (p.damage, p.sunk) = (40_000.0 * mates, p.sunk.map(|_| 600.0)));
    m
}
/// Nobody of `m` is sunk.
fn all_afloat(m: &mut Model) {
    m.did.iter_mut().for_each(|p| p.sunk = None);
    m.frame.as_mut().unwrap().ship_weights = m.did.iter().map(|p| ShipWeight { account: p.account, ally: true, hp: 1.0, seen: true, dp: 0.0 }).collect();
}
/// The page at `h`, and what its column says of the deficit, line by line.
fn why(m: &Model, lang: Lang, h: f32) -> (Page, Vec<String>) {
    let p = page(m, &View { size: (840.0, h), prefs: Prefs { lang, ..Default::default() }, ..view() });
    let lines = side_tip(&p, "deficit").or_else(|| side_tip(&p, "deficit_stand")).map_or(Vec::new(), |r| p.scene.items.iter().filter_map(|i| match &i.kind {
        Kind::Text { text, x, y, .. } if *x < SIDE && (r.y..r.bottom()).contains(y) => Some(text.clone()),
        _ => None,
    }).collect());
    (p, lines)
}
fn side_tip(p: &Page, key: &str) -> Option<Rect> {
    p.tips.iter().find(|(r, k)| *k == key && r.x < SIDE).map(|(r, _)| *r)
}

#[test]
fn below_30_percent_the_column_says_where_the_deficit_comes_from() {
    let told = |m: &Model| why(m, Lang::Zh, PAGE_H).1.join(" ");
    let mut m = behind_with(0.2, 0.7);
    let said = told(&m);
    assert_eq!(said, "劣势来自：沉船 3 比 1 · 落后 230 分 · 敌方占 2 点 · 队友输出约为平时的 70%");
    // the same once the line of the opening is reached: the battle is no more level for it
    i_dealt(&mut m, 150_000.0);
    let p = why(&m, Lang::Zh, PAGE_H).0;
    assert!(["开局的五五开线", "已达标", "120%", "大劣"].iter().all(|w| texts(&p).contains(w)), "{:?}", texts(&p));
    assert_eq!(told(&m), said);
    // the goal says the same number with and without the reasons, and so does the mini panel, which has none of them
    let small = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(texts(&small).contains(&"开局五五开线已够") && !texts(&small).iter().any(|t| t.contains("劣势来自") || t.contains("平时")), "{:?}", texts(&small));
    // from 30% on the goal is another; over, or from a log with no line but this one at a better chance: nothing
    assert_eq!(told(&behind(0.30)), "");
    let mut old = behind(0.45);
    old.frame.as_mut().unwrap().own.as_mut().unwrap().sure = None;
    assert!(texts(&why(&old, Lang::Zh, PAGE_H).0).contains(&"五五开至少打") && told(&old).is_empty());
    m.ended = true;
    assert_eq!(told(&m), "");
}

/// Both the opening split and the last swing disagree with the live deficit on purpose.
fn explained_deficit() -> Model {
    let mut m = behind(0.82);
    let full = explained();
    let b = m.battle.as_mut().unwrap();
    let roster = full.battle.unwrap();
    b.allies.players = roster.allies.players;
    b.enemies.players = roster.enemies.players;
    let mut j = full.joint.unwrap();
    (j.battle, j.viewer) = (b.id(), b.viewer().and_then(|id| id.parse().ok()));
    (j.p, j.display_p, j.curve) = (Some(0.7), Some(0.18), vec![(580, 0, 0.7, 0.20), (600, 0, 0.7, 0.18)]);
    let story = j.story.as_mut().unwrap();
    story.t = 600;
    let w = story.window.as_mut().unwrap();
    (w.from, w.t, w.p, w.rest) = (580, 600, [20.0,18.0], w.rest + 3.6);
    story.rows[0].part.as_mut().unwrap().0 = 600;
    // The independent current row belongs to the 580s Stand, not the 600s Window.
    story.rows[2].part.as_mut().unwrap().0 = 580;
    story.rows[0].fact.as_mut().unwrap().alert = 600;
    story.extra[0].fact.as_mut().unwrap().alert = 600;
    let s = story.stand.as_mut().unwrap();
    (s.t, s.p, s.amounts) = (580, 20.0, [-10.0, -20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    s.since.as_mut().unwrap()[0].v = -55.0;
    s.past[0].v = -60.0;
    m.joint = Some(j);
    m
}

#[test]
fn low_chance_does_not_reuse_reasons_from_before_a_lead_reversal() {
    let mut m = explained_deficit();
    let j = m.joint.as_mut().unwrap();
    let s = j.story.as_mut().unwrap().stand.as_mut().unwrap();
    s.p = 65.0;
    s.amounts[1] = 25.0;
    j.curve[0].3 = 0.65;
    let (p, _) = why(&m, Lang::Zh, PAGE_H);
    assert!(side_tip(&p, "deficit_stand").is_none());
    assert!(side_tip(&p, "deficit").is_some());
}

#[test]
fn the_low_chance_ranks_only_the_snapshot_and_keeps_the_events() {
    let m = explained_deficit();
    let before = m.joint.clone();
    let (_, lines) = why(&m, Lang::Zh, PAGE_H);
    let said = lines.join(" ");
    assert!(said.contains("9:40 · 比分 −20.0 · 舰况与交火 −10.0"), "{said}");
    assert!(!said.contains("−55") && !said.contains("−60") && !said.contains("落后"));
    let focus = page(&m, &why_view(None, None));
    assert!(texts(&focus).contains(&"−15.2") && texts(&focus).iter().any(|t| t.starts_with("同时")));
    let news: Vec<_> = why_news(m.joint.as_ref().unwrap().story.as_ref().unwrap()).collect();
    assert_eq!(news, [(3, 600, true), (14, 600, false)]);
    assert_eq!(m.joint, before);
}



#[test]
fn deficit_rejects_stale_or_unmatched_breakdowns_and_honours_the_switch() {
    let mut m = explained_deficit();
    let off = page(&m, &View { size: (840.0, PAGE_H), prefs: Prefs { why: false, ..Default::default() }, ..view() });
    assert!(side_tip(&off, "deficit").is_some() && side_tip(&off, "deficit_stand").is_none());
    m.frame.as_mut().unwrap().sec = Some(620.0);
    assert!(why(&m, Lang::Zh, PAGE_H).1.join(" ").starts_with("9:40 · 比分"));
    let invalid: [fn(&mut Model); 12] = [
        |m| m.frame.as_mut().unwrap().sec = Some(621.0),
        |m| m.frame.as_mut().unwrap().sec = Some(579.0),
        |m| m.stalled = true,
        |m| m.battle.as_mut().unwrap().mode = "ranked".into(),
        |m| m.joint.as_mut().unwrap().battle = Some("another".into()),
        |m| m.joint.as_mut().unwrap().viewer = Some(-1),
        |m| m.joint.as_mut().unwrap().seats.clear(),
        |m| m.joint.as_mut().unwrap().story = None,
        |m| m.joint.as_mut().unwrap().story.as_mut().unwrap().stand = None,
        |m| m.joint.as_mut().unwrap().curve[0].0 = 579,
        |m| m.joint.as_mut().unwrap().curve[0].3 = 0.25,
        |m| m.joint.as_mut().unwrap().story.as_mut().unwrap().stand.as_mut().unwrap().hidden = 2.0,
    ];
    for (i, change) in invalid.into_iter().enumerate() {
        let mut m = explained_deficit();
        change(&mut m);
        let lines = why(&m, Lang::Zh, PAGE_H).1;
        assert!(lines.join(" ").contains("落后 230 分"), "{i}: {lines:?}");
    }
    // The joint figure can be live before 2:00, and can cross 30% before the goal changes.
    let mut m = explained_deficit();
    m.frame.as_mut().unwrap().sec = Some(90.0);
    let j = m.joint.as_mut().unwrap();
    let s = j.story.as_mut().unwrap();
    (s.t, s.stand.as_mut().unwrap().t) = (90, 80);
    (j.display_p, j.curve) = (Some(0.29), vec![(80, 0, 0.5, 0.20), (85, 0, 0.5, 0.31), (90, 0, 0.5, 0.29)]);
    assert!(why(&m, Lang::Zh, PAGE_H).1.join(" ").starts_with("1:20 · 比分"));
    let j = m.joint.as_mut().unwrap();
    (j.display_p, j.curve[2].3) = (Some(0.30), 0.30);
    assert!(why(&m, Lang::Zh, PAGE_H).1.is_empty());
}

#[test]
fn a_timed_deficit_keeps_the_first_amount_visible_in_every_language() {
    let mut m = explained_deficit();
    let s = m.joint.as_mut().unwrap().story.as_mut().unwrap().stand.as_mut().unwrap();
    s.amounts = [0.0; 10];
    (s.hidden, s.amounts[7]) = (-18.25, -11.75);
    for (lang, _) in Lang::ALL {
        for h in [440.0, PAGE_H] {
            let (p, lines) = why(&m, lang, h);
            let said = lines.join(" ");
            assert!(side_tip(&p, "deficit_stand").is_some() && said.starts_with("9:40") && said.contains("−18.3"), "{lang:?} {h}: {said}");
            assert!(!said.contains('…') && !said.ends_with('·'), "{lang:?} {h}: {said}");
            assert!(h != PAGE_H || said.contains("−11.8"), "{lang:?} {h}: {said}");
        }
    }
    crate::lang::set(Lang::Zh);
}

/// From 100% on (as shown: 95% rounds to it) the teammates are no part of the row of reasons: nothing leads on to them.
#[test]
fn teammates_at_their_usual_or_more_are_no_part_of_the_reasons() {
    for (lang, _) in Lang::ALL {
        for (mates, part) in [(0.7, true), (0.94, true), (0.95, false), (1.2, false)] {
            // the longest there is to say as well, and the score as the first reason: the room is enough for the last line
            for (theirs, ships) in [(640.0, true), (999.0, true), (999.0, false)] {
                let mut m = behind_with(0.2, mates);
                let frame = m.frame.as_mut().unwrap();
                frame.score = vec![Some(if theirs == 999.0 { 0.0 } else { 410.0 }), Some(theirs)];
                if !ships {
                    all_afloat(&mut m);
                }
                let lines = why(&m, lang, PAGE_H).1;
                let [reasons @ .., last] = &lines[..] else { panic!("{lang:?} {mates}: nothing told") };
                assert!(last.contains('%') && !last.contains('·') && !reasons.iter().any(|l| l.contains('%')), "{lang:?} {mates}: {lines:?}");
                assert_eq!(reasons.last().unwrap().ends_with(" ·"), part, "{lang:?} {mates}: {lines:?}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// The heights a window can have at 840 wide, from the lowest it takes (`app::MIN`) up.
fn heights() -> impl Iterator<Item = f32> {
    (400..=760).step_by(10).map(|h| h as f32)
}

/// A higher window never says less; where not all of it fits the teammates go before the reasons. What is said takes
/// nothing from the curve's lowest height, brings no scroll bar, lies over nothing and stays within the column.
#[test]
fn a_higher_window_never_says_less_of_the_deficit() {
    for (lang, _) in Lang::ALL {
        for (ranked, mates) in [(false, 0.7), (false, 1.2), (true, 1.2)] {
            let mut m = behind_with(0.2, mates);
            if ranked {
                m.battle.as_mut().unwrap().mode = "ranked".into();
            }
            let mut before = 0;
            for h in heights() {
                let case = format!("{lang:?} {h} ranked {ranked} mates {mates}");
                let (p, lines) = why(&m, lang, h);
                let told = lines.iter().flat_map(|l| l.split('·')).filter(|part| !part.trim().is_empty()).count();
                assert!(told >= before, "{case}: {told} told, {before} in a lower window");
                assert!([0, 3, 4].contains(&told) && lines.iter().any(|l| l.contains('%')) == (told == 4), "{case}: {lines:?}");
                assert!(told == 4 || h < if ranked { 510.0 } else { 480.0 }, "{case}: {lines:?}");
                before = told;
                let Some(why) = side_tip(&p, "deficit") else { continue };
                assert!(p.side.is_none() && side_tip(&p, "curve").unwrap().h >= 44.0, "{case}");
                for r in ["curve", "carry", "goal", "clock"].iter().filter_map(|key| side_tip(&p, key)) {
                    assert!(r.bottom() <= why.y + 0.5 || why.bottom() <= r.y + 0.5, "{case}: {r:?} over {why:?}");
                }
                for i in &p.scene.items {
                    if let Kind::Text { text, x, y, size, align: Align::Left, .. } = &i.kind
                        && (why.y..why.bottom()).contains(y)
                        && *x < SIDE
                    {
                        assert!(*size >= 11.0 && !text.contains('…') && x + Flat.width(text, Style::face(Font::Ui), *size, 400) <= SIDE - 18.0, "{case}: {text} {size}");
                    }
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// Whatever is said of the deficit, and whether anything is, the curve and the goal stay where they are.
#[test]
fn what_is_said_of_the_deficit_moves_nothing() {
    type Change = fn(&mut Model);
    let level: Change = |m| {
        m.frame.as_mut().unwrap().score = vec![Some(410.0), Some(410.0)];
        m.frame.as_mut().unwrap().zone_weights.clear();
        all_afloat(m);
    };
    let changes: [(&str, usize, Change); 6] = [
        ("nothing to say", 0, |m| m.named.clear()),
        ("the teammates only", 1, |_| {}),
        ("one reason", 2, |m| m.frame.as_mut().unwrap().score[1] = Some(640.0)),
        ("all but the teammates", 3, |m| {
            *m = behind(0.2);
            m.named.clear();
        }),
        ("the teammates at 120%", 4, |m| *m = behind_with(0.2, 1.2)),
        // a log with no line but this one, from 30% on
        ("30%", 0, |m| m.frame.as_mut().unwrap().p = Some(0.3)),
    ];
    for (lang, _) in Lang::ALL {
        for h in heights() {
            let stand = |m: &Model| {
                let mut m = Model { frame: m.frame.clone(), battle: m.battle.clone(), did: m.did.clone(), named: m.named.clone(), curve: m.curve.clone(), ..Default::default() };
                m.frame.as_mut().unwrap().own.as_mut().unwrap().sure = None;
                let (p, lines) = why(&m, lang, h);
                let told = lines.iter().flat_map(|l| l.split('·')).filter(|part| !part.trim().is_empty()).count();
                ((["curve", "carry", "goal"].map(|key| side_tip(&p, key)), p.side.is_some()), told)
            };
            let (full, _) = stand(&behind_with(0.2, 0.7));
            for (what, parts, change) in changes {
                let mut m = behind_with(0.2, 0.7);
                level(&mut m);
                change(&mut m);
                let (now, told) = stand(&m);
                assert_eq!(now, full, "{lang:?} {h}: {what}");
                assert!(told == parts || h < 480.0, "{lang:?} {h}: {what}: {told} told");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// The name of the even-odds goal and, once reached, what stands under it keep clear of the figure beside them and the bar below.
#[test]
fn the_even_odds_goal_fits_beside_its_figure_in_every_language() {
    for (lang, _) in Lang::ALL {
        for (h, dealt) in [(440.0, 0.0), (440.0, 150_000.0), (PAGE_H, 0.0), (PAGE_H, 150_000.0)] {
            let mut m = behind(0.2);
            i_dealt(&mut m, dealt);
            let p = page(&m, &View { size: (840.0, h), prefs: Prefs { lang, ..Default::default() }, ..view() });
            let goal = p.tips.iter().find(|(_, k)| *k == "goal").unwrap().0;
            let bar = p.scene.items.iter().find_map(|i| match i.kind {
                Kind::Fill { rect, .. } if rect.h == 6.0 && rect.x < SIDE && rect.y > goal.y => Some(rect.y),
                _ => None,
            }).unwrap();
            let row: Vec<_> = p.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, size, align, .. } if *x < SIDE && (goal.y..bar).contains(y) => Some((text, *x, *y, *size, *align)),
                _ => None,
            }).collect();
            let wide = |t: &str, size| Flat.width(t, Style::face(Font::Ui), size, 400);
            if dealt == 0.0 {
                let [(name, x, _, s0, _), (figure, right, _, s2, Align::Right)] = row[..] else { panic!("{lang:?} {h}: {row:?}") };
                assert!(x + wide(name, s0) <= right - wide(figure, s2) - 7.9, "{lang:?} {h}: {row:?}");
                continue;
            }
            let [(name, x, y0, s0, _), (aside, _, y1, s1, _), (figure, right, _, s2, Align::Right)] = row[..] else { panic!("{lang:?} {h}: {row:?}") };
            assert!([wide(name, s0), wide(aside, s1)].iter().all(|w| x + w <= right - wide(figure, s2) - 7.9), "{lang:?} {h}: {row:?}");
            assert!(y1 - y0 >= s1 && y1 + 0.25 * s1 <= bar + 0.1 && !aside.contains('…') && s0 >= 11.0, "{lang:?} {h}: {row:?} {bar}");
        }
    }
    crate::lang::set(Lang::Zh);
}

/// The name of the goal in a good room lost keeps clear of its figure, to go and at the most it can read.
#[test]
fn the_usual_goal_fits_beside_its_figure_in_every_language() {
    for (lang, _) in Lang::ALL {
        for damage in [0.0, 5_000_000.0] {
            let mut m = good_room_lost();
            i_dealt(&mut m, damage);
            let p = page(&m, &View { prefs: Prefs { lang, ..Default::default() }, ..view() });
            let goal = p.tips.iter().find(|(_, k)| *k == "goal").unwrap().0;
            let row: Vec<_> = p.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, size, align, .. } if *x < SIDE && (goal.y..goal.bottom()).contains(y) => Some((text, *x, *size, *align)),
                _ => None,
            }).collect();
            let wide = |t: &str, size| Flat.width(t, Style::face(Font::Ui), size, 400);
            // what stands left of the figure: the name, and 已达标 under it once made
            let n = row.iter().position(|r| matches!(r.3, Align::Right)).unwrap();
            let (figure, right, size, _) = row[n];
            assert_eq!(n, 1 + usize::from(damage > 0.0), "{lang:?}: {row:?}");
            assert!(row[..n].iter().all(|(t, x, s, _)| x + wide(t, *s) <= right - wide(figure, size) - 7.9), "{lang:?}: {row:?}");
            let small = mini(&m, &View { size: MINI, prefs: Prefs { lang, ..Default::default() }, ..view() }, &Flat);
            let said = row.iter().map(|r| r.0.as_str()).chain(texts(&small)).collect::<Vec<_>>();
            assert!(lang == Lang::Zh || !said.iter().any(|t| ["等效伤害", "达标", "车队"].iter().any(|w| t.contains(w))), "{lang:?}: {said:?}");
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn the_big_figure_is_the_chance_and_the_lean_stands_under_it() {
    let word = |p: f64| verdict(Some(p)).0;
    assert_eq!([0.5, 0.56, 0.65, 0.75, 0.85, 0.95].map(word), ["胶着", "微优", "小优", "顺风", "大优", "优势在我"]);
    assert_eq!([0.46, 0.42, 0.35, 0.25, 0.15, 0.05].map(word), ["胶着", "微劣", "小劣", "逆风", "大劣", "大势已去"]);
    assert_eq!([Some(0.48), Some(0.74), Some(0.5), Some(0.0), None].map(lean), ["−4%", "+48%", "0%", "−100%", "–"]);

    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let frame = m.frame.as_mut().unwrap();
    (frame.sec, frame.p, frame.own) = (Some(60.0), Some(0.55), Some(Own { with: 0.61, without: 0.38, target: 1e5, dealt: 0.0, division: true, even: Some(1.5e5), sure: Some(1e5), credit: 0.0 }));
    // 开局预判 is the chance of the first frame with `own` (Model::add keeps it)
    m.pre = Some(0.61);
    // the first two minutes: 分房优劣 in the big figure, its word and colour; 开局预判胜率 in the strip underneath
    let p = page(&m, &view());
    assert!(["分房优劣", "−24", "小劣", "胜率", "61%", "小优", "车队胜率贡献"].iter().all(|t| texts(&p).contains(t)), "{:?}", texts(&p));
    assert!(!texts(&p).contains(&"开局预判胜率") && !texts(&p).contains(&"−24%"));
    assert_eq!(side_color(&m), 0xa3282a);
    assert!(p.scene.find(("side-ground", 0)).any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == THEM)));
    // opposing forecast (ally) on red ground draws the left accent bar on the left column
    assert!(p.scene.items.iter().any(|i| i.id.0 == "side" && matches!(i.kind, Kind::Fill { rect, color, .. } if (rect.w - 3.5).abs() < 0.01 && (rect.h - 30.0).abs() < 0.01 && color == Color::hex(0x5be39b, 1.0))));
    let small = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(["−24", "小劣分房", "胜率", "小优", "61%"].iter().all(|t| texts(&small).contains(t)), "{:?}", texts(&small));
    let lock_hit = small.hits.iter().find(|(_, h)| *h == Hit::Lock).unwrap().0;
    let fc_pill = small.scene.items.iter().find_map(|i| match i.kind {
        Kind::Fill { rect, color, .. } if i.id.0 == "mini" && (color.a - 0.68).abs() < 0.01 => Some(rect),
        _ => None,
    }).expect("mini forecast pill");
    assert!(fc_pill.right() < lock_hit.x, "pill {:?} must stay left of lock {:?}", fc_pill, lock_hit);
    assert!(small.scene.items.iter().any(|i| i.id.0 == "mini" && matches!(i.kind, Kind::Border { rect, .. } if rect == fc_pill)), "opposing forecast in mini should have highlight border");
    let mini_en = mini(&m, &View { size: MINI, prefs: Prefs { lang: Lang::En, ..view().prefs }, ..view() }, &Flat);
    assert!(texts(&mini_en).iter().all(|t| !t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))), "{:?}", texts(&mini_en));
    // extreme lean maps ±80+ to 天胡 / 天崩 in the left column and 天胡分房 / 天崩分房 in mini
    m.frame.as_mut().unwrap().own.as_mut().unwrap().without = 0.05;
    let extreme_down = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(["−90", "天崩分房", "胜率", "小优", "61%"].iter().all(|t| texts(&extreme_down).contains(t)) && !texts(&extreme_down).contains(&"大势已去"));
    let p_down = page(&m, &view());
    assert!(["−90", "天崩", "胜率", "61%", "小优"].iter().all(|t| texts(&p_down).contains(t)));
    // damage goal during opening still follows forecast win rate (m.forecast()), not `without`
    assert!(texts(&p_down).contains(&"稳赢至少打") && !texts(&p_down).contains(&"五五开至少打"), "{:?}", texts(&p_down));
    let en_down_page = page(&m, &View { prefs: Prefs { lang: Lang::En, ..view().prefs }, ..view() });
    let en_down_mini = mini(&m, &View { size: MINI, prefs: Prefs { lang: Lang::En, ..view().prefs }, ..view() }, &Flat);
    assert!(texts(&en_down_mini).iter().all(|t| !t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))), "{:?}", texts(&en_down_mini));
    assert!(texts(&en_down_page).contains(&"Cursed") && texts(&en_down_mini).contains(&"MM: Cursed"), "{:?} / {:?}", texts(&en_down_page), texts(&en_down_mini));
    m.frame.as_mut().unwrap().own.as_mut().unwrap().without = 0.95;
    let extreme_up = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(["+90", "天胡分房", "胜率", "小优", "61%"].iter().all(|t| texts(&extreme_up).contains(t)) && !texts(&extreme_up).contains(&"优势在我"));
    assert!(["+90", "天胡", "胜率", "61%"].iter().all(|t| texts(&page(&m, &view())).contains(t)));
    let en_up_page = page(&m, &View { prefs: Prefs { lang: Lang::En, ..view().prefs }, ..view() });
    let en_up_mini = mini(&m, &View { size: MINI, prefs: Prefs { lang: Lang::En, ..view().prefs }, ..view() }, &Flat);
    assert!(texts(&en_up_mini).iter().all(|t| !t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))), "{:?}", texts(&en_up_mini));
    assert!(texts(&en_up_page).contains(&"Jackpot") && texts(&en_up_mini).contains(&"MM: Jackpot"), "{:?} / {:?}", texts(&en_up_page), texts(&en_up_mini));
    // an even room is grey and says so
    m.frame.as_mut().unwrap().own.as_mut().unwrap().without = 0.52;
    let even_page = page(&m, &view());
    assert!(["+4", "胶着"].iter().all(|t| texts(&even_page).contains(t)), "{:?}", texts(&even_page));
    assert!(even_page.scene.find(("side-ground", 0)).any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == EVEN)));
    let even_mini = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(["+4", "分房胶着", "胜率", "小优", "61%"].iter().all(|t| texts(&even_mini).contains(t)), "{:?}", texts(&even_mini));
    // clan battle before 2:00 hides both lean and forecast
    let orig_mode = std::mem::replace(&mut m.battle.as_mut().unwrap().mode, "clan".into());
    let clan_page = page(&m, &view());
    assert!(["军团战", "–", "不预判"].iter().all(|t| texts(&clan_page).contains(t)), "{:?}", texts(&clan_page));
    let clan_mini = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(!texts(&clan_mini).iter().any(|t| t.contains("分房") || *t == "胜率"), "{:?}", texts(&clan_mini));
    m.battle.as_mut().unwrap().mode = orig_mode;
    // from 2:00 on: the live chance, which has the division in it; left column keeps compact 开局分房 anchor, mini hides it
    m.frame.as_mut().unwrap().sec = Some(120.0);
    let p = page(&m, &view());
    assert!(["实时胜率", "55%", "微优", "开局分房 +4"].iter().all(|t| texts(&p).contains(t)), "{:?}", texts(&p));
    assert!(p.scene.find(("side-ground", 0)).any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == US)));
    assert!(!texts(&p).contains(&"分房优劣") && !texts(&p).contains(&"开局预判胜率") && !texts(&p).contains(&"胜率"));
    let live_mini = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(!texts(&live_mini).iter().any(|t| t.contains("分房") || *t == "胜率"), "{:?}", texts(&live_mini));
}

/// RADAR_SHOT="<live-log .jsonl>|<battle second>|<out.png>[|roster|ape|apart|mini[|Mate1,Why,…]]" cargo test -p radar-app --
/// --ignored a_logged_moment; `roster` draws 阵容 (关键人双行) at 1060 instead of 重点 at 840, `ape` the same 全部双行, `apart` that with the divisions not together,
/// `mini` the mini panel with the bands named (view.rs Band), else the four of old. A roster takes a fifth part, any of
/// `layout.json`'s keys and `sort`, `dark` and `width`: `{"score":"strength","sort":["Centre",true],"one":true}`.
/// RADAR_SHOT_SCALE = pixels per DIP (1.5); the pictures of the release notes want 2. RADAR_SHOT_FONT = a folder with
/// MiSansVF.ttf (MiSansTCVF.ttf for RADAR_SHOTS_LANG=tw), to draw with it.
#[test]
#[ignore]
fn a_logged_moment_as_a_picture() {
    let Ok(shot) = std::env::var("RADAR_SHOT") else { return };
    let scale = std::env::var("RADAR_SHOT_SCALE").map_or(1.5, |s| s.parse().unwrap());
    if let Ok(dir) = std::env::var("RADAR_SHOT_FONT") {
        crate::lang::set(super::shots::lang());
        assert!(crate::misans::wanted().is_some_and(|f| f.load(std::path::Path::new(&dir))));
    }
    let parts = shot.split('|').collect::<Vec<_>>();
    let [log, sec, out] = parts[..3] else { panic!("RADAR_SHOT=log|second|png[|roster|ape|apart]") };
    let roster = matches!(parts.get(3), Some(&"roster" | &"ape" | &"apart"));
    // a .pack as live-log keeps a battle once it is over, or the .jsonl it writes while it runs
    let path = std::path::Path::new(log);
    let id = path.file_stem().unwrap().to_string_lossy();
    let bytes = radar_core::history::read_log(path.parent().unwrap(), &id).unwrap();
    let (text, sec) = (String::from_utf8(bytes).unwrap(), sec.parse::<f64>().unwrap());
    let mut lines = text.lines();
    let first: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let mut m = Model { battle: Some(serde_json::from_value(first["battle"].clone()).unwrap()), ..Default::default() };
    lines.filter_map(|l| serde_json::from_str::<Frame>(l).ok()).take_while(|f| f.live.sec.is_none_or(|s| s <= sec)).for_each(|f| m.add(f));
    let guess = super::shots::Approx;
    if parts.get(3) == Some(&"mini") {
        let mut prefs = Prefs { lang: super::shots::lang(), ..Default::default() };
        if let Some(list) = parts.get(4) {
            let named: Vec<_> = list.split(',').map(|b| serde_json::from_value(serde_json::json!(b)).unwrap()).collect();
            prefs.mini = std::array::from_fn(|i| named.get(i).copied());
        }
        let v = View { size: crate::view::mini_size(&prefs.mini), scale, prefs, ..Default::default() };
        let p = mini(&m, &v, &guess);
        std::fs::write(out, kit::offscreen::png(&p.scene, v.size.0, v.scale, false).unwrap()).unwrap();
        return;
    }
    let mut v = View { size: (840.0, 440.0), scale, ..Default::default() };
    if roster {
        (v.size.0, v.tab) = (1060.0, Tab::Roster);
    }
    v.prefs.lang = super::shots::lang();
    v.prefs.ape = matches!(parts.get(3), Some(&"ape" | &"apart"));
    v.prefs.group = (parts.get(3) == Some(&"apart")).then_some(false);
    if let Some(picked) = parts.get(4) {
        let mut layout = serde_json::to_value(v.prefs.layout()).unwrap();
        for (key, x) in serde_json::from_str::<serde_json::Map<_, _>>(picked).unwrap() {
            match key.as_str() {
                "sort" => v.prefs.sort = serde_json::from_value(x).unwrap(),
                "dark" => v.prefs.dark = x == true,
                "width" => v.size.0 = x.as_f64().unwrap() as f32,
                _ => layout[key] = x,
            }
        }
        v.prefs.set_layout(serde_json::from_value(layout).unwrap());
        v.order = Order::keep(None, &m, &v, 0.0, false);
    }
    v.size.1 = super::page(&m, &Lists::default(), &v, &guess).wanted;
    let p = super::page(&m, &Lists::default(), &v, &guess);
    std::fs::write(out, kit::offscreen::png(&p.scene, v.size.0, v.scale, false).unwrap()).unwrap();
    let out = std::path::Path::new(out);
    super::shots::say(out.parent().unwrap(), &out.file_stem().unwrap().to_string_lossy(), &p);
}

/// `just_opened` gone on to its first swing.
pub(crate) fn replayed() -> Playback {
    let mut p = just_opened();
    p.at = 200.0;
    p
}

/// The sample battle as a log, with a swing at 3:20 (a point taken) and one at 6:40 (a point lost).
pub(crate) fn just_opened() -> Playback {
    let frames = include_str!("../../../../ui/fixtures/live-watch-sample.jsonl");
    let battle: serde_json::Value = serde_json::from_str(BATTLE).unwrap();
    let log = format!("{}\n{frames}", serde_json::json!({ "battle": battle }));
    let swings = serde_json::from_str(r#"[
        {"to":200,"p0":0.40,"p1":0.55,"causes":[{"kind":"zone","zone":1,"owner":"ally"}],"score":[400,380]},
        {"to":400,"p0":0.55,"p1":0.41,"causes":[{"kind":"zone","zone":0,"owner":"enemy"}],"score":[480,520]}]"#).unwrap();
    Playback::of_log(log.as_bytes(), swings).unwrap()
}

/// Not a check: a replayed battle (录像回放) at one second as a picture, read the way the window reads it.
/// RADAR_REPLAY="<log folder>|<id>|<battle second>|<out.png>" cargo test -p radar-app -- --ignored a_replayed_moment
/// RADAR_REPLAY_ANSWER = a file with what POST /replay-view answered, for the joint models' numbers.
#[test]
#[ignore]
fn a_replayed_moment_as_a_picture() {
    let Ok(shot) = std::env::var("RADAR_REPLAY") else { return };
    let [dir, id, sec, out] = shot.split('|').collect::<Vec<_>>()[..] else { panic!("RADAR_REPLAY=dir|id|second|png") };
    let dir = std::path::Path::new(dir);
    let swings = serde_json::from_value(serde_json::to_value(radar_core::history::swings(dir, id).unwrap()).unwrap()).unwrap();
    let mut p = Playback::of_log(&radar_core::history::read_log(dir, id).unwrap(), swings).unwrap();
    if let Ok(answer) = std::env::var("RADAR_REPLAY_ANSWER") {
        let answer: serde_json::Value = serde_json::from_slice(&std::fs::read(answer).unwrap()).unwrap();
        p = p.with_joint(answer["joint"].clone());
    }
    p.at = sec.parse().unwrap();
    let guess = super::shots::Approx;
    let (m, d) = (p.model(), Lists { playback: Some(&p), ..Lists::default() });
    let mut v = View { size: (840.0, 440.0), scale: 1.5, from: Tab::Settings, ..Default::default() };
    v.prefs.lang = super::shots::lang();
    // RADAR_REPLAY_WHY = the page of 胜率解读 to open, by its name
    v.why = std::env::var("RADAR_REPLAY_WHY").ok().and_then(|n| WhyTab::ALL.into_iter().find(|t| t.1 == n)).map(|t| t.0);
    v.size.1 = super::page(&m, &d, &v, &guess).wanted;
    let page = super::page(&m, &d, &v, &guess);
    std::fs::write(out, kit::offscreen::png(&page.scene, v.size.0, v.scale, false).unwrap()).unwrap();
    let out = std::path::Path::new(out);
    super::shots::say(out.parent().unwrap(), &out.file_stem().unwrap().to_string_lossy(), &page);
}

#[test]
fn pve_allies_only_replay_keeps_scrubbing_without_win_swings() {
    let mut replay = replayed();
    replay.battle.mode = "pve".into();
    let v = View { size: (840.0, 900.0), from: Tab::Settings, ..view() };
    let p = super::page(&replay.model(), &Lists { playback: Some(&replay), ..Lists::default() }, &v, &Flat);
    assert!(p.hits.iter().any(|h| h.1 == Hit::Scrub));
    assert!(!p.hits.iter().any(|h| matches!(h.1, Hit::Node(_))));
    assert!(!p.tips.iter().any(|(_, key)| matches!(*key, "replay_curve" | "replay_nodes")));
    assert!(!texts(&p).iter().any(|t| t.contains("% →")));
}

#[test]
fn a_replayed_battle_has_its_strip_with_why_the_chance_moved() {
    let mut p = replayed();
    let v = View { size: (840.0, 900.0), from: Tab::Settings, ..view() };
    let at = |p: &Playback| super::page(&p.model(), &Lists { playback: Some(p), ..Lists::default() }, &v, &Flat);
    let t = at(&p);
    for want in ["录像回放 · 实验", "3:20  +15", "6:40  −14", "3:20", "B点被我方占领", "40.0% → 55.0%", "← 设置"] {
        assert!(texts(&t).contains(&want), "{want}: {:?}", texts(&t));
    }
    assert!(t.hits.iter().any(|h| h.1 == Hit::Scrub) && t.hits.iter().any(|h| h.1 == Hit::Node(0)) && t.hits.iter().any(|h| h.1 == Hit::Node(1)));
    p.at = 100.0;
    assert!(texts(&at(&p)).contains(&"还没有拐点"));
    // the strip is under everything, and the window grows by it
    assert_eq!(t.wanted, PAGE_H + 170.0);
    assert_eq!(page(&p.model(), &v).wanted + 170.0, at(&p).wanted);
}

/// The backend hands the joint models' numbers over beside the log: at any second the window has what it had live then,
/// nothing of later, and the strip has their curve and swings.
#[test]
fn a_replayed_battle_shows_what_the_joint_models_said_by_then() {
    let plain = replayed();
    let clock = |sec: f64| plain.frames.iter().rfind(|f| f.live.sec.is_some_and(|s| s <= sec)).unwrap().clock;
    let foe = plain.battle.enemies.players[0].account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let step = |shown: f64, curve: serde_json::Value, sinking: bool| {
        let rows = if sinking { serde_json::json!([{"account": foe, "side": 1, "probability": 0.72}]) } else { serde_json::json!([]) };
        serde_json::json!({"active": true, "display_p": shown, "curve": curve, "sink_status": "on", "sink_rows": rows})
    };
    // the second step says its last point again, then adds one
    let whole = serde_json::json!([[10, 0, 0.5, 0.5], [100, 0, 0.6, 0.6], [300, 0, 0.7, 0.7]]);
    let joint = serde_json::json!({
        "steps": [[clock(100.0), step(0.55, serde_json::json!([[10, 0, 0.5, 0.5], [100, 0, 0.55, 0.55]]), false)],
                  [clock(300.0), step(0.7, serde_json::json!([[100, 0, 0.6, 0.6], [300, 0, 0.7, 0.7]]), true)]],
        "over": step(0.7, whole, false),
        "swings": [{"to": 300, "p0": 0.6, "p1": 0.7, "causes": [], "score": [400, 380]}],
    });
    let mut p = just_opened().with_joint(joint);
    assert_eq!((p.at, p.swings.len(), p.curve.len()), (0.0, 1, 3), "it opens at the start of the battle");
    p.at = 300.0;
    let v = View { size: (840.0, 900.0), from: Tab::Settings, ..view() };
    let at = |p: &Playback| (p.model(), super::page(&p.model(), &Lists { playback: Some(p), ..Lists::default() }, &v, &Flat));
    let (m, t) = at(&p);
    assert_eq!((m.display_p(), m.display_curve()), (Some(0.7), vec![(10.0, 0.5), (100.0, 0.6), (300.0, 0.7)]));
    assert!(["沉没风险 · 未来 2 分钟", "72%", "5:00  +10"].iter().all(|s| texts(&t).contains(s)), "{:?}", texts(&t));
    p.at = 200.0;
    let (m, t) = at(&p);
    assert_eq!((m.display_p(), m.display_curve(), m.swings.len()), (Some(0.55), vec![(10.0, 0.5), (100.0, 0.55)], 0));
    assert!(texts(&t).contains(&"沉没风险 · 未来 2 分钟") && !texts(&t).contains(&"72%"), "{:?}", texts(&t));
    p.at = 20.0;
    assert!(p.model().joint.is_none(), "nothing said yet");
    // a battle they do not read: the original model's, as before
    let p = replayed().with_joint(serde_json::Value::Null);
    assert_eq!((p.at, p.swings.len(), p.model().joint.is_none()), (200.0, 2, true));
}

#[test]
fn a_ranked_battle_says_it_is_not_fitted_for() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let note = "排位为未开发功能，可能不准";
    let v = View { size: (1060.0, 900.0), ..view() };
    assert!(!texts(&page(&m, &v)).contains(&note));
    m.battle.as_mut().unwrap().mode = "ranked".into();
    assert!(texts(&page(&m, &v)).contains(&note));
}

#[test]
fn numbers_mark_the_side_ahead() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let p = page(&m, &View { tab: Tab::Numbers, size: (840.0, 900.0), ..view() });
    let ink = |said: &str| p.scene.items.iter().filter_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == said).then_some(*color) } else { None }).collect::<Vec<_>>();
    // 队伍均分 755 : 972, theirs ahead; 脚本 2 : 0, fewer is better; 巡洋均分 has no figure of ours
    assert_eq!((ink("972"), ink("755")), (vec![THEM], vec![DEAD]));
    assert_eq!(ink("2"), vec![DEAD]);
    assert_eq!((ink("–"), ink("758")), (vec![INK], vec![INK]));
    // a bar out of the middle for every row with both figures, ours to the left
    let bars = |c: Color| p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if color == c && rect.h == 3.0)).count();
    assert!(bars(US) >= 2 && bars(THEM) >= 3, "{} {}", bars(US), bars(THEM));
    assert_eq!(focus::ahead(Some(30.0), Some(10.0), 5.0), Some(1.0));
    assert_eq!(focus::ahead(None, Some(10.0), 5.0), None);
}

#[test]
fn a_clan_battle_has_no_forecast() {
    let mut b = fixture();
    (b.mode, b.win.margin) = ("clan".into(), None);
    let mut m = Model { battle: Some(b), ..Default::default() };
    let v = View { size: (1060.0, 900.0), ..view() };
    // before the live chance says anything: no number, here and in the mini panel, and what it will go by
    let opens = |m: &Model| {
        let (t, small) = (page(m, &v), mini(m, &view(), &Flat));
        for want in ["不预判", "军团战", "军团战只看实况", "–"] {
            assert!(texts(&t).contains(&want), "{want}: {:?}", texts(&t));
        }
        assert!(texts(&small).contains(&"不预判") && texts(&small).contains(&"–"), "{:?}", texts(&small));
        assert!(!texts(&t).iter().any(|s| s.contains("开局预判") || s.contains("胜率贡献") || s.contains("分房")), "{:?}", texts(&t));
        assert!(!texts(&page(m, &View { tab: Tab::Numbers, ..v })).iter().any(|s| s.contains("开局预判")));
    };
    opens(&m);
    // the frames of its first two minutes carry a number the window does not show; nothing rests on anyone
    let frames: Vec<Frame> = include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let stripped = |mut f: Frame| {
        f.live.own = None;
        f
    };
    for f in frames.iter().filter(|f| f.live.sec.is_none_or(|s| s < 120.0)) {
        m.add(stripped(f.clone()));
    }
    assert!(m.frame.is_some());
    opens(&m);
    // from two minutes on the live chance, as in any battle
    frames.into_iter().for_each(|f| m.add(stripped(f)));
    let t = page(&m, &v);
    assert!(!texts(&t).contains(&"不预判") && texts(&t).contains(&"军团战只看实况"), "{:?}", texts(&t));
}

#[test]
fn those_who_stand_out_lead_the_page() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let accounts = |t: &Team| t.players.iter().filter_map(|p| p.account_id.as_ref()?.parse().ok()).collect::<Vec<i64>>();
    let (b, alert) = (m.battle.as_ref().unwrap(), |account, ally, kind: &str, value| Alert { account, ally, kind: kind.into(), value });
    let (foes, friends) = (accounts(&b.enemies), accounts(&b.allies));
    // beside the ship: who it is, cut short, then the class and why
    let kind = format!("{} · {}", b.player(foes[0]).unwrap().short_name(), kind_zh(&b.player(foes[0]).unwrap().ship.kind));
    let named = |name: &str| Player { name: name.into(), ..b.allies.players[0].clone() }.short_name();
    assert_eq!([named("Player_02"), named("Twelve_chars"), named("Thirteen_chars"), named("海猴通鉴的玩家名字")], ["Player_02", "Twelve_chars", "Thirteen_ch…", "海猴通鉴的…"]);
    // as the server sends them: enemies first. One kind this build does not know, and one more than there is room for
    m.frame.as_mut().unwrap().alerts = vec![
        alert(foes[0], false, "kill", 2.0),
        alert(foes[1], false, "new", 1.0),
        alert(foes[2], false, "hot", 3.24),
        alert(foes[3], false, "burst", 62_000.0),
        alert(friends[1], true, "tank", 41_000.0),
        alert(friends[2], true, "kill", 3.0),
        alert(friends[3], true, "fire", 5.0),
    ];
    let p = page(&m, &view());
    let at = |text: &str| p.scene.items.iter().find_map(|i| if let Kind::Text { text: t, y, color, .. } = &i.kind { (t == text).then_some((*y, *color)) } else { None });
    assert!(["预警", "近 3 分钟", "2 艘", "3.2倍", "6.2万", "4.1万", "3 艘", &format!("{kind} · 敌方连杀")].iter().all(|t| texts(&p).contains(t)), "{:?}", texts(&p));
    assert!(!texts(&p).contains(&"5 把") && texts(&p).iter().any(|t| t.ends_with("我方抗线")) && texts(&p).iter().any(|t| t.ends_with("敌方超常发挥")) && texts(&p).iter().any(|t| t.ends_with("敌方爆发")));
    crate::lang::set(Lang::En);
    assert_eq!(crate::lang::t("3.2倍"), "3.2x");
    assert!(!crate::lang::t("敌方超常发挥").chars().any(|c| c >= '\u{2e80}'));
    for key in ["breakdown", "n_without", "alerts"] {
        assert!(!crate::lang::t(TIPS[key].as_str()).chars().any(|c| c >= '\u{2e80}'), "untranslated tip {key}");
    }
    crate::lang::set(Lang::Zh);
    // user, 2026-12-12: "预警多显示,要保那个少显示点也可以": five of these, two to sink first, one to keep
    // and the page is opened for the first: its names and figures are the largest on it
    let figures = |s: f32, c: Color| p.scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { size, color, .. } if *size == s && *color == c)).count();
    assert_eq!((figures(TITLE, THEM), figures(TITLE, US)), (3, 2));
    assert_eq!((figures(BODY, THEM), figures(BODY, US)), (1, 2));
    assert_eq!((at("2 艘").unwrap().1, at("4.1万").unwrap().1), (THEM, US));
    assert!(at("预警").unwrap().0 < at("敌方胜率支柱").unwrap().0 && p.wanted > 440.0);
    // the battle is over, or it is one from the history: no heading either
    let mut quiet = |change: &dyn Fn(&mut Model)| {
        change(&mut m);
        !texts(&page(&m, &view())).contains(&"预警")
    };
    assert!(quiet(&|m| m.ended = true) && quiet(&|m| (m.ended, m.past) = (false, Some((None, None)))));
    // user, 2026-12-12: "加一行暂无": nobody stands out in a running battle, the heading and 暂无
    (m.past, m.frame.as_mut().unwrap().alerts) = (None, Vec::new());
    let p = page(&m, &view());
    assert!(texts(&p).contains(&"预警") && texts(&p).contains(&"平静"), "{:?}", texts(&p));
    assert!(texts(&p).contains(&"我方胜率支柱") && p.tips.iter().any(|t| t.1 == "alerts"));
    // a clan battle: of the last half minute, whoever has just sunk by it told as sunk, and no ship to keep (user,
    // 2026-12-17: "全都要实时+赛后一起报", "cw不显示我方要保的船")
    let alert = |account, ally, kind: &str, value| Alert { account, ally, kind: kind.into(), value };
    m.battle.as_mut().unwrap().mode = "clan".into();
    let f = m.frame.as_mut().unwrap();
    f.alerts = vec![alert(foes[0], false, "torpedoed", 2.0), alert(foes[1], false, "ap", 0.41), alert(friends[1], true, "sunk_in_one", 0.6)];
    f.players = [foes[0], friends[1]].map(|account| PlayerNow { account, sunk: Some(300.0), ..Default::default() }).to_vec();
    let p = page(&m, &view());
    assert!(["预警", "近 30 秒", "沉了", "41%", "60%", "敌方胜率支柱"].iter().all(|t| texts(&p).contains(t)), "{:?}", texts(&p));
    assert!(!texts(&p).contains(&"我方胜率支柱") && !texts(&p).contains(&"2 条") && !texts(&p).contains(&"近 3 分钟"), "{:?}", texts(&p));
    assert!(p.tips.iter().any(|t| t.1 == "clan_alerts") && !p.tips.iter().any(|t| t.1 == "alerts" || t.1 == "protect"));
    // a wave keeps its first name: a big loss that went on to sink him is told as sunk, not by the share
    m.frame.as_mut().unwrap().alerts = vec![alert(friends[1], true, "hurt", 0.6)];
    let p = page(&m, &view());
    assert!(texts(&p).iter().any(|t| t.contains("血量骤降")) && texts(&p).contains(&"沉了") && !texts(&p).contains(&"60%"), "{:?}", texts(&p));
}

/// User, 2026-12-12: "越低的越红,发挥约好的越紫…超常发挥的彩色"; "伤害 xxx w(万)即可"; "上色如果有大量观察不到的伤害就显示的虚一点".
#[test]
fn damage_wears_the_colour_of_how_it_compares_and_swings_are_told() {
    let b = fixture();
    let id = |p: &Player| p.account_id.clone().unwrap().parse::<i64>().unwrap();
    let (red, rain, foe) = (id(&b.allies.players[1]), id(&b.allies.players[2]), id(&b.enemies.players[1]));
    let now = |account, damage, band| PlayerNow { account, damage, band: Some(band), ratio: Some(1.0), due: Some(50000.0), ..Default::default() };
    let mut m = Model { battle: Some(b), ..Default::default() };
    m.did = vec![now(red, 9000.0, 0), PlayerNow { credit: 20000.0, ..now(rain, 190000.0, 7) }, now(foe, 61000.0, 4)];
    m.named = vec![Some(0.9), Some(0.97)];
    let roster = View { tab: Tab::Roster, open: Some((false, 2)), size: (840.0, 900.0), ..view() };
    let ink = |p: &Page, said: &str| p.scene.items.iter().find_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == said).then_some(*color) } else { None });
    let pictures = |p: &Page| p.scene.items.iter().filter_map(|i| if let Kind::Image { opacity, .. } = i.kind { Some(opacity) } else { None }).collect::<Vec<_>>();
    let p = page(&m, &roster);
    // the number is the damage, with what he gets for the ships he sank, in its band's colour without a ground (user,
    // 2026-12-30: "我是说染色字体，不做背景"), the top band the deepest purple; written ≈0.9w there ("xx万显示成xxxw+", "+统一改成≈"), ≈21.0万 in the opened player
    assert!(["≈0.9w", "≈21.0w", "≈6.1w", "≈21.0万", "按他平时", "5.0万", "表现", "100%"].iter().all(|t| written(&p).iter().any(|w| w == t)), "{:?}", written(&p));
    let bare = |p: &Page| pictures(p).is_empty() && !p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, .. } if rect.w == 62.0));
    let colour = |hex, a| Some(Color::hex(hex, a));
    assert_eq!(["0.9w", "21.0w", "6.1w"].map(|t| ink(&p, t)), [colour(0xcf3030, 1.0), colour(0x47208c, 1.0), colour(0x2368b8, 1.0)]);
    assert!(bare(&p));
    // a side whose damage is mostly out of sight: its figures paler
    m.named = vec![Some(0.6), Some(0.97)];
    let p = page(&m, &roster);
    assert_eq!(["0.9w", "21.0w", "6.1w"].map(|t| ink(&p, t)), [colour(0xcf3030, 0.65), colour(0x47208c, 0.65), colour(0x2368b8, 1.0)]);
    assert!(bare(&p));

    // the swings: in 重点 once the battle is over, largest six, the switch to the live number left out; dots on the curve
    let swing = |to: f64, p0: f64, p1: f64, kind: &str, account: Option<i64>| Swing { to, p0, p1, score: vec![Some(400.0), Some(950.0)],
        causes: vec![Cause { kind: kind.into(), account, ally: Some(false), zone: Some(1), owner: Some("ally".into()), hp: Some((0.67, 0.0)), seen: Some(true) }] };
    m.swings = vec![swing(120.0, 0.5, 0.6, "start", None), swing(300.0, 0.58, 0.78, "sink", Some(foe)), swing(400.0, 0.8, 0.7, "health", Some(foe)), swing(500.0, 0.7, 0.81, "zone", None)];
    m.swings.extend((0..5).map(|i| swing(600.0 + i as f64, 0.5, 0.59, "zone", None)));
    (m.curve, m.past) = (vec![(0.0, 0.5), (300.0, 0.78), (700.0, 0.6)], Some((Some(Outcome::Loss), Some(700.0))));
    let p = page(&m, &View { tab: Tab::Focus, size: (1060.0, 900.0), ..view() });
    let t = texts(&p);
    assert!(t.contains(&"拐点") && t.contains(&"另有 2 处小波动") && t.contains(&"+20") && t.contains(&"−10") && ["5:00", "58→78%"].iter().all(|w| t.contains(w)), "{t:?}");
    assert!(t.contains(&"敌方 极夜 被秒(67%血)") && t.contains(&"敌方 极夜 血量 67%→0%") && t.contains(&"敌方已950分") && t.contains(&"B点被我方占领"), "{t:?}");
    let dots = p.scene.items.iter().filter(|i| i.id.0 == "curve" && matches!(i.kind, Kind::Border { .. })).count();
    assert_eq!(dots, 8);
}

#[test]
fn both_feedback_tips_name_the_current_group() {
    for key in ["set_github", "set_github_store"] {
        assert!(TIPS[key].contains("1104118837"), "{key}");
    }
}

#[test]
fn every_region_has_its_tip() {
    let mut b = fixture();
    // at most one of the first three in a real battle; here all of them, for their tips
    b.allies.players[0].flags = Flags { novice: true, reroll: true, low_tier_monster: true, division_carried: true, super_boss: false, afk_bot: false };
    b.enemies.players[1].flags.afk_bot = true;
    b.enemies.players[0].flags.super_boss = true;
    b.enemies.players[2].estimate = Some(guess(1184.0));
    // a 车队组件 sailing alone, once the frame tells who is in a division
    for p in b.enemies.players.iter_mut().skip(3) {
        p.flags.division_carried = true;
    }
    (b.allies.players[4].p13, b.enemies.players[3].p13) = (p13(6), p13(0)); // 神佬, 团队短板
    b.allies.players[5].p13 = p13(5); // 大佬
    b.allies.players[5].overall.as_mut().unwrap().battles = 300.0;
    let mut m = Model { battle: Some(b), ..Default::default() };
    let account = m.battle.as_ref().unwrap().allies.players[0].account_id.clone().unwrap().parse().unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let got = answer();
    let history = logged(&got);
    let days: Vec<Day> = got.answer.summary.days.keys().map(|k| Day::of(k)).collect();
    let pick = got.answer.summary.days.values().last().unwrap().rows.iter().find(|r| r.wo.is_some()).map(|r| Id::of(&r.id));
    let down = Got { answer: got.answer.clone(), down: true };
    let nolog = got.answer.battles.values().find(|b| !recent::openable(b)).unwrap().id.clone();
    let importing = Got { answer: recent::Answer { import: Some(recent::Import { phase: "fill".into(), done: 3, total: 42, waiting: vec![nolog] }), ..got.answer.clone() }, down: false };
    let mut drawn = Got { answer: got.answer.clone(), down: false };
    drawn.answer.portrait = portrait();
    let replayed = replayed();
    let mut book = radar_core::notes::Notes::default();
    // what the user writes stays his: English here, so that only the program's words are looked for
    book.toggle("11", "Wang", "大佬", 5);
    book.add("11", "Wang", "calls spots", &radar_core::notes::Place { map: "16_OC_bees_to_honey".into(), ship: "PASB018".into(), ship_name: "Iowa".into(), lesta: false }, 9);
    book.add("12", "Li", "runs early", &radar_core::notes::Place::default(), 4);
    // as the app makes them: its own two in the window's language, the user's group by its own name
    let found = [radar_core::notes::Group { tag: "Friends".into(), people: vec![("11".into(), "Wang".into())] }, radar_core::notes::Group { tag: "DAlao".into(), people: vec![] }];
    // and every text of the same pages and tips drawn in English: what still has Chinese in it lacks a line in lang.json
    let left = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let english = |v: &View| View { prefs: Prefs { lang: Lang::En, ..v.prefs }, ..*v };
    let chinese = |p: &Page, tip: bool| {
        left.borrow_mut().extend(p.scene.items.iter().filter(|i| (i.id.0 == "tip") == tip && i.id.0 != "faq").filter_map(|i| if let Kind::Text { text, .. } | Kind::Styled { text, .. } = &i.kind { Some(text) } else { None }).filter(|t| t.chars().any(|c| c >= '\u{2e80}')).cloned());
        crate::lang::set(Lang::Zh);
    };
    let mut two = answer();
    two_accounts(&mut two, Some(0));
    let mut month = answer();
    month.answer.stats_days = Some(30);
    let mut look = |m: &Model| {
        let mut views: Vec<(Lists, View)> = [Tab::Focus, Tab::Roster, Tab::Numbers, Tab::History, Tab::Settings, Tab::Stats].into_iter().map(|tab| (lists(&got, &history), View { tab, open: Some((false, 0)), ..view() })).collect();
        for day in days.iter().map(|d| Some(*d)).chain([None]) {
            let stats = Stats { day, shown: day, pick, open: [true, true], ..Default::default() };
            views.push((lists(&got, &history), View { tab: Tab::Stats, stats, ..view() }));
        }
        views.push((lists(&two, &history), View { tab: Tab::Stats, ..view() }));
        views.push((lists(&month, &history), View { tab: Tab::Stats, ..view() }));
        views.push((lists(&month, &history), View { tab: Tab::Stats, mode: recent::BattleMode::Clan, ..view() }));
        for mode in [recent::BattleMode::Ranked, recent::BattleMode::Clan] {
            views.push((lists(&got, &history), View { tab: Tab::Stats, mode, ..view() }));
            views.push((lists(&got, &history), View { tab: Tab::History, mode, ..view() }));
            if let Some(d_key) = got.answer.summary_for(mode.key()).and_then(|s| s.days.keys().last()) {
                let d_day = Some(Day::of(d_key));
                views.push((lists(&got, &history), View { tab: Tab::Stats, mode, stats: Stats { day: d_day, shown: d_day, ..Default::default() }, ..view() }));
            }
        }
        views.push((lists(&down, &history), View { tab: Tab::Stats, ..view() }));
        let installed = [GameRow { path: r"D:\World_of_Warships".into(), note: "WG".into() }];
        views.push((Lists { games: &installed, game: Some(0), ..lists(&got, &history) }, View { tab: Tab::Settings, ..view() }));
        // 设置: each category of both versions, the update rows in every state, and 快捷设置 of the Store's
        let shelf = |topic: Topic| View { tab: Tab::Settings, topic: Some(topic), ..view() };
        for topic in Topic::ALL {
            for store in [false, true] {
                for pane in [Scroll::default(), self::down(1e5)] {
                    views.push((lists(&got, &history), View { store, pane, ..shelf(topic) }));
                }
            }
        }
        views.push((lists(&got, &history), View { update: Update::Failed(crate::update::DOWN), ..shelf(Topic::Update) }));
        views.push((lists(&got, &history), View { prefs: Prefs { dark: true, ..Default::default() }, ..shelf(Topic::Display) }));
        let wait_r: crate::update::Release = serde_json::from_value(serde_json::json!({"version": "9.9.9", "exe": "radar-app.exe", "size": 8_000_000, "sha256": "", "notes": [], "sig": ""})).unwrap();
        for waiting in [false, true] {
            views.push((Lists { release: Some(&wait_r), ..lists(&got, &history) }, View { update: Update::Waiting(waiting), ..shelf(Topic::Update) }));
        }
        let streamer = Prefs { streamer: true, ..Prefs::default() };
        for topic in [None, Some(Topic::Display)] {
            views.push((lists(&got, &history), View { store: true, prefs: streamer, topic, pane: self::down(1e5), ..shelf(Topic::Display) }));
        }
        views.push((Lists { notes: Some(&book), ..lists(&got, &history) }, View { tab: Tab::Notebook, store: true, ..view() }));
        views.push((lists(&got, &history), View { tab: Tab::Help, store: true, ..view() }));
        // a newer release found: 有新版 in the tab bar
        views.push((lists(&got, &history), View { update: Update::Found, ..view() }));
        views.push((lists(&importing, &history), View { tab: Tab::History, list: self::down(1e5), ..view() }));
        views.push((lists(&drawn, &history), View { tab: Tab::Stats, pane: self::down(1e5), ..view() }));
        // the end of a finished battle's page
        views.push((lists(&got, &history), View { tab: Tab::Focus, pane: self::down(1e5), ..view() }));
        // 领奖台 unfolded, in both its looks
        for medals in [false, true] {
            views.push((lists(&got, &history), View { tab: Tab::Focus, prefs: Prefs { podium: true, medals, ..Prefs::default() }, ..view() }));
        }
        views.push((Lists { playback: Some(&replayed), ..lists(&got, &history) }, View { tab: Tab::Focus, ..view() }));
        // 小本本, someone opened in it, a foldable tag section open, and both delete confirms
        let open_dalao = [Some("大佬".to_string())];
        let quick = Quick { account: "11".into(), name: "wang".into(), at: (500.0, 300.0) };
        let opened_wang = (BookSec::Recent, 11);
        views.push((Lists { notes: Some(&book), book: Some(&opened_wang), ..lists(&got, &history) }, View { tab: Tab::Notebook, ..view() }));
        views.push((Lists { notes: Some(&book), book_open: &open_dalao, ..lists(&got, &history) }, View { tab: Tab::Notebook, ..view() }));
        views.push((Lists { notes: Some(&book), drop_tag: Some("大佬"), ..lists(&got, &history) }, View { tab: Tab::Notebook, mod_ask: Some(Ask::DropTag), ..view() }));
        views.push((Lists { notes: Some(&book), ..lists(&got, &history) }, View { tab: Tab::Notebook, mod_ask: Some(Ask::DropPerson(11)), ..view() }));
        // 标签, one of them dragged; the confirm for one nobody has; and the right-click menu over 阵容
        views.push((Lists { notes: Some(&book), ..lists(&got, &history) }, View { tab: Tab::Notebook, book_tags: true, tag_drag: Some((0, 90.0)), ..view() }));
        views.push((Lists { notes: Some(&book), drop_tag: Some("DAlao"), ..lists(&got, &history) }, View { tab: Tab::Notebook, book_tags: true, mod_ask: Some(Ask::DropTag), ..view() }));
        views.push((Lists { notes: Some(&book), quick: Some(&quick), ..lists(&got, &history) }, view()));
        views.push((Lists { notes: Some(&book), ..lists(&got, &history) }, View { tab: Tab::Notebook, mod_ask: Some(Ask::NotSaved), ..view() }));
        // its groups read from the game to pick from, one ticked; and the window that asks before the mod goes in
        views.push((Lists { notes: Some(&book), found: &found, ..lists(&got, &history) }, View { tab: Tab::Notebook, pick: 1, ..view() }));
        views.push((Lists { notes: Some(&book), mod_at: r"D:\Games\bin\1\res_mods\PnFMods\PotatoRadarFriends", ..lists(&got, &history) }, View { tab: Tab::Notebook, mod_ask: Some(Ask::Notes), ..view() }));
        views.push((Lists { mod_at: r"D:\Games\bin\1\res_mods\PnFMods\PotatoRadarFriends", ..lists(&got, &history) }, View { tab: Tab::Settings, mod_ask: Some(Ask::Streamer), ..view() }));
        // 删除 mod beside 主播模式, the mod in the game
        views.push((Lists { mod_in: true, friends: Some(radar_core::streamer::Link::Waiting), ..lists(&got, &history) }, View { pane: self::down(1e5), ..shelf(Topic::Display) }));
        views.push((Lists { mod_in: true, drop_failed: true, ..lists(&got, &history) }, View { pane: self::down(1e5), ..shelf(Topic::Display) }));
        // the one-time window after an update, both its messages
        views.push((lists(&got, &history), View { told: true, purged: true, ..view() }));
        if m.joint.as_ref().is_some_and(|j| j.story.is_some()) {
            for tab in WhyTab::ALL.map(|t| t.0) {
                for key in [3, 8, 26] {
                    views.push((lists(&got, &history), View { tab: Tab::Focus, why: Some(tab), pin: Some(key), ..view() }));
                }
            }
        }
        // 阵容 laid out 海猴式, everyone on two lines with his division's chip, and with all the battle's figures
        views.push((lists(&got, &history), View { tab: Tab::Roster, prefs: Prefs { ape: true, group: Some(false), ..Prefs::default() }, ..view() }));
        let live = [Some(Fig::Dealt), Some(Fig::LiveXp), Some(Fig::Spot), Some(Fig::Ratio), Some(Fig::Hp), Some(Fig::Pull)];
        views.push((lists(&got, &history), View { tab: Tab::Roster, prefs: Prefs { figs: live, ..Prefs::default() }, ..view() }));
        // its heads by each source of 评分, sorted by it
        for score in [Rating::Ship, Rating::Account, Rating::Strength] {
            let figs = [Some(Fig::Score), Some(Fig::Pr), None, Some(Fig::Win), None, None];
            views.push((lists(&got, &history), View { tab: Tab::Roster, prefs: Prefs { score, sort: Some((SortBy::Centre, true)), figs, figs_live: Some(figs), ..Prefs::default() }, ..view() }));
        }
        // 阵容 at the width that shows all its figures
        let width = |_v: &View| 1060.0;
        let replies = [example_author_reply()];
        views.push((Lists { replies: &replies, ..lists(&got, &history) }, View { tab: Tab::Help, replies_unread: 1, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        let fb_idle = FeedbackStatus::Idle;
        let fb_sending = FeedbackStatus::Sending;
        let fb_sent = FeedbackStatus::Sent("F20261218-01020304".into());
        let fb_quota = FeedbackStatus::OverQuota;
        let fb_fail = FeedbackStatus::Failed("服务器暂不可用 (502)".into());
        views.push((lists(&got, &history), View { tab: Tab::Help, help_tab: HelpTab::Sponsor, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((lists(&got, &history), View { tab: Tab::Help, prefs: Prefs { share_asked: false, ..Prefs::default() }, ..view() }));
        views.push((lists(&got, &history), View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "", remaining: 3, status: &fb_idle }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "hello", remaining: 2, status: &fb_sending }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "", remaining: 2, status: &fb_sent }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "hello", remaining: 0, status: &fb_quota }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "hello", remaining: 2, status: &fb_fail }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        let limit_msgs = ["内容序列化失败", "内容超出大小限制", "日志打包失败", "配置打包失败", "日志超出大小限制"];
        let limit_statuses: Vec<FeedbackStatus> = limit_msgs.iter().map(|m| FeedbackStatus::Failed((*m).into())).collect();
        for st in &limit_statuses {
            views.push((Lists { feedback: Some(FeedbackView { open: true, draft: "hello", remaining: 2, status: st }), ..lists(&got, &history) }, View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() }));
        }
        for (d, v) in views.into_iter().flat_map(|(d, v)| [440.0, 900.0].map(|h| (d, View { size: (width(&v), h), ..v }))) {
            let en = super::page(m, &d, &english(&v), &Flat);
            chinese(&en, false);
            let p = super::page(m, &d, &v, &Flat);
            let mut asked = HashMap::new();
            for (r, key) in &p.tips {
                assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= v.size.0 && r.bottom() <= v.size.1, "{key} {r:?}");
                seen.insert(*key);
                // its own words, all of them, inside the window: of each kind, the first few
                let n = asked.entry(*key).or_insert(0);
                *n += 1;
                if *n > 2 {
                    continue;
                }
                let over = View { tip: Some((r.x + (r.w * 0.5).min(1.0), r.y + (r.h * 0.5).min(1.0))), ..v };
                chinese(&super::page(m, &d, &english(&over), &Flat), true);
                let p = super::page(m, &d, &over, &Flat);
                let lines: Vec<&str> = p.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
                let said: String = lines.concat();
                let matches_wrapped = |want: &str| {
                    let mut rest = want;
                    for (i, &line) in lines.iter().enumerate() {
                        if i > 0 && !rest.starts_with(line) && rest.starts_with(' ') {
                            rest = &rest[1..];
                        }
                        let Some(after) = rest.strip_prefix(line) else { return false };
                        rest = after;
                    }
                    rest.is_empty()
                };
                let at = p.scene.rect(("tip", 1)).unwrap_or_else(|| panic!("no tip for {key:?} at {r:?} size={:?} tab={:?} why={:?}", v.size, v.tab, v.why));
                // "goal" renders a dynamic breakdown table when a damage line is active, falling back to TIPS["goal"] for Goal::Done.
                assert!(if *key != "goal" && TIPS.contains_key(*key) { TIPS.values().any(|t| matches_wrapped(t)) } else { !said.is_empty() }, "{key}: {said}");
                assert!(at.x >= 0.0 && at.y >= 0.0 && at.right() <= v.size.0 && at.bottom() <= v.size.1, "{key} {at:?}");
            }
            for (r, key) in &en.tips {
                seen.insert(*key);
                if !p.tips.iter().any(|(_, k)| k == key) {
                    let over = english(&View { tip: Some((r.x + (r.w * 0.5).min(1.0), r.y + (r.h * 0.5).min(1.0))), ..v });
                    chinese(&super::page(m, &d, &over, &Flat), true);
                }
            }
        }
    };
    look(&m);
    look(&behind(0.2));
    look(&explained());
    look(&explained_deficit());
    play(&mut m);
    let own = Own { with: 0.6, without: 0.4, target: 1e5, dealt: 2e4, division: true, even: Some(1.5e5), sure: None, credit: 0.0 };
    let frame = m.frame.as_mut().unwrap();
    (frame.own, frame.risk, frame.p) = (Some(own), Some(Risk { ours: 0.1, theirs: 0.2 }), Some(0.5));
    frame.alerts = vec![Alert { account, ally: true, kind: "burst".into(), value: 52_000.0 }];
    // our first two in a division, he its 核心: a coloured tier slot, a division line, a 核心 tag; the pulls of 神佬 and 团队短板 show in the ranked battle below
    let mate: i64 = m.battle.as_ref().unwrap().allies.players[1].account_id.clone().unwrap().parse().unwrap();
    let legend: i64 = m.battle.as_ref().unwrap().everyone()
        .find(|p| p.overall.is_some() && p.status == "ready" && !p.is_self && !p.flags.super_boss && !p.flags.afk_bot && p.account_id.as_deref().and_then(|s| s.parse::<i64>().ok()).is_some_and(|id| id != account && id != mate))
        .and_then(|p| p.account_id.as_deref()?.parse().ok())
        .unwrap();
    let worse: i64 = m.battle.as_ref().unwrap().enemies.players[3].account_id.clone().unwrap().parse().unwrap();
    // hidden: the model's figure for a stranger
    let hidden: i64 = m.battle.as_ref().unwrap().enemies.players[2].account_id.clone().unwrap().parse().unwrap();
    use radar_core::live::divisions as div;
    frame.pulls = vec![
        div::PlayerPull { account: hidden, points: -1.6 },
        div::PlayerPull { account, points: 9.0 },
        div::PlayerPull { account: mate, points: 9.0 },
        div::PlayerPull { account: legend, points: 12.5 },
        div::PlayerPull { account: worse, points: -9.0 },
    ];
    frame.divisions = vec![div::Division { ally: true, accounts: vec![mate, account], points: 16.0, record: Some(55.0), kind: div::Kind::Boss, core: Some(account) }];
    frame.zone_weights = vec![ZoneWeight { zone: 0, owner: "neutral".into(), if_ours: Some(0.1), if_theirs: Some(-0.1) }];
    m.did = vec![PlayerNow { account, damage: 9000.0, exact: true, sunk: Some(200.0), blame: Some((500.0, 60000.0)), xp: Some(331.0), usual_xp: Some(620.0), due: Some(52000.0), due_xp: Some(900.0), ratio: Some(0.27), band: Some(0), ..Default::default() }];
    m.swings = vec![Swing { to: 200.0, p0: 0.6, p1: 0.45, causes: vec![Cause { kind: "sink".into(), account: Some(account), ally: Some(true), zone: None, owner: None, hp: Some((0.7, 0.0)), seen: Some(true) }], score: vec![Some(300.0), Some(340.0)] }];
    look(&m);
    // the small window: under the two ships what even odds take, how much of it is dealt, and the first alert
    chinese(&mini(&m, &english(&View { size: MINI, ..view() }), &Flat), false);
    chinese(&page(&m, &english(&View { mini_open: true, ..view() })), false);
    // and every band that can be picked has its words too
    use crate::view::Band;
    for bands in [[0, 1, 2, 3, 4, 5, 6], [7, 8, 0, 0, 0, 0, 0]] {
        let mini_bands = bands.map(|i| Some(Band::ALL[i]));
        chinese(&mini(&m, &english(&View { size: MINI, prefs: Prefs { mini: mini_bands, ..view().prefs }, ..view() }), &Flat), false);
    }
    let small = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(["五五开至少 车队 15.0万 (13%)", "爆发 5.2万"].iter().all(|t| texts(&small).contains(t)) && texts(&small).iter().any(|t| t.starts_with("我方 ")), "{:?}", texts(&small));
    let saved_alerts = std::mem::replace(&mut m.frame.as_mut().unwrap().alerts, vec![Alert { account: worse, ally: false, kind: "hot".into(), value: 3.24 }]);
    let hot_mini = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(texts(&hot_mini).contains(&"超常发挥 3.2倍") && texts(&hot_mini).iter().any(|t| t.starts_with("敌方 ")), "{:?}", texts(&hot_mini));
    chinese(&mini(&m, &english(&View { size: MINI, ..view() }), &Flat), false);
    // user, 2026-12-24: "改成 3 fires"; the English row said "Fires 3 fires"
    m.frame.as_mut().unwrap().alerts = vec![Alert { account: worse, ally: false, kind: "fire".into(), value: 3.0 }];
    assert!(texts(&mini(&m, &View { size: MINI, ..view() }, &Flat)).contains(&"点火 3 把"));
    assert!(texts(&mini(&m, &english(&View { size: MINI, ..view() }), &Flat)).contains(&"3 fires"));
    m.frame.as_mut().unwrap().alerts = saved_alerts;
    // a new alert pulses its band for a moment; even odds made up turn the damage band gold
    let pulsing = |p: &Page| p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, .. } if color.r == 1.0 && color.a > 0.0 && color.a < 1.0));
    let fresh = View { size: MINI, fx: Fx { alert: 0.1, ..Fx::default() }, ..view() };
    assert!(pulsing(&mini(&m, &fresh, &Flat)) && !pulsing(&small));
    m.frame.as_mut().unwrap().own.as_mut().unwrap().dealt = 1.6e5;
    let made = mini(&m, &View { size: MINI, ..view() }, &Flat);
    assert!(texts(&made).contains(&"107%") && made.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == GOLD)));
    m.frame.as_mut().unwrap().own.as_mut().unwrap().dealt = 2e4;
    {
        let orig_ended = std::mem::replace(&mut m.ended, false);
        let f = m.frame.as_mut().unwrap();
        let orig_wo = f.own.as_ref().unwrap().without;
        f.sec = Some(60.0);
        f.own.as_mut().unwrap().without = 0.25;
        look(&m);
        look(&taken_apart());
        m.frame.as_mut().unwrap().own.as_mut().unwrap().without = orig_wo;
        m.ended = orig_ended;
    }
    m.frame.as_mut().unwrap().sec = Some(60.0);
    m.did.push(PlayerNow { account: worse, damage: 5000.0, exact: false, band: Some(2), ..Default::default() });
    m.joint = Some(crate::battle::JointDisplay {
        rev: 1,
        active: true,
        damage_est: vec![(worse, 42_000)],
        sink_status: "on".into(),
        sink_rows: vec![SinkRow { account: worse, side: 0, probability: 0.72, display_probability: None, alert: 1 }],
        ..Default::default()
    });
    look(&m);
    // 沉没风险's band; the first loop of bands had no joint session
    chinese(&mini(&m, &english(&View { size: MINI, ..view() }), &Flat), false);
    m.did.pop();
    m.joint = None;
    m.past = Some((None, None));
    m.brief = got.answer.battles.values().find(|b| recent::openable(b)).cloned();
    m.review = Some(told());
    look(&m);
    // a ranked battle: its heads, the first ally's figures and, opened, his seasons
    let mut ranked = Model { battle: m.battle.clone(), ..Default::default() };
    {
        let b = ranked.battle.as_mut().unwrap();
        b.mode = "ranked".into();
        let line = RankLine { battles: 100.0, wins: 55.0, damage: 6e6, xp: 1.4e5 };
        let season = Season { name: "S24".into(), tier: Some(10), league: Some(1), best_rank: Some(3), battles: 35.0, wins: 19.0, damage: 2.1e6 };
        b.allies.players[0].ranked = Some(Ranked { solo: line, rank: line, ship: Some(RankBlend { win_rate: 52.0, damage: 61_000.0, xp: 1500.0, rank_battles: 8.0, solo_battles: 20.0 }), league: Some(League { league: 1, battles: 120.0, wins: 65.0 }), seasons: vec![season], eq: Some(RankEquiv { win_rate: Some(53.0), pr: Some(1450.0), score: Some(1500.0), ship_win_rate: Some(51.5), xp: Some(1100.0) }) });
    }
    look(&ranked);
    // and running, with its pulls
    ranked.frame = m.frame.clone();
    look(&ranked);
    // a clan battle: what its figure goes by
    let mut clan = Model { battle: m.battle.clone(), ..Default::default() };
    clan.battle.as_mut().unwrap().mode = "clan".into();
    look(&clan);
    // running: its alerts are of the last half minute
    clan.frame = m.frame.clone();
    look(&clan);
    // and over, told man by man
    (clan.frame, clan.past, clan.review) = (None, Some((None, None)), Some(crate::review::Review { clan: Some(marked()), ..told() }));
    look(&clan);
    // what the joint models say, before a battle, in it and after it
    for name in ["countdown", "random", "random-after"] {
        scene(name).iter().for_each(&mut look);
    }
    look(&with_combat());
    look(&with_lineup());
    look(&with_server_adjustments());
    // One small account with a strong raw card shows both the sample and watch tips.
    let mut few = fixture();
    few.mode = "pvp".into();
    let p = &mut few.enemies.players[0];
    p.flags = Flags::default();
    p.overall.as_mut().unwrap().battles = 9.;
    p.p13 = p13(6);
    p.score = Some(1650.);
    let novice = &mut few.allies.players[1];
    novice.is_self = false;
    novice.flags = Flags::default();
    novice.overall.as_mut().unwrap().battles = 1.;
    look(&Model { battle: Some(few), ..Default::default() });
    // The 30-day sample must also reach the weekly trend tooltip.
    assert!(seen.remove("period_point"));
    // the keyed tips, and those in their own words: rows, tags, chart marks, table heads
    let own = ["award", "bar", "carry", "chance", "chance_past", "daily_win", "daily_wo", "day_tag", "division_kind", "forecast", "group", "head", "lean_tile", "mistakes", "mvp", "p13", "reason", "replay_turn", "row", "scale", "sink_ship", "why_part", "why_pin", "why_row", "without", "xp_due"];
    let all: std::collections::BTreeSet<_> = TIPS.keys().map(String::as_str).chain(own).collect();
    assert_eq!(seen, all);
    let mut left = left.into_inner();
    // the languages' own names in 设置 are not translated
    left.retain(|t| !["简体中文", "繁體中文", "日本語"].contains(&t.as_str()));
    if let Some(out) = std::env::var_os("RADAR_LANG_LEFT") {
        let missed = crate::lang::MISSED.with_borrow(|m| m.iter().map(|t| format!("{}\n", t.replace('\n', "\\n"))).collect::<String>());
        std::fs::write(out, missed + "---- drawn ----\n" + &left.iter().map(|t| format!("{t}\n")).collect::<String>()).unwrap();
    }
    assert!(left.is_empty(), "{} texts still in Chinese in English (RADAR_LANG_LEFT=<file> writes them out): {left:#?}", left.len());
}

#[test]
fn a_low_tier_monster_has_his_account_numbers_marked() {
    let mut b = fixture();
    b.allies.players[0].flags.low_tier_monster = true;
    let m = Model { battle: Some(b), ..Default::default() };
    let opened = View { tab: Tab::Roster, open: Some((false, 0)), size: (840.0, 900.0), ..view() };
    let p = page(&m, &opened);
    assert!(texts(&p).contains(&"低级炸鱼怪"));
    assert_eq!(texts(&p).iter().filter(|t| **t == "(虚高)").count(), 2); // by the 总胜率 and the PR
    assert_eq!(p.tips.iter().filter(|t| t.1 == "inflated").count(), 2);
    // the mark after his ship's name as well, in any window
    let p = page(&m, &View { size: (720.0, 900.0), open: None, ..opened });
    assert!(texts(&p).contains(&"低级炸鱼怪") && !texts(&p).contains(&"(虚高)"));
}

#[test]
fn a_battle_logged_before_the_three_marks_still_opens() {
    let mut old: serde_json::Value = serde_json::from_str(BATTLE).unwrap();
    old["allies"]["players"][0]["flags"] = serde_json::json!({ "division_carried": false, "seal_club": true, "afk_bot": false });
    let m = Model { battle: Some(serde_json::from_value(old).unwrap()), ..Default::default() };
    let p = page(&m, &View { tab: Tab::Roster, open: Some((false, 0)), size: (840.0, 900.0), ..view() });
    assert!(texts(&p).contains(&"总胜率"));
    assert!(!texts(&p).iter().any(|t| ["新手", "转生", "低级炸鱼怪", "(虚高)", "炸鱼"].contains(t)), "{:?}", texts(&p));
}

#[test]
fn tips_break_between_words() {
    let wide = |t: &str| Flat.width(t, Style::face(Font::Ui), 10.0, 400);
    assert_eq!(wrap("对局开始，1.20表示", 40.0, &wide), ["对局开", "始，1.20", "表示"]);
    assert_eq!(wrap("我方50%线", 35.0, &wide), ["我方50%", "线"]);
    assert_eq!(wrap("", 40.0, &wide), [""]);
}

/// Every text drawn, with the box the flat measure gives it, outside the tip.
fn boxes(p: &Page) -> Vec<(String, Rect)> {
    p.scene
        .items
        .iter()
        .filter(|i| i.id.0 != "tip")
        .filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, align, size, weight, .. } if !text.trim().is_empty() => {
                let w = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                let left = match align {
                    Align::Left => *x,
                    Align::Center => x - w / 2.0,
                    Align::Right => x - w,
                };
                Some((text.clone(), Rect::new(left, *y, w, *size)))
            }
            _ => None,
        })
        .collect()
}
fn stats_at(w: f32, h: f32, stats: Stats, tab: Tab) -> Page {
    let got = answer();
    let history = logged(&got);
    super::page(&Model::default(), &lists(&got, &history), &View { tab, stats, size: (w, h), ..view() }, &Flat)
}

#[test]
fn the_stats_page_lays_out_at_every_width() {
    let got = answer();
    let days: Vec<Option<Day>> = std::iter::once(None).chain(got.answer.summary.days.keys().map(|k| Some(Day::of(k)))).collect();
    for (w, h) in [(720.0, 3000.0), (840.0, 3000.0), (1000.0, 3000.0), (720.0, 440.0)] {
        for (day, tab) in days.iter().map(|d| (*d, Tab::Stats)).chain([(None, Tab::History)]) {
            let stats = Stats { day, shown: day, open: [true, true], ..Default::default() };
            let p = stats_at(w, h, stats, tab);
            let b = boxes(&p);
            for (i, (t, r)) in b.iter().enumerate() {
                let pane_left = if super::is_compact((w, h)) { 0.0 } else { SIDE };
                // nothing pokes out of the right pane, and no two texts of a line run into each other
                if r.x >= pane_left && r.y > NAV + if super::is_compact((w, h)) { super::side::compact_h(&Model::default()) } else { 0.0 } {
                    assert!(r.x >= pane_left + 26.0 - 0.5 && r.right() <= w - 26.0 + 0.5, "{w}x{h} {day:?} {tab:?}: {t} {r:?}");
                }
                for (u, s) in &b[i + 1..] {
                    let same_line = (r.y - s.y).abs() < 4.0 && r.x >= pane_left && s.x >= pane_left;
                    let overlap = r.x < s.right() - 0.5 && s.x < r.right() - 0.5;
                    assert!(!(same_line && overlap), "{w}x{h} {day:?} {tab:?}: {t} {r:?} runs into {u} {s:?}");
                }
            }
            assert!(p.hits.iter().all(|(r, _)| r.x >= 0.0 && r.right() <= w + 0.5 && r.y >= 0.0 && r.bottom() <= h + 0.5));
        }
    }
}

/// The answer with its latest day made of `n` battles a quarter of an hour apart from 15:00: the rooms lean every way,
/// every seventh battle has no WG偏心率, and every third is lost.
pub(crate) fn long_day(n: usize) -> Got {
    let mut got = answer();
    let card = got.answer.summary.days.values_mut().next_back().unwrap();
    let like = card.rows.iter().find(|r| recent::openable(r)).unwrap().clone();
    let wo = [0.28, 0.62, 0.5, 0.41, 0.74, 0.12, 0.57, 0.33, 0.91];
    let at = |i: usize| (15 + i / 4, 15 * (i % 4));
    card.rows = (0..n).map(|i| recent::Brief { id: format!("20261211_{:02}{:02}00", at(i).0, at(i).1), t: format!("{:02}:{:02}", at(i).0, at(i).1), wo: (i % 7 != 6).then_some(wo[i % 9]), win: u8::from(i % 3 != 1), ..like.clone() }).collect();
    card.wo_n = card.rows.iter().filter(|r| r.wo.is_some()).count() as u32;
    got
}

#[test]
fn a_day_is_two_rows_of_tiles_read_from_the_oldest_battle() {
    for (n, w, lines) in [(11, 840.0, 1), (33, 840.0, 2), (33, 480.0, 3), (1, 840.0, 1)] {
        let got = long_day(n);
        let latest = Some(Day::of(got.answer.summary.days.keys().last().unwrap()));
        let rows = &got.answer.summary.days.values().last().unwrap().rows;
        let p = super::page(&Model::default(), &lists(&got, &[]), &View { tab: Tab::Stats, stats: Stats { day: latest, shown: latest, ..Default::default() }, size: (w, 3000.0), ..view() }, &Flat);
        let (t, b) = (texts(&p), boxes(&p));
        // the table's narrow column head is 分房 as well
        let head = usize::from(t.contains(&"评价"));
        assert_eq!(["分房", "结果"].map(|s| t.iter().filter(|x| **x == s).count()), [lines + head, lines], "{n} at {w}");
        // a column a battle, in time order from the left, a later line under an earlier one
        let cols: Vec<(Rect, Id)> = p.hits.iter().filter_map(|(r, h)| if let Hit::Pick(id) = h { Some((*r, *id)) } else { None }).collect();
        // `boxes` puts a text's top at the middle of its line
        let inside = |r: &Rect| cols.iter().find(|c| c.0.y <= r.y && r.y <= c.0.bottom() && c.0.x <= r.x + r.w / 2.0 && r.x + r.w / 2.0 <= c.0.right());
        let count = |s: &str| b.iter().filter(|(text, r)| text == s && inside(r).is_some()).count();
        assert_eq!(cols.iter().map(|c| c.1).collect::<Vec<_>>(), rows.iter().map(|r| Id::of(&r.id)).collect::<Vec<_>>());
        assert!(cols.windows(2).all(|c| if c[1].0.y == c[0].0.y { c[1].0.x >= c[0].0.right() - 0.01 } else { c[1].0.y > c[0].0.bottom() && c[1].0.x < c[0].0.x }), "{n} at {w}");
        assert!(cols.iter().all(|c| f64::from(c.0.w) >= recent::TILE_MIN && c.0.right() <= w - 26.0));
        // each has its room, its result and, where the result went against the room, the word for that
        for s in ["−44", "+24", "0", "–"] {
            assert_eq!(count(s), rows.iter().filter(|r| recent::wind_text(r.wo) == s).count(), "{s}: {n} at {w}");
        }
        for s in ["翻盘", "翻车"] {
            assert_eq!(count(s), rows.iter().filter(|r| recent::upset(r) == Some(s)).count(), "{s}: {n} at {w}");
        }
        // no number runs out of its tile, and the two ends of the time axis do not meet
        assert!(b.iter().filter_map(|(_, r)| Some((r, inside(r)?))).all(|(r, c)| c.0.x <= r.x && r.right() <= c.0.right()), "{n} at {w}");
        let end = |s: &str| b.iter().find(|(text, _)| text.contains(s)).unwrap().1;
        assert!(end("最早").right() < end("最新").x && t.contains(&"15:00 最早") && t.contains(&format!("最新 {}", rows[n - 1].t).as_str()), "{n} at {w}");
    }
}

#[test]
fn unfolding_a_table_moves_no_column() {
    let latest = Some(Day::of(answer().answer.summary.days.keys().last().unwrap()));
    let xs = |open: bool| {
        let p = stats_at(840.0, 3000.0, Stats { day: latest, shown: latest, open: [open; 2], ..Default::default() }, Tab::Stats);
        let mut v: Vec<(String, i32)> = boxes(&p).into_iter().filter(|(_, r)| r.x >= SIDE).map(|(t, r)| (t, (r.x * 10.0).round() as i32)).collect();
        v.sort();
        v.dedup();
        v
    };
    let (folded, open) = (xs(false), xs(true));
    // every text of the folded page is where it is once unfolded
    let moved: Vec<_> = folded.iter().filter(|f| !f.0.starts_with("展开全部") && !open.contains(f)).collect();
    assert!(moved.is_empty(), "{moved:?}");
}

#[test]
fn a_folded_table_shows_half_a_row_and_scrolls() {
    let latest = Some(Day::of(answer().answer.summary.days.keys().last().unwrap()));
    let p = stats_at(840.0, 3000.0, Stats { day: latest, shown: latest, ..Default::default() }, Tab::Stats);
    let (rows, ships) = (p.rows.unwrap(), p.ships.unwrap());
    assert_eq!((rows.area.h, ships.area.h), (234.0, 187.0));
    assert!(rows.content > rows.area.h && ships.content > ships.area.h);
    let p = stats_at(720.0, 440.0, Stats { day: latest, shown: latest, ..Default::default() }, Tab::Stats);
    assert_eq!((p.rows.unwrap().area.h, p.ships.unwrap().area.h), (126.0, 119.0));
    let open = stats_at(840.0, 3000.0, Stats { day: latest, shown: latest, open: [true; 2], ..Default::default() }, Tab::Stats);
    assert!(open.rows.is_none() && open.ships.is_none() && texts(&open).iter().filter(|t| **t == "收起 ▴").count() == 4);
}

#[test]
fn the_stats_page_keeps_the_window_at_one_height() {
    let latest = Some(Day::of(answer().answer.summary.days.keys().last().unwrap()));
    // folded or unfolded, a day or the total: the window stays, the page scrolls
    for (day, open) in [(None, false), (latest, false), (latest, true)] {
        let p = stats_at(840.0, PAGE_H, Stats { day, shown: day, open: [open; 2], ..Default::default() }, Tab::Stats);
        assert_eq!(p.wanted, PAGE_H);
        assert!(p.pane.unwrap().content + NAV > PAGE_H);
    }
    // little to show: still the fixed height
    let empty = Got { answer: recent::Answer::default(), down: false };
    let p = super::page(&Model::default(), &lists(&empty, &[]), &View { tab: Tab::Stats, size: (840.0, 440.0), ..view() }, &Flat);
    assert_eq!(p.wanted, PAGE_H);
}

#[test]
fn the_history_sets_its_three_chances_apart() {
    for w in [720.0, 800.0, 840.0, 1000.0, 1100.0] {
        let p = stats_at(w, 440.0, Stats::default(), Tab::History);
        let text = |t: &str| p.scene.items.iter().find_map(|i| if let Kind::Text { text, x, align, .. } = &i.kind { (text == t).then_some((*x, *align)) } else { None });
        let head = |c| text(recent::head(c, f64::from(w - SIDE - 26.0))).unwrap().0;
        // the band: the card's white, then the band, both as tall
        let fills: Vec<Rect> = p.scene.items.iter().filter_map(|i| if let Kind::Fill { rect, .. } = &i.kind { Some(*rect) } else { None }).collect();
        let band = fills.iter().find(|r| r.h > 100.0 && r.right() > head(recent::Col::P5) && r.x > SIDE + 100.0).unwrap();
        // the heads of the three end inside it, 伤害 right of it, and the day's count left of it
        for c in [recent::Col::Wo, recent::Col::Margin, recent::Col::P5] {
            assert!(band.x < head(c) && head(c) < band.right(), "{w}");
        }
        assert!(text("伤害").is_none_or(|t| t.0 > band.right() + 20.0), "{w}");
        let counts = p.scene.items.iter().find_map(|i| if let Kind::Text { text, x, .. } = &i.kind { text.contains(" 场 · ").then_some(*x) } else { None }).unwrap();
        assert!(counts < band.x, "{w}");
    }
}

#[test]
fn audit_u18_7_a_logged_battle_without_its_result_is_not_a_loss() {
    // 2026-12-18: a Lesta battle left before the results screen showed as 负 though it was won
    let got = answer();
    let base = logged(&got)[0].clone();
    use crate::battle::Outcome;
    let history: Vec<_> = [None, Some(Outcome::Draw), Some(Outcome::Win), Some(Outcome::Loss)]
        .into_iter()
        .enumerate()
        .map(|(i, result)| {
            let mut p = base.clone();
            p.id = format!("20261212_04150{i}");
            p.battle.date_time = format!("12.12.2026 04:15:0{i}");
            p.result = result;
            p
        })
        .collect();
    let d = lists(&got, &history);
    let shown: std::collections::HashMap<String, &str> = history::hist_rows(&d).iter().flat_map(|(_, es)| es).map(|e| (e.brief.id.clone(), recent::result(&e.brief))).collect();
    for (i, want) in ["–", "平", "胜", "负"].into_iter().enumerate() {
        assert_eq!(shown[&format!("20261212_04150{i}")], want);
    }
    let colour = |i: usize| recent::result_color(&history::hist_rows(&d).iter().flat_map(|(_, es)| es).find(|e| e.brief.id == format!("20261212_04150{i}")).unwrap().brief);
    assert!(colour(0) != recent::LOSS_RED && colour(1) != recent::LOSS_RED);
}

#[test]
fn settlement_replay_id_opens_one_log() {
    let mut got = answer();
    let mut row = got.answer.battles.values().next().unwrap().clone();
    row.id = "20261211_161000".into();
    row.day = "2026-12-11".into();
    row.mode = "pvp".into();
    row.damage = 92352.0;
    row.rank = 2;
    row.v = "win".into();
    got.answer.battles.clear();
    got.answer.battles.insert(row.id.clone(), row);
    let log = "20261211_161001";
    let history: Vec<Past> = serde_json::from_value(serde_json::json!([{
        "id": log, "replay_id": "20261211_161000", "battle": serde_json::from_str::<serde_json::Value>(BATTLE).unwrap(), "result":"win"
    }])).unwrap();
    let d = lists(&got, &history);
    let rows = history::hist_rows(&d);
    assert_eq!(rows.iter().map(|(_, rows)| rows.len()).sum::<usize>(), 1);
    let b = &rows[0].1[0];
    assert!(b.logged && b.brief.damage == 92352.0 && b.brief.rank == 2);
    let p = super::page(&Model::default(), &d, &View { tab: Tab::History, ..view() }, &Flat);
    assert!(p.hits.iter().any(|h| h.1 == Hit::Open(Id::of(log))));
    assert!(!texts(&p).contains(&"对局破损"));
}

#[test]
fn settlement_recovery_shows_only_known_numbers() {
    let got = answer();
    let mut battle = serde_json::from_str::<serde_json::Value>(BATTLE).unwrap();
    battle["date_time"] = "12.12.2026 04:15:00".into();
    battle["mode"] = "pvp".into();
    let history: Vec<Past> = serde_json::from_value(serde_json::json!([{
        "id":"20261212_041500", "battle":battle, "result":"win", "duration":null,
        "recovery":{"damage":92352, "kills":2, "alive":true, "killer_weapon":0, "credits":123456, "achievements":[[56,1]], "pre":0.64, "p5":0.77, "without":0.56, "with":0.65}
    }])).unwrap();
    let d = lists(&got, &history);
    let rows = history::hist_rows(&d);
    let row = &rows[0].1[0];
    assert_eq!(recent::result(&row.brief), "胜");
    assert_eq!(row.brief.damage, 92352.0);
    assert_eq!(row.brief.kills, 2);
    assert_eq!((row.brief.margin, row.brief.p5, row.brief.wo, row.brief.with), (Some(0.64), Some(0.77), Some(0.56), Some(0.65)));
    assert!(recent::battle_tip(&row.brief, "船").pairs.iter().any(|(key, value)| key == "队内经验" && value == "–"));
    let p = super::page(&Model::default(), &d, &View { tab: Tab::History, ..view() }, &Flat);
    assert!(texts(&p).contains(&"92 352") && !texts(&p).contains(&" 0"));
    let yellow = |p: &Page| p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == parts::RECOVERY));
    assert!(yellow(&p));
    assert_eq!(texts(&p).iter().filter(|&&t| t == "对局破损").count(), 1);
    let empty = Got { answer: recent::Answer::default(), down: false };
    let alone = super::page(&Model::default(), &lists(&empty, &history), &View { tab: Tab::History, ..view() }, &Flat);
    assert!(yellow(&alone) && texts(&alone).contains(&"92 352"));
    assert!(alone.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261212_041500"))));
    let day = Some(Day::of("2026-12-11"));
    let stats = Stats { day, shown: day, ..Default::default() };
    let stats_page = super::page(&Model::default(), &d, &View { tab: Tab::Stats, size: (1060.0, 3000.0), stats, ..view() }, &Flat);
    assert!(yellow(&stats_page));
    assert!(texts(&stats_page).contains(&"对局破损"));
    assert!(stats_page.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261212_041500"))));
    let detail = super::page(&Model::of_past(&history[0]), &d, &View { tab: Tab::Focus, ..view() }, &Flat);
    assert!(texts(&detail).contains(&"因提前关闭游戏，对局数据不完整"));
    assert!(texts(&detail).iter().any(|t| t.contains("123 456")));
}

#[test]
fn the_history_lists_every_battle_by_day() {
    let got = answer();
    let mut history = logged(&got);
    // one the app logged that /recent does not know: it still opens
    let mut extra = history[0].clone();
    extra.id = "20261212_041500".into();
    extra.battle.date_time = "12.12.2026 04:15:00".into();
    history.insert(0, extra);
    let d = lists(&got, &history);
    let days = history::hist_rows(&d);
    assert_eq!(days.iter().map(|d| d.1.len()).sum::<usize>(), got.answer.battles.len() + 1);
    assert_eq!(days[0].1[0].brief.id, "20261212_041500");
    assert!(days[0].1[0].logged && days[0].1[0].brief.v.is_empty() && days[0].0 == "2026-12-11");
    let p = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (840.0, 700.0), ..view() }, &Flat);
    assert!(p.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261212_041500"))));
    assert!(p.hits.iter().any(|h| matches!(h.1, Hit::DayLink(_))));
    // battles the app did not log cannot be opened
    let nolog = got.answer.battles.values().find(|b| !recent::openable(b)).unwrap();
    let p = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (840.0, 700.0), list: down(1e5), ..view() }, &Flat);
    assert!(!p.hits.iter().any(|h| h.1 == Hit::Open(Id::of(&nolog.id))));
    // the list scrolls in its own region, the day at its top keeps its heading
    // it reaches down to the pane's bottom margin, however tall the window, and the pane itself does not scroll
    assert_eq!((p.list.unwrap().area.bottom(), p.pane.is_none()), (700.0 - 22.0, true));
    let tall = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (840.0, 1000.0), ..view() }, &Flat);
    assert_eq!((tall.list.unwrap().area.bottom(), tall.pane.is_none()), (1000.0 - 22.0, true));
    // a lower window is grown to the list's 489 (the page asks for it), a screen too low for that fits it
    let short = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (1060.0, 600.0), ..view() }, &Flat);
    assert_eq!((short.list.unwrap().area.h, short.wanted > 600.0), (489.0, true));
    let low = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (840.0, 400.0), ..view() }, &Flat);
    assert_eq!(low.list.unwrap().area.bottom(), 400.0 - 22.0);
    assert!(texts(&p).iter().any(|t| t.starts_with("12-10")));
}

#[test]
fn an_opened_battle_says_why_first() {
    let got = answer();
    let b = got.answer.battles.values().find(|b| recent::openable(b) && b.v == "feast").unwrap().clone();
    let m = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(900.0))), brief: Some(b), ..Default::default() };
    let history = logged(&got);
    let v = View { tab: Tab::Focus, from: Tab::Stats, size: (840.0, 900.0), ..view() };
    let p = super::page(&m, &lists(&got, &history), &v, &Flat);
    let t = texts(&p);
    assert!(["← 战绩", "吃肉局", "伤害", "击杀", "历史"].iter().all(|w| t.contains(w)) && !t.contains(&"战绩"), "{t:?}");
    // whom to fear is of no use once it is over (user, 2026-12-13: "这里就不显示小心了")
    assert!(!t.contains(&"硬茬") && !t.contains(&"突破口") && !t.contains(&"赛后复盘"));
}

/// What the server tells of a finished battle, here of the sample battle's first ally and first enemy.
pub(crate) fn told() -> crate::review::Review {
    let b = fixture();
    let (a, e) = (b.allies.players[0].account_id.clone().unwrap(), b.enemies.players[0].account_id.clone().unwrap());
    let text = r#"{"result":"win","settled":true,"decided":2,"against":0,
        "stages":[{"from":0,"to":420,"p0":0.64,"p1":0.09,"lost":[4,2]},{"from":420,"to":780,"p0":0.09,"p1":0.42,"lost":[3,5]},{"from":780,"to":1200,"p0":0.42,"p1":0.78,"lost":[3,4]}],
        "classes":[{"kind":"Cruiser","damage":[20651,144750],"alive":[650,1012],"won":false},{"kind":"Destroyer","damage":[9,9],"alive":[9,9],"won":null}],
        "sunk":{"sec":300,"before":0.5,"low":0.3},
        "delivered":{"ours":[3,3],"theirs":[2,3],"wasted":[E,false,0.75]},
        "own":{"damage":[197404,109911],"xp":[1694,1200],"hit":[0.38,0.3],"life":[1200,700]},
        "moments":[{"kind":"spot","sec":null,"account":A,"ally":true,"value":100386,"span":null,"zone":null},{"kind":"zone","sec":200,"account":null,"ally":false,"value":120,"span":200,"zone":1},
                   {"kind":"streak","sec":742,"account":E,"ally":false,"value":3,"span":240,"zone":null},{"kind":"new","sec":1,"account":A,"ally":true,"value":1,"span":null,"zone":null}],
        "best":[{"account":A,"ally":true,"damage":85310,"xp":1340,"ratio":1.56,"band":5}],"blamed":[{"account":E,"ally":false,"damage":5900,"xp":142,"ratio":0.2,"band":0}],
        "awards":{"mood":"comeback","peak":0.78,"spotting":82000,"facts":[{"Rank":2},{"Spot":82000.0},{"Kills":2.0}],"mvp":[{"account":A,"ally":true,"won":true,"xp":2071,"damage":149000,"kills":3,"spotting":41000,"ratio":1.72,"pull":2,"next":null},
                                                       {"account":F,"ally":false,"won":false,"xp":1583,"damage":67000,"kills":2,"spotting":94000,"ratio":null,"pull":null,"next":[E,1210]}],
                  "given":[{"kind":"torpedoed","account":E,"ally":false,"figures":[9,84200],"next":[A,8]},{"kind":"fires","account":A,"ally":true,"figures":[14,61000],"next":null},{"kind":"new","account":A,"ally":true,"figures":[],"next":null}]}}"#;
    let f = b.enemies.players[1..].iter().find_map(|p| p.account_id.clone()).unwrap();
    serde_json::from_str(&text.replace('A', &a).replace('E', &e).replace('F', &f)).unwrap()
}

/// The same with three pennants, the players and ships of different lengths.
pub(crate) fn podium() -> crate::review::Review {
    let b = fixture();
    let id = |p: &Player| p.account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let known = |t: &Team| t.players.iter().filter(|p| p.account_id.is_some()).map(id).collect::<Vec<_>>();
    let (ours, theirs) = (known(&b.allies), known(&b.enemies));
    let mut r = told();
    let a = r.awards.as_mut().unwrap();
    (a.mvp[0].account, a.mvp[1].account, a.mvp[1].ratio, a.mvp[1].pull) = (ours[4], theirs[3], Some(1.6), Some(4));
    let mut burst = a.given[1].clone();
    (burst.kind, burst.account, burst.figures, burst.next) = ("burst".into(), ours[2], vec![0.86, 71_000.0, 1.0], Some((theirs[1], 0.62)));
    (a.given[0].account, a.given[0].next) = (theirs[5], Some((ours[1], 8.0)));
    a.given[2] = burst;
    let mut other = r.blamed[0].clone();
    (other.account, other.ally) = (ours[5], true);
    r.blamed.push(other);
    r
}

/// The same with `n` awards, up to the six the core gives (`awards::MOST`).
pub(crate) fn podium_of(n: usize) -> crate::review::Review {
    let b = fixture();
    let mut r = podium();
    let given = &mut r.awards.as_mut().unwrap().given;
    let free = b.allies.players.iter().chain(&b.enemies.players).filter_map(|p| p.account_id.as_ref()?.parse::<i64>().ok()).filter(|a| given.iter().all(|g| g.account != *a)).collect::<Vec<_>>();
    for ((kind, figures), account) in [("tank", vec![2.4e6, 31_000.0, 77.0]), ("miss", vec![0.05, 100.0, 5.0]), ("spotter", vec![231_000.0])].into_iter().zip(free) {
        given.push(crate::review::Award { kind: kind.into(), account, figures, next: None });
    }
    given.truncate(n);
    r
}

#[test]
fn the_podium_turns_from_one_look_to_the_other() {
    let count = |p: &Page| [false, true].map(|m| p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Image { image: Picture::Pennant, .. } if !m) || matches!(i.kind, Kind::Image { image: Picture::Medal(_), .. } if m)).count());
    for (n, medals) in [(1, true), (3, false), (3, true), (6, false), (6, true)] {
        let m = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), review: Some(podium_of(n)), ..Default::default() };
        let at = |medals: bool, podium: f32| {
            let v = View { tab: Tab::Focus, size: (840.0, 3000.0), prefs: Prefs { podium: true, medals, ..view().prefs }, fx: Fx { podium, ..Fx::default() }, ..view() };
            super::page(&m, &Lists::default(), &v, &Flat)
        };
        // what stands under it: the curtain or the cabinet ends where the page goes on
        let end = |p: &Page| p.scene.items.iter().filter_map(|i| if let Kind::Text { text, y, .. } = &i.kind { (text == "赛后复盘").then_some(*y) } else { None }).next().unwrap();
        let (from, to) = (at(!medals, f32::INFINITY), at(medals, f32::INFINITY));
        // it starts from the other look as it was, has both on the way, and ends as if it had always been this one
        let (first, mid, done) = (at(medals, 0.0), at(medals, 0.3), at(medals, anim::PODIUM_D));
        assert_eq!(end(&first), end(&from), "{n} {medals}");
        assert!(end(&mid) > end(&from).min(end(&to)) && end(&mid) < end(&from).max(end(&to)), "{n} {medals}");
        assert_eq!(count(&first), [n, n]);
        assert_eq!((done.scene == to.scene, done.hits == to.hits), (true, true), "{n} {medals}");
        // nothing is still moving when the frames stop, and what is pushed is popped
        let last = at(medals, anim::PODIUM_D - 0.001);
        let moved = last.scene.items.iter().filter_map(|i| if let Kind::PushGroup { dy, opacity, .. } = i.kind { Some((dy, opacity)) } else { None });
        assert!(moved.into_iter().all(|(dy, o)| dy.abs() < 0.1 && o > 0.99), "{n} {medals}");
        for p in [&first, &mid, &last] {
            let of = |f: fn(&Kind<Style>) -> bool| p.scene.items.iter().filter(|i| f(&i.kind)).count();
            assert_eq!(of(|k| matches!(k, Kind::PushGroup { .. })), of(|k| matches!(k, Kind::PopGroup)));
            assert_eq!(of(|k| matches!(k, Kind::PushClip { .. })), of(|k| matches!(k, Kind::PopClip)));
        }
    }
    assert!(Fx { podium: 1.2, ..Fx::default() }.moving() && !Fx { podium: anim::PODIUM_D, ..Fx::default() }.moving());
}

#[test]
fn one_to_six_awards_hang_in_rows_that_fit_the_window() {
    for (lang, medals) in [(Lang::Zh, false), (Lang::Tw, false), (Lang::Zh, true)] {
        for w in [480.0, 720.0, 840.0, 1000.0, 1400.0] {
            for n in 1..=6 {
                let m = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), review: Some(podium_of(n)), ..Default::default() };
                let v = View { tab: Tab::Focus, size: (w, 3000.0), prefs: Prefs { lang, podium: true, medals, ..view().prefs }, ..view() };
                let p = super::page(&m, &Lists::default(), &v, &Flat);
                crate::lang::set(Lang::Zh);
                let hung: Vec<Rect> = p.scene.items.iter().filter_map(|i| match i.kind {
                    Kind::Image { image: Picture::Pennant | Picture::Medal(_), rect, .. } => Some(rect),
                    _ => None,
                }).collect();
                assert_eq!((hung.len(), p.tips.iter().filter(|t| t.1 == "award").count()), (n, n), "{n} at {w}");
                for (i, a) in hung.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.x + a.w <= w, "{n} at {w}: {a:?}");
                    assert!(hung[..i].iter().all(|b| a.x + a.w <= b.x + 0.1 || b.x + b.w <= a.x + 0.1 || a.y + a.h <= b.y || b.y + b.h <= a.y), "{n} at {w}: {hung:?}");
                }
                let lines: std::collections::BTreeSet<i32> = hung.iter().map(|r| (r.y + r.h).round() as i32).collect();
                assert_eq!(lines.len(), match n { 1..=3 => 1, 4 if w >= 1000.0 => 1, _ => 2 }, "{n} at {w}");
                // the first award, the rarest, is the largest of three and hangs in the middle
                if !medals && n >= 3 && n != 4 {
                    assert!(hung[1].x < hung[0].x && hung[0].x < hung[2].x && hung[0].w > hung[1].w, "{n} at {w}: {hung:?}");
                }
            }
        }
    }
}

/// 军团战 stands first under 转折: the three mistakes before the rest, each kind the costliest to its own side first, and
/// at the right what each moved our chance by.
fn marked() -> crate::review::Clan {
    let b = fixture();
    let (a, e) = (b.allies.players[0].account_id.clone().unwrap(), b.enemies.players[0].account_id.clone().unwrap());
    let rows = r#"{"rows":[
        {"account":A,"own":true,"marks":[{"kind":"hurt","at":300,"secs":25,"share":0.5,"n":2,"cost":-0.2},{"kind":"torpedoed","share":0.31,"n":2,"cost":-0.04},{"kind":"early","at":412,"dealt":0.35,"sunk":true}]},
        {"account":E,"own":false,"marks":[{"kind":"focused","at":120,"secs":30,"share":0.62,"n":3,"sunk":true,"cost":-0.11},{"kind":"fired","n":180,"hit":0.25,"share":0.3,"dealt":21000,"own_ship":true},
                                          {"kind":"ap","at":500,"secs":12,"share":0.4,"cost":null},{"kind":"new"}]}]}"#;
    serde_json::from_str(&rows.replace('A', &a).replace('E', &e)).unwrap()
}

#[test]
fn a_clan_battle_tells_its_mistakes_first_and_what_each_moved() {
    let m = Model { battle: Some(Battle { mode: "clan".into(), ..fixture() }), past: Some((Some(Outcome::Win), Some(1200.0))), review: Some(crate::review::Review { clan: Some(marked()), ..told() }), ..Default::default() };
    let (got, v) = (answer(), View { tab: Tab::Focus, from: Tab::Stats, size: (840.0, 2000.0), ..view() });
    let p = super::page(&m, &lists(&got, &logged(&got)), &v, &Flat);
    let t = texts(&p);
    // the last of them is cut short at this width
    let at = |w: &str| t.iter().position(|x| x.contains(w)).unwrap_or_else(|| panic!("{w} in {t:?}"));
    let order = ["军团战", "30秒被3条船打掉62%血，沉了", "吃了2颗雷，掉31%血", "12秒吃穿甲弹掉40%血", "25秒被2条船打掉50%血", "沉前打掉对面0.35条船的血", "主炮180发命中25%，分均伤害仅", "赛后复盘"];
    assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])), "{t:?}");
    // their destroyer focused down is ours to gain, our own mistakes are ours to lose; unpriced, the health or the damage
    assert!(["被集火", "+11", "吃雷", "−4", "吃AP", "40%", "血量骤降", "−20", "沉得太早", "6:52", "输出偏低", "2.1万", "2:00", "全场"].iter().all(|w| t.contains(w)), "{t:?}");
    assert!(p.tips.iter().any(|tip| tip.1 == "clan_marks"));
}

fn portrait() -> crate::review::Portrait {
    serde_json::from_str(r#"{"losses":31,"lost_in":[10,13,8],"turned":[["3530471152",3,1],["3552524080",7,2]],"maps":[["34_OC_islands",40,19],["45_Zigzag",30,15]]}"#).unwrap()
}

#[test]
fn the_stats_page_ends_with_the_portrait_of_all_records() {
    let (mut got, v) = (answer(), View { tab: Tab::Stats, size: (840.0, 3000.0), ..view() });
    let history = logged(&got);
    let said = |got: &Got, v: &View| texts(&super::page(&Model::default(), &lists(got, &history), v, &Flat)).iter().map(|t| t.to_string()).collect::<Vec<_>>();
    // nothing to say yet: no card
    assert!(!said(&got, &v).contains(&"长期画像".to_string()));
    got.answer.portrait = portrait();
    let t = said(&got, &v);
    assert!(["长期画像", "输局最常输在中盘", "有记录的 31 场输局：开局 10 · 中盘 13 · 收官 8", "42%", "33%", "岛屿 赢得最少", "48%"].iter().all(|w| t.contains(&w.to_string())), "{t:?}");
    assert!(t.iter().any(|w| w.starts_with("逆风局 ") && w.ends_with(" 最能翻")) && t.iter().any(|w| w.contains(" 3局赢1 · ") && w.ends_with(" 7局赢2")), "{t:?}");
    assert!(t.iter().position(|w| w == "单船数据") < t.iter().position(|w| w == "长期画像"));
    // it is of all the records: not under one day
    let day = Day::of(got.answer.summary.days.keys().last().unwrap());
    let t = said(&got, &View { stats: Stats { day: Some(day), shown: Some(day), ..Default::default() }, ..v });
    assert!(!t.contains(&"长期画像".to_string()));
    // too few lost battles say nothing of where they are lost
    got.answer.portrait = crate::review::Portrait { losses: 4, lost_in: [4, 0, 0], ..Default::default() };
    assert!(!said(&got, &v).contains(&"长期画像".to_string()));
}

#[test]
fn a_finished_battle_is_told_from_its_mvps_down_to_its_swings() {
    let got = answer();
    let brief = got.answer.battles.values().find(|b| recent::openable(b) && b.v == "feast").unwrap().clone();
    let mut m = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), brief: Some(brief), review: Some(told()), ..Default::default() };
    m.swings = serde_json::from_str(r#"[{"to":197,"p0":0.51,"p1":0.41,"causes":[],"score":[]}]"#).unwrap();
    let history = logged(&got);
    let base = View { tab: Tab::Focus, from: Tab::Stats, size: (840.0, 2000.0), ..view() };
    let shut = View { prefs: Prefs { podium: false, ..base.prefs }, ..base };
    let v = View { prefs: Prefs { podium: true, medals: false, ..shut.prefs }, ..shut };
    let p = super::page(&m, &lists(&got, &history), &v, &Flat);
    let t = texts(&p);
    let at = |w: &str| t.iter().position(|x| *x == w).unwrap_or_else(|| panic!("{w} in {t:?}"));
    // top to bottom (user, 2026-12-22): the MVPs, the pennants, how the user did, who is to blame, the stages, the swings
    let order = ["胜方 MVP", "败方 MVP", "领奖台", "吃雷仙人", "中雷 9 颗", "点火仙人", "吃肉局", "裸经验队内第 2，侦察伤害 82,000，击沉 2 艘。", "平时 11.0万", "侦察", "8.2万", "击杀", "战犯", "0.2倍", "赛后复盘", "开局", "中盘", "收官", "开局掉了55个点，收官翻回来", "巡洋线输了", "你 5:00 沉没，当时胜率 50%", "我方前3都打到了平时的八成半，敌方前3有2人做到", "拐点", "3:17"];
    assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])), "{t:?}");
    assert!(["2,071", "14.9万 · 沉 3 条", "赛前胜率贡献第 2", "发挥是平时的 1.7倍", "对面极夜这把只打出了平时的 75%", "19.7万", "平时 30%", "平时 11:40", "0.6万 · 142经验", "−55", "+33", "+36", "沉 4 : 2", "64→9%", "−10"].iter().all(|w| t.contains(w)), "{t:?}");
    // the line under the MVPs is one of the jokes, no sum of his figures (user, 2026-12-30)
    let (done, id) = (m.review.as_ref().unwrap(), m.battle.as_ref().and_then(Battle::id).unwrap_or_default());
    assert!(t.contains(&crate::flags::remark(done, done.awards.as_ref().unwrap(), &id).unwrap()), "{t:?}");
    // so is the first line beside his verdict; why he got it is in the tip
    let why = recent::reason(m.brief.as_ref().unwrap());
    assert!(t.contains(&crate::flags::verdict("feast", &id).unwrap()) && !t.contains(&why.as_str()), "{t:?}");
    assert!(p.tips.iter().any(|t| t.1 == "reason"));
    // the pennants tell the moments and who did well; an award this build does not know is left out
    assert!(!t.contains(&"精彩瞬间") && !t.contains(&"超常发挥") && p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Image { image: Picture::Pennant, .. })).count() == 2);
    // with its switch off 领奖台 is shut, and only it: a switch, no looks to pick from (user, 2026-12-23)
    let switches = |p: &Page| [Toggle::Podium, Toggle::Medals].map(|t| p.hits.iter().filter(|h| h.1 == Hit::Toggle(t)).count());
    let off = super::page(&m, &lists(&got, &history), &shut, &Flat);
    assert!(["领奖台", "显示", "战犯"].iter().all(|w| texts(&off).contains(w)) && !["吃雷仙人", "锦旗", "勋章"].iter().any(|w| texts(&off).contains(w)), "{:?}", texts(&off));
    assert_eq!((switches(&off), switches(&p), off.tips.iter().any(|t| t.1 == "award")), ([1, 0], [1, 1], false));
    // the same awards as medals, a remark of their own under each
    let medals = super::page(&m, &lists(&got, &history), &View { prefs: Prefs { medals: true, ..v.prefs }, ..v }, &Flat);
    let hung = |p: &Page| p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Image { image: Picture::Medal(_), .. })).count();
    assert_eq!((hung(&medals), hung(&p), switches(&medals), medals.tips.iter().filter(|t| t.1 == "award").count()), (2, 0, [1, 1], 2));
    let said = |a| crate::flags::quip(a, m.battle.as_ref().and_then(Battle::id).as_deref().unwrap_or_default()).unwrap();
    let given = &m.review.as_ref().unwrap().awards.as_ref().unwrap().given;
    assert!(["吃雷仙人", "中雷 9 颗", "点火仙人", said(&given[0]), said(&given[1])].iter().all(|w| texts(&medals).contains(w)), "{:?}", texts(&medals));
    // the window stops growing and the pane scrolls
    assert_eq!(super::page(&m, &lists(&got, &history), &View { size: (840.0, 440.0), ..v }, &Flat).wanted, super::PAGE_H);

    // what a pennant is for, and by how much
    let (r, _) = p.tips.iter().find(|t| t.1 == "award").unwrap();
    let tip = super::page(&m, &lists(&got, &history), &View { tip: Some((r.x + 5.0, r.y + 5.0)), ..v }, &Flat);
    let runner = format!("{} · 8 颗", m.battle.as_ref().unwrap().allies.players[0].ship_name(true));
    assert!(["全场被鱼雷命中最多", "9 颗", "8.4万", "第二名", runner.as_str()].iter().all(|w| texts(&tip).contains(w)), "{:?}", texts(&tip));

    // a hidden or missing profile's pull is a stand-in's: no rank by it, and his due is an average player's
    for (status, zh, en) in [("hidden", "隐藏 · 发挥是普通玩家的 1.7倍", "Hidden · 1.7x an average player"), ("unavailable", "未找到 · 发挥是普通玩家的 1.7倍", "Not found · 1.7x an average player")] {
        let mut unread = fixture();
        unread.allies.players[0].status = status.into();
        let shown = m.battle.replace(unread);
        for (lang, want) in [(Lang::Zh, zh), (Lang::En, en)] {
            let t = super::page(&m, &lists(&got, &history), &View { prefs: Prefs { lang, ..v.prefs }, size: (1000.0, 2000.0), ..v }, &Flat);
            crate::lang::set(Lang::Zh);
            assert!(texts(&t).contains(&want) && !texts(&t).iter().any(|w| w.contains("胜率贡献第 2")), "{:?}", texts(&t));
        }
        m.battle = shown;
    }

    // the best of the losers is not the one to blame as well, however far below his due he played; and a ship played too
    // little has no usual figures
    let mut r = told();
    r.blamed[0].account = r.awards.as_ref().unwrap().mvp[1].account;
    r.own = None;
    m.review = Some(r);
    let t = super::page(&m, &lists(&got, &history), &v, &Flat);
    assert!(texts(&t).contains(&"败方 MVP") && !texts(&t).contains(&"战犯") && texts(&t).iter().filter(|w| **w == "平时 –").count() == 4, "{:?}", texts(&t));
    // too few battles in the ship on this computer is said as such, in every language, and only beside what is averaged
    // from them (user, 2026-12-29); a line that is only not in yet is not blamed on it
    let short = "本机不足 3 场";
    for (few, want) in [(true, (3, 0)), (false, (0, 3))] {
        let mut r = told();
        r.own = Some(crate::review::Own { damage: Some([254_000.0, 43_000.0]), xp: None, hit: None, life: None, few });
        m.review = Some(r);
        let p = super::page(&m, &lists(&got, &history), &v, &Flat);
        let n = |w: &str| texts(&p).iter().filter(|t| **t == w).count();
        assert_eq!((n(short), n("平时 –")), want, "{:?}", texts(&p));
        assert!(texts(&p).contains(&"平时 4.3万"));
    }
    assert!(TIPS["usual"].contains(short));
    for lang in [Lang::En, Lang::Ja, Lang::Tw] {
        crate::lang::set(lang);
        let (label, tip) = (crate::lang::t(short).into_owned(), crate::lang::t(TIPS["usual"].as_str()).into_owned());
        crate::lang::set(Lang::Zh);
        assert!(label != short && tip != TIPS["usual"] && tip.contains(&label), "{label} | {tip}");
    }
    m.review = Some(told());

    // the pennants are Chinese only, the MVPs are not: another language keeps the moments and who did well
    let en = View { prefs: Prefs { lang: Lang::En, ..v.prefs }, ..v };
    let t = super::page(&m, &lists(&got, &history), &en, &Flat);
    crate::lang::set(Lang::Zh);
    assert!(texts(&t).contains(&"Winners' MVP") && !t.scene.items.iter().any(|i| matches!(i.kind, Kind::Image { image: Picture::Pennant, .. })) && ["moments", "best", "blamed"].iter().all(|k| t.tips.iter().any(|t| t.1 == *k)), "{:?}", texts(&t));

    // a Lesta battle tells little of the others: the figures it has not are left out, and with three kinds of awards at
    // most the moments stay (user, 2026-12-25: "莱服加mvp和那三种奖"); WG's ranked battles are told as the random ones
    let mut r = told();
    let a = r.awards.as_mut().unwrap();
    (a.partial, a.mvp[0].damage, a.mvp[0].spotting, a.mvp[0].ratio) = (true, None, None, None);
    let full = m.review.replace(r);
    let t = super::page(&m, &lists(&got, &history), &v, &Flat);
    let at = |w: &str| texts(&t).iter().position(|x| *x == w).unwrap_or_else(|| panic!("{w} in {:?}", texts(&t)));
    let order = ["胜方 MVP", "沉 3 条", "败方 MVP", "6.7万 · 沉 2 条", "领奖台", "战犯", "精彩瞬间", "赛后复盘"];
    assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])) && !texts(&t).contains(&"超常发挥"), "{:?}", texts(&t));
    let (mvp, _) = t.tips.iter().find(|t| t.1 == "mvp").unwrap();
    let tip = super::page(&m, &lists(&got, &history), &View { tip: Some((mvp.x + 5.0, mvp.y + 5.0)), ..v }, &Flat);
    assert!(texts(&tip).contains(&"裸经验") && !texts(&tip).contains(&"点亮伤害"), "{:?}", texts(&tip));
    m.review = full;
    let shown = m.battle.replace(Battle { mode: "ranked".into(), ..fixture() });
    let ranked = super::page(&m, &lists(&got, &history), &v, &Flat);
    assert!(["胜方 MVP", "败方 MVP", "领奖台", "吃雷仙人"].iter().all(|w| texts(&ranked).contains(w)) && !texts(&ranked).contains(&"精彩瞬间"), "{:?}", texts(&ranked));
    m.battle = shown;

    // a log from before the settlement was kept has the moments and who did well too
    m.review = Some(crate::review::Review { awards: None, ..told() });
    let t = super::page(&m, &lists(&got, &history), &v, &Flat);
    let t = texts(&t);
    let at = |w: &str| t.iter().position(|x| *x == w).unwrap_or_else(|| panic!("{w} in {t:?}"));
    let order = ["吃肉局", "超常发挥", "战犯", "1.6倍", "精彩瞬间", "侦察尖兵", "关键占点", "接连击沉", "赛后复盘"];
    assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])) && !t.contains(&"领奖台") && !t.contains(&"0:01"), "{t:?}");
    assert!(["全场", "10.0万", "拿下B点，之后进账", "120 分", "Player_03 · 4分钟连沉", "3 条", "8.5万 · 1340经验"].iter().all(|w| t.contains(w)), "{t:?}");

    // before the results are in nobody has been judged; and a battle of which nothing could be worked out says nothing
    m.review = Some(crate::review::Review { settled: false, best: Vec::new(), awards: None, ..told() });
    let t = super::page(&m, &lists(&got, &history), &v, &Flat);
    assert!(texts(&t).contains(&"精彩瞬间") && !["超常发挥", "战犯", "等结算"].iter().any(|w| texts(&t).contains(w)));
    for nothing in [Default::default(), crate::review::Review { settled: true, ..Default::default() }] {
        m.review = Some(nothing);
        let t = super::page(&m, &lists(&got, &history), &v, &Flat);
        assert!(!["赛后复盘", "精彩瞬间", "超常发挥"].iter().any(|w| texts(&t).contains(w)));
    }
    // an old log that kept nobody's sinking does not say that nobody sank
    let mut old = told();
    old.stages.iter_mut().for_each(|s| s.lost = None);
    old.awards = None;
    m.review = Some(old);
    let t = super::page(&m, &lists(&got, &history), &v, &Flat);
    assert!(texts(&t).contains(&"13–20分") && !texts(&t).iter().any(|w| w.contains('沉') && !w.contains("沉没") && !w.contains("连沉") && !w.contains("击沉")), "{:?}", texts(&t));
    // the live battle that has just ended is told the same way
    let mut live = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut live);
    let mut end: Frame = serde_json::from_str(include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines().last().unwrap()).unwrap();
    (end.clock, end.live.p) = (end.clock + 1.0, None);
    live.add(end);
    let me: i64 = live.battle.as_ref().unwrap().allies.players.iter().find(|p| p.is_self).unwrap().account_id.as_ref().unwrap().parse().unwrap();
    live.did = vec![PlayerNow { account: me, damage: 81000.0, exact: true, ..Default::default() }];
    // its results are not in yet: what the user did, and that the MVPs wait
    let v = View { size: (840.0, 2000.0), ..view() };
    let t = page(&live, &v);
    assert!(live.ended && ["8.1万", "存活", "MVP", "等结算", "已结束"].iter().all(|w| texts(&t).contains(w)), "{:?}", texts(&t));
    live.review = Some(told());
    let t = page(&live, &v);
    assert!(["胜方 MVP", "领奖台", "赛后复盘", "胜"].iter().all(|w| texts(&t).contains(w)) && !["硬茬", "等结算", "已结束"].iter().any(|w| texts(&t).contains(w)), "{:?}", texts(&t));
}

/// What the core sends of a hidden profile met before.
fn guess(pr: f64) -> crate::battle::Guess {
    crate::battle::Guess { pr, band: Some((702.0, 1549.0)), games: 3 }
}

/// User, 2026-12-24: "让隐藏分还是显示回来参与预计和pr计算吧".
#[test]
fn a_hidden_player_met_before_shows_his_estimate_and_nothing_else() {
    let mut b = fixture();
    b.enemies.players[2].flags.super_boss = true;
    b.enemies.players[2].estimate = Some(guess(1184.0));
    let mut m = Model { battle: Some(b), ..Default::default() };
    let v = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { ape: true, ..Default::default() }, ..view() };
    for width in [1060.0, 480.0] {
        let p = page(&m, &View { size: (width, 900.0), ..v });
        // the other hidden one was never met
        assert_eq!((texts(&p).iter().filter(|s| **s == "约1,180").count(), texts(&p).iter().filter(|s| **s == "隐藏").count()), (1, 1));
        assert_eq!(p.tips.iter().filter(|t| t.1 == "estimate").count(), 1);
    }
    let him = &m.battle.as_ref().unwrap().enemies.players[2];
    assert!(roster::tags_in(&m, him).is_empty() && !roster::is_boss(&m, him));
    let open = page(&m, &View { open: Some((true, 2)), ..v });
    assert!(texts(&open).contains(&"预估 PR 1,180(700–1,550) · 见过 3 局"), "{:?}", texts(&open));
    // his own battles for the user himself: no band
    let own = |games| crate::battle::Guess { pr: 1184.0, band: None, games }.long();
    assert_eq!((own(12), own(0)), ("预估 PR 1,180 · 按自己的 12 局".to_string(), "预估 PR 1,180".to_string()));
    // Once the battle starts, the estimate stays in the details only.
    play(&mut m);
    let p = page(&m, &v);
    assert!(!texts(&p).contains(&"约1,180") && p.tips.iter().all(|t| t.1 != "estimate"));
    let open = page(&m, &View { open: Some((true, 2)), ..v });
    assert!(texts(&open).contains(&"预估 PR 1,180(700–1,550) · 见过 3 局"));
}

#[test]
fn hidden_players_never_show_inferred_stats_or_tags() {
    let mut b = fixture();
    b.enemies.players[2].flags.super_boss = true;
    let m = Model { battle: Some(b), ..Default::default() };
    let player = &m.battle.as_ref().unwrap().enemies.players[2];
    assert!(!roster::is_boss(&m, player));
    assert!(roster::tags_in(&m, player).is_empty());
    let roster = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { ape: true, ..Default::default() }, ..view() };
    for width in [1060.0, 480.0] {
        let p = page(&m, &View { size: (width, 900.0), ..roster });
        assert_eq!(texts(&p).iter().filter(|s| **s == "隐藏").count(), 2);
        assert!(p.tips.iter().all(|tip| tip.1 != "estimate"));
    }
    let open = page(&m, &View { open: Some((true, 2)), ..roster });
    assert!(texts(&open).contains(&"隐藏战绩"));
    assert!(texts(&open).iter().all(|s| !s.contains("预估 PR") && !s.contains("见过 ")));
    assert!(open.tips.iter().all(|tip| tip.1 != "estimate"));
}

#[test]
fn the_layout_file_sets_the_six_figures_and_tolerates_old_and_newer_ones() {
    use crate::view::{Fig, FIGS, Layout};
    // what the layout page writes
    let l: Layout = serde_json::from_str(r#"{"ape": true, "figs": ["Pr", null, "Dealt", "Hp", "Karma", "Score"]}"#).unwrap();
    assert_eq!((l.ape, l.figs), (true, [Some(Fig::Pr), None, Some(Fig::Dealt), Some(Fig::Hp), Some(Fig::Karma), Some(Fig::Score)]));
    // a field from a newer version is an empty slot, not a broken file; a missing one is the default
    let newer: Layout = serde_json::from_str(r#"{"figs": ["Pr", "Recent7", "Win"]}"#).unwrap();
    assert_eq!(newer.figs, [Some(Fig::Pr), None, Some(Fig::Win), None, None, None]);
    assert_eq!(serde_json::from_str::<Layout>("{}").unwrap(), Layout { figs: crate::view::ship_first(), score: Rating::Ship, ..Layout::default() });
    assert_eq!(Layout::default().figs, FIGS);
    // a ui.json from when five was the most still loads, the sixth left empty; ui.json no longer keeps them
    let old: Prefs = serde_json::from_str(r#"{"figs": ["Pr", "Karma", null, null, null], "ape": true}"#).unwrap();
    assert_eq!((old.figs, old.ape), ([Some(Fig::Pr), Some(Fig::Karma), None, None, None, None], true));
    let written = serde_json::to_string(&old).unwrap();
    assert!(!written.contains("figs") && !written.contains("ape"), "{written}");
    // the heads are what was picked: 3 over 3; 界面设置 opens the page
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    for (figs, tip) in [(FIGS, "roster_account"), (crate::view::ship_first(), "roster")] {
        let prefs = Prefs { figs, ..Default::default() };
        let p = page(&m, &View { tab: Tab::Roster, prefs, size: (1060.0, 700.0), ..view() });
        assert!(p.tips.iter().any(|t| t.1 == tip), "{tip}");
    }
    let prefs = Prefs { figs: [Some(Fig::Pr), Some(Fig::Karma), None, None, None, None], ..Default::default() };
    let p = page(&m, &View { tab: Tab::Roster, prefs, size: (1060.0, 700.0), ..view() });
    assert!(texts(&p).contains(&"PR") && texts(&p).contains(&"人品") && !texts(&p).contains(&"船场次"), "{:?}", texts(&p));
    assert!(texts(&p).contains(&"界面设置") && p.hits.iter().any(|h| h.1 == Hit::Figs));
}

#[test]
fn roster_centre_switches_from_pr_to_damage_for_the_whole_team() {
    for ape in [true, false] {
        let v = View { tab: Tab::Roster, prefs: Prefs { ape, score: Rating::Ship, ..Default::default() }, size: (1060.0, 900.0), ..view() };
        let mut b = fixture();
        let player = &mut b.allies.players[1];
        player.score = Some(2347.0);
        let account = player.account_id.as_deref().unwrap().parse().unwrap();
        b.enemies.players[1].score = Some(2143.0);
        let mut m = Model { battle: Some(b), ..Default::default() };
        let before = page(&m, &v);
        assert!(texts(&before).contains(&"2,347") && texts(&before).contains(&"2,143"));

        m.frame = Some(crate::battle::Live { stage: Some(2), ..Default::default() });
        assert!(texts(&page(&m, &v)).contains(&"2,347"));
        m.frame.as_mut().unwrap().stage = Some(0);
        let start = page(&m, &v);
        assert!(texts(&start).contains(&"—") && !texts(&start).contains(&"2,347"));

        m.did.push(PlayerNow { account, exact: true, ..Default::default() });
        for (damage, sunk, ended, expected) in [(0.0, None, false, "0.0w"), (52000.0, Some(300.0), false, "5.2w"), (53000.0, Some(300.0), true, "5.3w")] {
            m.did[0].damage = damage;
            m.did[0].sunk = sunk;
            m.ended = ended;
            let p = page(&m, &v);
            let t = texts(&p);
            assert!(t.contains(&expected) && !t.contains(&"2,347"), "ape={ape}, expected {expected} alone");
            assert!(t.contains(&"—") && !t.contains(&"2,143"), "a missing row must not fall back to PR");
        }
    }
}

#[test]
fn the_battles_figures_are_dashes_before_it_runs_and_numbers_after() {
    use crate::view::Fig;
    let figs = [Some(Fig::Dealt), Some(Fig::LiveXp), Some(Fig::Hp), None, None, None];
    let v = View { tab: Tab::Roster, prefs: Prefs { figs, ..Default::default() }, size: (1060.0, 900.0), ..view() };
    let before = Model { battle: Some(fixture()), ..Default::default() };
    let p = page(&before, &v);
    assert!(texts(&p).contains(&"伤害") && texts(&p).contains(&"局经验") && texts(&p).contains(&"血量"));
    assert!(!texts(&p).iter().any(|t| t.ends_with(['万', 'w'])), "{:?}", texts(&p));
    let mut m = before;
    let account = m.battle.as_ref().unwrap().allies.players[1].account_id.clone().unwrap().parse().unwrap();
    m.did = vec![PlayerNow { account, damage: 52000.0, exact: true, xp: Some(1234.0), band: Some(3), ..Default::default() }];
    let p = page(&m, &v);
    assert!(texts(&p).contains(&"5.2w") && texts(&p).contains(&"1,234"), "{:?}", texts(&p));
}

#[test]
fn the_battle_has_six_figures_of_its_own_and_an_older_file_keeps_the_one_set() {
    use crate::view::{Fig, Layout};
    // user, 2026-12-17: "不能开打前和开打后显示不同的信息吗"
    let l: Layout = serde_json::from_str(r#"{"figs": ["Pr", "Karma"], "figs_live": ["Dealt", "Hp"]}"#).unwrap();
    assert_eq!(l.figs_live, Some([Some(Fig::Dealt), Some(Fig::Hp), None, None, None, None]));
    // a layout.json from before has none, and the battle shows what was picked for before it
    let old: Layout = serde_json::from_str(r#"{"figs": ["Pr", "Karma"]}"#).unwrap();
    assert_eq!(old.figs_live, None);
    let nulled: Layout = serde_json::from_str(r#"{"ape": true, "figs_live": null}"#).unwrap();
    assert_eq!((nulled.ape, nulled.figs_live), (true, None));
    assert!(!serde_json::to_string(&old).unwrap().contains("figs_live"));
    let mut prefs = Prefs { figs: l.figs, figs_live: l.figs_live, ..Default::default() };
    let v = View { tab: Tab::Roster, prefs, size: (1060.0, 900.0), ..view() };
    let before = Model { battle: Some(fixture()), ..Default::default() };
    let t = texts(&page(&before, &v)).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(t.contains(&"PR".into()) && t.contains(&"人品".into()) && !t.contains(&"血量".into()), "{t:?}");
    let mut m = before;
    let account = m.battle.as_ref().unwrap().allies.players[1].account_id.clone().unwrap().parse().unwrap();
    m.did = vec![PlayerNow { account, damage: 52000.0, exact: true, band: Some(3), ..Default::default() }];
    let t = texts(&page(&m, &v)).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(t.contains(&"血量".into()) && t.contains(&"5.2w".into()) && !t.contains(&"人品".into()), "{t:?}");
    prefs.figs_live = None;
    let t = texts(&page(&m, &View { prefs, ..v })).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(t.contains(&"人品".into()) && !t.contains(&"血量".into()), "{t:?}");
}

#[test]
fn the_custom_roster_keeps_two_lines_for_the_key_players_only() {
    let mut b = fixture();
    let p1 = &mut b.allies.players[1];
    p1.is_self = false;
    p1.flags = Flags::default();
    p1.score = Some(1900.0);
    let m = Model { battle: Some(b), ..Default::default() };
    let full = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { ape: true, ..Default::default() }, ..view() };
    let compact = View { prefs: Prefs { ape: false, ..full.prefs }, ..full };
    let rows = |v: &View| page(&m, v).hits.into_iter().filter_map(|(r, h)| matches!(h, Hit::Player(..)).then_some((h, r.h))).collect::<Vec<_>>();
    // the button to the layout page, where the mode is picked, is there on the roster only
    assert!(page(&m, &full).hits.iter().any(|h| h.1 == Hit::Figs));
    assert!(!page(&m, &View { tab: Tab::Focus, ..full }).hits.iter().any(|h| h.1 == Hit::Figs));
    assert!(rows(&full).iter().all(|r| r.1 == 46.0));
    let b = m.battle.as_ref().unwrap();
    let player = |h: Hit| match h {
        Hit::Player(enemy, i) => &if enemy { &b.enemies } else { &b.allies }.players[i],
        _ => unreachable!(),
    };
    let short = rows(&compact);
    assert!(short.iter().any(|r| r.1 == 26.0) && short.iter().any(|r| r.1 == 46.0), "{short:?}");
    let mut high_score_short = 0;
    for (h, height) in short {
        let p = player(h);
        // A reason is also a mark. The score by itself still does not expand a row.
        let reason = opening::Opening::new(b).row(p).and_then(|r| r.label());
        let is_key = p.is_self || !super::roster::tags_in(&m, p).is_empty() || reason.is_some();
        high_score_short += usize::from(!is_key && p.score.is_some_and(|s| s >= 1750.0) && p.overall.is_some());
        assert_eq!(height == 46.0, is_key, "{}", p.name);
    }
    assert!(high_score_short > 0, "the sample has a high-PR unmarked player kept to one line without pulls");
    // with a frame, pull.abs() >= 4.0 expands to two lines even without tags/notes/is_self
    let mut m_pull = Model { battle: Some(b.clone()), ..Default::default() };
    play(&mut m_pull);
    let target_idx = b.allies.players.iter().position(|p| !p.is_self && super::roster::tags_in(&m_pull, p).is_empty() && p.account_id.is_some()).unwrap();
    let target_id: i64 = b.allies.players[target_idx].account_id.as_ref().unwrap().parse().unwrap();
    m_pull.frame.as_mut().unwrap().pulls = vec![radar_core::live::divisions::PlayerPull { account: target_id, points: 4.5 }];
    let with_pull = page(&m_pull, &compact).hits.into_iter().find(|(_, h)| *h == Hit::Player(false, target_idx)).unwrap().0.h;
    assert_eq!(with_pull, 46.0);
}

/// 玩家备注: a noted player wears a sticker over his tier slot and keeps both lines in the 简约 roster; the opened
/// player has his tags to tick, the chip that makes one, and the line of text; one without an account has none of it.
#[test]
fn a_noted_player_wears_a_sticker_and_the_opened_one_can_be_noted() {
    let mut b = fixture();
    b.enemies.players[2].account_id = None;
    let roster = View { tab: Tab::Roster, size: (1060.0, 900.0), ..view() };
    // 自定义 (not 海猴式) is what 简约 was
    let compact = View { prefs: Prefs { ape: false, ..roster.prefs }, ..roster };
    let row = |p: &Page, i: usize| p.hits.iter().find(|h| h.1 == Hit::Player(false, i)).unwrap().0;
    // an ally nothing else makes key: one line in the 简约 roster
    let plain = Model { battle: Some(b.clone()), ..Default::default() };
    let unnoted = super::page(&plain, &Lists::default(), &compact, &Flat);
    let i = (0..b.allies.players.len()).find(|&i| row(&unnoted, i).h == 26.0).expect("the sample has an ally on one line");
    b.allies.players[i].account_id = Some("3001".into());
    let mut notes = radar_core::notes::Notes::default();
    notes.toggle("3001", "x", "海猴", 0);
    notes.make("3001", "x", "打野王", 0);
    for k in 0..7 {
        notes.add("3001", "x", &format!("第{k}条"), &radar_core::notes::Place { map: b.map.clone(), ..Default::default() }, k);
    }
    let m = Model { battle: Some(b), ..Default::default() };
    let d = Lists { notes: Some(&notes), ..Lists::default() };
    let at = |v: &View| super::page(&m, &d, v, &Flat);
    let p = at(&roster);
    assert_eq!(p.tips.iter().filter(|t| t.1 == "note").count(), 1);
    // the sticker sits on the row's top edge, over the tier slot's outer corner
    let (seat, sticker) = (row(&p, i), p.tips.iter().find(|t| t.1 == "note").unwrap().0);
    assert!(sticker.y < seat.y && sticker.bottom() > seat.y && (sticker.x - seat.x - roster::PULL_W).abs() < 6.0, "{sticker:?} {seat:?}");
    // 简约: he keeps two lines now
    assert_eq!(row(&at(&compact), i).h, 46.0);

    let opened = View { open: Some((false, i)), ..roster };
    let open = at(&opened);
    let ticks = open.hits.iter().filter(|h| matches!(h.1, Hit::NoteTag(_))).count();
    assert_eq!(ticks, notes.choices("3001").len());
    assert!([Hit::NoteMake, Hit::NoteAdd, Hit::NoteAll].iter().all(|w| open.hits.iter().any(|h| h.1 == *w)));
    // five of his seven lines, newest first, each to say anew or take away; 展开全部 shows the rest
    let lines = |p: &Page| p.hits.iter().filter(|h| matches!(h.1, Hit::NoteDel(_))).count();
    assert_eq!((lines(&open), open.hits.iter().filter(|h| matches!(h.1, Hit::NoteEdit(_))).count()), (5, 5));
    let all = at(&View { note_all: true, ..opened });
    assert_eq!(lines(&all), 7);
    let content = |v: &View| super::page(&m, &d, &View { size: (1060.0, 200.0), ..*v }, &Flat).pane.unwrap().content;
    assert!(content(&View { note_all: true, ..opened }) > content(&opened) + 40.0);
    // the opened player's panel grows by the notes
    let bare = super::page(&m, &Lists::default(), &View { size: (1060.0, 200.0), ..opened }, &Flat);
    assert!(content(&opened) > bare.pane.unwrap().content + 60.0);
    assert!(!bare.hits.iter().any(|h| matches!(h.1, Hit::NoteTag(_) | Hit::NoteAdd)));
    let nobody = at(&View { open: Some((true, 2)), ..roster });
    assert!(!nobody.hits.iter().any(|h| matches!(h.1, Hit::NoteTag(_) | Hit::NoteMake | Hit::NoteAdd)));
}

/// 帮助: 6 category pills; each category lists its questions and opens the clicked answer inside the card.
#[test]
fn help_lists_the_questions_and_opens_one() {
    let faq = &*super::help::FAQ;
    let cats = &*super::help::CATS;
    assert!(faq.len() >= 2 && faq.iter().all(|qa| !qa.q.is_empty() && !qa.a.is_empty()), "help.json read");
    assert_eq!(cats.len(), 6, "expected 5 help categories and the statement");
    let v = View { tab: Tab::Help, size: (840.0, 3000.0), ..view() };
    let at = |p: &Page, i: usize| p.hits.iter().find(|h| h.1 == Hit::Help(i)).map(|h| h.0);
    let shut = super::page(&Model::default(), &Lists::default(), &v, &Flat);
    assert!((0..cats.len()).all(|c| shut.hits.iter().any(|h| h.1 == Hit::HelpCat(c))));
    assert!(cats[0].items.iter().all(|&i| at(&shut, i).is_some()));
    let mut covered: Vec<usize> = Vec::new();
    for (c, cat) in cats.iter().enumerate() {
        let p = super::page(&Model::default(), &Lists::default(), &View { help_cat: c, ..v }, &Flat);
        for &idx in &cat.items {
            assert!(at(&p, idx).is_some(), "cat {c} missing Hit::Help({idx})");
            covered.push(idx);
        }
    }
    covered.sort_unstable();
    assert_eq!(covered, (0..faq.len()).collect::<Vec<_>>());
    let open = super::page(&Model::default(), &Lists::default(), &View { help: Some(0), ..v }, &Flat);
    let first: String = faq[0].a.chars().filter(|c| *c != '\n').take(4).collect();
    assert!(open.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text.starts_with(&first))), "answer drawn");
    assert!(at(&open, 1).unwrap().y >= at(&shut, 1).unwrap().y + 24.0, "the rows below make room");
}

#[test]
fn the_notebook_lists_everyone_noted_and_opens_one() {
    let mut notes = radar_core::notes::Notes::default();
    notes.toggle("11", "老王", "大佬", 5);
    notes.add("22", "小李", "开局就冲", &radar_core::notes::Place::default(), 9);
    let d = Lists { notes: Some(&notes), contacts: "新贴了 2 人", ..Lists::default() };
    let v = View { tab: Tab::Notebook, size: (1060.0, 1500.0), ..view() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    // 最近 is open (sec 0); the tag section (sec 1) and 未贴标签 (sec 2) are folded by default
    let rows: Vec<Hit> = p.hits.iter().map(|h| h.1).filter(|h| matches!(h, Hit::Book(..))).collect();
    assert_eq!(rows, [Hit::Book(0, 22), Hit::Book(0, 11)], "the last changed first in 最近");
    // someone with no line written takes one line, someone with lines two (user, 2026-12-18: an imported group of
    // 0 条 rows made the page long)
    let high = |hit: Hit| p.hits.iter().find(|h| h.1 == hit).unwrap().0.h;
    assert!(high(Hit::Book(0, 11)) < 40.0 && high(Hit::Book(0, 22)) > 50.0, "{} {}", high(Hit::Book(0, 11)), high(Hit::Book(0, 22)));
    let folds: Vec<Hit> = p.hits.iter().map(|h| h.1).filter(|h| matches!(h, Hit::BookFold(_))).collect();
    assert_eq!(folds, [Hit::BookFold(0), Hit::BookFold(1)]);
    assert!(texts(&p).contains(&"最近") && texts(&p).contains(&"未贴标签"));
    assert!(!p.hits.iter().any(|h| matches!(h.1, Hit::BookDropTag(_) | Hit::BookDropPerson | Hit::NoteAdd)));
    assert!(p.hits.iter().any(|h| h.1 == Hit::Contacts) && p.hits.iter().any(|h| h.1 == Hit::WatchList) && p.hits.iter().any(|h| h.1 == Hit::Tab(Tab::Notebook)));
    assert!(p.tips.iter().any(|(_, k)| *k == "book_watchlist"));
    // opening the tag section shows its rows and 删掉这组; opening 未贴标签 has no 删掉这组
    let both_secs = [Some("大佬".to_string()), None];
    let open_sec = super::page(&Model::default(), &Lists { book_open: &both_secs, ..d }, &v, &Flat);
    assert!(open_sec.hits.iter().any(|h| h.1 == Hit::Book(1, 11)) && open_sec.hits.iter().any(|h| h.1 == Hit::Book(2, 22)));
    assert_eq!(open_sec.hits.iter().filter(|h| matches!(h.1, Hit::BookDropTag(_))).map(|h| h.1).collect::<Vec<_>>(), [Hit::BookDropTag(0)]);
    // opening a person shows his panel and 从小本本删除
    let opened_11 = (BookSec::Recent, 11);
    let opened = super::page(&Model::default(), &Lists { book: Some(&opened_11), ..d }, &v, &Flat);
    let bottom = |p: &Page| p.hits.iter().filter(|h| !matches!(h.1, Hit::Foot(_))).map(|h| h.0.bottom()).fold(0.0, f32::max);
    assert!(opened.hits.iter().any(|h| h.1 == Hit::NoteAdd) && opened.hits.iter().any(|h| h.1 == Hit::BookDropPerson) && bottom(&opened) >= bottom(&p) + 60.0);
    // nobody yet: a line that says how to begin
    let empty = radar_core::notes::Notes::default();
    let none = super::page(&Model::default(), &Lists { notes: Some(&empty), ..Lists::default() }, &v, &Flat);
    assert!(!none.hits.iter().any(|h| matches!(h.1, Hit::Book(..))));
    // the groups read from the game: one chip each and 导入选中的, above the list
    let g = |tag: &str| radar_core::notes::Group { tag: tag.into(), people: vec![("1".into(), String::new())] };
    let found = [g("好友"), g("黑名单"), g("DAlao")];
    let picking = super::page(&Model::default(), &Lists { found: &found, ..d }, &v, &Flat);
    let hits: Vec<Hit> = picking.hits.iter().map(|h| h.1).filter(|h| matches!(h, Hit::Group(_) | Hit::Take)).collect();
    assert_eq!(hits, [Hit::Group(0), Hit::Group(1), Hit::Group(2), Hit::Take]);
    let at = |p: &Page, hit: Hit| p.hits.iter().find(|h| h.1 == hit).unwrap().0.y;
    assert!(at(&picking, Hit::Take) < at(&picking, Hit::Book(0, 22)));
    // WatchList picker with target-tag selector expanded shows MapTag, PickTarget, and PickTargetCustom
    let wl_found = [g("正面"), g("负面")];
    let wl_targets = ["大佬".to_string(), "负面".to_string()];
    let wl_page = super::page(
        &Model::default(),
        &Lists { found: &wl_found, found_targets: &wl_targets, ..d },
        &View { map_open: Some(0), ..v },
        &Flat,
    );
    assert!(wl_page.hits.iter().any(|h| h.1 == Hit::MapTag(0)) && wl_page.hits.iter().any(|h| h.1 == Hit::MapTag(1)));
    assert!(wl_page.hits.iter().any(|h| matches!(h.1, Hit::PickTarget(0, _))) && wl_page.hits.iter().any(|h| h.1 == Hit::PickTargetCustom(0)));
    // the window that asks: only 装 and 不装 answer, the warnings in red
    let asking = super::page(&Model::default(), &Lists { mod_at: r"D:\g\PotatoRadarFriends", ..d }, &View { mod_ask: Some(Ask::Notes), ..v }, &Flat);
    let hits: Vec<Hit> = asking.hits.iter().map(|h| h.1).collect();
    assert_eq!(hits, [Hit::ModYes, Hit::ModNo]);
    let red: Vec<&str> = asking.scene.items.iter().filter_map(|i| match &i.kind { Kind::Text { text, color, .. } if *color == THEM => Some(text.as_str()), _ => None }).collect();
    assert!(red.concat().contains("重启游戏") && red.concat().contains("只读一次"), "{red:?}");
    // the shared confirm window for deleting a group or a person has no red MOD_WARNS
    let drop_tag = super::page(&Model::default(), &Lists { drop_tag: Some("大佬"), ..d }, &View { mod_ask: Some(Ask::DropTag), ..v }, &Flat);
    assert_eq!(drop_tag.hits.iter().map(|h| h.1).collect::<Vec<_>>(), [Hit::ModYes, Hit::ModNo]);
    assert!(texts(&drop_tag).contains(&"删掉标签「大佬」") && texts(&drop_tag).contains(&"删除") && texts(&drop_tag).contains(&"取消"));
    assert!(!drop_tag.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { color, .. } if *color == THEM)));
    let drop_person = super::page(&Model::default(), &d, &View { mod_ask: Some(Ask::DropPerson(11)), ..v }, &Flat);
    assert!(texts(&drop_person).contains(&"从小本本删除 老王") && texts(&drop_person).contains(&"删除"));
    assert!(!drop_person.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { color, .. } if *color == THEM)));
    // a change that could not be saved: told, with nothing to choose
    let unsaved = super::page(&Model::default(), &d, &View { mod_ask: Some(Ask::NotSaved), ..v }, &Flat);
    assert_eq!(unsaved.hits.iter().map(|h| h.1).collect::<Vec<_>>(), [Hit::ModYes]);
    assert!(texts(&unsaved).contains(&"小本本没存上") && texts(&unsaved).contains(&"知道了"));
}

/// Guards the fixed window height (`PAGE_H`) across every tab and verifies it fits 12v12 海猴式 阵容 with no scroll bar.
#[test]
fn every_tab_asks_for_the_same_fixed_height() {
    let mut b = fixture();
    let double = |team: &mut Vec<Player>, prefix: &str| {
        let base = team.clone();
        for (i, mut p) in base.into_iter().enumerate() {
            p.is_self = false;
            p.account_id = Some(format!("{prefix}{i}"));
            p.name = format!("{prefix}_{i}");
            team.push(p);
        }
    };
    double(&mut b.allies.players, "90");
    double(&mut b.enemies.players, "91");
    assert_eq!((b.allies.players.len(), b.enemies.players.len()), (12, 12));
    let m_12 = Model { battle: Some(b), ..Default::default() };
    let ape_fit = super::page(&m_12, &Lists::default(), &View { tab: Tab::Roster, size: (1060.0, PAGE_H), prefs: Prefs { ape: true, ..Default::default() }, ..view() }, &Flat);
    assert!(ape_fit.pane.is_none(), "12v12 海猴式 阵容 must fit in PAGE_H={PAGE_H} without a scroll bar");
    let ape_tight = super::page(&m_12, &Lists::default(), &View { tab: Tab::Roster, size: (1060.0, PAGE_H - 1.0), prefs: Prefs { ape: true, ..Default::default() }, ..view() }, &Flat);
    assert!(ape_tight.pane.is_some(), "PAGE_H={PAGE_H} should be the smallest height without a scroll bar");
    const { assert!(PAGE_H >= 720.0); }

    let mut notes = radar_core::notes::Notes::default();
    for i in 1..=97 {
        notes.toggle(&format!("{}", 10_000 + i), &format!("Friend_{i}"), "好友", i);
    }
    for i in 1..=23 {
        notes.toggle(&format!("{}", 20_000 + i), &format!("Blocked_{i}"), "黑名单", 100 + i);
    }
    notes.add("30001", "Solo", "line", &radar_core::notes::Place::default(), 200);
    let got = answer();
    let history = logged(&got);
    let d_full = Lists { notes: Some(&notes), ..lists(&got, &history) };
    let empty_notes = radar_core::notes::Notes::default();
    let empty_got = Got { answer: recent::Answer::default(), down: false };
    let d_empty = Lists { notes: Some(&empty_notes), ..lists(&empty_got, &[]) };
    let mut m_live = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m_live);
    let m_review = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), review: Some(told()), ..Default::default() };

    let open_friend = [Some("好友".to_string())];
    for (tab, m, d, open) in [
        (Tab::Roster, &m_12, &d_full, false),
        (Tab::Focus, &Model::default(), &d_empty, false),
        (Tab::Focus, &m_live, &d_full, false),
        (Tab::Focus, &m_review, &d_full, false),
        (Tab::Numbers, &m_live, &d_full, false),
        (Tab::History, &Model::default(), &d_full, false),
        (Tab::Stats, &Model::default(), &d_empty, false),
        (Tab::Stats, &Model::default(), &d_full, false),
        (Tab::Settings, &Model::default(), &d_full, false),
        (Tab::Notebook, &Model::default(), &d_empty, false),
        (Tab::Notebook, &Model::default(), &d_full, false),
        (Tab::Notebook, &Model::default(), &d_full, true),
        (Tab::Help, &Model::default(), &d_full, false),
    ] {
        let lists = Lists { book_open: if open { &open_friend } else { &[] }, ..*d };
        let p = super::page(m, &lists, &View { tab, size: (1060.0, 440.0), ..view() }, &Flat);
        assert_eq!(p.wanted, PAGE_H, "{tab:?} open={open}");
    }
    let replay = replayed();
    let p = super::page(&replay.model(), &Lists { playback: Some(&replay), ..d_full }, &View { tab: Tab::Focus, from: Tab::Settings, size: (1060.0, 440.0), ..view() }, &Flat);
    assert_eq!(p.wanted, PAGE_H + playback::STRIP);
}

#[test]
fn a_division_part_is_marked_only_alone_and_a_super_unicum_over_a_unicum() {
    let b = fixture();
    let mut p = b.allies.players[0].clone();
    (p.flags, p.score) = (Flags { division_carried: true, ..Flags::default() }, Some(2200.0));
    p.overall.as_mut().unwrap().solo_win_rate = Some(56.0);
    let account: i64 = p.account_id.clone().unwrap().parse().unwrap();
    // no frame yet: who sails with whom is not known; not rated: no strength tag
    assert!(super::roster::tags_in(&Model::default(), &p).is_empty());
    p.p13 = p13(6);
    let mut m = Model::default();
    play(&mut m);
    use radar_core::live::divisions as div;
    m.frame.as_mut().unwrap().divisions.clear();
    assert_eq!(super::roster::tags_in(&m, &p), ["神佬", "车队组件"]);
    m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts: vec![account, 7], points: 1.0, record: None, kind: div::Kind::Plain, core: None }];
    assert_eq!(super::roster::tags_in(&m, &p), ["神佬"]);
    let star = crate::battle::Player { flags: Flags { super_boss: true, ..Flags::default() }, ..p };
    assert_eq!(super::roster::tags_in(&m, &star), ["超级大佬"]);
}

#[test]
fn divisions_go_together_or_apart_as_picked_whichever_the_rows() {
    use crate::view::Layout;
    use radar_core::live::divisions as div;
    // a layout.json from before has no pick: unpicked defaults to grouped together; one written without a pick keeps none
    let old: Layout = serde_json::from_str(r#"{"ape": true}"#).unwrap();
    assert_eq!(old.group, None);
    assert!(!serde_json::to_string(&Layout::default()).unwrap().contains("group"));
    assert_eq!(serde_json::from_str::<Layout>(r#"{"group": false}"#).unwrap().group, Some(false));
    assert!(Prefs::default().together() && Prefs { ape: false, ..Prefs::default() }.together());
    assert!(!Prefs { ape: true, group: Some(false), ..Prefs::default() }.together());

    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let allies = &m.battle.as_ref().unwrap().allies.players;
    let (a, b) = (allies.len() - 2, allies.len() - 1);
    let id = |i: usize| -> i64 { allies[i].account_id.clone().unwrap().parse().unwrap() };
    let accounts = vec![id(a), id(b)];
    m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts, points: 5.0, record: None, kind: div::Kind::Plain, core: None }];
    // the allies' rows top down
    let order = |v: &View| {
        let mut rows: Vec<(f32, usize)> = page(&m, v).hits.into_iter().filter_map(|(r, h)| match h { Hit::Player(false, i) => Some((r.y, i)), _ => None }).collect();
        rows.sort_by(|x, y| x.0.total_cmp(&y.0));
        rows.into_iter().map(|r| r.1).collect::<Vec<_>>()
    };
    let roster = |ape, group| View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { ape, group, ..Prefs::default() }, ..view() };
    let chips = |v: &View| page(&m, v).tips.iter().filter(|t| t.1 == "division_chip").count();
    let grouped_order: Vec<usize> = [a, b].into_iter().chain((0..allies.len()).filter(|&i| i != a && i != b)).collect();
    let ungrouped_order: Vec<usize> = (0..allies.len()).collect();
    // 海猴式 rows, the division together: the two on top under its line, remaining solos preserve team.players order, no chip
    let v = roster(true, Some(true));
    assert_eq!(order(&v), grouped_order);
    assert!(texts(&page(&m, &v)).contains(&"2人普通车") && chips(&v) == 0);
    // 自定义 rows, the division apart: everyone follows team.players order, each division member with a chip
    let v = roster(false, Some(false));
    assert_eq!(order(&v), ungrouped_order);
    // and the line over the heads has it
    assert!(texts(&page(&m, &v)).contains(&"2人普通车") && chips(&v) == 2);
    // unpicked: both 海猴式 and 自定义 keep divisions grouped together with solos in team.players order; explicit false in 海猴式 follows team.players order with chips
    assert_eq!(order(&roster(true, None)), grouped_order);
    assert_eq!(chips(&roster(true, None)), 0);
    assert_eq!(order(&roster(false, None)), grouped_order);
    assert_eq!(chips(&roster(false, None)), 0);
    let v = roster(true, Some(false));
    assert_eq!(order(&v), ungrouped_order);
    assert_eq!(chips(&v), 2);
}

/// Sorting puts the divisions in a line of their own, and that line moved the heads from under the pointer: the second
/// click on the same head hit nothing (user, 2026-12-31: "一点排序卡死了").
#[test]
fn sorting_moves_no_head() {
    use radar_core::live::divisions as div;
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let allies = &m.battle.as_ref().unwrap().allies.players;
    let accounts = allies.iter().take(2).map(|p| p.account_id.clone().unwrap().parse().unwrap()).collect();
    m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts, points: 5.0, record: None, kind: div::Kind::Plain, core: None }];
    for size in [(1060.0, 1200.0), (1500.0, 1200.0), (600.0, 1200.0)] {
        let heads = |sort| {
            let v = View { tab: Tab::Roster, size, prefs: Prefs { sort, ..Prefs::default() }, ..view() };
            let v = View { order: crate::view::Order::keep(None, &m, &v, 0.0, false), ..v };
            let p = page(&m, &v);
            assert!(texts(&p).contains(&"2人普通车"), "{size:?} {sort:?}");
            p.hits.into_iter().filter(|h| matches!(h.1, Hit::Order(_))).map(|(r, h)| (h, r.x, r.y, r.w, r.h)).collect::<Vec<_>>()
        };
        let plain = heads(None);
        assert!(plain.len() > 6, "{size:?}");
        for by in [SortBy::Centre, SortBy::Fig(Fig::ShipWin)] {
            assert_eq!(heads(Some((by, true))), plain, "{size:?} {by:?}");
        }
    }
}

/// Two rows passing each other were read through one another, and the words of a division came up only when all was still:
/// text in a layer shows on an opaque ground alone (seen in the window, 2026-12-31).
#[test]
fn what_moves_after_a_sort_has_a_ground() {
    use radar_core::live::divisions as div;
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let allies = &m.battle.as_ref().unwrap().allies.players;
    let accounts = allies.iter().take(2).map(|p| p.account_id.clone().unwrap().parse().unwrap()).collect();
    m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts, points: 5.0, record: None, kind: div::Kind::Plain, core: None }];
    for sort in [None, Some((SortBy::Centre, true))] {
        let v = View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { sort, ..Prefs::default() }, ..view() };
        let fx = Fx { order: 0.1, order_from: [[900.0; 12]; 2], regrouped: true, ..v.fx };
        let v = View { order: crate::view::Order::keep(None, &m, &v, 0.0, false), fx, ..v };
        let items = page(&m, &v).scene.items;
        let moving: Vec<_> = items.windows(2).filter(|w| matches!(w[0].kind, Kind::PushGroup { .. })).collect();
        let (allies, enemies) = (&m.battle.as_ref().unwrap().allies.players, &m.battle.as_ref().unwrap().enemies.players);
        assert!(moving.len() > allies.len() + enemies.len(), "{sort:?}: {}", moving.len());
        assert!(moving.iter().all(|w| matches!(&w[1].kind, Kind::Fill { color, .. } if color.a == 1.0)), "{sort:?}");
    }
}

#[test]
fn a_mark_with_no_room_beside_the_ship_goes_after_the_name() {
    let b = fixture();
    let mut m = Model { battle: Some(b), did: vec![crate::battle::PlayerNow { account: 1, ..Default::default() }], ..Default::default() };
    play(&mut m);
    {
        let p = &mut m.battle.as_mut().unwrap().allies.players[0];
        // A three-character ship keeps 45 of the 90 pixels for names. A four-character mark takes 55.
        (p.ship.id, p.ship.name, p.is_self) = ("no-such-ship".into(), "莫斯科".into(), false);
        p.flags = Flags { division_carried: true, ..Flags::default() };
        p.p13 = None;
    }
    let p = &m.battle.as_ref().unwrap().allies.players[0];
    assert!(p.overall.is_some() && super::roster::tags_in(&m, p) == ["车队组件"]);
    // Both phases now reserve the same 130 pixels.
    let roster = View { tab: Tab::Roster, size: (1060.0, 900.0), ..view() };
    let p = page(&m, &roster);
    // the ship is drawn styled, so the name is what the mark is checked against: on its line, after it, the name cut
    let name = m.battle.as_ref().unwrap().allies.players[0].name.clone();
    let find = |f: &dyn Fn(&str) -> bool| boxes(&p).into_iter().find(|b| f(&b.0)).unwrap_or_else(|| panic!("{:?}", texts(&p))).1;
    let (name, mark) = (find(&|t| t.ends_with('…') && name.starts_with(t.trim_end_matches('…'))), find(&|t| t == "车队组件"));
    assert!((mark.y - name.y).abs() < 4.0 && mark.x > name.x + name.w, "{name:?} {mark:?}");
    // A wider window no longer stretches the name block or moves the tag to the first line.
    let wide = page(&m, &View { size: (1400.0, 900.0), ..roster });
    let tag = boxes(&wide).into_iter().find(|b| b.0 == "车队组件").unwrap().1;
    // The team moves when the centre gap widens. The mark stays fixed inside its row.
    let offset = |page: &Page, tag: Rect| {
        let (r, _) = page.hits.iter().find(|(_, hit)| *hit == Hit::Player(false, 0)).unwrap();
        (tag.y - r.y, tag.x - r.x)
    };
    assert_eq!(offset(&wide, tag), offset(&p, mark));
}

/// "Super Unicum" has room on neither line at 1060: it goes as "Super", not away (it did, when 神佬 came to random battles).
#[test]
fn the_top_band_keeps_its_mark_in_every_language_at_1060() {
    use crate::lang::Lang;
    let mut b = fixture();
    let p = &mut b.enemies.players[0];
    (p.ship.id, p.ship.name, p.name) = ("no-such-ship".into(), "Nuit Polaire".into(), "Player_09_long".into());
    (p.flags, p.status, p.p13) = (Flags::default(), "ready".into(), p13(6));
    let mut m = Model { battle: Some(b), did: vec![crate::battle::PlayerNow { account: 1, ..Default::default() }], ..Default::default() };
    play(&mut m);
    for (lang, want) in [(Lang::Zh, "神佬"), (Lang::Tw, "頂尖紫表"), (Lang::En, "Super"), (Lang::Ja, "スパユニ")] {
        crate::lang::set(lang);
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { lang, ape: true, ..Default::default() }, ..view() };
        let p = super::page(&m, &Lists::default(), &v, &super::shots::Approx);
        assert!(texts(&p).contains(&want), "{lang:?}: {:?}", texts(&p));
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn a_new_install_says_its_older_replays_wait_for_the_import() {
    let got = answer();
    let history = logged(&got);
    let fresh = Got { answer: recent::Answer { unread_before: Some("20261217_200000".into()), ..got.answer.clone() }, down: false };
    let settings = |g: &Got| super::page(&Model::default(), &lists(g, &history), &View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (840.0, 1500.0), ..view() }, &Flat);
    assert!(texts(&settings(&fresh)).contains(&settings::UNREAD));
    assert!(!texts(&settings(&got)).contains(&settings::UNREAD));
}

/// While a picked replay is prepared its row has a bar as far as it is, clear of the words on either side in every
/// language and as narrow as the window goes; none before and after.
#[test]
fn a_replay_being_prepared_has_a_bar() {
    let bars = |p: &Page| -> Vec<Rect> {
        p.scene.items.iter().filter_map(|i| match i.kind { Kind::Fill { rect, .. } if rect.h == 6.0 => Some(rect), _ => None }).collect()
    };
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        for w in [480.0, 840.0] {
            let v = View { tab: Tab::Settings, topic: Some(Topic::Lab), size: (w, 2400.0), prefs: Prefs { lang, ..Default::default() }, ..view() };
            let page = |d: &Lists| super::page(&Model::default(), d, &v, &Flat);
            let idle = bars(&page(&Lists::default())).len();
            let p = page(&Lists { replay: "补算中 100%", replay_at: Some(50), ..Default::default() });
            let found = bars(&p);
            assert_eq!(found.len(), idle + 2, "{lang:?} {w}");
            let row = p.hits.iter().find(|h| h.1 == Hit::Replay).unwrap().0;
            let mine: Vec<_> = found.into_iter().filter(|r| r.y > row.y && r.y < row.y + row.h).collect();
            assert!(mine[0].w >= 40.0 && mine[1].w == mine[0].w / 2.0, "{mine:?} in {lang:?} at {w}");
            for (text, x, align, size, weight) in p.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, align, size, weight, .. } if *y > row.y && *y < row.y + row.h => Some((text, *x, *align, *size, *weight)),
                _ => None,
            }) {
                let tw = Flat.width(text, Style::face(Font::Ui), size, weight);
                let (from, to) = if align == Align::Right { (x - tw, x) } else { (x, x + tw) };
                assert!(to <= mine[0].x || from >= mine[0].x + mine[0].w, "{text:?} on the bar in {lang:?} at {w}");
            }
        }
    }
}

/// At 200% a 960-pixel window is the narrowest layout: the scales must fit beside the row's name there, or none can be
/// picked to go back.
#[test]
fn ui_scales_reach_200_and_fit_the_narrowest_window() {
    let guess = super::shots::Approx;
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        let v = View { tab: Tab::Settings, size: (crate::app::MIN.0, super::PAGE_H), ui_scale: 2.0, prefs: Prefs { lang, ..Default::default() }, ..view() };
        let p = super::page(&Model::default(), &Lists::default(), &v, &guess);
        let mut scales: Vec<_> = p.hits.iter().filter_map(|(r, h)| if let Hit::UiScale(pct) = h { Some((*pct, *r)) } else { None }).collect();
        scales.sort_by_key(|s| s.0);
        assert_eq!(scales.iter().map(|s| s.0).collect::<Vec<_>>(), [80, 90, 100, 110, 150, 200]);
        let name = crate::lang::t("界面缩放");
        let end = p.scene.items.iter().find_map(|i| match &i.kind {
            Kind::Text { text, x, size, weight, .. } if *text == *name => Some(x + guess.width(text, Style::face(Font::Ui), *size, *weight)),
            _ => None,
        });
        assert!(scales[0].1.x >= end.unwrap(), "{lang:?}: 80% at {:?} runs into {name}, which ends at {end:?}", scales[0].1);
    }
    crate::lang::set(Lang::Zh);
}

/// Bug (2026-12-18): a first start jumps to 设置 to point at 导入录像, but with the window at its fixed height the row was
/// below the fold, in the third card. It must be whole on show unscrolled, in every language and at either width.
#[test]
fn a_first_start_sees_import_unscrolled() {
    let got = answer();
    let history = logged(&got);
    let fresh = Got { answer: recent::Answer { unread_before: Some("20261217_200000".into()), ..got.answer.clone() }, down: false };
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        for w in [840.0, 1060.0] {
            let d = Lists { mod_in: true, friends: Some(radar_core::streamer::Link::Waiting), ..lists(&fresh, &history) };
            let v = View { tab: Tab::Settings, size: (w, super::PAGE_H), prefs: Prefs { lang, streamer: true, ..Default::default() }, ..view() };
            let p = super::page(&Model::default(), &d, &v, &Flat);
            let r = p.hits.iter().find(|h| h.1 == Hit::Import).unwrap_or_else(|| panic!("no 导入录像 in {lang:?} at {w}")).0;
            assert!(r.y >= super::NAV && r.y + r.h <= super::PAGE_H, "导入录像 at {r:?} is off the unscrolled page ({lang:?}, {w} wide)");
            // the card's own title, not the 数据 tab's "Numbers"
            assert!(lang != Lang::En || texts(&p).contains(&"Backup & Replays"), "{:?}", texts(&p));
        }
    }
}

#[test]
fn replay_import_shows_progress_waiting_and_imported_tip() {
    assert!(!fixture().imported);
    let mut raw: serde_json::Value = serde_json::from_str(BATTLE).unwrap();
    raw["imported"] = serde_json::json!(true);
    assert!(serde_json::from_value::<Battle>(raw).unwrap().imported);

    let got = answer();
    let mut history = logged(&got);
    let waiting: Vec<String> = got.answer.battles.values().rev().filter(|b| recent::BattleMode::from_key(&b.mode) == Some(recent::BattleMode::Pvp) && !recent::openable(b)).take(2).map(|b| b.id.clone()).collect();
    let importing = Got {
        answer: recent::Answer {
            syncing: true,
            sync: Some(recent::Sync { done: 10, total: 20 }),
            import: Some(recent::Import { phase: "fill".into(), done: 3, total: 42, waiting: waiting.clone() }),
            ..got.answer.clone()
        },
        down: false,
    };
    let parsing = Got {
        answer: recent::Answer {
            import: Some(recent::Import { phase: "parse".into(), done: 3, total: 42, waiting: vec![] }),
            ..importing.answer.clone()
        },
        down: false,
    };

    // 设置: idle has Hit::Import + idle copy; importing has no Hit::Import + progress copy
    let idle = super::page(&Model::default(), &lists(&got, &history), &View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (840.0, 1500.0), ..view() }, &Flat);
    assert_eq!(idle.hits.iter().filter(|h| h.1 == Hit::Import).count(), 1);
    assert!([7, 30, 90].iter().all(|days| idle.hits.iter().any(|h| h.1 == Hit::ImportDays(*days))));
    assert!(texts(&idle).contains(&"导入录像"));
    let busy = super::page(&Model::default(), &lists(&importing, &history), &View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (840.0, 1500.0), ..view() }, &Flat);
    assert!(!busy.hits.iter().any(|h| matches!(h.1, Hit::Import | Hit::ImportDays(_))));
    assert!(texts(&busy).contains(&"正在导入（3 / 42）"));

    // 战绩 & 历史 notice: import replaces sync_line for both phases
    for tab in [Tab::Stats, Tab::History] {
        let p = super::page(&Model::default(), &lists(&parsing, &history), &View { tab, ..view() }, &Flat);
        assert!(p.spinning && texts(&p).contains(&"正在导入（3 / 42）：在读录像。"));
        let p = super::page(&Model::default(), &lists(&importing, &history), &View { tab, ..view() }, &Flat);
        assert!(p.spinning && texts(&p).contains(&"正在导入（3 / 42）：战绩已补全，胜率在后台补算。"));
    }

    // 历史: hist_rows marks exact waiting ids and imported battle
    let imported_id = history.last().unwrap().id.clone();
    history.last_mut().unwrap().battle.imported = true;
    let d = lists(&importing, &history);
    let rows = history::hist_rows(&d);
    let got_waiting: Vec<String> = rows.iter().flat_map(|(_, es)| es).filter(|e| e.waiting).map(|e| e.brief.id.clone()).collect();
    let got_imported: Vec<String> = rows.iter().flat_map(|(_, es)| es).filter(|e| e.imported).map(|e| e.brief.id.clone()).collect();
    assert_eq!(got_waiting, waiting);
    assert_eq!(got_imported, vec![imported_id.clone()]);

    // rendered at 720, 840, 1000: two 待补 marks, no text overlap, tip on 待补 and imported note on imported row
    for w in [720.0, 840.0, 1000.0] {
        let v = View { tab: Tab::History, list: down(1e5), size: (w, 700.0), ..view() };
        let p = super::page(&Model::default(), &d, &v, &Flat);
        assert_eq!(texts(&p).iter().filter(|t| **t == "待补").count(), 2, "{w}");
        assert_eq!(p.tips.iter().filter(|t| t.1 == "hist_waiting").count(), 2, "{w}");
        // Respect PushClip/PopClip so rows scrolled above the list viewport aren't compared with the fixed header
        let mut clips: Vec<Rect> = Vec::new();
        let mut b: Vec<(String, Rect)> = Vec::new();
        for i in &p.scene.items {
            match &i.kind {
                Kind::PushClip { rect, .. } => clips.push(*rect),
                Kind::PopClip => {
                    clips.pop();
                }
                Kind::Text { text, x, y, align, size, weight, .. } if i.id.0 != "tip" && !text.trim().is_empty() => {
                    let w = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                    let left = match align {
                        Align::Left => *x,
                        Align::Center => x - w / 2.0,
                        Align::Right => x - w,
                    };
                    let r = Rect::new(left, *y, w, *size);
                    // `y` is the baseline: the glyph sits roughly in [y - size, y].
                    if clips.iter().all(|c| r.y > c.y && r.y - r.h < c.bottom()) {
                        b.push((text.clone(), r));
                    }
                }
                _ => {}
            }
        }
        for (i, (t, r)) in b.iter().enumerate() {
            if r.x >= SIDE {
                assert!(r.x >= SIDE + 26.0 - 0.5 && r.right() <= w - 26.0 + 0.5, "{w}: {t} {r:?}");
            }
            for (u, s) in &b[i + 1..] {
                let same_line = (r.y - s.y).abs() < 4.0 && r.x >= SIDE && s.x >= SIDE;
                let overlap = r.x < s.right() - 0.5 && s.x < r.right() - 0.5;
                assert!(!(same_line && overlap), "{w}: {t} {r:?} runs into {u} {s:?}");
            }
        }
    }

    let v = View { tab: Tab::History, list: down(1e5), size: (840.0, 700.0), ..view() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let wait_r = p.tips.iter().find(|t| t.1 == "hist_waiting").unwrap().0;
    let tip_of = |x: f32, y: f32| -> String {
        let p = super::page(&Model::default(), &d, &View { tip: Some((x, y)), ..v }, &Flat);
        p.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect()
    };
    assert_eq!(tip_of(wait_r.x + 1.0, wait_r.y + 1.0), TIPS["hist_waiting"]);
    let imp_r = p.hits.iter().find(|h| h.1 == Hit::Open(Id::of(&imported_id))).unwrap().0;
    assert!(tip_of(imp_r.x + 10.0, imp_r.y + 10.0).ends_with("事后补算，用的是现在的战绩"));
    let plain_r = p.hits.iter().find(|h| matches!(h.1, Hit::Open(id) if id != Id::of(&imported_id))).unwrap().0;
    assert!(!tip_of(plain_r.x + 10.0, plain_r.y + 10.0).contains("事后补算"));
}

#[test]
fn settings_tell_the_version_and_a_newer_release_has_its_window() {
    use crate::update::{BROKEN, DOWN, running};
    let r: crate::update::Release = serde_json::from_value(serde_json::json!({"version": "9.9.9", "exe": "radar-app.exe", "size": 8_000_000, "sha256": "", "notes": ["修了一个问题", "加了自动更新"], "sig": ""})).unwrap();
    let at = |d: Lists, update: Update| super::page(&Model::default(), &d, &View { tab: Tab::Settings, topic: Some(Topic::Update), size: (840.0, 1500.0), update, ..view() }, &Flat);
    let (none, found) = (Lists::default(), Lists { release: Some(&r), ..Lists::default() });
    let row = |d: Lists, update: Update| texts(&at(d, update)).iter().find_map(|t| t.strip_prefix(&format!("v{}", running()))).map(|t| t.trim_start_matches(" · ").to_owned()).unwrap();
    assert_eq!([row(none, Update::Idle), row(none, Update::Checking), row(none, Update::Latest), row(none, Update::Failed(DOWN))], [" ›", "正在检查 ›", "已是最新 ›", "连不上更新服务器 ›"]);
    assert_eq!(row(found, Update::Found), "有新版 v9.9.9 ›");
    let p = at(none, Update::Latest);
    assert!(texts(&p).contains(&"自动更新") && p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Update)) && p.hits.iter().any(|h| h.1 == Hit::Check));
    assert!(serde_json::from_str::<Prefs>("{}").unwrap().update, "a settings file from before the choice: on");
    // the window: Argus-style before-update dialog with fallback notes when no changelog is attached
    let p = at(found, Update::Asking);
    assert!(["海猴通鉴 v9.9.9 已准备就绪", "重启并更新", "稍后"].iter().all(|t| texts(&p).contains(t)));
    assert_eq!((p.hits.iter().map(|h| h.1).collect::<Vec<_>>(), p.tips.len()), (vec![Hit::FoldAll, Hit::Release(0), Hit::Releases, Hit::UpdateNow, Hit::UpdateLater], 0));
    let p_open = super::page(&Model::default(), &found, &View { tab: Tab::Settings, topic: Some(Topic::Update), size: (840.0, 1500.0), update: Update::Asking, fold: 1, ..view() }, &Flat);
    assert!(["修了一个问题", "加了自动更新", "折叠所有"].iter().all(|t| texts(&p_open).contains(t)));
    // the one-time window that says 个人修正 is now on: alone it answers only 知道了; the update window goes first
    let told = |update| super::page(&Model::default(), &none, &View { told: true, update, ..view() }, &Flat);
    let p = told(Update::Idle);
    assert!(["「个人修正」已默认打开", "知道了"].iter().all(|t| texts(&p).contains(t)) && p.hits.iter().map(|h| h.1).eq([Hit::Told]));
    assert!(!texts(&super::page(&Model::default(), &found, &View { told: true, update: Update::Asking, ..view() }, &Flat)).contains(&"知道了"));
    // the old friends mod taken out: said in red, with 个人修正's lines under it when both are due, and one 知道了
    let both = super::page(&Model::default(), &none, &View { told: true, purged: true, ..view() }, &Flat);
    let said = ["修复了导入黑名单/主播模式导致的游戏卡顿bug", "「主播模式」已关闭，需要的请在 设置 里重新打开", "「个人修正」已默认打开", "知道了"];
    assert!(said.iter().all(|t| texts(&both).contains(t)) && both.hits.iter().map(|h| h.1).eq([Hit::Told]));
    let alone = super::page(&Model::default(), &none, &View { purged: true, ..view() }, &Flat);
    assert!(texts(&alone).contains(&said[0]) && !texts(&alone).contains(&said[2]));
    assert!(!texts(&super::page(&Model::default(), &none, &View { share_ask: true, purged: true, ..view() }, &Flat)).contains(&"确定"), "after it");
    // the one-time window about the author's server: the two tick boxes as they stand and 确定, after the one above
    assert!(!serde_json::from_str::<Prefs>("{}").unwrap().share_asked, "a settings file from before it: asked");
    let share = |told, relay| super::page(&Model::default(), &none, &View { share_ask: true, told, prefs: Prefs { relay, ..Prefs::default() }, ..view() }, &Flat);
    let p = share(false, false);
    let modes = (0..4).map(|i| Hit::Toggle(Toggle::Upload(i)));
    let want: Vec<Hit> = [Hit::Toggle(Toggle::Relay)].into_iter().chain(modes).chain([Hit::Toggle(Toggle::Stats), Hit::Shared]).collect();
    assert!(texts(&p).contains(&"对局数据上传") && p.hits.iter().map(|h| h.1).eq(want));
    assert_eq!(p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Icon { icon: Icon::Tick, .. })).count(), 5, "the four modes and 匿名统计 ticked, the switch not");
    assert!(share(true, true).hits.iter().map(|h| h.1).eq([Hit::Told]));
    let p = at(found, Update::Loading(4_000_000));
    assert!(texts(&p).contains(&"正在下载 4.0 / 8.0 MB") && p.hits.is_empty());
    let p = at(found, Update::Broken(BROKEN));
    assert!(texts(&p).contains(&BROKEN) && p.hits.iter().map(|h| h.1).eq([Hit::UpdateLater, Hit::Manual]));
    // once an update failed, 设置 offers the newest exe over a mirror beside the website link; not before
    let manual = |update| at(none, update).hits.iter().filter(|h| h.1 == Hit::Manual).count();
    assert_eq!([manual(Update::Failed(DOWN)), manual(Update::Latest), manual(Update::Idle)], [1, 0, 0]);
    let p = at(none, Update::Failed(DOWN));
    let link = p.hits.iter().find(|h| h.1 == Hit::Manual).unwrap().0;
    assert!(texts(&p).contains(&"从加速站下载新版") && p.hits.iter().any(|h| h.1 == Hit::Site));
    assert_eq!(p.hits.iter().find(|h| h.0.contains(link.x + link.w / 2.0, link.y + 24.0)).map(|h| h.1), Some(Hit::Manual));
    assert!(p.tips.iter().rev().find(|t| t.0.contains(link.x + link.w / 2.0, link.y + 24.0)).is_some_and(|t| t.1 == "set_manual"));
    // nothing found, nothing to ask about
    assert!(at(none, Update::Asking).hits.len() > 2);
    // the small window only says so
    let small = |update| texts(&mini(&Model::default(), &View { size: MINI, update, ..view() }, &Flat)).contains(&"有新版，打开大窗更新");
    assert!(small(Update::Found) && !small(Update::Latest));
    // deferred restart after download while a battle is running: non-clickable settings row, waiting dialog when open
    for open in [true, false] {
        assert_eq!(row(found, Update::Waiting(open)), "这局打完后自动重启");
    }
    let p_wait_closed = at(found, Update::Waiting(false));
    assert!(!p_wait_closed.hits.iter().any(|h| matches!(h.1, Hit::Check | Hit::Manual | Hit::UpdateLater)));
    assert!(!texts(&p_wait_closed).contains(&"有新版"));
    let p_wait_open = at(found, Update::Waiting(true));
    assert!(["已更新到 v9.9.9", "这局打完后自动重启", "知道了"].iter().all(|t| texts(&p_wait_open).contains(t)));
    assert_eq!(p_wait_open.hits.iter().map(|h| h.1).collect::<Vec<_>>(), vec![Hit::UpdateLater]);
}

#[test]
fn update_and_news_dialogs_draw_changelog_scroll_and_translate() {
    let r: crate::update::Release = serde_json::from_value(serde_json::json!({
        "version": "0.1.13",
        "exe": "radar-app.exe",
        "size": 8_252_416,
        "sha256": "",
        "notes": ["fallback"],
        "sig": "",
        "changelog": crate::changelog::OWN,
    }))
    .unwrap();
    let d = Lists { release: Some(&r), from_github: true, running: Some("0.1.10"), ..Lists::default() };
    // collapsed: only row 0 expanded, 新版本 badge present once, meta row says GitHub + 8.3 MB
    let collapsed = super::page(&Model::default(), &d, &View { update: Update::Asking, fold: 1, size: (840.0, PAGE_H), ..view() }, &Flat);
    let t = texts(&collapsed);
    assert!(["海猴通鉴 v0.1.13 已准备就绪", "2026-12-18 发布", "0.1.10", "0.1.13", "下载 8.3 MB", "发布签名有效", "优先 GitHub", "展开所有", "v0.1.13", "v0.1.12", "v0.1.11", "在 GitHub 上查看", "重启并更新", "稍后"].iter().all(|s| t.contains(s)), "{t:?}");
    assert_eq!(t.iter().filter(|s| **s == "新版本").count(), 2); // right card label + row 0 badge
    assert!(t.contains(&"主播模式已关闭：") && !t.contains(&"国服和莱服："));

    // mirror + all expanded at app::MIN: card stays within window, scrollbar exists, groups ordered 注意 -> 新功能 -> 改进 -> 修复
    let mirror = Lists { from_github: false, ..d };
    let min_p = super::page(&Model::default(), &mirror, &View { update: Update::Asking, fold: u64::MAX, size: crate::app::MIN, ..view() }, &Flat);
    let mt = texts(&min_p);
    assert!(mt.contains(&"优先加速站") && mt.contains(&"折叠所有") && min_p.log.is_some());
    let card = min_p.scene.items.iter().find_map(|i| match i.kind {
        Kind::Fill { rect, radius: 12.0, .. } => Some(rect),
        _ => None,
    }).unwrap();
    assert!(card.y >= 8.0 && card.bottom() <= crate::app::MIN.1 - 8.0, "{card:?}");

    // after-update dialog: previous unknown -> 旧版; precedence Update::Asking > news > told > share
    let news_d = Lists { running: Some("0.1.13"), ..Lists::default() };
    let news_unknown = super::page(&Model::default(), &news_d, &View { news: Some(""), fold: u64::MAX, told: true, share_ask: true, size: (840.0, PAGE_H), ..view() }, &Flat);
    let nt = texts(&news_unknown);
    assert!(["海猴通鉴 v0.1.13 的更新内容", "更新前", "旧版", "当前版本", "0.1.13", "知道了"].iter().all(|s| nt.contains(s)));
    assert!(!nt.contains(&"「个人修正」已默认打开") && !nt.contains(&"确定") && !nt.contains(&"稍后"));
    // an update waiting on the battle to end goes before all three, as a failed one does
    let waiting = super::page(&Model::default(), &Lists { release: d.release, ..news_d }, &View { update: Update::Waiting(true), news: Some(""), told: true, share_ask: true, size: (840.0, PAGE_H), ..view() }, &Flat);
    let wt = texts(&waiting);
    assert!(wt.contains(&"这局打完后自动重启") && !wt.contains(&"海猴通鉴 v0.1.13 的更新内容") && !wt.contains(&"确定") && !wt.contains(&"「个人修正」已默认打开"), "{wt:?}");
    assert_eq!(news_unknown.hits.iter().filter(|h| h.1 == Hit::Seen).count(), 1);

    // Update::Asking beats news
    let blocked = super::page(&Model::default(), &d, &View { update: Update::Asking, news: Some("0.1.10"), fold: 1, size: (840.0, PAGE_H), ..view() }, &Flat);
    assert!(texts(&blocked).contains(&"重启并更新") && !texts(&blocked).contains(&"知道了"));

    // English & Japanese translations leave no Chinese behind on both dialogs
    let han = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    for l in [Lang::En, Lang::Ja] {
        let before_l = super::page(&Model::default(), &d, &View { update: Update::Asking, fold: u64::MAX, size: (840.0, PAGE_H), prefs: Prefs { lang: l, ..Default::default() }, ..view() }, &Flat);
        let after_l = super::page(&Model::default(), &news_d, &View { news: Some("0.1.10"), fold: u64::MAX, size: (840.0, PAGE_H), prefs: Prefs { lang: l, ..Default::default() }, ..view() }, &Flat);
        if l == Lang::En {
            for p in [&before_l, &after_l] {
                let left: Vec<_> = texts(p).into_iter().filter(|s| han(s)).collect();
                assert!(left.is_empty(), "Chinese left in English dialog: {left:?}");
            }
        } else {
            assert!(texts(&after_l).contains(&"すべて折りたたむ"));
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn roster_pull_dyes_one_pale_block_under_tier_ship_and_name() {
    use radar_core::live::divisions::PlayerPull;
    let mut b = fixture();
    // Use distinct short IDs so even one-line rows can be matched without ambiguity.
    for (i, p) in b.allies.players.iter_mut().chain(&mut b.enemies.players).enumerate() {
        p.name = format!("ID{i}");
    }
    let id = |p: &Player| p.account_id.as_ref().unwrap().parse::<i64>().unwrap();
    // 0: ally[0] red (-10, alive, 2-line), 1: ally[4] grey (+0.5, alive, compact 1-line),
    // 2: enemy[0] yellow (-2.5, dead via weight, 2-line), 3: enemy[3] grey too (+2.5, alive, compact 1-line),
    // 4: ally[3] and enemy[2] (hidden, no pull)
    // a ranked battle: the random one goes by 个人实力
    let mut m = Model { battle: Some(Battle { mode: "ranked".into(), ..b.clone() }), ..Default::default() };
    let pulls = vec![
        PlayerPull { account: id(&b.allies.players[0]), points: -10.0 },
        PlayerPull { account: id(&b.allies.players[4]), points: 0.5 },
        PlayerPull { account: id(&b.enemies.players[0]), points: -2.5 },
        PlayerPull { account: id(&b.enemies.players[3]), points: 2.5 },
    ];
    let mut weights: Vec<ShipWeight> = b.everyone().map(|p| ShipWeight { account: id(p), ally: true, hp: 1.0, seen: true, dp: 0.0 }).collect();
    let dead_id = id(&b.enemies.players[0]);
    weights.retain(|w| w.account != dead_id);
    m.frame = Some(Live {
        stage: Some(0),
        sec: Some(200.0),
        my_team: Some(0),
        p: Some(0.5),
        risk: None,
        score: vec![],
        players: vec![],
        named: vec![],
        own: None,
        ship_weights: weights,
        zone_weights: vec![],
        streamer: vec![],
        alerts: vec![],
        pulls,
        divisions: vec![],
        ..Default::default()
    });
    let p = page(&m, &View { tab: Tab::Roster, size: (1060.0, 1200.0), ..view() });
    // A 主次 (user, 2026-12-17: "前面需要整体染色"; "那个背景颜色再深+亮眼一些", 2026-12-22): one block under tier, ship and name, the name
    // in the pull's dark; a sunk player's block fainter and his name grey
    let block = |hex: u32, alpha: f32| p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Fill { radius, color, .. } if radius == 6.0 && color == Color::hex(hex, alpha))).count();
    let text_color = |s: &str| {
        p.scene.items.iter().find_map(|i| match &i.kind {
            Kind::Text { text, color, .. } if text == s => Some(*color),
            _ => None,
        })
    };
    assert_eq!((block(0xff9998, 0.4), text_color(&b.allies.players[0].name)), (1, Some(Color::hex(0x67101b, 1.0))));
    // near the average: no ground (user, 2026-12-30: "灰色部分一律无染色")
    assert_eq!((block(0xc9d2dd, 0.4), text_color(&b.allies.players[4].name)), (0, Some(Color::hex(0x303f50, 1.0))));
    assert_eq!((block(0xf6d549, 0.16), text_color(&b.enemies.players[0].name)), (1, Some(Color::hex(0x495360, 1.0))));
    assert_eq!(text_color(&b.enemies.players[3].name), Some(Color::hex(0x303f50, 1.0)));
    assert_eq!(text_color("-10.0"), Some(Color::hex(0x67101b, 1.0)));
    assert_eq!(text_color("-2.5"), Some(Color::hex(0x495360, 1.0)));
    // a hidden one of whom nothing is estimated
    assert_eq!(text_color(&b.allies.players[3].name), Some(MUTE));
    // the tier column of each pulled player tells what the colour is
    assert_eq!(p.tips.iter().filter(|t| t.1 == "pull").count(), 4);
}

#[test]
#[ignore = "RADAR_P20_REFERENCE"]
fn p20_matches_the_reference_population() {
    use radar_core::{p13, p20};
    let raw = std::fs::read(std::env::var_os("RADAR_P20_REFERENCE").unwrap()).unwrap();
    assert_eq!(raw.len(), 921430 * 88);
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let mut p = m.battle.as_ref().unwrap().allies.players[1].clone();
    (p.flags, p.is_self, p.status) = (Flags::default(), false, "ready".into());
    for (idx, row) in raw.as_chunks::<88>().0.iter().enumerate() {
        let v = |i: usize| f64::from_le_bytes(row[i * 8..i * 8 + 8].try_into().unwrap());
        let account = p13::Account { battles: v(1) as u64, solo_wr: v(2), wr_raw: v(3), avg_tier: v(4), dmg_ratio: v(5) };
        let ship = p13::Ship { battles: v(6) as u64, wr_adj: v(7), dmg_adj: v(8) };
        let band = v(9) as usize;
        p.overall.as_mut().unwrap().battles = v(1);
        p.p13 = p13::rate(Some(account), Some(ship), p13::Context { ready: true, script: false, novice: false, is_self: false });
        let base = p.p13.unwrap();
        assert!((v(0) - base.value).abs() < 1e-12, "seat {idx}");
        p.p20 = p20::rate(Some(base), Some(account), Some(ship));
        assert_eq!(p.p20, Some(p20::Card { band, display: v(10) as u32 }), "seat {idx}");
        let expected: &[&str] = match band {
            _ if (1..20).contains(&account.battles) => &["样本少"],
            _ if account.battles < 300 => &[],
            0 => &["团队短板"],
            5 => &["大佬"],
            6 => &["神佬"],
            _ => &[],
        };
        assert_eq!(roster::tags_in(&m, &p), expected, "seat {idx}");
        assert_eq!(roster::is_boss(&m, &p), account.battles >= 300 && band >= 5);
    }
}

#[test]
fn opening_uses_raw_strength_for_eligibility_and_p20_only_for_display() {
    let mut b = fixture();
    b.mode = "pvp".into();
    b.enemies.players.truncate(1);
    let mut m = Model { battle: Some(b), ..Default::default() };
    let v = View { tab: Tab::Roster, size: (1060., 900.), ..view() };
    for (n, hard, graded) in [(4., false, false), (5., false, false), (14., false, false),
        (15., true, false), (19., true, false), (20., true, true), (99., true, true), (100., true, true),
        (299., true, true), (300., true, true)] {
        let b = m.battle.as_mut().unwrap();
        let p = &mut b.enemies.players[0];
        p.flags = Default::default();
        p.score = Some(950.);
        p.p13 = Some(radar_core::p13::Card { value: 0.72, band: 6, tag: Some(radar_core::p13::Tag::Boss) });
        p.p20 = Some(radar_core::p20::Card { band: 4, display: 2098 });
        p.overall.as_mut().unwrap().battles = n;
        assert_eq!(!opening::Opening::new(b).hard.is_empty(), hard, "N={n}");
        let row = page(&m, &v);
        let region = row.hits.iter().find(|(_, h)| *h == Hit::Player(true, 0)).unwrap().0;
        let block = row.scene.items.iter().any(|item| matches!(item.kind, Kind::Fill { radius: 6., .. } if item.id.0 == "e0"));
        assert_eq!(block, graded, "N={n}");
        let hover = page(&m, &View { tip: Some((region.right() - super::roster::PULL_W - 7., region.y + 12.)), ..v });
        let words = texts(&hover).join("");
        assert!(!roster::is_boss(&m, &m.battle.as_ref().unwrap().enemies.players[0]));
        assert!(if graded { words.contains("综合实力 2,098") } else { words.contains("暂不评定实力") }, "{n}: {words}");
    }
}

#[test]
fn p20_replaces_the_entire_roster_card_on_refresh() {
    let mut m = Model::default();
    for (status, card, want) in [
        ("ready", serde_json::Value::Null, vec!["神佬"]),
        ("ready", serde_json::json!({"band":4,"display":2098}), vec![]),
        ("ready", serde_json::json!({"band":5,"display":2100}), vec!["大佬"]),
        ("hidden", serde_json::json!({"band":6,"display":2450}), vec![]),
    ] {
        let mut b: serde_json::Value = serde_json::from_str(BATTLE).unwrap();
        let p = &mut b["allies"]["players"][1];
        p["status"] = status.into();
        p["is_self"] = false.into();
        p["overall"]["battles"] = 300.into();
        p["p13"] = serde_json::to_value(p13(6)).unwrap();
        if !card.is_null() { p["p20"] = card; }
        m.battle = Some(serde_json::from_value(b).unwrap());
        let p = &m.battle.as_ref().unwrap().allies.players[1];
        if radar_core::p13::is_stub() || radar_core::p20::is_stub() {
            assert!(p.p13.is_none() && p.p20.is_none());
            assert!(roster::tags_in(&m, p).is_empty());
            assert!(!roster::is_boss(&m, p));
        } else {
            assert_eq!(roster::tags_in(&m, p), want);
            assert_eq!(roster::is_boss(&m, p), !want.is_empty());
        }
        if status == "hidden" { assert!(p.p20.is_none() && p.p13.is_none()); }
    }
}

#[test]
fn p20_marks_only_eligible_players_and_never_stacks_the_whitelist() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let mut p = m.battle.as_ref().unwrap().allies.players[1].clone();
    (p.flags, p.is_self, p.status) = (Flags::default(), false, "ready".into());
    for (band, display, want) in [(4, 2098, vec![]), (5, 2100, vec!["大佬"]), (6, 2450, vec!["神佬"])] {
        p.p13 = p13(if band == 6 { 5 } else { 6 });
        p.p20 = Some(radar_core::p20::Card { band, display });
        for pr in [100.0, 3000.0] {
            p.overall.as_mut().unwrap().pr = Some(pr);
            for (n, me, novice, star) in [(300., false, false, false), (299., false, false, false), (300., true, false, false), (300., false, true, false), (300., false, false, true)] {
                p.overall.as_mut().unwrap().battles = n;
                p.is_self = me;
                p.flags.novice = novice;
                p.flags.super_boss = star;
                let tags: &[&str] = if star { &["超级大佬"] } else if novice { &["新手"] } else if n < 300.0 { &[] } else { &want };
                assert_eq!(roster::tags_in(&m, &p), tags);
                assert_eq!(roster::is_boss(&m, &p), !novice && !tags.is_empty());
            }
        }
    }
}

/// A random battle's ground is 个人实力 whatever the pull says; a player not rated has none, which is not the grey one.
#[test]
fn a_random_roster_dyes_each_row_by_p13_not_by_the_pull() {
    use radar_core::live::divisions::PlayerPull;
    let grounds = [0xff9998, 0xffb465, 0xf6d549, 0xc9d2dd, 0x65d1e9, 0xce9cf9, 0xa887ff];
    let inks = [0x67101b, 0x662600, 0x4c3700, 0x303f50, 0x003e4c, 0x431575, 0x200550];
    for ape in [false, true] {
        for band in 0..7 {
            for (mode, latest) in [("", false), ("pvp", false), ("", true), ("pvp", true)] {
                let mut b = fixture();
                b.mode = mode.into();
                let display = [539, 759, 1039, 1749, 2098, 2449, 2800][band];
                b.allies.players[4].p13 = p13(if latest { 6 - band } else { band });
                b.allies.players[4].p20 = latest.then_some(radar_core::p20::Card { band, display });
                let account = b.allies.players[4].account_id.as_ref().unwrap().parse().unwrap();
                let (rated, unrated) = (b.allies.players[4].name.clone(), b.allies.players[5].name.clone());
                let other = b.allies.players[5].account_id.as_ref().unwrap().parse().unwrap();
                let mut m = Model { battle: Some(b), ..Default::default() };
                // both pulls say the opposite, or something where there is no rating
                m.frame = Some(Live { pulls: vec![PlayerPull { account, points: if band < 3 { 14.0 } else { -14.0 } }, PlayerPull { account: other, points: 14.0 }], ..Default::default() });
                let p = page(&m, &View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { ape, ..Default::default() }, ..view() });
                let blocks: Vec<Color> = p.scene.items.iter().filter_map(|i| match i.kind { Kind::Fill { radius: 6.0, color, .. } if color != Color::hex(0xeef5f1, 1.0) && color != Color::hex(grounds[3], 0.4) && i.id.0.starts_with('a') => Some(color), _ => None }).collect();
                // the middle band has no ground: that grey is a hidden player's
                let want: Vec<Color> = (band != 3).then(|| Color::hex(grounds[band], 0.4)).into_iter().collect();
                assert_eq!(blocks, want, "band {band}");
                let ink = |row: &str, name: &str| p.scene.items.iter().filter(|i| i.id.0 == row).find_map(|i| match &i.kind { Kind::Text { text, color, .. } if text == name || text.strip_suffix('…').is_some_and(|t| !t.is_empty() && name.starts_with(t)) => Some(*color), _ => None });
                assert_eq!((ink("a4", &rated), ink("a5", &unrated)), (Some(Color::hex(inks[band], 1.0)), Some(MUTE)), "band {band}");
                assert_eq!((p.tips.iter().filter(|t| t.1 == "p13").count(), p.tips.iter().filter(|t| t.1 == "pull").count()), (1, 0));
                // on his name as on the tier: what he scores, on the scale of PR
                let (x, y) = p.scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match &i.kind { Kind::Text { text, x, y, .. } if !text.is_empty() && rated.starts_with(text.trim_end_matches('…')) => Some((x + 2.0, y - 4.0)), _ => None }).unwrap();
                let over = page(&m, &View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { ape, ..Default::default() }, tip: Some((x, y)), ..view() });
                let said: String = over.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
                let score = if latest { display as f64 } else { p13(band).unwrap().on_pr() };
                let want = format!("综合实力 {}，底色按它分档", int(Some(score)));
                assert!(said.starts_with(&want), "{want} {said}");
            }
        }
    }
}

/// The marks of a random battle come with the score, one for each of the two top bands and the lowest.
#[test]
fn a_random_battles_strength_marks_come_with_p13_and_the_orange_band_has_none() {
    use radar_core::live::divisions::PlayerPull;
    let b = fixture();
    let mut base = b.allies.players[1].clone();
    (base.flags, base.is_self, base.status) = (Flags::default(), false, "ready".into());
    base.overall.as_mut().unwrap().battles = 300.0;
    let account: i64 = base.account_id.as_ref().unwrap().parse().unwrap();
    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    for points in [-14.0, 0.0, 14.0] {
        m.frame.as_mut().unwrap().pulls = vec![PlayerPull { account, points }];
        for band in 0..7 {
            let p = Player { p13: p13(band), ..base.clone() };
            // user, 2026-12-24, of band 1: "历史表现偏低不要显示了"; the core still marks it, for the log
            let want: &[&str] = match band {
                0 => &["团队短板"],
                5 => &["大佬"],
                6 => &["神佬"],
                _ => &[],
            };
            assert_eq!(roster::tags_in(&m, &p), want, "band {band} pull {points}");
            assert_eq!((roster::is_weak(&m, &p), roster::is_boss(&m, &p)), (band == 0, band > 4));
            // under 300 battles the core sends the band without the mark
            let mut few = Player { p13: p.p13.map(|c| radar_core::p13::Card { tag: None, ..c }), ..p.clone() };
            few.overall.as_mut().unwrap().battles = 299.0;
            assert!(roster::tags_in(&m, &few).is_empty() && !roster::is_weak(&m, &few) && !roster::is_boss(&m, &few));
            // 大佬 the core leaves to us: not a rookie either
            let rookie = Player { flags: Flags { novice: true, ..Flags::default() }, p13: few.p13, ..p.clone() };
            assert_eq!(roster::tags_in(&m, &rookie), ["新手"]);
            // the user himself has all but 团队短板 (2026-12-30), the whitelist goes before 神佬 and 大佬, a hidden profile has nothing
            let me = Player { is_self: true, ..p.clone() };
            assert_eq!(roster::tags_in(&m, &me), if band == 0 { &[] } else { want });
            assert!(!roster::is_weak(&m, &me) && roster::is_boss(&m, &me) == (band > 4));
            let star = Player { flags: Flags { super_boss: true, ..Flags::default() }, ..p.clone() };
            assert!(roster::tags_in(&m, &star).contains(&"超级大佬") && !roster::tags_in(&m, &star).iter().any(|t| matches!(*t, "大佬" | "神佬")));
            assert!(roster::tags_in(&m, &Player { status: "hidden".into(), ..p }).is_empty());
        }
        // a log from before: neither ground nor mark, whatever its score
        assert!(roster::tags_in(&m, &Player { score: Some(2600.0), ..base.clone() }).is_empty());
    }
    // as the core writes it, read back; and gone from a hidden row
    let row = |status: &str| {
        let mut b: serde_json::Value = serde_json::from_str(BATTLE).unwrap();
        let p = &mut b["allies"]["players"][1];
        (p["p13"], p["status"]) = (serde_json::to_value(p13(6)).unwrap(), status.into());
        serde_json::from_value::<Battle>(b).unwrap().allies.players[1].p13
    };
    let restored = if radar_core::p13::is_stub() { None } else { p13(6) };
    assert_eq!((row("ready"), row("hidden")), (restored, None));
}

#[test]
fn traditional_ui_shows_chinese_ship_name_toggle_without_map_row() {
    let tw_settings = super::page(
        &Model::default(),
        &Lists::default(),
        &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), prefs: Prefs { lang: Lang::Tw, ..Default::default() }, ..view() },
        &Flat,
    );
    let en_settings = super::page(
        &Model::default(),
        &Lists::default(),
        &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() },
        &Flat,
    );
    let ja_settings = super::page(
        &Model::default(),
        &Lists::default(),
        &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), prefs: Prefs { lang: Lang::Ja, ..Default::default() }, ..view() },
        &Flat,
    );
    // Tw keeps 中文船名 and hides 地图名
    assert!(tw_settings.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Zh)) && texts(&tw_settings).contains(&"中文船名"));
    assert!(!tw_settings.hits.iter().any(|h| matches!(h.1, Hit::Maps(_))));
    assert!(!en_settings.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Zh) || matches!(h.1, Hit::Maps(_))));
    assert!(ja_settings.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Zh)) && ja_settings.hits.iter().any(|h| matches!(h.1, Hit::Maps(_))));

    // Roster in Tw switches between Traditional converted names (zh=true) and zh_tw client names (zh=false)
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let on = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { lang: Lang::Tw, zh: true, ..Default::default() }, ..view() }, &Flat);
    let off = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { lang: Lang::Tw, zh: false, ..Default::default() }, ..view() }, &Flat);
    assert!(["極夜", "俾斯麥41", "愛宕"].iter().all(|s| texts(&on).contains(s)), "{:?}", texts(&on));
    assert!(["Nuit Polaire", "Atago", "洛陽 B"].iter().all(|s| texts(&off).contains(s)), "{:?}", texts(&off));
    crate::lang::set(Lang::Zh);
}

/// `got` of two accounts, the battles on show those of `of` (None: of both).
fn two_accounts(got: &mut Got, of: Option<usize>) {
    let account = |id, region: &str, name: &str| recent::Account { id, region: region.into(), name: name.into() };
    got.answer.accounts = vec![account(2_000_000_910, "ASIA", "gasome"), account(500_000_901, "EU", "gasomeeuro")];
    got.answer.account = of.map(|i| got.answer.accounts[i].id);
}

/// The switch between accounts is under the tab bar, not in it (user, 2026-12-25: 上面太拥挤了,换行且让视觉中心对齐一下): on
/// 历史 beside the title with their middles on one line, on 战绩 the day list's head; none with a single account.
#[test]
fn the_account_switch_is_under_the_tab_bar_with_multiple_accounts_only() {
    let history = logged(&answer());
    let show = |got: &Got, tab, w| super::page(&Model::default(), &lists(got, &history), &View { tab, size: (w, 440.0), ..view() }, &Flat);
    let switch = |p: &Page| p.hits.iter().find(|h| h.1 == Hit::Account).map(|h| h.0);
    for (of, stats, hist) in [(None, "全部账号 · 随机 ▸", "全部账号 ▸"), (Some(1), "欧服 · gasomeeuro · 随机 ▸", "欧服 · gasomeeuro ▸")] {
        let mut got = answer();
        two_accounts(&mut got, of);
        for w in [480.0, 720.0, 840.0, 1060.0] {
            for (tab, says) in [(Tab::Stats, stats), (Tab::History, hist)] {
                let p = show(&got, tab, w);
                let bar = p.hits.iter().filter(|h| matches!(h.1, Hit::Tab(_) | Hit::NavMore)).map(|h| h.0.bottom()).fold(0.0, f32::max);
                let r = switch(&p).unwrap_or_else(|| panic!("{tab:?} {w}: no switch"));
                assert!(r.y >= bar, "{tab:?} {w}: {r:?} is in the tab bar, down to {bar}");
                assert!(w < 720.0 || texts(&p).contains(&says), "{tab:?} {w}: {:?}", texts(&p));
                assert!(texts(&p).iter().any(|t| t.ends_with(" ▸")), "{tab:?} {w}: a cut name keeps its ▸");
            }
            let p = show(&got, Tab::History, w);
            let middle = |what: &str| p.scene.items.iter().find_map(|i| match &i.kind {
                Kind::Text { text, y, size, .. } if text.starts_with(what) && (*size == HEAD || text.ends_with('▸')) => Some(*y + 0.3806 * size), // the baseline
                _ => None,
            }).unwrap();
            assert!((middle("历史") - middle(&hist[..6])).abs() < 0.1, "{w}: {} {}", middle("历史"), middle(&hist[..6]));
        }
    }
    let mut got = answer();
    two_accounts(&mut got, None);
    for tab in [Tab::Focus, Tab::Roster, Tab::Settings] {
        assert_eq!(switch(&show(&got, tab, 840.0)), None, "{tab:?}");
    }
    got.answer.accounts.truncate(1);
    for tab in [Tab::Stats, Tab::History] {
        assert_eq!(switch(&show(&got, tab, 840.0)), None, "{tab:?}: no switch with one account");
    }
}

/// An account without battles this week has no day list to hold the switch: it must still be there, or there is no way back.
#[test]
fn the_account_switch_stays_on_a_stats_page_without_battles() {
    let mut got = answer();
    two_accounts(&mut got, Some(1));
    got.answer.summary = Default::default();
    got.answer.summaries.clear();
    let p = super::page(&Model::default(), &lists(&got, &[]), &View { tab: Tab::Stats, size: (840.0, 440.0), ..view() }, &Flat);
    assert!(p.hits.iter().any(|h| h.1 == Hit::Account) && texts(&p).contains(&"欧服 · gasomeeuro ▸"), "{:?}", texts(&p));
}

#[test]
fn a_clan_battles_alerts_are_told() {
    let says = |kind: &str, value| Alert { account: 1, ally: true, kind: kind.into(), value }.says().map(|s| format!("{} {}", s.0, s.1)).unwrap();
    assert_eq!([says("torpedoed", 2.0), says("hurt", 0.52), says("fired", 0.31)], ["吃雷 2 条", "血量骤降 52%", "输出偏低 命中31%"]);
    assert_eq!([says("ap", 0.41), says("focused", 0.5), says("one_ship", 0.62), says("sunk_in_one", 0.7)], ["吃AP 41%", "被集火 50%", "单舰重创 62%", "一波回港 70%"]);
}

#[test]
fn the_mini_panel_shows_the_bands_picked_in_their_order_and_the_settled_damage_after() {
    use crate::view::{Band, Layout, BANDS_MINI, mini_size};
    // the layout file: a layout.json from before has the four of old; a band this version does not know is left out
    assert_eq!(serde_json::from_str::<Layout>(r#"{"figs": []}"#).unwrap().mini, BANDS_MINI);
    // Own and Ships were bands until the user dropped them (2026-12-17: "这俩不需要")
    let l: Layout = serde_json::from_str(r#"{"mini": ["Own", "Clock", "Mate1", "Ships", "Carry", "Sink", "Why"]}"#).unwrap();
    assert_eq!(l.mini, [Some(Band::Mate1), Some(Band::Carry), Some(Band::Sink), Some(Band::Why), None, None, None]);
    // the window is as tall as its bands: 202 for the four of old and 沉没风险
    assert_eq!(mini_size(&BANDS_MINI), MINI);
    assert_eq!(mini_size(&[None; 7]).1, 52.0);
    assert_eq!(mini_size(&l.mini).1, 52.0 + 4.0 * 28.0);

    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let id = |p: &crate::view::Player| -> i64 { p.account_id.clone().unwrap().parse().unwrap() };
    let allies = &m.battle.as_ref().unwrap().allies.players;
    let me = allies.iter().find(|p| p.is_self).unwrap();
    let mate = allies.iter().find(|p| !p.is_self).unwrap();
    let (me_id, mate_id, mate_name) = (id(me), id(mate), mate.name.clone());
    use radar_core::live::divisions as div;
    let frame = m.frame.as_mut().unwrap();
    frame.divisions = vec![div::Division { ally: true, accounts: vec![mate_id, me_id], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
    frame.own = Some(Own { with: 0.6, without: 0.4, target: 1e5, dealt: 2e4, division: true, even: Some(1.5e5), sure: None, credit: 0.0 });
    m.swings = vec![Swing { to: 300.0, p0: 0.5, p1: 0.62, causes: vec![Cause { kind: "sink".into(), account: Some(mate_id), ally: Some(false), zone: None, owner: None, hp: Some((0.4, 0.0)), seen: Some(true) }], score: vec![] }];
    m.did = vec![
        PlayerNow { account: me_id, damage: 46_000.0, exact: false, ratio: Some(0.92), band: Some(3), ..Default::default() },
        PlayerNow { account: mate_id, damage: 73_000.0, exact: false, band: Some(5), ..Default::default() },
    ];
    let bands = [Some(Band::Mate1), Some(Band::Carry), Some(Band::Why), Some(Band::Goal), None, None, None];
    let v = View { size: mini_size(&bands), prefs: Prefs { mini: bands, ..Default::default() }, ..view() };
    let p = mini(&m, &v, &Flat);
    let t = written(&p);
    for w in ["≈7.3w", "车队胜率贡献", "+20.0", "+12%", "五五开至少 车队 15.0万 (79%)"] {
        assert!(t.iter().any(|x| x == w), "{w}: {t:?}");
    }
    assert!(t.iter().any(|x| x.contains(&mate_name)), "{t:?}");
    // in the order picked: the mate above the share, the swing above the line
    let y = |w: &str| p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text.contains(w) => Some(*y), _ => None }).unwrap();
    assert!(y(&mate_name) < y("车队胜率贡献") && y("车队胜率贡献") < y("+12%") && y("+12%") < y("五五开至少"));
    assert_eq!(p.wanted, v.size.1);
    // alone, no mate band; the targets and the alert are not picked, so not drawn
    m.frame.as_mut().unwrap().divisions.clear();
    let alone = texts(&mini(&m, &v, &Flat)).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(!alone.iter().any(|x| x.contains(&mate_name)) && !alone.iter().any(|x| x.starts_with('+') && x.len() > 4 && x != "+12%" && x != "+20.0"), "{alone:?}");
    // settled: the replay's damage without the ≈, how much of the line was dealt, no swing any more
    m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts: vec![mate_id, me_id], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
    m.ended = true;
    m.did[0] = PlayerNow { account: me_id, damage: 51_000.0, exact: true, ratio: Some(1.1), band: Some(4), ..Default::default() };
    m.did[1] = PlayerNow { account: mate_id, damage: 81_000.0, exact: true, band: Some(6), ..Default::default() };
    let t = texts(&mini(&m, &v, &Flat)).into_iter().map(String::from).collect::<Vec<_>>();
    for w in ["8.1w", "已打够 88%"] {
        assert!(t.iter().any(|x| x == w), "{w}: {t:?}");
    }
    assert!(!t.iter().any(|x| x.contains('≈') || x == "+12%" || x.starts_with("五五开至少")), "{t:?}");
}

/// before the roster is in, nobody's name but the user's; off, everyone's.
#[test]
fn the_streamer_mode_draws_the_names_as_the_mod_shows_them() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let b = m.battle.as_ref().unwrap();
    let me = b.everyone().find(|p| p.is_self).unwrap().name.clone();
    let others: Vec<(String, i64)> = b.everyone().filter(|p| !p.is_self && p.status != "bot").filter_map(|p| Some((p.name.clone(), p.account_id.as_deref()?.parse().ok()?))).collect();
    let start = |n: &str| n.chars().take(4).collect::<String>();
    let shows = |t: &[&str], n: &str| t.iter().any(|x| x.contains(&start(n)));
    // the first of them kept, as a division mate is, the rest by their places in the roster
    m.frame.as_mut().unwrap().streamer = others[1..].iter().enumerate().map(|(i, (_, a))| (*a, format!("Player_{:03}", i + 3))).collect();
    let mut on = View { tab: Tab::Roster, ..view() };
    on.prefs.streamer = true;
    let p = page(&m, &on);
    let t = texts(&p);
    assert!(shows(&t, &me) && shows(&t, &others[0].0) && t.contains(&"Player_003"), "{t:?}");
    // the sample's own names are Player_02 and the like, so whole texts are compared; the mod's have three figures
    assert!(others[1..].iter().all(|(n, _)| !t.contains(&n.as_str())), "{t:?}");
    // the mod without TTaroModUtils renames the user too, by the prefix it is set to
    let my_account: i64 = b.everyone().find(|p| p.is_self).unwrap().account_id.as_deref().unwrap().parse().unwrap();
    m.frame.as_mut().unwrap().streamer.push((my_account, "Anon005".into()));
    let t = texts(&page(&m, &on)).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(t.contains(&"Anon005".to_string()) && !t.contains(&me), "{t:?}");
    // before the roster: nobody's but the user's
    m.frame.as_mut().unwrap().streamer.clear();
    let t = texts(&page(&m, &on)).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(t.iter().any(|x| x == "Player_???") && others.iter().all(|(n, _)| !t.contains(n)) && t.contains(&me), "{t:?}");
    // off: as they are
    let t = texts(&page(&m, &View { tab: Tab::Roster, ..view() })).into_iter().map(String::from).collect::<Vec<_>>();
    assert!(!t.iter().any(|x| x == "Player_???" || x == "Player_003") && t.contains(&others[1].0), "{t:?}");
}

#[test]
fn review_settings_upload_modes_overlap_stats_row_when_wrapped() {
    let p = super::page(
        &Model::default(),
        &Lists::default(),
        &View { tab: Tab::Settings, topic: Some(Topic::Share), size: (720.0, PAGE_H), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() },
        &Flat,
    );
    crate::lang::set(Lang::Zh);
    let upload3 = p.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Upload(3))).map(|h| h.0).expect("Upload(3) hit missing");
    let stats = p.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Stats)).map(|h| h.0).expect("Stats hit missing");
    let click_on_stats = (upload3.x + 10.0, stats.y + stats.h / 2.0);
    let winner = p.hits.iter().find(|h| h.0.contains(click_on_stats.0, click_on_stats.1)).map(|h| h.1);
    assert!(
        upload3.bottom() <= stats.y && winner == Some(Hit::Toggle(Toggle::Stats)),
        "wrapped Upload(3) mode checkbox overlaps 匿名统计 row and steals its clicks: \
         upload3={upload3:?}, stats={stats:?}, click_at={click_on_stats:?} hits {winner:?}"
    );
}

#[test]
fn review_pane_scroll_range_ignores_narrowed_second_pass_height() {
    let mut notes = radar_core::notes::Notes::default();
    for i in 1..=12 {
        notes.toggle(&i.to_string(), &format!("Player{i}"), "黑名单", i);
    }
    for i in 1..=5 {
        notes.custom.push(format!("t{i:02}"));
    }
    notes.custom.push("a".into());
    let found: Vec<radar_core::notes::Group> = (0..25)
        .map(|_| radar_core::notes::Group { tag: "a".repeat(18), people: vec![("1".into(), "Player1".into())] })
        .collect();

    let open_black = [Some("黑名单".to_string())];
    let opened_one = (BookSec::Tag("黑名单".into()), 1);
    let d = Lists { notes: Some(&notes), found: &found, book_open: &open_black, book: Some(&opened_one), ..Lists::default() };
    let v = View { tab: Tab::Notebook, size: (1060.0, PAGE_H), pane: down(1e5), ..view() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let pane = p.pane.expect("Notebook page should scroll");
    assert!(
        p.hits.iter().any(|h| h.1 == Hit::BookDropPerson),
        "Pass 1 ignored the 10px scrollbar narrowing of Pass 2, making pane.content ({}) too short \
         and clipping 从小本本删除 out of reach at max scroll",
        pane.content
    );
}

#[test]
fn max_scroll_shows_last_hit_on_settings_and_notebook_at_every_width() {
    let mut notes = radar_core::notes::Notes::default();
    for i in 1..=12 {
        notes.toggle(&i.to_string(), &format!("Player{i}"), "黑名单", i);
    }
    for i in 1..=10 {
        notes.custom.push(format!("tag_{i:02}"));
    }
    let found: Vec<radar_core::notes::Group> = (0..25)
        .map(|_| radar_core::notes::Group { tag: "a".repeat(18), people: vec![("1".into(), "Player1".into())] })
        .collect();
    let d = Lists { notes: Some(&notes), found: &found, ..Lists::default() };

    for w in [720.0, 840.0, 1060.0] {
        let pane_left = if super::is_compact((w, PAGE_H)) { 0.0 } else { SIDE };
        let vs = View { tab: Tab::Settings, topic: Some(Topic::Display), size: (w, 440.0), pane: down(1e5), ..view() };
        let ps = super::page(&Model::default(), &Lists::default(), &vs, &Flat);
        let pane_s = ps.pane.expect("Settings should scroll at 440");
        let (last_rect_s, last_hit_s) = ps.hits.iter().take_while(|h| h.1 != Hit::PaneBar).last().copied().expect("Settings should have body hits");
        assert_eq!(last_hit_s, Hit::Toggle(Toggle::Streamer), "Settings last hit at width {w}");
        let before = ps.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Yuyuko)).unwrap().0;
        assert!(before.y >= NAV && before.bottom() <= last_rect_s.y);
        assert!(
            last_rect_s.y >= NAV && last_rect_s.bottom() <= 440.0 && (last_rect_s.h - 48.0).abs() < 0.01 && last_rect_s.x >= pane_left && last_rect_s.right() <= pane_s.track().x,
            "Settings last hit {last_rect_s:?} not fully visible at max scroll (width {w}, pane {pane_s:?})"
        );

        // the first tag section open, and person 1 opened in it (merged onto the key-based fold state)
        let first = super::notebook_sections(&notes)[0].clone();
        let open = [first.clone()];
        let opened = (first.map_or(BookSec::Untagged, BookSec::Tag), 1);
        let vn = View { tab: Tab::Notebook, size: (w, PAGE_H), pane: down(1e5), ..view() };
        let pn = super::page(&Model::default(), &Lists { book_open: &open, book: Some(&opened), ..d }, &vn, &Flat);
        let pane_n = pn.pane.expect("Notebook should scroll at PAGE_H");
        let (last_rect_n, last_hit_n) = pn.hits.iter().take_while(|h| h.1 != Hit::PaneBar).last().copied().expect("Notebook should have body hits");
        assert_eq!(last_hit_n, Hit::BookDropPerson, "Notebook last hit at width {w}");
        assert!(
            last_rect_n.y >= NAV && last_rect_n.bottom() <= PAGE_H && (last_rect_n.h - LH - S1).abs() < 0.01 && last_rect_n.x >= pane_left && last_rect_n.right() <= pane_n.track().x,
            "Notebook last hit {last_rect_n:?} not fully visible at max scroll (width {w}, pane {pane_n:?})"
        );
    }
}

#[test]
fn review_delete_confirm_title_fails_translation_for_long_cjk_tag_or_name() {
    let mut notes = radar_core::notes::Notes::default();
    notes.make("1", "戦艦大和の艦長さん", "亚服开黑车队分组", 10);
    notes.make("2", "Bob", "排位", 20);
    let d = Lists { notes: Some(&notes), ..Lists::default() };

    for lang in [Lang::En, Lang::Ja, Lang::Tw] {
        let drop_tag = super::page(
            &Model::default(),
            &Lists { drop_tag: Some("亚服开黑车队分组"), ..d },
            &View { tab: Tab::Notebook, size: (1060.0, PAGE_H), prefs: Prefs { lang, ..Default::default() }, mod_ask: Some(Ask::DropTag), ..view() },
            &Flat,
        );
        let t_tag = texts(&drop_tag);
        assert!(
            !t_tag.iter().any(|s| s.contains("删掉标签「")),
            "DropTag title remained in Simplified Chinese for {lang:?}: {t_tag:?}"
        );

        let drop_person = super::page(
            &Model::default(),
            &d,
            &View { tab: Tab::Notebook, size: (1060.0, PAGE_H), prefs: Prefs { lang, ..Default::default() }, mod_ask: Some(Ask::DropPerson(1)), ..view() },
            &Flat,
        );
        let t_person = texts(&drop_person);
        assert!(
            !t_person.iter().any(|s| s.contains("从小本本删除 ")),
            "DropPerson title remained in Simplified Chinese for {lang:?}: {t_person:?}"
        );
    }

    let custom_match = super::page(
        &Model::default(),
        &Lists { drop_tag: Some("排位"), ..d },
        &View { tab: Tab::Notebook, size: (1060.0, PAGE_H), prefs: Prefs { lang: Lang::En, ..Default::default() }, mod_ask: Some(Ask::DropTag), ..view() },
        &Flat,
    );
    let t_custom = texts(&custom_match);
    crate::lang::set(Lang::Zh);
    assert!(
        t_custom.iter().any(|s| s.contains("排位")) && !t_custom.iter().any(|s| s.contains("Ranked")),
        "custom tag \"排位\" was wrongly translated via lang.json in DropTag confirm title: {t_custom:?}"
    );
}

#[test]
fn review_settings_data_card_heading_translated_as_numbers_in_english() {
    let p = super::page(
        &Model::default(),
        &Lists::default(),
        &View { tab: Tab::Settings, size: (1060.0, 1500.0), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() },
        &Flat,
    );
    crate::lang::set(Lang::Zh);
    let pane_numbers: Vec<(&str, f32)> = p
        .scene
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            Kind::Text { text, y, .. } if *y >= NAV && text == "Numbers" => Some((text.as_str(), *y)),
            _ => None,
        })
        .collect();
    assert!(
        pane_numbers.is_empty(),
        "Settings 数据 card heading was translated as \"Numbers\" (from Tab::Numbers) instead of \"Data\": {pane_numbers:?}"
    );
}

fn roomy_boundary_roster() -> Model {
    use radar_core::live::divisions as div;
    let mut b = fixture();
    b.allies.players.extend(b.allies.players.clone());
    b.enemies.players.extend(b.enemies.players.clone());
    let sample_overall = b.allies.players.iter().find_map(|p| p.overall.clone()).expect("fixture overall");
    for (i, p) in b.allies.players.iter_mut().enumerate() {
        p.account_id = Some(format!("{}", 1001 + i));
        p.status = "ready".into();
        p.pending.clear();
        p.is_self = false;
        p.flags = Flags::default();
        p.score = Some(if i < 10 { 2000.0 } else { 1000.0 });
        p.overall.get_or_insert_with(|| sample_overall.clone());
    }
    for (i, p) in b.enemies.players.iter_mut().enumerate() {
        p.account_id = Some(format!("{}", 2001 + i));
        p.status = "ready".into();
        p.pending.clear();
        p.is_self = false;
        p.flags = Flags::default();
        p.score = Some(1000.0);
        p.overall.get_or_insert_with(|| sample_overall.clone());
    }
    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    let frame = m.frame.as_mut().unwrap();
    frame.pulls = (1001..=1010).map(|account| div::PlayerPull { account, points: 5.0 }).collect();
    frame.divisions = vec![
        div::Division { ally: true, accounts: vec![1001, 1002], points: 2.0, record: None, kind: div::Kind::Plain, core: None },
        div::Division { ally: true, accounts: vec![1003, 1004], points: 2.0, record: None, kind: div::Kind::Plain, core: None },
        div::Division { ally: true, accounts: vec![1005, 1006], points: 2.0, record: None, kind: div::Kind::Plain, core: None },
    ];
    m
}

#[test]
fn review2_narrowed_pass_shrinking_below_viewport_returns_unscrollable_overflow() {
    let m = roomy_boundary_roster();
    // At w=1052: wide half=382 >= ROOMY(380) -> roomy header (+32px) -> bottom=724 > PAGE_H(720), content=693 > area.h(667).
    // Narrowed by BAR=10: half=377 < ROOMY(380) -> compact header -> bottom=692, content=661 < area.h(667) -> pane flips to None.
    let v = View { tab: Tab::Roster, size: (1052.0, PAGE_H), ..view() };
    let p = super::page(&m, &Lists::default(), &v, &Flat);
    let card_bottom = p
        .scene
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            Kind::Fill { rect, color, .. } if *color == WHITE && rect.x >= SIDE => Some(rect.bottom()),
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(
        p.pane.is_some() || card_bottom <= PAGE_H,
        "narrowed Pass 2 shrank Roster across ROOMY so pane flipped to None, leaving Pass 1's overflowing \
         wide card (bottom={card_bottom:.1} > PAGE_H={PAGE_H}) unclipped and with no scrollbar (pane={:?})",
        p.pane
    );
}

#[test]
fn page_scroll_pass_invariant_across_widths() {
    let roster_m = roomy_boundary_roster();

    let mut notes = radar_core::notes::Notes::default();
    for i in 1..=12 {
        notes.toggle(&i.to_string(), &format!("Player{i}"), "黑名单", i);
    }
    for i in 1..=10 {
        notes.custom.push(format!("tag_{i:02}"));
    }
    let found: Vec<radar_core::notes::Group> = (0..25)
        .map(|_| radar_core::notes::Group { tag: "a".repeat(18), people: vec![("1".into(), "Player1".into())] })
        .collect();
    let first = super::notebook_sections(&notes)[0].clone();
    let open = [first.clone()];
    let opened = (first.map_or(BookSec::Untagged, BookSec::Tag), 1);
    let notebook_d = Lists { notes: Some(&notes), found: &found, book_open: &open, book: Some(&opened), ..Lists::default() };

    let card_bottom = |p: &Page| {
        p.scene
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                Kind::Fill { rect, color, .. } if *color == WHITE && rect.x >= SIDE => Some(rect.bottom()),
                _ => None,
            })
            .fold(0.0f32, f32::max)
    };

    let empty_m = Model::default();
    let empty_d = Lists::default();
    let cases: [(&str, &Model, &Lists, Tab); 3] = [
        ("阵容", &roster_m, &empty_d, Tab::Roster),
        ("设置", &empty_m, &empty_d, Tab::Settings),
        ("小本本", &empty_m, &notebook_d, Tab::Notebook),
    ];

    let mut roster_saw_none = false;
    let mut roster_saw_some = false;

    for (name, m, d, tab) in cases {
        let base_view = View { tab, prefs: Prefs { ape: false, ..Prefs::default() }, ..view() };
        for w_int in (crate::app::MIN.0 as usize..=1200).step_by(2) {
            let w = w_int as f32;
            let p0 = super::page(m, d, &View { size: (w, PAGE_H), ..base_view }, &Flat);
            if let Some(bar) = p0.pane {
                if tab == Tab::Roster {
                    roster_saw_some = true;
                }
                let p_max = super::page(m, d, &View { size: (w, PAGE_H), pane: down(1e5), ..base_view }, &Flat);
                assert_eq!(p_max.pane, Some(bar), "{name} width {w}: bar mismatch at max scroll");

                let full = super::page(m, d, &View { size: (w - BAR, 4000.0), ..base_view }, &Flat);
                assert!(full.pane.is_none(), "{name} width {w}: reference tall page should not scroll");

                let (ref_rect, ref_hit) = full
                    .hits
                    .iter()
                    .copied()
                    // of the pane: the links at the foot are the left column's
                    .filter(|(r, hit)| r.y >= NAV && !matches!(hit, Hit::Foot(_)))
                    .max_by(|(a, _), (b, _)| a.bottom().total_cmp(&b.bottom()))
                    .unwrap_or_else(|| panic!("{name} width {w}: reference should have body hits"));

                let max_body_hits: Vec<_> = p_max.hits.iter().copied().take_while(|h| h.1 != Hit::PaneBar).collect();
                let (shown_rect, _) = max_body_hits
                    .iter()
                    .copied()
                    .filter(|(_, h)| *h == ref_hit)
                    .max_by(|(a, _), (b, _)| a.bottom().total_cmp(&b.bottom()))
                    .unwrap_or_else(|| {
                        panic!("{name} width {w}: bottom-most hit {ref_hit:?} missing at max scroll (bar={bar:?})")
                    });
                assert!(
                    shown_rect.y >= NAV
                        && shown_rect.bottom() <= PAGE_H
                        && (shown_rect.h - ref_rect.h).abs() < 0.01
                        && shown_rect.x >= if super::is_compact((w, PAGE_H)) { 0.0 } else { SIDE }
                        && shown_rect.right() <= bar.track().x,
                    "{name} width {w}: bottom-most hit {ref_hit:?} ({shown_rect:?}, expected h={}) not fully visible at max scroll (bar={bar:?})",
                    ref_rect.h
                );

                let (last_rect, last_hit) = max_body_hits
                    .last()
                    .copied()
                    .unwrap_or_else(|| panic!("{name} width {w}: max scroll should have body hits"));
                assert!(
                    last_rect.y >= NAV && last_rect.bottom() <= PAGE_H,
                    "{name} width {w}: last body hit {last_hit:?} ({last_rect:?}) out of viewport at max scroll"
                );
            } else {
                if tab == Tab::Roster {
                    roster_saw_none = true;
                }
                for (r, hit) in &p0.hits {
                    assert!(
                        r.bottom() <= PAGE_H,
                        "{name} width {w}: unclipped hit {hit:?} ({r:?}) overflows PAGE_H={PAGE_H}"
                    );
                }
                let bottom = card_bottom(&p0);
                assert!(
                    bottom <= PAGE_H,
                    "{name} width {w}: unclipped card bottom ({bottom:.1}) > PAGE_H={PAGE_H}"
                );

                let p_down = super::page(m, d, &View { size: (w, PAGE_H), pane: down(1e5), ..base_view }, &Flat);
                assert!(
                    p_down.pane.is_none(),
                    "{name} width {w}: pane should stay None when already scrolled"
                );
                for (r, hit) in &p_down.hits {
                    assert!(
                        r.bottom() <= PAGE_H,
                        "{name} width {w}: scrolled-to-fit hit {hit:?} ({r:?}) overflows PAGE_H={PAGE_H}"
                    );
                }
                let down_bottom = card_bottom(&p_down);
                assert!(
                    down_bottom <= PAGE_H,
                    "{name} width {w}: scrolled-to-fit card bottom ({down_bottom:.1}) > PAGE_H={PAGE_H}"
                );
            }
        }
    }

    assert!(
        roster_saw_none || roster_saw_some,
        "Roster width sweep should exercise at least one scroll state (none={roster_saw_none}, some={roster_saw_some})"
    );
    assert!(roster_saw_some, "12v12 roster with divisions should scroll at PAGE_H");
}

#[test]
fn review2_share_dialog_upload_modes_overlap_stats_and_relay() {
    let overlaps = |a: Rect, b: Rect| a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
    let card_of = |p: &Page| {
        p.scene
            .items
            .iter()
            .find_map(|i| match &i.kind {
                Kind::Fill { rect, color, .. } if i.id.0 == "share" && *color == WHITE => Some(*rect),
                _ => None,
            })
            .expect("share white card")
    };

    // 1. Even on a single strip with Flat, 34px row step vs 40px hit rects causes 6px overlaps with both Relay and Stats.
    let p1 = super::page(
        &Model::default(),
        &Lists::default(),
        &View { share_ask: true, size: (720.0, PAGE_H), ..view() },
        &Flat,
    );
    let relay = p1.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Relay)).map(|h| h.0).expect("Relay hit");
    let up0 = p1.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Upload(0))).map(|h| h.0).expect("Upload(0) hit");
    let stats1 = p1.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Stats)).map(|h| h.0).expect("Stats hit");
    let shared1 = p1.hits.iter().find(|h| h.1 == Hit::Shared).map(|h| h.0).expect("Shared hit");
    let card1 = card_of(&p1);
    for (i, &(ra, ha)) in p1.hits.iter().enumerate() {
        for &(rb, hb) in &p1.hits[i + 1..] {
            assert!(!overlaps(ra, rb), "single-strip share hits overlap: {ha:?} ({ra:?}) vs {hb:?} ({rb:?})");
        }
    }
    assert!(shared1.bottom() + 24.0 <= card1.bottom() + 0.5, "shared1={shared1:?} card1={card1:?}");

    // 2. When mode labels wrap to 2 strips (e.g. Japanese font 1.1x wider than Flat), settings::modes steps by 40px
    // while share() only advances by 34px * strips, so strip 1 overlaps 匿名统计 by 12px and steals clicks on its box.
    struct WideJa;
    impl TextMeasure for WideJa {
        fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
            Flat.width(text, face, size, weight) * 1.1
        }
    }
    let p2 = super::page(
        &Model::default(),
        &Lists::default(),
        &View { share_ask: true, size: (720.0, PAGE_H), prefs: Prefs { lang: Lang::Ja, ..Default::default() }, ..view() },
        &WideJa,
    );
    crate::lang::set(Lang::Zh);
    let up3 = p2.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Upload(3))).map(|h| h.0).expect("Upload(3) hit");
    let stats2 = p2.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Stats)).map(|h| h.0).expect("Stats hit");
    let shared2 = p2.hits.iter().find(|h| h.1 == Hit::Shared).map(|h| h.0).expect("Shared hit");
    let card2 = card_of(&p2);
    let click_stats_box_top = (up3.x + 10.0, stats2.y + 10.0);
    let winner = p2.hits.iter().find(|h| h.0.contains(click_stats_box_top.0, click_stats_box_top.1)).map(|h| h.1);
    for (i, &(ra, ha)) in p2.hits.iter().enumerate() {
        for &(rb, hb) in &p2.hits[i + 1..] {
            assert!(!overlaps(ra, rb), "wrapped 2-strip share hits overlap: {ha:?} ({ra:?}) vs {hb:?} ({rb:?})");
        }
    }
    assert!(card2.h > card1.h && shared2.bottom() + 24.0 <= card2.bottom() + 0.5, "card1={card1:?} card2={card2:?} shared2={shared2:?}");

    assert!(
        relay.bottom() <= up0.y && up0.bottom() <= stats1.y && up3.bottom() <= stats2.y && winner == Some(Hit::Toggle(Toggle::Stats)),
        "first-start share() dialog sizes mode strips by 34px instead of 40px: single-strip relay={relay:?} \
         upload0={up0:?} stats={stats1:?}; wrapped 2-strip upload3={up3:?} stats={stats2:?} click@{click_stats_box_top:?} -> {winner:?}"
    );
}

#[test]
fn review2_settings_import_row_unread_text_overlaps_label() {
    let got = answer();
    let history = logged(&got);
    let fresh = Got { answer: recent::Answer { unread_before: Some("20261217_200000".into()), ..got.answer.clone() }, down: false };
    let d = lists(&fresh, &history);
    let find_row = |p: &Page, label_text: &str, full_text: &str| {
        let (lx, ly, lsize, lweight) = p
            .scene
            .items
            .iter()
            .find_map(|i| match &i.kind {
                Kind::Text { text, x, y, size, weight, .. } if text == label_text => Some((*x, *y, *size, *weight)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label {label_text:?}"));
        let (drawn, rx, rsize, rweight) = p
            .scene
            .items
            .iter()
            .find_map(|i| match &i.kind {
                Kind::Text { text, x, y, align, size, weight, .. }
                    if (*y - ly).abs() < 6.0
                        && *align == Align::Right
                        && (text == full_text
                            || text.strip_suffix('…').is_some_and(|head| !head.is_empty() && full_text.starts_with(head))) =>
                {
                    Some((text.as_str(), *x, *size, *weight))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing right-aligned text for {full_text:?}"));
        let label_right = lx + Flat.width(label_text, Style::face(Font::Ui), lsize, lweight);
        let say_left = rx - Flat.width(drawn, Style::face(Font::Ui), rsize, rweight);
        (drawn.to_owned(), label_right, say_left, rweight)
    };

    for (lang, w, label_text, unread_text) in [
        (Lang::Ja, 840.0, "リプレイ取込", "古いリプレイは読み込みません。ここで直近 30 日分を補完 ›"),
        (Lang::Ja, 720.0, "リプレイ取込", "古いリプレイは読み込みません。ここで直近 30 日分を補完 ›"),
        (Lang::En, 720.0, "Import Replays", "Older replays are not read; tap to fill 30 days ›"),
    ] {
        let v = View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (w, PAGE_H), prefs: Prefs { lang, ..Default::default() }, ..view() };
        let p = super::page(&Model::default(), &d, &v, &Flat);
        crate::lang::set(Lang::Zh);
        let (_drawn, label_right, say_left, _) = find_row(&p, label_text, unread_text);
        let pane_left = if super::is_compact((w, PAGE_H)) { 0.0 } else { SIDE };
        assert!(
            say_left >= label_right + 8.0 && say_left >= pane_left + 26.0,
            "导入录像 row right-aligned UNREAD text uses pen.text without ellipsis and overlaps the left label \
             in {lang:?} at width {w}: label_right={label_right:.1}, say_left={say_left:.1}, card_left={:.1}",
            pane_left + 26.0
        );
    }

    // At 1060 wide in Chinese, the bold first-start UNREAD text must still fit uncut and remain readable.
    let v_zh = View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (1060.0, PAGE_H), prefs: Prefs { lang: Lang::Zh, ..Default::default() }, ..view() };
    let p_zh = super::page(&Model::default(), &d, &v_zh, &Flat);
    let (drawn_zh, label_right_zh, say_left_zh, weight_zh) = find_row(&p_zh, "导入录像", settings::UNREAD);
    assert_eq!(drawn_zh, settings::UNREAD);
    assert_eq!(weight_zh, 600);
    assert!(say_left_zh >= label_right_zh + 8.0, "zh 1060: label_right={label_right_zh:.1} say_left={say_left_zh:.1}");

    // At 720 wide in Japanese, progress and last-import result texts must also stay clear of the label.
    let importing = Got {
        answer: recent::Answer { import: Some(recent::Import { phase: "fill".into(), done: 123, total: 1024, waiting: vec![] }), ..got.answer.clone() },
        down: false,
    };
    let done_got = Got {
        answer: recent::Answer { import_last: Some(recent::ImportLast { filled: 12, left: 3, ..Default::default() }), ..got.answer.clone() },
        down: false,
    };
    let refused = Got { answer: recent::Answer { import_last: Some(recent::ImportLast { refused: true, ..Default::default() }), ..got.answer.clone() }, down: false };
    for (g, full_zh) in [(&importing, "正在导入（123 / 1 024）"), (&done_got, "补了 12 局，3 局没查到 · 再补 ›"), (&refused, "没导入，数据目录写不了 · 再试 ›")] {
        crate::lang::set(Lang::Ja);
        let full_ja = crate::lang::t(full_zh);
        crate::lang::set(Lang::Zh);
        let v_ja = View { tab: Tab::Settings, topic: Some(Topic::Replays), size: (720.0, PAGE_H), prefs: Prefs { lang: Lang::Ja, ..Default::default() }, ..view() };
        let p_ja = super::page(&Model::default(), &lists(g, &history), &v_ja, &Flat);
        crate::lang::set(Lang::Zh);
        let (_drawn, label_right, say_left, _) = find_row(&p_ja, "リプレイ取込", &full_ja);
        assert!(say_left >= label_right + 8.0 && say_left >= SIDE + 26.0, "ja 720 {full_ja:?}: label_right={label_right:.1} say_left={say_left:.1}");
    }
}

#[test]
fn audit_u18_2_strength_tags_use_individual_pull() {
    use radar_core::live::divisions::PlayerPull;
    let b = fixture();
    let mut base = b.allies.players[1].clone();
    base.flags = Flags::default();
    base.is_self = false;
    base.status = "ready".into();
    let account: i64 = base.account_id.as_ref().unwrap().parse().unwrap();

    let model_with_pull = |points: f64| {
        // a ranked battle: a random one goes by 个人实力 (random_strength_tags_come_with_p13_and_never_from_the_pull)
        let mut m = Model { battle: Some(Battle { mode: "ranked".into(), ..b.clone() }), ..Default::default() };
        play(&mut m);
        m.frame.as_mut().unwrap().pulls = vec![PlayerPull { account, points }];
        m
    };

    // pull >= 12.0 -> 神佬 (with 1-decimal rounding matching log_pack / UI display)
    assert_eq!(super::roster::tags_in(&model_with_pull(12.0), &base), ["神佬"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(11.99), &base), ["神佬"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(15.3), &base), ["神佬"]);
    // 8.0 <= pull < 12.0 -> 大佬
    assert_eq!(super::roster::tags_in(&model_with_pull(8.0), &base), ["大佬"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(7.99), &base), ["大佬"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(11.94), &base), ["大佬"]);
    // -8.0 <= pull < 8.0 -> no strength tag
    for mid in [-8.01, -8.0, -4.0, 0.0, 4.0, 7.94] {
        assert!(super::roster::tags_in(&model_with_pull(mid), &base).is_empty(), "mid={mid}");
    }
    // pull < -8.0 -> 团队短板
    assert_eq!(super::roster::tags_in(&model_with_pull(-8.06), &base), ["团队短板"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(-12.0), &base), ["团队短板"]);

    // super_boss precedence over both 神佬 and 大佬
    let mut star = base.clone();
    star.flags.super_boss = true;
    assert_eq!(super::roster::tags_in(&model_with_pull(14.0), &star), ["超级大佬"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(9.0), &star), ["超级大佬"]);

    // hidden / unavailable / not-found profile excluded even when PlayerPull exists
    let mut hidden = base.clone();
    hidden.overall = None;
    hidden.status = "hidden".into();
    assert!(super::roster::tags_in(&model_with_pull(14.0), &hidden).is_empty());
    assert!(super::roster::tags_in(&model_with_pull(-10.0), &hidden).is_empty());
    let mut ready_no_overall = base.clone();
    ready_no_overall.overall = None;
    assert!(super::roster::tags_in(&model_with_pull(14.0), &ready_no_overall).is_empty());
    let mut not_ready = base.clone();
    not_ready.status = "unavailable".into();
    assert!(super::roster::tags_in(&model_with_pull(14.0), &not_ready).is_empty());

    // missing pulls (pre-frame or CW empty pulls) shows no strength tags even with high/low PR
    let mut high_pr = base.clone();
    high_pr.score = Some(2600.0);
    assert!(super::roster::tags_in(&Model::default(), &high_pr).is_empty());
    let mut cw = Model { battle: Some(b.clone()), ..Default::default() };
    cw.battle.as_mut().unwrap().mode = "clan".into();
    play(&mut cw);
    cw.frame.as_mut().unwrap().pulls.clear();
    assert!(super::roster::tags_in(&cw, &high_pr).is_empty());

    // the user himself has every tag but 团队短板 (2026-12-30)
    let mut me = base.clone();
    me.is_self = true;
    for (pts, want) in [(14.0, &["神佬"][..]), (9.0, &["大佬"]), (-10.0, &[])] {
        assert_eq!(super::roster::tags_in(&model_with_pull(pts), &me), want, "pts={pts}");
    }

    // novice and afk_bot excluded from 不如脚本; afk_bot excluded from 大佬/神佬
    let mut novice = base.clone();
    novice.flags.novice = true;
    assert_eq!(super::roster::tags_in(&model_with_pull(-10.0), &novice), ["新手"]);
    let mut bot = base.clone();
    bot.flags.afk_bot = true;
    assert_eq!(super::roster::tags_in(&model_with_pull(-10.0), &bot), ["脚本"]);
    assert_eq!(super::roster::tags_in(&model_with_pull(14.0), &bot), ["脚本"]);

    // updated tips translate in every language without leaving Chinese in English
    for key in ["tag_legend", "tag_boss", "tag_worse", "tag_p13_legend", "tag_p13_boss", "tag_p13_worst"] {
        let tip = super::TIPS[key].as_str();
        for lang in [Lang::En, Lang::Ja, Lang::Tw] {
            crate::lang::set(lang);
            let t = crate::lang::t(tip);
            assert_ne!(t, tip, "{key} {lang:?}");
            if lang == Lang::En {
                assert!(!t.chars().any(|c| c >= '\u{2e80}'), "{key}: {t}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn audit_u18_3_ship_win_and_damage_coloured_by_what_they_show() {
    let mut b = fixture();
    let render = |b: &Battle| {
        let m = Model { battle: Some(b.clone()), ..Default::default() };
        // Verify the ship's full colour scale on the primary line, now the 单船优先 preset.
        // At 1148 px the outer contribution column and all six nominal-size cells fit.
        let prefs = Prefs { figs: crate::view::ship_first(), ..Default::default() };
        page(&m, &View { tab: Tab::Roster, size: (1148.0, 1200.0), open: Some((false, 1)), prefs, ..view() })
    };
    let color_of = |p: &Page, text: &str, size: f32| {
        p.scene
            .items
            .iter()
            .find_map(|i| match &i.kind {
                Kind::Text { text: t, size: s, color, .. } if i.id.0 == "a1" && t == text && (*s - size).abs() < 0.1 => Some(*color),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {text:?} at size {size} in section a1"))
    };
    let red = Color::hex(0xcd3333, 1.0);
    // Random Battles: count, win rate and damage stay neutral in the roster and detail card below 20 games.
    for battles in [1.0, 19.0] {
        b.allies.players[1].ship_stats = Some(crate::battle::ShipStats {
            avg_frags: None,
            survival: None,
            battles,
            win_rate: Some(100.0),
            avg_damage: Some(8000.0),
            damage_ratio: Some(0.1),
            damage_ratio_adj: Some(1.05),
        });
        let p = render(&b);
        let n = format!("{battles:.0}");
        assert_eq!(color_of(&p, &n, 13.0), INK);
        assert_eq!(color_of(&p, &n, 17.0), INK);
        assert_eq!(color_of(&p, "100.0%", 13.0), INK, "roster ship WR at {battles} battles");
        assert_eq!(color_of(&p, "100.0%", 17.0), INK, "card ship WR at {battles} battles");
        assert_eq!(color_of(&p, "0.8w", 13.0), INK, "roster ship damage at {battles} battles");
        assert_eq!(color_of(&p, "0.8万", 17.0), INK, "card ship damage at {battles} battles");
    }
    // 20 and 30 battles: graded by the eight-level scale in both roster and card, the damage by the raw ratio it
    // shows (0.70 red although shrunk 1.45), the shrunk one only for a log without the raw ratio
    let cyan = Color::hex(0x177a93, 1.0);
    let purple = Color::hex(0x793db6, 1.0);
    for (battles, raw, dmg) in [(20.0, Some(0.70), red), (30.0, None, purple)] {
        b.allies.players[1].ship_stats = Some(crate::battle::ShipStats {
            avg_frags: None,
            survival: None,
            battles,
            win_rate: Some(57.0),
            avg_damage: Some(110000.0),
            damage_ratio: raw,
            damage_ratio_adj: Some(1.45),
        });
        let p = render(&b);
        let n = format!("{battles:.0}");
        assert_eq!(color_of(&p, &n, 13.0), INK);
        assert_eq!(color_of(&p, &n, 17.0), INK);
        assert_eq!(color_of(&p, "57.0%", 13.0), cyan, "roster ship WR at {battles} battles");
        assert_eq!(color_of(&p, "57.0%", 17.0), cyan, "card ship WR at {battles} battles");
        assert_eq!(color_of(&p, "11.0w", 13.0), dmg, "roster ship damage at {battles} battles");
        assert_eq!(color_of(&p, "11.0万", 17.0), dmg, "card ship damage at {battles} battles");
    }
}

#[test]
fn ranked_strength_marks_still_follow_pull_when_available() {
    use radar_core::live::divisions::PlayerPull;
    let b = fixture();
    let mut p = b.allies.players[1].clone();
    p.flags = Flags::default();
    p.is_self = false;
    p.status = "ready".into();
    p.ranked = Some(Ranked {
        eq: Some(RankEquiv { win_rate: Some(49.5), score: Some(2150.0), ..Default::default() }),
        ..Default::default()
    });
    let account: i64 = p.account_id.as_ref().unwrap().parse().unwrap();
    let mut m = Model { battle: Some(Battle { mode: "ranked".into(), ..b }), ..Default::default() };
    play(&mut m);
    m.frame.as_mut().unwrap().pulls = vec![PlayerPull { account, points: 9.0 }];
    assert_eq!(super::roster::tags_in(&m, &p), ["大佬"]);
    m.frame.as_mut().unwrap().pulls = vec![PlayerPull { account, points: 12.5 }];
    assert_eq!(super::roster::tags_in(&m, &p), ["神佬"]);
}

#[test]
fn of_past_frame_pulls_preserve_strength_tags_and_forecast() {
    use radar_core::live::divisions::PlayerPull;
    let mut b = fixture();
    b.mode = "ranked".into();
    let p = &mut b.allies.players[1];
    p.flags = Flags { division_carried: true, ..Flags::default() };
    p.is_self = false;
    p.status = "ready".into();
    let account: i64 = p.account_id.as_ref().unwrap().parse().unwrap();
    let past = crate::battle::Past {
        replay_id: None,
        recovery: None,
        id: "20261220_120000".into(),
        battle: b,
        result: Some(crate::battle::Outcome::Win),
        duration: Some(600.0),
        account: None,
    };
    let mut m = Model::of_past(&past);
    m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points: 12.4 }];
    assert_eq!(super::roster::tags_in(&m, &m.battle.as_ref().unwrap().allies.players[1]), ["神佬"]);
    assert_eq!(m.p(), m.forecast());
    // a random battle of the history keeps what was written with it, and one from before has nothing made up
    let b = m.battle.as_mut().unwrap();
    b.mode = "pvp".into();
    assert!(super::roster::tags_in(&m, &m.battle.as_ref().unwrap().allies.players[1]).is_empty());
    let p = &mut m.battle.as_mut().unwrap().allies.players[1];
    (p.p13, p.overall.as_mut().unwrap().battles) = (p13(5), 300.0); // by the pull he would be 神佬
    assert_eq!(super::roster::tags_in(&m, &m.battle.as_ref().unwrap().allies.players[1]), ["大佬"]);
}

#[test]
fn review3_share_dialog_overflows_min_window_and_clips_ok_button() {
    struct WideJa;
    impl TextMeasure for WideJa {
        fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
            Flat.width(text, face, size, weight) * 1.1
        }
    }
    struct VeryWideJa;
    impl TextMeasure for VeryWideJa {
        fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
            Flat.width(text, face, size, weight) * 2.0
        }
    }

    let overlaps = |a: Rect, b: Rect| a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
    let card_of = |p: &Page| {
        p.scene
            .items
            .iter()
            .find_map(|i| match &i.kind {
                Kind::Fill { rect, color, .. } if i.id.0 == "share" && *color == WHITE => Some(*rect),
                _ => None,
            })
            .expect("share white card")
    };

    let min = crate::app::MIN;
    let check = |label: &str, lang: Lang, measure: &dyn TextMeasure| -> Option<(Page, String)> {
        let p = super::page(
            &Model::default(),
            &Lists::default(),
            &View { share_ask: true, size: min, prefs: Prefs { lang, ..Default::default() }, ..view() },
            measure,
        );
        crate::lang::set(Lang::Zh);
        let card = card_of(&p);
        let shared = p.hits.iter().find(|h| h.1 == Hit::Shared).map(|h| h.0);
        let ok_fits = shared.is_some_and(|r| r.h >= 35.5 && r.bottom() <= min.1 + 0.5);
        let fits_bounds = card.x >= 0.0 && card.right() <= min.0 + 0.5 && card.y >= 0.0 && card.bottom() <= min.1 + 0.5;
        let mut overlap_msg = None;
        for (i, &(ra, ha)) in p.hits.iter().enumerate() {
            for &(rb, hb) in &p.hits[i + 1..] {
                if overlaps(ra, rb) {
                    overlap_msg = Some(format!("{label}: hits overlap {ha:?} ({ra:?}) vs {hb:?} ({rb:?})"));
                    break;
                }
            }
            if overlap_msg.is_some() {
                break;
            }
        }
        if let Some(msg) = overlap_msg {
            Some((p, msg))
        } else if !fits_bounds || !ok_fits {
            Some((
                p,
                format!(
                    "{label}: card={card:?} (bottom={:.1}, min={min:?}), Hit::Shared={shared:?}",
                    card.bottom(),
                ),
            ))
        } else {
            None
        }
    };

    let mut bad = Vec::new();
    for (label, lang) in [("Zh", Lang::Zh), ("Tw", Lang::Tw), ("En", Lang::En), ("Ja(Flat)", Lang::Ja)] {
        if let Some((_, msg)) = check(label, lang, &Flat) {
            bad.push(msg);
        }
    }
    if let Some((_, msg)) = check("Ja(WideJa)", Lang::Ja, &WideJa) {
        bad.push(msg);
    }
    if let Some((_, msg)) = check("Ja(VeryWideJa 2-strip)", Lang::Ja, &VeryWideJa) {
        bad.push(msg);
    }

    assert!(
        bad.is_empty(),
        "first-start share() dialog overflows app::MIN ({}x{}) or overlaps hits, clipping/hiding 确定/OK (Hit::Shared): {}",
        min.0,
        min.1,
        bad.join("; ")
    );

    // Forced 2-strip check at app::MIN: verify modes actually wrapped onto 2 strips without overflow or overlap.
    let p_wrap = super::page(
        &Model::default(),
        &Lists::default(),
        &View { share_ask: true, size: min, prefs: Prefs { lang: Lang::Ja, ..Default::default() }, ..view() },
        &VeryWideJa,
    );
    crate::lang::set(Lang::Zh);
    let up0 = p_wrap.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Upload(0))).map(|h| h.0).expect("Upload(0) hit");
    let up3 = p_wrap.hits.iter().find(|h| h.1 == Hit::Toggle(Toggle::Upload(3))).map(|h| h.0).expect("Upload(3) hit");
    assert!(up3.y >= up0.bottom(), "expected Upload(3) on a second strip: up0={up0:?} up3={up3:?}");

    // Normal 720-high window keeps the default 560-wide card.
    let p_norm = super::page(
        &Model::default(),
        &Lists::default(),
        &View { share_ask: true, size: (720.0, PAGE_H), ..view() },
        &Flat,
    );
    assert!((card_of(&p_norm).w - 560.0).abs() < 0.5, "normal height card width changed: {:?}", card_of(&p_norm));
}

#[test]
fn help_feedback_card_and_consent_states() {
    let blocked_v = View { tab: Tab::Help, size: (840.0, 1200.0), prefs: Prefs { share_asked: false, ..Prefs::default() }, ..view() };
    let blocked = super::page(&Model::default(), &Lists::default(), &blocked_v, &Flat);
    assert!(!blocked.hits.iter().any(|h| h.1 == Hit::Feedback));
    assert!(blocked.tips.iter().any(|(_, k)| *k == "help_feedback_consent"));
    assert!(blocked.hits.iter().any(|h| h.1 == Hit::HelpTab(HelpTab::Help)));
    assert!(blocked.hits.iter().any(|h| h.1 == Hit::HelpTab(HelpTab::Sponsor)));
    assert!(texts(&blocked).contains(&"帮助"));
    assert!(texts(&blocked).contains(&"赞赏"));

    let allowed_v = View { prefs: Prefs { share_asked: true, ..Prefs::default() }, ..blocked_v };
    let closed = super::page(&Model::default(), &Lists::default(), &allowed_v, &Flat);
    assert!(closed.hits.iter().any(|h| h.1 == Hit::Feedback));
    assert!(closed.tips.iter().any(|(_, k)| *k == "help_feedback"));
    let faq0_closed = closed.hits.iter().find(|h| h.1 == Hit::Help(0)).unwrap().0.y;

    let idle = FeedbackStatus::Idle;
    let empty_d = Lists { feedback: Some(FeedbackView { open: true, draft: "  \n ", remaining: 3, status: &idle }), ..Lists::default() };
    let empty_p = super::page(&Model::default(), &empty_d, &allowed_v, &Flat);
    assert!(empty_p.hits.iter().any(|h| h.1 == Hit::FeedbackInput));
    assert!(empty_p.hits.iter().any(|h| h.1 == Hit::FeedbackCancel));
    assert!(!empty_p.hits.iter().any(|h| h.1 == Hit::FeedbackSend), "blank draft disables send");
    assert!(empty_p.hits.iter().find(|h| h.1 == Hit::Help(0)).unwrap().0.y > faq0_closed + 100.0);

    let ready_d = Lists { feedback: Some(FeedbackView { open: true, draft: "建议加个功能", remaining: 2, status: &idle }), ..Lists::default() };
    let ready_p = super::page(&Model::default(), &ready_d, &allowed_v, &Flat);
    assert!(ready_p.hits.iter().any(|h| h.1 == Hit::FeedbackSend));
    assert!(texts(&ready_p).iter().any(|t| t.contains("今天还能发 2 条")));

    let quota_d = Lists { feedback: Some(FeedbackView { open: true, draft: "建议加个功能", remaining: 0, status: &FeedbackStatus::OverQuota }), ..Lists::default() };
    let quota_p = super::page(&Model::default(), &quota_d, &allowed_v, &Flat);
    assert!(!quota_p.hits.iter().any(|h| h.1 == Hit::FeedbackSend));
    assert!(texts(&quota_p).contains(&"今天已经发了 3 条，明天再来"));

    let sent_d = Lists { feedback: Some(FeedbackView { open: true, draft: "", remaining: 1, status: &FeedbackStatus::Sent("F20261218-a1b2c3d4".into()) }), ..Lists::default() };
    let sent_p = super::page(&Model::default(), &sent_d, &allowed_v, &Flat);
    assert!(texts(&sent_p).contains(&"已发送，编号 F20261218-a1b2c3d4"));

    let fail_d = Lists { feedback: Some(FeedbackView { open: true, draft: "保留这段话", remaining: 2, status: &FeedbackStatus::Failed("连不上服务器".into()) }), ..Lists::default() };
    let fail_p = super::page(&Model::default(), &fail_d, &allowed_v, &Flat);
    assert!(texts(&fail_p).contains(&"没发出去：连不上服务器，文字已保留，稍后再试"));
}

#[test]
fn nav_keeps_short_help_label_because_full_label_overflows_720() {
    let measure = &super::shots::Approx;
    let start_x = SIDE + 26.0;
    let right_edge = 720.0 - 26.0;
    let nav_room = right_edge - start_x; // 448 DIP
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        crate::lang::set(lang);
        let tabs: f32 = ["重点", "阵容", "数据"].iter().map(|s| measure.width(&crate::lang::t(s), Style::face(Font::Ui), 15.0, 600) + 12.0).sum();
        let other_links: f32 = ["小窗", "设置", "历史", "战绩", "小本本"].iter().map(|s| measure.width(&crate::lang::t(s), Style::face(Font::Ui), 15.0, 400) + 10.0).sum();
        let full_help = measure.width(&crate::lang::t("帮助和反馈"), Style::face(Font::Ui), 15.0, 600);
        if matches!(lang, Lang::En | Lang::Ja) {
            assert!(tabs + other_links + full_help > nav_room, "{lang:?} fits unexpectedly: {}", tabs + other_links + full_help);
        }
        let p = super::page(&Model::default(), &Lists::default(), &View { tab: Tab::Help, size: (720.0, PAGE_H), prefs: Prefs { lang, share_asked: true, ..Prefs::default() }, ..view() }, measure);
        let mut nav_boxes: Vec<(f32, f32, String)> = p.scene.items.iter().filter(|i| i.id.0 == "nav").filter_map(|i| match &i.kind {
            Kind::Text { text, x, align, size, weight, .. } => {
                let w = measure.width(text, Style::face(Font::Ui), *size, *weight);
                let l = match align { Align::Left => *x, Align::Center => x - w / 2.0, Align::Right => x - w };
                Some((l, l + w, text.clone()))
            }
            _ => None,
        }).collect();
        nav_boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (l, r, text) in &nav_boxes {
            assert!(*l >= start_x - 0.5 && *r <= right_edge + 0.5, "{lang:?} nav text out of bounds: {text:?} [{l:.1}, {r:.1}] vs [{start_x:.1}, {right_edge:.1}]");
        }
        for pair in nav_boxes.windows(2) {
            assert!(pair[0].1 <= pair[1].0 + 0.5, "{lang:?} nav overlap: {:?} vs {:?}", pair[0], pair[1]);
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn nav_en_720_and_1060_never_overlap_and_overflow_menu_has_all_hidden_items() {
    let measure = &super::shots::Approx;
    let plain_m = Model::default();
    let roster_m = Model { battle: Some(fixture()), ..Default::default() };
    let past_m = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(900.0))), ..Default::default() };
    let mut got = answer();
    two_accounts(&mut got, Some(1));
    let empty_d = Lists::default();
    let acc_d = Lists { recent: Some(&got), ..Lists::default() };

    let base = View { prefs: Prefs { lang: Lang::En, share_asked: true, ..Prefs::default() }, ..view() };
    let cases: [(&str, &Model, &Lists, View); 7] = [
        ("plain", &plain_m, &empty_d, View { tab: Tab::Focus, ..base }),
        ("back_recent", &past_m, &empty_d, View { tab: Tab::Focus, from: Tab::Stats, ..base }),
        ("update", &plain_m, &empty_d, View { tab: Tab::Focus, update: Update::Found, ..base }),
        ("unread_reply", &plain_m, &empty_d, View { tab: Tab::Focus, replies_unread: 2, ..base }),
        ("roster", &roster_m, &empty_d, View { tab: Tab::Roster, ..base }),
        ("all_badges_back", &past_m, &empty_d, View { tab: Tab::Focus, from: Tab::Stats, update: Update::Found, replies_unread: 1, mini_open: true, ..base }),
        ("stats_account", &plain_m, &acc_d, View { tab: Tab::Stats, update: Update::Found, replies_unread: 1, ..base }),
    ];

    let all_links = [
        Hit::Mini,
        Hit::NavTheme,
        Hit::Tab(Tab::Settings),
        Hit::Tab(Tab::History),
        Hit::Tab(Tab::Stats),
        Hit::Tab(Tab::Notebook),
        Hit::Tab(Tab::Help),
    ];

    for w in [720.0f32, 1060.0f32] {
        let start_x = SIDE + 26.0;
        let right_edge = w - 26.0;
        let right_gap = if recent::narrow(f64::from(w - SIDE - 26.0)) { 8.0 } else { 14.0 };
        for (name, m, d, v_base) in &cases {
            let v = View { size: (w, PAGE_H), ..*v_base };
            let p = super::page(m, d, &v, measure);

            // 1. All visible nav text boxes stay within [start_x, right_edge] and do not overlap.
            let mut text_boxes: Vec<(f32, f32, String)> = p.scene.items.iter().filter(|i| i.id.0 == "nav").filter_map(|i| match &i.kind {
                Kind::Text { text, x, align, size, weight, .. } => {
                    let tw = measure.width(text, Style::face(Font::Ui), *size, *weight);
                    let l = match align { Align::Left => *x, Align::Center => x - tw / 2.0, Align::Right => x - tw };
                    Some((l, l + tw, text.clone()))
                }
                _ => None,
            }).collect();
            text_boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (l, r, text) in &text_boxes {
                assert!(*l >= start_x - 0.5 && *r <= right_edge + 0.5, "w={w} {name}: text {text:?} [{l:.1}, {r:.1}] out of [{start_x:.1}, {right_edge:.1}]");
            }
            for pair in text_boxes.windows(2) {
                assert!(pair[0].1 <= pair[1].0 + 0.5, "w={w} {name}: text overlap {:?} vs {:?}", pair[0], pair[1]);
            }

            // 2. All nav hit rects stay within [start_x, right_edge] and do not overlap.
            let mut nav_hits: Vec<(Rect, Hit)> = p.hits.iter().copied().filter(|(r, _)| r.y < NAV && r.x >= SIDE).collect();
            nav_hits.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            for (r, hit) in &nav_hits {
                assert!(r.x >= start_x - 0.5 && r.right() <= right_edge + 0.5, "w={w} {name}: hit {hit:?} {r:?} out of [{start_x:.1}, {right_edge:.1}]");
            }
            for pair in nav_hits.windows(2) {
                assert!(pair[0].0.right() <= pair[1].0.x + 0.5, "w={w} {name}: hit overlap {:?} vs {:?}", pair[0], pair[1]);
            }
            if v.replies_unread > 0 {
                let env_idx = nav_hits.iter().position(|(_, h)| *h == Hit::FeedbackReplies).unwrap_or_else(|| panic!("w={w} {name}: missing Hit::FeedbackReplies"));
                if let Some(next) = nav_hits.get(env_idx + 1) {
                    let gap = next.0.x - nav_hits[env_idx].0.right();
                    assert!(gap >= right_gap - 0.5, "w={w} {name}: envelope hit intrudes on right_gap ({gap:.1} < {right_gap:.1})");
                }
            }

            // 3. Every link not shown directly in the nav bar must be reachable in nav_menu.
            let from_hit = m.past.is_some().then_some(Hit::Tab(v.from));
            let expected: Vec<Hit> = all_links.into_iter().filter(|h| Some(*h) != from_hit).collect();
            // The account switch sits below the navigation bar (see the_account_switch_is_under_the_tab_bar_with_multiple_accounts_only).
            let missing: Vec<Hit> = expected.into_iter().filter(|want| !nav_hits.iter().any(|(_, h)| h == want)).collect();
            let has_more = nav_hits.iter().any(|(_, h)| *h == Hit::NavMore);
            if missing.is_empty() {
                assert!(!has_more, "w={w} {name}: unexpected NavMore when all nav links fit");
            } else {
                assert!(has_more, "w={w} {name}: missing NavMore for folded hits {missing:?}");
                assert!(missing.contains(&Hit::NavTheme) && missing.len() > 1, "w={w} {name}: {missing:?}");
                let p_menu = super::page(m, d, &View { nav_menu: true, ..v }, measure);
                let dismiss_idx = p_menu.hits.iter().position(|(_, h)| *h == Hit::NavDismiss).unwrap_or_else(|| panic!("w={w} {name}: missing NavDismiss"));
                let menu_hits: Vec<Hit> = p_menu.hits[..dismiss_idx].iter().map(|(_, h)| *h).collect();
                for want in &missing {
                    assert!(menu_hits.contains(want), "w={w} {name}: folded hit {want:?} missing from nav_menu {menu_hits:?}");
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn help_sponsor_subpage_renders_qr_afdian_and_copy_at_narrow_and_wide() {
    for w in [480.0, 720.0, 1060.0] {
        let v = View { tab: Tab::Help, help_tab: HelpTab::Sponsor, size: (w, 1200.0), prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() };
        let p = super::page(&Model::default(), &Lists::default(), &v, &Flat);
        assert!(p.hits.iter().any(|h| h.1 == Hit::HelpTab(HelpTab::Help)));
        assert!(p.hits.iter().any(|h| h.1 == Hit::HelpTab(HelpTab::Sponsor)));
        assert!(!p.hits.iter().any(|h| h.1 == Hit::Feedback), "feedback button must be hidden on sponsor tab");
        assert!(p.hits.iter().any(|h| h.1 == Hit::SponsorAfdian));
        assert!(!p.hits.iter().any(|h| h.1 == Hit::SponsorBmc));
        assert!(p.tips.iter().any(|(_, k)| *k == "sponsor_afdian"));
        assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Image { image: Picture::WechatTip, .. })));
        let all = texts(&p);
        assert!(all.contains(&"支持海猴通鉴"));
        assert!(all.contains(&"免费 · 无广告 · 永无付费墙"));
        assert!(all.contains(&"微信赞赏"));
        assert!(all.contains(&"微信扫一扫，金额随意"));
        assert!(all.contains(&"爱发电"));
        assert!(all.contains(&"ifdian.net/a/Tsurumi2778"));
        assert!(all.contains(&"前往爱发电 ›"));
        assert!(all.iter().any(|t| t.contains("不过缓存服务器和 AI 订阅每月都有固定开销")));
        let nested_borders = p
            .scene
            .items
            .iter()
            .filter(|i| i.id.0 == "sponsor" && matches!(i.kind, Kind::Border { .. }))
            .count();
        assert_eq!(nested_borders, 0, "sponsor section should not render nested card borders at width {w}");
        let qr = p
            .scene
            .items
            .iter()
            .find_map(|i| match i.kind {
                Kind::Image { image: Picture::WechatTip, rect, .. } => Some(rect),
                _ => None,
            })
            .unwrap();
        let afdian = p.hits.iter().find(|h| h.1 == Hit::SponsorAfdian).unwrap().0;
        if w >= 1060.0 {
            assert!(qr.x > afdian.right(), "wide layout places QR on the right: qr={qr:?}, afdian={afdian:?}");
            assert!(p.wanted <= 720.0, "sponsor page at width {w} should fit in 720px viewport, got {}", p.wanted);
        } else {
            assert!(qr.y > afdian.bottom(), "narrow layout stacks QR below Afdian: qr={qr:?}, afdian={afdian:?}");
        }
        for lang in [Lang::Tw, Lang::En, Lang::Ja] {
            crate::lang::set(lang);
            let lv = View { prefs: Prefs { lang, ..v.prefs }, ..v };
            let lp = super::page(&Model::default(), &Lists::default(), &lv, &Flat);
            assert!(lp.hits.iter().any(|h| h.1 == Hit::SponsorAfdian), "{lang:?} w={w}: missing Afdian");
            assert!(lp.hits.iter().any(|h| h.1 == Hit::SponsorBmc), "{lang:?} w={w}: missing BMC");
            assert!(lp.tips.iter().any(|(_, k)| *k == "sponsor_bmc"), "{lang:?} w={w}: missing sponsor_bmc tip");
            assert!(!lp.scene.items.iter().any(|i| matches!(i.kind, Kind::Image { image: Picture::WechatTip, .. })), "{lang:?} w={w}: QR must be hidden");
            let l_texts = texts(&lp);
            assert!(l_texts.contains(&"Buy Me a Coffee ›"), "{lang:?} w={w}: missing BMC button");
            assert!(l_texts.contains(&"buymeacoffee.com/Simohara"), "{lang:?} w={w}: missing BMC url");
            let l_borders = lp.scene.items.iter().filter(|i| i.id.0 == "sponsor" && matches!(i.kind, Kind::Border { .. })).count();
            assert_eq!(l_borders, 0, "{lang:?} w={w}: nested card borders");
            let l_afdian = lp.hits.iter().find(|h| h.1 == Hit::SponsorAfdian).unwrap().0;
            let l_bmc = lp.hits.iter().find(|h| h.1 == Hit::SponsorBmc).unwrap().0;
            if w >= 1060.0 {
                assert!(l_bmc.x > l_afdian.right(), "{lang:?} wide places BMC on right: bmc={l_bmc:?}, afdian={l_afdian:?}");
                assert!(lp.wanted <= 720.0, "{lang:?} sponsor page at width {w} should fit in 720px, got {}", lp.wanted);
            } else {
                assert!(l_bmc.y > l_afdian.bottom(), "{lang:?} narrow stacks BMC below Afdian: bmc={l_bmc:?}, afdian={l_afdian:?}");
            }
            if lang == Lang::En {
                assert!(l_texts.iter().all(|t| !t.chars().any(|c| c >= '\u{2e80}')), "Chinese leaked in En sponsor page: {l_texts:?}");
            }
        }
        crate::lang::set(Lang::Zh);
    }
}

#[test]
fn feedback_r1_13_trimmed_counts_and_disabled_input_while_sending() {
    let v = View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() };
    let idle = FeedbackStatus::Idle;
    let mut padded = "中".repeat(500);
    padded.push_str("  \n\n  ");
    let d_trim = Lists { feedback: Some(FeedbackView { open: true, draft: &padded, remaining: 3, status: &idle }), ..Lists::default() };
    let p_trim = super::page(&Model::default(), &d_trim, &v, &Flat);
    assert!(p_trim.hits.iter().any(|h| h.1 == Hit::FeedbackSend), "trimmed 500 chars with trailing spaces/newlines must allow send");
    assert!(texts(&p_trim).contains(&"500/500"));

    let mut lines_30 = vec!["a"; 30].join("\n");
    lines_30.push_str("\n\n");
    let d_lines = Lists { feedback: Some(FeedbackView { open: true, draft: &lines_30, remaining: 3, status: &idle }), ..Lists::default() };
    let p_lines = super::page(&Model::default(), &d_lines, &v, &Flat);
    assert!(p_lines.hits.iter().any(|h| h.1 == Hit::FeedbackSend), "trimmed 30 lines with trailing blank lines must allow send");

    let sending = FeedbackStatus::Sending;
    let d_sending = Lists { feedback: Some(FeedbackView { open: true, draft: "sending", remaining: 3, status: &sending }), ..Lists::default() };
    let p_sending = super::page(&Model::default(), &d_sending, &v, &Flat);
    assert!(!p_sending.hits.iter().any(|h| h.1 == Hit::FeedbackInput), "input box must not be clickable while sending");
    assert!(!p_sending.hits.iter().any(|h| h.1 == Hit::FeedbackSend));
}

#[test]
fn feedback_r2_8_all_limit_errors_translated() {
    let limit_msgs = ["内容序列化失败", "内容超出大小限制", "日志打包失败", "配置打包失败", "日志超出大小限制"];
    for msg in limit_msgs {
        let failed = FeedbackStatus::Failed(msg.into());
        let d = Lists { feedback: Some(FeedbackView { open: true, draft: "hello", remaining: 2, status: &failed }), ..Lists::default() };
        for lang in [Lang::En, Lang::Ja, Lang::Tw] {
            let v = View { tab: Tab::Help, size: (840.0, 900.0), prefs: Prefs { lang, share_asked: true, ..Prefs::default() }, ..view() };
            let p = super::page(&Model::default(), &d, &v, &Flat);
            let translated = crate::lang::t(msg);
            if matches!(lang, Lang::En) {
                let fb_cjk: Vec<String> = p
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.id.0 == "feedback")
                    .filter_map(|i| match &i.kind {
                        Kind::Text { text, .. } | Kind::Styled { text, .. } => Some(text.clone()),
                        _ => None,
                    })
                    .filter(|t| t.chars().any(|c| c >= '\u{2e80}'))
                    .collect();
                assert!(fb_cjk.is_empty(), "English feedback section kept CJK for {msg}: {fb_cjk:?}");
            }
            assert_ne!(translated.as_ref(), msg, "missing {lang:?} translation for {msg}");
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn feedback_r5_6_bare_cr_draft_renders_separate_lines() {
    let v = View { tab: Tab::Help, prefs: Prefs { share_asked: true, ..Prefs::default() }, ..view() };
    let idle = FeedbackStatus::Idle;
    let d = Lists { feedback: Some(FeedbackView { open: true, draft: "alpha\rbeta", remaining: 3, status: &idle }), ..Lists::default() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let rendered: Vec<(String, f32)> = p
        .scene
        .items
        .iter()
        .filter(|i| i.id.0 == "feedback")
        .filter_map(|i| match &i.kind {
            Kind::Text { text, y, .. } => Some((text.clone(), *y)),
            _ => None,
        })
        .collect();
    assert!(!rendered.iter().any(|(t, _)| t == "alpha\rbeta"), "bare CR draft was not split: {rendered:?}");
    let y_alpha = rendered.iter().find(|(t, _)| t == "alpha").map(|(_, y)| *y).expect("alpha line");
    let y_beta = rendered.iter().find(|(t, _)| t == "beta").map(|(_, y)| *y).expect("beta line");
    assert!(y_beta > y_alpha, "expected beta below alpha: alpha={y_alpha}, beta={y_beta}");
}

#[test]
fn history_rows_label_modes_and_filter_accounts() {
    let mut got = answer();
    let acc_a = recent::Account { id: 2_000_000_910, region: "ASIA".into(), name: "gasome".into() };
    let acc_b = recent::Account { id: 500_000_901, region: "EU".into(), name: "gasomeeuro".into() };
    got.answer.accounts = vec![acc_a.clone(), acc_b.clone()];
    got.answer.account = Some(acc_a.id);

    // Keep only two /recent battles for account A: one logged pvp, one unlogged pvp only in /recent.
    let sample_logged = got.answer.battles.values().find(|b| recent::openable(b)).unwrap().clone();
    let sample_nolog = got.answer.battles.values().find(|b| !recent::openable(b)).unwrap().clone();
    let mut b_pvp_logged = sample_logged.clone();
    b_pvp_logged.id = "20261211_210000".into();
    b_pvp_logged.day = "2026-12-11".into();
    b_pvp_logged.t = "21:00".into();
    let mut b_pvp_nolog = sample_nolog.clone();
    b_pvp_nolog.id = "20261211_200000".into();
    b_pvp_nolog.day = "2026-12-11".into();
    b_pvp_nolog.t = "20:00".into();
    got.answer.battles = std::collections::BTreeMap::from([
        (b_pvp_logged.id.clone(), b_pvp_logged.clone()),
        (b_pvp_nolog.id.clone(), b_pvp_nolog.clone()),
    ]);

    let mk_past = |id: &str, mode: &str, dt: &str, acc: i64| {
        let mut b = fixture();
        b.mode = mode.into();
        b.date_time = dt.into();
        Past { replay_id: None, recovery: None, id: id.into(), battle: b, result: Some(Outcome::Win), duration: Some(700.0), account: Some(acc) }.settled()
    };
    let history = vec![
        mk_past("20261211_210000", "pvp", "11.12.2026 21:00:00", acc_a.id),
        mk_past("20261211_213000", "ranked", "11.12.2026 21:30:00", acc_a.id),
        mk_past("20261211_220000", "clan", "11.12.2026 22:00:00", acc_a.id),
        mk_past("20261211_223000", "pve", "11.12.2026 22:30:00", acc_a.id),
        // Second account's battles: must be filtered out when account A is active.
        mk_past("20261211_230000", "pvp", "11.12.2026 23:00:00", acc_b.id),
        mk_past("20261211_233000", "ranked", "11.12.2026 23:30:00", acc_b.id),
    ];

    // Account A selected: 5 battles (4 logged of A + 1 unlogged of A in /recent)
    let d_a = lists(&got, &history);
    let rows_a = history::hist_rows(&d_a);
    let ids_a: Vec<(&str, &str)> = rows_a.iter().flat_map(|(_, es)| es).map(|e| (e.brief.id.as_str(), e.brief.mode.as_str())).collect();
    assert_eq!(
        ids_a,
        [
            ("20261211_223000", "pve"),
            ("20261211_220000", "clan"),
            ("20261211_213000", "ranked"),
            ("20261211_210000", "pvp"),
            ("20261211_200000", "pvp"),
        ]
    );

    // Account B selected: only account B's battles
    let mut got_b = Got { answer: got.answer.clone(), down: got.down };
    got_b.answer.account = Some(acc_b.id);
    let mut b_other = b_pvp_logged.clone();
    b_other.id = "20261211_230000".into();
    b_other.t = "23:00".into();
    got_b.answer.battles = std::collections::BTreeMap::from([(b_other.id.clone(), b_other)]);
    let d_b = lists(&got_b, &history);
    let rows_b = history::hist_rows(&d_b);
    let ids_b: Vec<&str> = rows_b.iter().flat_map(|(_, es)| es).map(|e| e.brief.id.as_str()).collect();
    assert_eq!(ids_b, ["20261211_233000", "20261211_230000"]);

    // All accounts (the default): both accounts' battles are merged newest first, and the histories stay complete.
    let mut got_all = Got { answer: got.answer.clone(), down: got.down };
    got_all.answer.account = None;
    got_all.answer.battles = got.answer.battles.clone();
    got_all.answer.battles.insert("20261211_230000".into(), got_b.answer.battles["20261211_230000"].clone());
    let d_all = lists(&got_all, &history);
    let rows_all = history::hist_rows(&d_all);
    let ids_all: Vec<&str> = rows_all.iter().flat_map(|(_, es)| es).map(|e| e.brief.id.as_str()).collect();
    assert_eq!(
        ids_all,
        [
            "20261211_233000",
            "20261211_230000",
            "20261211_223000",
            "20261211_220000",
            "20261211_213000",
            "20261211_210000",
            "20261211_200000",
        ]
    );
    assert_eq!(history::mode_segments(&d_all), [(recent::BattleMode::Pvp, 3), (recent::BattleMode::Ranked, 2), (recent::BattleMode::Clan, 1)]);

    // Segments and counts per account (pve excluded)
    assert_eq!(
        history::mode_segments(&d_a),
        [(recent::BattleMode::Pvp, 2), (recent::BattleMode::Ranked, 1), (recent::BattleMode::Clan, 1)]
    );
    assert_eq!(
        history::mode_segments(&d_b),
        [(recent::BattleMode::Pvp, 1), (recent::BattleMode::Ranked, 1)]
    );
    assert_eq!(history::active_mode(recent::BattleMode::Clan, &history::mode_segments(&d_b)), recent::BattleMode::Pvp);

    // Render 历史 at wide, medium and narrow widths: segmented switch, no 点行看详情, no overlap, only selected mode's rows
    for w in [720.0, 840.0, 1000.0] {
        let p = super::page(&Model::default(), &d_a, &View { tab: Tab::History, mode: recent::BattleMode::Pvp, size: (w, 700.0), ..view() }, &Flat);
        let t = texts(&p);
        assert!(!t.contains(&"点行看详情"), "{w}: 点行看详情 must be removed on 历史");
        for want in ["随机", "排位", "军团战", "2 场", "1 场"] {
            assert!(t.contains(&want), "{w}: missing switch text {want} in {t:?}");
        }
        for forbidden in ["剧情", "剧"] {
            assert!(!t.contains(&forbidden), "{w}: pve must not render {forbidden}");
        }
        // Only pvp rows are openable (20261211_210000); ranked/clan/pve must not appear as Hit::Open
        assert!(p.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261211_210000"))));
        assert!(!p.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261211_213000"))));
        assert!(!p.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261211_220000"))));
        assert!(!p.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261211_223000"))));
        let b = boxes(&p);
        for (i, (label, r)) in b.iter().enumerate() {
            if r.x >= SIDE {
                assert!(r.x >= SIDE + 26.0 - 0.5 && r.right() <= w - 26.0 + 0.5, "{w}: {label} {r:?}");
            }
            for (u, s) in &b[i + 1..] {
                let same_line = (r.y - s.y).abs() < 4.0 && r.y > NAV && s.y > NAV && r.x >= SIDE && s.x >= SIDE;
                let overlap = r.x < s.right() - 0.5 && s.x < r.right() - 0.5;
                assert!(!(same_line && overlap), "{w}: {label} {r:?} overlaps {u} {s:?}");
            }
        }
    }

    // Single-mode account: no segmented switch drawn on either 战绩 or 历史
    let mut got_one = Got { answer: got.answer.clone(), down: false };
    got_one.answer.summaries.clear();
    got_one.answer.battles.retain(|_, b| recent::BattleMode::from_key(&b.mode) == Some(recent::BattleMode::Pvp));
    let hist_one: Vec<Past> = history.iter().filter(|p| p.account == Some(acc_a.id) && p.battle.mode == "pvp").cloned().collect();
    let d_one = lists(&got_one, &hist_one);
    for tab in [Tab::Stats, Tab::History] {
        let p = super::page(&Model::default(), &d_one, &View { tab, size: (840.0, 700.0), ..view() }, &Flat);
        assert!(!p.hits.iter().any(|h| matches!(h.1, Hit::Mode(_))), "{tab:?}: single-mode must not draw mode switch");
    }
}

#[test]
fn mode_switch_updates_stats_and_history_per_mode() {
    let mut got = answer();
    got.answer.portrait = portrait();
    let history = logged(&got);
    let d = lists(&got, &history);

    // Switch segments match fixture counts: pvp 67, ranked 12, clan 5
    assert_eq!(history::mode_segments(&d), [(recent::BattleMode::Pvp, 67), (recent::BattleMode::Ranked, 12), (recent::BattleMode::Clan, 5)]);
    assert_eq!(stats::stats_mode_segments(&got.answer), [(recent::BattleMode::Pvp, 67), (recent::BattleMode::Ranked, 12), (recent::BattleMode::Clan, 5)]);

    // 战绩: header shows selected mode; ranked note only for ranked; clan hides PR banner, PR col, verdicts and portrait
    for (mode, label, has_ranked_note, has_pr_banner, has_portrait) in [
        (recent::BattleMode::Pvp, "Player_02 · 随机", false, true, true),
        (recent::BattleMode::Ranked, "Player_02 · 排位", true, true, false),
        (recent::BattleMode::Clan, "Player_02 · 军团战", false, false, false),
    ] {
        let day_key = got.answer.summary_for(mode.key()).and_then(|s| s.days.keys().next_back()).map(|k| Day::of(k));
        for w in [480.0, 720.0, 1060.0] {
            for picked_day in [None, day_key] {
                let stats_state = Stats { day: picked_day, shown: picked_day, ..Default::default() };
                let p = super::page(&Model::default(), &d, &View { tab: Tab::Stats, mode, stats: stats_state, size: (w, 3000.0), ..view() }, &Flat);
                let t = texts(&p);
                assert!(t.contains(&label), "{mode:?} w={w} day={picked_day:?}: missing header {label} in {t:?}");
                assert_eq!(t.contains(&"排位为未开发功能，可能不准"), has_ranked_note, "{mode:?} w={w}: ranked note mismatch");
                assert_eq!(t.contains(&"PR: "), has_pr_banner, "{mode:?} w={w}: PR banner mismatch");
                assert_eq!(t.contains(&"PR"), has_pr_banner, "{mode:?} w={w}: PR column header mismatch");
                let expect_portrait = has_portrait && picked_day.is_none();
                assert_eq!(t.contains(&"长期画像"), expect_portrait, "{mode:?} w={w} day={picked_day:?}: portrait heading mismatch");
                assert_eq!(p.tips.iter().any(|(_, k)| *k == "portrait"), expect_portrait, "{mode:?} w={w} day={picked_day:?}: portrait tip mismatch");
                if mode == recent::BattleMode::Clan {
                    for tile in ["战斗场数", "平均胜率", "场均伤害", "场均击杀", "场均经验"] {
                        assert!(t.contains(&tile), "clan stats missing tile {tile}");
                    }
                    assert!(!t.contains(&"评分(PR)"), "clan ships table must not show PR column");
                    assert!(!t.contains(&"总体数据"), "clan stats must not show division table");
                    assert!(!p.tips.iter().any(|(_, k)| *k == "day_tag"), "clan stats must not draw verdict tags");
                    if picked_day.is_none() {
                        assert!(t.contains(&"67 359"), "expected clan 7d avg damage 67 359 in {t:?}");
                    }
                }
                // No overlap in right pane (respect PushClip/PopClip for scrolled tables)
                let mut clips: Vec<Rect> = Vec::new();
                let mut b: Vec<(String, Rect)> = Vec::new();
                for item in &p.scene.items {
                    match &item.kind {
                        Kind::PushClip { rect, .. } => clips.push(*rect),
                        Kind::PopClip => {
                            clips.pop();
                        }
                        Kind::Text { text, x, y, align, size, weight, .. } if item.id.0 != "tip" && !text.trim().is_empty() => {
                            let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                            let left = match align {
                                Align::Left => *x,
                                Align::Center => x - tw / 2.0,
                                Align::Right => x - tw,
                            };
                            let r = Rect::new(left, *y, tw, *size);
                            if clips.iter().all(|c| r.y > c.y && r.y - r.h < c.bottom()) {
                                b.push((text.clone(), r));
                            }
                        }
                        _ => {}
                    }
                }
                for (i, (txt, r)) in b.iter().enumerate() {
                    let pane_left = if super::is_compact((w, PAGE_H)) { 0.0 } else { SIDE };
                    let content_top = NAV + if super::is_compact((w, PAGE_H)) { super::side::compact_h(&Model::default()) } else { 0.0 };
                    if r.x >= pane_left && r.y > content_top {
                        assert!(r.x >= pane_left + 26.0 - 0.5 && r.right() <= w - 26.0 + 0.5, "{mode:?} w={w} day={picked_day:?}: {txt} {r:?}");
                    }
                    for (u, s) in &b[i + 1..] {
                        let same_line = (r.y - s.y).abs() < 4.0 && r.y > content_top && s.y > content_top && r.x >= pane_left && s.x >= pane_left;
                        let overlap = r.x < s.right() - 0.5 && s.x < r.right() - 0.5;
                        assert!(!(same_line && overlap), "{mode:?} w={w} day={picked_day:?}: {txt} {r:?} overlaps {u} {s:?}");
                    }
                }
            }
        }
    }

    // 历史 for Clan: no 分房优劣 / 分房 / 开局预判 / 预判 / 队内 / 评价 / 点行看详情, keeps real damage & 5m WR
    for w in [480.0, 720.0, 1060.0] {
        let p = super::page(&Model::default(), &d, &View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (w, 720.0), ..view() }, &Flat);
        let t = texts(&p);
        assert!(!t.contains(&"点行看详情"), "{w}: 点行看详情 must be absent");
        for forbidden in ["分房优劣", "分房", "开局预判", "预判", "队内", "评价"] {
            assert!(!t.contains(&forbidden), "{w}: clan history must not contain {forbidden}");
        }
        assert!(t.contains(&"开战") && t.contains(&"船") && t.contains(&"伤害"), "{w}: missing clan headers in {t:?}");
        assert!(t.contains(&"5分钟胜率") || t.contains(&"5分"), "{w}: missing 5m WR header in {t:?}");
        assert!(t.contains(&"64 310") && t.contains(&"62%"), "{w}: clan battle row values missing in {t:?}");
        assert!(!p.tips.iter().any(|(_, k)| *k == "reason"), "{w}: clan history must not draw verdict tags");
    }

    // English narrow 历史 (480): switch wraps onto its own row under 历史 title without overlap
    let p_en = super::page(&Model::default(), &d, &View { tab: Tab::History, mode: recent::BattleMode::Ranked, size: (480.0, 720.0), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() }, &Flat);
    crate::lang::set(Lang::Zh);
    let title_y = p_en.scene.items.iter().find_map(|i| if let Kind::Text { text, y, .. } = &i.kind { (text == "History").then_some(*y) } else { None }).unwrap();
    let first_seg = p_en.hits.iter().find(|h| h.1 == Hit::Mode(recent::BattleMode::Pvp)).unwrap().0;
    assert!(first_seg.y > title_y + 10.0, "expected English switch at 480 to wrap below title: title_y={title_y}, seg={first_seg:?}");
    assert!(p_en.hits.iter().filter(|h| matches!(h.1, Hit::Mode(_))).all(|(r, _)| r.right() <= 480.0 - 26.0 + 0.5));
}

#[test]
fn clan_history_tells_the_players_own_mistakes() {
    use super::shots::Approx;
    let mut got = answer();
    let of = |torpedoes, focused, ap| Some(radar_core::recent::Mistakes { torpedoes, focused, ap });
    let clan: Vec<String> = got.answer.battles.values().filter(|b| b.mode == "clan").map(|b| b.id.clone()).collect();
    // longer than there can be (only a destroyer is focused, and never marked for AP), not known (a grey row), none
    // made, one kind, two
    for (id, m) in clan.iter().zip([of(12, 2, 1), None, of(0, 0, 0), of(0, 0, 1), of(3, 0, 1)]) {
        got.answer.battles.get_mut(id).unwrap().mistakes = m;
    }
    let history = logged(&got);
    let d = lists(&got, &history);
    // either side of the two steps, and the window's usual 1060
    for cq in [480.0, 481.0, 640.0, 641.0, 814.0] {
        let w = cq + SIDE + 26.0;
        for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
            let v = View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (w, 720.0), prefs: Prefs { lang, ..Default::default() }, ..view() };
            let p = super::page(&Model::default(), &d, &v, &Approx);
            let t = texts(&p);
            crate::lang::set(lang);
            let words = |zh: &str| crate::lang::t(zh).into_owned();
            let (head, none, start) = (words("执行"), words("无失误"), words("开战"));
            let made = if cq >= 641.0 { ["吃雷12 · 集火2 · 吃AP1", "吃AP1", "吃雷3 · 吃AP1"] } else { ["失误 4", "失误 1", "失误 2"] }.map(words);
            crate::lang::set(Lang::Zh);
            let shown = cq > 480.0;
            assert_eq!(t.contains(&head.as_str()), shown, "{lang:?} {w}: {t:?}");
            let ink = |s: &str| p.scene.items.iter().find_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == s).then_some(*color) } else { None });
            // whole, not cut, in the plain ink: a clan page grades nothing by colour
            for s in &made {
                assert_eq!(ink(s), shown.then_some(INK), "{lang:?} {w}: {s} in {t:?}");
                assert!(lang != Lang::En || !s.chars().any(|c| c >= '\u{2e80}'), "{s}");
            }
            assert_eq!(ink(&none), shown.then_some(MUTE), "{lang:?} {w}");
            assert_eq!(p.tips.iter().filter(|t| t.1 == "mistakes").count(), if shown { 5 } else { 0 }, "{lang:?} {w}");
            // no text of a row or of the heads runs into another, or out of the card
            let heads = p.scene.items.iter().find_map(|i| if let Kind::Text { text, y, .. } = &i.kind { (*text == start).then_some(*y) } else { None }).unwrap();
            let row: Vec<(f32, f32, f32, &str)> = p.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, align, size, weight, .. } if *x > SIDE && *y > heads - 4.0 && i.id.0 != "tip" => {
                    let tw = Approx.width(text, Style::face(Font::Ui), *size, *weight);
                    Some((*y, if *align == Align::Right { x - tw } else { *x }, tw, text.as_str()))
                }
                _ => None,
            }).collect();
            for (i, a) in row.iter().enumerate() {
                for b in row[i + 1..].iter().filter(|b| (a.0 - b.0).abs() < 4.0) {
                    assert!(a.1 + a.2 <= b.1 + 0.5 || b.1 + b.2 <= a.1 + 0.5, "{lang:?} {w}: {a:?} {b:?}");
                }
            }
            assert!(row.iter().all(|r| r.1 + r.2 <= w - 26.0), "{lang:?} {w}: {row:?}");
        }
    }
    // under the pointer: every kind and its count, or why there is none to tell
    let v = View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (1060.0, 720.0), ..view() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let said: Vec<String> = p.tips.iter().filter(|t| t.1 == "mistakes").map(|t| {
        let over = super::page(&Model::default(), &d, &View { tip: Some((t.0.x + 1.0, t.0.y + 18.0)), ..v }, &Flat);
        over.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect()
    }).collect();
    // newest first
    assert_eq!(said, ["吃雷 3条 · 被集火 0次 · 吃AP 1次", "吃雷 0条 · 被集火 0次 · 吃AP 1次", "吃雷 0条 · 被集火 0次 · 吃AP 0次", "这局没有这项数据", "吃雷 12条 · 被集火 2次 · 吃AP 1次"]);
}

#[test]
fn review_mt1_2_stats_switch_tracks_seven_day_summaries() {
    let mut got = answer();
    let mut history = logged(&got);
    // Remove clan summary from 7d and trim ranked 7d total to 4 battles while history still has 12 ranked & 5 clan
    got.answer.summaries.remove("clan");
    if let Some(Some(card)) = got.answer.summaries.get_mut("ranked").and_then(|s| s.periods.get_mut("7d")) {
        card.total.battles = 4;
    }
    let mut b = fixture();
    b.mode = "clan".into();
    b.date_time = "01.11.2026 20:00:00".into();
    let old_clan = Past { replay_id: None, recovery: None, id: "20261101_200000".into(), battle: b, result: Some(Outcome::Win), duration: Some(600.0), account: None };
    history.push(old_clan);
    let d = lists(&got, &history);

    assert_eq!(stats::stats_mode_segments(&got.answer), [(recent::BattleMode::Pvp, 67), (recent::BattleMode::Ranked, 4)]);
    // 战绩 falls back independently to Pvp when shared mode is Clan (missing from 7d summaries)
    let ps = super::page(&Model::default(), &d, &View { tab: Tab::Stats, mode: recent::BattleMode::Clan, size: (1060.0, 2000.0), ..view() }, &Flat);
    let ts = texts(&ps);
    assert!(ts.contains(&"Player_02 · 随机"), "expected stats fallback to 随机 in {ts:?}");
    assert!(ps.hits.iter().any(|h| h.1 == Hit::Mode(recent::BattleMode::Ranked)));
    assert!(!ps.hits.iter().any(|h| h.1 == Hit::Mode(recent::BattleMode::Clan)));
    assert!(ts.contains(&"4 场"), "stats switch must show 7d count 4 场 in {ts:?}");
    // 历史 still stays on Clan and shows the logged clan battle
    let ph = super::page(&Model::default(), &d, &View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (1060.0, 720.0), ..view() }, &Flat);
    assert!(ph.hits.iter().any(|h| h.1 == Hit::Mode(recent::BattleMode::Clan)));
    assert!(ph.hits.iter().any(|h| h.1 == Hit::Open(Id::of("20261101_200000"))));

    // Older backend without summaries: only Pvp can have a summary -> no switch on 战绩
    let mut old = got;
    old.answer.summaries.clear();
    let d_old = lists(&old, &history);
    assert_eq!(stats::stats_mode_segments(&old.answer), [(recent::BattleMode::Pvp, 67)]);
    let po = super::page(&Model::default(), &d_old, &View { tab: Tab::Stats, mode: recent::BattleMode::Pvp, size: (1060.0, 2000.0), ..view() }, &Flat);
    assert!(!po.hits.iter().any(|h| matches!(h.1, Hit::Mode(_))));
}

#[test]
fn review_mt1_3_short_logged_clan_battle_opens_from_stats_day_table() {
    let mut got = answer();
    let clan_sum = got.answer.summaries.get_mut("clan").unwrap();
    let day_key = clan_sum.days.keys().next_back().unwrap().clone();
    let short_id = "20261211_235900";
    clan_sum.days.get_mut(&day_key).unwrap().rows.push(recent::Brief {
        id: short_id.into(),
        ship: "3552524080".into(),
        t: "23:59".into(),
        win: 1,
        damage: 42000.0,
        mode: "clan".into(),
        day: day_key.clone(),
        ..Default::default()
    });
    let mut history = logged(&got);
    let mut hb = fixture();
    hb.mode = "clan".into();
    hb.imported = true;
    history.push(Past { replay_id: None, recovery: None, id: short_id.into(), battle: hb, result: Some(Outcome::Win), duration: Some(240.0), account: None });
    let d = lists(&got, &history);
    let day = Day::of(&day_key);
    let v = View { tab: Tab::Stats, mode: recent::BattleMode::Clan, stats: Stats { day: Some(day), shown: Some(day), ..Default::default() }, size: (1060.0, 2400.0), ..view() };
    let p = super::page(&Model::default(), &d, &v, &Flat);
    let open_r = p.hits.iter().find(|h| h.1 == Hit::Open(Id::of(short_id))).expect("short logged clan battle must be openable from stats day table").0;
    assert!(p.tips.iter().any(|(_, k)| *k == "row"));
    let tip_page = super::page(&Model::default(), &d, &View { tip: Some((open_r.x + 10.0, open_r.y + 10.0)), ..v }, &Flat);
    let tip_text: String = tip_page.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
    assert!(!tip_text.contains(recent::NOLOG_NOTE), "logged clan battle tip must not say unlogged: {tip_text}");
    assert!(tip_text.contains(recent::IMPORTED_NOTE), "expected imported note in tip: {tip_text}");
}

#[test]
fn review_mt1_4_clan_stats_uses_plain_ink_for_dmg_kills_and_hides_division() {
    let mut got = answer();
    let clan_card = got.answer.summaries.get_mut("clan").unwrap().periods.get_mut("7d").unwrap().as_mut().unwrap();
    clan_card.total.dr = Some(3.0);
    clan_card.total.fr = Some(3.0);
    clan_card.div.insert("1".into(), recent::Group { battles: 5, wins: 3, win: 60.0, ..Default::default() });
    for s in &mut clan_card.ships {
        s.g.dr = Some(3.0);
        s.g.fr = Some(3.0);
    }
    let dmg_text = recent::sp(Some(clan_card.total.damage));
    let kills_text = recent::f2(Some(clan_card.total.kills));
    let ship_figs: Vec<(String, String)> = clan_card.ships.iter().map(|s| (recent::sp(Some(s.g.damage)), recent::f2(Some(s.g.kills)))).collect();
    let history = logged(&got);
    let d = lists(&got, &history);
    let p = super::page(&Model::default(), &d, &View { tab: Tab::Stats, mode: recent::BattleMode::Clan, size: (1060.0, 2400.0), ..view() }, &Flat);
    let t = texts(&p);
    assert!(!t.contains(&"总体数据"), "clan stats must hide 总体数据 even when div is present");
    assert!(!t.contains(&"单野"), "clan stats must hide 单野 row");
    // Damage tile value & kills tile value must be plain INK (day_list rows use MUTE), never a banded LEVEL_COLORS hue
    let dmg_colors: Vec<Color> = p.scene.items.iter().filter_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == &dmg_text).then_some(*color) } else { None }).collect();
    let kills_colors: Vec<Color> = p.scene.items.iter().filter_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == &kills_text).then_some(*color) } else { None }).collect();
    assert!(dmg_colors.contains(&INK) && dmg_colors.iter().all(|c| *c == INK || *c == MUTE), "clan damage must not use band color: {dmg_colors:?}");
    assert!(kills_colors.contains(&INK) && kills_colors.iter().all(|c| *c == INK || *c == MUTE), "clan kills must not use band color: {kills_colors:?}");
    // Every ship row's damage and kills must also be exact INK (never banded LEVEL_COLORS)
    for (sdmg, skills) in ship_figs {
        let sdc: Vec<Color> = p.scene.items.iter().filter_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == &sdmg).then_some(*color) } else { None }).collect();
        let skc: Vec<Color> = p.scene.items.iter().filter_map(|i| if let Kind::Text { text, color, .. } = &i.kind { (text == &skills).then_some(*color) } else { None }).collect();
        assert!(!sdc.is_empty() && sdc.iter().all(|c| *c == INK), "clan ship damage {sdmg} must use plain INK: {sdc:?}");
        assert!(!skc.is_empty() && skc.iter().all(|c| *c == INK), "clan ship kills {skills} must use plain INK: {skc:?}");
    }
}

#[test]
fn review_mt1_5_opened_clan_battle_omits_division_and_xp_facts() {
    let got = answer();
    let history = logged(&got);
    let d = lists(&got, &history);
    let b = recent::Brief {
        id: "20261211_210000".into(),
        ship: "3552524080".into(),
        t: "21:00".into(),
        win: 1,
        damage: 64310.0,
        kills: 2,
        rank: 2,
        team_n: Some(7),
        xp: Some(1234.0),
        div: 1,
        mode: "clan".into(),
        day: "2026-12-11".into(),
        hits: 30,
        shots: 100,
        alive: true,
        duration: Some(900.0),
        left: Some([5, 0]),
        ..Default::default()
    };
    let mut cb = fixture();
    cb.mode = "clan".into();
    let mut m = Model::of_past(&Past { replay_id: None, recovery: None, id: b.id.clone(), battle: cb, result: Some(Outcome::Win), duration: b.duration, account: None });
    m.brief = Some(b.clone());
    let p = super::page(&m, &d, &View { tab: Tab::Focus, size: (1060.0, 1200.0), ..view() }, &Flat);
    let t = texts(&p);
    assert_eq!(recent::clan_facts(&b).len(), 8);
    assert!(!recent::battle_subtitle_for(&b, 10, true).contains("单野"));
    for forbidden in ["单野", "双排", "队内经验", "裸经验", "第 2", "/ 7", "1 234"] {
        assert!(!t.contains(&forbidden), "opened clan battle must not contain {forbidden} in {t:?}");
    }
    for required in ["伤害", "击杀", "主炮命中", "对局时长"] {
        assert!(t.contains(&required), "opened clan battle missing {required} in {t:?}");
    }
}

fn research_tsvs() -> Option<(String, String)> {
    let read = |name: &str| std::fs::read_to_string(format!("{}/../../docs/research/{name}", env!("CARGO_MANIFEST_DIR"))).ok();
    Some((read("i18n-extra.tsv")?, read("i18n-tw.tsv")?))
}

#[test]
fn review_mt1_8_tiles_tip_is_mode_agnostic_and_tsv_synced() {
    let tip = &super::TIPS["tiles"];
    assert!(!tip.contains("随机战"), "tiles tip must not hardcode 随机战: {tip}");
    assert!(tip.contains("当前模式"), "tiles tip should refer to 当前模式: {tip}");
    for lang in [Lang::En, Lang::Ja, Lang::Tw] {
        crate::lang::set(lang);
        let tr = crate::lang::t(tip);
        assert_ne!(tr.as_ref(), tip.as_str(), "{lang:?}: tiles tip missing translation");
    }
    crate::lang::set(Lang::Zh);
    let Some((extra, tw)) = research_tsvs() else { return };
    for key in [
        "{n} · 排位",
        "{n} · 军团战",
        "还没排位记录，打完一局就有了。",
        "还没军团战记录，打完一局就有了。",
        "切换随机、排位或军团战，战绩页和历史页只显示当前模式的对局。",
        "只算这段时间当前模式的对局。场均经验带胜方加成，不带高账。",
    ] {
        assert!(extra.contains(&format!("\n{key}\t")), "i18n-extra.tsv missing {key}");
        assert!(tw.contains(&format!("\t{key}\t")), "i18n-tw.tsv missing {key}");
    }
}

#[test]
fn review_mt2_2_placeholder_draw_row_is_bare_and_hides_zero_stats() {
    let mut b = fixture();
    b.mode = "pvp".into();
    b.date_time = "11.12.2026 22:00:00".into();
    let hist = vec![Past { replay_id: None, recovery: None, id: "20261211_220000".into(), battle: b, result: Some(Outcome::Draw), duration: Some(900.0), account: None }];
    let d = Lists { history: Some(&hist), ..Lists::default() };
    let rows = history::hist_rows(&d);
    let entry = &rows[0].1[0];
    assert!(entry.brief.draw);
    assert!(entry.brief.v.is_empty());
    assert!(recent::is_bare(&entry.brief, false));
    let p = super::page(&Model::default(), &d, &View { tab: Tab::History, size: (1060.0, 720.0), ..view() }, &Flat);
    let t = texts(&p);
    assert!(t.contains(&"平"), "draw placeholder must show 平 in {t:?}");
    assert!(!t.contains(&"第 0") && !t.contains(&"0"), "draw placeholder must not show zero damage/rank in {t:?}");
}

#[test]
fn review_mt2_4_clan_tips_omit_mm_and_verdict_wording() {
    let got = answer();
    let history = logged(&got);
    let d = lists(&got, &history);
    let day_key = got.answer.summary_for("clan").unwrap().days.keys().next_back().unwrap();
    let day = Day::of(day_key);
    let tip_text = |v: View, key: &'static str| -> String {
        let p = super::page(&Model::default(), &d, &v, &Flat);
        let r = p.tips.iter().find(|t| t.1 == key).unwrap_or_else(|| panic!("missing tip {key} in {:?}", p.tips)).0;
        let hp = super::page(&Model::default(), &d, &View { tip: Some((r.x + 1.0, r.y + 1.0)), ..v }, &Flat);
        hp.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect()
    };
    let v7 = View { tab: Tab::Stats, mode: recent::BattleMode::Clan, size: (1060.0, 2000.0), ..view() };
    let p7 = super::page(&Model::default(), &d, &v7, &Flat);
    assert!(!p7.tips.iter().any(|t| t.1 == "daily"), "clan 7d stats must not use random daily tip");
    let daily_tip = tip_text(v7, "daily_clan");
    for w in ["分房波动", "制裁", "躺赢"] {
        assert!(!daily_tip.contains(w), "daily_clan tip must not contain {w}: {daily_tip}");
    }
    let vd = View { tab: Tab::Stats, mode: recent::BattleMode::Clan, stats: Stats { day: Some(day), shown: Some(day), ..Default::default() }, size: (1060.0, 2000.0), ..view() };
    let pd = super::page(&Model::default(), &d, &vd, &Flat);
    assert!(!pd.tips.iter().any(|t| t.1 == "rows"), "clan day stats must not use random rows tip");
    let rows_tip = tip_text(vd, "rows_clan");
    assert!(!rows_tip.contains("停在评价上看原因"), "rows_clan tip must not mention verdicts: {rows_tip}");
    let vh = View { tab: Tab::History, mode: recent::BattleMode::Clan, size: (1060.0, 720.0), ..view() };
    let ph = super::page(&Model::default(), &d, &vh, &Flat);
    assert!(!ph.tips.iter().any(|t| t.1 == "hist"), "clan history must not use random hist tip");
    let hist_tip = tip_text(vh, "hist_clan");
    for w in ["分房优劣", "开局预判"] {
        assert!(!hist_tip.contains(w), "hist_clan tip must not contain {w}: {hist_tip}");
    }
    let tsvs = research_tsvs();
    for key in ["daily_clan", "rows_clan", "hist_clan"] {
        let s = &super::TIPS[key];
        for lang in [Lang::En, Lang::Ja, Lang::Tw] {
            crate::lang::set(lang);
            let tr = crate::lang::t(s);
            assert_ne!(tr.as_ref(), s.as_str(), "{lang:?}: {key} missing translation");
        }
        if let Some((extra, tw)) = &tsvs {
            assert!(extra.contains(&format!("\n{s}\t")), "i18n-extra.tsv missing {key}");
            assert!(tw.contains(&format!("\t{s}\t")), "i18n-tw.tsv missing {key}");
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn audit_h01_6_history_mode_tags_never_vanish_or_truncate_across_widths() {
    let mut got = answer();
    let acc = recent::Account { id: 2_000_000_910, region: "ASIA".into(), name: "gasome".into() };
    got.answer.accounts = vec![acc.clone(), recent::Account { id: 500_000_901, region: "EU".into(), name: "gasomeeuro".into() }];
    got.answer.account = Some(acc.id);
    got.answer.battles.clear();

    let mk_past = |id: &str, mode: &str, dt: &str| {
        let mut b = fixture();
        b.mode = mode.into();
        b.date_time = dt.into();
        Past { replay_id: None, recovery: None, id: id.into(), battle: b, result: Some(Outcome::Win), duration: Some(700.0), account: Some(acc.id) }.settled()
    };
    let history = vec![
        mk_past("20261211_210000", "pvp", "11.12.2026 21:00:00"),
        mk_past("20261211_213000", "ranked", "11.12.2026 21:30:00"),
        mk_past("20261211_220000", "clan", "11.12.2026 22:00:00"),
        mk_past("20261211_223000", "pve", "11.12.2026 22:30:00"),
    ];
    let d = lists(&got, &history);

    let cases: &[(Lang, &str, &[(&str, &str)], &[f32])] = &[
        (Lang::Zh, "zh", &[("随机", "随"), ("排位", "排"), ("军团战", "军")], &[]),
        (Lang::En, "en", &[("Random", "Rnd"), ("Ranked", "Rnk"), ("Clan Battle", "CW")], &[]),
        (Lang::Tw, "tw", &[("隨機", "隨"), ("排名戰", "排"), ("軍團戰", "軍")], &[720.0, 727.0, 840.0, 887.0, 900.0, 1000.0]),
        (Lang::Ja, "ja", &[("ランダム", "PVP"), ("ランク戦", "RK"), ("クラン戦", "CW")], &[720.0, 727.0, 840.0, 887.0, 900.0, 1000.0]),
    ];

    let full_widths: Vec<f32> = (720..=920).step_by(1).chain((930..=1200).step_by(10)).map(|w| w as f32).collect();
    for &(lang, name, expected, subset) in cases {
        let widths: &[f32] = if subset.is_empty() { &full_widths } else { subset };
        for &w in widths {
            let p = super::page(
                &Model::default(),
                &d,
                &View { tab: Tab::History, size: (w, 700.0), prefs: Prefs { lang, ..Default::default() }, ..view() },
                &Flat,
            );
            crate::lang::set(Lang::Zh);
            let t = texts(&p);
            for forbidden in ["剧情", "剧"] {
                assert!(!t.contains(&forbidden), "{name} w={w}: pve mode must not emit {forbidden}");
            }
            for &(full, short) in expected {
                assert!(
                    t.contains(&full) || t.contains(&short),
                    "{name} w={w}: missing untruncated mode tag ({full} / {short}) in {t:?}"
                );
            }
            let b = boxes(&p);
            for (i, (label, r)) in b.iter().enumerate() {
                for (u, s) in &b[i + 1..] {
                    let same_line = (r.y - s.y).abs() < 4.0 && r.y > NAV && s.y > NAV && r.x >= SIDE && s.x >= SIDE;
                    let overlap = r.x < s.right() - 0.5 && s.x < r.right() - 0.5;
                    assert!(!(same_line && overlap), "{name} w={w}: {label} {r:?} overlaps {u} {s:?}");
                }
            }
        }
    }
}

#[test]
fn left_panel_goal_bar_is_full_width_below_label_and_words_solo_vs_div() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    for (division, want_sub) in [(false, "个人还要打 10.0万"), (true, "车队还要打 10.0万")] {
        let frame = m.frame.as_mut().unwrap();
        (frame.sec, frame.p) = (Some(600.0), Some(0.25));
        frame.own = Some(Own {
            with: 0.6,
            without: 0.4,
            target: 100_000.0,
            dealt: 20_000.0,
            division,
            even: Some(152_000.0),
            sure: Some(260_000.0),
            credit: 32_000.0,
        });
        let p = page(&m, &view());
        assert!(texts(&p).contains(&want_sub), "missing {want_sub} in {:?}", texts(&p));
        let bar = p.scene.items.iter().find_map(|i| match &i.kind {
            Kind::Fill { rect, color, .. } if rect.x < SIDE && (rect.h - 6.0).abs() < 0.1 && (color.a - 0.28).abs() < 0.05 => Some(*rect),
            _ => None,
        }).expect("goal bar track");
        assert!((bar.w - (SIDE - 40.0)).abs() < 0.5, "bar must be full width (right - x), got {}", bar.w);
        let small_box = boxes(&p).into_iter().find(|(t, _)| t == want_sub).map(|(_, r)| r).expect("small status text box");
        assert!(small_box.y >= bar.bottom() - 0.5, "small text {small_box:?} must sit below bar {bar:?}");
        let map_box = boxes(&p).into_iter().find(|(t, _)| t == "隔海相望").map(|(_, r)| r).expect("footer map box");
        assert!(small_box.bottom() <= map_box.y + 0.5, "small text {small_box:?} overlaps footer {map_box:?}");
    }
    crate::lang::set(Lang::En);
    assert_eq!(crate::lang::t("个人还要打 10.0万"), "Solo needs 10.0k");
    assert_eq!(crate::lang::t("车队还要打 10.0万"), "Div needs 10.0k");
    crate::lang::set(Lang::Zh);
}

#[test]
fn playback_and_pen_list_never_overlap_at_narrow_width_or_in_english() {
    let pb = replayed();
    let m = pb.model();
    let d = Lists { playback: Some(&pb), ..Lists::default() };
    crate::lang::set(Lang::En);
    for w in [580.0, 720.0, 900.0] {
        let p = super::page(&m, &d, &View { size: (w, 720.0), from: Tab::Settings, prefs: Prefs { lang: Lang::En, ..Prefs::default() }, ..view() }, &Flat);
        let mut pb_boxes: Vec<(&str, Rect)> = p.scene.items.iter().filter(|i| i.id.0 == "playback").filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, align, size, weight, .. } if *y > 670.0 => {
                let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                let left = match align { Align::Left => *x, Align::Center => *x - tw / 2.0, Align::Right => *x - tw };
                Some((text.as_str(), Rect::new(left, *y, tw, *size * 1.2)))
            }
            _ => None,
        }).collect();
        pb_boxes.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        for pair in pb_boxes.windows(2) {
            assert!(pair[0].1.right() <= pair[1].1.x + 0.5, "w={w} playback overlap {:?} vs {:?}", pair[0], pair[1]);
        }
    }
    // Pen::list on a narrow pane: name + kind must not overlap figure
    let v_narrow = View { size: (440.0, 720.0), prefs: Prefs { lang: Lang::En, ..Prefs::default() }, ..view() };
    let mut pen = Pen::new(&v_narrow, &Flat);
    pen.pane = (SIDE, 440.0);
    pen.list(0.0, "预警", "近 3 分钟", "alerts", 20.0, &[("VeryLongShipNameHere", "VeryLongReasonTextThatWouldOverflow", vec![("3.0".into(), US)])]);
    let mut row_boxes: Vec<(String, Rect)> = pen.items.iter().filter_map(|i| match &i.kind {
        Kind::Text { text, x, y, align, size, weight, .. } if *y > 40.0 => {
            let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
            let left = match align { Align::Left => *x, Align::Center => *x - tw / 2.0, Align::Right => *x - tw };
            Some((text.clone(), Rect::new(left, *y, tw, *size * 1.2)))
        }
        _ => None,
    }).collect();
    assert!(row_boxes.len() >= 2, "{row_boxes:?}");
    row_boxes.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    for pair in row_boxes.windows(2) {
        assert!(pair[0].1.right() <= pair[1].1.x + 0.5, "Pen::list overlap {:?} vs {:?}", pair[0], pair[1]);
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn translatable_cjk_player_names_are_never_translated_in_en() {
    use radar_core::live::divisions as div;
    let mut b = fixture();
    let me_idx = b.allies.players.iter().position(|p| p.is_self).unwrap();
    let mate_idx = b.allies.players.iter().position(|p| !p.is_self && p.account_id.is_some()).unwrap();
    let acc_id: i64 = b.allies.players[mate_idx].account_id.as_deref().unwrap().parse().unwrap();
    b.allies.players[mate_idx].name = "大佬".into();
    let mate_id = acc_id;
    let me_id: i64 = b.allies.players[me_idx].account_id.as_deref().unwrap().parse().unwrap();

    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    m.frame.as_mut().unwrap().alerts = vec![crate::battle::Alert { account: acc_id, ally: true, kind: "burst".into(), value: 52_000.0 }];
    m.frame.as_mut().unwrap().divisions = vec![div::Division {
        ally: true,
        accounts: vec![me_id, mate_id],
        points: 5.0,
        record: None,
        kind: div::Kind::Plain,
        core: None,
    }];
    m.review = Some(crate::review::Review {
        moments: vec![crate::review::Moment {
            sec: Some(120.0),
            kind: "burst".into(),
            ally: true,
            account: Some(acc_id),
            value: 20_000.0,
            span: Some(12.0),
            zone: None,
        }],
        ..Default::default()
    });

    let mut d = Lists::default();

    crate::lang::set(Lang::En);
    let en_view = |tab| View { tab, size: (1060.0, 900.0), prefs: Prefs { lang: Lang::En, zh: false, ..Prefs::default() }, ..view() };
    // 1. focus::alerts (live)
    let p_focus = super::page(&m, &d, &en_view(Tab::Focus), &Flat);
    let t_focus = texts(&p_focus);
    assert!(t_focus.iter().any(|s| s.starts_with("大佬 · ")), "focus alert translated player name: {t_focus:?}");
    // 2. side::mini mate (live)
    let p_mini = mini(&m, &View { size: MINI, prefs: Prefs { lang: Lang::En, zh: false, mini: [Some(Band::Mate1), None, None, None, None, None, None], ..Prefs::default() }, ..view() }, &Flat);
    let t_mini = texts(&p_mini);
    assert!(t_mini.iter().any(|s| s.ends_with(" 大佬")), "mini mate translated player name: {t_mini:?}");
    // 3. review::told (ended)
    m.ended = true;
    let p_review = super::page(&m, &d, &en_view(Tab::Focus), &Flat);
    let t_review = texts(&p_review);
    assert!(t_review.iter().any(|s| s.starts_with("大佬 · ")), "review moment translated player name: {t_review:?}");
    // 4. parts::account_switch
    let mut two = answer();
    two_accounts(&mut two, Some(0));
    two.answer.accounts[0].name = "我方".into();
    d.recent = Some(&two);
    let p_stats = super::page(&m, &d, &en_view(Tab::History), &Flat);
    let t_stats = texts(&p_stats);
    assert!(t_stats.iter().any(|s| s.contains(" · 我方 ▸")), "account button translated player name: {t_stats:?}");
    // 5. stats::days header with d.me
    let got = answer();
    d.recent = Some(&got);
    d.me = Some("大佬");
    let p_stats_me = super::page(&m, &d, &en_view(Tab::Stats), &Flat);
    let t_stats_me = texts(&p_stats_me);
    assert!(t_stats_me.iter().any(|s| s.starts_with("大佬 · ")), "stats header translated player name: {t_stats_me:?}");
    crate::lang::set(Lang::Zh);
}

#[test]
fn left_panel_at_720x400_with_curve_and_goal_never_overlaps_footer() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.curve = (0..10).map(|i| (i as f64 * 60.0, 0.5)).collect();
    let frame = m.frame.as_mut().unwrap();
    (frame.sec, frame.p) = (Some(600.0), Some(0.45));
    frame.own = Some(Own {
        with: 0.6,
        without: 0.4,
        target: 100_000.0,
        dealt: 20_000.0,
        division: false,
        even: Some(152_000.0),
        sure: Some(260_000.0),
        credit: 32_000.0,
    });
    let p = page(&m, &View { size: (984.0, 400.0), ..view() });
    let small_box = boxes(&p).into_iter().find(|(t, _)| t == "个人还要打 20.8万").map(|(_, r)| r).expect("goal small status");
    let map_box = boxes(&p).into_iter().find(|(t, _)| t == "隔海相望").map(|(_, r)| r).expect("footer map");
    assert!(small_box.bottom() <= map_box.y + 0.5 || small_box.y >= map_box.y - 6.0, "984x400 goal {small_box:?} overlaps footer {map_box:?}");
}

#[test]
fn same_div_roster_figure_adapts_to_division_size_and_battles_count() {
    let mut b = fixture();
    let p = &mut b.allies.players[0];
    p.account_id = Some("1001".into());
    let o = p.overall.as_mut().unwrap();
    o.solo_battles = 150.0;
    o.solo_win_rate = Some(52.4);
    o.div2_battles = Some(12.0);
    o.div2_win_rate = Some(66.7);
    o.div3_battles = Some(0.0);
    o.div3_win_rate = None;

    let prefs = Prefs { figs: [Some(Fig::SameDiv), None, None, None, None, None], ..Default::default() };
    let v = View { tab: Tab::Roster, prefs, size: (1060.0, 900.0), ..view() };

    // Pre-stream: falls back to solo (52.4%)
    let pre = page(&Model { battle: Some(b.clone()), ..Default::default() }, &v);
    assert!(texts(&pre).contains(&"52.4%"), "{:?}", texts(&pre));

    // In 2-man div with <20 battles: shows 66.7% (grey uncolored)
    let mk_frame = |accounts: &[i64]| -> Frame {
        serde_json::from_value(serde_json::json!({
            "clock": 1.0,
            "live": {
                "score": [],
                "ship_weights": [],
                "zone_weights": [],
                "divisions": [{
                    "ally": true,
                    "accounts": accounts,
                    "kind": "plain",
                    "points": 0.0
                }]
            }
        }))
        .unwrap()
    };
    let in_div2 = page(&Model { battle: Some(b.clone()), frame: Some(mk_frame(&[1001, 1002]).live), ..Default::default() }, &v);
    assert!(texts(&in_div2).contains(&"66.7%"), "{:?}", texts(&in_div2));

    // In 3-man div with 0 battles: shows –
    let in_div3 = page(&Model { battle: Some(b), frame: Some(mk_frame(&[1001, 1002, 1003]).live), ..Default::default() }, &v);
    assert!(!texts(&in_div3).contains(&"52.4%") && !texts(&in_div3).contains(&"66.7%"));
}

fn opening_sample() -> Model {
    let mut b = fixture();
    b.mode = "pvp".into();
    let mut p = b.enemies.players[0].clone();
    p.name = "PrivateCaptain".into();
    p.status = "ready".into();
    p.flags = Default::default();
    p.pending.clear();
    p.p13 = p13(3);
    p.p20 = None;
    p.overall.as_mut().unwrap().battles = 500.;
    p.ship.lesta = false;
    p.score = Some(1800.5);
    p.ship_stats = Some(ShipStats {
        avg_frags: None,
        survival: None,
        battles: 5., win_rate: Some(100.), avg_damage: Some(87654.), damage_ratio: Some(1.5), damage_ratio_adj: Some(1.2),
    });
    b.enemies.players = vec![p];
    Model { battle: Some(b), ..Default::default() }
}

#[test]
fn level_hidden_opening_watch_uses_signed_estimate_without_inventing_a_public_grade() {
    if radar_core::p20::is_stub() { return; }
    let mut m = opening_sample();
    let b = m.battle.as_mut().unwrap();
    b.enemies.players[0].account_id = Some("100".into());
    let mut hidden = b.enemies.players[0].clone();
    hidden.status = "hidden".into();
    hidden.account_id = Some("101".into());
    hidden.level_bias = Some(-0.20);
    hidden.overall = None;
    hidden.score = None;
    b.enemies.players.push(hidden);
    let b = m.battle.as_ref().unwrap();
    let before = opening::Opening::current(&m,b).unwrap();
    assert_eq!(before.watch[0].account_id.as_deref(),Some("101"));
    assert!(before.figure(before.watch[0], false).contains("+5.0") && !before.figure(before.watch[0], false).contains("≈"));
    m.frame = Some(Live { pulls: vec![radar_core::live::divisions::PlayerPull {account:100, points:1.0}], ..Default::default() });
    let after = opening::Opening::current(&m,b).unwrap();
    assert_eq!(after.hard[0].account_id.as_deref(),Some("101"));
    assert!(after.hard[0].score.is_none() && after.hard[0].overall.is_none());
    m.did.push(PlayerNow {account:101, sunk:Some(60.), ..Default::default()});
    let sunk = opening::Opening::current(&m,b).unwrap();
    assert!(sunk.watch.is_empty() && sunk.hard.len() == 1);
}

#[test]
fn opening_output_follows_column_choice_and_drawer_at_narrow_widths() {
    let mut m = opening_sample();
    for low in [false, true] {
        if low {
            let team = &mut m.battle.as_mut().unwrap().enemies.players;
            let mut hard = team[0].clone();
            hard.ship_stats = None;
            hard.account_id = Some("987".into());
            hard.score = Some(1900.);
            team.push(hard);
            let s = team[0].ship_stats.as_mut().unwrap();
            s.battles = 10.;
            s.avg_damage = Some(12345.);
            s.damage_ratio = Some(0.4);
            s.damage_ratio_adj = Some(0.7);
        }
        for lang in [Lang::Zh, Lang::En, Lang::Ja, Lang::Tw] {
            for width in [720., 850., 1060.] {
                for picked in [true, false] {
                    let mut prefs = Prefs { lang, streamer: true, ape: false, ..Default::default() };
                    prefs.figs = [None; Fig::MOST];
                    if picked { prefs.figs[2] = Some(Fig::ShipDamage); }
                    for opened in [false, true] {
                        let v = View { tab: Tab::Roster, prefs, size: (width, 1600.), open: opened.then_some((true, 0)), ..view() };
                        let words = texts(&page(&m, &v)).join("");
                        let hint = crate::lang::t(if low { "本船输出低" } else { "本船输出高" });
                        assert_eq!(words.matches(hint.as_ref()).count(), usize::from(opened), "{width} {lang:?} {picked} {opened}: {words}");
                        assert!(!words.contains("PrivateCaptain"));
                        if !picked && !opened {
                            let value = wan(m.battle.as_ref().unwrap().enemies.players[0].ship_stats.as_ref().unwrap().avg_damage);
                            assert!(!words.contains(&value), "{words}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn opening_waits_for_enemy_stats_preserves_raw_rows_and_recomputes_after_refresh() {
    let mut m = opening_sample();
    let v = View { tab: Tab::Roster, size: (1060., 1000.), prefs: Prefs { score: Rating::Ship, ..Default::default() }, ..view() };
    let screens = |m: &Model| [
        texts(&page(m, &v)).join(""),
        texts(&page(m, &View { tab: Tab::Focus, ..v })).join(""),
        texts(&mini(m, &View { size: MINI, ..v }, &Flat)).join(""),
    ];
    m.battle.as_mut().unwrap().imported = true;
    for words in screens(&m) {
        assert!(!words.contains("硬茬") && !words.contains("查水表中") && !words.contains("本船输出高"));
    }
    m.battle.as_mut().unwrap().imported = false;
    m.battle.as_mut().unwrap().pending = vec!["stats".into()];
    for retry in [false, true] {
        if retry {
            let b = m.battle.as_mut().unwrap();
            b.pending.clear();
            let mut waiting = b.enemies.players[0].clone();
            waiting.status = "unavailable".into();
            waiting.pending = vec!["stats".into()];
            waiting.score = None;
            b.enemies.players.push(waiting);
        }
        let [roster, focus, mini] = screens(&m);
        assert!(roster.contains("1,801") && roster.contains("8.8w"), "{roster}");
        assert!(!roster.contains("硬茬") && !roster.contains("本船输出高"), "{roster}");
        for words in [focus, mini] {
            assert!(words.contains("查水表中") && !words.contains("硬茬"), "{words}");
        }
    }
    m.battle.as_mut().unwrap().enemies.players[1].pending = vec!["extras".into()];
    let [roster, focus, mini] = screens(&m);
    // the row does not say why he is picked, the opened player does (user, 2026-12-30)
    let opened = |m: &Model| texts(&page(m, &View { open: Some((true, 0)), ..v })).join("");
    assert!(!roster.contains("硬茬") && !roster.contains("单船1801"), "{roster}");
    assert!(opened(&m).contains("硬茬 · 老手新船·单船1801"));
    for words in [focus, mini] { assert!(words.contains("场均 8.8万"), "{words}"); }
    let p = &mut m.battle.as_mut().unwrap().enemies.players[0];
    p.overall.as_mut().unwrap().battles = 9.;
    p.p13 = p13(6);
    let [_, focus, mini] = screens(&m);
    assert!(opened(&m).contains("留意 · 疑似转生·单船1801"));
    for words in [focus, mini] { assert!(words.contains("疑似转生"), "{words}"); }
    m.battle.as_mut().unwrap().enemies.players[0].status = "hidden".into();
    for words in screens(&m) {
        assert!(!words.contains("疑似转生") && !words.contains("另有留意") && !words.contains("本船输出高"), "{words}");
    }
}

#[test]
fn opening_mini_counts_follow_configured_positions_without_new_targets() {
    let mut m = opening_sample();
    let b = m.battle.as_mut().unwrap();
    let mut watch = b.enemies.players[0].clone();
    watch.p13 = p13(6);
    watch.overall.as_mut().unwrap().battles = 10.;
    watch.ship_stats = None;
    b.enemies.players.clear();
    for i in 0..4 {
        let mut p = watch.clone();
        p.account_id = Some((970 + i).to_string());
        p.score = Some(1700. - i as f64);
        if i == 3 { p.status = "hidden".into(); }
        b.enemies.players.push(p);
    }
    use Band::{Goal, Target1, Target2};
    for (bands, scores, remaining) in [
        ([Some(Target2), Some(Goal), Some(Target1)], vec![1699, 1700], 1),
        ([None, Some(Goal), Some(Target2)], vec![1699], 2),
        ([Some(Target1), None, None], vec![1700], 2),
        ([None, Some(Goal), None], vec![], 0),
    ] {
        let mut v = View { size: (MINI_MIN_W, MINI.1), ..view() };
        v.prefs.mini = [None; Band::MOST];
        v.prefs.mini[..3].copy_from_slice(&bands);
        let small = mini(&m, &v, &Flat);
        let words = texts(&small);
        let all = words.join("");
        assert_eq!(small.scene.height, small.wanted);
        assert_eq!(words.iter().filter(|&&s| s == "留意").count(), scores.len(), "{all}");
        assert!(!all.contains("1698") && !all.contains("1697"), "{all}");
        let mut last = 0;
        for score in scores {
            let at = all.find(&score.to_string()).unwrap();
            assert!(at > last, "{all}");
            last = at;
        }
        if remaining == 0 {
            assert!(!all.contains("另有留意"), "{all}");
        } else {
            assert!(all.contains(&format!("另有留意 {remaining} 人（疑似转生 {remaining} 人）")), "{all}");
        }
    }
}

#[test]
fn opening_limits_the_two_panels_but_keeps_all_roster_reasons() {
    let mut b = fixture();
    b.mode = "pvp".into();
    let mut example = b.enemies.players[0].clone();
    example.flags = Default::default();
    example.p13 = p13(3);
    example.overall.as_mut().unwrap().battles = 600.;
    example.ship_stats.as_mut().unwrap().battles = 21.;
    example.ship_stats.as_mut().unwrap().win_rate = Some(50.);
    example.ship_stats.as_mut().unwrap().damage_ratio = Some(1.);
    b.enemies.players = (0..12).map(|i| {
        let mut p = example.clone();
        p.account_id = Some((980 + i).to_string());
        p.score = Some(1950. - i as f64 * 20.);
        p.p20 = Some(radar_core::p20::Card { band: 3, display: 1611 - i });
        p
    }).collect();
    let m = Model { battle: Some(b), ..Default::default() };
    for lang in [Lang::Zh, Lang::En, Lang::Ja, Lang::Tw] {
        let v = View { size: (1060., 1600.), prefs: Prefs { lang, ..Default::default() }, ..view() };
        let mini = mini(&m, &View { size: (MINI_MIN_W, MINI.1), ..v }, &Flat);
        assert_eq!(mini.scene.height, mini.wanted);
        let focus = texts(&page(&m, &View { tab: Tab::Focus, ..v })).join("");
        let small = texts(&mini).join("");
        for score in 1600..=1608 {
            let opened = texts(&page(&m, &View { tab: Tab::Roster, open: Some((true, 1611 - score)), ..v })).join("");
            let score = score.to_string();
            assert!(opened.contains(&score), "{lang:?}: {opened}");
            assert_eq!(focus.contains(&score), score == "1608", "{lang:?}: {focus}");
            assert!(!small.contains(&score), "{lang:?}: {small}");
        }
        if lang == Lang::En { assert!(!focus.contains("实力") && !focus.contains("候补"), "{focus}"); }
    }
}

#[test]
fn opening_watch_fills_only_vacant_slots_and_preserves_order() {
    let mut b = fixture();
    b.mode = "pvp".into();
    let mut example = b.enemies.players[0].clone();
    example.flags = Default::default();
    example.p13 = p13(6);
    for hard in 0..=3 {
        b.enemies.players = (0..9).map(|i| {
            let mut p = example.clone();
            p.account_id = Some((980 + i).to_string());
            p.score = Some(1900. + i as f64);
            p.overall.as_mut().unwrap().battles = if i < hard { 500. } else { 9. };
            p
        }).collect();
        let o = opening::Opening::new(&b);
        assert_eq!((o.hard.len(), o.watch.len()), (hard, 9 - hard));
        let m = Model { battle: Some(b.clone()), ..Default::default() };
        let v = View { tab: Tab::Focus, size: (1060., 1200.), ..view() };
        let focus = texts(&page(&m, &v)).join("");
        let small = texts(&mini(&m, &View { size: MINI, ..v }, &Flat)).join("");
        for (cap, words) in [(4, focus), (2, small)] {
            let expected: Vec<_> = (0..hard).rev().chain((hard..9).rev()).take(cap).collect();
            for i in 0..9 {
                assert_eq!(words.matches(&(1900+i).to_string()).count(), usize::from(expected.contains(&i)), "hard={hard} cap={cap}: {words}");
            }
        }
    }
}

#[test]
fn opening_reasons_and_small_samples_agree_across_windows() {
    let mut b = fixture();
    b.mode = "pvp".into();
    let mut player = b.allies.players[0].clone();
    player.is_self = false;
    player.flags = Default::default();
    player.status = "ready".into();
    player.pending.clear();
    player.p13 = p13(6);
    player.ship_stats = Some(ShipStats {
        avg_frags: None,
        survival: None,
        battles: 1., win_rate: Some(100.), avg_damage: Some(0.), damage_ratio: Some(0.), damage_ratio_adj: Some(0.),
    });
    b.enemies.players = [(2001., 1827.), (600., 1700.), (300., 1600.), (9., 1543.), (1., 2400.)]
        .into_iter().enumerate().map(|(i, (games, score))| {
            let mut p = player.clone();
            p.account_id = Some((900 + i).to_string());
            p.overall.as_mut().unwrap().battles = games;
            p.score = Some(score);
            p
        }).collect();
    let mut m = Model { battle: Some(b), ..Default::default() };
    let v = View { tab: Tab::Roster, size: (1060., 1100.), ..view() };
    let roster = page(&m, &v);
    let words = texts(&roster).join("");
    assert!(words.contains("样本少") && !words.contains("·单船"), "{words}");
    for (i, why) in [(0, "老手新船·单船1827"), (3, "疑似转生·单船1543")] {
        assert!(texts(&page(&m, &View { open: Some((true, i)), ..v })).join("").contains(why), "{why}");
    }
    let focus = page(&m, &View { tab: Tab::Focus, ..v });
    let words = texts(&focus).join("");
    // The 2,400-point one-game player is first by score but ineligible. Refilling does not renumber the rest.
    assert!(words.contains("单船表现 1827 · 敌方可评第 2") && words.contains("留意") && !words.contains("2400"), "{words}");
    let small = View { size: (MINI_MIN_W, MINI.1), ..v };
    let opening = mini(&m, &small, &Flat);
    let words = texts(&opening).join("");
    assert!(words.contains("单船1827") && words.contains("单船1700"), "{words}");
    assert!(words.contains("另有留意 1 人（疑似转生 1 人）"), "{words}");
    assert_eq!(texts(&opening).iter().filter(|&&s| s == "硬茬").count(), 2);
    assert!(!texts(&opening).contains(&"留意"));
    assert!(opening.wanted >= MINI.1);
    assert_eq!(opening.wanted, opening.scene.height);
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        let prefs = Prefs { lang, streamer: true, ..small.prefs };
        let v = View { prefs, ..small };
        let narrow = mini(&m, &v, &Flat);
        let all = texts(&narrow).join("");
        for score in ["1827", "1700"] { assert!(all.contains(score), "{lang:?} {all}"); }
        let summary = crate::lang::t("另有留意 1 人（疑似转生 1 人）");
        assert_eq!(all.matches(summary.as_ref()).count(), 1, "{lang:?} {all}");
        if lang == Lang::En { assert!(all.contains("Watch +1 (possible rerolls 1)"), "{all}"); }
        for score in ["1600", "1543"] { assert!(!all.contains(score), "{lang:?} {all}"); }
        assert!(!all.contains("2400"), "{all}");
        assert!(narrow.scene.items.iter().all(|i| match &i.kind {
            Kind::Text { y, .. } => *y >= 0. && *y < narrow.wanted,
            _ => true,
        }));
        let focus = page(&m, &View { tab: Tab::Focus, size: (420., 1100.), ..v });
        let all = texts(&focus).join("");
        for score in ["1827", "1700", "1600", "1543"] { assert!(all.contains(score), "{lang:?} {all}"); }
        if lang == Lang::En { assert!(!all.contains("综合") && !all.contains("老手"), "{all}"); }
    }
    let mut frame: Frame = serde_json::from_value(serde_json::json!({
        "clock":119., "live":{"score":[],"ship_weights":[],"zone_weights":[]}
    })).unwrap();
    frame.live.sec = Some(119.);
    m.frame = Some(frame.live);
    assert!(texts(&mini(&m, &small, &Flat)).join("").contains("单船1827"));
    m.frame.as_mut().unwrap().sec = Some(120.);
    assert!(!texts(&mini(&m, &small, &Flat)).join("").contains("单船1827"));
    assert!(!texts(&page(&m, &v)).join("").contains("老手新船"));
    assert!(!texts(&mini(&m, &small, &Flat)).join("").contains("另有留意"));
    assert!(!texts(&page(&m, &View { tab: Tab::Focus, ..v })).join("").contains("疑似转生"));
    m.frame = None;
    m.ended = true;
    assert!(!texts(&mini(&m, &small, &Flat)).join("").contains("老手新船"));
}

#[test]
fn ship_same_div_uses_the_current_ship_and_confirmed_group_only() {
    let mut b = fixture();
    b.mode = "pvp".into();
    let p = &mut b.allies.players[0];
    p.account_id = Some("1001".into());
    p.status = "ready".into();
    p.flags = Default::default();
    p.overall.as_mut().unwrap().battles = 500.0;
    p.ship_modes = Some(serde_json::from_value(serde_json::json!({
        "solo":{"battles":25,"wins":11}, "div2":{"battles":12,"wins":9}, "div3":{"battles":50,"wins":31}
    })).unwrap());
    let prefs = Prefs { figs: [Some(Fig::ShipSameDiv), None, None, None, None, None], ..Default::default() };
    let v = View { tab: Tab::Roster, prefs, size: (1060.0, 900.0), ..view() };
    let mut m = Model { battle: Some(b), ..Default::default() };
    let check = |m: &Model, want: Option<&str>| {
        let rendered = page(m, &v);
        let words = texts(&rendered);
        for value in ["44.0%", "75.0%", "62.0%"] {
            assert_eq!(words.contains(&value), Some(value) == want, "{words:?}");
        }
    };
    check(&m, None);
    // A frame alone does not mean the roster is ready. Solo players have an individual
    // pull and no multi-ship division, never a division with only one member.
    m.frame = Some(Live::default());
    check(&m, None);
    m.frame.as_mut().unwrap().pulls.push(radar_core::live::divisions::PlayerPull { account: 1002, points: 0. });
    check(&m, None);
    m.frame.as_mut().unwrap().pulls.push(radar_core::live::divisions::PlayerPull { account: 1001, points: 0. });
    check(&m, Some("44.0%"));
    for (ids, expected) in [(vec![1001, 1002], "75.0%"), (vec![1001, 1002, 1003], "62.0%")] {
        let frame: Frame = serde_json::from_value(serde_json::json!({
            "clock":1.0, "live":{"score":[],"ship_weights":[],"zone_weights":[],
                "divisions":[{"ally":true,"accounts":ids,"kind":"plain","points":0.0}]}
        })).unwrap();
        m.frame = Some(frame.live);
        check(&m, Some(expected));
    }
    m.battle.as_mut().unwrap().allies.players[0].ship_modes.as_mut().unwrap().div3.wins = 51.0;
    check(&m, None);
    let p = &mut m.battle.as_mut().unwrap().allies.players[0];
    p.ship_modes.as_mut().unwrap().div3.wins = 31.0;
    p.status = "hidden".into();
    check(&m, None);
}

/// The sections of an opened player are folded until their titles are clicked, each by itself (user, 2026-12-30: "展开玩家详情后
/// 各个整合的段默认折叠，点击展开").
#[test]
fn an_opened_players_sections_unfold_one_by_one() {
    use super::roster::SECTIONS;
    let mut m = Model { battle: Some(super::shots::ranked()), ..Default::default() };
    play(&mut m);
    let open = |sections: u8, section: (Option<usize>, f32)| {
        let v = View { tab: Tab::Roster, open: Some((false, 0)), size: (1060.0, 2000.0), scale: 1.0, sections, ..Default::default() };
        page(&m, &View { fx: Fx { section, ..v.fx }, ..v })
    };
    let still = (None, f32::MAX);
    let next = |p: &Page| p.hits.iter().find(|h| h.1 == Hit::Player(false, 1)).unwrap().0.y;
    let titles = |p: &Page| p.hits.iter().filter_map(|h| if let Hit::Section(i) = h.1 { Some((i, h.0)) } else { None }).collect::<Vec<_>>();
    assert_eq!(View::default().sections, 0);
    let shut = open(0, still);
    let there: Vec<usize> = titles(&shut).iter().map(|t| t.0).collect();
    assert_eq!(there, [1, 2, 3, 4, 5], "no 逐人评分 in a ranked battle");
    let said = |p: &Page| texts(p).iter().map(|t| t.to_string()).collect::<Vec<_>>();
    // a title each, one under the other, and nothing of what they hold
    assert!(titles(&shut).windows(2).all(|w| w[1].1.y - w[0].1.y == 30.0) && titles(&shut).iter().all(|t| t.1.h == 24.0));
    assert!(["剩余血量", "本船场次", "总场次", "排位场次"].iter().all(|t| !texts(&shut).contains(t)) && texts(&shut).iter().filter(|t| **t == "▸").count() == 5, "{:?}", texts(&shut));
    // each unfolds alone: the ones after it move down by what it holds, those before it stay
    for (n, i) in there.iter().enumerate() {
        let p = open(1 << i, still);
        let grown = next(&p) - next(&shut);
        assert!(grown >= 26.0 && said(&p).iter().filter(|t| *t == "▾").count() == 1, "{} {grown}", SECTIONS[*i]);
        assert!(titles(&p).iter().zip(titles(&shut)).enumerate().all(|(k, (a, b))| a.1.y - b.1.y == if k > n { grown } else { 0.0 }), "{}", SECTIONS[*i]);
        // on the way it takes less, and nothing under it is in reach yet
        let half = open(1 << i, (Some(*i), 0.05));
        assert!(next(&half) > next(&shut) && next(&half) < next(&p) && said(&half) == said(&p), "{}", SECTIONS[*i]);
        let title = titles(&half)[n].1;
        let end = titles(&half).get(n + 1).map_or(next(&half), |t| t.1.y);
        assert!(half.tips.iter().filter(|t| t.0.x >= title.x && t.0.right() <= title.right() + 6.0 && t.0.y >= title.bottom() - 2.0 && t.0.y < end).all(|t| t.0.bottom() <= end), "{}", SECTIONS[*i]);
    }
    let all = open(u8::MAX, still);
    assert!(["剩余血量", "本船场次", "总场次", "排位场次"].iter().all(|t| texts(&all).contains(t)) && texts(&all).contains(&"历届排位"));
}

#[test]
fn detail_5_blocks_render_across_random_ranked_and_clan() {
    let mut b = fixture();
    let ship_id = b.allies.players[0].ship.id.clone();
    {
        let p = &mut b.allies.players[0];
        p.account_id = Some("1001".into());
        let o = p.overall.as_mut().unwrap();
        o.solo_battles = 100.0;
        o.solo_win_rate = Some(53.0);
        o.div2_battles = Some(40.0);
        o.div2_win_rate = Some(57.5);
        o.div3_battles = Some(10.0);
        o.div3_win_rate = Some(60.0);
        p.ship_modes = Some(ShipModes {
            solo: ShipModeCombat { battles: 12.0, wins: 7.0, damage: 700_000.0 },
            div2: ShipModeCombat { battles: 30.0, wins: 18.0, damage: 1_800_000.0 },
            div3: ShipModeCombat::default(),
            rank: None,
        });
        p.recent = Some(Recent {
            days: 5,
            battles: 10.0,
            win_rate: 60.0,
            avg_damage: 65_000.0,
            pr: Some(1500.0),
            solo: Some(RecentMode { battles: 6.0, win_rate: 50.0, avg_damage: Some(60_000.0), avg_xp: None }),
            rank: Some(RecentMode { battles: 8.0, win_rate: 62.5, avg_damage: Some(72_000.0), avg_xp: Some(1450.0) }),
            week: Some(RecentWindow {
                days: 5,
                pvp: RecentMode { battles: 10.0, win_rate: 60.0, avg_damage: Some(65_000.0), avg_xp: None },
                pr: Some(1500.0),
                solo: Some(RecentMode { battles: 6.0, win_rate: 50.0, avg_damage: Some(60_000.0), avg_xp: None }),
                rank: Some(RecentMode { battles: 8.0, win_rate: 62.5, avg_damage: Some(72_000.0), avg_xp: Some(1450.0) }),
                ..Default::default()
            }),
            month: Some(RecentWindow {
                days: 22,
                pvp: RecentMode { battles: 40.0, win_rate: 55.0, avg_damage: Some(62_000.0), avg_xp: None },
                pr: Some(1420.0),
                solo: Some(RecentMode { battles: 25.0, win_rate: 52.0, avg_damage: Some(59_000.0), avg_xp: None }),
                rank: Some(RecentMode { battles: 18.0, win_rate: 61.1, avg_damage: Some(70_000.0), avg_xp: Some(1400.0) }),
                club: Some(RecentMode { battles: 12.0, win_rate: 66.7, avg_damage: None, avg_xp: None }),
                ..Default::default()
            }),
            ships: [(ship_id, RecentShip { battles: 4.0, win_rate: 75.0, avg_damage: 80_000.0, pr: Some(1700.0) })].into(),
        });
    }
    let opened = View { tab: Tab::Roster, open: Some((false, 0)), size: (1060.0, 900.0), ..view() };

    // Random: 本船 + 近期表现 (近5天 & 近22天) + 账号生涯 + 本船单排/双排/三排
    let rand_page = page(&Model { battle: Some(b.clone()), ..Default::default() }, &opened);
    let rt = texts(&rand_page);
    for expected in ["本船", "近期表现", "账号生涯", "本船单排", "58% (12)", "本船双排", "60% (30)", "本船三排", "近5天本船场次", "近5天场次", "近22天场次", "近5天单排", "单排胜率", "双排胜率", "三排胜率"] {
        assert!(rt.contains(&expected), "Random missing {expected} in {rt:?}");
    }

    // Ranked: 近期表现 shows 近5天排位 / 近22天排位 + 近22天单野
    let mut ranked_b = b.clone();
    ranked_b.mode = "ranked".into();
    let ranked_page = page(&Model { battle: Some(ranked_b), ..Default::default() }, &opened);
    let rkt = texts(&ranked_page);
    for expected in ["近5天排位", "近5天排位经验", "近5天排位场均", "近22天排位", "近22天单野"] {
        assert!(rkt.contains(&expected), "Ranked missing {expected} in {rkt:?}");
    }

    // Clan: 近期表现 shows 近22天军团 + 近22天单野
    let mut clan_b = b.clone();
    clan_b.mode = "clan".into();
    let clan_page = page(&Model { battle: Some(clan_b), ..Default::default() }, &opened);
    let clt = texts(&clan_page);
    for expected in ["近22天军团", "近22天单野"] {
        assert!(clt.contains(&expected), "Clan missing {expected} in {clt:?}");
    }

    // M4: prefs.yuyuko == false hides cached recent stats (both 近7天本船 and 近期表现)
    let off_yuyuko = View { prefs: Prefs { yuyuko: false, ..opened.prefs }, ..opened };
    let off_page = page(&Model { battle: Some(b.clone()), ..Default::default() }, &off_yuyuko);
    let ot = texts(&off_page);
    assert!(!ot.iter().any(|t| *t == "近期表现" || t.starts_with("近5天")), "{ot:?}");

    // M6: Ranked/Clan fall back per-mode when month lacks solo/club but week has it
    let mut b_m6 = b.clone();
    b_m6.mode = "clan".into();
    let r_m6 = b_m6.allies.players[0].recent.as_mut().unwrap();
    r_m6.month.as_mut().unwrap().club = None;
    r_m6.month.as_mut().unwrap().solo = None;
    r_m6.week.as_mut().unwrap().club = Some(RecentMode { battles: 4.0, win_rate: 75.0, avg_damage: None, avg_xp: None });
    let m6_page = page(&Model { battle: Some(b_m6), ..Default::default() }, &opened);
    let m6t = texts(&m6_page);
    assert!(m6t.contains(&"近5天军团") && m6t.contains(&"近5天单野"), "{m6t:?}");

    // M9: Ranked career & seasons still render when p.overall is None
    let mut b_m9 = b;
    b_m9.mode = "ranked".into();
    let p9 = &mut b_m9.allies.players[0];
    p9.overall = None;
    let line = RankLine { battles: 40.0, wins: 22.0, damage: 2_400_000.0, xp: 56_000.0 };
    p9.ranked = Some(Ranked {
        solo: line,
        rank: line,
        ship: None,
        league: None,
        seasons: vec![Season { name: "S24".into(), tier: Some(10), league: Some(1), best_rank: Some(2), battles: 40.0, wins: 22.0, damage: 2_400_000.0 }],
        eq: None,
    });
    let m9_page = page(&Model { battle: Some(b_m9), ..Default::default() }, &opened);
    let m9t = texts(&m9_page);
    assert!(m9t.contains(&"账号生涯") && m9t.contains(&"排位场次") && m9t.contains(&"历届排位"), "{m9t:?}");
}

#[test]
fn bug5_responsive_nav_has_zero_overlap_across_languages_and_widths() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let d = Lists::default();
    for lang in [Lang::En, Lang::Zh, Lang::Ja, Lang::Tw] {
        for tab in [Tab::Focus, Tab::Roster, Tab::Stats] {
            for w in [480.0, 600.0, 720.0, 864.0, 960.0, 1060.0] {
                let v = View { tab, size: (w, PAGE_H), prefs: Prefs { lang, ..Default::default() }, ..view() };
                let p = super::page(&m, &d, &v, &Flat);
                let nav_hits: Vec<(Rect, Hit)> = p.hits.iter().copied().filter(|(r, _)| r.y < NAV).collect();
                for (i, (a, ha)) in nav_hits.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.right() <= w + 0.5, "{lang:?} {tab:?} w={w}: {ha:?} out of bounds {a:?}");
                    for (b, hb) in &nav_hits[i + 1..] {
                        let overlap = a.x < b.right() - 0.5 && b.x < a.right() - 0.5 && a.y < b.bottom() - 0.5 && b.y < a.bottom() - 0.5;
                        assert!(!overlap, "{lang:?} {tab:?} w={w}: nav hit {ha:?} {a:?} overlaps {hb:?} {b:?}");
                    }
                }
                if lang == Lang::En && w == 1060.0 {
                    let t = texts(&p);
                    assert!(t.contains(&"Data") && t.contains(&"Notes"), "English nav labels should be shortened: {t:?}");
                    assert!(!t.contains(&"Numbers") && !t.contains(&"Notebook"));
                }
            }
        }
    }
}

#[test]
fn help_renders_tables_quotes_and_all_faqs_within_card_at_narrow_and_wide() {
    let faq = &*super::help::FAQ;
    assert!(!faq.is_empty());
    let at = |p: &Page, i: usize| p.hits.iter().find(|h| h.1 == Hit::Help(i)).map(|h| h.0);

    for (i, qa) in faq.iter().enumerate() {
        assert!(!qa.a.contains("**"), "FAQ {i} contains raw '**': {}", qa.q);
    }

    for w in [720.0, 840.0, 1060.0] {
        // high enough for the longest answer: a scrollbar would narrow the card
        let base = View { tab: Tab::Help, size: (w, 8000.0), ..view() };
        let cats = &*super::help::CATS;

        for (c, cat) in cats.iter().enumerate() {
            let cat_base = View { help_cat: c, ..base };
            let shut = super::page(&Model::default(), &Lists::default(), &cat_base, &Flat);
            let first_idx = cat.items[0];
            let first_hit = at(&shut, first_idx).unwrap_or_else(|| panic!("w={w} cat={c}: missing Hit::Help({first_idx})"));
            let (pane_left, pane_right) = (first_hit.x, first_hit.right());
            for ci in 0..cats.len() {
                let pill = shut
                    .hits
                    .iter()
                    .find(|h| h.1 == Hit::HelpCat(ci))
                    .map(|h| h.0)
                    .unwrap_or_else(|| panic!("w={w} cat={c}: missing Hit::HelpCat({ci})"));
                assert!(
                    pill.x >= pane_left - 0.5 && pill.right() <= pane_right + 0.5,
                    "w={w} cat={c}: pill {ci} {pill:?} overflows [{pane_left}..{pane_right}]"
                );
            }

            for (pos, &i) in cat.items.iter().enumerate() {
                let qa = &faq[i];
                let open = super::page(&Model::default(), &Lists::default(), &View { help: Some(i), ..cat_base }, &Flat);
                let hit_i = at(&open, i).unwrap_or_else(|| panic!("w={w} faq={i}: missing Hit::Help({i})"));
                let card = open
                    .scene
                    .items
                    .iter()
                    .filter(|item| item.id.0 == "faq")
                    .find_map(|item| match item.kind {
                        Kind::Fill { rect, color, .. } if color == WHITE && rect.w >= pane_right - pane_left - 1.0 && rect.y >= hit_i.y - 48.0 * pos as f32 - 1.0 => Some(rect),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("w={w} faq={i}: missing white FAQ card"));

                let faq_texts: Vec<(&str, f32, f32, f32)> = open
                    .scene
                    .items
                    .iter()
                    .filter(|item| item.id.0 == "faq")
                    .filter_map(|item| match &item.kind {
                        Kind::Text { text, x, y, align, size, weight, .. } => {
                            let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                            let left = match align {
                                Align::Left => *x,
                                Align::Center => x - tw / 2.0,
                                Align::Right => x - tw,
                            };
                            Some((text.as_str(), left, left + tw, *y))
                        }
                        _ => None,
                    })
                    .collect();

                for &(text, left, right, y) in &faq_texts {
                    assert!(
                        left >= pane_left - 0.5 && right <= pane_right + 0.5,
                        "w={w} faq={i}: text '{text}' [{left}..{right}] overflows [{pane_left}..{pane_right}]"
                    );
                    if y >= card.y - 0.5 {
                        assert!(
                            y <= card.bottom(),
                            "w={w} faq={i}: text '{text}' y={y} outside card [{}, {}]",
                            card.y,
                            card.bottom()
                        );
                    }
                    assert!(!text.contains("**"), "w={w} faq={i}: raw '**' in drawn text '{text}'");
                }

                if let Some(&next_idx) = cat.items.get(pos + 1) {
                    let next_open = at(&open, next_idx).unwrap_or_else(|| panic!("w={w} faq={i}: missing Hit::Help({next_idx})"));
                    let next_shut = at(&shut, next_idx).unwrap_or_else(|| panic!("w={w} shut: missing Hit::Help({next_idx})"));
                    assert!(
                        next_open.y > next_shut.y,
                        "w={w} faq={i}: next row y={} must be below closed y={}",
                        next_open.y,
                        next_shut.y
                    );
                    let q_i_idx = open
                        .scene
                        .items
                        .iter()
                        .position(|item| {
                            item.id.0 == "faq"
                                && matches!(item.kind, Kind::Text { align: Align::Left, y, .. } if y >= hit_i.y && y <= hit_i.bottom())
                        })
                        .unwrap_or_else(|| panic!("w={w} faq={i}: missing question text in 'faq'"));
                    let q_next_idx = open
                        .scene
                        .items
                        .iter()
                        .position(|item| {
                            item.id.0 == "faq"
                                && matches!(item.kind, Kind::Text { align: Align::Left, y, .. } if y >= next_open.y && y <= next_open.bottom())
                        })
                        .unwrap_or_else(|| panic!("w={w} faq={i}: missing next question text in 'faq'"));
                    assert!(q_i_idx < q_next_idx, "w={w} faq={i}: FAQ items out of order");
                    let answer_end = if q_next_idx > 0
                        && open.scene.items[q_next_idx - 1].id.0 == "faq"
                        && matches!(&open.scene.items[q_next_idx - 1].kind, Kind::Text { text, align: Align::Right, .. } if text == "+")
                    {
                        q_next_idx - 1
                    } else {
                        q_next_idx
                    };
                    for item in &open.scene.items[q_i_idx + 1..answer_end] {
                        if item.id.0 != "faq" {
                            continue;
                        }
                        if let Kind::Text { text, y, .. } = &item.kind {
                            assert!(
                                *y >= hit_i.bottom() && *y <= next_open.y,
                                "w={w} faq={i}: answer text '{text}' y={y} outside [{}, {}]",
                                hit_i.bottom(),
                                next_open.y
                            );
                        }
                    }
                }

                if qa.a.contains("\n|") {
                    let has_border = open
                        .scene
                        .items
                        .iter()
                        .any(|item| item.id.0 == "faq" && matches!(item.kind, Kind::Border { rect, .. } if rect.y >= card.y - 0.5));
                    assert!(has_border, "w={w} faq={i}: table FAQ must emit Kind::Border in section 'faq'");
                    for &(text, _, _, _) in &faq_texts {
                        assert!(!text.contains('|'), "w={w} faq={i}: raw '|' left in drawn text '{text}'");
                    }
                    let mut push_clips = 0usize;
                    let mut pop_clips = 0usize;
                    for item in open.scene.items.iter().filter(|item| item.id.0 == "faq") {
                        match item.kind {
                            Kind::PushClip { rect, .. } => {
                                push_clips += 1;
                                assert!(
                                    rect.x >= pane_left - 0.5 && rect.right() <= pane_right + 0.5,
                                    "w={w} faq={i}: PushClip {rect:?} overflows [{pane_left}..{pane_right}]"
                                );
                                assert!(
                                    rect.y >= card.y - 0.5 && rect.bottom() <= card.bottom() + 0.5,
                                    "w={w} faq={i}: PushClip {rect:?} outside card [{}, {}]",
                                    card.y,
                                    card.bottom()
                                );
                            }
                            Kind::PopClip => pop_clips += 1,
                            _ => {}
                        }
                    }
                    assert!(push_clips > 0 && push_clips == pop_clips, "w={w} faq={i}: PushClip({push_clips}) != PopClip({pop_clips})");
                }

                if qa.a.contains("\n> ") {
                    for &(text, _, _, _) in &faq_texts {
                        assert!(!text.starts_with("> "), "w={w} faq={i}: unstripped '> ' prefix in drawn text '{text}'");
                    }
                }
            }
        }
    }

    for idx in [0, 4.min(faq.len() - 1)] {
        let scroll_v = View { tab: Tab::Help, size: (720.0, 720.0), help_cat: super::help::cat_of(idx), help: Some(idx), ..view() };
        let open = super::page(&Model::default(), &Lists::default(), &scroll_v, &Flat);
        let hit_i = at(&open, idx).unwrap_or_else(|| panic!("720x720 faq={idx}: missing Hit::Help({idx})"));
        let (pane_left, pane_right) = (hit_i.x, hit_i.right());
        for item in open.scene.items.iter().filter(|item| item.id.0 == "faq") {
            if let Kind::Text { text, x, align, size, weight, .. } = &item.kind {
                let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                let left = match align {
                    Align::Left => *x,
                    Align::Center => x - tw / 2.0,
                    Align::Right => x - tw,
                };
                let right = left + tw;
                assert!(
                    left >= pane_left - 0.5 && right <= pane_right + 0.5,
                    "720x720 faq={idx}: text '{text}' [{left}..{right}] overflows [{pane_left}..{pane_right}]"
                );
            }
        }
    }
}

#[test]
fn help_faq_is_not_mangled_in_non_zh_languages() {
    let faq_texts = |lang: Lang, idx: usize| -> Vec<String> {
        let cats = super::help::cats_for(lang);
        let cat = cats.iter().position(|c| c.items.contains(&idx)).unwrap_or(0);
        let mut v = View { tab: Tab::Help, size: (1060.0, 4000.0), help_cat: cat, help: Some(idx), ..view() };
        v.prefs.lang = lang;
        let p = super::page(&Model::default(), &Lists::default(), &v, &Flat);
        p.scene
            .items
            .iter()
            .filter(|item| item.id.0 == "faq")
            .filter_map(|item| match &item.kind {
                Kind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    let zh_faq = super::help::faq_for(Lang::Zh);
    let zh_cats: Vec<&[usize]> = super::help::cats_for(Lang::Zh).iter().map(|c| c.items.as_slice()).collect();
    let han = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));

    for lang in [Lang::Tw, Lang::En, Lang::Ja] {
        let faq = super::help::faq_for(lang);
        assert_eq!(faq.len(), zh_faq.len(), "{lang:?} FAQ length mismatch");
        let cats: Vec<&[usize]> = super::help::cats_for(lang).iter().map(|c| c.items.as_slice()).collect();
        assert_eq!(cats, zh_cats, "{lang:?} FAQ category grouping mismatch");
        for (i, qa) in faq.iter().enumerate() {
            assert!(!qa.cat.trim().is_empty() && !qa.q.trim().is_empty() && !qa.a.trim().is_empty(), "{lang:?} FAQ[{i}] has empty field");
            assert!(!qa.a.contains("**"), "{lang:?} FAQ[{i}] contains raw '**'");
            if lang == Lang::En && i < faq.len() - super::help::STATEMENT.len() {
                assert!(!han(&qa.cat) && !han(&qa.q) && !han(&qa.a), "En FAQ[{i}] contains Han characters");
            }
            if matches!(lang, Lang::En | Lang::Ja) {
                assert!(!qa.q.contains('万') && !qa.a.contains('万') && !qa.a.contains("5.2w"), "{lang:?} FAQ[{i}] uses Chinese damage unit");
            }
        }
        if matches!(lang, Lang::En | Lang::Ja) {
            assert!(faq[7].a.contains("≈52k"), "{lang:?} FAQ[7] missing ≈52k");
        }
    }

    for idx in [0, 8, 15] {
        let zh = faq_texts(Lang::Zh, idx);
        assert!(!zh.is_empty(), "faq={idx}: no 'faq' text items");
        for lang in [Lang::En, Lang::Ja, Lang::Tw] {
            let got = faq_texts(lang, idx);
            assert!(!got.is_empty(), "faq={idx} in {lang:?} empty");
            assert_ne!(got, zh, "faq={idx} in {lang:?} was not localized");
            if lang == Lang::En {
                assert!(got.iter().all(|s| !han(s)), "En faq={idx} rendered Han text: {got:?}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// The statement stands in both languages under a pill of its own in every window language, and the two say the same
/// things: as many headings, list rows, quotes, table rows and paragraphs, in the same order.
#[test]
fn the_statement_is_offered_in_chinese_and_english_everywhere() {
    let shape = |text: &str| -> String {
        text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.chars().next().filter(|c| "#->|".contains(*c)).unwrap_or('p')).collect()
    };
    let [(_, zh), (_, en)] = super::help::STATEMENT;
    assert_eq!(shape(zh), shape(en));
    assert_eq!(shape(zh).matches('#').count(), 8);
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        let (faq, cats) = (super::help::faq_for(lang), super::help::cats_for(lang));
        let last = cats.last().unwrap();
        assert_eq!(last.items, [faq.len() - 2, faq.len() - 1], "{lang:?}");
        for (&i, (q, a)) in last.items.iter().zip(super::help::STATEMENT) {
            assert!(faq[i].q == q && faq[i].a == a, "{lang:?} {q}");
            let mut v = View { tab: Tab::Help, size: (720.0, 4000.0), help_cat: cats.len() - 1, help: Some(i), ..view() };
            v.prefs.lang = lang;
            let p = super::page(&Model::default(), &Lists::default(), &v, &Flat);
            assert!(p.hits.iter().any(|h| h.1 == Hit::Help(i)), "{lang:?} {q}");
            let head = a.lines().next().unwrap().trim_start_matches("## ");
            assert!(p.scene.items.iter().any(|it| matches!(&it.kind, Kind::Text { text, .. } if text == head)), "{lang:?} {q} opens");
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn non_chinese_damage_uses_k_not_wan_or_w() {
    let exact = crate::battle::PlayerNow { damage: 123_400.0, exact: true, ..Default::default() };
    let approx = crate::battle::PlayerNow { damage: 123_400.0, exact: false, ..Default::default() };
    for (lang, wan_exp, block_exact, block_approx) in [
        (Lang::Zh, "12.3万", "12.3w", "≈12.3w"),
        (Lang::Tw, "12.3萬", "12.3w", "≈12.3w"),
        (Lang::En, "123k", "123k", "≈123k"),
        (Lang::Ja, "123k", "123k", "≈123k"),
    ] {
        crate::lang::set(lang);
        assert_eq!(crate::battle::wan(Some(123_400.0)), wan_exp, "{lang:?} wan");
        assert_eq!(super::roster::block_wan(Dealt::Exact(exact.dealt())), block_exact, "{lang:?} block exact");
        assert_eq!(super::roster::block_wan(Dealt::Floor(approx.dealt())), block_approx, "{lang:?} block approx");
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn help_json_matches_code_tiers_and_alerts() {
    let faq = &*super::help::FAQ;
    let mut seen = std::collections::BTreeSet::new();
    for pct in 0..=100 {
        let (label, _) = crate::battle::verdict(Some(pct as f64 / 100.0));
        seen.insert(label);
        assert!(faq[0].a.contains(label), "FAQ[0] missing verdict label '{label}' (from {pct}%)");
    }
    let expected_verdicts = ["优势在我", "大优", "顺风", "小优", "微优", "胶着", "微劣", "小劣", "逆风", "大劣", "大势已去"];
    assert_eq!(seen.len(), expected_verdicts.len(), "unexpected verdict label count: {seen:?}");
    for label in expected_verdicts {
        assert!(seen.contains(label), "battle::verdict never returned '{label}'");
        assert!(faq[0].a.contains(label), "FAQ[0] missing '{label}'");
    }

    for token in ["红", "橙", "黄", "绿", "蓝", "紫", "深紫", "彩虹", "≈5.2w"] {
        assert!(faq[7].a.contains(token), "FAQ[7] missing '{token}'");
    }

    for alert in ["连杀", "爆发", "超常发挥", "点火", "抗线"] {
        assert!(faq[8].a.contains(alert), "FAQ[8] missing alert '{alert}'");
    }
    assert!(!faq[8].a.contains("连沉预警"), "FAQ[8] must not contain '连沉预警'");
}

#[test]
fn feature14_responsive_breakpoints_and_short_sidebar_no_overlap() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let d = Lists::default();
    // Each team needs 380px for the 44px contribution column, 130px name and six stats; with less the outer columns go.
    for (w, columns, stacked) in [(1060., 3, false), (984., 2, false), (850.67, 0, false), (720., 3, true)] {
        let p = super::page(&m, &d, &View { tab: Tab::Roster, size: (w, PAGE_H), ..view() }, &Flat);
        let ally = p.hits.iter().find(|h| h.1 == Hit::Player(false, 0)).unwrap().0;
        let enemy = p.hits.iter().find(|h| h.1 == Hit::Player(true, 0)).unwrap().0;
        assert!(ally.x >= SIDE && enemy.x >= SIDE);
        assert_eq!(enemy.y > ally.bottom(), stacked, "stacking at {w}");
        if !stacked { assert!((ally.y - enemy.y).abs() < 1.0); }
        for (at_least, heads) in [(3, ["总场次", "船场次"]), (2, ["总胜率", "船胜率"]), (1, ["PR", "船场均"])] {
            assert!(heads.iter().all(|t| texts(&p).contains(t) == (columns >= at_least)), "{heads:?} at {w}");
        }
    }

    // 480x720 and 680x900 (narrow-strip / narrow-portrait): compact top bar + stacked roster keeping all 6 stat figures
    for (w, h) in [(480.0, PAGE_H), (680.0, 900.0)] {
        let p = super::page(&m, &d, &View { tab: Tab::Roster, size: (w, h), ..view() }, &Flat);
        let ally_0 = p.hits.iter().find(|h| h.1 == Hit::Player(false, 0)).unwrap().0;
        let enemy_0 = p.hits.iter().find(|h| h.1 == Hit::Player(true, 0)).unwrap().0;
        assert!((ally_0.x + ally_0.w / 2.0 - w / 2.0).abs() <= 6.0 && enemy_0.y > ally_0.bottom() + 20.0, "at {w}x{h} compact bar stacks enemies below allies");
        assert!(texts(&p).contains(&"船场均") && texts(&p).contains(&"PR"), "{w}x{h} stacked roster keeps all 6 stat figures");
    }

    // 480x720 compact top bar shows opening MM lean + 胜率 pill before 2:00, and winrate + 分房 pill from 2:00 on without overlap
    m.pre = Some(0.37);
    if let Some(f) = m.frame.as_mut() {
        f.sec = Some(60.0);
        f.p = Some(0.37);
        f.own = Some(Own { with: 0.37, without: 0.28, target: 100_000.0, dealt: 80_000.0, division: false, even: Some(150_000.0), sure: Some(295_000.0), credit: 20_000.0 });
    }
    let side_items_of = |p: &Page| -> Vec<(String, Rect)> {
        p.scene
            .items
            .iter()
            .filter(|i| i.id.0 == "side")
            .filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, align, size, weight, .. } if !text.trim().is_empty() => {
                    let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                    let left = match align {
                        Align::Left => *x,
                        Align::Center => x - tw / 2.0,
                        Align::Right => x - tw,
                    };
                    Some((text.clone(), Rect::new(left, *y - *size, tw, *size)))
                }
                _ => None,
            })
            .collect()
    };
    let check_no_overlap = |items: &[(String, Rect)], label: &str| {
        for (i, (t1, r1)) in items.iter().enumerate() {
            for (t2, r2) in &items[i + 1..] {
                if (r1.y - r2.y).abs() < 6.0 {
                    assert!(r1.right() <= r2.x + 0.5 || r2.right() <= r1.x + 0.5, "compact bar overlap ({label}) at 480: {t1} {r1:?} vs {t2} {r2:?}");
                }
            }
        }
    };
    let p_480 = super::page(&m, &d, &View { tab: Tab::Roster, size: (480.0, PAGE_H), ..view() }, &Flat);
    let side_items = side_items_of(&p_480);
    let side_joined: Vec<&str> = side_items.iter().map(|(t, _)| t.as_str()).collect();
    assert!(side_joined.contains(&"−44"), "compact bar opening shows MM lean: {side_joined:?}");
    assert!(side_joined.contains(&"胜率") && side_joined.contains(&"37%"), "compact bar opening shows 胜率 pill: {side_joined:?}");
    assert!(p_480.tips.iter().any(|(_, k)| *k == "without") && p_480.tips.iter().any(|(_, k)| *k == "forecast"), "{:?}", p_480.tips);
    assert!(side_joined.iter().any(|t| t.contains("胜率贡献")), "compact bar shows paper share: {side_joined:?}");
    assert!(side_joined.iter().any(|t| t.contains("稳赢") || t.contains("五五开") || t.contains("已稳")), "compact bar shows damage goal: {side_joined:?}");
    check_no_overlap(&side_items, "opening");

    m.frame.as_mut().unwrap().sec = Some(180.0);
    let p_480_live = super::page(&m, &d, &View { tab: Tab::Roster, size: (480.0, PAGE_H), ..view() }, &Flat);
    let live_items = side_items_of(&p_480_live);
    let live_joined: Vec<&str> = live_items.iter().map(|(t, _)| t.as_str()).collect();
    assert!(live_joined.iter().any(|t| t.contains('%')), "compact bar live shows winrate: {live_joined:?}");
    assert!(live_joined.contains(&"分房") && live_joined.contains(&"−44"), "compact bar live shows 分房 pill: {live_joined:?}");
    check_no_overlap(&live_items, "live");
    m.frame.as_mut().unwrap().sec = Some(60.0);

    // Short desktop window (1060x400): damage goal never collides with map/clock footer, and even shorter (340px / replay strip) enables sidebar scrolling
    m.curve = vec![(0.0, 0.5), (180.0, 0.62)];
    m.battle.as_mut().unwrap().mode = "ranked".into();
    let p_400 = super::page(&m, &d, &View { tab: Tab::Focus, size: (1060.0, 400.0), ..view() }, &Flat);
    let p_340 = super::page(&m, &d, &View { tab: Tab::Focus, size: (1060.0, 340.0), ..view() }, &Flat);
    assert!(p_340.side.is_some(), "very short desktop sidebar enables vertical scrolling");
    let side_texts: Vec<(String, Rect)> = p_400
        .scene
        .items
        .iter()
        .filter(|i| i.id.0 == "side" || i.id.0 == "side-low")
        .filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, size, .. } if !text.trim().is_empty() => Some((text.clone(), Rect::new(*x, *y - *size, 180.0, *size))),
            _ => None,
        })
        .collect();
    let clock_r = p_400.tips.iter().find(|t| t.1 == "clock").unwrap().0;
    for (txt, r) in &side_texts {
        if txt.contains("至少打") || txt.contains("胜率贡献") || txt.contains("已打够") {
            assert!(r.y + r.h <= clock_r.y + 0.5, "sidebar goal {txt} {r:?} collides with clock footer {clock_r:?}");
        }
    }
}

#[test]
fn h1_nav_overflow_menu_hits_precede_underlying_controls() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let v = View { tab: Tab::Settings, size: (480.0, PAGE_H), nav_menu: true, prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() };
    let p = super::page(&m, &Lists::default(), &v, &Flat);
    let dismiss_idx = p.hits.iter().position(|h| h.1 == Hit::NavDismiss).expect("NavDismiss backdrop");
    let help_idx = p.hits.iter().position(|h| h.1 == Hit::Tab(Tab::Help)).expect("Help in overflow menu");
    assert!(help_idx < dismiss_idx, "menu items must precede NavDismiss backdrop");
    let (hr, _) = p.hits[help_idx];
    let cx = hr.x + hr.w / 2.0;
    let cy = hr.y + hr.h / 2.0;
    let first_match = p.hits.iter().find(|(r, _)| r.contains(cx, cy)).map(|h| h.1);
    assert_eq!(first_match, Some(Hit::Tab(Tab::Help)), "clicking overflow item must not pass through");
}

#[test]
fn m10_l2_compact_bar_shows_warnings_and_translates_goal_at_480() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.battle.as_mut().unwrap().mode = "ranked".into();
    let p_ranked = super::page(&m, &Lists::default(), &View { size: (480.0, PAGE_H), ..view() }, &Flat);
    assert!(texts(&p_ranked).contains(&"排位为未开发功能，可能不准"), "compact bar shows ranked warning at 480");

    m.battle.as_mut().unwrap().mode = "clan".into();
    m.frame.as_mut().unwrap().sec = Some(60.0);
    let p_clan = super::page(&m, &Lists::default(), &View { size: (480.0, PAGE_H), ..view() }, &Flat);
    assert!(texts(&p_clan).contains(&"军团战只看实况"), "compact bar shows clan warning at 480");

    m.battle.as_mut().unwrap().mode = "pvp".into();
    m.frame.as_mut().unwrap().sec = Some(180.0);
    let p_en = super::page(&m, &Lists::default(), &View { size: (480.0, PAGE_H), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..view() }, &Flat);
    crate::lang::set(Lang::Zh);
    for t in texts(&p_en) {
        assert!(!t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "English compact bar leaked Chinese: {t}");
    }
}

#[test]
fn m11_short_window_with_replay_strip_keeps_usable_sidebar_viewport() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.curve = vec![(0.0, 0.5), (180.0, 0.62)];
    m.battle.as_mut().unwrap().mode = "ranked".into();
    let pb = replayed();
    let d = Lists { playback: Some(&pb), ..Lists::default() };
    let p = super::page(&m, &d, &View { tab: Tab::Focus, size: (1060.0, 400.0), ..view() }, &Flat);
    let bar = p.side.expect("400px window with replay strip should enable sidebar scroll");
    assert!(bar.area.h > 60.0, "sidebar scroll viewport too small: {:?}", bar.area);
}

#[test]
fn m4_breakpoints_with_scrollbar_preserve_six_figures() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    for w in [480.0, 984.0, 1060.0] {
        let p = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size: (w, 400.0), ..view() }, &Flat);
        assert!(p.pane.is_some(), "400px height at {w} should have scrollbar");
        let tall = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size: (w, 1400.), ..view() }, &Flat);
        for label in ["船场均", "PR", "总场次"] {
            assert_eq!(texts(&p).contains(&label), w != 984. || label != "总场次", "{label} at {w}x400");
            assert_eq!(texts(&p).contains(&label), texts(&tall).contains(&label), "scroll changed {label} at {w}");
        }
    }
}

#[test]
fn m5_compact_bar_joins_standin_and_mode_warnings() {
    let mut b = fixture();
    b.mode = "ranked".into();
    b.allies.players[0].ship.stand_in = Some("TestShip".into());
    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    let p = super::page(&m, &Lists::default(), &View { size: (480.0, PAGE_H), ..view() }, &Flat);
    let joined = texts(&p).into_iter().find(|t| t.contains("未识别舰船") && t.contains("排位为未开发功能")).unwrap_or("");
    assert!(!joined.is_empty(), "compact bar must join stand-in and ranked warnings: {:?}", texts(&p));
}

/// The sample battle in its first minute, its opening chance taken apart.
pub(super) fn taken_apart() -> Model {
    let mut m = tip_cases().swap_remove(0).2;
    let classes = [("AirCarrier", -4.6), ("Battleship", 13.4), ("Cruiser", -16.4), ("Destroyer", -11.4), ("Submarine", 0.4)];
    let parts = crate::battle::OpeningParts { p: 0.3436, classes: classes.map(|(k, n)| (k.into(), n)).to_vec(), rest: 2.96, joint: true, personal: 0.0 };
    m.joint = Some(crate::battle::JointDisplay { parts: Some(parts), ..Default::default() });
    m
}

#[test]
fn the_opening_chance_comes_apart_for_two_minutes() {
    crate::lang::set(Lang::Zh);
    let mut m = taken_apart();
    let team = |ps: &mut Vec<Player>, scores: [f64; 4]| {
        for (p, s) in ps.iter_mut().zip(scores) {
            (p.ship.kind, p.score, p.status, p.flags) = ("Cruiser".into(), Some(s), "ready".into(), Flags::default());
        }
        for p in ps.iter_mut().skip(4) {
            (p.ship.kind, p.score) = ("Battleship".into(), None);
        }
    };
    let b = m.battle.as_mut().unwrap();
    team(&mut b.allies.players, [600.0, 900.0, 1000.0, 1100.0]);
    team(&mut b.enemies.players, [1500.0, 2500.0, 1600.0, 400.0]);
    b.allies.players.iter_mut().enumerate().for_each(|(i, p)| p.is_self = i == 0);
    // a hidden record counts by its estimate, and is not named by it; the core sends no score of his
    (b.enemies.players[1].status, b.enemies.players[1].score) = ("hidden".into(), None);
    let of = |m: &Model| super::focus::breakdown(m, m.battle.as_ref().unwrap(), true);
    // 个人修正 has a row of its own once it comes to a point, and the card still adds up
    let mut own = Model { battle: m.battle.clone(), frame: m.frame.clone(), joint: m.joint.clone(), ..Default::default() };
    let parts = own.joint.as_mut().unwrap().parts.as_mut().unwrap();
    (parts.personal, parts.p) = (3.1, parts.p + 0.031);
    let with = of(&own).unwrap();
    assert!(with.p == 37 && with.p == 50 + with.rows.iter().map(|r| r.2).sum::<i32>(), "{:?}", with.rows);
    assert!(with.rows.last().is_some_and(|r| r.0 == "个人修正" && r.2 == 3) && with.rows.len() == 7);
    let bd = of(&m).unwrap();
    assert_eq!(bd.p, 34);
    assert_eq!(bd.p, 50 + bd.rows.iter().map(|r| r.2).sum::<i32>(), "what is on the card adds up: {:?}", bd.rows);
    assert_eq!(bd.rows.iter().map(|r| (r.0, r.2)).collect::<Vec<_>>(), [("巡洋", -16), ("驱逐", -11), ("航母", -5), ("潜艇", 0), ("战列", 13), ("其他", 3)]);
    let said = |i: usize| bd.rows[i].1.iter().map(|w| w.0.as_str()).collect::<String>();
    assert_eq!((said(0).as_str(), said(4).as_str()), ("均分 900 vs 1,167", ""));
    let names = bd.names.clone();
    let mut met = Model { battle: m.battle.clone(), frame: m.frame.clone(), joint: m.joint.clone(), ..Default::default() };
    met.battle.as_mut().unwrap().enemies.players[1].estimate = Some(guess(2500.0));
    let with = of(&met).unwrap();
    assert_eq!(with.rows[0].1.iter().map(|w| w.0.as_str()).collect::<String>(), "均分 900 vs 1,500");
    assert_eq!(with.names, names, "2,500 on an estimate is not 敌方最强");
    // user, 2026-12-23: "强弱染色": each average in the colour of its level
    let of_level = |score: &str| bd.rows[0].1.iter().find(|w| w.0 == score).unwrap().1;
    assert_eq!((of_level("900"), of_level("1,167")), (super::roster::score_color(900.0), super::roster::score_color(1167.0)));
    assert!(of_level("900") != of_level("1,167"));
    let ship = |p: &Player| p.ship_name(true).to_owned();
    let b = m.battle.as_ref().unwrap();
    assert_eq!(bd.names[0].1, format!("{} 1,600 · {} 1,500", ship(&b.enemies.players[2]), ship(&b.enemies.players[0])));
    // the user is not told he is the weakest
    assert_eq!(bd.names[1].1, format!("{} 900 · {} 1,000", ship(&b.allies.players[1]), ship(&b.allies.players[2])));

    let without = |change: &dyn Fn(&mut Model)| {
        let mut m = Model { battle: m.battle.clone(), frame: m.frame.clone(), joint: m.joint.clone(), ..Default::default() };
        change(&mut m);
        of(&m).is_none()
    };
    assert!(!without(&|m| m.frame.as_mut().unwrap().sec = None), "in the countdown too");
    assert!(without(&|m| m.frame.as_mut().unwrap().sec = Some(120.0)) && without(&|m| m.ended = true) && without(&|m| m.past = Some((None, None))));
    assert!(without(&|m| m.battle.as_mut().unwrap().mode = "clan".into()) && without(&|m| m.joint.as_mut().unwrap().parts = None));

    crate::lang::MISSED.with_borrow_mut(|s| s.clear());
    for lang in [Lang::Zh, Lang::En, Lang::Ja, Lang::Tw] {
        for w in [720.0, 1060.0] {
            let v = View { tab: Tab::Focus, size: (w, PAGE_H), prefs: Prefs { lang, ..view().prefs }, ..view() };
            m.frame.as_mut().unwrap().sec = Some(60.0);
            let p = super::page(&m, &Lists::default(), &v, &super::shots::Approx);
            assert!(texts(&p).contains(&"34%") && texts(&p).contains(&"−16"), "{lang:?} {w}");
            m.frame.as_mut().unwrap().sec = Some(120.0);
            let p_live = super::page(&m, &Lists::default(), &v, &Flat);
            let side_texts: Vec<_> = p_live.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, x, y, size, weight, .. } if i.id.0 == "side" && *y < 40.0 => {
                    Some((text.clone(), *x, Flat.width(text, Style::face(Font::Ui), *size, *weight)))
                }
                _ => None,
            }).collect();
            if side_texts.len() == 2 {
                let left_end = side_texts[1].1 + side_texts[1].2;
                let right_start = side_texts[0].1 - side_texts[0].2;
                assert!(left_end <= right_start, "overlap in {lang:?} at {w}: {side_texts:?}");
            }
        }
    }
    let missed = crate::lang::MISSED.with_borrow(|s| s.iter().cloned().collect::<Vec<_>>());
    assert!(missed.is_empty(), "translations missing: {missed:?}");
    crate::lang::set(Lang::Zh);
}

#[test]
fn mm_blind_review_regressions() {
    // Bug 1: hovering the live 开局分房 anchor pill at sec >= 120.0 must resolve to "without", not "chance"
    let mut m = Model { battle: Some(fixture()), pre: Some(0.56), ..Default::default() };
    play(&mut m);
    let f = m.frame.as_mut().unwrap();
    (f.sec, f.p, f.own) = (Some(120.0), Some(0.55), Some(Own { with: 0.56, without: 0.38, target: 1e5, dealt: 0.0, division: true, even: Some(1.2e5), sure: None, credit: 0.0 }));
    let p_live = page(&m, &view());
    let anchor_rect = p_live.tips.iter().find_map(|(r, k)| (*k == "without").then_some(*r)).expect("live anchor tip rect");
    let cx = anchor_rect.x + anchor_rect.w / 2.0;
    let cy = anchor_rect.y + anchor_rect.h / 2.0;
    let hit_idx = p_live.tips.iter().rposition(|(r, _)| cx >= r.x && cx <= r.right() && cy >= r.y && cy <= r.bottom()).unwrap();
    assert_eq!(p_live.tips[hit_idx].1, "without", "live anchor tip was shadowed by {:?}", p_live.tips[hit_idx].1);
    let over = View { tip: Some((cx, cy)), ..view() };
    let hovered = page(&m, &over);
    let tip_text: String = hovered.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| match &i.kind { Kind::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
    assert!(tip_text.starts_with("把你们换成同船的普通车队算胜率我方38%敌方62%相差−24"), "{tip_text}");

    let mut m2 = Model { battle: Some(fixture()), pre: Some(0.55), ..Default::default() };
    play(&mut m2);
    let f2 = m2.frame.as_mut().unwrap();
    f2.sec = Some(60.0);
    f2.own = Some(Own { with: 0.55, without: 0.25, target: 1e5, dealt: 0.0, division: true, even: Some(1.2e5), sure: None, credit: 0.0 });

    // Bug 3: none of the 11 lean labels truncate with '…' in any language using realistic Approx widths
    m2.frame.as_mut().unwrap().own.as_mut().unwrap().with = 0.56;
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        for wo in [0.05, 0.15, 0.25, 0.35, 0.42, 0.50, 0.58, 0.65, 0.75, 0.85, 0.95] {
            m2.frame.as_mut().unwrap().own.as_mut().unwrap().without = wo;
            let p = super::page(&m2, &Lists::default(), &View { tab: Tab::Focus, size: (1060.0, PAGE_H), prefs: Prefs { lang, ..view().prefs }, ..view() }, &super::shots::Approx);
            let strip_texts: Vec<&str> = p.scene.items.iter().filter_map(|i| match &i.kind {
                Kind::Text { text, y, .. } if i.id.0 == "side" && *y >= 115.0 && *y <= 150.0 => Some(text.as_str()),
                _ => None,
            }).collect();
            assert!(!strip_texts.is_empty(), "missing strip for {lang:?} wo={wo}");
            assert!(strip_texts.iter().all(|t| !t.contains('…')), "truncated lean label in {lang:?} wo={wo}: {strip_texts:?}");
        }
    }

    // Bug 4: no duplicate "{}人{}" in lang.json and English renders "{}-man {}"
    let raw_lang = include_str!("../../assets/lang.json");
    assert_eq!(raw_lang.matches("\"{}人{}\":").count(), 1, "duplicate {{}}人{{}} key in lang.json");
    crate::lang::set(Lang::En);
    assert_eq!(crate::lang::fmt("{}人{}", &["3", "Carry Div"]), "3-man Carry Div");
    crate::lang::set(Lang::Zh);
}

#[test]
fn joint_display_and_d19_estimate_are_isolated_and_labeled() {
    let mut b = fixture();
    b.allies.players[0].is_self = true;
    b.allies.players[0].account_id = Some("100".into());
    b.enemies.players[0].account_id = Some("200".into());
    b.enemies.players[1].account_id = Some("201".into());
    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    m.did = vec![
        PlayerNow { account: 100, damage: 15_000.0, exact: true, ..Default::default() },
        PlayerNow { account: 200, damage: 5_000.0, exact: false, ..Default::default() },
        PlayerNow { account: 201, damage: 45_000.0, exact: true, ..Default::default() },
    ];
    let orig_p = m.p();
    let orig_forecast = m.forecast();
    m.joint = Some(crate::battle::JointDisplay {
        rev: 1,
        active: true,
                // raw p differs on purpose: the headline must show display_p
        p: Some(0.69),
        display_p: Some(0.72),
        opening: Some(0.64),
        five: Some(0.70),
        has_credit: true,
        curve: vec![(0, 100, 0.64, 0.64), (180, 200, 0.69, 0.72)],
        damage_est: vec![(100, 99_999), (200, 32_000), (201, 88_000)],
        d19_stop: None,
        ..Default::default()
    });
    // Original model accessors remain untouched
    assert_eq!(m.p(), orig_p);
    assert_eq!(m.forecast(), orig_forecast);
    assert_eq!(m.display_p(), Some(0.72));
    assert_eq!(m.damage_est(200), Some(32_000.0));

    let p = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, ..view() }, &Flat);
    let rendered = written(&p);
    let rendered: Vec<&str> = rendered.iter().map(String::as_str).collect();
    assert!(rendered.contains(&"72%"), "headline must use J04 display_p: {rendered:?}");
    assert!(!rendered.contains(&"69%"), "headline must never show the raw p: {rendered:?}");
    assert_eq!(m.display_curve(), vec![(0.0, 0.64), (180.0, 0.72)]);
    assert!(rendered.contains(&"≈3.2w"), "non-exact enemy with positive D19 estimate must show ≈3.2w: {rendered:?}");
    assert!(!rendered.contains(&"≈8.8w"), "exact player must never be overwritten by D19 estimate");
    assert!(!rendered.contains(&"≈10.0w"), "self exact player must never show D19 estimate");

    // Stopping D19 clears damage_est immediately while J04 remains active
    m.joint.as_mut().unwrap().d19_stop = Some("boundary".into());
    assert_eq!(m.damage_est(200), None);
    let p2 = super::page(&m, &Lists::default(), &View { tab: Tab::Roster, ..view() }, &Flat);
    assert!(texts(&p2).contains(&"72%"));
    assert!(!written(&p2).iter().any(|t| t == "≈3.2w"));

    let p_focus = super::page(&m, &Lists::default(), &View { tab: Tab::Numbers, ..view() }, &Flat);
    let focus_txt = texts(&p_focus);
    let said = pct(orig_forecast.map(|p| p * 100.0), 1);
    assert!(focus_txt.contains(&said.as_str()) && !focus_txt.contains(&"64.0%"), "{said}: {focus_txt:?}");

    // Ended live battle keeps headline consistent with J04 curve while clearing D19 estimate
    m.joint.as_mut().unwrap().d19_stop = None;
    m.ended = true;
    assert_eq!(m.display_p(), Some(0.72));
    assert_eq!(m.damage_est(200), None);
}

#[test]
fn push_group_emits_only_while_animating() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    let has_group = |p: &Page| p.scene.items.iter().any(|i| matches!(i.kind, Kind::PushGroup { .. }));
    let settled = View { tab: Tab::Roster, open: Some((false, 0)), size: (1060.0, PAGE_H), ..view() };
    assert!(!has_group(&page(&m, &settled)), "settled scene must not emit PushGroup");

    let arriving = View { tab: Tab::Roster, size: (1060.0, PAGE_H), fx: Fx { arrive: 0.05, dir: 1.0, ..Fx::default() }, ..view() };
    let (coming, there) = (page(&m, &arriving), page(&m, &View { fx: Fx::default(), ..arriving }));
    assert!(!has_group(&coming) && coming.scene.items.len() == there.scene.items.len(), "coming in moves the items themselves: no layer over the page");
    assert!(coming.scene.items != there.scene.items);

    let drawer = View { tab: Tab::Roster, open: Some((false, 0)), size: (1060.0, PAGE_H), fx: Fx { roster_open: 0.05, ..Fx::default() }, ..view() };
    assert!(has_group(&page(&m, &drawer)), "opening roster drawer should emit PushGroup");

    let modal = View { tab: Tab::Focus, told: true, size: (1060.0, PAGE_H), fx: Fx { modal: 0.05, ..Fx::default() }, ..view() };
    assert!(has_group(&page(&m, &modal)), "opening modal should emit PushGroup");
}

#[test]
fn help_tab_and_cat_keep_moving_through_page_slide_tail() {
    // M7: view/help.rs slides over PAGE_SLIDE_D (0.24s) while INDICATOR_D is 0.22s.
    let mid_tab = Fx { help_tab: 0.23, help_tab_dir: 1.0, ..Fx::default() };
    let mid_cat = Fx { help_cat: 0.23, help_cat_dir: 1.0, ..Fx::default() };
    assert!(mid_tab.moving(), "help_tab must remain moving at t=0.23s (< PAGE_SLIDE_D)");
    assert!(mid_cat.moving(), "help_cat must remain moving at t=0.23s (< PAGE_SLIDE_D)");
    assert!(!Fx { help_tab: anim::PAGE_SLIDE_D, ..Fx::default() }.moving());
    assert!(!Fx { help_cat: anim::PAGE_SLIDE_D, ..Fx::default() }.moving());

    let has_slide = |p: &Page| p.scene.items.iter().any(|i| matches!(i.kind, Kind::PushGroup { dx, .. } if dx.abs() > 0.01));
    let v_tab = View { tab: Tab::Help, help_tab: HelpTab::Sponsor, size: (1060.0, PAGE_H), fx: mid_tab, ..view() };
    let v_cat = View { tab: Tab::Help, help_tab: HelpTab::Help, help_cat: 1, size: (1060.0, PAGE_H), fx: mid_cat, ..view() };
    assert!(has_slide(&page(&Model::default(), &v_tab)), "help_tab slide is still mid-overshoot at t=0.23s");
    assert!(has_slide(&page(&Model::default(), &v_cat)), "help_cat slide is still mid-overshoot at t=0.23s");
}

#[test]
fn notebook_culled_open_drawer_advances_by_scaled_height() {
    // M10: when an animating open drawer is scrolled above the viewport, draw_rows must advance by extra * open_t.
    let mut notes = radar_core::notes::Notes::default();
    for id in 101..=110u64 {
        let acc = id.to_string();
        notes.add(&acc, &format!("玩家{id}"), "开局就冲", &radar_core::notes::Place::default(), id);
    }
    let opened = (BookSec::Recent, 110u64);
    let d = Lists { notes: Some(&notes), book: Some(&opened), ..Lists::default() };
    let fx = Fx { book_open: 0.04, ..Fx::default() }; // mid-animation (open_t ~ 0.45)

    let full = super::page(&Model::default(), &d, &View { tab: Tab::Notebook, size: (1060.0, 2000.0), fx, ..view() }, &Flat);
    let settled = super::page(&Model::default(), &d, &View { tab: Tab::Notebook, size: (1060.0, 2000.0), ..view() }, &Flat);
    let y_full = full.hits.iter().find(|h| h.1 == Hit::Book(0, 101)).expect("row 101 in full view").0.y;
    let y_settled = settled.hits.iter().find(|h| h.1 == Hit::Book(0, 101)).expect("row 101 in settled view").0.y;
    assert!(y_settled - y_full > 40.0, "setup: animating drawer must be meaningfully shorter than settled ({y_full} vs {y_settled})");

    // Scroll far enough that even the unscaled drawer bottom would lie above vis_top, forcing the culled branch.
    let scroll_y = 480.0;
    let scrolled = super::page(&Model::default(), &d, &View { tab: Tab::Notebook, size: (1060.0, 460.0), pane: down(scroll_y), fx, ..view() }, &Flat);
    assert!(!scrolled.hits.iter().any(|h| h.1 == Hit::Book(0, 110)), "open drawer row 110 should be culled above viewport");
    let y_scrolled = scrolled.hits.iter().find(|h| h.1 == Hit::Book(0, 101)).expect("row 101 visible in scrolled view").0.y;
    assert!(
        ((y_scrolled + scroll_y) - y_full).abs() < 0.5,
        "culled open drawer desynced row 101 y: scrolled+offset={} vs full={}",
        y_scrolled + scroll_y,
        y_full
    );
}

#[test]
fn list_inner_preserves_ship_name_on_narrow_alert_row() {
    // M11: long alert reasons must not consume avail and drop the ship name at 480-540 DIPs.
    let long_reason = "VeryLongPlayerName · Battleship · Enemy hitting well above average";
    for w in [480.0, 540.0] {
        let v = View { size: (w, 720.0), prefs: Prefs { lang: Lang::En, ..Prefs::default() }, ..view() };
        let mut pen = Pen::new(&v, &Flat);
        let avail = (pen.pane.1 - pen.pane.0) - 32.0 - Flat.width("5.2w", Style::face(Font::Ui), 21.0, 600) - 10.0;
        let kind_w = Flat.width(long_reason, Style::face(Font::Ui), 16.0, 400);
        assert!(kind_w + 10.0 > avail, "setup: kind ({kind_w}) must exceed avail ({avail}) at w={w}");
        pen.list_raw(0.0, "预警", "近 3 分钟", "alerts", 20.0, &[("Hindenburg", long_reason, vec![("5.2w".into(), THEM)])]);
        let mut boxes: Vec<(String, Rect)> = pen.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, align, size, weight, .. } if *y > 40.0 => {
                let tw = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                let left = match align { Align::Left => *x, Align::Center => *x - tw / 2.0, Align::Right => *x - tw };
                Some((text.clone(), Rect::new(left, *y, tw, *size * 1.2)))
            }
            _ => None,
        }).collect();
        assert_eq!(boxes.len(), 3, "expected ship name, reason, and figure at w={w}: {boxes:?}");
        assert!(boxes.iter().any(|(t, _)| t == "Hindenburg"), "ship name dropped or needlessly cut at w={w}: {boxes:?}");
        assert!(boxes.iter().any(|(t, _)| t.starts_with("VeryLong") && t.ends_with('…')), "reason should truncate cleanly at w={w}: {boxes:?}");
        boxes.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        for pair in boxes.windows(2) {
            assert!(pair[0].1.right() <= pair[1].1.x + 0.5, "overlap at w={w}: {:?} vs {:?}", pair[0], pair[1]);
        }
    }

    // Also check Focus 预警 page end-to-end at narrow widths.
    let mut b = fixture();
    let idx = b.enemies.players.iter().position(|p| p.account_id.is_some()).unwrap();
    let acc_id: i64 = b.enemies.players[idx].account_id.as_deref().unwrap().parse().unwrap();
    b.enemies.players[idx].ship.id = "no-such-ship".into();
    b.enemies.players[idx].ship.name = "Hindenburg".into();
    b.enemies.players[idx].name = "VeryLongPlayerName_12345".into();
    let mut m = Model { battle: Some(b), ..Default::default() };
    play(&mut m);
    m.frame.as_mut().unwrap().alerts = vec![crate::battle::Alert { account: acc_id, ally: false, kind: "burst".into(), value: 52_000.0 }];
    for lang in [Lang::Zh, Lang::En] {
        let v = View { tab: Tab::Focus, size: (480.0, 900.0), prefs: Prefs { lang, zh: false, ..Prefs::default() }, ..view() };
        let p = super::page(&m, &Lists::default(), &v, &Flat);
        let txt = texts(&p);
        assert!(txt.iter().any(|t| t.starts_with("Hinden")), "ship name dropped at 480 ({lang:?}): {txt:?}");
        assert!(txt.iter().any(|t| t.starts_with("VeryLong")), "alert reason missing at 480 ({lang:?}): {txt:?}");
    }
    crate::lang::set(Lang::Zh);
}

/// What every reading of the win chance says: page, narrow page and mini panel.
fn chances(m: &Model) -> [Vec<String>; 3] {
    let at = |size| texts(&super::page(m, &Lists::default(), &View { tab: Tab::Roster, size, ..view() }, &Flat)).into_iter().map(String::from).collect();
    [at(view().size), at((480.0, PAGE_H)), texts(&super::side::mini(m, &View { size: MINI, ..view() }, &Flat)).into_iter().map(String::from).collect()]
}

/// original's readings apart by 30 points so that a mix shows; no switch chooses between them.
#[test]
fn every_reading_of_the_win_chance_is_of_one_model() {
    use crate::battle::JointDisplay;
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.pre = Some(0.45);
    m.curve = vec![(0.0, 0.45), (180.0, 0.42)];
    let own = Own { with: 0.45, without: 0.38, target: 1e5, dealt: 0.0, division: false, even: Some(1.5e5), sure: Some(2.0e5), credit: 0.0 };
    let f = m.frame.as_mut().unwrap();
    (f.sec, f.p, f.own) = (Some(180.0), Some(0.42), Some(own));
    let joint = |curve: Vec<(i32, u32, f64, f64)>| JointDisplay {
        rev: 1,
        active: true,
        opening: Some(0.99), // an expert's, never shown
        p: Some(0.98),       // raw, never shown
        display_p: curve.last().map(|c| c.3),
        five: Some(0.97),
        curve,
        ..Default::default()
    };
    let has = |m: &Model, want: &str, not: &[&str]| {
        for said in chances(m) {
            assert!(said.iter().any(|t| t == want) && !said.iter().any(|t| not.contains(&t.as_str()) || ["99%", "98%", "97%"].contains(&t.as_str())), "{want}: {said:?}");
        }
    };
    // running: the joint model everywhere
    m.joint = Some(joint(vec![(0, 0, 0.98, 0.64), (180, 0, 0.98, 0.72)]));
    has(&m, "72%", &["42%", "45%"]);
    assert_eq!((side_color(&m), m.display_curve()), (0x11603f, vec![(0.0, 0.64), (180.0, 0.72)]));
    // stopped, or running without a prediction yet: the original everywhere
    for (active, curve) in [(false, vec![(180, 0, 0.98, 0.72)]), (true, vec![])] {
        m.joint = Some(JointDisplay { active, ..joint(curve) });
        has(&m, "42%", &["72%", "45%"]);
        assert_eq!((side_color(&m), m.display_curve()), (0xa3282a, m.curve.clone()));
    }
    m.frame.as_mut().unwrap().sec = Some(60.0);
    has(&m, "45%", &["42%", "72%"]);
    m.joint = Some(joint(vec![(0, 0, 0.98, 0.64), (60, 0, 0.98, 0.72)]));
    has(&m, "72%", &["45%", "42%"]);
    // before the battle there is no prediction, and the history shows none
    (m.joint, m.frame.as_mut().unwrap().sec) = (Some(joint(vec![])), None);
    has(&m, "45%", &["42%", "72%"]);
    // user, 2026-12-23: "换成 Refresh31_s 的，和卡片一致": its opening number until the first live one, on the card, the
    let parts = |joint| crate::battle::OpeningParts { p: 0.18, classes: vec![("Cruiser".into(), -32.0)], rest: 0.0, joint, personal: 0.0 };
    for sec in [None, Some(1.0)] {
        m.frame.as_mut().unwrap().sec = sec;
        m.joint = Some(JointDisplay { parts: Some(parts(true)), display_p: None, ..joint(vec![]) });
        has(&m, "18%", &["42%", "45%", "72%"]);
        assert_eq!(super::focus::breakdown(&m, m.battle.as_ref().unwrap(), true).unwrap().p, 18);
        let data = super::page(&m, &Lists::default(), &View { tab: Tab::Numbers, ..view() }, &Flat);
        assert!(texts(&data).contains(&"82.0%") && !texts(&data).contains(&"55.0%"), "{:?}", texts(&data));
        m.joint.as_mut().unwrap().parts = Some(parts(false));
        has(&m, "45%", &["42%", "18%"]);
    }
    // the first live number takes over, and from 2:00 on the opening one never comes back
    m.joint = Some(JointDisplay { parts: Some(parts(true)), ..joint(vec![(1, 0, 0.98, 0.72)]) });
    has(&m, "72%", &["18%", "45%"]);
    m.frame.as_mut().unwrap().sec = Some(180.0);
    m.joint = Some(JointDisplay { active: false, parts: Some(parts(true)), ..joint(vec![]) });
    has(&m, "42%", &["18%", "45%"]);
    m.joint = Some(JointDisplay { parts: Some(parts(true)), ..joint(vec![(180, 0, 0.98, 0.72)]) });
    m.past = Some((None, None));
    assert_eq!(m.opening_p(), None);
    assert_eq!((m.display_p(), m.joint_p()), (m.p(), None));
    // and 设置 has no switch between them
    let p = super::page(&Model::default(), &Lists::default(), &View { tab: Tab::Settings, size: (840.0, 1500.0), ..view() }, &Flat);
    assert!(!texts(&p).iter().any(|t| t.contains("新版胜率") || t.contains("旧模型")), "{:?}", texts(&p));
}

/// A battle under way with 沉没风险 naming `rows`: (account's index among both sides' players, ours first, chance, alert).
pub(crate) fn sinking(rows: &[(usize, f64, u64)]) -> Model {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let b = m.battle.as_ref().unwrap();
    let ours = b.allies.players.len();
    let of = |i: usize| b.everyone().nth(i).unwrap().account_id.as_ref().unwrap().parse().unwrap();
    let sink_rows = rows.iter().map(|&(i, probability, alert)| SinkRow { account: of(i), side: u8::from(i >= ours), probability, display_probability: None, alert }).collect();
    m.joint = Some(crate::battle::JointDisplay { rev: 1, sink_status: "on".into(), sink_rows, ..Default::default() });
    m
}

#[test]
fn sink_eu_text_never_moves_a_friend_across_the_mini_cutoff() {
    let enemy = fixture().allies.players.len();
    let mut m = sinking(&[(0, 0.622430, 1), (enemy, 0.900266, 2)]);
    m.battle.as_mut().unwrap().region = Some("eu".into());
    let j = m.joint.as_mut().unwrap();
    j.lib_id = radar_cli::LIVE_LIBRARY.to_owned();
    j.sink_rows[0].display_probability = Some(0.67);
    j.sink_rows[1].display_probability = Some(0.92);
    let rows = m.sinking().unwrap();
    assert_eq!(rows[0].odds(&m), "67%");
    let pick = side::sinker(&m).unwrap();
    assert_eq!(pick.account, rows[1].account);
    assert!(pick.said.contains("92%"));
    m.joint.as_mut().unwrap().sink_rows.pop();
    assert!(side::sinker(&m).is_none());
    m.joint.as_mut().unwrap().sink_rows[0].probability = 0.65;
    assert!(side::sinker(&m).unwrap().ally);
    let text = |m: &Model| m.sinking().unwrap()[0].odds(m);
    for code in ["cn", "na", "asia"] {
        m.battle.as_mut().unwrap().region = Some(code.into());
        assert_eq!(text(&m), "65%");
    }
    m.battle.as_mut().unwrap().region = Some("eu".into());
    m.joint.as_mut().unwrap().lib_id.clear();
    assert_eq!(text(&m), "65%");
    m.joint.as_mut().unwrap().lib_id = radar_cli::LIVE_LIBRARY.to_owned();
    for invalid in [None, Some(0.5), Some(f64::NAN), Some(1.1)] {
        m.joint.as_mut().unwrap().sink_rows[0].display_probability = invalid;
        assert_eq!(text(&m), "65%");
    }
}

/// `sinking(&[])` with 胜率解读 saying one of everything it can say.
pub(crate) fn explained() -> Model {
    use radar_cli::story::*;
    let mut m = sinking(&[]);
    let b = m.battle.as_mut().unwrap();
    for (team, from) in [(&mut b.allies.players, 100), (&mut b.enemies.players, 200)] {
        for i in team.len()..12 {
            let mut p = team[1].clone();
            p.is_self = false;
            (p.account_id, p.name, p.ship.id, p.ship.name) = (Some((from + i).to_string()), format!("player{}", from + i), format!("{}", from + i), format!("Ship {i}"));
            team.push(p);
        }
    }
    // two of one ship on a side: only who sails it tells them apart
    b.allies.players[4].ship = b.allies.players[3].ship.clone();
    let seats: Vec<i64> = b.everyone().map(|p| p.account_id.as_ref().unwrap().parse().unwrap()).collect();
    assert_eq!(seats.len(), 24);
    let fact = |key, alert, flags: &[Flag]| Fact { key, start: 480, t: 560, alert, flags: flags.to_vec(), rev: 1, front: key % 4, zones: vec![], ship: None, zone: None };
    let hit = |base: f64, hp: f64| Hit { base: Some((480, base)), hp: Some((560, hp)), drops: 2, healed: true, last_hit: Some(558), focus: Some((558, vec![15, 16])), sunk: None };
    let sunk = Fact { ship: Some(Hit { sunk: Some(560), ..hit(0.68, 0.0) }), ..fact(3, 560, &[Flag::Sink]) };
    let burnt = Fact { ship: Some(Hit { focus: None, ..hit(0.9, 0.46) }), zones: vec![0, 2], ..fact(14, 560, &[Flag::Burst]) };
    let hold = |now, stopped, flip| Fact { zone: Some(Hold { was: Some(0), began: [0, 1], share: Some(0.2), stopped, flip, now }), ..fact(28, 500, &[Flag::Contest]) };
    let part = |i, v, what| Part { kind: Kind::Change, i, v, what, score: None };
    let past = |what| Part { kind: Kind::Past(500, 510), ..part(28, 0.7, what) };
    let zone = What::Zone { at: 555, from: [-1, 0], to: [0, 1] };
    let mut main = part(3, -15.2, What::Sunk { at: 560, front: 0 });
    main.score = Some([[300, 280], [300, 320]]);
    let parts = vec![
        part(14, 3.6, What::Health { from: 0.9, to: 0.46, front: 2 }), part(5, 0.6, What::Read { front: 1 }), part(6, 0.6, What::Fight { front: 3 }), part(24, 3.8, What::Others),
        part(25, 0.5, What::Score { from: [300, 280], to: [303, 284] }), part(25, 0.5, What::Zones), part(28, 0.9, zone.clone()), part(27, 0.5, What::Zone { at: 550, from: [0, 1], to: [0, 0] }),
        part(26, 0.8, What::Progress { from: 0.1, to: 0.6 }), part(29, 0.5, What::Reading), part(31, 0.6, What::Front { found: vec![] }), part(33, 0.6, What::Front { found: vec![13, 14] }),
        part(35, 0.5, What::Rest), part(36, 0.5, What::Rest), part(37, 1.5, What::Rest),
    ];
    let told: f64 = parts.iter().chain([&main]).map(|p| p.v).sum();
    let window = Window { from: 550, t: 560, p: [63.5, 57.9], main: Some(main.clone()), rest: -5.6 - told, parts };
    let since = vec![
        Since { key: 3, hp: Some(0.0), v: -4.0 }, Since { key: 14, hp: Some(0.46), v: 2.5 }, Since { key: 25, hp: None, v: 1.5 }, Since { key: 28, hp: None, v: 1.2 },
        Since { key: 32, hp: None, v: 0.6 }, Since { key: 7, hp: None, v: 0.3 },
    ];
    let stand = Stand {
        t: 560, p: 57.9, amounts: [9.3, -2.0, 1.1, 3.7, 0.2, 8.7, -1.4, -10.0, 0.0, -1.7], hidden: 0.0, personal: 0.0, since: Some(since), lineup: 5.6,
        alive: [10, 11], score: [300, 320], held: vec![(0, 1, 0), (1, -1, 1), (2, 0, -1)], fronts: [[2, 1, 0], [1, 3, 2]], past: vec![past(zone)],
    };
    let mut deep = stand.clone();
    deep.past.extend([past(What::Sunk { at: 510, front: 1 }), past(What::Zone { at: 510, from: [0, 1], to: [1, 0] })]);
    let origin = Source { stand: deep, seats: (0..24).map(|i| [f64::from(i) - 10.7, 0.8]).collect() };
    let now = Part { kind: Kind::Now, i: 5, v: 8.7, what: What::Rest, score: None };
    let recent = vec![
        sunk.clone(), burnt.clone(), hold(Some((560, 0, 1, 0.35)), None, None), hold(None, Some((540, Stop::Off)), None), hold(None, Some((540, Stop::Back(0.1))), None),
        hold(None, None, Some((540, -1, 1))), hold(None, None, Some((540, 1, -1))), hold(None, None, Some((540, 1, 0))), hold(Some((560, 0, -1, 0.35)), None, None), hold(None, None, None),
        Fact { ship: Some(Hit { sunk: Some(500), ..Hit::default() }), ..fact(20, 500, &[Flag::Sink]) }, Fact { ship: Some(Hit::default()), ..fact(21, 500, &[Flag::Focus]) },
    ];
    let story = Story {
        t: 560,
        rows: vec![
            Row { key: 3, fact: Some(sunk.clone()), part: Some((560, main)) }, Row { key: 28, fact: Some(recent[2].clone()), part: None }, Row { key: 55, fact: None, part: Some((560, now)) },
        ],
        extra: vec![Row { key: 14, fact: Some(burnt.clone()), part: None }],
        live: vec![sunk, burnt], recent, window: Some(window), stand: Some(stand), origin: Some(origin),
    };
    let j = m.joint.as_mut().unwrap();
    (j.active, j.p, j.display_p, j.story, j.seats) = (true, Some(0.58), Some(0.579), Some(story), seats);
    m
}

fn why_view(why: Option<WhyTab>, pin: Option<u8>) -> View {
    View { tab: Tab::Focus, size: (1060.0, 1400.0), why, pin, ..view() }
}

/// 胜率解读: whose, what, how much; two of one ship are told apart; off, only the heading is left to turn it on again.
#[test]
fn the_reasons_stand_on_top_of_the_page() {
    let m = explained();
    let b = m.battle.as_ref().unwrap();
    let (name, who) = (b.allies.players[3].ship_name(true).to_string(), b.allies.players[3].short_name());
    let p = page(&m, &why_view(None, None));
    let t = texts(&p);
    let all = t.join("|");
    assert!(t.contains(&"胜率解读") && t.contains(&"−15.2") && t.contains(&"+8.7") && all.contains(&format!("{name} ({who})")), "{t:?}");
    assert!(all.contains("血量 68%→0% · 沉没") && all.contains("2条船同时打") && all.contains("9:10–9:20 净变化 −5.6"), "{t:?}");
    // what of 综合局势 is whose, and what came up with no line of its own
    assert!(t.iter().any(|w| w.starts_with("开局阵容 +5.6 · 我方 ") && w.contains("沉没 −4.0")) && t.iter().any(|w| w.starts_with("同时") && w.contains("90%→46%")), "{t:?}");
    let at = |p: &Page, w: &str| p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == w => Some(*y), _ => None });
    assert!(at(&p, "胜率解读") < at(&p, "预警"));
    let off = page(&m, &View { prefs: Prefs { why: false, ..view().prefs }, ..why_view(Some(WhyTab::Last), Some(3)) });
    assert!(texts(&off).contains(&"胜率解读") && !texts(&off).iter().any(|t| t.contains("−15.2") || t.contains("详情") || t.contains("收起")));
    assert!([&p, &off].iter().all(|p| p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Why))));
    // no story yet: the place is kept, the chance is what it was
    let mut none = explained();
    none.joint.as_mut().unwrap().story = None;
    let q = page(&none, &why_view(None, None));
    assert!(texts(&q).contains(&"等待战况") && none.p() == m.p());
    // and nothing at all where nobody is told who sits where
    none.joint.as_mut().unwrap().seats.clear();
    assert!(!texts(&page(&none, &why_view(None, None))).contains(&"胜率解读"));
}

/// A playback says all of 胜率解读 but the two pages nobody worked out for it.
#[test]
fn a_replay_has_the_reasons_without_the_deep_pages() {
    let (m, p) = (explained(), replayed());
    let v = why_view(Some(WhyTab::Last), None);
    let of = |playback| super::page(&m, &Lists { playback, ..Lists::default() }, &v, &Flat);
    let tabs = |page: &Page| WhyTab::ALL.map(|t| page.hits.iter().any(|h| h.1 == Hit::WhyTab(t.0)));
    assert_eq!(tabs(&of(None)), [true; 5]);
    assert_eq!(tabs(&of(Some(&p))), [true, true, false, true, false]);
    assert!(!texts(&of(Some(&p))).contains(&"等待战况"));
}

/// A zone taken that counts against who took it says why, on its line, among the parts of the change and when tracked; one
/// that counts for them says nothing more (the user, 2026-12-24: "查原因给改法", "加小字").
#[test]
fn a_zone_that_counts_against_its_taker_says_why() {
    use radar_cli::story::{Hold, Kind as Of, Part, What};
    let (up, down) = ("占领途中已提前加分，占下后回落", "占领途中已提前扣分，占下后回升");
    let said = |to: i32, v: f64, pin| {
        let mut m = explained();
        let s = m.joint.as_mut().unwrap().story.as_mut().unwrap();
        let part = Part { kind: Of::Change, i: 28, v, what: What::Zone { at: 560, from: [0, to], to: [to, 0] }, score: None };
        s.rows[1].fact.as_mut().unwrap().zone = Some(Hold { was: Some(0), began: [0, to], share: Some(0.2), stopped: None, flip: Some((560, 0, to)), now: Some((560, to, 0, 0.0)) });
        s.rows[1].part = Some((560, part.clone()));
        let w = s.window.as_mut().unwrap();
        w.parts.retain(|p| p.i != 28);
        w.parts.push(part);
        // the detail that tells of it is the first the window has of this zone
        s.live.retain(|f| f.key != 28);
        s.live.push(s.rows[1].fact.clone().unwrap());
        let t = |tab| texts(&page(&m, &why_view(tab, pin))).join("|");
        let combined = if pin.is_some() { t(Some(WhyTab::Last)) } else { format!("{}|{}", t(None), t(Some(WhyTab::Last))) };
        [combined.matches(up).count(), combined.matches(down).count()]
    };
    for pin in [None, Some(28)] {
        assert_eq!([said(1, -1.4, pin), said(-1, 1.4, pin)], [[2, 0], [0, 2]], "{pin:?}: once on its line, once in 刚才");
        assert_eq!([said(1, 1.4, pin), said(-1, -1.4, pin), said(1, -0.04, pin)], [[0, 0]; 3], "{pin:?}");
    }
}

/// The lines of a page of 详情: what each is about, and its figure.
fn why_figures(m: &Model, tab: WhyTab) -> Vec<(String, f64)> {
    let p = page(m, &why_view(Some(tab), None));
    // the row of tabs, over the lines
    let from = p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == "最近" => Some(*y), _ => None }).unwrap();
    let mut row: Vec<(f32, f32, String)> = p.scene.items.iter().filter_map(|i| match &i.kind { Kind::Text { text, x, y, .. } if *y > from => Some((*y, *x, text.clone())), _ => None }).collect();
    let end = p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == "预警" => Some(*y), _ => None }).unwrap();
    row.retain(|r| r.0 < end);
    // the lines are 30 apart, a figure and its words a pixel or two
    row.sort_by(|a, b| a.0.total_cmp(&b.0));
    row.chunk_by(|a, b| b.0 - a.0 < 8.0).filter_map(|c| {
        let by = |a: &&(f32, f32, String), b: &&(f32, f32, String)| a.1.total_cmp(&b.1);
        Some((c.iter().min_by(by)?.2.clone(), c.iter().max_by(by)?.2.replace('−', "-").parse().ok()?))
    }).collect()
}



/// Every figure on show is of one sum: the change just now, 50 and what the chance stands on, 综合局势 and its parts.
#[test]
fn the_details_add_up() {
    let m = explained();
    let last = why_figures(&m, WhyTab::Last);
    let (all, parts) = last.split_last().unwrap();
    assert!(all.0 == "合计" && parts.len() == 17 && (parts.iter().map(|p| p.1).sum::<f64>() - all.1).abs() < 0.06 * 17.0, "{last:?}");
    let stands = why_figures(&m, WhyTab::Stands);
    let i = stands.iter().position(|p| p.0 == "综合局势").unwrap();
    let inner = &stands[i + 1..i + 8];
    assert!(inner[5].0 == "其余 1 项" && inner[6].0 == "开局阵容" && (inner.iter().map(|p| p.1).sum::<f64>() - stands[i].1).abs() < 0.4, "{stands:?}");
    let outer: f64 = stands.iter().map(|p| p.1).sum::<f64>() - inner.iter().map(|p| p.1).sum::<f64>();
    assert!(stands.len() == 17 && (50.0 + outer - 57.9).abs() < 0.6, "{outer} {stands:?}");
    // which of the models said it is nobody's concern (user, 2026-12-25: "这些信息不展示")
    for tab in [WhyTab::Last, WhyTab::Stands, WhyTab::Origin] {
        let said = texts(&page(&m, &why_view(Some(tab), None))).join("|");
        assert!(["旧雷达", "主模型", "战况 ", "J04 +", "J04 −"].iter().all(|w| !said.contains(w)), "{said}");
    }
    // as the battle begins it is all the line-ups'; with the opening missed nobody can say
    let with = |since: Option<Vec<radar_cli::story::Since>>| {
        let mut m = explained();
        let s = m.joint.as_mut().unwrap().story.as_mut().unwrap().stand.as_mut().unwrap();
        (s.since, s.lineup) = (since, 8.7);
        [None, Some(WhyTab::Stands)].map(|tab| texts(&page(&m, &why_view(tab, None))).join("|")).join("|")
    };
    let (begun, missed) = (with(Some(vec![])), with(None));
    assert!(begun.contains("开局阵容 +8.7") && begun.contains("|开局阵容|") && !begun.contains("缺开局数据"), "{begun}");
    assert!(missed.contains("缺开局数据") && !missed.contains("开局阵容"), "{missed}");
}

/// Open it is the pages alone: beside them the lines said the same twice, or a zone's older reading (user, 2026-12-25:
/// "这两块是不是冲突了"). The one tracked keeps its line.
#[test]
fn open_it_has_no_lines_above_its_pages() {
    use radar_core::live::away::Away;
    let mut m = explained();
    let j = m.joint.as_mut().unwrap();
    (j.curve, j.away) = (vec![(560, 0, 0.58, 0.579)], vec![Away { account: j.seats[14], ally: false, from: 500, to: None, back: false }]);
    let says = |tab, pin| texts(&page(&m, &why_view(tab, pin))).join("|");
    let shut = says(None, None);
    assert!(["2条船同时打", "|综合局势|", "|掉线|", "我方在占 35%", "|同时 "].iter().all(|w| shut.contains(w)) && !shut.contains("|余波|"), "{shut}");
    let open = says(Some(WhyTab::Stands), None);
    assert!(["2条船同时打", "我方在占 35%", "|同时 "].iter().all(|w| !open.contains(w)), "{open}");
    assert!(["|综合局势|", "|掉线|"].iter().all(|w| open.matches(w).count() == 1), "{open}");
    let tracked = says(Some(WhyTab::Stands), Some(3));
    assert!(tracked.find("追踪中") < tracked.find("|余波|") && tracked.contains("追踪中"), "{tracked}");
}

/// 详情 opens, turns its pages and shuts from what stood there to what will: nothing jumps at either end, what is on its
/// way out answers no pointer, and at rest the page is the one it always was.
#[test]
fn the_pages_come_and_go_in_one_move() {
    let m = explained();
    // what stands under it, down the page
    let end = |p: &Page| p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == "预警" => Some(*y), _ => None }).unwrap();
    let clip = |p: &Page| p.scene.items.iter().rev().find_map(|i| if let Kind::PushClip { rect, .. } = i.kind { Some(rect) } else { None }).unwrap();
    for (from, to) in [(None, Some(WhyTab::Last)), (Some(WhyTab::Stands), None), (Some(WhyTab::Last), Some(WhyTab::Stands)), (Some(WhyTab::Origin), Some(WhyTab::Last))] {
        for pin in [None, Some(3)] {
            let rest = [from, to].map(|tab| page(&m, &why_view(tab, pin)));
            let at = |since: f32| page(&m, &View { fx: Fx { why_turn: since, why_from: (from, rest[0].heights[2]), ..Fx::default() }, ..why_view(to, pin) });
            let (first, mid, last, done) = (at(0.0), at(0.09), at(anim::WHY_D - 0.001), at(anim::WHY_D));
            let (a, b) = (end(&rest[0]), end(&rest[1]));
            assert!(a != b, "{from:?} {to:?}: nothing to see");
            assert_eq!(end(&first), a, "{from:?} {to:?}");
            assert!(end(&mid) > a.min(b) && end(&mid) < a.max(b), "{from:?} {to:?}: {a} {} {b}", end(&mid));
            assert!((end(&last) - b).abs() < 0.1, "{from:?} {to:?}");
            assert_eq!((done.scene == rest[1].scene, done.hits == rest[1].hits), (true, true), "{from:?} {to:?}");
            // the last words are in their place, and whole, when the frames stop
            let words = |p: &Page| p.scene.items.iter().filter_map(|i| if let Kind::Text { x, y, color, .. } = &i.kind { Some((*x, *y, color.a)) } else { None }).collect::<Vec<_>>();
            let (now, then) = (words(&last), words(&rest[1]));
            assert!(now.len() == then.len() && now.iter().zip(&then).all(|(n, t)| (n.0 - t.0).abs() < 0.1 && (n.1 - t.1).abs() < 0.1 && (n.2 - t.2).abs() < 0.01), "{from:?} {to:?}");
            for p in [&first, &mid, &last] {
                let of = |f: fn(&Kind<Style>) -> bool| p.scene.items.iter().filter(|i| f(&i.kind)).count();
                assert_eq!(of(|k| matches!(k, Kind::PushClip { .. })), of(|k| matches!(k, Kind::PopClip)));
                // the pointer finds what comes, no lower than the card has got
                let here = |p: &Page| p.hits.iter().filter(|h| matches!(h.1, Hit::Pin(_) | Hit::WhyTab(_))).map(|h| h.1).collect::<Vec<_>>();
                assert_eq!(here(p), here(&rest[1]), "{from:?} {to:?}");
                let why: Vec<_> = p.tips.iter().filter(|t| t.1.starts_with("why_") && t.1 != "why_pin").map(|t| t.0).collect();
                assert!(!why.is_empty() && why.iter().all(|r| r.h == 0.0 || r.bottom() <= clip(p).bottom() + 0.01), "{from:?} {to:?}");
            }
        }
    }
    assert!(Fx { why_turn: 0.4, ..Fx::default() }.moving() && !Fx { why_turn: anim::WHY_D, ..Fx::default() }.moving());
}

/// The bar under the names slides to the page asked for, from the one before; opened, it is there at once.
#[test]
fn the_bar_slides_to_the_page_on_show() {
    let m = explained();
    let bar = |why, fx| page(&m, &View { fx, ..why_view(Some(why), None) }).scene.items.iter().find_map(|i| match i.kind {
        Kind::Fill { rect, .. } if rect.h == 2.0 && rect.x > SIDE && rect.y > 100.0 => Some(rect),
        _ => None,
    }).unwrap();
    let [last, recent] = [WhyTab::Last, WhyTab::Recent].map(|t| bar(t, Fx::default()));
    // as it was over the one before, however the names have moved since
    let at = page(&m, &why_view(Some(WhyTab::Recent), None)).hits.iter().find(|h| h.1 == Hit::WhyTab(WhyTab::Last)).unwrap().0;
    let glide = |t| feel::Glide { of: Hit::WhyTab(WhyTab::Last), from: Rect::new(last.x - at.x, last.y - at.y, last.w, last.h), t };
    let sliding = |t| bar(WhyTab::Recent, Fx { feel: feel::Feel { glide: [Some(glide(t)), None, None, None], ..Default::default() }, ..Fx::default() });
    assert_eq!((sliding(0.0).x, sliding(1.0)), (last.x, recent));
    assert!(sliding(0.5).x > last.x && sliding(0.5).x < recent.x);
}

/// A click tracks a ship or a zone: on a line of its own, whatever goes on, and marked wherever it is drawn.
#[test]
fn what_is_tracked_keeps_a_line() {
    let m = explained();
    let hits = page(&m, &why_view(None, None)).hits;
    assert!([3, 28].iter().all(|k| hits.iter().any(|h| h.1 == Hit::Pin(*k))) && !hits.iter().any(|h| h.1 == Hit::Pin(55)));
    // one that nothing goes on with, and one of the lines
    for (key, says) in [(8, "近 5 分钟没事"), (3, "追踪中")] {
        let p = page(&m, &why_view(None, Some(key)));
        let t = texts(&p);
        assert!(t.iter().any(|w| w.starts_with("追踪中") && w.contains(says)), "{key}: {t:?}");
        assert!(p.hits.iter().filter(|h| h.1 == Hit::Pin(key)).count() == 1, "{key}: once, not among the others too");
        assert!(t.iter().any(|w| w.starts_with("同时")) == (key == 8), "{key}: what came up beside them takes the free line: {t:?}");
        let rings = |v: &View| page(&m, v).scene.items.iter().filter(|i| matches!(i.kind, Kind::Border { .. })).count();
        let roster = |pin| View { tab: Tab::Roster, ..why_view(None, pin) };
        assert!(rings(&roster(Some(key))) > rings(&roster(None)), "{key} in 阵容");
    }
}

/// What came up stands on yellow for a moment; one that only went on does not.
#[test]
fn a_new_reason_lights_up() {
    let m = explained();
    let news: Vec<_> = why_news(m.joint.as_ref().unwrap().story.as_ref().unwrap()).collect();
    assert_eq!(news, [(3, 560, true), (14, 560, false)]);
    let lit = |why| {
        let p = page(&m, &View { fx: Fx { why, ..Fx::default() }, ..why_view(None, None) });
        p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if p.tips.iter().any(|t| t.1 == "why_row" && t.0 == rect) && color.r - color.b > 0.01 && color.a == 1.0)).count()
    };
    let idle = (u8::MAX, f32::INFINITY);
    assert_eq!([lit([(3, 0.0), idle, idle, idle]), lit([(3, WHY_GLOW.0), idle, idle, idle]), lit([idle; 4]), lit([(3, 0.0), (28, 0.2), idle, idle])], [1, 0, 0, 2]);
}

/// What has no room on its line goes on under it, all of it: the user, "放不下就换行".
#[test]
fn what_has_no_room_goes_on_the_next_line() {
    let m = explained();
    let said = |w: f32, tab| {
        let v = View { size: (w, 1800.0), ..why_view(tab, Some(3)) };
        let p = super::page(&m, &Lists::default(), &v, &Flat);
        let rows: Vec<Rect> = p.tips.iter().filter(|t| t.1.starts_with("why_") && t.0.w > 300.0).map(|t| t.0).collect();
        // in reading order, without the marks a line breaks at
        let mut on: Vec<(f32, f32, String)> = p.scene.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, align: Align::Left, .. } if rows.iter().any(|r| *y > r.y && *y < r.bottom()) => Some((*y, *x, text.clone())),
            _ => None,
        }).collect();
        assert!(rows.windows(2).all(|r| r[1].y >= r[0].bottom() - 0.5), "{w}: one over the other");
        assert!(on.iter().all(|t| !t.2.ends_with('…')), "{w} {tab:?}: {on:?}");
        on.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut all: Vec<char> = on.into_iter().flat_map(|t| t.2.chars().collect::<Vec<_>>()).filter(|c| !" ·".contains(*c)).collect();
        all.sort();
        (all, rows.iter().map(|r| r.h).sum::<f32>())
    };
    for tab in [None, Some(WhyTab::Last), Some(WhyTab::Stands), Some(WhyTab::Origin)] {
        let (wide, narrow) = (said(1500.0, tab), said(720.0, tab));
        assert_eq!(wide.0, narrow.0, "{tab:?}");
        assert!(narrow.1 > wide.1, "{tab:?}: {} {}", narrow.1, wide.1);
    }
}

/// At any width and in every language the figure is whole and nothing on its line runs into it.
#[test]
fn the_reasons_keep_their_figures_in_a_narrow_window() {
    let mut m = explained();
    m.battle.as_mut().unwrap().allies.players[3].name = "a_name_as_long_as_the_game_lets_it".into();
    for lang in [Lang::Zh, Lang::En, Lang::Ja, Lang::Tw] {
        for w in [400.0, 480.0, 720.0, 840.0, 1060.0] {
            for tab in WhyTab::ALL.map(|t| t.0) {
                let v = View { size: (w, 1800.0), prefs: Prefs { lang, zh: lang == Lang::Zh, ..Prefs::default() }, ..why_view(Some(tab), Some(3)) };
                let p = super::page(&m, &Lists::default(), &v, &Flat);
                for r in p.tips.iter().filter(|t| t.1.starts_with("why_")).map(|t| t.0) {
                    let mut on: Vec<(f32, f32, f32, String)> = p.scene.items.iter().filter_map(|i| match &i.kind {
                        Kind::Text { text, x, y, align, size, weight, .. } if *y > r.y && *y < r.bottom() => {
                            let long = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                            let from = if *align == Align::Right { x - long } else { *x };
                            (from >= r.x && from < r.right()).then(|| (*y, from, from + long, text.clone()))
                        }
                        _ => None,
                    }).collect();
                    on.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    assert!(on.windows(2).all(|n| n[0].0 != n[1].0 || n[0].2 <= n[1].1 + 0.5) && on.iter().all(|t| t.2 <= r.right() + 0.5), "{lang:?} {w} {tab:?}: {on:?}");
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// A story this window cannot read costs the story, not the chance.
#[test]
fn a_story_that_cannot_be_read_leaves_the_chance() {
    let j: crate::battle::JointDisplay = serde_json::from_str(r#"{"active": true, "display_p": 0.61, "seats": [1, 2], "story": {"t": "soon", "rows": 3}}"#).unwrap();
    assert!(j.story.is_none() && j.active && j.display_p == Some(0.61) && j.seats == [1, 2]);
    let whole = explained().joint.unwrap().story.unwrap();
    let again: crate::battle::JointDisplay = serde_json::from_value(serde_json::json!({"story": whole})).unwrap();
    assert!(again.story == Some(whole));
}

#[test]
fn the_ships_about_to_sink_stand_on_one_strip_under_the_alerts() {
    let ours = fixture().allies.players.len();
    let v = View { tab: Tab::Focus, size: (1060.0, 900.0), ..view() };
    let y = |p: &Page, w: &str| p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == w => Some(*y), _ => None });
    const HEAD: &str = "沉没风险 · 未来 2 分钟";
    let heads = |p: &Page| [y(p, "预警").unwrap(), y(p, HEAD).unwrap(), y(p, "敌方胜率支柱").unwrap()];
    let m = sinking(&[(0, 0.723, 2), (1, 0.5004, 1), (ours, 0.9999, 2)]);
    let full = page(&m, &v);
    let t = texts(&full);
    assert!([HEAD, "72%", ">50%", ">99%"].iter().all(|w| t.contains(w)) && !t.contains(&"50%"), "{t:?}");
    assert!(t.iter().filter(|w| **w == "我方").count() == 2 && t.contains(&"敌方"), "{t:?}");
    assert_eq!(["72%", ">50%", ">99%"].map(|w| y(&full, w)), [y(&full, "72%"); 3], "one line");
    // who sails each stands under the ship, and in its tip
    let b = m.battle.as_ref().unwrap();
    for p in [&b.allies.players[0], &b.enemies.players[0]] {
        assert!(p.is_self || t.contains(&p.short_name().as_str()), "{}: {t:?}", p.name);
    }
    assert_eq!(full.tips.iter().filter(|t| t.1 == "sink_ship").count(), 3);
    // 预警 stays put whoever comes and goes; one ship takes as much as three, none folds to the heading
    let (one, none) = (page(&sinking(&[(ours, 0.6, 1)]), &v), page(&sinking(&[]), &v));
    let [alert, head, next] = heads(&full);
    assert!(alert < head && head < next);
    assert_eq!(heads(&one), heads(&full));
    let folded = heads(&none);
    assert_eq!((folded[..2].to_vec(), (next - folded[2] - super::focus::SINK_H).abs() < 0.01), (vec![alert, head], true), "{folded:?}");
    assert!(texts(&none).contains(&"暂无") && !texts(&one).contains(&"暂无"));
    // the switch on the heading: off, the heading stays to switch it on again
    let off = page(&sinking(&[(0, 0.72, 1)]), &View { prefs: Prefs { sink: false, ..v.prefs }, ..v });
    assert!(texts(&off).contains(&HEAD) && !texts(&off).contains(&"72%") && !texts(&off).contains(&"暂无"));
    assert!([&full, &off, &none].iter().all(|p| p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Sink))));
    // somebody who is not of this battle, and a stream that stands still: nobody is named
    let mut m = sinking(&[(0, 0.72, 1)]);
    m.stalled = true;
    assert!(texts(&page(&m, &v)).contains(&"暂无"));
    (m.stalled, m.joint.as_mut().unwrap().sink_rows[0].account) = (false, 1);
    assert!(texts(&page(&m, &v)).contains(&"暂无"));
}

/// No warning where the model has none, and nothing left over once the battle, its stream or its lane ends.
#[test]
fn no_strip_without_the_model_or_after_the_battle() {
    let v = View { tab: Tab::Focus, size: (1060.0, 900.0), ..view() };
    let shows = |m: &Model| texts(&page(m, &v)).contains(&"沉没风险 · 未来 2 分钟") || texts(&mini(m, &View { size: MINI, ..view() }, &Flat)).iter().any(|t| t.contains("%沉"));
    let on = || sinking(&[(0, 0.72, 1)]);
    assert!(shows(&on()));
    for status in ["", "stopped"] {
        let mut m = on();
        m.joint.as_mut().unwrap().sink_status = status.into();
        assert!(!shows(&m), "{status:?}");
    }
    for change in [|m: &mut Model| m.ended = true, |m: &mut Model| m.past = Some((None, None)), |m: &mut Model| m.joint = None, |m: &mut Model| m.battle.as_mut().unwrap().mode = "ranked".into()] {
        let mut m = on();
        change(&mut m);
        assert!(!shows(&m));
    }
    // it feeds nothing: the rest of the page is as without it
    let rest = |m: &Model| texts(&page(m, &View { tab: Tab::Roster, ..v })).into_iter().map(String::from).collect::<Vec<_>>();
    let mut without = on();
    without.joint = None;
    assert_eq!(rest(&on()), rest(&without));
}

#[test]
fn a_ship_named_for_the_first_time_stands_on_yellow_for_a_moment() {
    let m = sinking(&[(0, 0.7, 2), (1, 0.6, 1)]);
    let lit = |alert, since| {
        let v = View { tab: Tab::Focus, size: (1060.0, 900.0), fx: Fx { sink: (alert, since), ..Fx::default() }, ..view() };
        let p = page(&m, &v);
        // its yellow has less blue than red, half faded too
        p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect.h == super::focus::SINK_H && color.r - color.b > 0.01 && color.a == 1.0)).count()
    };
    assert!(lit(2, 0.0) > 0 && lit(2, SINK_GLOW.0 - 0.3) > 0);
    assert_eq!([lit(2, SINK_GLOW.0), lit(0, 0.0), lit(3, 0.0)], [0; 3], "over; none; one that has left the list");
    assert!(Fx { sink: (1, 1.0), ..Fx::default() }.moving() && !Fx::default().moving());
}

/// A narrow window and other languages: names are cut, figures and the switch never, nothing runs into the next third.
#[test]
fn the_strip_keeps_its_figures_in_a_narrow_window() {
    let ours = fixture().allies.players.len();
    let m = sinking(&[(0, 0.72, 0), (1, 0.61, 0), (ours, 0.58, 0)]);
    for lang in [Lang::Zh, Lang::En, Lang::Ja, Lang::Tw] {
        for w in [400.0, 480.0, 720.0, 1060.0] {
            let v = View { tab: Tab::Focus, size: (w, 900.0), prefs: Prefs { lang, zh: lang == Lang::Zh, ..Prefs::default() }, ..view() };
            let p = super::page(&m, &Lists::default(), &v, &Flat);
            let mut cells: Vec<Rect> = p.tips.iter().filter(|t| t.1 == "sink_ship").map(|t| t.0).collect();
            cells.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert_eq!(cells.len(), 3, "{lang:?} {w}");
            for (cell, odds) in cells.iter().zip(["72%", "61%", "58%"]) {
                let inside: Vec<(f32, f32, String)> = p.scene.items.iter().filter_map(|i| match &i.kind {
                    // its first line; who sails it is under that
                    Kind::Text { text, x, y, align, size, weight, .. } if *y > cell.y && *y < cell.y + 35.0 => {
                        let long = Flat.width(text, Style::face(Font::Ui), *size, *weight);
                        let from = if *align == Align::Right { x - long } else { *x };
                        (from >= cell.x && from < cell.right()).then(|| (from, from + long, text.clone()))
                    }
                    _ => None,
                }).collect();
                assert!(inside.iter().any(|t| t.2 == odds) && inside.len() >= 2, "{lang:?} {w}: {inside:?}");
                let mut by_x = inside.clone();
                by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
                assert!(by_x.windows(2).all(|n| n[0].1 <= n[1].0 + 0.5) && by_x.last().unwrap().1 <= cell.right(), "{lang:?} {w}: {by_x:?}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// 主播模式: the one who sails it is named by his number, in the tip as anywhere.
#[test]
fn the_strip_names_nobody_in_streamer_mode() {
    let mut m = sinking(&[(0, 0.72, 1)]);
    let account = m.joint.as_ref().unwrap().sink_rows[0].account;
    let name = m.battle.as_ref().unwrap().player(account).unwrap().name.clone();
    m.frame.as_mut().unwrap().streamer = vec![(account, "Player_007".into())];
    let said = |m: &Model, streamer| {
        let v = View { tab: Tab::Focus, size: (1060.0, 900.0), prefs: Prefs { streamer, ..Prefs::default() }, ..view() };
        let at = page(m, &v).tips.iter().find(|t| t.1 == "sink_ship").unwrap().0;
        let v = View { tip: Some((at.x + 4.0, at.y + 4.0)), ..v };
        texts(&page(m, &v)).join("")
    };
    assert!(said(&m, true).contains("Player_007") && !said(&m, true).contains(&name), "{}", said(&m, true));
}

/// 沉没风险 has a row of its own on the mini panel (user, 2026-12-24): one ship, from 65% on, ours before theirs however
/// likely theirs is; the alert stays on its own whatever that says.
#[test]
fn the_mini_panel_names_one_ship_about_to_sink_ours_first() {
    let ours = fixture().allies.players.len();
    let v = View { size: MINI, ..view() };
    let row = |rows: &[(usize, f64, u64)], prefs: Prefs| {
        let mut m = sinking(rows);
        let account = m.battle.as_ref().unwrap().allies.players[0].account_id.as_ref().unwrap().parse().unwrap();
        m.frame.as_mut().unwrap().alerts = vec![Alert { account, ally: true, kind: "burst".into(), value: 52_000.0 }];
        let p = mini(&m, &View { prefs, ..v }, &Flat);
        assert_eq!(p.wanted, MINI.1);
        let t = texts(&p);
        assert!(t.contains(&"爆发 5.2万"), "{t:?}");
        t.iter().position(|t| t.ends_with("%沉")).map(|i| (t[i - 1].chars().next().unwrap(), t[i].to_string()))
    };
    let on = v.prefs;
    assert_eq!(row(&[(0, 0.66, 1), (1, 0.71, 1), (ours, 0.99, 1)], on), Some(('我', "71%沉".into())));
    assert_eq!(row(&[(0, 0.65, 1), (ours, 0.99, 1)], on), Some(('我', "65%沉".into())));
    assert_eq!(row(&[(0, 0.6499, 1), (ours, 0.65, 1)], on), Some(('敌', "65%沉".into())), "none of ours is likely enough");
    assert_eq!(row(&[(0, 0.64, 1), (ours, 0.6499, 1)], on), None);
    assert_eq!(row(&[(0, 0.99, 1)], Prefs { sink: false, ..on }), None, "switched off");
}

/// 局势易变 on the mini panel's head: a pill, yellow by turns while it is high, none while the battle is steady.
#[test]
fn the_mini_head_has_a_pill_while_the_battle_is_shaky() {
    let head = |level: u8, since: f32| {
        let mut m = scene("random").remove(0);
        m.joint.as_mut().unwrap().volatility.as_mut().unwrap().level = level;
        let p = mini(&m, &View { size: MINI, fx: Fx { volatile: since, ..Fx::default() }, ..view() }, &Flat);
        let said = texts(&p).iter().find(|t| t.contains("易变")).map(|t| t.to_string());
        (said, p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect.h == 17.0 && color == GOLD)))
    };
    assert_eq!(head(0, f32::INFINITY), (None, false));
    assert_eq!(head(1, f32::INFINITY), (Some("局势易变 · 中".into()), false));
    assert_eq!(head(2, 0.2), (Some("局势易变 · 高".into()), true));
    assert_eq!(head(3, 0.7), (Some("局势易变 · 很高".into()), false));
}

#[test]
fn audit_b0116_1_goal_follows_displayed_j04_win_rate() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let f = m.frame.as_mut().unwrap();
    f.sec = Some(600.0);
    f.p = Some(0.78);
    f.own = Some(Own { with: 0.6, without: 0.4, target: 100_000.0, dealt: 100_000.0, division: true, even: Some(152_000.0), sure: Some(260_000.0), credit: 0.0 });
    m.curve = vec![(600.0, 0.78)];
    m.joint = Some(crate::battle::JointDisplay {
        rev: 1,
        active: true,
                p: Some(0.53),
        display_p: Some(0.53),
        opening: Some(0.50),
        five: Some(0.52),
        has_credit: false,
        curve: vec![(0, 0, 0.50, 0.50), (600, 0, 0.53, 0.53)],
        damage_est: Vec::new(),
        d19_stop: None,
        ..Default::default()
    });

    let [wide, compact, small] = chances(&m);
    let has = |t: &[String], w: &str| t.iter().any(|x| x.contains(w));
    assert!(has(&wide, "53%") && has(&wide, "稳赢至少打") && !has(&wide, "已稳"), "{wide:?}");
    assert!(has(&compact, "53%") && has(&compact, "稳赢至少打") && !has(&compact, "已稳"), "{compact:?}");
    assert!(has(&small, "53%") && has(&small, "稳赢至少 车队") && !has(&small, "已稳"), "{small:?}");
    // the session stopped: number and goal go back together
    m.joint.as_mut().unwrap().active = false;
    for t in chances(&m) {
        assert!(has(&t, "78%") && has(&t, "已稳"), "{t:?}");
    }
}

/// ships usually deal, and in their order whatever the room.
#[test]
fn the_goals_lines_never_fall_below_what_the_ships_usually_deal() {
    let logit = |p: f64| (p / (1.0 - p)).ln();
    let own = |with: f64, without: f64| {
        let line = |p: f64| (80_000.0 + 100_000.0 * (logit(p) - logit(without))).max(0.0);
        Own { with, without, target: line(with), dealt: 0.0, division: false, even: Some(line(0.5)), sure: Some(line(0.75)), credit: 0.0 }
    };
    let whole = |g: Option<Goal>| match g {
        Some(Goal::Base(l)) => ("base", l.round()),
        Some(Goal::Even(l)) => ("even", l.round()),
        Some(Goal::Sure(l)) => ("sure", l.round()),
        Some(Goal::Done) => ("done", 0.0),
        None => ("none", 0.0),
    };
    // a good room: its even-odds line is cut to 0, and the usual damage read out of the other two without a table
    let good = own(0.8, 0.72);
    assert_eq!(good.even, Some(0.0));
    assert_eq!(whole(good.goal(Some(240_000.0), Some(0.07))), ("base", 240_000.0));
    assert_eq!(whole(good.goal(None, Some(0.07))), ("base", 80_000.0));
    assert_eq!([Some(240_000.0), None].map(|b| whole(good.goal(b, Some(0.5)))), [("sure", 288_000.0), ("sure", 96_000.0)]);
    // a bad one: the same deficit on top of the ships' own figure; without that, the line as it was
    let bad = own(0.5, 0.4);
    assert_eq!(whole(bad.goal(Some(120_000.0), Some(0.2))), ("even", 160_547.0));
    assert_eq!(whole(bad.goal(None, Some(0.2))), ("even", bad.even.unwrap().round()));
    for without in (1..100).map(|n| f64::from(n) / 100.0) {
        for base in [20_000.0, 80_000.0, 400_000.0] {
            let own = own(without.midpoint(1.0), without);
            let ((_, low), (kind, sure)) = (whole(own.goal(Some(base), Some(0.1))), whole(own.goal(Some(base), Some(0.5))));
            assert!(kind == "sure" && base <= low && low <= sure, "{without} {base}: {low} {sure}");
        }
    }
    // a log from before the three-to-one line keeps its one goal; a frame from before the forecast has none
    assert_eq!(whole(Own { sure: None, ..own(0.8, 0.6) }.goal(Some(240_000.0), Some(0.9))), ("even", 39_453.0));
    assert_eq!(Own { with: 0.0, without: 0.0, target: 0.0, even: Some(0.0), sure: Some(0.0), ..bad }.goal(Some(240_000.0), Some(0.2)), None);
}

#[test]
fn goal_lines_and_done_pct_guard_non_finite_and_out_of_bounds() {
    let base_own = Own { with: 0.6, without: 0.4, target: 100_000.0, dealt: 0.0, division: false, even: Some(152_000.0), sure: Some(260_000.0), credit: 0.0 };
    let finite_goal = |g: Option<Goal>| {
        if let Some(Goal::Base(v) | Goal::Even(v) | Goal::Sure(v)) = g {
            assert!(v.is_finite() && v > 0.0, "non-finite or non-positive goal: {g:?}");
        }
        g
    };

    // out-of-range / non-finite without falls back to logged() regardless of worth and base
    for without in [0.0, -0.1, 1.0, 1.5, f64::NAN, f64::INFINITY] {
        for sure in [260_000.0, 100_000.0] {
            let o = Own { without, sure: Some(sure), ..base_own.clone() };
            assert_eq!(finite_goal(o.goal(Some(80_000.0), Some(0.2))), Some(Goal::Even(152_000.0)), "without={without} sure={sure}");
            assert_eq!(finite_goal(o.goal(Some(80_000.0), Some(0.5))), Some(Goal::Sure(sure)), "without={without} sure={sure}");
        }
    }
    // out-of-range / non-finite with falls back cleanly
    for with in [0.0, 1.0, f64::NAN] {
        let o = Own { with, ..base_own.clone() };
        assert_eq!(finite_goal(o.goal(Some(80_000.0), Some(0.2))), Some(Goal::Even(152_000.0)), "with={with}");
        let mid = finite_goal(o.goal(Some(80_000.0), Some(0.5)));
        assert_eq!(mid, Some(if with == 1.0 { Goal::Sure(260_000.0) } else { Goal::Even(152_000.0) }), "with={with}");
    }
    // worth == None && without < 0.5 must not label ship usual damage as Even(base)
    let no_worth = Own { sure: Some(152_000.0), ..base_own.clone() };
    assert_eq!(finite_goal(no_worth.goal(Some(80_000.0), Some(0.2))), Some(Goal::Even(152_000.0)));
    let no_worth_zero_even = Own { with: 0.75, even: Some(0.0), ..base_own.clone() };
    assert_eq!(finite_goal(no_worth_zero_even.goal(Some(80_000.0), Some(0.2))), None);

    // done_pct boundary & non-finite cases
    assert_eq!(side::done_pct(f64::NAN), "–");
    assert_eq!(side::done_pct(f64::INFINITY), "–");
    assert_eq!(side::done_pct(f64::NEG_INFINITY), "–");
    assert_eq!(side::done_pct(-1.0), "0%");
    assert_eq!(side::done_pct(0.996), "99%");
    assert_eq!(side::done_pct(1.0), "100%");
    assert_eq!(side::done_pct(10.0), "999%+");

    // rendered wide column, compact bar, and mini panel never pass NaN/Inf/negative fill widths or "NaN%"/"inf%"
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut m = behind(0.5);
        m.frame.as_mut().unwrap().own.as_mut().unwrap().credit = bad;
        let goal_only = [Some(Band::Goal), None, None, None, None, None, None];
        let pages = [
            page(&m, &View { size: (1060.0, PAGE_H), ..view() }),
            page(&m, &View { size: (480.0, PAGE_H), ..view() }),
            mini(&m, &View { size: mini_size(&goal_only), prefs: Prefs { mini: goal_only, ..Default::default() }, ..view() }, &Flat),
        ];
        // left column goal bar track has h == 6.0 with translucent white; non-finite progress must not draw a solid fill bar over it
        assert!(!pages[0].scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect.h == 6.0 && color == WHITE)), "bad={bad} drew filled wide bar");
        // compact bar goal track has h == 4.0 with translucent white; non-finite progress must not draw a solid fill bar over it
        assert!(!pages[1].scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect.h == 4.0 && color == WHITE)), "bad={bad} drew filled compact bar");
        // mini panel Band::Goal progress fill (PANE @ 0.5 alpha) must stay 0 width on non-finite share
        let mini_goal_fills: Vec<f32> = pages[2].scene.items.iter().filter_map(|i| match i.kind {
            Kind::Fill { rect, color, .. } if color == Color::hex(0x14171b, 0.5) => Some(rect.w),
            _ => None,
        }).collect();
        assert_eq!(mini_goal_fills, vec![0.0], "bad={bad} mini goal progress width must be 0");
        for (idx, p) in pages.iter().enumerate() {
            let t = texts(p);
            assert!(!t.iter().any(|s| s.contains("NaN") || s.contains("inf")), "bad={bad} view={idx}: {t:?}");
            assert!(!t.iter().any(|s| s.contains("已达标") || s.contains("已够")), "bad={bad} view={idx} falsely marked made: {t:?}");
            for item in &p.scene.items {
                if let Kind::Fill { rect, color, .. } = item.kind {
                    assert!(
                        rect.x.is_finite() && rect.y.is_finite() && rect.w.is_finite() && rect.h.is_finite() && rect.w >= 0.0 && rect.h >= 0.0,
                        "bad={bad} view={idx} invalid fill rect: {rect:?}"
                    );
                    assert!(color != GOLD, "bad={bad} view={idx} must not paint gold bar");
                }
            }
        }
        // non-finite dealt/target on a legacy frame without even/sure must not draw a full/gold bar or NaN%/inf%
        for (target, dealt) in [(100_000.0, bad), (bad, 20_000.0)] {
            let mut legacy = behind(0.5);
            let o = legacy.frame.as_mut().unwrap().own.as_mut().unwrap();
            (o.even, o.sure, o.target, o.dealt) = (None, None, target, dealt);
            let p = page(&legacy, &View { size: (1060.0, PAGE_H), ..view() });
            let t = texts(&p);
            assert!(!t.iter().any(|s| s.contains("NaN") || s.contains("inf")), "legacy target={target} dealt={dealt}: {t:?}");
            assert!(!p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if !rect.w.is_finite() || rect.w < 0.0 || color == GOLD || (rect.h == 6.0 && color == WHITE))));
            if target.is_finite() {
                let carry_tip = tip_said(&legacy, "carry").expect("carry tip");
                assert!(
                    carry_tip.1.iter().all(|(_, v)| !v.contains("NaN") && !v.contains("inf"))
                        && carry_tip.1.iter().any(|(k, v)| k == "完成" && v == "–"),
                    "legacy carry tip: {carry_tip:?}"
                );
            }
        }
    }

    // negative dealt/credit and overflowed dealt/l must never display negative remaining damage or "-50%"/"-0%"
    let mut neg_goal = behind(0.5);
    neg_goal.frame.as_mut().unwrap().own.as_mut().unwrap().credit = -50_000.0;
    let p_neg = page(&neg_goal, &View { size: (1060.0, PAGE_H), ..view() });
    assert!(texts(&p_neg).contains(&"个人还要打 26.0万"), "{:?}", texts(&p_neg));

    let mut tiny_line = behind(0.5);
    let o = tiny_line.frame.as_mut().unwrap().own.as_mut().unwrap();
    (o.with, o.without, o.even, o.sure) = (0.0, 0.0, Some(1e-305), Some(1e-305));
    let p_tiny = page(&tiny_line, &View { size: (1060.0, PAGE_H), ..view() });
    assert!(!texts(&p_tiny).iter().any(|s| s.contains("还要打 -")), "{:?}", texts(&p_tiny));

    for (dealt, want_pct, want_gold) in [(-50_000.0, "已打够 0%", false), (-100.0, "已打够 0%", false), (99_600.0, "已打够 99%", false), (2_000_000.0, "999%+", true)] {
        let mut legacy = behind(0.5);
        let o = legacy.frame.as_mut().unwrap().own.as_mut().unwrap();
        (o.even, o.sure, o.target, o.dealt) = (None, None, 100_000.0, dealt);
        let p = page(&legacy, &View { size: (1060.0, PAGE_H), ..view() });
        let t = texts(&p);
        assert!(t.iter().any(|s| s.contains(want_pct)) && !t.iter().any(|s| s.contains("-%") || s.contains("-0%") || s.contains("-50%")), "dealt={dealt}: {t:?}");
        assert_eq!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, .. } if color == GOLD)), want_gold, "dealt={dealt}");
        let carry_tip = tip_said(&legacy, "carry").expect("carry tip");
        assert!(
            carry_tip.1.iter().all(|(_, v)| !v.contains("-5.0") && !v.contains("-0.0") && !v.contains("-50%") && !v.contains("-0%")),
            "dealt={dealt}: {carry_tip:?}"
        );
    }
}

#[test]
fn audit_b0116_2_goal_hysteresis_prevents_flicker() {
    let own = Own { with: 0.6, without: 0.4, target: 100_000.0, dealt: 100_000.0, division: true, even: Some(152_000.0), sure: Some(260_000.0), credit: 0.0 };
    assert_eq!(own.goal_with_history(None, [0.74, 0.75, 0.74], Some(0.725)), Some(Goal::Done));
    assert_eq!(own.goal_with_history(None, [0.74, 0.75, 0.74, 0.725], Some(0.71)), Some(Goal::Sure(260_000.0)));
    assert_eq!(own.goal_with_history(None, [0.74, 0.75, 0.71], Some(0.74)), Some(Goal::Sure(260_000.0)));

    assert_eq!(own.goal_with_history(None, [0.29, 0.30, 0.29], Some(0.275)), Some(Goal::Sure(260_000.0)));
    assert_eq!(own.goal_with_history(None, [0.29, 0.30, 0.29, 0.275], Some(0.26)), Some(Goal::Even(152_000.0)));
    assert_eq!(own.goal_with_history(None, [0.29, 0.30, 0.26], Some(0.29)), Some(Goal::Even(152_000.0)));

    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let f = m.frame.as_mut().unwrap();
    f.sec = Some(190.0);
    f.p = Some(0.50);
    f.own = Some(own);
    m.joint = Some(crate::battle::JointDisplay {
        rev: 1,
        active: true,
                // raw p under 72% on purpose: the goal's history must follow display_p like its readout does
        p: Some(0.70),
        display_p: Some(0.74),
        opening: Some(0.50),
        five: None,
        has_credit: false,
        curve: vec![(180, 0, 0.70, 0.75), (190, 0, 0.70, 0.74)],
        damage_est: Vec::new(),
        d19_stop: None,
        ..Default::default()
    });
    let v_mini = View { size: MINI, ..view() };
    let p_hold = super::side::mini(&m, &v_mini, &Flat);
    let t_hold = texts(&p_hold);
    assert!(t_hold.contains(&"已稳"), "75% -> 74% must stay 已稳: {t_hold:?}");

    m.frame.as_mut().unwrap().sec = Some(200.0);
    let j = m.joint.as_mut().unwrap();
    (j.p, j.display_p) = (Some(0.71), Some(0.71));
    j.curve.push((200, 0, 0.71, 0.71));
    let p_drop = super::side::mini(&m, &v_mini, &Flat);
    let t_drop = texts(&p_drop);
    assert!(!t_drop.contains(&"已稳") && t_drop.iter().any(|t| t.starts_with("稳赢至少 车队")), "75% -> 71% must step back to 稳赢至少: {t_drop:?}");
}

/// The battles the tips of the left column are looked at in: (name, tip, battle).
pub(super) fn tip_cases() -> Vec<(&'static str, &'static str, Model)> {
    let known = |mode: &str| {
        let mut b = fixture();
        b.mode = mode.into();
        for p in b.allies.players.iter_mut().chain(&mut b.enemies.players).filter(|p| p.status == "hidden") {
            p.status = "ready".into();
        }
        b
    };
    let own = |division: bool| Own { with: 0.4652, without: 0.3838, target: 95_000.0, dealt: 31_000.0, division, even: Some(1.2e5), sure: Some(2.1e5), credit: 0.0 };
    // the sample battle at `sec`; `pre` as `Model::add` keeps it
    let at = |sec: f64, p: f64, pre: f64, division: bool| {
        let mut m = Model { battle: Some(known("pvp")), ..Default::default() };
        play(&mut m);
        let f = m.frame.as_mut().unwrap();
        (f.sec, f.p, f.own) = (Some(sec), Some(p), Some(own(division)));
        m.pre = Some(pre);
        m
    };
    let opening = |division| at(60.0, 0.4652, 0.4652, division);
    let live = |division| at(600.0, 0.3141, 0.4652, division);
    let with = |mut m: Model, change: &dyn Fn(&mut Model)| {
        change(&mut m);
        m
    };
    let j04 = |m: Model| with(m, &|m| m.joint = Some(crate::battle::JointDisplay { rev: 1, active: true, opening: Some(0.5312), p: Some(0.1), display_p: Some(0.4127), curve: vec![(60, 0, 0.1, 0.4127)], ..Default::default() }));
    let past = |brief: Option<recent::Brief>| Model { battle: Some(known("pvp")), past: Some((Some(Outcome::Loss), Some(900.0))), brief, ..Default::default() };
    let brief = |div| recent::Brief { with: Some(0.4652), wo: Some(0.3838), margin: Some(0.4949), div, ..Default::default() };
    let hidden = |m: &mut Model| m.battle.as_mut().unwrap().allies.players[1].status = "hidden".into();
    vec![
        ("without-alone", "without", opening(false)),
        ("without-division", "without", opening(true)),
        ("without-after-2min", "without", live(false)),
        ("forecast-alone", "forecast", opening(false)),
        ("forecast-division", "forecast", opening(true)),
        ("forecast-personal", "forecast", at(60.0, 0.4949, 0.4949, false)),
        ("forecast-hidden", "forecast", with(at(60.0, 0.4949, 0.4949, false), &hidden)),
        ("chance-new-model-opening", "chance", j04(opening(false))),
        ("forecast-no-own", "forecast", with(opening(false), &|m| m.frame = None)),
        ("past-alone", "chance_past", past(Some(brief(1)))),
        ("past-division", "chance_past", past(Some(brief(3)))),
        ("past-no-own", "chance_past", past(None)),
        ("chance", "chance", live(false)),
        ("chance-new-model", "chance", j04(live(false))),
        ("chance-same", "chance", at(600.0, 0.4652, 0.4652, false)),
        ("chance-clan", "chance", with(live(false), &|m| m.battle.as_mut().unwrap().mode = "clan".into())),
        ("chance-ended", "chance", with(live(false), &|m| m.ended = true)),
        ("carry-alone", "carry", opening(false)),
        ("carry-division", "carry", live(true)),
        ("carry-old-log", "carry", with(live(false), &|m| m.frame.as_mut().unwrap().own.as_mut().unwrap().even = None)),
    ]
}
/// Where the pointer goes to see the tip `key` of a page, and what is under it there.
pub(super) fn over(p: &Page, key: &str) -> Option<(f32, f32)> {
    let (r, _) = p.tips.iter().find(|t| t.1 == key)?;
    // the pill of 分房 lies on the figure's corner, so off the middle
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let top = p.tips.iter().rfind(|(r, _)| r.contains(x, y))?;
    (top.1 == key).then_some((x, y))
}
/// The tip `key` of the left column as drawn: its title, its values by their labels, its note.
fn tip_said(m: &Model, key: &str) -> Option<(String, Vec<(String, String)>, Option<String>)> {
    let v = View { tab: Tab::Focus, size: (1060.0, PAGE_H), ..view() };
    let at = over(&page(m, &v), key)?;
    let p = page(m, &View { tip: Some(at), ..v });
    let mut t: Vec<String> = p.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.clone()) } else { None }).collect();
    let title = t.remove(0);
    let note = (t.len() % 2 == 1).then(|| t.pop().unwrap());
    Some((title, t.chunks(2).map(|c| (c[0].clone(), c[1].clone())).collect(), note))
}
/// "−8.1", "+8.1", "38.4%" as tenths.
fn tenths_of(t: &str) -> i64 {
    (t.trim_end_matches('%').replace('−', "-").parse::<f64>().unwrap_or_else(|_| panic!("{t}")) * 10.0).round() as i64
}
fn value<'a>(pairs: &'a [(String, String)], label: &str) -> Option<&'a str> {
    pairs.iter().find(|p| p.0 == label).map(|p| p.1.as_str())
}

#[test]
fn a_tip_of_the_left_column_adds_up_to_its_figure() {
    // every size the parts and the figure round at, alone and in a division, with a correction or none
    for i in 0..400 {
        let (without, with, p) = (0.05 + i as f64 * 0.00223, 0.95 - i as f64 * 0.00217, 0.93 - i as f64 * 0.00211);
        let (division, corrected) = (i % 2 == 0, i % 3 != 0);
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        let f = m.frame.as_mut().unwrap();
        f.sec = Some(60.0);
        f.own = Some(Own { with, without, target: 1e5, dealt: 0.0, division, even: Some(1e5), sure: None, credit: 0.0 });
        m.pre = Some(if corrected { p } else { with });
        let shown = page(&m, &View { tab: Tab::Focus, size: (1060.0, PAGE_H), ..view() });
        let shown = texts(&shown);

        // 分房优劣: ours less theirs, rounded, is the big figure
        let (_, t, _) = tip_said(&m, "without").unwrap();
        let (ours, theirs) = (tenths_of(value(&t, "我方").unwrap()), tenths_of(value(&t, "敌方").unwrap()));
        let figure = value(&t, "取整").or(value(&t, "相差")).unwrap();
        assert!(ours + theirs == 1000 && tenths_of(value(&t, "相差").unwrap()) == ours - theirs, "{t:?}");
        assert!((tenths_of(figure) - (ours - theirs)).abs() < 5 && shown.contains(&figure), "{t:?} {shown:?}");

        // 开局预判: the parts are the sum, and the sum rounds to the figure in the strip
        let (title, t, _) = tip_said(&m, "forecast").unwrap();
        let sum = tenths_of(value(&t, "合计").unwrap());
        assert_eq!(t.iter().filter(|p| p.0 != "合计").map(|p| tenths_of(&p.1)).sum::<i64>(), sum, "{t:?}");
        let figure = format!("{}%", (sum as f64 / 10.0).round());
        assert!(title == format!("开局预判 {figure}") && shown.contains(&figure.as_str()), "{title} {t:?} {shown:?}");
        assert_eq!((value(&t, "不算车队").is_some(), value(&t, "不算你").is_some()), (division, !division));

        // 胜率贡献: the two chances differ by the line's figure
        let (_, t, _) = tip_said(&m, "carry").unwrap();
        let line = value(&t, "相差").unwrap();
        let (a, b) = (value(&t, if division { "换成普通车队" } else { "换成同船路人" }).unwrap(), value(&t, if division { "车队来开" } else { "你来开" }).unwrap());
        assert!(tenths_of(b) - tenths_of(a) == tenths_of(line) && shown.contains(&line), "{t:?} {shown:?}");

        // the same battle from the history adds up too
        m.past = Some((Some(Outcome::Win), Some(900.0)));
        m.frame = None;
        m.brief = Some(recent::Brief { with: Some(with), wo: Some(without), div: if division { 2 } else { 1 }, ..Default::default() });
        let (title, t, _) = tip_said(&m, "chance_past").unwrap();
        let sum = tenths_of(value(&t, "合计").unwrap());
        assert_eq!(t.iter().filter(|p| p.0 != "合计").map(|p| tenths_of(&p.1)).sum::<i64>(), sum, "{t:?}");
        assert_eq!(title, format!("开局预判 {}%，不是赛果", (sum as f64 / 10.0).round()));
    }
}

#[test]
fn the_tips_of_the_left_column_follow_the_battle() {
    let of = |name: &str| {
        let (_, key, m) = tip_cases().into_iter().find(|c| c.0 == name).unwrap();
        tip_said(&m, key).unwrap_or_else(|| panic!("no tip in {name}"))
    };
    let said = |name: &str| {
        let (title, pairs, note) = of(name);
        format!("{title} | {} | {}", pairs.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" · "), note.unwrap_or_default())
    };
    for (name, want) in [
        ("without-alone", "把你换成同船路人算胜率 | 我方 38.4% · 敌方 61.6% · 相差 −23.2 · 取整 −23 | "),
        ("without-after-2min", "把你换成同船路人算胜率 | 我方 38.4% · 敌方 61.6% · 相差 −23.2 · 取整 −23 | 开局算的，打起来不变"),
        ("forecast-alone", "开局预判 47% | 不算你 38.4% · 加上你 +8.1 · 合计 46.5% | "),
        ("forecast-division", "开局预判 47% | 不算车队 38.4% · 加上车队 +8.1 · 合计 46.5% | "),
        ("forecast-personal", "开局预判 49% | 不算你 38.3% · 加上你 +8.1 · 个人修正 +3.0 · 合计 49.4% | "),
        ("forecast-hidden", "开局预判 49% | 不算你 38.3% · 加上你 +8.1 · 个人和隐藏战绩修正 +3.0 · 合计 49.4% | "),
        ("past-alone", "开局预判 49%，不是赛果 | 不算你 38.3% · 加上你 +8.1 · 其他修正 +3.0 · 合计 49.4% | "),
        ("past-no-own", "开局预判 44%，不是赛果 | 我方 44% · 敌方 56% | "),
        ("carry-alone", "胜率贡献：按战绩算，你给胜率加几个点 | 换成同船路人 38.4% · 你来开 46.5% · 相差 +8.1 | 只看战绩，不看这局打得怎样"),
        ("carry-old-log", "胜率贡献：按战绩算，你给胜率加几个点 | 换成同船路人 38.4% · 你来开 46.5% · 相差 +8.1 · 补上要打 9.5万 · 已打 3.1万 · 完成 33% | "),
    ] {
        assert_eq!(said(name), want, "{name}");
    }
    assert_eq!(of("chance").0, "开局预判 47%，现在 31%（−16）");
    assert_eq!(of("chance-new-model").0, "开局预判 47%，现在 41%（−6）");
    assert_eq!(of("chance-new-model-opening").0, "开局预判 47%，现在 41%（−6）");
    assert_eq!(of("chance-same").0, "开局预判 47%，现在一样");
    assert_eq!(of("chance-clan").0, "军团战不看战绩，现在 31%");
    assert_eq!(of("chance-ended").0, "打完了，最后算到 31%");

    // the live chance's tip moves with every frame: a ship sunk, one hurt, points, a cap taken
    let mut m = tip_cases().into_iter().find(|c| c.0 == "chance").unwrap().2;
    let ship = |ally, hp| ShipWeight { account: 1, ally, hp, seen: true, dp: 0.0 };
    let zone = |owner: &str| ZoneWeight { zone: 0, owner: owner.into(), if_ours: None, if_theirs: None };
    let f = m.frame.as_mut().unwrap();
    (f.my_team, f.score) = (Some(1), vec![Some(410.0), Some(520.0)]);
    f.ship_weights = vec![ship(true, 1.0), ship(true, 0.5), ship(false, 0.25)];
    f.zone_weights = vec![zone("ally"), zone("neutral"), zone("enemy"), zone("ally")];
    let pairs = |m: &Model| tip_said(m, "chance").unwrap().1.into_iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>();
    assert_eq!(pairs(&m), ["剩船 2 : 1", "平均血量 75% : 25%", "点数 520 : 410", "占点 2 : 1"]);
    let f = m.frame.as_mut().unwrap();
    f.ship_weights.remove(1);
    f.p = Some(0.55);
    f.score = vec![Some(410.0), Some(530.0)];
    assert_eq!(pairs(&m), ["剩船 1 : 1", "平均血量 100% : 25%", "点数 530 : 410", "占点 2 : 1"]);
    assert_eq!(tip_said(&m, "chance").unwrap().0, "开局预判 47%，现在 55%（+8）");
    // what is missing is left out, line by line, down to the title alone
    let f = m.frame.as_mut().unwrap();
    f.zone_weights.clear();
    f.score = vec![None, Some(530.0)];
    assert_eq!(pairs(&m), ["剩船 1 : 1", "平均血量 100% : 25%"]);
    m.frame.as_mut().unwrap().ship_weights.clear();
    (m.pre, m.battle.as_mut().unwrap().win.margin) = (None, None);
    assert_eq!(tip_said(&m, "chance").unwrap(), ("现在 55%".into(), vec![], None));

    // the forecast's moves with the numbers it is made of
    let mut m = tip_cases().into_iter().find(|c| c.0 == "forecast-alone").unwrap().2;
    let was = tip_said(&m, "forecast");
    m.pre = Some(0.51);
    assert_ne!(tip_said(&m, "forecast"), was);

    // a clan battle before 2:00 has no forecast: its own tip, none of these; still looking the players up: none at all
    m.battle.as_mut().unwrap().mode = "clan".into();
    assert!(tip_said(&m, "clan").is_some());
    assert!(["without", "forecast", "chance"].iter().all(|k| tip_said(&m, k).is_none()));
    let mut b = fixture();
    (b.pending, b.win.margin) = (vec!["stats".into()], None);
    b.allies.players[1].status = "pending".into();
    let m = Model { battle: Some(b), ..Default::default() };
    assert!(["without", "forecast", "chance", "carry"].iter().all(|k| tip_said(&m, k).is_none()));
}

#[test]
fn the_tips_of_the_left_column_fit_in_every_language() {
    let chinese = |t: &str| t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        for (name, key, m) in tip_cases() {
            for size in [(480.0, PAGE_H), (720.0, PAGE_H), (1000.0, PAGE_H)] {
                let v = View { tab: Tab::Focus, size, prefs: Prefs { lang, ..view().prefs }, ..view() };
                let draw = |v: &View| super::page(&m, &Lists::default(), v, &super::shots::Approx);
                // the narrow bar has no room for some of them
                let Some(at) = over(&draw(&v), key) else {
                    assert!(size.0 < 700.0, "no tip in {name} {lang:?} {size:?}");
                    continue;
                };
                let p = draw(&View { tip: Some(at), ..v });
                let tip: Vec<_> = p.scene.items.iter().filter(|i| i.id.0 == "tip").collect();
                let ground = tip.iter().find_map(|i| if let Kind::Fill { rect, .. } = &i.kind { Some(*rect) } else { None }).unwrap();
                assert!(ground.x >= 0.0 && ground.y >= 0.0 && ground.right() <= size.0 && ground.bottom() <= size.1, "{name} {lang:?} {size:?} {ground:?}");
                let mut lines = std::collections::BTreeSet::new();
                for i in &tip {
                    let Kind::Text { text, x, y, align, size: s, weight, .. } = &i.kind else { continue };
                    let w = super::shots::Approx.width(text, Style::face(Font::Ui), *s, *weight);
                    let left = if *align == Align::Right { x - w } else { *x };
                    assert!(!text.contains('…') && left >= ground.x && left + w <= ground.right() + 0.5, "{name} {lang:?} {size:?}: {text}");
                    assert!(lang != Lang::En || !chinese(text), "{name}: {text}");
                    lines.insert(*y as i32);
                }
                // the title, the values two to a line, the note: at most four in all where the user plays
                assert!(lines.len() <= if lang == Lang::Zh { 4 } else { 5 }, "{name} {lang:?}: {} lines", lines.len());
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// The letter and the release notes were laid out whole again, twice, in every frame of a scroll: 68 ms and up each
/// (user, 2026-12-24: "更新日志页面滚动会卡顿，致舰长的一封信页面滚动也有bug").
#[test]
fn a_long_window_is_laid_out_once_while_it_scrolls() {
    struct Count(std::cell::Cell<usize>);
    impl TextMeasure for Count {
        fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
            self.0.set(self.0.get() + 1);
            Flat.width(text, face, size, weight)
        }
    }
    let count = Count(Default::default());
    let d = Lists { running: Some("0.1.16"), ..Lists::default() };
    let base = View { size: (1060.0, PAGE_H), ..view() };
    // the page under the window is laid out in each frame
    super::page(&Model::default(), &d, &base, &count);
    let under = count.0.get();
    // each lays out text the ones before did not
    for (name, v) in [
        ("letter", View { foot: Some(Foot::Letter), ..base }),
        ("news", View { news: Some("0.1.13"), fold: u64::MAX, ..base }),
        ("every release", View { foot: Some(Foot::Log), fold: u64::MAX, ..base }),
    ] {
        let asked = |offset: f32| {
            let mut log = Scroll::default();
            log.fit(400.0, 1e6);
            log.jump(offset);
            count.0.set(0);
            assert!(super::page(&Model::default(), &d, &View { log, ..v }, &count).log.is_some(), "{name} does not scroll");
            count.0.get()
        };
        let (first, next) = (asked(0.0), asked(100.0));
        assert!((next - under) * 10 < first - under, "{name}: {next} texts measured in the second frame, {first} in the first, {under} of them under it");
    }
}

#[test]
fn the_log_and_the_letter_are_offered_where_no_clock_stands() {
    let d = Lists::default();
    let past = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(945.0))), ..Default::default() };
    // the longest name there is to stand beside them
    let mut long = Model { past: past.past, battle: Some(fixture()), ..Default::default() };
    long.battle.as_mut().unwrap().map = "A Map With Quite A Long Name".into();
    for h in [400.0, 440.0, 500.0, 520.0, 720.0] {
        for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
            let v = View { size: (1060.0, h), prefs: Prefs { lang, ..view().prefs }, ..view() };
            let of = |p: &Page, which: Foot| p.hits.iter().find(|x| x.1 == Hit::Foot(which)).map(|x| x.0);
            for (name, m) in [("waiting", &Model::default()), ("past", &past), ("long", &long)] {
                let p = super::page(m, &d, &v, &Flat);
                let log = of(&p, Foot::Log).unwrap_or_else(|| panic!("{name} {lang:?}: no log at {h}"));
                assert!(log.x > 0.0 && log.right() <= SIDE && log.bottom() <= h, "{log:?}");
                // words alone, no ground under them
                let ground = p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, .. } if rect.x > 0.0 && rect.y >= log.y && rect.right() <= SIDE));
                assert!(!ground, "{name} {lang:?} {h}: a ground under {log:?}");
                // Simplified and Traditional only: the letter has no other language
                let letter = of(&p, Foot::Letter);
                assert_eq!(letter.is_some(), matches!(lang, Lang::Zh | Lang::Tw), "{lang:?}");
                assert!(letter.is_none_or(|l| l.y >= log.bottom() && l.bottom() <= h && (l.x, l.w) == (log.x, log.w)), "{letter:?} under {log:?}");
                let clock = p.tips.iter().find(|t| t.1 == "clock").map(|t| t.0);
                assert!(clock.is_none_or(|c| c.right() <= log.x || c.bottom() <= log.y), "{name} {lang:?} {h}: the map's {clock:?} runs into {log:?}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// Both links went as soon as the clock ran, and stayed away after the battle (user, 2026-12-24: "打起来的时候更新日志和信没有了").
/// They stand side by side over the map then, in room that is free: never in a low window, never over a line.
#[test]
fn the_log_and_the_letter_stay_while_the_clock_runs() {
    let d = Lists::default();
    // from little to say in the column to the most: the opening, both goals, where the deficit comes from, the end
    let mut ranked = behind_with(0.2, 0.7);
    ranked.battle.as_mut().unwrap().mode = "ranked".into();
    let behind = [("behind", "", behind_with(0.2, 0.7)), ("behind-ranked", "", ranked)];
    for (name, _, m) in tip_cases().into_iter().filter(|c| c.2.frame.is_some()).chain(behind) {
        for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
            let mut from = None;
            for h in (400..=1200).step_by(20).map(|h| h as f32) {
                let v = View { size: (1060.0, h), prefs: Prefs { lang, ..view().prefs }, ..view() };
                let p = super::page(&m, &d, &v, &super::shots::Approx);
                let of = |which: Foot| p.hits.iter().find(|x| x.1 == Hit::Foot(which)).map(|x| x.0);
                let Some(log) = of(Foot::Log) else {
                    assert!(from.is_none() && of(Foot::Letter).is_none(), "{name} {lang:?}: no log at {h}");
                    continue;
                };
                from = from.or(Some(h));
                let letter = of(Foot::Letter);
                assert_eq!(letter.is_some(), matches!(lang, Lang::Zh | Lang::Tw), "{lang:?}");
                let last = letter.unwrap_or(log);
                assert!(log.x > 0.0 && last.right() <= SIDE && letter.is_none_or(|l| l.y == log.y && l.x >= log.right()), "{log:?} {letter:?}");
                let clock = p.tips.iter().find(|t| t.1 == "clock").map(|t| t.0);
                assert!(clock.is_none_or(|c| c.y >= log.bottom()), "{name} {lang:?} {h}: the map's {clock:?} runs into {log:?}");
                // the links are all that is written in their row
                let said = p.scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { x, y, .. } if *x < SIDE && *y > log.y && *y < log.bottom() + 4.0)).count();
                assert_eq!(said, 1 + usize::from(letter.is_some()), "{name} {lang:?} {h}");
                assert!(!p.hits.iter().any(|x| x.1 == Hit::SideBar), "{name} {lang:?} {h}: a scroll bar for the links' sake");
            }
            assert!(from.is_some_and(|h| h > 500.0 && h <= PAGE_H), "{name} {lang:?}: from {from:?}");
        }
    }
    crate::lang::set(Lang::Zh);
}

/// fits the smallest window too, and none of the ordinary version's words about them in 帮助.
#[test]
fn the_store_version_offers_no_update_and_no_upload() {
    let ours = |p: &Page| -> Vec<Hit> { p.hits.iter().map(|h| h.1).filter(|h| matches!(h, Hit::Check | Hit::Manual | Hit::Toggle(Toggle::Update | Toggle::Relay | Toggle::Stats | Toggle::Upload(_)))).collect() };
    let said = |p: &Page| -> String { p.scene.items.iter().filter_map(|i| if let Kind::Text { text, .. } | Kind::Styled { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect() };
    let asks = [Hit::Toggle(Toggle::Relay), Hit::Toggle(Toggle::Stats)];
    for (lang, by_store, uploads) in [(Lang::Zh, "由微软商店更新", "收集对局信息"), (Lang::Tw, "由 Microsoft Store 更新", "收集對局資訊"), (Lang::En, "Updated by Microsoft Store", "Share battle info"), (Lang::Ja, "Microsoft Storeで更新", "対戦情報を共有")] {
        let v = View { store: true, prefs: Prefs { lang, ..Prefs::default() }, ..view() };
        let settings_lists = Lists { mod_in: true, friends: Some(radar_core::streamer::Link::Missing), ..Lists::default() };
        // every page of 设置 as one
        let all = |d: &Lists| -> (Vec<Hit>, Vec<Hit>, String) {
            let pages = settings_pages(d, &View { size: (840.0, 2000.0), prefs: Prefs { streamer: true, ..v.prefs }, ..v });
            (pages.iter().flat_map(ours).collect(), pages.iter().flat_map(|p| p.hits.iter().map(|h| h.1)).collect(), pages.iter().map(said).collect())
        };
        let (asked, hits, words) = all(&settings_lists);
        assert_eq!(asked, asks, "{lang:?}");
        assert!(hits.contains(&Hit::Privacy), "{lang:?}: missing Privacy link");
        assert!(!hits.contains(&Hit::DropMod), "{lang:?}: DropMod must stay hidden in Store");
        let (_, no_mod, bare) = all(&Lists { mod_in: false, ..settings_lists });
        assert!(no_mod.contains(&Hit::OpenModFolder), "{lang:?}: missing OpenModFolder");
        assert!(!bare.contains(crate::lang::t("好友 mod 没装上").as_ref()), "{lang:?}: Store must not show missing-mod error");
        assert!(words.contains(by_store) && !words.contains(uploads), "{lang:?}");
        let help_nav = crate::lang::t("帮助").into_owned();
        let tip_nav = crate::lang::t("帮助/赞赏").into_owned();
        let help_page = super::page(&Model::default(), &Lists::default(), &View { tab: Tab::Help, help_tab: HelpTab::Sponsor, size: (1060.0, 900.0), ..v }, &Flat);
        let help_text = said(&help_page);
        assert!(help_text.contains(&help_nav) && !help_text.contains(&tip_nav), "{lang:?}: Store nav should show Help without Tip");
        assert!(!help_page.hits.iter().any(|h| matches!(h.1, Hit::HelpTab(HelpTab::Sponsor) | Hit::SponsorAfdian | Hit::SponsorBmc)), "{lang:?}: Sponsor hits must be hidden in Store");
        for size in [(840.0, 440.0), crate::app::MIN] {
            let window = super::page(&Model::default(), &Lists::default(), &View { share_ask: true, size, ..v }, &Flat);
            assert!(window.hits.iter().map(|h| h.1).eq(asks.into_iter().chain([Hit::Shared])), "{lang:?}: {:?}", window.hits);
            assert!(window.hits.iter().all(|(r, _)| r.x >= 0.0 && r.y >= 0.0 && r.right() <= size.0 && r.bottom() <= size.1), "{lang:?} {size:?}: {:?}", window.hits);
            assert!(!said(&window).contains(uploads), "{lang:?}");
        }
        for ask in [Ask::Notes, Ask::Streamer] {
            let modal = super::page(&Model::default(), &Lists { mod_at: r"D:\WoWs\bin\123\res_mods\PnFMods", ..Lists::default() }, &View { mod_ask: Some(ask), size: crate::app::MIN, ..v }, &Flat);
            assert!(modal.hits.iter().any(|h| h.1 == Hit::ModYes) && modal.hits.iter().any(|h| h.1 == Hit::ModNo), "{lang:?} {ask:?}");
            assert!(modal.hits.iter().all(|(r, _)| r.x >= 0.0 && r.y >= 0.0 && r.right() <= crate::app::MIN.0 && r.bottom() <= crate::app::MIN.1), "{lang:?} {ask:?}");
        }
        let mut differs = 0;
        for (i, qa) in super::help::faq_for(lang).iter().enumerate() {
            // a piece the ordinary text no longer has would leave the Store version with the ordinary words
            assert!(qa.store.iter().all(|(from, _)| (qa.q.matches(from.as_str()).count() + qa.a.matches(from.as_str()).count()) == 1), "{lang:?} FAQ[{i}]");
            let text = qa.said(&qa.q, true) + &qa.said(&qa.a, true);
            assert!(!text.contains(uploads) && !text.contains("LOCALAPPDATA"), "{lang:?} FAQ[{i}]: {text}");
            assert_eq!(qa.said(&qa.a, false), qa.a);
            differs += usize::from(!qa.store.is_empty());
        }
        assert_eq!(differs, 8, "{lang:?}: 3 upload/data FAQs + 3 mod FAQs + 2 statements");
        let faq = super::help::faq_for(lang);
        let st_zh = faq[faq.len() - 2].said(&faq[faq.len() - 2].a, true);
        let st_en = faq[faq.len() - 1].said(&faq[faq.len() - 1].a, true);
        assert!(st_zh.contains("https://potatoradar.pages.dev/privacy") && !st_zh.contains("允许上传的对局模式") && !st_zh.contains("自愿赞赏仅用于"));
        assert!(st_en.contains("https://potatoradar.pages.dev/en/privacy") && !st_en.contains("choose separately which battle modes") && !st_en.contains("Voluntary tips go only"));
    }
    crate::lang::MISSED.with_borrow_mut(std::collections::BTreeSet::clear);
    let en_v = View { store: true, prefs: Prefs { lang: Lang::En, streamer: true, ..Prefs::default() }, ..view() };
    for ask in [Some(Ask::Notes), Some(Ask::Streamer)] {
        super::page(&Model::default(), &Lists { mod_at: r"D:\WoWs\bin\123\res_mods\PnFMods", ..Lists::default() }, &View { tab: Tab::Notebook, mod_ask: ask, size: (1060.0, 900.0), ..en_v }, &Flat);
    }
    super::page(&Model::default(), &Lists::default(), &View { tab: Tab::Settings, size: (1060.0, 2000.0), ..en_v }, &Flat);
    let missed: Vec<_> = crate::lang::MISSED.with_borrow(|m| m.iter().cloned().collect());
    assert!(missed.is_empty(), "English Store UI leaked Chinese strings: {missed:?}");
    crate::lang::set(Lang::Zh);
}

#[test]
fn reply_envelope_hit_covers_both_peaks_without_overlapping_nav() {
    for phase in [0.07, 0.22, 0.6] {
        let v = View { size: (720.0, PAGE_H), update: Update::Found, replies_unread: 1, envelope: phase, ..view() };
        let p = super::page(&Model::default(), &Lists::default(), &v, &Flat);
        let hit = p.hits.iter().find(|(_, h)| *h == Hit::FeedbackReplies).unwrap().0;
        let rim = p.scene.items.iter().find_map(|item| match &item.kind {
            Kind::Fill { rect, .. } if item.id.0 == "nav" && rect.w == 7.0 && rect.h == 7.0 => Some(*rect),
            _ => None,
        }).unwrap();
        let dy = envelope_dy(phase, false);
        assert!(hit.y <= rim.y + dy && hit.bottom() >= rim.bottom() + dy, "phase={phase} hit={hit:?} rim={rim:?}");
        assert!(hit.x <= rim.x && hit.right() >= rim.right());
        assert!(hit.y >= 0.0 && hit.bottom() <= NAV);
        for (other, h) in &p.hits {
            if *h != Hit::FeedbackReplies && other.y < hit.bottom() && other.bottom() > hit.y {
                assert!(other.right() <= hit.x || hit.right() <= other.x, "overlaps {h:?}");
            }
        }
    }
}

fn example_author_reply() -> AuthorReplyView {
    AuthorReplyView {
        id: "F20261226-0123abcd".into(),
        rev: 2,
        text: "收到，下版本已修复。".into(),
        replied_at_utc: "2026-12-26T02:15:00Z".into(),
        orig_text: Some("开局闪退".into()),
        unread: true,
        just_read: false,
    }
}

#[test]
fn feedback_reply_envelope_modal_and_four_langs() {
    let reply = example_author_reply();
    let d_with = Lists { replies: std::slice::from_ref(&reply), ..Lists::default() };

    assert!(envelope_dy(0.07, false) < -4.0);
    assert!(envelope_dy(0.22, false) < -2.0);
    assert_eq!(envelope_dy(0.6, false), 0.0);
    assert_eq!(envelope_dy(0.07, true), 0.0);

    let p_unread = super::page(&Model::default(), &d_with, &View { replies_unread: 1, envelope: 0.07, ..view() }, &Flat);
    assert!(p_unread.hits.iter().any(|h| h.1 == Hit::FeedbackReplies));
    let p_read = super::page(&Model::default(), &d_with, &View { replies_unread: 0, ..view() }, &Flat);
    assert!(!p_read.hits.iter().any(|h| h.1 == Hit::FeedbackReplies));

    let p_help = super::page(&Model::default(), &d_with, &View { tab: Tab::Help, replies_unread: 0, ..view() }, &Flat);
    assert!(p_help.hits.iter().any(|h| h.1 == Hit::FeedbackReplies));
    assert!(texts(&p_help).contains(&"作者回信 ›"));

    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        crate::lang::set(lang);
        let p_modal = super::page(&Model::default(), &d_with, &View { replies_open: true, prefs: Prefs { lang, ..Default::default() }, ..view() }, &Flat);
        let all = texts(&p_modal);
        assert!(all.contains(&"F20261226-0123abcd"));
        assert!(all.contains(&"收到，下版本已修复。"));
        assert!(p_modal.hits.iter().any(|h| h.1 == Hit::FeedbackRepliesClose));
        if matches!(lang, Lang::En | Lang::Ja) {
            for key in ["作者回信", "作者回信 ›", "你的反馈", "已修订", "新", "暂时还没有作者回信", "收到作者的反馈回信，点开查看。", "查看作者对历史反馈的回信。"] {
                let tr = crate::lang::t(key);
                assert_ne!(tr.as_ref(), key, "missing {lang:?} translation for {key}");
            }
        } else if lang == Lang::Tw {
            for key in ["你的反馈", "已修订", "暂时还没有作者回信", "收到作者的反馈回信，点开查看。", "查看作者对历史反馈的回信。"] {
                let tr = crate::lang::t(key);
                assert_ne!(tr.as_ref(), key, "missing Tw translation for {key}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn roster_layout_button_keeps_its_icon_and_hit_area_in_both_themes() {
    let m = Model { battle: Some(fixture()), ..Default::default() };
    for (dark, normal, hover, ink) in [(false, 0x154b73, 0x1a6795, 0xfafdff), (true, 0x9edcff, 0xbce9ff, 0x102b41)] {
        for width in [480.0, 720.0, 1060.0] {
            let mut v = View { tab: Tab::Roster, size: (width, PAGE_H), prefs: Prefs { dark, ..Default::default() }, ..view() };
            let p = page(&m, &v);
            let button = |p: &Page| p.hits.iter().find(|h| h.1 == Hit::Figs).unwrap().0;
            let r = button(&p);
            assert_eq!(r.h, 30.0);
            assert!(r.x >= 0.0 && r.right() <= width);
            v.hover = Some(Hit::Figs);
            let over = page(&m, &v);
            assert_eq!(button(&over), r);
            for (p, bg) in [(&p, normal), (&over, hover)] {
                let has = |color| color == Color::hex(ink, 1.0);
                assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect == r && color == Color::hex(bg, 1.0))));
                assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Icon { rect, color, .. } if r.contains(rect.x, rect.y) && has(color))));
                assert!(p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, color, size: NOTE, weight: 600, .. } if text == "界面设置" && has(*color))));
            }
        }
    }
}

#[test]
fn nav_theme_icon_shows_the_target_mode_in_the_bar_or_menu() {
    for lang in [Lang::Zh, Lang::Tw, Lang::Ja, Lang::En] {
        for (dark, icon, label) in [(false, Icon::Moon, "深色模式"), (true, Icon::Sun, "浅色模式")] {
            for w in [480.0, 600.0, 640.0, 700.0, 719.0, 720.0, 726.0, 727.0, 840.0, 1060.0] {
                let v = View { size: (w, 540.0), tab: Tab::Focus, nav_menu: true, prefs: Prefs { lang, dark, ..Default::default() }, ..view() };
                let p = page(&Model::default(), &v);
                let menu = p.hits.iter().any(|h| h.1 == Hit::NavMore);
                if menu {
                    let end = p.hits.iter().position(|h| h.1 == Hit::NavDismiss).unwrap();
                    assert!(p.hits[..end].iter().any(|h| matches!(h.1, Hit::Tab(_) | Hit::Mini)),
                        "theme alone created the menu: {lang:?} {w}");
                }
                if w == 720.0 && lang == Lang::Zh {
                    assert!(!menu, "the 720-wide Chinese bar fits all controls");
                }
                let mut hits = p.hits.iter().filter(|h| h.1 == Hit::NavTheme);
                let rect = hits.next().expect("one theme control").0;
                assert!(hits.next().is_none());
                assert_eq!(rect.y >= NAV, menu, "{lang:?} {w}");
                assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Icon { icon: shown, rect: at, .. }
                    if shown == icon && rect.contains(at.x + 9.0, at.y + 9.0))));
                if menu {
                    assert!(texts(&p).contains(&crate::lang::t(label).as_ref()));
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn dark_roster_separates_purple_and_neutral_names_from_solid_contributions() {
    use radar_core::live::divisions::PlayerPull;
    let mut b = fixture();
    b.allies.players[1].p13 = p13(5);
    b.enemies.players[1].p13 = p13(3);
    let pulls = [&b.allies.players[1], &b.enemies.players[1]].map(|p| PlayerPull {
        account: p.account_id.as_ref().unwrap().parse().unwrap(), points: 9.5,
    });
    let m = Model { battle: Some(b), frame: Some(Live { pulls: pulls.into(), ..Default::default() }), ..Default::default() };
    for (dark, purple, neutral, impact, opacity) in [(false, 0xce9cf9, 0xc9d2dd, 0xce9cf9, 0.4), (true, 0x783394, 0x454b54, 0x603874, 0.75)] {
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { dark, ..Default::default() }, ..view() };
        let p = page(&m, &v);
        for (row, bg) in [("a1", Some(purple)), ("e1", None)] {
            let has = |w, ink| p.scene.items.iter().any(|i| i.id.0 == row && matches!(i.kind, Kind::Fill { rect, color, .. } if rect.w == w && color == ink));
            // the middle band has no ground, which is a hidden player's
            assert!(bg.map_or(!has(130.0, Color::hex(neutral, opacity)), |bg| has(130.0, Color::hex(bg, opacity))), "name {row} dark={dark}");
            assert!(has(40.0, Color::hex(impact, 1.0)), "impact {row} dark={dark}");
        }
    }
}

#[test]
fn neutral_dark_styles_keep_the_self_marker_and_grade_while_inspecting_a_player() {
    let mut b = fixture();
    let me = b.allies.players.iter().position(|p| p.is_self).unwrap();
    b.allies.players[me].p13 = p13(5);
    let m = Model { battle: Some(b), ..Default::default() };
    let hit = Hit::Player(false, me);
    let prefs = Prefs { dark: true, ..Default::default() };
    for (hover, open) in [(None, None), (Some(hit), None), (None, Some((false, me))), (Some(hit), Some((false, me)))] {
        let v = View { tab: Tab::Roster, size: (1450.0, 1100.0), hover, open, prefs, ..view() };
        let original = page(&m, &v);
        let row = original.hits.iter().find(|h| h.1 == hit).unwrap().0;
        for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
            let p = page(&m, &View { prefs: Prefs { dark_style, ..prefs }, ..v });
            assert_eq!(p.hits, original.hits);
            assert_eq!(p.tips, original.tips);
            assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. }
                if rect == row && color == Color::hex(0x203443, 1.0))));
            assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Border { rect, color, .. }
                if rect == row && color == Color::hex(0x79b1d1, 1.0))));
            let base = if hover.is_some() || open.is_some() { HOVER } else { Color::hex(0xeef5f1, 1.0) };
            let purple = side::blend(base, Color::hex(0xce9cf9, 1.0), 0.4);
            assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. }
                if row.contains(rect.x, rect.y) && color == purple)));
        }
    }
}

#[test]
fn neutral_dark_styles_preserve_the_light_scale_and_contribution_ink() {
    use radar_core::live::divisions::PlayerPull;
    let mut b = fixture();
    let player = &mut b.allies.players[1];
    // Exercise the ordinary white row. The self highlight is covered separately.
    player.is_self = false;
    player.p13 = p13(6);
    let account = player.account_id.as_ref().unwrap().parse().unwrap();
    let m = Model { battle: Some(b), frame: Some(Live {
        pulls: vec![PlayerPull { account, points: 9.5 }], ..Default::default()
    }), ..Default::default() };
    let got = answer();
    let d = lists(&got, &[]);
    for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
        let prefs = Prefs { dark: true, dark_style, ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1450., 1200.), prefs, ..view() };
        let p = page(&m, &v);
        let row = || p.scene.items.iter().filter(|i| i.id.0 == "a1");
        assert!(row().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. }
            if rect.w == 40. && color == Color::hex(0xce9cf9, 1.))));
        assert!(row().any(|i| matches!(i.kind, Kind::Text { color, .. } if color == Color::hex(0x431575, 1.))));
        let plate = side::blend(WHITE, Color::hex(0xa887ff, 1.), 0.4);
        assert!(row().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. } if rect.w == 130. && color == plate)));
        let stats = super::page(&Model::default(), &d, &View { tab: Tab::Stats, ..v }, &Flat);
        let scale: Vec<_> = stats.scene.items.iter().filter_map(|i| match i.kind {
            Kind::Fill { rect, color, .. } if rect.w == 12. && rect.h == 12. => Some(color),
            _ => None,
        }).collect();
        let levels = recent::LEVEL_COLORS.map(|rgb| Color::hex(rgb, 1.));
        assert!(scale.windows(levels.len()).any(|row| row == levels));
    }
}

#[test]
fn neutral_dark_history_underlines_the_tab_and_highlights_the_thumb_without_resizing_it() {
    let got = answer();
    let d = lists(&got, &[]);
    for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
        let prefs = Prefs { dark: true, dark_style, ..Default::default() };
        let v = View { tab: Tab::History, size: (1450.0, 720.0), prefs, ..view() };
        let p = super::page(&Model::default(), &d, &v, &Flat);
        let tab = p.hits.iter().find(|h| h.1 == Hit::Tab(Tab::History)).unwrap().0;
        assert!(p.scene.items.iter().any(|i| i.id.0 == "nav" && matches!(i.kind, Kind::Fill { rect, .. }
            if rect.x == tab.x && rect.w == tab.w && rect.h == 2.0 && rect.y >= tab.bottom())));
        let over = super::page(&Model::default(), &d, &View { hover: Some(Hit::ListBar), ..v }, &Flat);
        assert_eq!(p.hits, over.hits);
        let thumb = p.hits.iter().find(|h| h.1 == Hit::ListBar).unwrap().0;
        for (frame, tone) in [(&p, 0x898989), (&over, 0xbebebe)] {
            assert!(frame.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. }
                if thumb.contains(rect.x, rect.y) && color == Color::hex(tone, 1.0))));
        }
    }
}

#[test]
fn dark_d_palette_uses_separate_battle_and_roster_colours() {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.frame.as_mut().unwrap().sec = Some(300.0);
    for (p, label, bg, fg) in [(0.64, "64%", 0x083938, 0x58e7c0), (0.50, "50%", 0x102d49, 0xa2dfff), (0.36, "36%", 0x482036, 0xff99ab)] {
        m.frame.as_mut().unwrap().p = Some(p);
        m.joint = Some(JointDisplay {
            active: true, p: Some(p), display_p: Some(p),
            curve: vec![(0, 0, 0.5, 0.5), (300, 200, p, p)], ..Default::default()
        });
        for width in [480.0, 1060.0, 1450.0] {
            let v = View { size: (width, 800.0), tab: Tab::Roster, prefs: Prefs { dark: true, ..Default::default() }, ..view() };
            let page = page(&m, &v);
            let has_fill = |section: &str, hex| page.scene.items.iter().any(|i| i.id.0 == section
                && matches!(i.kind, Kind::Fill { color, .. } if color == Color::hex(hex, 1.0)));
            assert!(has_fill("side-ground", bg), "{label} at {width}");
            assert!(has_fill("ground", 0x101419));
            let accent = Color::hex(fg, 1.0);
            assert!(page.scene.items.iter().any(|i| i.id.0 == "side" && matches!(&i.kind,
                Kind::Styled { text, color, .. } | Kind::Text { text, color, .. } if text == label && *color == accent)));
            if width >= 1060.0 {
                assert!(page.scene.items.iter().any(|i| i.id.0 == "curve" && matches!(i.kind,
                    Kind::Line { color, dash: None, .. } if color == accent)));
            }
        }
    }
}

#[test]
fn dark_mode_is_opt_in_and_preserves_roster_layout() {
    let mut v = View { size: (1060.0, 720.0), tab: Tab::Settings, ..view() };
    v.prefs = serde_json::from_str("{}").unwrap();
    assert!(!v.prefs.dark);
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    let settings = page(&m, &v);
    assert!(settings.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Dark)));
    v.tab = Tab::Roster;
    v.prefs.figs_live = Some(FIGS);
    for (live, label, tip) in [(false, "经验", "roster"), (true, "PR", "roster_account")] {
        if live {
            m.did.push(Default::default());
        }
        for width in [480., 1060., 1920.] {
            v.size.0 = width;
            v.prefs.dark = false;
            let light = page(&m, &v);
            v.prefs.dark = true;
            let dark = page(&m, &v);
            assert!(texts(&dark).contains(&label), "{width}, live={live}");
            assert!(dark.tips.iter().any(|t| t.1 == tip));
            assert_eq!(light.hits, dark.hits);
            assert_eq!(light.tips, dark.tips);
            assert_eq!(texts(&light), texts(&dark));
            assert_ne!(light.scene, dark.scene);
        }
    }
    let saved = serde_json::to_string(&v.prefs).unwrap();
    assert!(serde_json::from_str::<Prefs>(&saved).unwrap().dark);
}

/// Two distinct exchanges, on the same P13 estimate, with an otherwise synthetic 12v12 roster.
pub(super) fn with_combat() -> Model {
    let mut b = fixture();
    b.mode = "pvp".into();
    for (side, team) in [&mut b.allies, &mut b.enemies].into_iter().enumerate() {
        let extra = team.players.clone();
        team.players.extend(extra);
        for (i, p) in team.players.iter_mut().enumerate() {
            let k = side * 12 + i;
            p.account_id = Some((k + 1).to_string());
            p.is_self = k == 0;
            p.p13 = p13(4);
        }
    }
    let players: Vec<_> = b.everyone().enumerate().map(|(k,p)| serde_json::json!({
        "account":k+1,"ally":k<12,"ship":p.ship.id.parse::<u64>().unwrap(),
        "cumulative":{"score":58.81,"at":30,"quality":"checked"},
        "engagement":{"state":"active","score":47.06,"at":30,"round_id":2,"start":27,"last_contact":27,"quality":"checked"}
    })).collect();
    let mut m = Model { battle:Some(b.clone()), ..Default::default() };
    play(&mut m);
    m.ended = false;
    let frame = m.frame.as_mut().unwrap();
    frame.sec = Some(30.);
    frame.ship_weights = (1..=24).map(|account| ShipWeight {
        account, ally: account <= 12, hp: if account == 1 { 0.9 } else { 1.0 }, seen: true, dp: 0.0,
    }).collect();
    let data=serde_json::json!({"rev":5,"active":true,"display_p":0.52,"p":0.52,"curve":[[30,30500,0.52,0.52]],
        "seats":(1..=24).collect::<Vec<_>>(),"battle":b.id(),"viewer":1,"combat":{"sequence":31,"second":30,"opening":vec![3.2;24],"players":players}});
    assert!(m.take_joint(serde_json::from_value(data).unwrap()));
    m
}

pub(super) fn add_lineup(m: &mut Model) {
    let estimate = |frame: u64, probability: f64| {
        let players: Vec<_> = m.battle.as_ref().unwrap().everyone().enumerate().map(|(i,p)| serde_json::json!({
            "account":i+1, "ship":p.ship.id.parse::<u64>().unwrap(), "ally":i<12,
            "probability":probability, "rank":1+i%12
        })).collect();
        serde_json::json!({"frame":frame, "clock_ms":1000+frame*1000, "players":players})
    };
    let data = serde_json::json!({"first":estimate(0,0.62),"latest":estimate(1,0.31),"locked":true});
    m.joint.as_mut().unwrap().lineup = serde_json::from_value(data).ok();
}

pub(super) fn with_lineup() -> Model {
    let mut m = with_combat();
    let team = &mut m.battle.as_mut().unwrap().allies.players;
    team[0].is_self = false;
    team[1].is_self = true;
    m.joint.as_mut().unwrap().viewer = Some(2);
    add_lineup(&mut m);
    m
}

#[test]
fn postmatch_goal_progress_separates_settled_credit_across_all_views() {
    let b = fixture();
    let me_id = b.allies.players.iter().find(|p| p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let mate_id = b.allies.players.iter().find(|p| !p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let make_val = |clock: f64, p: Option<f64>, sec: Option<f64>, settled: bool, settled_credit: Option<f64>, dmg_me: f64, dmg_mate: f64, credit: f64, division: bool| {
        let divs = if division {
            serde_json::json!([{ "ally": true, "accounts": [me_id, mate_id], "points": 8.0, "record": null, "kind": "plain", "core": null }])
        } else {
            serde_json::json!([])
        };
        serde_json::json!({
            "clock": clock,
            "live": {
                "stage": if p.is_some() { 0 } else { 3 },
                "sec": sec,
                "p": p,
                "score": [null, null],
                "ship_weights": [],
                "zone_weights": [],
                "settled": settled,
                "settled_credit": settled_credit,
                "divisions": divs,
                "players": [
                    { "account": me_id, "damage": dmg_me, "exact": true, "credit": 0.0 },
                    { "account": mate_id, "damage": dmg_mate, "exact": settled, "credit": 0.0 }
                ],
                "own": {
                    "with": 0.55,
                    "without": 0.45,
                    "target": 150000.0,
                    "dealt": dmg_me + if division { dmg_mate } else { 0.0 },
                    "division": division,
                    "even": 152000.0,
                    "sure": 260000.0,
                    "credit": credit
                }
            }
        })
    };
    let frame_json = |clock: f64, p: Option<f64>, sec: Option<f64>, settled: bool, settled_credit: Option<f64>, dmg_me: f64, dmg_mate: f64, credit: f64, division: bool| -> Frame {
        serde_json::from_value(make_val(clock, p, sec, settled, settled_credit, dmg_me, dmg_mate, credit, division)).unwrap()
    };

    // 1) Classic bug reproduction: live (103546, 1000) -> settled (104024, 2000).
    // Before fix: Model.did updated to 104024 while Own.credit stayed 1000 => 105024.
    // After fix: settled uses 104024 + 2000 = 106024.
    let mut m = Model { battle: Some(b.clone()), ..Default::default() };
    m.add(frame_json(800.0, Some(0.5), Some(750.0), false, None, 103_546.0, 0.0, 1000.0, false));
    let o = m.frame.as_ref().unwrap().own.as_ref().unwrap();
    assert_eq!(side::goal_done(&m, o), 104_546.0);
    let saved_curve = m.curve.clone();
    let saved_pre = m.pre;
    let saved_own_even = o.even;
    let saved_own_sure = o.sure;
    let saved_own_p = m.p();

    // Delayed end frame before settlement: keeps live progress 104546.
    m.add(frame_json(800.5, None, None, false, None, 103_546.0, 0.0, 1000.0, false));
    assert!(m.ended);
    assert_eq!(side::goal_done(&m, m.frame.as_ref().unwrap().own.as_ref().unwrap()), 104_546.0);

    // Settlement arrives with updated direct damage and recomputed settled_credit.
    m.add(frame_json(801.0, None, None, true, Some(2000.0), 104_024.0, 0.0, 1000.0, false));
    assert_eq!(side::goal_done(&m, m.frame.as_ref().unwrap().own.as_ref().unwrap()), 106_024.0);
    // Curve, pre-battle forecast, live p, and goal denominators are untouched.
    assert_eq!(m.curve, saved_curve);
    assert_eq!(m.pre, saved_pre);
    assert_eq!(m.p(), saved_own_p);
    let o = m.frame.as_ref().unwrap().own.as_ref().unwrap();
    assert_eq!((o.even, o.sure), (saved_own_even, saved_own_sure));

    // 2) Duplicate settlement frame must be idempotent (never 108024).
    m.add(frame_json(802.0, None, None, true, Some(2000.0), 104_024.0, 0.0, 1000.0, false));
    assert_eq!(side::goal_done(&m, m.frame.as_ref().unwrap().own.as_ref().unwrap()), 106_024.0);

    // 3) Check desktop sidebar, compact bar, mini window, and hover tip all reflect settled 106024 (41% of 260000, remaining 15.4万).
    let wide_page = page(&m, &view());
    let wide = texts(&wide_page);
    let compact_page = page(&m, &View { size: (480.0, PAGE_H), ..view() });
    let compact = texts(&compact_page);
    let goal_only = [Some(Band::Goal), None, None, None, None, None, None];
    let small_page = mini(&m, &View { size: mini_size(&goal_only), prefs: Prefs { mini: goal_only, ..Default::default() }, ..view() }, &Flat);
    let small = texts(&small_page);
    assert!(wide.contains(&"个人还要打 15.4万"), "wide should show remaining 15.4万 (26.0 - 10.6): {wide:?}");
    assert!(compact.iter().any(|t| t.contains("41%")), "compact should show 41% of 26万: {compact:?}");
    assert!(small.iter().any(|t| t.contains("41%")), "mini should show 41% of 26万: {small:?}");
    let tip = tip_said(&m, "goal").expect("settled goal should produce dynamic breakdown tip");
    assert!(tip.1.iter().any(|(k, v)| k == "直接伤害" && v == "10.4万"), "tip={tip:?}");
    assert!(tip.1.iter().any(|(k, v)| k == "侦察/潜伤折算" && v == "0.2万"), "tip={tip:?}");
    assert!(tip.1.iter().any(|(k, v)| k == "合计" && v == "10.6万"), "tip={tip:?}");

    // 4) Division goal: own `settled_credit` counted ONCE, not per division mate!
    let mut div_m = Model { battle: Some(b.clone()), ..Default::default() };
    div_m.add(frame_json(800.0, Some(0.5), Some(750.0), false, None, 103_546.0, 20_000.0, 1000.0, true));
    assert_eq!(side::goal_done(&div_m, div_m.frame.as_ref().unwrap().own.as_ref().unwrap()), 124_546.0);
    div_m.add(frame_json(801.0, None, None, true, Some(2000.0), 104_024.0, 30_000.0, 1000.0, true));
    assert_eq!(side::goal_done(&div_m, div_m.frame.as_ref().unwrap().own.as_ref().unwrap()), 136_024.0);

    // 5) Settled WITHOUT reliable `settled_credit`: must NOT mix settled direct damage (104024) + old live credit (1000) = 105024.
    // Must keep last complete live progress (104546) and clearly mark as 实况估算 across views!
    let mut no_credit = Model { battle: Some(b.clone()), ..Default::default() };
    no_credit.add(frame_json(800.0, Some(0.5), Some(750.0), false, None, 103_546.0, 0.0, 1000.0, false));
    no_credit.add(frame_json(801.0, None, None, true, None, 104_024.0, 0.0, 1000.0, false));
    assert_eq!(side::goal_done(&no_credit, no_credit.frame.as_ref().unwrap().own.as_ref().unwrap()), 104_546.0);
    assert!(texts(&page(&no_credit, &view())).iter().any(|t| t.contains("实况估算")));
    assert!(texts(&page(&no_credit, &View { size: (480.0, PAGE_H), ..view() })).iter().any(|t| t.contains("实况估算")));
    assert!(texts(&mini(&no_credit, &View { size: mini_size(&goal_only), prefs: Prefs { mini: goal_only, ..Default::default() }, ..view() }, &Flat)).iter().any(|t| t.contains("实况估算")));

    // 6) History reopen (`Model::of_past`): no goal progress fabricated.
    let past_m = Model::of_past(&Past { id: "20261228_010203".into(), replay_id: None, recovery: None, battle: b.clone(), result: Some(Outcome::Win), duration: Some(800.0), account: Some(me_id) });
    assert!(past_m.frame.is_none());
    assert!(!texts(&page(&past_m, &view())).iter().any(|t| t.contains("稳赢至少打") || t.contains("五五开至少打") || t.contains("实况估算")));

    // 7) Identical live and settled values produce the exact same progress.
    let mut same_m = Model { battle: Some(b.clone()), ..Default::default() };
    same_m.add(frame_json(800.0, Some(0.5), Some(750.0), false, None, 103_546.0, 0.0, 1000.0, false));
    same_m.add(frame_json(801.0, None, None, true, Some(1000.0), 103_546.0, 0.0, 1000.0, false));
    assert_eq!(side::goal_done(&same_m, same_m.frame.as_ref().unwrap().own.as_ref().unwrap()), 104_546.0);

    // 8) Playback at mid-battle (`at < end`) never leaks future settled credit or settled direct damage.
    let battle_one_line = serde_json::from_str::<serde_json::Value>(BATTLE).unwrap();
    let f0 = make_val(600.0, Some(0.5), Some(600.0), false, None, 103_546.0, 0.0, 1000.0, false);
    let f1 = make_val(800.0, Some(0.5), Some(750.0), false, None, 103_546.0, 0.0, 1000.0, false);
    let f2 = make_val(801.0, None, None, true, Some(2000.0), 104_024.0, 0.0, 1000.0, false);
    let log = format!("{{\"battle\":{battle_one_line}}}\n{f0}\n{f1}\n{f2}\n");
    let mut pb = Playback::of_log(log.as_bytes(), Vec::new()).unwrap();
    pb.at = 600.0;
    let mid = pb.model();
    assert!(!mid.settled && mid.settled_credit.is_none());
    assert_eq!(side::goal_done(&mid, mid.frame.as_ref().unwrap().own.as_ref().unwrap()), 104_546.0);
    pb.at = pb.end;
    let done = pb.model();
    assert!(done.settled && done.settled_credit == Some(2000.0));
    assert_eq!(side::goal_done(&done, done.frame.as_ref().unwrap().own.as_ref().unwrap()), 106_024.0);
}

#[test]
fn postmatch_division_without_settled_credit_preserves_joint_estimate() {
    let b = fixture();
    let me_id = b.allies.players.iter().find(|p| p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let mate_id = b.allies.players.iter().find(|p| !p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let frame_json = |clock: f64, p: Option<f64>, sec: Option<f64>, settled: bool, dmg_me: f64, dmg_mate: f64, credit: f64| -> Frame {
        serde_json::from_value(serde_json::json!({
            "clock": clock,
            "live": {
                "stage": if p.is_some() { 0 } else { 3 },
                "sec": sec,
                "p": p,
                "score": [null, null],
                "ship_weights": [],
                "zone_weights": [],
                "settled": settled,
                "settled_credit": null,
                "divisions": [{ "ally": true, "accounts": [me_id, mate_id], "points": 8.0, "record": null, "kind": "plain", "core": null }],
                "players": [
                    { "account": me_id, "damage": dmg_me, "exact": true, "credit": 0.0 },
                    { "account": mate_id, "damage": dmg_mate, "exact": settled, "credit": 0.0 }
                ],
                "own": {
                    "with": 0.55,
                    "without": 0.45,
                    "target": 150000.0,
                    "dealt": dmg_me + dmg_mate,
                    "division": true,
                    "even": 152000.0,
                    "sure": 260000.0,
                    "credit": credit
                }
            }
        }))
        .unwrap()
    };

    let mut d = Model { battle: Some(b), ..Default::default() };
    d.add(frame_json(800.0, Some(0.5), Some(750.0), false, 103_546.0, 20_000.0, 1000.0));
    d.joint = Some(crate::battle::JointDisplay {
        active: true,
        damage_est: vec![(mate_id, 60_000)],
        ..Default::default()
    });
    assert_eq!(side::goal_done(&d, d.frame.as_ref().unwrap().own.as_ref().unwrap()), 164_546.0);

    d.add(frame_json(801.0, None, None, true, 104_024.0, 62_000.0, 1000.0));
    assert_eq!(side::goal_done(&d, d.frame.as_ref().unwrap().own.as_ref().unwrap()), 164_546.0);
    assert!(texts(&page(&d, &view())).iter().any(|t| t.contains("实况估算")));
}

#[test]
fn unstarted_live_history_entry_and_empty_did_keep_pr_and_opening_layout() {
    use crate::view::{Fig, FIGS, ship_first};

    // 1. Live battle opened from History before start keeps "评分" / PR when playing && past=(None, None) && did empty.
    let mut b = fixture();
    b.allies.players[1].score = Some(2347.0);
    let m = Model { battle: Some(b), past: Some((None, None)), playing: true, ..Default::default() };
    let p = page(&m, &View { tab: Tab::Roster, size: (1060.0, 900.0), prefs: Prefs { score: Rating::Ship, ..Default::default() }, ..view() });
    let t = texts(&p);
    assert!(t.contains(&"单船表现") && t.contains(&"2,347"), "unstarted live history entry must show PR: {t:?}");
    assert!(!t.contains(&"本局伤害"), "{t:?}");

    // 2. Empty did uses figs (FIGS -> roster_account) for tooltip even when past.is_some() with differing figs_live.
    let prefs = Prefs { figs: FIGS, figs_live: Some(ship_first()), ..Default::default() };
    let p2 = page(&Model { battle: Some(fixture()), past: Some((None, None)), ..Default::default() }, &View { tab: Tab::Roster, prefs, size: (1060.0, 900.0), ..view() });
    assert!(p2.tips.iter().any(|t| t.1 == "roster_account"), "empty did must keep roster_account tip: {:?}", p2.tips);

    // 3. Stage 0 live frame with empty did uses figs (including damage_hint) rather than figs_live.
    let mut m3 = opening_sample();
    m3.frame = Some(Live { stage: Some(0), ..Default::default() });
    let prefs3 = Prefs { figs: [None, None, Some(Fig::ShipDamage), None, None, None], figs_live: Some([None; 6]), ..Default::default() };
    let p3 = page(&m3, &View { tab: Tab::Roster, prefs: prefs3, size: (1060.0, 900.0), ..view() });
    assert!(texts(&p3).contains(&"8.8w"), "stage=0 empty did must keep ShipDamage from figs: {:?}", texts(&p3));
}

#[test]
fn operation_with_null_p_keeps_frame_for_clock_alerts_and_mates() {
    // 1. operation-after scene (mode=pve, sec=900, p=null) shows "15:00" in both wide and compact layouts.
    let m = scene("operation-after").remove(0);
    assert!(m.battle.as_ref().unwrap().allies_only());
    assert!(!m.ended);
    for size in [(1060.0, 720.0), (480.0, 760.0)] {
        let p = page(&m, &View { tab: Tab::Roster, size, ..view() });
        assert!(texts(&p).contains(&"15:00"), "missing 15:00 clock at {size:?}: {:?}", texts(&p));
    }

    // 2. Null-p Operation frame fed via Model::add keeps alert and division-mate damage rows in mini window.
    let mut b = fixture();
    b.mode = "pve".into();
    let me_id = b.allies.players.iter().find(|p| p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let ally_id = b.allies.players.iter().find(|p| !p.is_self).unwrap().account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let frame: Frame = serde_json::from_value(serde_json::json!({
        "clock": 300.0,
        "live": {
            "stage": 0,
            "sec": 300.0,
            "p": null,
            "score": [null, null],
            "ship_weights": [],
            "zone_weights": [],
            "divisions": [{ "ally": true, "accounts": [me_id, ally_id], "points": 8.0, "record": null, "kind": "plain", "core": null }],
            "alerts": [{ "account": ally_id, "ally": true, "kind": "burst", "value": 50000.0 }],
            "players": [{ "account": ally_id, "damage": 42000.0, "exact": false, "credit": 0.0 }]
        }
    }))
    .unwrap();
    let mut op = Model { battle: Some(b), ..Default::default() };
    op.add(frame);
    assert!(!op.ended);
    assert_eq!(side::pressing(&op).map(|p| p.account), Some(ally_id));
    assert!(texts(&page(&op, &View { tab: Tab::Roster, size: (1060.0, 720.0), ..view() })).contains(&"5:00"));
    assert!(texts(&page(&op, &View { tab: Tab::Roster, size: (480.0, 760.0), ..view() })).contains(&"5:00"));
    let bands = [Some(Band::Alert), Some(Band::Mate1), None, None, None, None, None];
    let small = mini(&op, &View { size: mini_size(&bands), prefs: Prefs { mini: bands, ..Default::default() }, ..view() }, &Flat);
    let t = texts(&small);
    assert!(t.contains(&"爆发 5.0万"), "mini missing ally alert: {t:?}");
    assert!(written(&small).iter().any(|t| t == "≈4.2w"), "mini missing mate damage row: {t:?}");
}

const REPLAY_FAILED: &str = "没打开：找不到这局的录像和记录";

/// The sample battle played and over.
fn finished() -> Model {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    m.ended = true;
    m
}
fn replay_hit(p: &Page) -> Option<Rect> {
    p.hits.iter().find(|h| h.1 == Hit::ReplayBattle).map(|h| h.0)
}
/// How far the words on the button at `r` stand out from its ground.
fn replay_contrast(p: &Page, r: Rect) -> f32 {
    let light = |c: Color| {
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.05 + 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let ground = p.scene.items.iter().find_map(|i| match i.kind {
        Kind::Fill { rect, color, .. } if (rect.x, rect.y, rect.w) == (r.x, r.y, r.w) => Some(color),
        _ => None,
    });
    let ink = p.scene.items.iter().find_map(|i| match i.kind {
        Kind::Text { x, y, color, align: Align::Center, .. } if r.contains(x, y) => Some(color),
        _ => None,
    });
    let (a, b) = (light(ground.expect("no ground")), light(ink.expect("no words")));
    a.max(b) / a.min(b)
}

#[test]
fn a_turn_jump_keeps_its_selected_node_in_a_narrow_replay_strip() {
    let mut p = just_opened();
    let v = View { tab: Tab::Focus, size: (480., 700.), ..view() };
    p.swings = (0..6).map(|i| Swing { to: 600. + 30. * f64::from(i), ..p.swings[1].clone() }).collect();
    (p.at, p.end, p.preview_turn) = (735., 900., Some(750));
    let render = |p: &Playback| super::page(&p.model(), &Lists { playback: Some(p), ..Default::default() }, &v, &Flat);
    let shot = render(&p);
    assert!(shot.hits.iter().any(|(r, h)| *h == Hit::Node(5) && r.right() <= v.size.0));
    assert!(texts(&shot).contains(&"12:15"));
}

#[test]
fn a_turn_beyond_a_short_log_does_not_label_an_unrelated_event() {
    let mut p = just_opened();
    p.no_replay = true;
    p.swings.truncate(1);
    (p.at, p.end, p.preview_turn) = (395., 405., Some(410));
    let v = View { tab: Tab::Focus, size: (480., 700.), ..view() };
    let shot = super::page(&p.model(), &Lists { playback: Some(&p), ..Default::default() }, &v, &Flat);
    assert!(texts(&shot).contains(&"6:35"));
    assert!(texts(&shot).contains(&"记录只到 6:45"));
}

#[test]
fn only_replayable_post_battle_rows_link_to_the_turns_that_are_shown() {
    let p = just_opened();
    let id = Id::of(&p.battle.id().unwrap());
    let mut m = Model { battle: Some(p.battle.clone()), ended: true, swings: p.swings.clone(), ..Default::default() };
    let mut start = p.swings[0].clone();
    start.causes[0].kind = "start".into();
    start.to = 120.;
    m.swings.insert(0, start);
    let hits = |p: &Page| p.hits.iter().filter_map(|(r, h)| match h {
        Hit::ReplayTurn(key, sec) => Some((*key, *sec, *r)),
        _ => None,
    }).collect::<Vec<_>>();
    let full = View { tab: Tab::Focus, size: (1060., 1800.), ..view() };
    let none = Lists::default();
    for mode in ["pvp", "ranked", "clan"] {
        m.battle.as_mut().unwrap().mode = mode.into();
        for lang in Lang::ALL.map(|(l, _)| l) {
            for (width, dark) in [(480., false), (1060., true)] {
                let v = View { size: (width, 1800.), prefs: Prefs { lang, dark, ..full.prefs }, ..full };
                let shown = super::page(&m, &none, &v, &Flat);
                let rows = hits(&shown);
                assert_eq!(rows.iter().map(|(k, t, _)| (*k, *t)).collect::<Vec<_>>(), [(id, 200), (id, 400)]);
                for (_, _, r) in rows {
                    assert!(r.x >= 0. && r.right() <= width && r.h >= 38.);
                    assert!(shown.tips.iter().any(|(area, tip)| *tip == "replay_turn" && *area == r));
                }
            }
        }
    }
    for mode in ["pve", "cooperative"] {
        m.battle.as_mut().unwrap().mode = mode.into();
        assert!(hits(&page(&m, &full)).is_empty());
    }
    m.battle.as_mut().unwrap().mode = "pvp".into();
    assert!(hits(&super::page(&m, &Lists { replay_at: Some(27), ..none }, &full, &Flat)).is_empty());
    assert!(hits(&super::page(&m, &Lists { playback: Some(&p), ..none }, &full, &Flat)).is_empty());
    m.ended = false;
    assert!(hits(&page(&m, &full)).is_empty());
    m.past = Some((None, None));
    m.playing = true;
    assert!(hits(&page(&m, &full)).is_empty());
    m.playing = false;
    m.battle.as_mut().unwrap().date_time.clear();
    assert!(hits(&page(&m, &full)).is_empty());
}

#[test]
fn plan_c_replay_entry_visibility_compact_fallback_and_back_labels() {
    let none = Lists::default();
    let full = View { size: (1060.0, PAGE_H), ..view() };
    // a battle that runs has no button; one that is over has it on its three pages alone
    let mut m = finished();
    m.ended = false;
    assert!(replay_hit(&page(&m, &full)).is_none());
    m.ended = true;
    for tab in [Tab::Focus, Tab::Roster, Tab::Numbers] {
        let p = page(&m, &View { tab, ..full });
        assert!(replay_hit(&p).is_some() && texts(&p).contains(&"▶ 逐秒复盘本局"), "{tab:?}");
    }
    for tab in [Tab::Settings, Tab::History, Tab::Stats, Tab::Notebook, Tab::Help] {
        assert!(replay_hit(&page(&m, &View { tab, ..full })).is_none(), "{tab:?}");
    }
    // from the history, unless it is the one being played
    let mut past = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(900.0))), ..Default::default() };
    assert!(replay_hit(&page(&past, &full)).is_some());
    past.playing = true;
    assert!(replay_hit(&page(&past, &full)).is_none());
    past.playing = false;
    past.battle.as_mut().unwrap().date_time.clear();
    assert!(replay_hit(&page(&past, &full)).is_none(), "a battle without an id");
    // Operations and Co-op: neither in the left column nor in the tab bar
    let mut pve = finished();
    for mode in ["pve", "cooperative"] {
        pve.battle.as_mut().unwrap().mode = mode.into();
        for size in [full.size, (560.0, PAGE_H)] {
            let p = page(&pve, &View { size, ..full });
            assert!(replay_hit(&p).is_none() && !p.tips.iter().any(|t| t.1 == "replay_battle"), "{mode} {size:?}");
        }
    }
    // a recovered battle has it too
    let mut battle = serde_json::from_str::<serde_json::Value>(BATTLE).unwrap();
    battle["mode"] = "pvp".into();
    let recovered: Past = serde_json::from_value(serde_json::json!({
        "id":"20261210_064716", "battle":battle, "result":"win", "duration":null,
        "recovery":{"damage":92352, "kills":2, "alive":true, "killer_weapon":0, "credits":123456, "achievements":[[56,1]], "pre":0.64, "p5":0.77, "without":0.56, "with":0.65}
    })).unwrap();
    let recovered = Model::of_past(&recovered);
    assert!(recovered.recovery.is_some());
    for size in [full.size, (560.0, PAGE_H), (840.0, 440.0)] {
        assert!(replay_hit(&page(&recovered, &View { size, ..full })).is_some(), "{size:?}");
    }
    // being prepared: how far, and nothing to press; failed: why, and it can be pressed again
    for size in [full.size, (1060.0, 440.0)] {
        let v = View { size, ..full };
        let p = super::page(&m, &Lists { replay_at: Some(48), ..none }, &v, &Flat);
        assert!(replay_hit(&p).is_none() && texts(&p).contains(&"补算中 48%"), "{size:?}");
        let p = super::page(&m, &Lists { battle_replay_err: REPLAY_FAILED, ..none }, &v, &Flat);
        assert!(replay_hit(&p).is_some() && texts(&p).contains(&REPLAY_FAILED), "{size:?}: {:?}", texts(&p));
    }
    // in the tab bar of a narrow window it reads in both looks and every state
    for dark in [false, true] {
        for d in [none, Lists { replay_at: Some(48), ..none }, Lists { battle_replay_err: REPLAY_FAILED, ..none }] {
            let p = super::page(&m, &d, &View { size: (560.0, PAGE_H), prefs: Prefs { dark, ..Prefs::default() }, ..full }, &Flat);
            let r = p.tips.iter().find(|t| t.1 == "replay_battle").unwrap().0;
            assert!(r.y < NAV && replay_contrast(&p, r) >= 4.5, "dark={dark}: {} at {r:?}", replay_contrast(&p, r));
        }
    }
    // the way back of a playback, and what it says when only the log is left
    let mut pb = replayed();
    for (replay_from, back) in [(ReplayFrom::After, "← 赛后"), (ReplayFrom::Detail, "← 返回详情"), (ReplayFrom::Settings, "← 设置")] {
        for no_replay in [false, true] {
            pb.no_replay = no_replay;
            let p = super::page(&pb.model(), &Lists { playback: Some(&pb), ..none }, &View { replay_from, from: Tab::Settings, size: (1060.0, 890.0), ..view() }, &Flat);
            let t = texts(&p);
            assert!(replay_hit(&p).is_none() && t.contains(&back), "{t:?}");
            assert_eq!((t.contains(&"原录像已不在 · 按当时记录回放"), t.contains(&"录像回放 · 实验")), (no_replay, !no_replay));
            // 设置 is left out of the links only where the way back leads there
            assert_eq!(p.hits.iter().any(|h| h.1 == Hit::Tab(Tab::Settings)), replay_from != ReplayFrom::Settings);
        }
    }
}

/// The left column makes room for the button at every height, in every state of it, light and dark: nothing runs into
/// anything, and scrolled away it answers nowhere outside its place.
#[test]
fn the_replay_button_fits_the_left_column() {
    let mut models = Vec::new();
    for mode in ["pvp", "ranked"] {
        for past in [None, Some(Outcome::Win), Some(Outcome::Loss), Some(Outcome::Draw)] {
            let mut m = finished();
            m.battle.as_mut().unwrap().mode = mode.into();
            if past.is_some() {
                (m.ended, m.past) = (false, Some((past, Some(1200.0))));
            }
            m.curve = vec![(0.0, 0.5), (180.0, 0.62), (600.0, 0.4)];
            let flat = Model { battle: m.battle.clone(), past: m.past, ended: m.ended, ..Default::default() };
            models.extend([(mode, m), (mode, flat)]);
        }
    }
    let none = Lists::default();
    let states = [none, Lists { replay_at: Some(48), ..none }, Lists { battle_replay_err: REPLAY_FAILED, ..none }];
    for (mode, m) in &models {
        for (lang, _) in Lang::ALL {
            for dark in [false, true] {
                for h in [400.0, 440.0, 460.0, 500.0, 520.0, PAGE_H] {
                    for (n, d) in states.iter().enumerate() {
                        let case = format!("{mode} past={:?} {lang:?} dark={dark} {h} state {n}", m.past);
                        let v = View { size: (1060.0, h), prefs: Prefs { lang, dark, ..Prefs::default() }, ..view() };
                        let p = super::page(m, d, &v, &Flat);
                        let tip = p.tips.iter().find(|t| t.1 == "replay_battle").unwrap_or_else(|| panic!("{case}: no tip")).0;
                        assert!(tip.x >= 0.0 && tip.right() <= SIDE, "{case}: {tip:?}");
                        assert_eq!(replay_hit(&p).is_some(), n != 1, "{case}");
                        let column: Vec<_> = boxes(&p).into_iter().filter(|(_, r)| r.x < SIDE && r.y > 112.0).collect();
                        for (i, (t, r)) in column.iter().enumerate() {
                            assert!(!tip.contains(r.x + r.w / 2.0, r.y) || r.x >= 20.0 && r.right() <= SIDE - 20.0, "{case}: {t} {r:?}");
                            // what is scrolled lies under the foot, cut off there
                            for (u, s) in column[i + 1..].iter().filter(|_| p.side.is_none()) {
                                let apart = (r.y - s.y).abs() >= (r.h + s.h) * 0.4 || r.right() <= s.x || s.right() <= r.x;
                                assert!(apart, "{case}: {t} {r:?} runs into {u} {s:?}");
                            }
                        }
                        if let Some(bar) = p.side {
                            let mut side = Scroll::default();
                            side.fit(bar.area.h, bar.content);
                            side.jump(1e6);
                            let p = super::page(m, d, &View { side, ..v }, &Flat);
                            let left = p.hits.iter().filter(|x| x.1 == Hit::ReplayBattle).map(|x| x.0).chain(p.tips.iter().filter(|t| t.1 == "replay_battle").map(|t| t.0));
                            for r in left {
                                assert!(r.y >= bar.area.y && r.bottom() <= bar.area.bottom() + 0.01, "{case}: {r:?} outside {:?}", bar.area);
                            }
                        }
                        // the words stand out on the button
                        if n == 0 {
                            assert!(replay_contrast(&p, replay_hit(&p).unwrap()) >= 4.5, "{case}");
                        }
                    }
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// In the smallest window the button is in the tab bar in every language, badges and all; what it takes goes from the
/// links, and they stay in the menu. A failure is said there in short, and in full in its tip.
#[test]
fn the_replay_button_is_in_reach_in_the_smallest_window() {
    let none = Lists::default();
    let past = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(900.0))), ..Default::default() };
    let ended = finished();
    let states = [none, Lists { replay_at: Some(100), ..none }, Lists { battle_replay_err: REPLAY_FAILED, ..none }];
    let measures: [&dyn TextMeasure; 2] = [&Flat, &super::shots::Approx];
    for (lang, _) in Lang::ALL {
        for (m, measure) in [(&past, measures[0]), (&past, measures[1]), (&ended, measures[0]), (&ended, measures[1])] {
            for tab in [Tab::Focus, Tab::Roster, Tab::Numbers] {
                for size in [crate::app::MIN, (560.0, PAGE_H), (639.0, PAGE_H)] {
                    for badges in [false, true] {
                        for (n, d) in states.iter().enumerate() {
                            let case = format!("{lang:?} {tab:?} {size:?} badges={badges} state {n}");
                            let v = View { tab, size, from: Tab::Stats, update: if badges { Update::Found } else { Update::Idle }, replies_unread: badges.into(), prefs: Prefs { lang, ..Prefs::default() }, ..view() };
                            let p = super::page(m, d, &v, measure);
                            let r = p.tips.iter().find(|t| t.1 == "replay_battle").unwrap_or_else(|| panic!("{case}: no button")).0;
                            assert!(r.y < NAV && r.x >= 26.0 && r.right() <= size.0 - 26.0, "{case}: {r:?}");
                            assert_eq!(replay_hit(&p), (n != 1).then_some(r), "{case}");
                            for (o, hit) in p.hits.iter().filter(|x| x.0.y < NAV && x.1 != Hit::ReplayBattle) {
                                assert!(o.right() <= r.x || r.right() <= o.x || o.y >= r.bottom(), "{case}: {hit:?} {o:?} over {r:?}");
                            }
                            let menu = super::page(m, d, &View { nav_menu: true, ..v }, measure);
                            for want in [Tab::Settings, Tab::History, Tab::Notebook, Tab::Help] {
                                assert!(menu.hits.iter().any(|x| x.1 == Hit::Tab(want)), "{case}: no {want:?}");
                            }
                            if n == 2 && !badges {
                                let short = crate::lang::t("没打开").into_owned();
                                assert!(texts(&p).contains(&short.as_str()), "{case}: {:?}", texts(&p));
                            }
                            if n == 2 {
                                let p = super::page(m, d, &View { tip: Some((r.x + 1.0, r.y + 1.0)), ..v }, measure);
                                let said: String = p.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
                                assert_eq!(said.replace(' ', ""), crate::lang::t(REPLAY_FAILED).replace(' ', ""), "{case}");
                            }
                        }
                    }
                }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn what_a_replay_failed_for_is_said_in_every_language() {
    let whys = ["对局编号无效", "后台还没准备好，稍等再试", "上一次回放还在准备", "找不到这局的录像和记录", "后台没有回应", "这局的记录读不懂", "录像读不了，也没有这局的记录", "录像里没有结算：对局没打完", "本人开的是测试船，不读"];
    for lang in [Lang::Tw, Lang::En, Lang::Ja] {
        crate::lang::set(lang);
        for (n, why) in whys.into_iter().enumerate() {
            let whole = format!("没打开：{why}");
            let said = crate::lang::t(&whole).into_owned();
            assert!(!said.contains("没打开") && !said.contains(why), "{lang:?}: {said}");
            assert!(lang != Lang::En || !said.chars().any(|c| c >= '\u{2e80}'), "{said}");
            // the later ones may have words of their own with the prefix
            if n < 4 {
                let part = crate::lang::t(why);
                assert!(part != why && said.ends_with(part.as_ref()), "{lang:?}: {said} / {part}");
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

/// A roster of a random battle to sort: who has which figures is set below; nobody is in a division.
fn sortable() -> Model {
    let mut m = with_combat();
    (m.joint, m.frame) = (None, None);
    for (i, p) in m.battle.as_mut().unwrap().allies.players.iter_mut().enumerate() {
        (p.status, p.is_self, p.flags, p.estimate, p.p13, p.ranked) = ("ready".into(), false, Flags::default(), None, None, None);
        p.name = format!("P{i}");
        let overall = m_overall();
        p.overall = Some(crate::battle::Overall { battles: 1000.0, win_rate: 50.0 + i as f64, pr: Some(1000.0 + 10.0 * i as f64), ..overall });
        p.score = Some(2000.0 - 10.0 * i as f64);
        p.p20 = Some(radar_core::p20::Card { band: 3, display: 1100 + 50 * ((i as u32 * 5) % 12) });
    }
    m
}
fn m_overall() -> crate::battle::Overall {
    fixture().everyone().find_map(|p| p.overall.clone()).unwrap()
}
fn sorted_by(m: &Model, prefs: Prefs) -> (View, Vec<usize>) {
    let mut v = View { tab: Tab::Roster, size: (1060.0, 1400.0), prefs, ..view() };
    v.order = Order::keep(None, m, &v, 0.0, false);
    let p = page(m, &v);
    let mut rows: Vec<(f32, usize)> = p.hits.iter().filter_map(|(r, h)| if let Hit::Player(false, i) = h { Some((r.y, *i)) } else { None }).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    (v, rows.into_iter().map(|r| r.1).collect())
}

/// 评分来源 moves the centre, 均分, the 评分 column and sorting by them; who is called 硬茬 or 留意 and 重点's own 队伍均分 stay.
#[test]
fn the_score_source_changes_the_figures_on_show_and_nothing_else() {
    if radar_core::p20::is_stub() { return; }
    let mut m = sortable();
    let v = |score| View { tab: Tab::Roster, size: (1060.0, 1400.0), prefs: Prefs { score, ..Default::default() }, ..view() };
    let said = |m: &Model, score| texts(&page(m, &v(score))).into_iter().map(String::from).collect::<Vec<_>>();
    for (score, want, head, mean) in [(Rating::Ship, "1,990", "均分", "单船表现"), (Rating::Account, "1,010", "均分(账号表现)", "账号表现"), (Rating::Strength, "1,350", "均分(综合实力)", "综合实力")] {
        let t = said(&m, score);
        assert!(t.iter().any(|t| t == want) && t.iter().any(|t| t == head) && t.iter().any(|t| t == mean), "{score:?}: {t:?}");
    }
    // the mean is of what is on show
    let players = &m.battle.as_ref().unwrap().allies.players;
    let mean = players.iter().map(|p| f64::from(p.p20.unwrap().display)).sum::<f64>() / players.len() as f64;
    assert!(said(&m, Rating::Strength).contains(&int(Some(mean))));
    // the middle band of 综合实力 is plain as on the names, where the eight levels of PR are green
    let ink = |m: &Model, score, text: &str| page(m, &v(score)).scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text: t, color, weight: 700, .. } if t == text => Some(*color), _ => None });
    assert_eq!(ink(&m, Rating::Strength, "1,350"), Some(INK));
    // one without 综合实力 has a dash there, not another score; a hidden one keeps his estimate, which counts in the mean
    m.battle.as_mut().unwrap().allies.players[1].p20 = None;
    assert!(!said(&m, Rating::Strength).contains(&"1,990".into()) && ink(&m, Rating::Strength, "1,350").is_none());
    let hidden = &mut m.battle.as_mut().unwrap().allies.players[2];
    (hidden.status, hidden.estimate) = ("hidden".into(), Some(guess(1184.0)));
    for score in [Rating::Ship, Rating::Account, Rating::Strength] {
        assert!(said(&m, score).contains(&"约1,180".into()), "{score:?}");
    }
    // the picks and 重点 do not look at it
    let focus = |score| page(&m, &View { tab: Tab::Focus, ..v(score) }).scene;
    assert!(focus(Rating::Ship) == focus(Rating::Strength) && focus(Rating::Ship) == focus(Rating::Account));
    // no 综合实力 outside random battles: the whole column goes back, and says so
    m.battle.as_mut().unwrap().mode = "clan".into();
    let t = said(&m, Rating::Strength);
    assert!(t.contains(&"1,990".into()) && t.contains(&"均分".into()) && !t.contains(&"均分(实力)".into()), "{t:?}");
}

#[test]
fn a_click_on_a_head_sorts_both_teams_and_puts_the_unknown_last() {
    use crate::view::{next_order, Fig, SortBy::*};
    // high to low, low to high, as in the game; another head starts anew
    let win = Fig(Fig::ShipWin);
    let mut sort = None;
    for want in [Some((win, true)), Some((win, false)), None, Some((win, true))] {
        sort = next_order(sort, win);
        assert_eq!(sort, want);
    }
    assert_eq!(next_order(sort, Pull), Some((Pull, true)));

    let mut m = sortable();
    let by = |sort| Prefs { sort: Some(sort), score: Rating::Ship, figs: [Some(Fig::ShipWin), Some(Fig::Win), None, None, None, None], ..Default::default() };
    assert_eq!(sorted_by(&m, Prefs { sort: None, ..by((Pull, true)) }).1, (0..12).collect::<Vec<_>>());
    assert_eq!(sorted_by(&m, by((Centre, false))).1, (0..12).rev().collect::<Vec<_>>());
    assert_eq!(sorted_by(&m, by((Fig(Fig::Win), true))).1, (0..12).rev().collect::<Vec<_>>());
    let stats = fixture().everyone().find_map(|p| p.ship_stats.clone()).unwrap();
    let set = |m: &mut Model, i: usize, battles: f64, win: f64| {
        m.battle.as_mut().unwrap().allies.players[i].ship_stats = Some(ShipStats { battles, win_rate: Some(win), ..stats.clone() });
    };
    (0..12).for_each(|i| set(&mut m, i, 200.0, 50.0 + i as f64 / 10.0));
    // one battle, one win: after everyone with twenty, before who has none, whichever way
    set(&mut m, 3, 1.0, 100.0);
    set(&mut m, 5, 0.0, 0.0);
    for (desc, mut want) in [(true, vec![11, 10, 9, 8, 7, 6, 4, 2, 1, 0]), (false, vec![0, 1, 2, 4, 6, 7, 8, 9, 10, 11])] {
        want.extend([3, 5]);
        assert_eq!(sorted_by(&m, by((win, desc))).1, want, "desc {desc}");
    }
    // the clicked row is still that player, and the head has its arrow
    let (v, _) = sorted_by(&m, by((win, true)));
    let p = page(&m, &v);
    let row = p.hits.iter().find(|h| h.1 == Hit::Player(false, 11)).unwrap().0;
    let name = p.scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, y, .. } if text == "P11" => Some(*y), _ => None }).unwrap();
    assert!((row.y..row.bottom()).contains(&name));
    assert_eq!(texts(&p).iter().filter(|t| **t == "▾").count(), 2, "one head a team");
    assert_eq!(p.hits.iter().filter(|h| matches!(h.1, Hit::Order(_))).count(), 8, "胜率贡献, two figures and the centre, twice");
    // a column no longer there sorts nothing; neither does anything where no heads are drawn
    let gone = Prefs { figs: [Some(Fig::Pr), None, None, None, None, None], ..by((win, true)) };
    assert_eq!(sorted_by(&m, gone).1, (0..12).collect::<Vec<_>>());
    let narrow = page(&m, &View { size: (330.0, 2200.0), ..v });
    let ys: Vec<f32> = (0..12).map(|i| narrow.hits.iter().find(|h| h.1 == Hit::Player(false, i)).unwrap().0.y).collect();
    assert!(narrow.hits.iter().all(|h| !matches!(h.1, Hit::Order(_))) && ys.is_sorted(), "{ys:?}");
}

/// Sorted, a division is split up whatever 组队的放在一起 says: a strip over the heads, a number before each ship; then together again.
#[test]
fn sorting_takes_divisions_apart() {
    use crate::view::{Fig, SortBy};
    use radar_core::live::divisions::{Division, Kind as DivKind};
    let mut m = sortable();
    let ids: Vec<i64> = [2, 7].iter().map(|&i| m.battle.as_ref().unwrap().allies.players[i].account_id.as_ref().unwrap().parse().unwrap()).collect();
    m.frame = Some(Live { stage: Some(2), divisions: vec![Division { ally: true, accounts: ids, points: 3.0, record: None, kind: DivKind::Plain, core: None }], ..Default::default() });
    let prefs = Prefs { sort: Some((SortBy::Fig(Fig::Win), true)), ..Default::default() };
    let badges = |v: &View| page(&m, v).scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { text, .. } if text == "1")).count();
    // the figures have a few of their own
    let (v, rows) = sorted_by(&m, Prefs { sort: None, ..prefs });
    let ones = badges(&v);
    assert_eq!(rows, [2, 7, 0, 1, 3, 4, 5, 6, 8, 9, 10, 11]);
    for group in [None, Some(false)] {
        let (v, rows) = sorted_by(&m, Prefs { group, ..prefs });
        assert_eq!((rows, badges(&v)), ((0..12).rev().collect(), ones + 3), "{group:?}: one on the strip, one a member");
    }
}

/// Once settled the roster goes by base experience, unless the user sorted it.
#[test]
fn a_picked_order_outlasts_the_result() {
    use crate::view::SortBy;
    let mut m = sortable();
    let ids: Vec<i64> = m.battle.as_ref().unwrap().allies.players.iter().map(|p| p.account_id.as_ref().unwrap().parse().unwrap()).collect();
    m.did = ids.iter().enumerate().map(|(i, &account)| PlayerNow { account, damage: 1000.0 * ((i * 7) % 12) as f64, exact: true, xp: Some(100.0 * ((i * 5) % 12) as f64), ..Default::default() }).collect();
    m.ended = true;
    let by = |k: usize| { let mut v: Vec<usize> = (0..12).collect(); v.sort_by_key(|i| std::cmp::Reverse((i * k) % 12)); v };
    assert_eq!(sorted_by(&m, Prefs::default()).1, by(5));
    assert_eq!(sorted_by(&m, Prefs { sort: Some((SortBy::Centre, true)), ..Default::default() }).1, by(7));
}

#[test]
fn settled_xp_sort_arrow_matches_header_right_edge() {
    use crate::view::{Fig, SortBy};
    struct ResetLang;
    impl Drop for ResetLang {
        fn drop(&mut self) {
            crate::lang::set(Lang::Zh);
        }
    }
    let _reset = ResetLang;
    let mut m = sortable();
    let ids: Vec<i64> = m.battle.as_ref().unwrap().everyone().map(|p| p.account_id.as_ref().unwrap().parse().unwrap()).collect();
    m.did = ids.into_iter().enumerate().map(|(i, account)| PlayerNow { account, damage: 1000.0 * (i + 1) as f64, exact: true, xp: Some(100.0 * (i + 1) as f64), ..Default::default() }).collect();
    m.ended = true;
    for (lang, label) in [(Lang::En, "XP"), (Lang::Zh, "裸经验")] {
        let v = View {
            tab: Tab::Roster,
            size: (1060.0, 1400.0),
            prefs: Prefs { sort: Some((SortBy::Fig(Fig::LiveXp), true)), lang, ..Default::default() },
            ..view()
        };
        let p = page(&m, &v);
        let mut heads: Vec<f32> = p.scene.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, x, align: Align::Right, weight: 700, .. } if text == label => Some(*x),
            _ => None,
        }).collect();
        let mut arrows: Vec<f32> = p.scene.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, x, align: Align::Left, weight: 700, .. } if text == "▾" => Some(*x),
            _ => None,
        }).collect();
        heads.sort_by(f32::total_cmp);
        arrows.sort_by(f32::total_cmp);
        assert_eq!(heads.len(), 2, "{lang:?}: expected ally and enemy XP headers");
        assert_eq!(arrows.len(), 2, "{lang:?}: expected ally and enemy sort arrows");
        for (head_x, arrow_x) in heads.into_iter().zip(arrows) {
            assert!((arrow_x - (head_x - 3.0)).abs() < 0.01, "{lang:?}: arrow x={arrow_x} should be head_x - 3.0 ({})", head_x - 3.0);
        }
    }
}

/// Rows do not jump with every figure: ten seconds at least, longer while someone is about to click one.
#[test]
fn the_order_holds_still_for_ten_seconds() {
    use crate::view::SortBy;
    let mut m = sortable();
    let first: i64 = m.battle.as_ref().unwrap().allies.players[0].account_id.as_ref().unwrap().parse().unwrap();
    m.did = vec![PlayerNow { account: first, damage: 5e4, exact: true, ..Default::default() }, PlayerNow { account: first + 1, damage: 4e4, exact: true, ..Default::default() }];
    let v = View { prefs: Prefs { sort: Some((SortBy::Centre, true)), score: Rating::Ship, ..Default::default() }, ..view() };
    let top = |o: Option<Order>| o.unwrap().places[0][..2].to_vec();
    let made = Order::keep(None, &m, &v, 100.0, false);
    assert_eq!(top(made), [0, 1]);
    m.did[1].damage = 9e4;
    assert_eq!(top(Order::keep(made, &m, &v, 109.9, false)), [0, 1]);
    assert_eq!(top(Order::keep(made, &m, &v, 200.0, true)), [0, 1]);
    let next = Order::keep(made, &m, &v, 110.0, false);
    assert_eq!(top(next), [1, 0]);
    // another sort is not kept waiting, nor is the end of the lookups; no sort, no order
    let up = View { prefs: Prefs { sort: Some((SortBy::Centre, false)), ..v.prefs }, ..v };
    assert_eq!(top(Order::keep(next, &m, &up, 110.1, true)), [0, 1]);
    assert!(Order::keep(next, &m, &View { prefs: Prefs::default(), ..v }, 110.1, true).is_none());
    m.did.clear();
    m.battle.as_mut().unwrap().allies.players[4].pending = vec!["stats".into()];
    let waiting = Order::keep(None, &m, &v, 0.0, false);
    (m.battle.as_mut().unwrap().allies.players[4].pending, m.battle.as_mut().unwrap().allies.players[4].score) = (vec![], Some(9000.0));
    assert_eq!(Order::keep(waiting, &m, &v, 0.5, false).unwrap().places[0][4], 0);
}

/// `layout.json` and ui.json from before, from a newer version and back.
#[test]
fn the_score_source_and_the_order_are_kept_where_they_belong() {
    use crate::view::{Fig, Layout, SortBy};
    let read = |text: &str| serde_json::from_str::<Layout>(text).unwrap();
    assert_eq!((read("{}").score, read(r#"{"score": "recent"}"#).score, read(r#"{"score": 3}"#).score), Default::default());
    assert_eq!(read(r#"{"score": "strength"}"#).score, Rating::Strength);
    // every field of the file gets into the settings and out again
    let all = r#"{"ape":false,"figs":["Pr",null,"Win",null,null,"Karma"],"figs_live":["Dealt",null,null,null,null,null],"mini":["Goal","Sink",null,null,null,null,null],"mini_opacity":40,"group":false,"score":"account","one":true,"plain":["Win","Name"],"card":["Player","Div"],"hide":["本船场次","PR"]}"#;
    let mut prefs = Prefs::default();
    prefs.set_layout(read(all));
    assert_eq!(serde_json::to_value(prefs.layout()).unwrap(), serde_json::from_str::<serde_json::Value>(all).unwrap());
    // the order is the window's own, and one it cannot read costs the other settings nothing
    prefs.sort = Some((SortBy::Fig(Fig::ShipWin), false));
    let text = serde_json::to_string(&prefs).unwrap();
    assert!(!text.contains("score") && !serde_json::to_string(&prefs.layout()).unwrap().contains("sort"));
    assert_eq!(serde_json::from_str::<Prefs>(&text).unwrap().sort, prefs.sort);
    let newer: Prefs = serde_json::from_str(r#"{"karma": false, "sort": [{"Fig": "Recent7"}, true]}"#).unwrap();
    assert_eq!((newer.karma, newer.sort), (false, None));
}

#[test]
fn adoption_checks_each_explanation_against_its_own_clock() {
    let mut m = explained_deficit();
    let read = |m: &Model| {
        let raw = m.joint.as_ref().unwrap().story.as_ref().unwrap();
        let s = crate::deficit::checked(m,raw);
        (s.stand.is_some(), s.window.is_some(), s.rows[0].part.is_some())
    };
    assert_eq!(read(&m), (true,true,true));
    m.joint.as_mut().unwrap().story.as_mut().unwrap().rows[2].part.as_mut().unwrap().0 = 560;
    let raw = m.joint.as_ref().unwrap().story.as_ref().unwrap();
    let filtered = crate::deficit::checked(&m, raw);
    assert_eq!(filtered.rows.len(), 2);
    assert!(filtered.extra[0].fact.is_some() && filtered.rows[0].part.is_some());
    m.joint.as_mut().unwrap().curve[1].3 = 0.19;
    assert_eq!(read(&m), (true,false,false));
    m.joint.as_mut().unwrap().curve[1].3 = 0.18;
    m.frame.as_mut().unwrap().sec = Some(630.);
    assert_eq!(read(&m), (false,true,true));
    m.frame.as_mut().unwrap().sec = Some(631.);
    assert_eq!(read(&m), (false,true,false));
    m.frame.as_mut().unwrap().sec = Some(600.);
    m.joint.as_mut().unwrap().seats.swap(0,1);
    assert_eq!(read(&m), (false,false,false));
    m.joint.as_mut().unwrap().seats.swap(0,1);
    m.stalled = true;
    assert_eq!(read(&m), (false,false,false));
    assert!(m.joint.as_ref().unwrap().story.as_ref().unwrap().rows[0].fact.is_some());
}

#[test]
fn feedback_decoder_order_is_independent_of_ui_sort_and_bound_to_story() {
    let mut m = explained_deficit();
    let j = m.joint.as_mut().unwrap();
    j.story_seats = Some(j.seats.clone());
    m.battle.as_mut().unwrap().allies.players.swap(1, 3);
    let valid = |m: &Model| crate::deficit::told(m, None, Some(0.18), true).is_some();
    assert!(valid(&m));
    m.joint.as_mut().unwrap().seats.swap(1, 3);
    assert!(!valid(&m));
    let j = m.joint.as_mut().unwrap();
    j.seats.swap(1, 3);
    j.seats.swap(1, 13);
    j.story_seats = Some(j.seats.clone());
    assert!(!valid(&m));
}

#[test]
fn feedback_current_and_recent_expire_separately_even_without_worker_updates() {
    let mut m = explained_deficit();
    let read = |m: &Model| {
        let raw = m.joint.as_ref().unwrap().story.as_ref().unwrap();
        let s = crate::deficit::checked(m, raw);
        (s.stand.is_some(), s.window.is_some(), s.rows[0].part.is_some())
    };
    let j = m.joint.as_mut().unwrap();
    let story = j.story.as_mut().unwrap();
    story.stand.as_mut().unwrap().t = 600;
    story.stand.as_mut().unwrap().p = 18.;
    story.stand.as_mut().unwrap().amounts[0] -= 2.;
    m.frame.as_mut().unwrap().sec = Some(631.);
    assert_eq!(read(&m), (true, true, false));
    m.joint.as_mut().unwrap().story.as_mut().unwrap().window.as_mut().unwrap().rest += 1.;
    assert_eq!(read(&m), (true, false, false));
    m.frame.as_mut().unwrap().sec = Some(641.);
    assert_eq!(read(&m), (false, false, false));
}

/// Input is a temporary, anonymous curve and two independently dated explanations.
/// The expected answers never enter the model or the display packet.
#[test]
#[ignore = "tools/adoption/why.py, sealed low-chance readings"]
fn adoption_frozen_readings() {
    use crate::deficit::{self, Reason};
    use radar_cli::story::{Kind, Part, Story, What, Window};
    use std::io::{BufRead, BufReader};
    type Term = (String, u8, f64);
    type Shift = (i32, i32, [f64; 2], Option<Term>, Vec<Term>, f64);
    type Level = (i32, f64, [f64; 10], f64, f64);
    type Reading = (i32, Option<Level>, Option<Shift>);
    type Answer = (u64, Option<i32>, Vec<(usize,f64)>, bool, bool, bool);
    type Sample = (Vec<(i32,f64,Vec<Reading>)>, Vec<Answer>);
    let component = |(name,i,v):Term| {
        assert_eq!(name, "change");
        Part {kind:Kind::Change,i,v,what:What::Rest,score:None}
    };
    let input = std::fs::File::open(std::env::var_os("RADAR_ADOPTION_WHY").unwrap()).unwrap();
    let mut count = 0;
    for line in BufReader::new(input).lines() {
        let (curve, expected): Sample = serde_json::from_str(&line.unwrap()).unwrap();
        let mut answers = expected.into_iter();
        let mut m = explained_deficit();
        let j = m.joint.as_mut().unwrap();
        j.curve.clear();
        let template = j.story.as_ref().unwrap().stand.as_ref().unwrap().clone();
        for (t,p,readings) in curve {
            m.frame.as_mut().unwrap().sec = Some(t.into());
            let j = m.joint.as_mut().unwrap();
            j.display_p = Some(p);
            if j.curve.last().is_some_and(|c| c.0==t) { j.curve.pop(); }
            j.curve.push((t,0,p,p));
            for (st,level,shift) in readings {
                let stand = level.map(|(t,p,amounts,hidden,personal)| radar_cli::story::Stand {
                    t,p,amounts,hidden,personal,..template.clone()
                });
                let window = shift.map(|(from,t,p,main,parts,rest)| Window {
                    from,t,p,main:main.map(component),parts:parts.into_iter().map(component).collect(),rest
                });
                let story = Story { t: st, stand, window, ..Default::default() };
                m.joint.as_mut().unwrap().story = (st>=0).then_some(story.clone());
                let got = deficit::told(&m,None,Some(p),true).unwrap_or_default();
                let filtered = deficit::checked(&m,&story);
                let (_,at,reasons,valid,recent,cause) = answers.next().unwrap();
                assert_eq!(got.at,at);
                assert_eq!(got.reasons.len(),reasons.len());
                for (r,(i,value)) in got.reasons.iter().zip(reasons) {
                    assert!(matches!(r,Reason::Factor(name,v) if *name==deficit::AMOUNTS[i] && (*v-value).abs()<1e-6));
                }
                assert_eq!(filtered.window.is_some(),valid);
                let active = filtered.window.as_ref().filter(|w|t-w.t<=30);
                assert_eq!(active.is_some(),recent);
                assert_eq!(active.is_some_and(|w|w.main.as_ref().is_some_and(|p|p.v*(w.p[1]-w.p[0])>0.)),cause);
                count+=1;
            }
        }
        assert!(answers.next().is_none());
    }
    assert_eq!(count,100374+1875+280);
}

/// An opened battle with 本场交火.
pub(crate) fn engaged() -> Model {
    use radar_core::history::fire::{Mark,Span,Summary};
    let mut b=fixture();
    b.mode="pvp".into();
    let me=b.allies.players.iter().find(|p|p.is_self).unwrap();
    let s=Summary {
        account:b.viewer().unwrap().parse().unwrap(),ship:me.ship.id.parse().unwrap(),date:b.date_time.clone(),
        cumulative:Some(Mark{at:600,score:78.2,checked:true}),rated:2,observed:3,interrupted:true,
        spans:vec![Span{peak:Some(radar_core::history::fire::Peak::Loss),from:91,to:121,damage:Some(37000),hp:Some(-33),mark:Some(Mark{at:120,score:12.3,checked:false})}],
    };
    let mut r=told();
    r.engagement=Some(s);
    Model{battle:Some(b),past:Some((Some(Outcome::Win),Some(1200.))),review:Some(r),..Default::default()}
}

#[test]
fn feedback_postmatch_below_card_in_all_languages_and_themes() {
    let mut m=engaged();
    for (lang,_) in Lang::ALL {
        for width in [480.,1060.] {
            for dark in [false,true] {
                let v=View{tab:Tab::Focus,size:(width,4000.),prefs:Prefs{lang,dark,..Default::default()},..view()};
                let p=page(&m,&v);
                let text=texts(&p).join(" ");
                let title=crate::lang::t("本场交火");
                let at=text.find(title.as_ref()).unwrap_or_else(||panic!("{lang:?} {text}"));
                assert!(text[..at].contains(crate::lang::t("伤害").as_ref()));
                assert!(text[at..].contains("78.2") && text[at..].contains("12.3") && text[at..].contains("-33"),"{text}");
                if lang==Lang::Zh {assert!(text[at..].contains("赛后复盘"));}
                if lang==Lang::En {assert!(!text[at..].contains("本段") && !text[at..].contains("未核对"));}
            }
        }
    }
    let v=View{tab:Tab::Focus,size:(1060.,4000.),..view()};
    let absent=|m:&Model|!texts(&page(m,&v)).contains(&"本场交火");
    m.review.as_mut().unwrap().settled=false;
    assert!(absent(&m));
    m.review.as_mut().unwrap().settled=true;
    m.past=None;
    assert!(absent(&m));
    m.ended=true;
    assert!(!absent(&m));
    m.review.as_mut().unwrap().engagement.as_mut().unwrap().account+=1;
    assert!(absent(&m));
}

#[test]
fn feedback_mini_can_be_independent_empty_or_legacy() {
    use crate::battle::SinkLists;
    let mut m=sinking(&[(0,0.7,1)]);
    let b=m.battle.as_ref().unwrap();
    let account=b.enemies.players[1].account_id.as_ref().unwrap().parse().unwrap();
    let j=m.joint.as_mut().unwrap();
    j.battle=b.id();
    j.viewer=b.viewer().and_then(|v|v.parse().ok());
    j.lib_id=radar_cli::LIVE_LIBRARY.to_string();
    let legacy=j.sink_rows[0].account;
    j.sink_dual=Some(SinkLists{version:2,sec:90,rows:vec![],mini:Some(SinkRow{account,side:1,probability:0.67,display_probability:None,alert:0})});
    m.frame.as_mut().unwrap().sec=Some(94.);
    assert!(m.sinking().unwrap().is_empty());
    assert_eq!(side::sinker(&m).unwrap().account,account);
    let j=m.joint.as_mut().unwrap();
    j.sink_dual.as_mut().unwrap().rows=j.sink_rows.clone();
    j.sink_dual.as_mut().unwrap().mini=None;
    assert!(!m.sinking().unwrap().is_empty());
    m.frame.as_mut().unwrap().sec=Some(96.);
    assert!(m.sinking().unwrap().is_empty());
    assert!(side::sinker(&m).is_none());
    m.frame.as_mut().unwrap().sec=Some(94.);
    assert!(side::sinker(&m).is_none());
    m.stalled=true;
    assert!(side::sinker(&m).is_none());
    m.stalled=false;
    m.joint.as_mut().unwrap().sink_dual.as_mut().unwrap().version=3;
    assert_eq!(side::sinker(&m).unwrap().account,legacy);
    m.ended=true;
    assert!(side::sinker(&m).is_none());
}

/// The same settled roster for both the native page and the window event loop.
pub(crate) fn contribution_match() -> Model {
    use radar_core::research::contribution::panel::{Panel, Row, Target};
    let b = fixture();
    let mut r = told();
    let viewer = b.viewer().unwrap().parse().unwrap();
    let mut rows: Vec<_> = b.everyone().enumerate().map(|(i, p)| Row {
        account: p.account_id.as_ref().unwrap().parse().unwrap(),
        ship: p.ship.id.parse().unwrap(),
        ally: i < b.allies.players.len(), raw: Some(1000 + i as u64), xp: Some(1000 + i as u64),
        hp: Some(20000), damage: Some(0), spot: Some(0), kills: Some(0), targets: Some(vec![]), ..Default::default()
    }).collect();
    let target = rows[6].account;
    for (slot, spot, damage) in [(0, 0, 16000), (1, 0, 12000), (7, 94000, 0)] {
        let to = if slot == 7 { viewer } else { target };
        rows[slot].targets = Some(vec![Target { account: to, damage, spot: Some(spot), killed: slot == 0 }]);
        rows[slot].spot = Some(spot);
        rows[slot].damage = Some(damage);
        rows[slot].kills = Some(u64::from(slot == 0));
    }
    let did = rows.iter().map(|r| PlayerNow { account: r.account, exact: true, damage: r.damage.unwrap() as f64, xp: r.raw.map(|v| v as f64), ..Default::default() }).collect();
    r.contribution = Some(Panel { date: b.date_time.clone(), viewer, rows, packet: None });
    let brief = recent::Brief { v: "carry".into(), win: 1, rank: 1, xp: Some(1001.), ..Default::default() };
    Model { battle: Some(b), brief: Some(brief), review: Some(r), did, ended: true, settled: true, ..Default::default() }
}

pub(crate) fn contribution_estimate() -> radar_core::research::contribution::local::Estimate {
    use radar_core::research::contribution::local::{Estimate, PersonalXp};
    let mut parts = PersonalXp { damage: 460., kills: 41.2, ..Default::default() };
    parts.by_target[6].damage = 4600;
    parts.by_target[6].kills = 412;
    Estimate {
        raw: 811, board: 1217, won: true, regular: 811.2, limit: 1790., unrounded: 811.2,
        personal: 501.2, team: 230., fixed: 80.,
        parts: Some(parts),
        limited: false, floor: false, fallback: false, without_spot: None,
    }
}

#[test]
fn contribution_mvp_hover_jump_mine_wrap_and_languages() {
    let mut m = contribution_match();
    for (width, past) in [(1360., false), (360., true)] {
        m.past = past.then_some((Some(Outcome::Win), Some(900.)));
        m.ended = !past;
        for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
            let v = View { size: (width, 2600.), prefs: Prefs { lang, ..Default::default() }, ..view() };
            let p = page(&m, &v);
            let links: Vec<_> = p.hits.iter().filter_map(|(r,h)| if let Hit::Contribution(Some(s)) = h {Some((*r,*s))} else {None}).collect();
            assert_eq!(links.len(), 3);
            let reason = p.tips.iter().find(|(_, key)| *key == "reason").unwrap().0;
            let bars = p.tips.iter().find(|(_, key)| *key == "usual").unwrap().0;
            assert!(links[2].0.bottom() <= bars.y);
            if past { assert!(links[2].0.y >= reason.bottom()); } else { assert!(links[2].0.x >= reason.right()); }
            assert_eq!(links[2].1.account, links[2].1.viewer);
            if lang == Lang::Zh {
                assert!(texts(&p).contains(&"带飞局"));
                let id = m.battle.as_ref().unwrap().id().unwrap_or_default();
                let verdict = crate::flags::verdict("carry", &id).unwrap();
                assert!(texts(&p).join("").contains(verdict));
                let tip = page(&m, &View { tip: Some((reason.x + 3., reason.y + 3.)), ..v });
                assert!(texts(&tip).join("").contains("赢了，全队经验拿第一。"));
            }
            for (i, (r, pick)) in links.iter().enumerate().take(2) {
                let mvp = &m.review.as_ref().unwrap().awards.as_ref().unwrap().mvp[i];
                assert_eq!(pick.account, mvp.account);
                let hover = page(&m,&View { tip: Some((r.x+3.,r.y+3.)), ..v });
                let marker = if i == 0 { "80.0%" } else { "94,000" };
                assert!(texts(&hover).join("").contains(marker), "{lang:?} {i} {:?}", texts(&hover));
                let detail = page(&m, &View { contribution: Some(*pick), ..v });
                let text = texts(&detail).join("");
                for title in ["1 · 贡献总结","2 · 经验构成推算","3 · 逐舰明细","实得裸经验","计分板经验"] {
                    let translated = crate::lang::t(title);
                    assert!(lang == Lang::Zh || translated != title);
                    assert!(text.contains(translated.as_ref()), "{title} {text}");
                }
                assert!(text.contains(marker) && detail.hits.iter().any(|h| h.1==Hit::Contribution(None)));
                let mut loaded = View { contribution: Some(*pick), ..v };
                loaded.estimate.value = Some(contribution_estimate());
                let page_text = texts(&page(&m, &loaded)).join("");
                for value in ["811.20", "1,217", "501.20", "230.00", "80.00", "× 1.5", "460.0", "41.2"] {
                    assert!(page_text.contains(value), "{lang:?} {value} {page_text}");
                }
                for title in ["直伤经验", "侦察经验", "击沉经验", "合计经验"] {
                    let translated = crate::lang::t(title);
                    assert!(lang == Lang::Zh || translated != title);
                    assert!(page_text.contains(translated.as_ref()), "{lang:?} {title} {page_text}");
                    assert!(!text.contains(translated.as_ref()));
                }
                // what it is worth is in the tip of its heading, not on the page
                let unofficial = crate::lang::t("经验为非官方推算，不计入战绩。").into_owned();
                assert!(!page_text.contains(&unofficial));
                let title = crate::lang::t("2 · 经验构成推算").into_owned();
                let at = page(&m, &loaded).scene.items.iter().find_map(|i| match &i.kind { Kind::Text { text, x, y, .. } if *text == title => Some((x + 4.0, y - 4.0)), _ => None }).unwrap();
                assert!(texts(&page(&m, &View { tip: Some(at), ..loaded })).join("").contains(&unofficial), "{lang:?}");
                if lang==Lang::En { assert!(!text.contains("队内") && !text.contains("这一条") && !text.contains("队友打")); }
            }
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn contribution_target_xp_uses_roster_slots_and_only_the_three_target_actions() {
    use radar_core::research::contribution::{local::TargetXpTenths, panel::Target};
    let mut m = contribution_match();
    let rows = &mut m.review.as_mut().unwrap().contribution.as_mut().unwrap().rows;
    let account = rows[0].account;
    let spot_only = Target { account: rows[8].account, damage: 0, spot: Some(7000), killed: false };
    let targets = rows[0].targets.as_mut().unwrap();
    targets[0].spot = Some(3000);
    targets.insert(0, spot_only);
    rows[0].spot = Some(10000);
    let pick = contribution::link(contribution::current(&m).unwrap(), account);
    let mut estimate = contribution_estimate();
    let p = estimate.parts.as_mut().unwrap();
    p.damage = 300.;
    p.spotting = 100.;
    p.captured = 60.;
    p.by_target[6] = TargetXpTenths { damage: 3000, spotting: 283, kills: 412 };
    p.by_target[8].spotting = 717;
    for width in [360., 720., 1060., 1480.] {
        let mut v = View { contribution: pick, size: (width, 2400.), ..view() };
        v.estimate.value = Some(estimate);
        let p = page(&m, &v);
        let text = texts(&p).join("");
        let table = text.split_once("3 · 逐舰明细").unwrap().1;
        assert!(table.contains("28.3") && table.contains("41.2"), "{table}");
        assert!(table.find("71.7").unwrap() < table.find("369.5").unwrap(), "{table}");
        assert!(!table.contains("501.2") && !table.contains("60.0"), "{table}");
        let foe = m.review.as_ref().unwrap().contribution.as_ref().unwrap().rows[8].account;
        assert!(p.hits.iter().any(|(_, h)| matches!(h, Hit::Contribution(Some(s)) if s.account == foe)));
    }
}

#[test]
fn contribution_xp_shows_pre_cap_parts_and_rounds_each_column_once() {
    let mut m = contribution_match();
    let panel = m.review.as_mut().unwrap().contribution.as_mut().unwrap();
    let account = panel.rows[0].account;
    panel.rows[0].xp = Some(910);
    panel.rows[0].raw = Some(607);
    let pick = contribution::link(contribution::current(&m).unwrap(), account);
    let mut v = View { contribution: pick, size: (720., 2400.), ..view() };
    let mut e = contribution_estimate();
    e.limited = true;
    e.limit = 607.49;
    e.unrounded = e.limit;
    e.raw = 607;
    e.board = 911;
    e.without_spot = Some(510);
    v.estimate.value = Some(e);
    let p = page(&m, &v);
    let text = texts(&p).join("");
    for part in ["约 460.0 经验", "超过上限", "607.49 → 607", "607.49 × 1.5 → 911", "比实得多 1", "估算为 510"] {
        assert!(text.contains(part), "{part} {text}");
    }
    assert_eq!(texts(&p).iter().filter(|s| **s == "0 经验").count(), 1);
    let damage = p.scene.items.iter().find_map(|i| match &i.kind {
        Kind::Text { text, x, y, .. } if text == "约 460.0 经验" => Some((x+2., y-3.)),
        _ => None,
    }).unwrap();
    assert!(texts(&page(&m, &View { tip: Some(damage), ..v })).join("").contains("满血比例"));
    e.limit = 607.499;
    e.unrounded = e.limit;
    v.estimate.value = Some(e);
    assert!(texts(&page(&m, &v)).join("").contains("607.499 → 607"));
    e.limited = false;
    e.floor = true;
    e.limit = -18.;
    e.unrounded = 0.;
    e.raw = 0;
    e.board = 0;
    e.won = false;
    e.parts = None;
    e.without_spot = None;
    v.estimate.value = Some(e);
    let text = texts(&page(&m, &v)).join("");
    assert!(text.contains("低于零") && text.contains("负方计分板") && text.contains("比实得少 910"));
    assert!(!text.contains("× 1.5") && !text.contains("直伤经验") && !text.contains("去掉"));
}

#[test]
fn contribution_roster_hits_cover_both_teams_and_keep_drawer() {
    let m = contribution_match();
    let rows = &m.review.as_ref().unwrap().contribution.as_ref().unwrap().rows;
    for width in [380., 1480.] {
        let v = View { tab: Tab::Roster, size: (width, 2400.), prefs: Prefs { ape:true, figs_live:Some([Some(Fig::Dealt),Some(Fig::LiveXp),None,None,None,None]), ..Default::default() }, ..view() };
        let p = page(&m,&v);
        for row in rows {
            let links = p.hits.iter().filter(|h| matches!(h.1,Hit::Contribution(Some(s)) if s.account==row.account)).collect::<Vec<_>>();
            // the centre and the two picked figures; a narrow window has no room for these, and the experience goes with them
            assert_eq!(links.len(), if width > 1000. {3} else {2});
            for (r,h) in links {
                assert_eq!(p.hits.iter().find(|(a,_)|a.contains(r.x+r.w/2.,r.y+r.h/2.)).unwrap().1,*h);
            }
        }
        assert_eq!(p.hits.iter().filter(|h|matches!(h.1,Hit::Player(..))).count(),rows.len());
        let drawer=page(&m,&View{open:Some((true,0)),..v});
        assert_eq!(drawer.hits.iter().filter(|h|matches!(h.1,Hit::Contribution(Some(_)))).count(),p.hits.iter().filter(|h|matches!(h.1,Hit::Contribution(Some(_)))).count()+2);
    }
}

#[test]
fn contribution_legacy_unknown_empty_and_stale_are_distinct() {
    let mut m = contribution_match();
    let mut v = View { size:(1060.,2200.),..view() };
    let panel = m.review.as_mut().unwrap().contribution.as_mut().unwrap();
    let account = panel.rows[2].account;
    v.contribution = contribution::link(contribution::current(&m).unwrap(), account);
    assert!(texts(&page(&m,&v)).contains(&"没有对敌伤害、侦察或击沉记录"));
    let row=&mut m.review.as_mut().unwrap().contribution.as_mut().unwrap().rows[2];
    row.targets=None;
    row.xp=None;
    row.spot=None;
    let p=page(&m,&v);
    assert!(texts(&p).contains(&"逐舰明细缺失或未通过核对") && texts(&p).contains(&"1,002"));
    m.ended=false;
    assert!(!accepts_contribution(&m,v.contribution.unwrap()));
    m.ended=true;
    m.battle.as_mut().unwrap().date_time="11.12.2026 12:30:15".into();
    assert!(!page(&m,&v).hits.iter().any(|h| matches!(h.1,Hit::Contribution(_))));
    let mut old=contribution_match();
    old.review.as_mut().unwrap().contribution=None;
    assert!(page(&old,&v).tips.iter().any(|t|t.1=="mvp"));
    assert!(!page(&old,&v).hits.iter().any(|h|matches!(h.1,Hit::Contribution(_))));
}

#[test]
fn contribution_full_roster_ranks_ties_missing_field_and_overlay() {
    let mut m = contribution_match();
    let b = m.battle.as_mut().unwrap();
    let panel = m.review.as_mut().unwrap().contribution.as_mut().unwrap();
    for i in 0..12 {
        let team = if i < 6 { &mut b.allies } else { &mut b.enemies };
        let account = 101 + i as i64;
        let mut p = team.players[i % 6].clone();
        p.account_id = Some(account.to_string());
        p.is_self = false;
        team.players.push(p);
        let mut row = panel.rows[i].clone();
        row.account = account;
        row.raw = Some(1000);
        panel.rows.push(row);
        m.did.push(PlayerNow {account, exact: true, xp: Some(1000.), ..Default::default()});
    }
    panel.rows[0].raw = Some(2100);
    panel.rows[1].raw = Some(2100);
    let account = panel.rows[0].account;
    let (_, text) = contribution::preview(&m,account,true).unwrap();
    assert!(text.contains("队内第 1。"));
    let v = View {tab:Tab::Roster, size:(1400.,2500.), ..view()};
    let p = page(&m,&v);
    assert_eq!(p.hits.iter().filter(|h|matches!(h.1,Hit::Contribution(Some(_)))).count(),48);
    let modal = page(&m,&View {share_ask:true,..v});
    assert!(!modal.hits.iter().any(|h|matches!(h.1,Hit::Contribution(_))));
    let panel = m.review.as_mut().unwrap().contribution.as_mut().unwrap();
    panel.rows[2].raw=None;
    panel.rows[6].hp=None;
    let (_,text) = contribution::preview(&m,account,true).unwrap();
    assert!(!text.contains("队内第") && !text.contains('%') && text.contains("2,100"));
    m.playing=true;
    assert!(contribution::preview(&m,account,true).is_none());
}

pub(crate) fn important_scene() -> Model {
    let mut m = explained();
    let b = m.battle.as_mut().unwrap();
    b.mode = "pvp".into();
    b.date_time = "25.12.2026 12:00:00".into();
    for (i, player) in b.allies.players.iter_mut().enumerate() {
        player.is_self = i == 0;
    }
    let j = m.joint.as_mut().unwrap();
    j.viewer = Some(j.seats[0]);
    j.battle = b.id();
    j.lib_id = radar_cli::LIVE_LIBRARY.to_owned();
    m.clock = 301.;
    j.curve = vec![(301, 301000, 0.58, 0.579)];
    j.important = Some(radar_cli::important::Important {
        version: 1, seq: 42, second: 301, arrival: 301000, heavy: Some(301),
        urgent: true, home: Some([12, 9]), slipped: None,
    });
    let f = m.frame.as_mut().unwrap();
    f.stage = Some(0);
    f.sec = Some(301.);
    f.alerts = vec![Alert { account: j.seats[0], ally: true, kind: "burst".into(), value: 52_000.0 }];
    j.sink_status = "on".into();
    j.sink_rows = vec![SinkRow { account: j.seats[1], side: 0, probability: 0.88, display_probability: None, alert: 4 }];
    assert!(m.important().is_some());
    m
}

#[test]
fn important_first_once_including_recent_and_mini_preserves_sink() {
    let mut m = important_scene();
    for tab in [None, Some(WhyTab::Last), Some(WhyTab::Recent)] {
        let p = page(&m, &why_view(tab, Some(3)));
        let text = texts(&p).join("|");
        assert_eq!(text.matches("回港要排队了").count(), 1, "{text}");
        assert!(text.find("回港要排队了").unwrap() < text.find("敌方抢家").unwrap());
        assert!(text.contains("5:01") && text.contains("头班船") && text.contains("爆发") && text.contains("沉没风险"),"{text}");
    }
    let mut v = View { size: MINI, ..why_view(None, None) };
    let compact = |m: &Model, v: &View| texts(&mini(m, v, &Flat)).join("|");
    let s = compact(&m, &v);
    assert!(s.split('|').filter(|&word| word == "要互相开始送了").count() == 1 && s.contains("88%沉") && !s.contains("爆发") && !s.contains("偷家慢了3秒"), "{s}");
    v.prefs.why = false;
    assert!(compact(&m, &v).contains("偷家慢了3秒"));
    assert!(!texts(&page(&m, &View { prefs:v.prefs, ..why_view(None,None) })).join("|").contains("回港要排队了"));
    v.prefs.why = true;
    let f = m.joint.as_mut().unwrap().important.as_mut().unwrap();
    f.urgent = false;
    f.home = None;
    assert!(compact(&m, &v).contains("爆发"));
    assert!(!texts(&page(&m, &why_view(None,None))).contains(&"回港要排队了"));
    assert!(texts(&page(&m, &why_view(Some(WhyTab::Recent),None))).contains(&"回港要排队了"));
}

#[test]
fn important_invalid_bindings_and_seeks_are_silent() {
    for fault in 0..12 {
        let mut m = important_scene();
        let j = m.joint.as_mut().unwrap();
        match fault {
            0 => m.stalled = true,
            1 => m.ended = true,
            2 => j.battle = None,
            3 => j.viewer = Some(j.seats[1]),
            4 => j.lib_id.clear(),
            5 => j.seats.swap(0, 1),
            6 => m.frame.as_mut().unwrap().sec = Some(300.),
            7 => j.important.as_mut().unwrap().version = 0,
            8 => j.important.as_mut().unwrap().arrival += 1,
            9 => m.clock += 0.15,
            10 => m.battle.as_mut().unwrap().allies.players[1].is_self = true,
            _ => j.important = None,
        }
        assert!(m.important().is_none(), "{fault}");
    }
}

#[test]
fn important_four_languages_mini_and_volatility() {
    let mut m = important_scene();
    for (lang, _) in Lang::ALL {
        let v = View { size: (220., MINI.1), prefs: Prefs { lang, ..view().prefs }, ..view() };
        let p = mini(&m, &v, &Flat);
        let word = crate::lang::t("要互相开始送了");
        assert!(texts(&p).contains(&word.as_ref()), "{:?}",texts(&p));
        for (s,r) in boxes(&p) {
            if s == word { assert!(r.right() <= 220., "{lang:?} {s} {r:?}"); }
        }
    }
    crate::lang::set(Lang::Zh);
    let j = m.joint.as_mut().unwrap();
    let f = j.important.as_mut().unwrap();
    f.heavy = None;
    f.urgent = false;
    f.home = None;
    f.slipped = Some(true);
    j.volatility = Some(crate::joint::Volatility { second:300, probability:0.67, level:1, first_alert:false });
    let p = page(&m, &why_view(None,None));
    let t = texts(&p);
    assert!(t.contains(&"我方回落") && t.contains(&"67%"),"{t:?}");
    let label = |m:&Model| texts(&mini(m,&View { size:(500.,MINI.1), ..view() },&Flat)).join("|");
    assert!(label(&m).contains("别浪了"));
    m.joint.as_mut().unwrap().volatility.as_mut().unwrap().level=0;
    assert!(!label(&m).contains("别浪了"));
}

/// Uses the same font files, DirectWrite fallback and renderer as the mini panel.
#[test]
#[ignore = "Windows desktop and Direct2D"]
fn important_native_width() {
    use windows::{core::w, Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP}};
    // SAFETY: a hidden, process-owned stock window. No user profile or message loop.
    let hwnd = unsafe { CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 220, 210, None, None, None, None) }.unwrap();
    let renderer = kit::renderer::Renderer::<Style>::plain(hwnd);
    let measure = renderer.as_ref().unwrap().measure();
    drop(renderer);
    // SAFETY: same thread that created the window, renderer dropped.
    unsafe { DestroyWindow(hwnd) }.unwrap();
    let mut m = important_scene();
    for (lang, _) in Lang::ALL {
        let mut widest = 0_f32;
        for width in [MINI_MIN_W, 260., 560.] {
            let v = View { size: (width, MINI.1), prefs: Prefs { lang, ..view().prefs }, ..view() };
            for eta in [None,Some([0,15]),Some([15,0]),Some([1,9]),Some([88,8]),Some([1,1200]),Some([1199,15])] {
                let j = m.joint.as_mut().unwrap();
                let f = j.important.as_mut().unwrap();
                f.heavy = eta.is_none().then_some(301);
                f.urgent = eta.is_none();
                f.home = eta;
                f.slipped = None;
                let p = mini(&m, &v, &*measure);
                let mut count = 0;
                for item in &p.scene.items {
                    if let Kind::Text { text, x, size, weight, color, .. } = &item.kind
                        && *color == side::ALERT
                    {
                        count += 1;
                        assert_eq!(*size, 15.);
                        let w = measure.width(text, Style::face(Font::Ui), *size, *weight);
                        assert!(*x + w <= width - 14., "{lang:?} {text} {w}");
                        if lang == Lang::Zh && let Some([a,b]) = eta {
                            let exact = match (a,b) {
                                (0,_) => format!("家要没了！{b}秒"),
                                (_,0) => format!("偷家还剩{a}秒"),
                                _ if a < b => format!("偷家快了{}秒", b - a),
                                _ => format!("偷家慢了{}秒", a - b),
                            };
                            assert_eq!(text, &exact);
                        }
                        if eta.is_none() {
                            assert_eq!(text.as_str(), crate::lang::t("要互相开始送了").as_ref());
                            if lang == Lang::Zh {
                                assert_eq!(text.as_str(), "要互相开始送了");
                                assert_eq!(text.chars().count(), 7);
                            }
                            if width == MINI_MIN_W { println!("{lang:?} heavy {w:.1} / 192 DIP"); }
                        }
                        if width == MINI_MIN_W { widest = widest.max(w); }
                    }
                }
                assert_eq!(count, 1, "{:?}",texts(&p));
                if width == MINI_MIN_W && matches!(eta,None|Some([1,1200])) {
                    for scale in [MINI_MIN_SCALE, 1., 2.] {
                        let px = kit::offscreen::pixels(&p.scene, width, scale, false).unwrap();
                        assert_eq!(px.width, (width*scale).round() as u32);
                    }
                }
            }
            for ours in [true,false] {
                for level in 1..=3 {
                    let j = m.joint.as_mut().unwrap();
                    let p = if ours {0.61} else {0.39};
                    j.p=Some(p);
                    j.display_p=Some(p);
                    j.curve=vec![(301,301000,p,p)];
                    let f = j.important.as_mut().unwrap();
                    f.home = None;
                    f.slipped = Some(ours);
                    j.volatility=Some(crate::joint::Volatility { second:300, probability:0.7,level, first_alert:false });
                    let page=mini(&m,&v,&*measure);
                    let s = m.joint.as_ref().unwrap().volatility.as_ref().unwrap();
                    let word = crate::lang::t(if ours { "别浪了" } else { "对面在犯病机会来了" });
                    let grades = [s.said(), s.short(), ["易变·中","易变·高","易变·很高"][level as usize - 1]].map(crate::lang::t);
                    let mut spans = vec![];
                    for item in &page.scene.items {
                        if let Kind::Text { text, x, y, size, weight, align: Align::Left, .. } = &item.kind
                            && (text == word.as_ref() || grades.iter().any(|g| text == g.as_ref()))
                        {
                            assert_eq!((*size, *weight), (11.5, 700));
                            let end = x + measure.width(text, Style::face(Font::Ui), *size, *weight);
                            assert!(end <= width - 14.);
                            spans.push((text.as_str(), *x, *y, end));
                        }
                    }
                    assert_eq!(spans.len(), 2, "{width} {lang:?} {:?}", texts(&page));
                    assert_eq!(spans[1].0, word.as_ref());
                    if lang == Lang::Tw {
                        assert_eq!(spans[1].0, if ours { "別浪了" } else { "對面在犯病機會來了" });
                    }
                    assert_eq!(spans[0].2, spans[1].2);
                    assert!(spans[0].3 < spans[1].1);
                    if width == MINI_MIN_W && level == 3 {
                        println!("{lang:?} {word} with grade {:.1} / 192 DIP", spans[1].3 - spans[0].1 + 12.);
                        for scale in [MINI_MIN_SCALE, 1., 2.] {
                            let px = kit::offscreen::pixels(&page.scene, width, scale, false).unwrap();
                            assert_eq!(px.width, (width * scale).round() as u32);
                        }
                    }
                }
            }
        }
        println!("{lang:?} 220 DIP alert max {widest:.1} / 192");
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn font_prefs_default_compat_and_pen_tuning() {
    use crate::fonts::{FontEntry, FontFamily, FontSlot};

    let legacy: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.ui_font.as_str(), None);
    assert_eq!(legacy.ui_font_weight, UI_FONT_WEIGHT_DEFAULT);
    assert_eq!(legacy.ui_font_size, FONT_SIZE_DEFAULT);
    assert_eq!(legacy.num_font.as_str(), None);
    assert_eq!(legacy.font_weight, FONT_WEIGHT_DEFAULT);
    assert_eq!(legacy.font_size, FONT_SIZE_DEFAULT);
    assert!(!legacy.fonts_customized());

    assert_eq!(clamp_ui_font_weight(100), 300);
    assert_eq!(clamp_ui_font_weight(950), 800);
    assert_eq!(clamp_ui_font_weight(525), 525);
    assert_eq!(clamp_font_weight(100), 400);
    assert_eq!(clamp_font_weight(950), 800);
    assert_eq!(clamp_font_weight(537), 537);
    assert_eq!(clamp_font_weight(660), 660);
    assert_eq!(clamp_font_size(50), 85);
    assert_eq!(clamp_font_size(200), 125);
    assert_eq!(clamp_font_size(113), 113);

    let custom_prefs = Prefs {
        ui_font: FontFamily(crate::fonts::intern("Microsoft YaHei")),
        ui_font_weight: 520,
        ui_font_size: 108,
        num_font: FontFamily(crate::fonts::intern("Consolas")),
        font_weight: 537,
        font_size: 113,
        ..Default::default()
    };
    assert!(custom_prefs.fonts_customized());
    let json = serde_json::to_string(&custom_prefs).unwrap();
    let roundtrip: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip.ui_font.as_str(), Some("Microsoft YaHei"));
    assert_eq!(roundtrip.ui_font_weight, 520);
    assert_eq!(roundtrip.ui_font_size, 108);
    assert_eq!(roundtrip.num_font.as_str(), Some("Consolas"));
    assert_eq!(roundtrip.font_weight, 537);
    assert_eq!(roundtrip.font_size, 113);

    let v = View {
        tab: Tab::Settings,
        topic: Some(Topic::Display),
        size: (1060.0, PAGE_H),
        prefs: custom_prefs,
        ..view()
    };
    let mut pen = Pen::new(&v, &Flat);
    assert!((pen.tune_ui_size(15.0) - 16.2).abs() < 0.01);
    assert_eq!(pen.tune_ui_size(28.0), 28.0);
    assert!((pen.tune_size(15.0) - 16.95).abs() < 0.01);
    assert_eq!(pen.tune_size(28.0), 28.0);
    assert_eq!(pen.tune_size(66.0), 66.0);
    assert_eq!(pen.ui_weight(400), 520);
    assert_eq!(pen.num_weight(700), 537);
    assert_eq!(pen.num_weight(400), 300);

    // UI text uses UI font/weight/size; numbers use numeric font/weight/size independently.
    pen.text("俾斯麦", 10.0, 20.0, Align::Left, (14.0, 600, INK));
    pen.num_put("13.4w", 10.0, 40.0, Align::Left, (17.0, 700, INK));
    pen.put("58%", 10.0, 60.0, Align::Left, (16.0, 700, INK));
    let find = |needle: &str| {
        pen.items.iter().find_map(|i| match &i.kind {
            Kind::Text { text, font, size, weight, .. } if text == needle => Some((*font, *size, *weight)),
            _ => None,
        })
    };
    let ui_item = find("俾斯麦").unwrap();
    let num_item = find("13.4w").unwrap();
    let auto_num = find("58%").unwrap();
    assert!(matches!(ui_item.0, Font::Custom(s) if s.family == "Microsoft YaHei"));
    assert!((ui_item.1 - 14.0 * 1.08).abs() < 0.01);
    assert_eq!(ui_item.2, 720);
    assert!(matches!(num_item.0, Font::Custom(s) if s.family == "Consolas"));
    assert!((num_item.1 - 17.0 * 1.13).abs() < 0.01);
    assert_eq!(num_item.2, 537);
    assert!(matches!(auto_num.0, Font::Custom(s) if s.family == "Consolas"));
    assert!((auto_num.1 - 16.0 * 1.13).abs() < 0.01);
    assert_eq!(auto_num.2, 537);

    // Display settings page: all six controls + preview + picker modal render cleanly and translate in English.
    let list = [
        FontEntry { family: "Barlow", label: "Barlow".into() },
        FontEntry { family: "Consolas", label: "Consolas".into() },
    ];
    let d_list = Lists { font_list: &list, ..Lists::default() };
    let p_custom = super::page(&Model::default(), &d_list, &v, &Flat);
    for hit in [
        Hit::FontPick(FontSlot::Ui),
        Hit::UiFontWeight,
        Hit::UiFontSize,
        Hit::FontPick(FontSlot::Num),
        Hit::FontWeight,
        Hit::FontSize,
        Hit::FontReset,
    ] {
        assert!(p_custom.hits.iter().any(|h| h.1 == hit), "missing {hit:?}");
    }

    let p_default = super::page(&Model::default(), &d_list, &View { prefs: Prefs::default(), ..v }, &Flat);
    assert!(!p_default.hits.iter().any(|h| h.1 == Hit::FontReset));

    // Font picker modal renders and leaks no Chinese in English.
    for slot in [FontSlot::Ui, FontSlot::Num] {
        let v_en = View { font_pick: Some(slot), prefs: Prefs { lang: Lang::En, ..custom_prefs }, ..v };
        let p_en = super::page(&Model::default(), &d_list, &v_en, &Flat);
        assert!(p_en.hits.iter().any(|h| h.1 == Hit::FontChoose(None)));
        assert!(p_en.hits.iter().any(|h| h.1 == Hit::FontChoose(Some(0))));
        assert!(p_en.hits.iter().any(|h| h.1 == Hit::FontPickClose));
        for t in texts(&p_en) {
            if matches!(t, "简体中文" | "繁體中文" | "日本語") {
                continue;
            }
            assert!(!t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "English leaked Chinese: {t}");
        }
    }
    crate::lang::set(Lang::Zh);
}

#[test]
fn inter_num_vf_interpolates_continuously() {
    let weights = [400u16, 475, 550, 625, 700, 775, 800];
    let mut prev_buf: Option<Vec<u8>> = None;
    let mut prev_ink: Option<u64> = None;
    for w in weights {
        let scene = kit::scene::Scene::<Style> {
            height: 40.0,
            items: vec![
                Item {
                    id: ("bg", 0),
                    kind: Kind::Fill {
                        rect: Rect::new(0.0, 0.0, 180.0, 40.0),
                        radius: 0.0,
                        color: Color::hex(0xffffff, 1.0),
                    },
                },
                Item {
                    id: ("num", 0),
                    kind: Kind::Text {
                        text: "13.4w 71.9%".into(),
                        x: 10.0,
                        y: 20.0,
                        align: Align::Left,
                        font: Font::Num,
                        size: 17.0,
                        weight: w,
                        line_height: 0.0,
                        color: Color::hex(0x000000, 1.0),
                    },
                },
            ],
        };
        let buf = kit::offscreen::pixels(&scene, 180.0, 1.0, false).unwrap().rgba;
        let ink: u64 = buf.as_chunks::<4>().0.iter().map(|px| u64::from(255 - px[0])).sum();
        if let Some(pb) = prev_buf.as_ref() {
            assert_ne!(&buf, pb, "Font::Num weight {w} must render differently from previous weight");
        }
        if let Some(pi) = prev_ink {
            assert!(ink > pi, "Font::Num weight {w} ink ({ink}) must exceed previous weight ink ({pi})");
        }
        prev_buf = Some(buf);
        prev_ink = Some(ink);
    }
}

#[test]
fn local_game_ship_names_controls_exist_in_every_language_and_info_unfolds() {
    let on = Lists { local_names: crate::local_names::Ui { available: true, notice: "" }, ..Default::default() };
    for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
        let p = super::page(&Model::default(), &on, &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), prefs: Prefs { lang, ..Default::default() }, ..view() }, &Flat);
        assert!(p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::LocalNames)), "{lang:?} local names checkbox");
        assert!(p.hits.iter().any(|h| h.1 == Hit::LocalNamesRefresh), "{lang:?} force refresh");
        assert!(p.hits.iter().any(|h| h.1 == Hit::LocalNamesInfo), "{lang:?} info icon");
        assert!(p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::Zh)) == (lang != Lang::En), "{lang:?} original checkbox only outside English");
    }
    // Unavailable: checkbox is not clickable; the button and info icon still are.
    let off = Lists { local_names: crate::local_names::Ui { available: false, notice: "读取游戏翻译文件失败" }, ..Default::default() };
    let p = super::page(&Model::default(), &off, &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), ..view() }, &Flat);
    assert!(!p.hits.iter().any(|h| h.1 == Hit::Toggle(Toggle::LocalNames)));
    assert!(p.hits.iter().any(|h| h.1 == Hit::LocalNamesRefresh) && p.hits.iter().any(|h| h.1 == Hit::LocalNamesInfo));
    assert!(texts(&p).contains(&"读取游戏翻译文件失败"));
    // Info unfolded: explanation and notice are drawn.
    let p = super::page(&Model::default(), &off, &View { tab: Tab::Settings, topic: Some(Topic::Display), size: (840.0, 1500.0), local_names_info: true, ..view() }, &Flat);
    let all = texts(&p).join("");
    assert!(all.contains("勾选后显示游戏内船名"), "{all}");
    assert!(all.contains("强制更新解析"));
}
