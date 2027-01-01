//! "把每个字段做成一个组件,可以自由安排在单行的位置").
use super::*;
use serde_json::Value;
use std::marker::PhantomData;

/// A part of a row. `layout.json` has them from the outer edge to the centre, a column of figures as a list of two.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    /// 胜率贡献.
    Pull,
    /// 名牌: the ship and what `Card` adds to it, on the ground of his grade. Every row has one.
    Name,
    /// 评分, and this battle's damage once it runs.
    Middle,
    /// His name, and his marks, in a column of their own.
    Player,
    Tags,
    /// Line one and line two of a column; both none in a ranked battle, which has its own (`roster::Seat::ranked`).
    #[serde(untagged)]
    Figs([Option<Fig>; 2]),
}
/// The parts of a row, closed up.
pub type Row = [Option<Slot>; Slot::MOST];

impl Slot {
    /// The most columns of figures, and with one of each other part.
    pub const COLS: usize = 8;
    pub const MOST: usize = Self::COLS + 5;
    pub fn is_figs(&self) -> bool {
        matches!(self, Slot::Figs(_))
    }
    fn read(v: &Value) -> Option<Self> {
        match v.as_array() {
            Some(two) => Some(Slot::Figs(std::array::from_fn(|i| two.get(i).and_then(|f| Fig::deserialize(f).ok())))),
            None => Self::deserialize(v).ok(),
        }
    }
}

/// A row as saved; null, or anything that is no list, is none. What this version does not know, a part or a figure there
/// already and an empty column are left out, and a name is put in where there is none.
pub(super) fn some_row<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Row>, D::Error> {
    let saved = Value::deserialize(d)?;
    let Some(saved) = saved.as_array() else { return Ok(None) };
    let (mut row, mut seen): (Vec<Slot>, Vec<Fig>) = Default::default();
    for slot in saved.iter().filter_map(Slot::read) {
        let slot = match slot {
            Slot::Figs(figs) => Slot::Figs(figs.map(|f| {
                let f = f.filter(|f| !seen.contains(f));
                seen.extend(f);
                f
            })),
            part => part,
        };
        let full = slot.is_figs() && row.iter().filter(|s| s.is_figs()).count() == Slot::COLS;
        if !full && slot != Slot::Figs([None; 2]) && !row.contains(&slot) {
            row.push(slot);
        }
    }
    if !row.contains(&Slot::Name) {
        row.insert(usize::from(row.first() == Some(&Slot::Pull)), Slot::Name);
    }
    Ok(Some(std::array::from_fn(|i| row.get(i).copied())))
}

/// Some of a fixed list of names, a list of them in `layout.json`; one this version does not know is left out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set<T>(u128, PhantomData<T>);
pub trait Names {
    /// At most 128.
    const ALL: &'static [&'static str];
}
impl<T: Names> Set<T> {
    pub fn of(names: &[&str]) -> Self {
        Self(T::ALL.iter().enumerate().filter(|(_, n)| names.contains(n)).map(|(i, _)| 1 << i).sum(), PhantomData)
    }
    pub fn has(&self, name: &str) -> bool {
        T::ALL.iter().position(|n| *n == name).is_some_and(|i| self.0 >> i & 1 == 1)
    }
}
impl<T: Names> Default for Set<T> {
    fn default() -> Self {
        Self::of(&[])
    }
}
impl<T: Names> Serialize for Set<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(T::ALL.iter().filter(|n| self.has(n)))
    }
}
impl<'de, T: Names> Deserialize<'de> for Set<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = Value::deserialize(d)?;
        Ok(Self::of(&saved.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>()))
    }
}

/// What is drawn without its colours: a figure, the name's ground, the centre figure. 胜率贡献 and 分量 are one number, `Pull`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dyes;
impl Names for Dyes {
    /// The figures first, as `Fig::ALL` has them (`Fig::key`).
    const ALL: &'static [&'static str] = &[
        "ShipBattles", "ShipWin", "ShipSameDiv", "ShipDamage", "ShipFrags", "ShipSurvival", "Battles", "Win", "Xp", "Pr", "Damage", "Survival", "Solo",
        "SameDiv", "Karma", "Score", "Strength", "Pull", "Dealt", "LiveXp", "Spot", "Ratio", "Hp", "Name", "Middle",
    ];
}
impl Fig {
    /// Its name in `layout.json`.
    pub fn key(self) -> &'static str {
        Dyes::ALL[self as usize]
    }
}

/// What 名牌 says besides the ship (user, 2026-12-30: "战舰卡片的内容也可以选择"). `Pull` and `Div`, his own 分量 and his
/// division's, make a third line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Card;
impl Names for Card {
    const ALL: &'static [&'static str] = &["Tier", "Player", "Tags", "Pull", "Div"];
}
/// 名牌 until others are picked.
pub const CARD: [&str; 3] = ["Tier", "Player", "Tags"];

