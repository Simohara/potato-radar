use super::*;

const ANSWER: &str = r#"{
  "summary": {
    "periods": { "today": null, "3d": null, "7d": {
      "battles": 3, "wins": 2, "win": 66.66666, "pr": 1600.4, "damage": 117781.19, "xp": 1000, "xpw": 1400, "dr": 1.2, "fr": 1.0,
      "kills": 1.1923, "survive": 50, "hit": 40.5, "kd": 2.0, "from": "2026-12-10T20:00:00", "to": "2026-12-12T02:55:30",
      "div": { "1": { "battles": 3, "wins": 2, "win": 66.6, "pr": 1600, "damage": 1, "xp": 1, "xpw": 1, "dr": 1, "fr": 1, "kills": 1, "survive": 1, "hit": 1 } },
      "ships": [ { "ship": "3552524080", "battles": 2, "wins": 2, "win": 100, "pr": 3527, "damage": 2e5, "xp": 1, "xpw": 1, "dr": 2, "fr": 2, "kills": 2, "survive": 100, "hit": 50 },
                 { "ship": "999", "battles": 1, "wins": 0, "win": 0, "pr": null, "damage": 5e4, "xp": 1, "xpw": 1, "dr": null, "fr": null, "kills": 0, "survive": 0, "hit": null } ],
      "weapons": { "main": 3 }, "kills_total": 3, "lean": null, "wo_n": 2, "verdict": "good", "rows": [] } },
    "days": {
      "2026-12-10": { "battles": 1, "wins": 0, "win": 0, "pr": null, "damage": 5e4, "xp": 1, "xpw": 1, "dr": null, "fr": null, "kills": 0, "survive": 0, "hit": null,
        "kd": null, "from": "2026-12-10T20:00:00", "to": "2026-12-10T20:00:00", "div": {}, "ships": [], "weapons": {}, "kills_total": 0,
        "lean": null, "wo_n": 0, "verdict": "few",
        "rows": [ { "id": "a", "ship": "999", "t": "20:00", "win": 0, "map": "16_OC_bees_to_honey", "damage": 50000, "kills": 0, "rank": 9, "wo": null, "with": null,
                    "margin": null, "p5": null, "pmin": null, "pmax": null, "v": "fed", "div": 1, "alive": false, "life": 400 } ] },
      "2026-12-11": { "battles": 2, "wins": 2, "win": 100, "pr": 3527, "damage": 2e5, "xp": 1, "xpw": 1, "dr": 2, "fr": 2, "kills": 2, "survive": 100, "hit": 50,
        "kd": null, "from": "2026-12-11T21:00:00", "to": "2026-12-12T02:55:30", "div": {}, "ships": [], "weapons": {}, "kills_total": 4,
        "lean": { "n": 2, "punish": 15.68, "carry": 11.52, "spread": 0.5215, "bias": -0.1529, "net": -0.0797, "cell": null,
                  "expected": 0.96, "wins": 2, "sd": 0.6033 },
        "wo_n": 2, "verdict": "great",
        "rows": [ { "id": "b", "ship": "3552524080", "t": "21:00", "win": 1, "map": "x", "damage": 141177, "kills": 2, "rank": 1, "wo": 0.22, "with": 0.3,
                    "margin": 0.38, "p5": 0.61, "pmin": 0.2, "pmax": 0.9, "v": "hard_carry", "div": 2, "alive": true, "life": 1200,
                    "day": "2026-12-11", "team_n": 12, "duration": 1140, "left": [6, 0], "lost7": [1, 2], "hits": 50, "shots": 120, "xp": 1600, "xpw": 2400, "dr": 2.1 },
                  { "id": "c", "ship": "3552524080", "t": "02:55", "win": 1, "map": "x", "damage": 90000, "kills": 1, "rank": 3, "wo": 0.74, "with": 0.8,
                    "margin": 0.8, "p5": 0.7, "pmin": 0.6, "pmax": 1.0, "v": "feast", "div": 2, "alive": true, "life": 1100,
                    "day": "2026-12-11", "team_n": 12, "duration": 1100, "left": [5, 0], "lost7": [0, 1], "hits": 30, "shots": 90, "xpw": 1800, "dr": 1.3 } ] } },
    "verdicts": { "a": "fed", "b": "hard_carry", "c": "feast" } },
  "battles": {},
  "ships": { "3552524080": { "name": "Bismarck '41", "tier": 8, "kind": "Battleship", "nation": "germany" } },
  "now": "2026-12-12T04:30:00", "syncing": true, "sync": { "done": 312, "total": 1024 } }"#;

fn brief(v: &str) -> Brief {
    Brief {
        v: v.into(),
        t: "21:05".into(),
        day: "2026-12-11".into(),
        rank: 2,
        team_n: Some(12),
        kills: 3,
        damage: 141177.0,
        margin: Some(0.38),
        wo: Some(0.22),
        p5: Some(0.61),
        pmin: Some(0.08),
        pmax: Some(0.88),
        life: 228.0,
        duration: Some(568.0),
        left: Some([7, 1]),
        lost7: Some([5, 1]),
        dr: Some(1.7),
        ..Default::default()
    }
}

#[test]
fn support_recognizes_destroyer_spotting_and_caps_alongside_the_verdict() {
    use crate::lang::{self, Lang};
    let b: Brief = serde_json::from_value(serde_json::json!({
        "v":"tried", "rank":2, "mode":"pvp",
        "support":{"ddspot":0.97,"dd_spotting":18234.0,"cap":60.0,"dd":0.34,"dd_damage":6885.0}
    })).unwrap();
    assert_eq!(battle_label(&b.v), "带不动");
    assert_eq!(support_line(&b).as_deref(), Some("对驱逐侦察伤害 18 234 · 占点 60 分"));
    assert!(support_line(&brief("win")).is_none());
    for (lang, part) in [(Lang::Tw, "驅逐"), (Lang::En, "destroyers"), (Lang::Ja, "駆逐艦")] {
        lang::set(lang);
        let text = support_line(&b).unwrap();
        assert!(text.contains(part) && text.contains("18 234") && text.contains("60"), "{text}");
    }
    lang::set(Lang::Zh);
}

#[test]
fn support_shows_the_qualifying_scouting_total_even_with_some_destroyer_spotting() {
    // Pvp mode is omitted on /recent summary rows.
    let mut b: Brief = serde_json::from_value(serde_json::json!({
        "v":"support", "rank":6, "support":{"ddspot":0.3,"dd_spotting":6000.0,"spot_hp":2.25}
    })).unwrap();
    assert!(support_line(&b).unwrap().contains("225%"));
    assert!(reason_tip(&b).contains("225%"));
    b.support.as_mut().unwrap().spot_hp = 2.24;
    assert!(support_line(&b).is_none(), "two spotting measures are just one activity");
}

#[test]
fn recent_answer_parses() {
    let a = parse(ANSWER).unwrap();
    assert_eq!(a.summary.days.len(), 2);
    assert!(a.summary.periods["today"].is_none());
    let week = a.summary.periods["7d"].as_ref().unwrap();
    assert_eq!(week.ships[1].g.pr, None);
    assert_eq!(rating_cell(week.ships[0].g.pr, true).0, "神佬(超1077)");
    let old = &a.summary.days["2026-12-10"].rows[0];
    assert!(old.team_n.is_none() && old.left.is_none() && old.day.is_empty() && !openable(old));
    assert_eq!(a.summary.days["2026-12-11"].rows[0].left, Some([6, 0]));
    assert_eq!((a.sync.unwrap().done, a.syncing), (312, true));
    assert_eq!(ship_name("999", &a.ships, true), "999");
    assert_eq!(ship_name("3552524080", &a.ships, false), "Bismarck '41");
    assert_eq!(ship_name("3552524080", &a.ships, true), "俾斯麦41");
    // without the new fields, and with one nobody knows
    let older = r#"{ "summary": { "periods": {}, "days": {}, "verdicts": {} }, "battles": { "a": { "id": "a", "ship": "1", "t": "20:00", "win": 1,
      "map": "m", "damage": 1, "kills": 0, "rank": 1, "wo": null, "with": null, "margin": null, "p5": null, "pmin": null, "pmax": null,
      "v": "win", "div": 1, "alive": true, "life": 1, "future": [1, 2] } }, "ships": {}, "now": "2026-12-12T04:30:00", "syncing": false, "later": true }"#;
    let a = parse(older).unwrap();
    assert!(a.sync.is_none() && a.battles["a"].duration.is_none());
    // Older answer without `summaries` falls back to `summary` for pvp and None for other modes
    assert!(a.summaries.is_empty());
    assert!(a.summary_for("pvp").is_some());
    assert!(a.summary_for("ranked").is_none());
    assert!(a.summary_for("clan").is_none());
}

