use super::*;
use crate::expected::Expected;

const NOW: &str = "20261225_200000";

fn row(i: u32, rank: u32, damage: f64, kills: u32, win: bool) -> Row {
    serde_json::from_value(serde_json::json!({
        "account": 77, "region": "EU", "id": format!("202612{:02}_{:02}0000", 1 + i / 20, i % 20), "start": "", "mode": "pvp",
        "version": "15.11", "map": "", "ship": "10", "win": win, "draw": false, "duration": 900.0, "damage": damage,
        "xp": 1000, "xpw": 1500, "kills": kills, "alive": true, "life": 900., "shots": 50, "hits": 20, "div": 1,
        "kills_by": {}, "rank": rank, "team_n": 12, "left": [1, 1], "lost7": [0, 0]
    }))
    .unwrap()
}
fn good() -> Vec<Row> {
    (0..30).map(|i| row(i, 1, 120_000., 3, true)).collect()
}
fn bad() -> Vec<Row> {
    (0..30).map(|i| row(i, 12, 10_000., 0, false)).collect()
}
fn table() -> ExpectedMap {
    [("10".to_owned(), Expected { damage: 60_000., frags: 1., win_rate: 50. })].into()
}
fn who(win_rate: Option<f64>) -> Who {
    Who { region: Region::Eu, account: 77, win_rate, estimate: None }
}
fn say(who: Who, all: bool, rows: &[Row], openings: &HashMap<String, f64>) -> f64 {
    correction(who, all, NOW, rows, |_| false, openings, &table())
}
fn folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("potato-recorder-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn good_battles_raise_the_chance_bad_ones_lower_it_and_none_leaves_it() {
    if radar_model_sys::is_stub() { return; }
    let none = HashMap::new();
    for (who, all) in [(who(None), false), (who(Some(50.)), false), (who(None), true), (who(Some(50.)), true)] {
        assert_eq!(say(who, all, &[], &none), 0.);
        let (up, down) = (say(who, all, &good(), &none), say(who, all, &bad(), &none));
        assert!(up > 0. && down < 0. && up < 1. && down > -1., "{who:?} {all} {up} {down}");
    }
    // an open profile tells most of it already; a hidden one nothing
    assert!(say(who(None), false, &good(), &none) > 2. * say(who(Some(50.)), false, &good(), &none));
    // the same battles say less of someone whose win rate promises them
    assert!(say(who(Some(65.)), false, &good(), &none) < say(who(Some(45.)), false, &good(), &none));
    // no win rate to go by, no account to go by
    assert_eq!(say(who(Some(f64::NAN)), false, &good(), &none), 0.);
    assert_eq!(say(Who { account: 0, ..who(None) }, true, &good(), &none), 0.);
}

#[test]
fn only_the_accounts_own_finished_random_battles_count() {
    if radar_model_sys::is_stub() { return; }
    let none = HashMap::new();
    let change = |f: fn(&mut Row)| {
        let mut rows = good();
        rows.iter_mut().for_each(f);
        rows
    };
    let out = [
        change(|r| r.mode = "ranked".into()),
        change(|r| r.draw = true),
        change(|r| r.owner_inferred = true),
        change(|r| r.account = None),
        change(|r| r.id = r.id.replace("202612", "202701")), // later than this battle
        vec![{
            let mut r = row(0, 1, 120_000., 3, true);
            r.id = "20261225_195000".into(); // 900 s long: still being fought
            r
        }],
    ];
    for (i, rows) in out.iter().enumerate() {
        for all in [false, true] {
            assert_eq!(say(who(None), all, rows, &none), 0., "{i} {all}");
        }
    }
    // battles a random battle was padded with bots in
    assert_eq!(correction(who(None), false, NOW, &good(), |_| true, &none, &table()), 0.);
    // other accounts and realms: only with 共享个人修正
    for rows in [change(|r| r.account = Some(78)), change(|r| r.region = Some(Region::Asia))] {
        assert_eq!(say(who(None), false, &rows, &none), 0.);
        assert!(say(who(None), true, &rows, &none) > 0.);
    }
    // the order of the rows and a row twice change nothing
    let mut twice = good();
    twice.extend(good());
    twice.reverse();
    assert_eq!(say(who(None), false, &twice, &none), say(who(None), false, &good(), &none));
    // a ship without a usual damage says nothing of the level
    assert_eq!(say(who(None), false, &change(|r| r.ship = "missing".into()), &none), 0.);
}

#[test]
fn results_against_the_openings_count_for_a_hidden_profile_only() {
    if radar_model_sys::is_stub() { return; }
    let none = HashMap::new();
    let opened = |rows: &[Row], p: f64| -> HashMap<String, f64> { rows.iter().map(|r| (r.id.clone(), p)).collect() };
    let mixed = |win: bool| -> Vec<Row> { (0..30).map(|i| row(i, 6, 60_000., 1, win)).collect() };
    for all in [false, true] {
        let hidden = |rows: &[Row], openings: &HashMap<String, f64>| say(who(None), all, rows, openings);
        let (won, lost) = (mixed(true), mixed(false));
        assert!(hidden(&won, &opened(&won, 0.5)) > hidden(&won, &none) + 0.05);
        assert!(hidden(&lost, &opened(&lost, 0.5)) < hidden(&lost, &none) - 0.05);
        // won as the model said they would be: little more is learned than from an even chance won
        assert!(hidden(&won, &opened(&won, 0.95)) < hidden(&won, &opened(&won, 0.5)));
        // the worst case stays within bounds
        assert!(hidden(&good(), &opened(&good(), 0.01)) < 1. && hidden(&bad(), &opened(&bad(), 0.99)) > -1.);
        // H2 of the review of 2026-12-26: with an open profile this part made the forecast worse
        for rows in [&won, &lost] {
            assert_eq!(say(who(Some(52.)), all, rows, &opened(rows, 0.5)), say(who(Some(52.)), all, rows, &none));
        }
    }
}

