use super::*;
use crate::expected::Expected;

fn row(id: &str, damage: f64) -> Row {
    serde_json::from_value(serde_json::json!({
        "account": 77, "region":"EU", "id": id, "start": "", "mode": "pvp", "version": "15.11", "map": "",
        "ship": "10", "win": true, "draw": false, "duration": 900.0, "damage": damage,
        "xp": 1000, "xpw": 1500, "kills": 1, "alive": true, "life": 900., "shots": 50, "hits": 20, "div": 1,
        "kills_by": {}, "rank": 1, "team_n": 12, "left": [1, 1], "lost7": [0, 0]
    })).unwrap()
}

fn target(c: &Catalog) -> Ship {
    let mut ship = c.get("10");
    ship.kind = "Battleship".into();
    ship.tier = 10;
    ship
}

fn table() -> ExpectedMap {
    ["10", "3321837392", "4277056880"]
        .map(|id| {
            (
                id.to_owned(),
                Expected {
                    damage: 50000.,
                    frags: 1.,
                    win_rate: 50.,
                },
            )
        })
        .into()
}

#[test]
fn hidden_all_history_is_owner_only_past_deduplicated_and_independent_of_seats() {
    if radar_model_sys::is_stub() { return; }
    let catalog = Catalog::load(None);
    let target = target(&catalog);
    let run = |rows: &[Row]| {
        learn(
            rows,
            Region::Eu,
            77,
            "20261221_010000",
            &target,
            &catalog,
            &table(),
        )
    };
    let old = row("20220101_010000", 100000.);
    let mut noise = vec![
        row("20261221_010000", 0.),
        row("20261222_010000", 0.),
        row("20240101_010000", 0.),
        row("20240102_010000", 0.),
        row("20240103_010000", 0.),
        row("20240104_010000", 0.),
        row("20240105_010000", 0.),
    ];
    noise[2].account = Some(55);
    noise[3].region = Some(Region::Asia);
    noise[4].mode = "ranked".into();
    noise[5].region = None;
    noise[6].ship = "missing".into();
    let mut guessed = row("20230101_010000", 100000.);
    guessed.owner_inferred = true;
    noise.push(guessed);
    noise.push(row("20261221_005500", 200000.)); // began earlier but not settled yet
    assert!(run(&noise).is_none());
    noise.extend([old.clone(), old.clone()]);
    let v = run(&noise).unwrap();
    assert_eq!(run(&[old]), Some(v));
    assert_eq!((v.games, v.class_games, v.ship_games), (1, 1, 1));
    assert!(v.damage_ratio.is_some_and(|x| x > 1.)); // twice the expected damage, once
    let mut same = row("20220102_010000", 100000.);
    same.ship = "3321837392".into();
    let mut other = row("20220103_010000", 50000.);
    other.ship = "4277056880".into();
    noise.extend([same, other]);
    let v = run(&noise).unwrap();
    assert_eq!((v.games, v.class_games, v.ship_games), (3, 2, 1));
    assert!(v.damage_ratio.is_some_and(|x| x > 1. && x < 2.));
    assert!(learn(&noise, Region::Eu, 77, "", &target, &catalog, &table()).is_none());
}

#[test]
fn hidden_learning_is_time_sorted_and_follows_the_later_battles() {
    if radar_model_sys::is_stub() { return; }
    let c = Catalog::load(None);
    let ship = target(&c);
    let mut rows: Vec<_> = (0..100)
        .map(|i| {
            row(
                &format!("20220101_{:02}{:02}00", i / 60, i % 60),
                if i < 50 { 0. } else { 100000. },
            )
        })
        .collect();
    let fit = |r: &[Row]| learn(r, Region::Eu, 77, "20261221_010000", &ship, &c, &table()).unwrap();
    let original = fit(&rows);
    let rising = original.damage_ratio.unwrap();
    rows.reverse();
    assert_eq!(fit(&rows), original);
    for row in &mut rows {
        row.damage = 100000. - row.damage;
    }
    let falling = fit(&rows).damage_ratio.unwrap();
    assert!(0. < falling && falling < 1. && 1. < rising && rising < 2., "{falling} {rising}");
}

#[test]
fn hidden_prior_blends_own_class_only_and_keeps_damage_and_counts() {
    if radar_model_sys::is_stub() { return; }
    let p = 2400;
    let mut ship = target(&Catalog::load(None));
    assert_eq!(prior(p, &ship, None).unwrap().pr, 2400.);
    let local = Estimate {
        pr: 1800.,
        games: 100,
        class_games: 20,
        ship_games: 5,
        damage_ratio: Some(1.4),
    };
    let mixed = prior(p, &ship, Some(local)).unwrap();
    assert!(1800. < mixed.pr && mixed.pr < 2400., "{mixed:?}");
    assert_eq!(Estimate { pr: local.pr, ..mixed }, local);
    // battles of other classes alone say nothing of this one
    let none = Estimate { class_games: 0, ship_games: 0, ..local };
    assert_eq!(prior(p, &ship, Some(none)).unwrap().pr, 2400.);
    ship.tier = 8;
    assert!(prior(p, &ship, None).is_none());
    ship.tier = 10;
    assert!(prior(0, &ship, None).is_none());
    for kind in ["Submarine", "Destroyer"] {
        ship.kind = kind.into();
        assert!(prior(p, &ship, None).is_none());
    }
}