/// A Lesta battle /recent has not got (its results do not parse yet): the row `hist_rows` builds from the log carries
/// its ship, else 3340711376 reads as WG's Rodina Golden and a Lesta-only ship as its id.
#[test]
fn a_logged_rows_lesta_ship_keeps_lestas_name() {
    let own = |id: &str, name: &str| Brief { ship: id.into(), own_ship: Some(ShipInfo { name: name.into(), lesta: true, ..Default::default() }), ..Default::default() };
    let wg: HashMap<String, ShipInfo> = HashMap::from([("3340711376".into(), ShipInfo { name: "Rodina Golden".into(), ..Default::default() })]);
    assert_eq!(brief_ship_name(&own("3340711376", "Nesokrushimy"), &wg, true), "不破");
    assert_eq!(brief_ship_name(&own("3257808336", "Veles"), &HashMap::new(), false), "Veles");
    assert_eq!(brief_ship_name(&Brief { ship: "3340711376".into(), ..Default::default() }, &wg, true), "金色故土");
    // both realms' rows in one answer: Lesta's are told apart by the `L`
    let mut both = wg.clone();
    both.insert("3340711376L".into(), ShipInfo { name: "Nesokrushimy".into(), lesta: true, ..Default::default() });
    assert_eq!([ship_name("3340711376", &both, true), ship_name("3340711376L", &both, true), ship_name("3340711376L", &both, false)], ["金色故土", "不破", "Nesokrushimy"]);
    assert_eq!(ship_name("1L", &both, true), "1");
}

#[test]
fn recent_summary_fixture_parses() {
    let s: Summary = serde_json::from_str(include_str!("../../../radar-core/tests/fixtures/recent_summary.json")).unwrap();
    let today = s.periods["today"].as_ref().unwrap();
    assert_eq!((today.total.battles, sp(Some(today.total.damage)), p2(Some(today.total.win))), (26, "117 781".into(), "73.08%".into()));
}

#[test]
fn recent_reasons() {
    let r = |v: &str, f: &dyn Fn(&mut Brief)| {
        let mut b = brief(v);
        f(&mut b);
        reason(&b)
    };
    let same = |_: &mut Brief| {};
    assert_eq!(r("miracle", &same), "赢了，4 分钟后胜率最低到 8%，绝境翻盘。");
    assert_eq!(r("turned", &same), "赢了，胜率曾跌到 8%，裸经验第 2 硬扛回来。");
    assert_eq!(r("hard_carry", &same), "赢了，分房优劣才区区 −56%，你经验全队第一硬C下来。");
    assert_eq!(r("carry", &same), "赢了，全队经验拿第一。");
    assert_eq!(r("sudden_win", &same), "赢了，你 3:48 就沉，躺的。");
    assert_eq!(r("steamroll", &same), "赢了，9:28 速推，剩 7 比 1。");
    assert_eq!(r("feast", &same), "赢了，队内经验打到第 2。");
    assert_eq!(r("feast", &|b| b.rank = 5), "赢了，伤害打到同船平均 1.7 倍。");
    assert_eq!(r("feast", &|b| (b.rank, b.dr) = (5, Some(1.2))), "赢了，带走 3 条船。");
    assert_eq!(r("carried", &|b| b.rank = 10), "赢了，裸经验排第 10（倒数四名），全靠队友带。");
    assert_eq!(r("carried", &|b| b.dr = Some(0.42)), "赢了，但伤害才同船平均 0.4 倍。");
    assert_eq!(r("easy", &|b| b.wo = Some(0.74)), "赢了，分房优劣 +48%，开局就顺风。");
    assert_eq!(r("easy", &|b| b.pmin = Some(0.47)), "赢了，4 分钟后胜率一直没低于 47%。");
    assert_eq!(r("win", &same), "赢了，正常发挥。");
    assert_eq!(r("thrown", &same), "输了，胜率到过 88%，翻车了。");
    assert_eq!(r("tried", &same), "输了，经验排第 2 尽力了。");
    assert_eq!(r("instant", &same), "输了，才 3:48 就白给了。");
    assert_eq!(r("sudden", &|b| b.dr = Some(0.5)), "输了，3:48 就白给了，伤害仅同船场均 0.5 倍。");
    assert_eq!(r("blame", &same), "输了，这局背了战犯，比同水平沉得早很多、没打出作用。");
    assert_eq!(r("steamrolled", &|b| b.left = Some([1, 7])), "输了，9:28 速崩，剩 1 比 7。");
    assert_eq!(r("collapse", &same), "输了，前 7 分钟我方沉了 5 条，敌方只沉 1 条。");
    assert_eq!(r("fed", &|b| b.rank = 11), "输了，队内经验排第 11，掉到倒数四名了。");
    assert_eq!(r("fed", &|b| b.dr = Some(0.3)), "输了，伤害才打到同船平均 0.3 倍。");
    assert_eq!(r("fed", &|b| (b.rank, b.team_n) = (11, None)), "输了，伤害才打到同船平均 1.7 倍。");
    assert_eq!(r("rigged", &same), "输了，开局分房优劣才 −56%。");
    assert_eq!(r("dmg_loss", &|b| b.rank = 6), "输了，伤害打了同船平均 1.7 倍，可队内经验只排第 6。");
    assert_eq!(r("helpless", &|b| b.pmax = Some(0.41)), "输了，4 分钟后胜率最高也就 41%。");
    assert_eq!(r("close", &same), "输了，打到快结束还在五五开。");
    assert_eq!(r("loss", &same), "输了，正常一局。");
    assert_eq!(r("draw", &same), "平局。");
    // every key has a label, a tone, a reason, and a line of 重点
    for (k, ..) in BATTLE {
        assert!(!reason(&brief(k)).is_empty() && crate::flags::verdict(k, "a").is_some(), "{k}");
    }
    assert_eq!((battle_label("rigged"), battle_tone("rigged")), ("制裁局", Tone::Loss));
    assert_eq!((battle_label("fed_rigged"), battle_tone("fed_rigged")), ("毫无体验", Tone::Loss));
    assert_eq!((battle_label("carry"), battle_tone("carry")), ("带飞局", Tone::StrongWin));
    assert_eq!((battle_label("draw"), battle_tone("draw")), ("平局", Tone::Neutral));
}

