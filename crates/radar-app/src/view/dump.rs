//! Not a check by itself: every drawing command, hit and tip of many rosters, a line a page, to hold two builds against
//! RADAR_DUMP="<out.txt>[|<log.pack>…]" cargo nextest run --workspace --run-ignored only -E 'test(every_roster_as_commands)'
//! writes it where there is none; where there is one it compares, numbers to 0.001, and lists the pages that differ in <out>.diff.txt.
use super::tests::*;
use super::*;
use std::io::{BufRead, Write};

fn moment(log: &str, sec: f64) -> Model {
    let path = std::path::Path::new(log);
    let bytes = radar_core::history::read_log(path.parent().unwrap(), &path.file_stem().unwrap().to_string_lossy()).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let mut lines = text.lines();
    let first: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let mut m = Model { battle: Some(serde_json::from_value(first["battle"].clone()).unwrap()), ..Default::default() };
    lines.filter_map(|l| serde_json::from_str::<Frame>(l).ok()).take_while(|f| f.live.sec.is_none_or(|s| s <= sec)).for_each(|f| m.add(f));
    m
}

fn models(logs: &[&str]) -> Vec<(String, Model)> {
    let before = || Model { battle: Some(fixture()), ..Default::default() };
    let mut live = before();
    play(&mut live);
    let mut out = vec![("before".to_string(), before()), ("live".into(), live), ("combat".into(), with_combat()), ("lineup".into(), with_lineup())];
    for mode in ["ranked", "clan", "pve"] {
        for settled in [false, true] {
            let mut m = before();
            m.battle.as_mut().unwrap().mode = mode.into();
            if settled {
                play(&mut m);
                m.did.iter_mut().enumerate().for_each(|(i, d)| (d.xp, d.exact) = (Some(900.0 + 37.0 * i as f64), true));
                m.ended = true;
            }
            out.push((format!("{mode}-{settled}"), m));
        }
    }
    for settled in [false, true] {
        let mut m = Model { battle: Some(super::shots::ranked()), ..Default::default() };
        if settled {
            play(&mut m);
            m.did.iter_mut().enumerate().for_each(|(i, d)| d.xp = Some(900.0 + 37.0 * i as f64));
            m.ended = true;
        }
        out.push((format!("ranked-data-{settled}"), m));
    }
    for log in logs {
        for sec in [-1.0, 600.0, 99999.0] {
            out.push((format!("{}-{sec}", std::path::Path::new(log).file_stem().unwrap().to_string_lossy()), moment(log, sec)));
        }
    }
    out
}

/// Where two lines first differ, numbers no further apart than 0.001 taken as the same.
fn differs(a: &str, b: &str) -> Option<String> {
    let parts = |s: &str| -> Vec<String> { s.split_inclusive([' ', ',', '(', ')', '[', ']', '{', '}']).map(str::to_string).collect() };
    let (a, b) = (parts(a), parts(b));
    let number = |s: &str| s.trim_end_matches([' ', ',', '(', ')', '[', ']', '{', '}']).parse::<f64>().ok();
    let at = (0..a.len().max(b.len())).find(|&i| match (a.get(i), b.get(i)) {
        (Some(x), Some(y)) => x != y && !matches!((number(x), number(y)), (Some(x), Some(y)) if (x - y).abs() <= 0.001),
        _ => true,
    })?;
    let near = |v: &[String]| v[at.saturating_sub(24).min(v.len())..(at + 12).min(v.len())].concat();
    Some(format!("was {}\n    is {}", near(&a), near(&b)))
}

#[test]
#[ignore = "RADAR_DUMP"]
fn every_roster_as_commands() {
    let Ok(arg) = std::env::var("RADAR_DUMP") else { return };
    let mut arg = arg.split('|');
    let out = std::path::PathBuf::from(arg.next().unwrap());
    let holes = [Some(Fig::Pr), None, Some(Fig::Dealt), Some(Fig::Hp), Some(Fig::Karma), Some(Fig::Score)];
    let own = [Some(Fig::LiveXp), Some(Fig::Win), None, Some(Fig::Ratio), None, None];
    // something noted of every third player
    let people: serde_json::Map<_, _> = fixture().everyone().step_by(3).filter_map(|p| Some((p.account_id.clone()?, serde_json::json!({ "tags": ["大佬"] })))).collect();
    let notes: radar_core::notes::Notes = serde_json::from_value(serde_json::json!({ "people": people })).unwrap();
    let mut views = Vec::new();
    for w in [440.0, 560.0, 700.0, 840.0, 960.0, 1060.0, 1148.0, 1230.0, 1400.0, 1920.0] {
        for ape in [true, false] {
            for group in [None, Some(false)] {
                for (n, figs, figs_live) in [("account", FIGS, None), ("ship", ship_first(), Some(own)), ("holes", holes, Some(holes))] {
                    let prefs = Prefs { ape, group, figs, figs_live, ..Default::default() };
                    let v = View { tab: Tab::Roster, size: (w, 1500.0), scale: 1.0, prefs, ..Default::default() };
                    let name = format!("{w} ape={ape} group={group:?} {n}");
                    views.push((name.clone(), v));
                    if w == 1060.0 || w == 560.0 {
                        views.push((format!("{name} en"), View { prefs: Prefs { lang: Lang::En, ..prefs }, ..v }));
                        views.push((format!("{name} dark"), View { prefs: Prefs { dark: true, ..prefs }, ..v }));
                        views.push((format!("{name} open"), View { open: Some((true, 2)), hover: Some(Hit::Player(false, 1)), ..v }));
                        for (score, by) in [(Rating::Strength, SortBy::Centre), (Rating::Account, SortBy::Fig(Fig::Win)), (Rating::Ship, SortBy::Pull)] {
                            views.push((format!("{name} {score:?} {by:?}"), View { prefs: Prefs { score, sort: Some((by, true)), ..prefs }, ..v }));
                        }
                    }
                }
            }
        }
    }
    let mut base = std::fs::File::open(&out).ok().map(|f| std::io::BufReader::new(f).lines());
    let mut write = base.is_none().then(|| std::io::BufWriter::new(std::fs::File::create(&out).unwrap()));
    let (mut pages, mut different) = (0, Vec::new());
    for (battle, m) in models(&arg.collect::<Vec<_>>()) {
        for (name, v) in &views {
            let v = View { order: Order::keep(None, &m, v, 0.0, false), ..*v };
            let p = page(&m, &Lists { notes: Some(&notes), ..Lists::default() }, &v, &super::shots::Approx);
            let line = format!("{battle} {name}: {:?} {:?} {:?} {}", p.scene, p.hits, p.tips, p.wanted);
            assert!(!line.contains('\n'));
            pages += 1;
            if let Some(w) = &mut write {
                writeln!(w, "{line}").unwrap();
            } else if let Some(at) = differs(&base.as_mut().unwrap().next().unwrap().unwrap(), &line) {
                different.push(format!("{battle} {name}\n    {at}"));
            }
        }
    }
    crate::lang::set(Lang::Zh);
    println!("{pages} pages");
    let list = out.with_extension("diff.txt");
    std::fs::write(&list, different.join("\n")).unwrap();
    assert!(different.is_empty(), "{} of {pages} pages differ, see {}", different.len(), list.display());
}