/// The figures of an opened player by the names they are drawn under, `{}` the days of 近N天; `Layout::hide` has those left
/// out, so one that is new is on show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cells;
impl Names for Cells {
    const ALL: &'static [&'static str] = &[
        "综合实力", "本局累计表现", "开局前六概率", "水平补正", "沉没影响", "剩余血量", "本局伤害", "实时估算", "战后估算", "按他平时", "按同船平均", "本局经验", "点亮伤害", "表现", "沉没时间", "同水平沉于", "同水平伤害", "同期沉没经验",
        "本船场次", "本船胜率", "本船场均", "本船单排", "本船双排", "本船三排", "近{}天本船场次", "近{}天本船胜率", "近{}天本船场均",
        "近{}天场次", "近{}天胜率", "近{}天场均", "近{}天PR", "近{}天单排", "近{}天单排场均",
        "总场次", "总胜率", "平均经验", "PR", "单排胜率", "双排胜率", "三排胜率", "人品",
        "本船排位", "加权胜率", "加权场均", "近{}天排位", "近{}天排位经验", "近{}天排位场均", "近{}天单野", "近{}天单野场均", "近{}天军团", "折算胜率", "折算PR", "折算裸经验", "最高联赛", "联赛场次", "联赛胜率", "排位场次", "排位胜率", "排位场均", "排位裸经验", "单野场次", "单野胜率", "单野场均", "单野裸经验", "历届排位",
    ];
}