#[test]
fn fed_rigged_explains_the_room_and_the_poor_finish() {
    use crate::lang::{self, Lang};

    let mut b = Brief { wo: Some(0.095), rank: 9, dr: None, ..brief("fed_rigged") };
    let rank = reason(&b);
    assert_eq!(rank, "输了，分房优劣 −81%，队内经验第 9（倒数 4 名）。");
    (b.mode, b.team_n, b.rank, b.dr) = ("ranked".into(), Some(6), 5, Some(0.49));
    assert_eq!(reason(&b), "输了，分房优劣 −81%，队内经验第 5（倒数 2 名）。");
    (b.team_n, b.damage) = (Some(7), 24_500.0);
    let damage = reason(&b);
    assert_eq!(damage, "输了，分房优劣 −81%，伤害 24 500，不到同船平均一半。");
    for (language, label, xp, dmg) in [
        (Lang::En, "No Chance", "#9", "24 500 damage"),
        (Lang::Ja, "完封負け", "9位", "与ダメ 24 500"),
        (Lang::Tw, "毫無體驗", "第 9", "傷害 24 500"),
    ] {
        lang::set(language);
        assert_eq!(lang::t(battle_label(&b.v)), label);
        for (text, part) in [(&rank, xp), (&damage, dmg)] {
            let translated = lang::t(text);
            assert!(translated.contains("−81%") && translated.contains(part), "{translated}");
        }
    }
    lang::set(Lang::Zh);
}

#[test]
fn recent_day_verdicts() {
    let want = [
        ("few", "小打两把", "这段时间不到3场。", Tone::Neutral),
        ("streak_down", "一跪到底", "这段时间连败过5场以上。", Tone::StrongLoss),
        ("streak_up", "赢麻了", "这段时间连胜过8场以上。", Tone::StrongWin),
        ("great", "今天吃肉", "这段时间胜率65%以上，PR满1550。", Tone::StrongWin),
        ("carried", "一路躺赢", "这段时间胜率满65%，但PR不到1550。", Tone::Win),
        ("sweet_then_sour", "高开低走", "这段时间前半段胜率比后半段高35个点以上。", Tone::Loss),
        ("warming_up", "渐入佳境", "这段时间前半段胜率比后半段低35个点以上。", Tone::Win),
        ("good", "小赢一手", "这段时间胜率55%到65%。", Tone::Win),
        ("even", "输输赢赢", "这段时间胜率45%到55%。", Tone::Neutral),
        ("rigged", "被制裁了", "这段时间胜率不到45%，分房波动满10%且偏逆风。", Tone::Loss),
        ("tried", "带不动", "这段时间胜率不到45%，但PR满1750。", Tone::Loss),
        ("bad", "今天坐牢", "这段时间胜率不到45%，PR在1100到1750。", Tone::Loss),
        ("tilt", "该歇了", "这段时间胜率不到45%，PR不到1100。", Tone::StrongLoss),
    ];
    for (k, label, tip, tone) in want {
        assert_eq!((day_label(k), day_tip(k).as_str(), day_tone(k)), (label, tip, tone), "{k}");
    }
    assert_eq!(day_tag("great", true, false), "今天吃肉");
    assert_eq!(day_tag("great", true, true), "吃肉");
    assert_eq!(day_tag("great", false, false), "吃肉");
    assert_eq!(day_tag("bad", false, false), "坐牢");
    assert_eq!(day_tag("good", true, false), "小赢一手");
}

#[test]
fn recent_levels() {
    assert_eq!((level(Some(749.0), &PR), level(Some(750.0), &PR)), (Some(0), Some(1)));
    assert_eq!((level(Some(2449.0), &PR), level(Some(2450.0), &PR)), (Some(6), Some(7)));
    assert_eq!((level(Some(52.49), &WIN), level(Some(52.5), &WIN)), (Some(3), Some(4)));
    assert_eq!((level(Some(0.949), &DMG), level(Some(0.95), &DMG)), (Some(1), Some(2)));
    assert_eq!((level(Some(1.99), &FRAG), level(Some(2.0), &FRAG)), (Some(6), Some(7)));
    assert_eq!((level(None, &PR), color(None), color(Some(0))), (None, GREY, 0xcd3333));
    assert_eq!(rating_cell(Some(2039.0), true), ("非常好(+61)".into(), 0x2aa7c0));
    assert_eq!(rating_cell(Some(2039.0), false).0, "非常好");
    assert_eq!(rating_cell(Some(3527.0), true).0, "神佬(超1077)");
    assert_eq!(rating_cell(None, true), ("水平未知".into(), GREY));
    let b = banner(Some(2031.4), false);
    assert_eq!((b.name.as_str(), b.lead.as_str(), b.gap, b.pr.as_str()), ("「非常好」", "距「大佬」差 ", Some(69), "2 031"));
    assert_eq!(banner(Some(2031.4), true).lead, "距 大佬 ");
    let top = banner(Some(3527.0), false);
    assert_eq!((top.name.as_str(), top.lead.as_str(), top.gap, top.color), ("「神佬」", "超出神佬线 ", Some(1077), 0x582b80));
}

#[test]
fn recent_formats() {
    assert_eq!((sp(Some(117781.19)), sp(Some(312.0)), sp(None)), ("117 781".into(), "312".into(), "–".into()));
    assert_eq!(p2(Some(73.07692)), "73.08%");
    assert_eq!((pc(Some(0.48)), pc(Some(0.226)), pc(None)), ("48%".into(), "23%".into(), "–".into()));
    assert_eq!(f2(Some(1.1923)), "1.19");
    assert_eq!(mmss(568.0), "9:28");
    assert_eq!((day_name("2026-12-11"), day_name("2026-12-13"), day_name("2027-01-01")), ("12-11 周五".into(), "12-13 周日".into(), "01-01 周五".into()));
    assert_eq!((today("2026-12-12T04:30:00"), today("2026-12-12T06:00:00"), today("2027-01-01T05:59:59")), ("2026-12-11".into(), "2026-12-12".into(), "2026-12-31".into()));
    assert_eq!(span("2026-12-11T06:09:57", "2026-12-11T21:30:00", true), "12-11 06:09 – 21:30");
    assert_eq!(span("2026-12-11T06:09:57", "2026-12-12T02:55:30", true), "12-11 06:09 – 次日 02:55");
    assert_eq!(span("2026-12-11T06:09:57", "2026-12-12T02:55:30", false), "12-11 06:09 – 12-12 02:55");
    assert_eq!(span("2026-12-06T10:00:00", "2026-12-12T02:55:30", false), "12-06 10:00 – 12-12 02:55");
    assert_eq!(span("2026-11-30T22:00:00", "2026-12-01T01:00:00", true), "11-30 22:00 – 次日 01:00");
    assert_eq!(sync_line(Sync { done: 0, total: 0 }), "正在整理历史…");
    assert_eq!(sync_line(Sync { done: 312, total: 1024 }), "正在读旧录像（312 / 1 024），更早的还要等会。");
    crate::lang::set(crate::lang::Lang::En);
    assert_eq!(crate::lang::t(&sync_line(Sync { done: 0, total: 0 })), "Organizing history…");
    crate::lang::set(crate::lang::Lang::Zh);
    assert_eq!(down_line("10:42"), "后台没回应，这是 10:42 的旧数。");
    let fill = Import { phase: "fill".into(), done: 312, total: 1024, waiting: vec![] };
    assert_eq!(import_progress(&fill), "正在导入（312 / 1 024）");
    assert_eq!(import_line(&fill), "正在导入（312 / 1 024）：战绩已补全，胜率在后台补算。");
    assert_eq!(import_line(&Import { phase: "parse".into(), done: 3, total: 42, waiting: vec![] }), "正在导入（3 / 42）：在读录像。");
}