/// The user, 2026-12-26: "隐藏玩家和个人估计会重复计算，这点应该修". The estimate of his hidden record comes from the same
/// battles: what it has said is not said again.
#[test]
fn what_the_estimate_of_a_hidden_record_says_is_not_counted_again() {
    if radar_model_sys::is_stub() { return; }
    let known = |pr: f64, added: f64| Who { estimate: Some((pr, added)), ..who(None) };
    let none = HashMap::new();
    let opened = |rows: &[Row]| -> HashMap<String, f64> { rows.iter().map(|r| (r.id.clone(), 0.5)).collect() };
    for all in [false, true] {
        let level = |who| say(who, all, &good(), &none);
        // the higher he is put already, the less is left to add, down to taking some back
        let left: Vec<f64> = [900., 1500., 2100., 2700., 9000.].iter().map(|&pr| level(known(pr, 0.))).collect();
        assert!(left.is_sorted_by(|a, b| a > b) && left[0] > 0. && left[4] < 0., "{left:?}");
        assert!(level(known(2100., 0.)) < level(who(None)));
        // battles won that the estimate has raised the chance for: less is left of them too
        let won: Vec<Row> = (0..30).map(|i| row(i, 6, 60_000., 1, true)).collect();
        let results = |added| say(known(1500., added), all, &won, &opened(&won));
        assert!(results(0.) > results(0.2) && results(0.2) > results(0.4));
        // an open profile has no such estimate
        assert_eq!(say(Who { win_rate: Some(52.), ..known(2700., 0.4) }, all, &won, &none), say(who(Some(52.)), all, &won, &none));
    }
}

#[test]
fn it_is_whole_for_two_minutes_and_gone_after_ten() {
    if radar_model_sys::is_stub() { return; }
    let at = |sec: f64| model::own_at(0.4, sec);
    assert!([-60., 0., 60., 120.].iter().all(|&s| (at(s) - 0.4).abs() < 1e-12));
    assert!((120..600).all(|s| at(f64::from(s + 1)) < at(f64::from(s)) && at(f64::from(s)) > 0.));
    assert!([600., 900., 1200.].iter().all(|&s| at(s) == 0.));
    assert_eq!(model::own_at(-0.4, 200.), -at(200.));
}

#[test]
fn openings_are_only_added_to_and_each_battle_once() {
    let dir = folder("file");
    let file = dir.join(FILE);
    let open = |id: &str, p: f64| Opening::new(id, p);
    assert!(openings(&file).is_empty());
    assert_eq!(add(&file, vec![open("20261220_010000", 0.4)]).unwrap(), 1);
    assert_eq!(add(&file, vec![open("20261220_010000", 0.9), open("20261221_010000", 0.6)]).unwrap(), 1);
    let two: HashMap<String, f64> = [("20261220_010000".to_owned(), 0.4), ("20261221_010000".to_owned(), 0.6)].into();
    assert_eq!(openings(&file), two);
    // a line cut off by a crash costs itself, not the one after it
    let whole = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{whole}{{\"id\":\"20261222_0")).unwrap();
    assert_eq!(add(&file, vec![open("20261223_010000", 0.7)]).unwrap(), 1);
    assert!(std::fs::read_to_string(&file).unwrap().starts_with(&whole));
    assert_eq!(openings(&file).len(), 3);
    // another model's openings are neither used nor brought in, and do not stand in the way of today's
    let other = Opening { model: "0000000000000000".into(), ..open("20261224_010000", 0.2) };
    assert_eq!(add(&file, vec![other.clone()]).unwrap(), 0);
    std::fs::write(&file, format!("{}\n", serde_json::to_string(&other).unwrap())).unwrap();
    assert!(openings(&file).is_empty());
    assert_eq!(add(&file, vec![open("20261224_010000", 0.3)]).unwrap(), 1);
    assert_eq!(openings(&file)["20261224_010000"], 0.3);
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn a_file_that_cannot_be_read_is_left_as_it_is() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = folder("locked");
    let file = dir.join(FILE);
    let mine = vec![Opening::new("20261220_010000", 0.4)];
    assert_eq!(add(&file, mine).unwrap(), 1);
    let before = std::fs::read(&file).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
    let new = || vec![Opening::new("20261221_010000", 0.6)];
    assert!(add(&file, new()).is_err());
    drop(held);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // and it can be tried again
    assert_eq!((add(&file, new()).unwrap(), openings(&file).len()), (1, 2));
    // no plain file: nothing is written through it
    std::fs::create_dir(dir.join("folder")).unwrap();
    assert!(add(&dir.join("folder"), new()).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