impl Prefs {
    /// The parts of a row, before the battle or in it: as picked, else what a `layout.json` from before 2026-12-30 comes to.
    pub fn row(&self, live: bool) -> Vec<Slot> {
        if let Some(row) = self.row_live.filter(|_| live).or(self.row) {
            return row.into_iter().flatten().collect();
        }
        let six = self.shown(live);
        let cols = (0..3).map(|k| Slot::Figs([six[k], six[k + 3]])).filter(|s| *s != Slot::Figs([None; 2]));
        [Slot::Pull, Slot::Name].into_iter().chain(cols).chain([Slot::Middle]).collect()
    }
    /// The parts once the battle is settled (user, 2026-12-31: "开打前,开打后,结算后呢"); none until the user has made it,
    /// and then it is the battle's with what `roster::parts_now` changes.
    pub fn row_settled(&self) -> Option<Vec<Slot>> {
        self.row_after.map(|row| row.into_iter().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::shots::Approx;
    use super::super::tests::{fixture, play, with_combat, with_lineup, with_server_adjustments, Flat};
    use super::*;
    use crate::battle::{int, pct};
    use serde_json::{from_str, json, to_value};

    fn read(text: &str) -> Layout {
        from_str(text).unwrap()
    }
    /// A settled battle has a row of its own once the user makes one: as picked, 场次 and all; before that the battle's, with
    /// the base experience for 场次.
    #[test]
    fn a_settled_battle_has_a_row_of_its_own() {
        use super::super::roster::parts_now;
        let live = r#""row":["Pull","Name",["Pr",null],"Middle"],"row_live":["Pull","Name",["ShipBattles","Battles"],["Dealt","ShipBattles"],["ShipWin","Win"],"Middle"]"#;
        let (made, none) = (prefs(&format!(r#"{{{live},"row_after":["Name",["LiveXp",null],["Battles","ShipWin"],"Middle"]}}"#)), prefs(&format!("{{{live}}}")));
        assert_eq!(none.row_settled(), None);
        let xp = Slot::Figs([Some(Fig::LiveXp), None]);
        assert_eq!(parts_now(&none, true, true, false), [Slot::Pull, Slot::Name, Slot::Figs([Some(Fig::Dealt), None]), Slot::Figs([Some(Fig::ShipWin), Some(Fig::Win)]), xp, Slot::Middle]);
        assert_eq!(parts_now(&made, true, true, false), [Slot::Name, xp, Slot::Figs([Some(Fig::Battles), Some(Fig::ShipWin)]), Slot::Middle]);
        // not before it is settled, and a ranked one keeps columns of its own
        assert_eq!(parts_now(&made, true, false, false), parts_now(&none, true, false, false));
        assert_eq!(parts_now(&made, true, true, true).iter().filter(|s| s.is_figs()).count(), 3);
        // kept as saved, and a file without one stays without
        assert_eq!(to_value(made.layout()).unwrap()["row_after"], json!(["Name", ["LiveXp", null], ["Battles", "ShipWin"], "Middle", null, null, null, null, null, null, null, null, null]));
        assert!(to_value(none.layout()).unwrap().get("row_after").is_none());
    }
    fn prefs(text: &str) -> Prefs {
        let mut p = Prefs::default();
        p.set_layout(read(text));
        p
    }
    fn draw(m: &Model, prefs: Prefs, w: f32) -> Page {
        page(m, &Lists::default(), &View { tab: Tab::Roster, size: (w, 1500.0), scale: 1.0, prefs, ..Default::default() }, &Approx)
    }
    /// The texts of a row (`a0`, `e3` …): what, where and how large.
    fn row(p: &Page, id: &str) -> Vec<(String, f32, f32, f32, Color)> {
        let texts = p.scene.items.iter().filter(|i| i.id.0 == id);
        texts.filter_map(|i| if let Kind::Text { text, x, y, size, color, .. } | Kind::Styled { text, x, y, size, color, .. } = &i.kind { Some((text.clone(), *x, *y, *size, *color)) } else { None }).collect()
    }
    fn says(p: &Page, id: &str, text: &str) -> bool {
        row(p, id).iter().any(|t| t.0 == text)
    }
    fn height(p: &Page, id: usize) -> f32 {
        p.hits.iter().find(|h| h.1 == Hit::Player(false, id)).unwrap().0.h
    }
    const LINE: &str = r#"{"one":true,"row":["Pull","Name","Player",["Battles",null],["Win","Xp"],[null,"Pr"],"Middle"]}"#;
    const BIG: &str = r#"{"row":["Name",["ShipBattles",null],["ShipWin",null],["ShipDamage",null],"Middle"],"card":["Tier","Player","Tags","Pull","Div"]}"#;

    #[test]
    fn a_row_is_read_tidied_and_written_back() {
        // as the page writes it
        let text = json!(["Pull", "Name", ["Battles", "ShipBattles"], [null, "Win"], "Player", "Tags", "Middle"]);
        let l = read(&json!({ "row": text, "plain": ["Win", "Name"], "card": ["Player", "Div"], "hide": ["PR", "近{}天PR"], "one": true }).to_string());
        let kept = to_value(l).unwrap();
        assert_eq!((&kept["row"].as_array().unwrap()[..7], &kept["plain"], &kept["card"]), (&text.as_array().unwrap()[..], &json!(["Win", "Name"]), &json!(["Player", "Div"])));
        assert_eq!(from_str::<Layout>(&kept.to_string()).unwrap(), l, "the empty places after the last part cost nothing");
        assert!(kept.get("row_live").is_none() && l.one);
        assert_eq!(kept["hide"], json!(["近{}天PR", "PR"]));
        // what is unknown, there twice or empty is left out, and the name is put in
        let slots = |v: Value| read(&json!({ "row": v }).to_string()).row.map(|r| r.into_iter().flatten().collect::<Vec<_>>());
        let figs = |a, b| Slot::Figs([a, b]);
        assert_eq!(slots(json!(["Pull", "Clan", ["Win", "Recent7"], ["Win", null], ["Pr", "Win"], [], 3, "Middle", "Middle"])).unwrap(), [Slot::Pull, Slot::Name, figs(Some(Fig::Win), None), figs(Some(Fig::Pr), None), Slot::Middle]);
        assert_eq!(slots(json!([])).unwrap(), [Slot::Name]);
        assert_eq!((slots(json!(null)), slots(json!("Pull"))), (None, None));
        let all: Vec<_> = Fig::ALL.iter().map(|f| json!([f, null])).chain([json!("Pull"), json!("Middle"), json!("Player"), json!("Tags")]).collect();
        let most = slots(json!(all)).unwrap();
        assert_eq!((most.len(), most.iter().filter(|s| s.is_figs()).count()), (Slot::MOST, Slot::COLS));
        // neither reads more than it knows
        let odd = read(r#"{"plain":["Win","Glow"],"card":3,"row":{},"hide":["当前交火"]}"#);
        assert!(odd.hide == Set::default() && odd.plain == Set::of(&["Win"]) && odd.card == Set::default() && odd.row.is_none());
        // a layout.json from before has 名牌 as it was
        assert_eq!((read("{}").card, read("{}").plain, read("{}").one), (Set::of(&CARD), Set::default(), false));
    }

    #[test]
    fn every_figure_goes_by_its_name_in_the_file() {
        for (i, f) in Fig::ALL.into_iter().enumerate() {
            assert_eq!((f as usize, json!(f.key())), (i, to_value(f).unwrap()));
        }
        assert!(Dyes::ALL.len() <= 64 && Dyes::ALL.len() == Fig::ALL.len() + 2);
    }

    /// The page has the same figures under the same names, the same first preset, and 名牌 of the same parts.
    #[test]
    fn the_page_offers_what_the_window_draws() {
        const PAGE: &str = include_str!("../../../radar-cli/src/layout.html");
        let between = |from: &str, to: &str| PAGE.split_once(from).unwrap().1.split_once(to).unwrap().0;
        let first = |list: &'static str| list.split("['").skip(1).map(|l| l.split('\'').next().unwrap()).collect::<Vec<_>>();
        let fields = between("const FIELDS = [", "].map(");
        assert_eq!(first(fields), Fig::ALL.map(Fig::key));
        for f in Fig::ALL {
            assert!(fields.contains(&format!("['{}', '{}', '{}', ", f.key(), f.name(), f.long())), "{f:?}");
        }
        assert_eq!(first(between("const CARD = [", "];")), Card::ALL);
        let quoted = |line: &'static str| line.split('\'').skip(1).step_by(2).collect::<Vec<_>>();
        let cells: Vec<_> = between("const CELLS = [", "\n];").lines().filter(|l| !l.is_empty()).map(quoted).collect();
        assert_eq!(cells.iter().flat_map(|l| &l[1..]).copied().collect::<Vec<_>>(), Cells::ALL, "each line has its title first");
        assert!(Cells::ALL.len() <= 128);
        // and in the window's own words
        for name in Cells::ALL {
            for (at, lang) in [Lang::Tw, Lang::En, Lang::Ja].into_iter().enumerate() {
                crate::lang::set(lang);
                let word = PAGE.split_once(&format!("\n  '{name}': [")).map_or(*name, |l| quoted(l.1.lines().next().unwrap().strip_suffix("],").unwrap())[at]);
                assert_eq!(word.replace("{}", "30"), crate::lang::t(&name.replace("{}", "30")), "{name} {lang:?}");
            }
        }
        crate::lang::set(Lang::Zh);
        let row = |layout: &str| to_value(prefs(layout).row(false)).unwrap().to_string().replace('"', "'").replace(',', ", ");
        let account = r#"{"figs":["Battles","Win","Pr","ShipBattles","ShipWin","ShipDamage"]}"#;
        assert_eq!(Prefs::default().row(false), prefs(account).row(false));
        assert!(PAGE.contains(&format!("account: {}", row(account))) && PAGE.contains(&format!("ship: {}", row("{}"))));
    }

    /// The row an older file comes to is the one the page writes for it: the same picture, before the battle and in it.
    #[test]
    fn an_older_file_and_its_row_draw_the_same() {
        let old = r#"{"figs":["ShipBattles","ShipWin","ShipDamage","Battles","Win","Xp"],"figs_live":["Dealt","Hp","Pr","ShipWin","Win",null]}"#;
        let new = r#"{"figs":[],"row":["Pull","Name",["ShipBattles","Battles"],["ShipWin","Win"],["ShipDamage","Xp"],"Middle"],
            "row_live":["Pull","Name",["Dealt","ShipWin"],["Hp","Win"],["Pr",null],"Middle"]}"#;
        let before = Model { battle: Some(fixture()), ..Default::default() };
        let mut live = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut live);
        for m in [&before, &live] {
            let [old, new] = [old, new].map(|l| draw(m, prefs(l), 1060.0));
            assert!(old.scene == new.scene && old.hits == new.hits);
        }
        // picked for before the battle only, it is the battle's too
        let one = prefs(r#"{"row":["Name",["Pr",null]]}"#);
        assert_eq!(one.row(true), one.row(false));
        assert_eq!(one.row(true), [Slot::Name, Slot::Figs([Some(Fig::Pr), None])]);
    }

    #[test]
    fn one_line_for_everyone_says_the_first_figure_of_each_column() {
        let m = Model { battle: Some(fixture()), ..Default::default() };
        let p = draw(&m, prefs(LINE), 1400.0);
        let b = m.battle.as_ref().unwrap();
        assert!((0..b.allies.players.len()).all(|i| height(&p, i) == 26.0));
        let (i, him) = b.allies.players.iter().enumerate().find(|(_, p)| p.overall.is_some()).unwrap();
        let (o, id) = (him.overall.as_ref().unwrap(), format!("a{i}"));
        let wr = pct(Some(o.win_rate), 1);
        assert!(says(&p, &id, &int(Some(o.battles))) && says(&p, &id, &wr), "{:?}", row(&p, &id));
        assert!(!says(&p, &id, &int(o.pr)), "a column whose first place is empty says nothing");
        assert!(row(&p, &id).iter().any(|t| him.shown_name().starts_with(t.0.trim_end_matches('…')) && t.0.len() > 2), "{:?}", row(&p, &id));
        // the heads: one name to a column, and a click on it sorts
        let heads: Vec<_> = p.hits.iter().filter_map(|h| if let Hit::Order(by) = h.1 { Some(by) } else { None }).collect();
        assert!(heads.contains(&SortBy::Fig(Fig::Win)) && !heads.contains(&SortBy::Fig(Fig::Xp)) && !heads.contains(&SortBy::Fig(Fig::Pr)));
        // sorted by what is not on show: the game's order
        let sorted = Prefs { sort: Some((SortBy::Fig(Fig::Xp), true)), ..prefs(LINE) };
        assert_eq!(draw(&m, sorted, 1400.0).hits, p.hits);
        // 关键人双行: both kinds in one team, their columns in line
        let mixed = draw(&m, prefs(r#"{"ape":false}"#), 1060.0);
        let heights: Vec<f32> = (0..b.allies.players.len()).map(|i| height(&mixed, i)).collect();
        assert!(heights.contains(&26.0) && heights.contains(&46.0), "{heights:?}");
        let ends = |h: f32| -> Vec<f32> {
            let i = (0..heights.len()).find(|&i| heights[i] == h && b.allies.players[i].ship_stats.as_ref().is_some_and(|s| s.battles > 0.0)).unwrap();
            let battles = int(b.allies.players[i].ship_stats.as_ref().map(|s| s.battles));
            row(&mixed, &format!("a{i}")).iter().filter(|t| t.0 == battles).map(|t| t.1).collect()
        };
        assert_eq!(ends(26.0)[0], ends(46.0)[0]);
    }

    #[test]
    fn large_numbers_are_all_alike_and_a_hundred_percent_shrinks_alone() {
        let mut b = fixture();
        for (i, p) in b.allies.players.iter_mut().chain(&mut b.enemies.players).enumerate() {
            let Some(s) = &mut p.ship_stats else { continue };
            (s.battles, s.win_rate, s.avg_damage) = (100.0 + i as f64, Some(if i == 1 { 100.0 } else { 50.0 + i as f64 / 10.0 }), Some(90_000.0 + i as f64));
        }
        let m = Model { battle: Some(b), ..Default::default() };
        let sizes = |w: f32| -> (Vec<f32>, f32) {
            let p = draw(&m, prefs(BIG), w);
            let all: Vec<_> = (0..12).flat_map(|i| [row(&p, &format!("a{i}")), row(&p, &format!("e{i}"))].concat()).filter(|t| t.0.ends_with('%')).collect();
            (all.iter().filter(|t| t.0 != "100.0%").map(|t| t.3).collect(), all.iter().find(|t| t.0 == "100.0%").unwrap().3)
        };
        let (others, hundred) = sizes(1060.0);
        assert!(others.len() > 6 && others.iter().all(|s| *s == others[0]) && others[0] > 14.0 && hundred < others[0], "{others:?} {hundred}");
        // the wider the window, the larger, up to 20
        let (wide, _) = sizes(1920.0);
        assert_eq!(wide[0], 20.0);
    }

    #[test]
    fn a_colour_switched_off_is_plain_ink_and_what_marks_a_state_stays() {
        let m = with_combat();
        let b = m.battle.as_ref().unwrap();
        let grounds = |p: &Page| p.scene.items.iter().filter(|i| i.id.0.starts_with(['a', 'e'])).filter(|i| matches!(i.kind, Kind::Fill { rect, .. } if rect.w == 130.0)).count();
        let slots = |p: &Page| p.scene.items.iter().filter(|i| i.id.0.starts_with(['a', 'e'])).filter(|i| matches!(i.kind, Kind::Fill { rect, .. } if rect.w == 40.0)).count();
        let on = draw(&m, prefs("{}"), 1060.0);
        let off = draw(&m, prefs(r#"{"plain":["Name","Pull","Win","ShipWin","ShipDamage","Pr","Middle"]}"#), 1060.0);
        assert!(grounds(&on) > 0 && grounds(&off) == 0, "{} {}", grounds(&on), grounds(&off));
        assert!(slots(&on) >= slots(&off));
        for i in 0..b.allies.players.len() {
            let texts = |p: &Page| row(p, &format!("a{i}")).into_iter().map(|t| (t.0, t.1)).collect::<Vec<_>>();
            assert_eq!(texts(&on), texts(&off), "the colours alone change");
        }
        // one figure at a time
        let win = draw(&m, prefs(r#"{"plain":["Win"]}"#), 1060.0);
        let hues = |p: &Page, tail: char| -> std::collections::HashSet<String> {
            (0..12).flat_map(|i| row(p, &format!("a{i}"))).filter(|t| t.0.ends_with(tail)).map(|t| format!("{:?}", t.4)).collect()
        };
        assert!(hues(&win, '%').len() <= hues(&on, '%').len());
    }

    #[test]
    fn the_name_says_what_was_picked_for_it() {
        let mut m = with_combat();
        let i = m.battle.as_ref().unwrap().allies.players.iter().position(|p| p.status == "ready").unwrap();
        m.frame.as_mut().unwrap().pulls = vec![radar_core::live::divisions::PlayerPull { account: i as i64 + 1, points: 2.5 }];
        let b = m.battle.as_ref().unwrap();
        let (him, id) = (&b.allies.players[i], format!("a{i}"));
        let name = him.shown_name().chars().take(3).collect::<String>();
        let has = |p: &Page, text: &str| row(p, &id).iter().any(|t| t.0.starts_with(text));
        let card = |parts: &str| draw(&m, prefs(&format!(r#"{{"card":{parts}}}"#)), 1060.0);
        let (whole, bare) = (card(r#"["Tier","Player","Tags"]"#), card("[]"));
        assert!(has(&whole, &name) && !has(&bare, &name));
        let ship = |p: &Page| row(p, &id).into_iter().find(|t| him.ship_name(true).starts_with(t.0.trim_end_matches('…')) && !t.0.is_empty()).unwrap();
        // alone it stands in the middle, further out and with more room
        assert!(ship(&bare).2 > ship(&whole).2 && ship(&bare).1 < ship(&whole).1);
        // his 分量 makes a third line, and all of them get smaller
        let three = card(r#"["Tier","Player","Tags","Pull"]"#);
        assert!(ship(&three).3 < ship(&whole).3 && row(&three, &id).len() == row(&whole, &id).len() + 1 && says(&three, &id, "+2.5"));
        assert_eq!(height(&three, i), 46.0);
        // one line has room for the ship only
        let one = draw(&m, prefs(r#"{"one":true,"card":["Tier","Player","Tags","Pull","Div"]}"#), 1060.0);
        assert!(!has(&one, &name) && ship(&one).3 == 15.0);
    }

    /// Without room the outermost figures go first, whatever stands before them; the name, 胜率贡献 and the centre stay.
    #[test]
    fn a_narrow_window_gives_up_the_outermost_figures_first() {
        let m = Model { battle: Some(fixture()), ..Default::default() };
        let wide = r#"{"row":["Player",["Karma",null],"Name","Pull",["Battles",null],["Win",null],["Pr",null],["Xp",null],"Middle"]}"#;
        let heads = |w: f32| -> Vec<SortBy> {
            let p = draw(&m, prefs(wide), w);
            let half = p.hits.iter().filter_map(|h| if let Hit::Order(by) = h.1 { Some(by) } else { None }).collect::<Vec<_>>();
            half[..half.len() / 2].to_vec()
        };
        let all = [SortBy::Fig(Fig::Karma), SortBy::Pull, SortBy::Fig(Fig::Battles), SortBy::Fig(Fig::Win), SortBy::Fig(Fig::Pr), SortBy::Fig(Fig::Xp), SortBy::Centre];
        assert_eq!(heads(1920.0), all);
        let mut last = all.len();
        // below that the teams stand one over the other, each with the whole pane
        for w in (830..1920).step_by(10).rev() {
            let now = heads(w as f32);
            if now.is_empty() {
                continue; // no figure left, no heads
            }
            let figs = |v: &[SortBy]| v.iter().copied().filter(|b| matches!(b, SortBy::Fig(_))).collect::<Vec<_>>();
            assert!(figs(&all).ends_with(&figs(&now)) && now.contains(&SortBy::Pull) && now.contains(&SortBy::Centre), "{w}: {now:?}");
            assert!(now.len() <= last, "{w}");
            last = now.len();
        }
        assert!(last < 4);
    }

    /// A ranked battle keeps its own three columns, where the picked figures are.
    #[test]
    fn a_ranked_battle_moves_its_figures_with_the_row() {
        let m = Model { battle: Some(super::super::shots::ranked()), ..Default::default() };
        let x = |p: &Page, text: &str| row(p, "a0").iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text}: {:?}", row(p, "a0"))).1;
        let p = draw(&m, prefs(r#"{"row":["Pull",["Win","Pr"],["Karma",null],"Name","Middle"]}"#), 1060.0);
        let b = m.battle.as_ref().unwrap();
        let s = b.allies.players[0].ranked.as_ref().unwrap();
        let battles = int(s.ship.map(|s| s.rank_battles));
        let ship = row(&p, "a0").iter().find(|t| b.allies.players[0].ship_name(true).starts_with(t.0.trim_end_matches('…'))).unwrap().1;
        assert!(x(&p, &battles) < ship, "outside the name, as picked");
        assert!(x(&draw(&m, Prefs::default(), 1060.0), &battles) > ship);
        assert!(p.tips.iter().any(|t| t.1 == "ranked_row"));
        // none picked, none shown
        let none = draw(&m, prefs(r#"{"row":["Pull","Name","Middle"]}"#), 1060.0);
        assert!(none.tips.iter().all(|t| t.1 != "ranked_row" && t.1 != "ranked_head"));
    }

    /// 玩家详情: what is unticked goes with its room, all else stays as it was, and a section left empty goes too.
    #[test]
    fn an_unticked_cell_leaves_no_hole() {
        let window = |days, games| json!({ "days": days, "pr": 1500.0, "pvp": { "battles": games, "win_rate": 60.0, "avg_damage": 65000.0 },
            "solo": { "battles": 6.0, "win_rate": 50.0, "avg_damage": 60000.0 }, "club": { "battles": 9.0, "win_rate": 55.0 },
            "rank": { "battles": 8.0, "win_rate": 62.5, "avg_damage": 72000.0, "avg_xp": 1450.0 } });
        let mut ranked = super::super::shots::ranked();
        let him = &mut ranked.allies.players[0];
        let ship = json!({ him.ship.id.clone(): { "battles": 4.0, "win_rate": 75.0, "avg_damage": 80000.0, "pr": 1700.0 } });
        him.recent = serde_json::from_value(json!({ "days": 7, "battles": 10.0, "win_rate": 60.0, "avg_damage": 65000.0, "week": window(7, 10.0), "month": window(30, 40.0), "ships": ship })).unwrap();
        let in_mode = |mode: &str| Model { battle: Some(Battle { mode: mode.into(), ..ranked.clone() }), ..Default::default() };
        let open = |m: &Model, hide: &[&str]| {
            let v = View { tab: Tab::Roster, size: (1060.0, 3000.0), scale: 1.0, sections: u8::MAX, prefs: Prefs { hide: Set::of(hide), ..Default::default() }, ..Default::default() };
            let (shut, p) = [None, Some((false, 0))].map(|open| page(m, &Lists::default(), &View { open, ..v }, &Approx)).into();
            let said: Vec<String> = row(&p, "a0").into_iter().skip(row(&shut, "a0").len()).map(|t| t.0).collect();
            let next = |p: &Page| p.hits.iter().find(|h| h.1 == Hit::Player(false, 1)).unwrap().0.y;
            (said, next(&p) - next(&shut))
        };
        // as `Cells` has it: 近7天场次 is 近{}天场次
        let cell = |said: &str| Cells::ALL.iter().position(|n| said == *n || ["7", "30"].iter().any(|d| n.contains("{}") && said == n.replace("{}", d)));
        // in a battle, blamed for sinking early; the same hidden; and the battle settled
        let mut live = with_lineup();
        let now = json!({ "account": 1, "damage": 9000.0, "due": 60000.0, "ratio": 0.15, "band": 0, "sunk": 300.0, "blame": [400.0, 60000.0] });
        live.did = vec![serde_json::from_value(now.clone()).unwrap()];
        live.joint.as_mut().unwrap().damage_est = vec![(1, 50_000)];
        let mut hidden = with_lineup();
        hidden.did = live.did.clone();
        hidden.battle.as_mut().unwrap().allies.players[0].status = "hidden".into();
        let mut over = with_combat();
        over.ended = true;
        over.did = live.did.clone();
        (over.did[0].xp, over.did[0].usual_xp, over.did[0].spot) = (Some(331.0), Some(620.0), Some(2000.0));
        over.joint.as_mut().unwrap().damage_final = serde_json::from_value(json!([{ "account": 1, "decided_guarded": 55000.0 }])).unwrap();
        let mut met = vec![];
        for m in [live, hidden, over, with_server_adjustments(), in_mode("pvp"), in_mode("ranked"), in_mode("clan")] {
            let (all, high) = open(&m, &[]);
            let there: Vec<usize> = all.iter().filter_map(|t| cell(t)).collect();
            for (i, name) in Cells::ALL.iter().enumerate().filter(|(i, _)| there.contains(i)) {
                let (said, h) = open(&m, &[name]);
                assert_eq!(said.iter().filter_map(|t| cell(t)).collect::<Vec<_>>(), there.iter().copied().filter(|c| *c != i).collect::<Vec<_>>(), "{name}");
                assert!(h <= high && said.len() < all.len(), "{name}");
            }
            // three to a line: a line's worth gone, the panel is a line lower
            let (_, h) = open(&m, &["总场次", "总胜率", "平均经验"]);
            assert_eq!(high - h, 44.0);
            let (none, h) = open(&m, Cells::ALL);
            assert!(h < 100.0 && !none.iter().any(|t| cell(t).is_some() || ["本局", "本船", "近期表现", "账号生涯"].contains(&t.as_str())), "{none:?}");
            met.extend(there);
        }
        let unmet: Vec<_> = Cells::ALL.iter().enumerate().filter(|(i, _)| !met.contains(i)).map(|c| *c.1).collect();
        assert_eq!(unmet, [""; 0]);
        // 「近7天 无数据」 speaks for all of 近期表现, and is there as long as anything of it is
        let blank = Model { battle: Some(fixture()), ..Default::default() };
        let recent: Vec<_> = Cells::ALL.iter().copied().filter(|n| n.starts_with("近{}天") && !n.contains("本船")).collect();
        let says = |hide: &[&str]| open(&blank, hide).0.iter().any(|t| t == "近7天");
        assert!(says(&[]) && says(&recent[1..]) && !says(&recent));
    }

    /// No two texts of a row on top of each other, in the presets and at their least width, in every language.
    #[test]
    fn nothing_in_a_row_runs_into_the_next_part() {
        let full = r#"{"row":["Pull","Name","Player","Tags",["Battles","ShipBattles"],["Win","ShipWin"],["Pr",null],["Strength","ShipDamage"],["ShipFrags","ShipSurvival"],["Damage","Survival"],"Middle"]}"#;
        // 海猴式 (and settled), 实战 (its battle's row), 同排优先, 极简
        let presets = [
            r#"[["Battles","Win"],["ShipBattles","ShipWin"],["ShipDamage",null]]"#, r#"[["Battles","Win"],["ShipBattles","ShipWin"],["LiveXp",null]]"#,
            r#"[["Hp","Spot"],["Ratio","ShipWin"],["ShipDamage","Win"]]"#, r#"[["ShipBattles","Battles"],["ShipSameDiv","SameDiv"],["ShipDamage","Pr"]]"#, r#"[["ShipWin","Win"]]"#,
        ].map(|cols| format!(r#"{{"row":["Pull","Name",{},"Middle"]}}"#, &cols[1..cols.len() - 1]));
        let presets = presets.iter().map(|l| (l.as_str(), 1060.0));
        let mut live = with_combat();
        live.ended = false;
        for m in [&Model { battle: Some(fixture()), ..Default::default() }, &live] {
            for (layout, w) in presets.clone().chain([("{}", 1060.0), (LINE, 1200.0), (BIG, 1060.0), (full, 1900.0), (r#"{"ape":false}"#, 1060.0), (r#"{"group":false}"#, 1060.0)]) {
                for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
                    let p = draw(m, Prefs { lang, ..prefs(layout) }, w);
                    for id in (0..12).flat_map(|i| [format!("a{i}"), format!("e{i}")]) {
                        let boxes: Vec<_> = p.scene.items.iter().filter(|i| i.id.0 == id).filter_map(|i| {
                            let (Kind::Text { text, x, y, size, weight, align, .. } | Kind::Styled { text, x, y, size, weight, align, .. }) = &i.kind else { return None };
                            let wide = Approx.width(text, Style::face(Font::Ui), *size, *weight);
                            let left = match align { Align::Left => *x, Align::Center => x - wide / 2.0, Align::Right => x - wide };
                            // the letters, not the space over them; a division's number floats on the corner of 名牌
                            (!text.is_empty() && *size != 11.0 || text.chars().count() > 1).then(|| (text, left, left + wide, y - size * 0.7, *y))
                        }).collect();
                        for (n, a) in boxes.iter().enumerate() {
                            for b in &boxes[n + 1..] {
                                let over = (a.2.min(b.2) - a.1.max(b.1), a.4.min(b.4) - a.3.max(b.3));
                                assert!(over.0 <= 1.0 || over.1 <= 1.0, "{lang:?} {layout} {id}: {a:?} on {b:?}");
                            }
                        }
                    }
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    /// 海猴式 at the width of a new window: 单船场均 does not run on from 船胜率 before it, nor, settled, their 裸经验 from
    /// the damage at the centre.
    #[test]
    fn a_large_figure_keeps_off_the_one_before_it() {
        let mut b = fixture();
        b.allies.players[0].ship_stats.as_mut().unwrap().avg_damage = Some(157_000.0);
        let account = b.enemies.players[0].account_id.as_ref().unwrap().parse().unwrap();
        let ape = |third: &str| prefs(&format!(r#"{{"row":["Pull","Name",["Battles","Win"],["ShipBattles","ShipWin"],["{third}",null],"Middle"]}}"#));
        let gap = |m: &Model, third: &str, id: &str, text: &str| {
            let p = draw(m, ape(third), 1060.0);
            let texts: Vec<_> = p.scene.items.iter().filter(|i| i.id.0 == id).filter_map(|i| match &i.kind {
                Kind::Text { text, x, size, weight, align: Align::Right, .. } => Some((text.clone(), x - Approx.width(text, Style::face(Font::Ui), *size, *weight), *x)),
                _ => None,
            }).collect();
            let large = texts.iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text}: {texts:?}"));
            large.1 - texts.iter().filter(|t| t.2 < large.2 - 1.0).map(|t| t.2).fold(0.0, f32::max)
        };
        let mut m = Model { battle: Some(b), ..Default::default() };
        let first = gap(&m, "ShipDamage", "a0", "15.7w");
        m.did = vec![PlayerNow { account, damage: 84_000.0, exact: true, xp: Some(2100.0), ..Default::default() }];
        let settled = gap(&m, "LiveXp", "e0", "2,100");
        assert!(first >= 6.0 && settled >= 3.5, "{first} {settled}");
    }

    /// 海猴式: before, during and after a battle the centre is of one size with the figure beside it, at any width (user,
    /// 2026-12-31: "单列的数字大小保持一致吧，不要突出伤害了").
    #[test]
    fn figures_alone_in_their_columns_are_of_one_size() {
        let mut b = fixture();
        for p in b.allies.players.iter_mut().chain(&mut b.enemies.players) {
            if let Some(s) = &mut p.ship_stats { s.avg_damage = Some(157_000.0); }
            (p.score, p.estimate) = (Some(1784.0), None);
        }
        let ids: Vec<i64> = b.everyone().filter_map(|p| p.account_id.as_ref()?.parse().ok()).collect();
        let before = Model { battle: Some(b.clone()), ..Default::default() };
        let did = |xp| ids.iter().map(|&account| PlayerNow { account, damage: 84_000.0, exact: true, xp, ..Default::default() }).collect();
        let live = Model { battle: Some(b.clone()), did: did(None), ..Default::default() };
        let after = Model { battle: Some(b), did: did(Some(2100.0)), ..Default::default() };
        let ape = |third: &str| prefs(&format!(r#"{{"score":"ship","row":["Pull","Name",["Battles","Win"],["ShipBattles","ShipWin"],["{third}",null],"Middle"]}}"#));
        for w in [1060.0, 1126.0, 1400.0, 1920.0] {
            for (m, third, two) in [(&before, "ShipDamage", ["15.7w", "1,784"]), (&live, "ShipDamage", ["15.7w", "8.4w"]), (&after, "LiveXp", ["2,100", "8.4w"])] {
                let p = draw(m, ape(third), w);
                let seen: Vec<_> = p.scene.items.iter().filter(|i| i.id.0.starts_with(['a', 'e'])).filter_map(|i| match &i.kind {
                    Kind::Text { text, size, weight, .. } if two.contains(&text.as_str()) => Some((text.clone(), *size, *weight)),
                    _ => None,
                }).collect();
                assert!(two.iter().all(|t| seen.iter().any(|s| s.0 == *t)), "{w} {third}: {seen:?}");
                assert!(seen.iter().all(|s| (s.1, s.2) == (seen[0].1, 500)), "{w} {third}: {seen:?}");
            }
        }
    }

    /// Everything a row takes is measured with whole numbers: the page counts the same (layout.html `needs`).
    #[test]
    fn a_window_as_wide_as_a_row_needs_shows_all_of_it() {
        let m = Model { battle: Some(fixture()), ..Default::default() };
        // 海猴式 settled takes all of a new window
        let ape = r#"{"row":["Pull","Name",["Battles","Win"],["ShipBattles","ShipWin"],["LiveXp",null],"Middle"]}"#;
        for (layout, least) in [("{}", 1044.0), (BIG, 956.0), (ape, 1060.0)] {
            let columns = |w: f32| page(&m, &Lists::default(), &View { tab: Tab::Roster, size: (w, 1500.0), scale: 1.0, prefs: prefs(layout), ..Default::default() }, &Flat).hits.iter().filter(|h| matches!(h.1, Hit::Order(SortBy::Fig(_)))).count();
            assert!(columns(least) > columns(least - 1.0), "{layout}: {} at {least}, {} below it", columns(least), columns(least - 1.0));
            assert_eq!(columns(least), columns(1920.0), "{layout}");
        }
    }
}