#[test]
fn recent_import_parses() {
    let base = r#"{ "summary": { "periods": {}, "days": {}, "verdicts": {} }, "battles": {}, "ships": {}, "now": "2026-12-12T04:30:00", "syncing": false"#;
    assert!(parse(&format!("{base} }}")).unwrap().import.is_none());
    assert!(parse(&format!(r#"{base}, "import": null }}"#)).unwrap().import.is_none());
    let a = parse(&format!(r#"{base}, "import": {{ "phase": "fill", "done": 3, "total": 42, "waiting": ["20261201_101010", "20261201_103000"] }} }}"#)).unwrap();
    assert_eq!(a.import, Some(Import { phase: "fill".into(), done: 3, total: 42, waiting: vec!["20261201_101010".into(), "20261201_103000".into()] }));
}

fn ships() -> Vec<ShipRow> {
    let s = |id: &str, battles: u32, win: f64, pr: Option<f64>| ShipRow { ship: id.into(), g: Group { battles, win, pr, ..Default::default() } };
    vec![s("a", 10, 60.0, Some(2000.0)), s("b", 2, 100.0, Some(3000.0)), s("c", 5, 40.0, Some(1500.0)), s("d", 1, 0.0, None), s("e", 4, 75.0, None)]
}
fn ids(v: &[&ShipRow]) -> String {
    v.iter().map(|s| s.ship.as_str()).collect()
}

#[test]
fn recent_ship_order() {
    let all = ships();
    let (v, d) = sort_ships(&all, None);
    assert_eq!((ids(&v), d), ("abcde".into(), None));
    let (v, d) = sort_ships(&all, Some((By::Win, true)));
    assert_eq!((ids(&v), d), ("eacbd".into(), Some(3)));
    let (v, d) = sort_ships(&all, Some((By::Win, false)));
    assert_eq!((ids(&v), d), ("caedb".into(), Some(3)));
    // a missing PR counts as lowest
    let (v, _) = sort_ships(&all, Some((By::Pr, true)));
    assert_eq!(ids(&v), "acebd");
    let (v, d) = sort_ships(&all, Some((By::Battles, true)));
    assert_eq!((ids(&v), d), ("acebd".into(), None));
    assert_eq!(next_sort(None, Some(By::Win)), Some((By::Win, true)));
    assert_eq!(next_sort(Some((By::Win, true)), Some(By::Win)), Some((By::Win, false)));
    assert_eq!(next_sort(Some((By::Win, false)), Some(By::Pr)), Some((By::Pr, true)));
    assert_eq!(next_sort(Some((By::Win, false)), None), None);
    assert_eq!(ships_note("12-11", Some((By::Damage, true))), "12-11 · 按场均伤害从高到低");
    assert_eq!(ships_note("近 7 天", None), "近 7 天");
}

#[test]
fn recent_columns() {
    use Col::*;
    let heads = |w: f64| SHIP_HEADS[..ship_cols(w)].iter().map(|h| h.1).collect::<Vec<_>>().join(" ");
    assert_eq!(heads(388.0), "船只 场 评分(PR) 胜率 伤害");
    assert_eq!(heads(508.0), "船只 场 评分(PR) 胜率 伤害 击杀");
    assert_eq!(heads(668.0), "船只 场 评分(PR) 胜率 伤害 击杀 经验");
    assert_eq!(heads(776.0), "船只 场 评分(PR) 胜率 伤害 击杀 经验 存活率");
    assert_eq!(heads(900.0), "船只 场 评分(PR) 胜率 伤害 击杀 经验 存活率 命中率");
    assert_eq!(battle_cols(388.0, true), [Time, Result, Ship, Tag, Damage, Wo]);
    assert_eq!(battle_cols(388.0, false), [Time, Result, Ship, Tag, Damage, Rank]);
    for w in [508.0, 668.0, 776.0, 900.0] {
        assert_eq!(battle_cols(w, true), [Time, Result, Ship, Tag, Damage, Rank, Wo]);
    }
    assert_eq!(picked_cols(388.0), [Time, Result, Ship, Tag, Open]);
    assert_eq!(picked_cols(668.0), [Time, Result, Ship, Tag, Damage, Open]);
    assert_eq!(hist_cols(388.0), [Time, Ship, Tag, Wo, Margin, P5]);
    assert_eq!(hist_cols(508.0), [Time, Ship, Tag, Wo, Margin, P5, Damage]);
    for w in [668.0, 776.0, 900.0] {
        assert_eq!(hist_cols(w), [Time, Result, Ship, Tag, Wo, Margin, P5, Damage, Rank]);
    }
    let hs = |w: f64| hist_cols(w).into_iter().map(|c| head(c, w)).collect::<Vec<_>>().join("|");
    assert_eq!(hs(508.0), "开战|船|评价|分房|预判|5分|伤害");
    assert_eq!(hs(668.0), "开战||船|评价|分房优劣|开局预判|5分钟胜率|伤害|队内");
    let nolog = Brief { t: "20:00".into(), ..Default::default() };
    assert_eq!((cell(&nolog, Wo, "", false), cell(&nolog, Wo, "", true), cell(&nolog, Open, "", false)), ("没记录".into(), "–".into(), "没记录".into()));
    let b = brief("carry");
    assert_eq!((cell(&b, Rank, "", false), cell(&b, Wo, "", false), cell(&b, Open, "", false), cell(&b, Tag, "", false)), ("第 2".into(), "−56%".into(), "打开 ›".into(), "带飞局".into()));
}

#[test]
fn recent_mistakes_of_a_clan_battle() {
    use Col::*;
    let cols = |w: f64| hist_cols_for(w, BattleMode::Clan);
    assert_eq!((cols(480.0), cols(481.0), cols(641.0)), (vec![Time, Result, Ship, P5, Damage], vec![Time, Result, Ship, P5, Damage, Mistakes], vec![Time, Result, Ship, P5, Damage, Mistakes]));
    for w in [388.0, 508.0, 668.0] {
        assert!([BattleMode::Pvp, BattleMode::Ranked].iter().all(|m| hist_cols_for(w, *m) == hist_cols(w)) && !hist_cols(w).contains(&Mistakes));
        assert!(!battle_cols_for(w, true, BattleMode::Clan).contains(&Mistakes), "the day's table in 战绩 stays as it is");
    }
    let b = |json: &str| serde_json::from_str::<Brief>(json).unwrap();
    let say = |b: &Brief| (mistakes_cell(b, 641.0), mistakes_cell(b, 640.0), mistakes_tip(b));
    let three = b(r#"{"mode":"clan","mistakes":{"torpedoes":2,"focused":1,"ap":1}}"#);
    assert_eq!(say(&three), ("吃雷2 · 集火1 · 吃AP1".into(), "失误 3".into(), "吃雷 2条 · 被集火 1次 · 吃AP 1次".into()));
    let one = b(r#"{"mode":"clan","mistakes":{"torpedoes":0,"focused":2,"ap":0}}"#);
    assert_eq!(say(&one), ("集火2".into(), "失误 2".into(), "吃雷 0条 · 被集火 2次 · 吃AP 0次".into()));
    let none = b(r#"{"mode":"clan","mistakes":{"torpedoes":0,"focused":0,"ap":0}}"#);
    assert_eq!(say(&none), ("无失误".into(), "无失误".into(), "吃雷 0条 · 被集火 0次 · 吃AP 0次".into()));
}

/// 失误 N counts marks, as the opened battle lists them: 12 torpedoes are one.
#[test]
fn recent_mistakes_count_a_torpedo_mark_once() {
    let say = |torpedoes, focused, ap| {
        let json = format!(r#"{{"mode":"clan","mistakes":{{"torpedoes":{torpedoes},"focused":{focused},"ap":{ap}}}}}"#);
        mistakes_cell(&serde_json::from_str(&json).unwrap(), 640.0)
    };
    assert_eq!([say(12, 2, 1), say(12, 0, 0), say(0, 2, 1)], ["失误 4", "失误 1", "失误 3"]);
    assert_eq!(say(1, u32::MAX, 1), format!("失误 {}", u32::MAX), "a damaged answer does not overflow");
}

/// No `mistakes`: an older backend, no log, or a log settled before they were told. Not known, never none, and no reason
/// claimed.
#[test]
fn recent_mistakes_not_known_claim_no_reason() {
    let b = serde_json::from_str::<Brief>(r#"{"mode":"clan"}"#).unwrap();
    assert_eq!((mistakes_cell(&b, 641.0), mistakes_cell(&b, 640.0), mistakes_tip(&b)), ("–".into(), "–".into(), "这局没有这项数据".into()));
}

#[test]
fn recent_folding() {
    use Table::*;
    assert_eq!((folded(Ships, Some(440.0)), folded(Rows, Some(440.0))), (119.0, 126.0));
    assert_eq!((folded(Ships, Some(600.0)), folded(Rows, Some(600.0))), (187.0, 234.0));
    assert_eq!((folded(Ships, None), folded(Rows, None)), (187.0, 234.0));
    assert_eq!([5, 6, 7].map(|n| long(Ships, n, None)), [false, false, true]);
    assert_eq!([4, 5].map(|n| long(Ships, n, Some(440.0))), [false, true]);
    assert_eq!((more(Ships, 12, false), more(Rows, 26, false), more(Rows, 26, true)), ("展开全部 12 条 ▾".into(), "展开全部 26 局 ▾".into(), "收起 ▴".into()));
}

#[test]
fn recent_midnight() {
    let at = |ts: &[&str]| ts.iter().map(|t| Brief { t: t.to_string(), ..Default::default() }).collect::<Vec<_>>();
    let crosses = at(&["02:55", "00:10", "23:40", "21:00"]);
    assert_eq!(midnight(&crosses.iter().collect::<Vec<_>>()), Some(2));
    let evening = at(&["23:40", "21:00", "06:09"]);
    assert_eq!(midnight(&evening.iter().collect::<Vec<_>>()), None);
    let night = at(&["03:00", "01:00"]);
    assert_eq!(midnight(&night.iter().collect::<Vec<_>>()), None);
    let oldest_first = at(&["21:00", "02:55"]);
    assert_eq!(midnight(&newest_first(&oldest_first)), Some(1));
}

/// `n` battles a quarter of an hour apart from 15:00, with these leans (0..1) and results over and over.
fn day_of(n: usize, wo: &[Option<f64>], win: &[u8]) -> Vec<Brief> {
    (0..n).map(|i| Brief { id: i.to_string(), t: format!("{:02}:{:02}", 15 + i / 4, 15 * (i % 4)), wo: wo[i % wo.len()], win: win[i % win.len()], ..Default::default() }).collect()
}

#[test]
fn recent_day_tiles() {
    // the room a day has at 720, 840 and 1000 wide: 11 battles stay on one line, 33 wrap into even lines
    assert_eq!([320.0, 440.0, 600.0].map(|room| tile_lines(11, room)), [(11, 320.0 / 11.0), (11, 40.0), (11, 44.0)]);
    assert_eq!([320.0, 440.0, 600.0].map(|room| tile_lines(33, room).0), [11, 17, 17]);
    assert!([1, 2, 13, 14, 27, 33, 60].iter().all(|&n| tile_lines(n, 320.0).1 >= TILE_MIN));
    assert_eq!((tile_lines(0, 320.0).0, tile_lines(5, 10.0).0), (1, 1));
    // the tile of the room: the lean as a signed whole number, tinted from ±10 on, deeper by the verdict's bands
    let wos = [Some(0.28), Some(0.62), Some(0.5), Some(0.45), Some(0.55), Some(0.449), Some(0.96), None];
    assert_eq!(wos.map(wind_text), ["−44", "+24", "0", "−10", "+10", "−10", "+92", "–"]);
    assert_eq!(wos.map(wind), [Some((false, 3)), Some((true, 2)), None, None, None, Some((false, 1)), Some((true, 5)), None]);
    assert!(TAIL_WIND != HEAD_WIND && [TAIL_WIND, HEAD_WIND].iter().all(|c| ![WIN_GREEN, LOSS_RED].contains(c)));
    // the word under a column: only where the result went against a room beyond ±10
    let rows = day_of(8, &[Some(0.28), Some(0.62), Some(0.5), None], &[1, 1, 1, 1, 0, 0, 0, 0]);
    assert_eq!(rows.iter().map(upset).collect::<Vec<_>>(), [Some("翻盘"), None, None, None, None, Some("翻车"), None, None]);
    // the time axis under each line; the day's two ends say which they are
    let day = day_of(33, &[Some(0.4)], &[1]);
    assert_eq!(hand_ends(&day, true, true), ("15:00 最早".into(), "最新 23:00".into()));
    let lines: Vec<_> = day.chunks(17).collect();
    assert_eq!((hand_ends(lines[0], true, false), hand_ends(lines[1], false, true)), (("15:00 最早".into(), "19:00".into()), ("19:15".into(), "最新 23:00".into())));
}

#[test]
fn recent_tips() {
    let b = brief("carry");
    let t = battle_tip(&b, "俾斯麦41");
    assert_eq!(t.title, "12-11 21:05 · 俾斯麦41 · 负");
    let want = [("伤害", "141 177"), ("击杀", "3"), ("队内经验", "第 2"), ("分房优劣", "−56%"), ("开局预判", "38%"), ("5分钟胜率", "61%")];
    assert_eq!(t.pairs, want.map(|(k, v)| (k.to_string(), v.to_string())));
    assert_eq!(t.note, None);
    let nolog = Brief { margin: None, wo: None, p5: None, ..b.clone() };
    assert_eq!(battle_tip(&nolog, "x").note, Some("没记录这局，打不开。"));
    assert_eq!(battle_tip(&nolog, "x").pairs[3].1, "–");
    let g = Group { battles: 4, win: 75.0, pr: Some(3527.4), damage: 200123.0, kills: 2.25, xpw: 2400.0, survive: 50.0, hit: Some(41.089), ..Default::default() };
    let t = group_tip(&ship_title(8, "俾斯麦41"), &g);
    assert_eq!(t.title, "VIII 俾斯麦41");
    let want = [("场次", "4"), ("PR", "3 527"), ("评级", "神佬"), ("超出神佬线", "1 077"), ("胜率", "75.00%"), ("场均伤害", "200 123"), ("场均击杀", "2.25"), ("场均经验", "2 400"), ("存活率", "50.00%"), ("主炮命中", "41.09%")];
    assert_eq!(t.pairs, want.map(|(k, v)| (k.to_string(), v.to_string())));
    assert_eq!(group_tip("单野", &Group { pr: Some(2039.0), ..g.clone() }).pairs[3], ("离下一档".into(), "还差 61".into()));
    assert_eq!(group_tip("x", &Group { pr: None, ..g }).pairs[1..4], [("PR".into(), "–".into()), ("评级".into(), "未知".into()), ("离下一档".into(), "–".into())]);
    let s = scale_tip();
    assert_eq!((s.pairs[0].1.as_str(), s.pairs[1].1.as_str(), s.pairs[7].1.as_str(), s.pairs[7].0.as_str()), ("750 以下", "750 起", "2450 起", "神佬"));
    assert_eq!(s.note, Some("胜率、伤害、击杀也用这八档色，各有分界。"));
    assert_eq!(bar_tip(&b, "俾斯麦41"), "21:05 俾斯麦41 · 输 · 分房优劣 −56% · 带飞局。点一下在图下展开");
}

#[test]
fn recent_charts_and_sentences() {
    // from 0, where the columns stand
    assert_eq!(daily_axis(&[(73.08, Some(0.48)), (60.0, None)]), (0.0, 0.9));
    assert_eq!(daily_axis(&[(40.0, None)]), (0.0, 0.6));
    assert_eq!(daily_axis(&[(100.0, Some(0.95))]), (0.0, 1.0));
    let a = parse(ANSWER).unwrap();
    let day = &a.summary.days["2026-12-11"];
    let text = |c: &Card| said_lines(c).join("\n");
    // two battles: no cell, only how the rooms went; the wins they gave are in the tiles
    assert_eq!(text(day), "顺风 1 局赢了，逆风 1 局赢了。");
    let runs = say(day).concat();
    let bold: Vec<&str> = runs.iter().filter(|r| r.1).map(|r| r.0.as_str()).collect();
    assert_eq!(bold, ["1", "1"]);
    let mut worse = day.clone();
    worse.rows[1].win = 0;
    worse.rows[0].win = 0;
    worse.lean = Some(Lean { n: 8, cell: Some([6, 2]), expected: 3.0, wins: 0, sd: 1.2, ..Lean::default() });
    assert_eq!(text(&worse), "顺风 1 局输了，逆风 1 局输了。从头坐牢到尾，今天还是趁早关游戏。");
    // won more than lost: the same cell brags; five battles or fewer say so
    let mut better = day.clone();
    better.lean = Some(Lean { n: 4, cell: Some([6, 2]), expected: 1.5, wins: 2, sd: 0.9, ..Lean::default() });
    assert_eq!(text(&better), "顺风 1 局赢了，逆风 1 局赢了。牢坐得多了，越狱都能带团了（局数少，仅供参考）。");
    let parts = ["12-11 · 分房波动 ", "52%", " · 整体优劣 ", "−8%"];
    assert_eq!(lean_line(&place(Some("2026-12-11"), 7), day.lean.as_ref()), parts.iter().enumerate().map(|(i, s)| (s.to_string(), i % 2 == 1)).collect::<Vec<_>>());
    assert_eq!(lean_line("12-11", None), [("12-11".to_string(), false)]);
    let tiny = Lean { net: 0.004, spread: 0.05, expected: 4.25, wins: 6, sd: 1.4, ..Lean::default() };
    assert_eq!(lean_figures(&tiny), ["5%", "0%", "4.2 / 6", "+1.2σ"]);
    assert_eq!(lean_figures(&Lean { sd: 0.0, ..tiny })[3], "—");
    assert!(LEAN_COPY.iter().flatten().flatten().all(|l| !l.is_empty() && l.chars().count() <= 18));
    assert_eq!(no_wo_days(&["2026-12-09", "2026-12-10"]).unwrap(), "12-09、12-10 没记分房优劣。");
    assert_eq!(daily_win_tip("2026-12-11", day), "12-11 周五：2 场，胜率 100.00%，分房波动 52%，整体优劣 −8%。点开看这天");
    assert_eq!(daily_lean_tip("2026-12-11", &day.lean.unwrap()), "12-11 分房波动 52%，整体优劣 −8%（制裁 15.7 / 躺赢 11.5），按分房该赢 1.0 局，实际赢了 2 局");
    let row = day_row(Some("2026-12-11"), day, &today(&a.now), false, 7);
    assert_eq!((row.name.as_str(), row.count.as_str(), row.tag.as_str(), row.pr.as_str()), ("12-11 周五", "2 场", "今天吃肉", "3 527"));
    assert_eq!(day_row(Some("2026-12-10"), &a.summary.days["2026-12-10"], "2026-12-11", false, 7).tag, "小打两把");
    assert_eq!(day_counts(day), "2 场 · 2 胜 0 负");
    let b = &day.rows[0];
    let f = clan_facts(b);
    assert_eq!(f.iter().map(|c| c.0).collect::<Vec<_>>(), ["伤害", "击杀", "主炮命中", "存活", "5分钟胜率", "实况最低/最高", "对局时长", "剩余船数"]);
    assert_eq!((f[2].1.as_str(), f[3].1.as_str(), f[5].1.as_str(), f[6].1.as_str(), f[7].1.as_str()), ("41.67%", "到最后", "20% – 90%", "19:00", "6 : 0"));
    // a battle the app did not log
    let old = clan_facts(&a.summary.days["2026-12-10"].rows[0]);
    assert_eq!((old[3].0, old[5].1.as_str()), ("沉没于", "–"));
    assert_eq!(battle_subtitle(b, 8), "VIII · 双排 · 12-11 21:00");
    let l = left_past(b);
    assert_eq!((l.result, l.big.as_str(), l.background), ("胜", "38%", WIN_GREEN));
}

#[test]
fn review_mt1_1_clan_draw_shows_grey_and_counts_as_draw() {
    let clan_draw: Brief = serde_json::from_str(
        r#"{"id":"cd1","ship":"3552524080","t":"21:00","win":0,"draw":true,"v":"","mode":"clan","wo":0.2}"#,
    )
    .unwrap();
    let legacy_draw: Brief = serde_json::from_str(
        r#"{"id":"ld1","ship":"3552524080","t":"21:10","win":0,"v":"draw","mode":"pvp","wo":0.2}"#,
    )
    .unwrap();
    for b in [&clan_draw, &legacy_draw] {
        assert!(b.is_draw());
        assert_eq!(result(b), "平");
        assert_eq!(result_color(b), GREY);
        assert_eq!(upset(b), None);
        assert!(bar_tip(b, "Bismarck '41").contains("· 平 ·"));
    }
    let card = Card {
        total: Group { battles: 3, wins: 1, ..Default::default() },
        rows: vec![
            Brief { id: "w".into(), win: 1, wo: Some(0.8), ..Default::default() },
            Brief { id: "l".into(), win: 0, wo: Some(0.2), ..Default::default() },
            clan_draw,
        ],
        ..Default::default()
    };
    assert_eq!(day_counts(&card), "3 场 · 1 胜 1 负 1 平");
    assert!(!lost_more(&card));
    assert_eq!(said_lines(&card), ["顺风 1 局赢了，逆风 1 局输了。"]);
}

#[test]
fn ranked_verdict_reason_uses_dynamic_bottom_count() {
    let brief = |mode: &str, v: &str, rank: u32, team_n: u32, dr: Option<f64>| Brief {
        mode: mode.into(),
        v: v.into(),
        rank,
        team_n: Some(team_n),
        dr,
        ..Default::default()
    };
    // 6v6 / 7v7 ranked: rank 3 or 4 with low damage -> damage reason, NOT bottom rank
    assert_eq!(reason(&brief("ranked", "carried", 3, 6, Some(0.3))), "赢了，但伤害才同船平均 0.3 倍。");
    assert_eq!(reason(&brief("ranked", "fed", 4, 7, Some(0.4))), "输了，伤害才打到同船平均 0.4 倍。");
    // 6v6 / 7v7 ranked: rank 5/6 (6v6) or 6/7 (7v7) -> bottom 2 ("倒数两名")
    assert_eq!(reason(&brief("ranked", "carried", 5, 6, Some(0.3))), "赢了，裸经验排第 5（倒数两名），全靠队友带。");
    assert_eq!(reason(&brief("ranked", "fed", 7, 7, Some(0.4))), "输了，队内经验排第 7，掉到倒数两名了。");
    // 12v12 random: rank 9..=12 -> bottom 4 ("倒数四名")
    assert_eq!(reason(&brief("pvp", "carried", 9, 12, Some(0.3))), "赢了，裸经验排第 9（倒数四名），全靠队友带。");
    assert_eq!(reason(&brief("pvp", "fed", 12, 12, Some(0.4))), "输了，队内经验排第 12，掉到倒数四名了。");
    // English translation check for bottom 2
    crate::lang::set(crate::lang::Lang::En);
    assert_eq!(crate::lang::t(&reason(&brief("ranked", "carried", 5, 6, Some(0.3)))), "Won, though #5 Base XP (bottom 2) — carried.");
    assert_eq!(crate::lang::t(&reason(&brief("ranked", "fed", 7, 7, Some(0.4)))), "Lost, finishing #7 on team XP (bottom 2).");
    crate::lang::set(crate::lang::Lang::Zh);
}

#[test]
fn pvp_small_team_verdict_reason_scales_bottom_count() {
    let mk = |v: &str, rank: u32, team_n: u32, dr: Option<f64>| Brief {
        mode: "pvp".into(),
        v: v.into(),
        rank,
        team_n: Some(team_n),
        dr,
        alive: true,
        life: 600.0,
        damage: 24_500.0,
        wo: (v == "fed_rigged").then_some(0.095),
        ..Default::default()
    };
    // 3v3, 4v4, 5v5 random battles: bottom_count == 1; rank 1..team_n-1 never enter `last`, only rank == team_n does.
    for team_n in [3u32, 4, 5] {
        for rank in 1..team_n {
            let carried = reason(&mk("carried", rank, team_n, Some(0.3)));
            let fed = reason(&mk("fed", rank, team_n, Some(0.4)));
            let rigged = reason(&mk("fed_rigged", rank, team_n, Some(0.4)));
            let jail = reason(&mk("underdog_jail", rank, team_n, Some(0.3)));
            assert_eq!(carried, "赢了，但伤害才同船平均 0.3 倍。", "pvp {rank}/{team_n}");
            assert_eq!(fed, "输了，伤害才打到同船平均 0.4 倍。", "pvp {rank}/{team_n}");
            assert_eq!(rigged, "输了，分房优劣 −81%，伤害 24 500，不到同船平均一半。", "pvp {rank}/{team_n}");
            assert_eq!(jail, "输了，壮丁房，伤害才打到同船平均 0.3 倍。", "pvp {rank}/{team_n}");
            for text in [&carried, &fed, &rigged, &jail] {
                assert!(!text.contains("倒数"), "rank {rank}/{team_n} leaked bottom wording: {text}");
            }
        }
        let carried = reason(&mk("carried", team_n, team_n, Some(0.3)));
        let fed = reason(&mk("fed", team_n, team_n, Some(0.4)));
        let rigged = reason(&mk("fed_rigged", team_n, team_n, Some(0.4)));
        let jail = reason(&mk("underdog_jail", team_n, team_n, Some(0.3)));
        assert_eq!(carried, format!("赢了，裸经验排第 {team_n}（倒数 1 名），全靠队友带。"));
        assert_eq!(fed, format!("输了，队内经验排第 {team_n}，掉到倒数 1 名了。"));
        assert_eq!(rigged, format!("输了，分房优劣 −81%，队内经验第 {team_n}（倒数 1 名）。"));
        assert_eq!(jail, format!("输了，壮丁房，队内经验排第 {team_n}（倒数 1 名）。"));
        for text in [&carried, &fed, &rigged, &jail] {
            assert!(!text.contains("倒数 4 名") && !text.contains("倒数四名"), "{text}");
        }
    }
    // 12v12 random battle: rank 8 is not bottom, rank 9..=12 keep bottom 4 wording.
    assert_eq!(reason(&mk("carried", 8, 12, Some(0.3))), "赢了，但伤害才同船平均 0.3 倍。");
    assert_eq!(reason(&mk("fed", 8, 12, Some(0.4))), "输了，伤害才打到同船平均 0.4 倍。");
    assert_eq!(reason(&mk("carried", 9, 12, Some(0.3))), "赢了，裸经验排第 9（倒数四名），全靠队友带。");
    assert_eq!(reason(&mk("fed", 9, 12, Some(0.4))), "输了，队内经验排第 9，掉到倒数四名了。");
    assert_eq!(reason(&mk("fed_rigged", 9, 12, Some(0.4))), "输了，分房优劣 −81%，队内经验第 9（倒数 4 名）。");
    // i18n template compatibility for bottom 1 (matches lang.json templates without untranslated Chinese).
    crate::lang::set(crate::lang::Lang::En);
    assert_eq!(crate::lang::t(&reason(&mk("carried", 3, 3, Some(0.3)))), "Won, though #3 Base XP (bottom 1) — carried.");
    assert_eq!(crate::lang::t(&reason(&mk("fed", 3, 3, Some(0.4)))), "Lost, finishing #3 on team XP (bottom 1).");
    assert_eq!(
        crate::lang::t(&reason(&mk("fed_rigged", 3, 3, Some(0.4)))),
        "Lost with −81% MM Balance, #3 on team XP (bottom 1)."
    );
    crate::lang::set(crate::lang::Lang::Zh);
}

#[test]
fn ranked_summary_card_briefs_preserve_mode_for_reason() {
    use radar_core::expected::{Expected, ExpectedMap};
    use radar_core::recent::{summary::summary_of, Log, Row};

    let row = |id: &str, rank: u32, damage: f64| Row {
        id: id.into(),
        ship: "1".into(),
        start: "2026-12-20T10:00:00".into(),
        version: "15.11".into(),
        win: true,
        draw: false,
        map: "m".into(),
        damage,
        kills: 0,
        kills_by: Default::default(),
        rank,
        div: 1,
        alive: true,
        life: 600.0,
        team_n: 6,
        duration: 600.0,
        left: [3, 0],
        lost7: [0, 0],
        hits: 10,
        shots: 20,
        xp: 800.0,
        xpw: 800.0,
        mode: "ranked".into(),
        account: None,
        owner_inferred: false,
        region: None,
        name: None,
        room: None,
        log: Log::default(),
    };
    let mut expected = ExpectedMap::default();
    expected.insert("1".into(), Expected { damage: 50_000.0, win_rate: 50.0, frags: 1.0 });
    let rows = vec![row("r4", 4, 15_000.0), row("r5", 5, 15_000.0)];
    let sum = summary_of(&rows, "2026-12-20T12:00:00", &expected, "ranked");
    let json = serde_json::to_string(&sum.days["2026-12-20"]).unwrap();
    let card: Card = serde_json::from_str(&json).unwrap();
    assert_eq!(card.rows[0].mode, "ranked");
    assert_eq!(reason(&card.rows[0]), "赢了，但伤害才同船平均 0.3 倍。");
    assert_eq!(reason(&card.rows[1]), "赢了，裸经验排第 5（倒数两名），全靠队友带。");
}

#[test]
fn tier_room_labels_badges_reasons_and_daily_cross_roast() {
    let big_bottom = TierRoom { my: 8, top: 10, min: 8, higher: 4 };
    let pulled = TierRoom { my: 7, top: 10, min: 7, higher: 2 };
    let big_top = TierRoom { my: 10, top: 10, min: 8, higher: 0 };
    assert_eq!(room_label(big_bottom), "VIII–X 房 · 大壮丁");
    assert_eq!(room_label(TierRoom { my: 10, top: 10, min: 10, higher: 0 }), "全 X 房");
    assert_eq!(room_badge(big_bottom).map(|b| b.0), Some("壮"));
    assert_eq!(room_badge(pulled).map(|b| b.0), Some("拉"));
    assert_eq!(room_badge(big_top).map(|b| b.0), Some("班"));
    assert_eq!(room_badge(TierRoom { my: 9, top: 10, min: 9, higher: 4 }), None);

    for (k, ..) in BATTLE {
        assert!(!reason(&brief(k)).is_empty(), "{k}");
    }
    let mut b = Brief { room: Some(big_bottom), spared: Some(BlameSpared { by: 4, potential: 720_000.0 }), ..brief("underdog_jail") };
    assert!(reason(&b).contains("VIII 级进 X 级房") && reason(&b).contains("遭 4 船集火") && reason(&b).contains("不算背锅"));
    b = Brief { room: Some(big_top), rank: 6, dr: Some(1.4), ..brief("feast") };
    assert!(reason(&b).contains("大班长局") && reason(&b).contains("经验惩罚"));
}

/// The room put into a verdict's sentence, or before or after it, must not leave any of it in Chinese (2026-12-30).
#[test]
fn every_reason_is_worded_whole_in_every_room_and_language() {
    use crate::lang::{left, set, t, Lang};
    let to_super = TierRoom { my: 9, top: 11, min: 9, higher: 4 };
    let small_to_super = TierRoom { my: 10, top: 11, min: 10, higher: 2 };
    assert_eq!(room_label(to_super), "IX–超战房 · 大壮丁");
    assert_eq!(room_label(TierRoom { my: 11, top: 11, min: 11, higher: 0 }), "全超战房");
    let rooms = [None, Some(to_super), Some(small_to_super), Some(TierRoom { my: 8, top: 10, min: 8, higher: 4 }), Some(TierRoom { my: 10, top: 10, min: 8, higher: 0 })];
    let spared = [None, Some(BlameSpared { by: 4, potential: 720_000.0 }), Some(BlameSpared { by: 4, potential: 0.0 }), Some(BlameSpared { by: 0, potential: 720_000.0 })];
    let mut texts: std::collections::BTreeSet<String> = rooms.iter().flatten().map(|r| room_label(*r)).collect();
    texts.insert("全超战房".into());
    for (v, ..) in BATTLE {
        for room in rooms {
            for (mode, rank, team_n) in [("pvp", 1, 12), ("pvp", 5, 12), ("pvp", 12, 12), ("pvp", 3, 3), ("ranked", 6, 6)] {
                for dr in [None, Some(0.4), Some(1.1), Some(2.0)] {
                    for (life, alive) in [(100.0, false), (500.0, false), (1200.0, true)] {
                        for (spared, wo) in spared.into_iter().flat_map(|s| [(s, Some(0.1)), (s, Some(0.9))]) {
                            texts.insert(reason(&Brief { mode: mode.into(), rank, team_n: Some(team_n), dr, life, alive, spared, wo, room, ..brief(v) }));
                        }
                    }
                }
            }
        }
    }
    let mut bad = Vec::new();
    for lang in [Lang::En, Lang::Ja, Lang::Tw] {
        set(lang);
        bad.extend(texts.iter().filter(|s| left(s) > 0).map(|s| format!("{lang:?} {s} => {}", t(s))));
    }
    let tip = "赢了，IX 级进超战房，伤害打到同船平均 2.0 倍、裸经验全队第一，硬生生以下克上。";
    assert!(texts.contains(tip), "the tip of the report");
    set(Lang::En);
    let en = t(tip).into_owned();
    set(Lang::Zh);
    assert!(bad.is_empty(), "{} of {} × 3 not worded whole, such as {:#?}", bad.len(), texts.len(), &bad[..bad.len().min(12)]);
    assert_eq!(en, "Won (TIX in supership room) with 2.0× ship average damage and the team's top Base XP — true giant killer.");
}

/// A day of battles, each its lean, whether it was won and its tiers.
fn a_day(from: &str, rows: &[(Option<f64>, u8, Option<TierRoom>)]) -> Card {
    let rows = rows.iter().map(|&(wo, win, room)| Brief { wo, win, room, ..Default::default() }).collect();
    Card { from: from.into(), total: Group { win: 50.0, ..Default::default() }, rows, ..Default::default() }
}
/// The lines of `say`, their bold parts not told apart.
fn said_lines(c: &Card) -> Vec<String> {
    say(c).into_iter().map(|line| line.into_iter().map(|r| r.0).collect()).collect()
}
/// `say` of a day, and how each other language words it.
fn said(c: &Card) -> (String, [String; 3]) {
    use crate::lang::{set, t, Lang};
    let lines = said_lines(c);
    let zh = lines.join("\n");
    let to = [Lang::En, Lang::Ja, Lang::Tw].map(|lang| {
        set(lang);
        let to = lines.iter().map(|l| t(l)).collect::<Vec<_>>().join("\n");
        set(Lang::Zh);
        assert!(to != zh && (lang != Lang::En || !to.chars().any(|c| ('\u{3000}'..='\u{ffef}').contains(&c))), "{lang:?}: {to}");
        to
    });
    (zh, to)
}

#[test]
fn the_rooms_that_leaned_are_told_by_how_they_went() {
    let (good, bad) = (|win| (Some(0.7), win, None), |win| (Some(0.3), win, None));
    for (rows, zh, en) in [
        (vec![good(1), good(1), good(1), bad(0)], "顺风 3 局全赢，逆风 1 局输了。", "3 favored (all won), 1 uphill (lost)."),
        (vec![good(1), good(0), good(1), bad(0), bad(0)], "顺风 3 局赢 2 局，逆风 2 局全输。", "3 favored (2 won), 2 uphill (all lost)."),
        (vec![bad(1), bad(0)], "逆风 2 局赢 1 局。", "2 uphill (1 won)."),
        (vec![good(0), good(0), bad(1), bad(1)], "顺风 2 局全输，逆风 2 局全赢。", "2 favored (all lost), 2 uphill (all won)."),
        (vec![good(0), bad(1), (Some(0.5), 1, None)], "顺风 1 局输了，逆风 1 局赢了。", "1 favored (lost), 1 uphill (won)."),
    ] {
        let (got, [to, ..]) = said(&a_day("2026-12-24T20:00:00", &rows));
        assert_eq!((got.as_str(), to.as_str()), (zh, en));
    }
    // even rooms only: nothing to say of them
    assert!(say(&a_day("2026-12-24T20:00:00", &[(Some(0.5), 1, None)])).is_empty());
}

#[test]
fn rooms_two_tiers_apart_are_joked_about_in_turn() {
    let up = TierRoom { my: 8, top: 10, min: 8, higher: 4 };
    let top = TierRoom { my: 10, top: 10, min: 8, higher: 0 };
    let even = TierRoom { my: 10, top: 10, min: 10, higher: 0 };
    let day = |date: usize, rooms: [TierRoom; 3], win: u8| a_day(&format!("2026-12-{:02}T20:00:00", date + 1), &rooms.map(|r| (None, win, Some(r))));
    for (rooms, start, jokes) in [
        ([up, even, even], "3 局里 1 局被抓去高级房当壮丁", TIER_COPY[0]),
        ([up, up, even], "3 局里 2 局被抓去高级房当壮丁", TIER_COPY[1]),
        ([top, even, even], "3 局里 1 局当班长", TIER_COPY[2]),
        ([up, top, even], "3 局里 1 局当壮丁、1 局当班长", TIER_COPY[3]),
    ] {
        // a week tells each of the seven once
        let mut week: Vec<String> = (0..7).map(|d| said(&day(d, rooms, 0)).0).collect();
        let mut all: Vec<String> = jokes.iter().map(|j| format!("{start}，{j}。")).collect();
        week.sort();
        all.sort();
        assert_eq!(week, all);
    }
    // the line the day's wins call for takes one turn of eight
    let cell = Some(Lean { cell: Some([4, 1]), ..Lean::default() });
    for (rooms, won, win, lean, roast) in [
        ([up, up, even], 0, 0.0, cell, "双重坐牢"),
        ([up, up, even], 1, 100.0, None, "硬骨头"),
        ([top, top, even], 0, 0.0, None, "怪不了 WG"),
        ([top, top, even], 1, 100.0, None, "降维打击"),
    ] {
        let told: Vec<String> = (0..8).map(|d| said(&Card { lean, total: Group { win, ..Default::default() }, ..day(d, rooms, won) }).0).collect();
        assert_eq!(told.iter().filter(|s| s.contains(roast)).count(), 1, "{told:?}");
        // the tiers start a line, after the cell's joke when there is one
        assert!(told.iter().all(|s| s.lines().count() == 1 + usize::from(lean.is_some())), "{told:?}");
    }
    // the cell's joke runs on after how the rooms went, their tiers have the second line
    let both = Card { lean: cell, ..a_day("2026-12-24T20:00:00", &[(Some(0.7), 1, Some(top)), (Some(0.3), 0, Some(even)), (Some(0.3), 0, Some(even))]) };
    said(&both);
    let lines = said_lines(&both);
    assert!(lines.len() == 2 && lines[0].starts_with("顺风 1 局赢了，逆风 2 局全输。") && lines[0].matches('。').count() == 2 && lines[1].starts_with("3 局里 1 局当班长，"), "{lines:?}");
}
