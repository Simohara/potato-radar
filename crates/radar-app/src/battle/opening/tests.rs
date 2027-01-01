use super::*;

fn sample(n: f64, b: f64, score: f64, f: f64) -> Player {
    let mut player: Player = serde_json::from_value(serde_json::json!({
        "name":"same", "is_self":false, "status":"ready", "flags":{},
        "ship":{"id":"10", "kind":"Battleship", "name":"Ship"},
        "overall":{"battles":n, "win_rate":100.},
        "ship_stats":{"battles":b, "win_rate":100., "avg_damage":0.},
        "score":score
    }))
    .unwrap();
    player.p13 = Some(Card { value: f, band: 6, tag: None });
    player
}

fn game(enemies: Vec<Player>) -> Battle {
    let mut b: Battle = serde_json::from_str(r#"{"map":"","date_time":"","allies":{"players":[]},"enemies":{"players":[]},"win":{},"mode":"pvp"}"#).unwrap();
    b.enemies.players = enemies;
    b
}

#[test]
fn one_win_cannot_displace_a_veteran_on_a_new_ship() {
    let b = game(vec![sample(1., 1., 2300., 0.8), sample(2001., 0., 1827., 0.6)]);
    let Opening { hard, soft, .. } = Opening::new(&b);
    assert_eq!(hard.len(), 1);
    assert!(std::ptr::eq(hard[0], &b.enemies.players[1]));
    assert!(soft.is_empty());
}

fn figure(p: Player, compact: bool) -> String {
    let b = game(vec![p]);
    Opening::new(&b).figure(&b.enemies.players[0], compact)
}

#[test]
fn sample_protection_does_not_erase_input_or_conflate_zero_with_missing() {
    let mut p = sample(1., 1., 2100., 0.8);
    assert!(small_sample(&p));
    assert_eq!(display_card(&p), None);
    assert_eq!(p.p13.unwrap().value, 0.8);
    assert!(!grade_history(&p, Some(20.)));
    for n in [0., -1., 2.5, f64::INFINITY, f64::NAN] {
        p.overall.as_mut().unwrap().battles = n;
        assert!(account_games(&p).is_none() && ship_games(&p).is_none() && !small_sample(&p));
    }
    p.overall.as_mut().unwrap().battles = 20.;
    assert_eq!(display_card(&p), p.p13);
    for d in [None, Some(19.), Some(20.5), Some(f64::INFINITY), Some(f64::NAN)] {
        assert!(!grade_history(&p, d));
    }
    assert!(grade_history(&p, Some(20.)));
    assert!(!enough_history(&p));
    p.overall.as_mut().unwrap().battles = 300.;
    assert!(enough_history(&p));
    p.flags.novice = true;
    assert!(!enough_history(&p));
    p.flags.novice = false;
    p.is_self = true;
    assert!(enough_history(&p));
    p.is_self = false;
    p.p13.as_mut().unwrap().band = 7;
    assert!(display_card(&p).is_none());
    p.overall = None;
    assert!(!grade_ship(&p));
}

#[test]
fn opening_half_points_agree_with_the_roster_without_promoting_a_rounded_score() {
    let b = game(vec![sample(600., 0., 1800.5, 0.5), sample(20., 0., 1299.9, 0.5)]);
    let o = Opening::new(&b);
    assert_eq!(o.hard.len(), 1);
    let p = o.hard[0];
    assert_eq!(super::super::int(p.score), "1,801");
    assert_eq!(o.figure(p, true), "单船1801");
    assert_eq!(o.figure(p, false), "单船表现 1801 · 敌方可评第 1");
    assert_eq!(o.row(p).unwrap().label().unwrap(), "老手新船·单船1801");
    assert!(o.watch.is_empty());
}

#[test]
fn eligibility_uses_the_unrounded_account_cut_and_never_requires_ship_games() {
    for (n, s, f, hard, watch) in [
        (1., 2300., 0.8, false, false),
        (2., 2000., WATCH_CUT - 0.000001, false, false),
        (4., 1000., WATCH_CUT, false, true),
        (5., 1300., STRONG_CUT, false, true),
        (14., 1300., STRONG_CUT - 0.000001, false, false),
        (15., 1300., 0.4, true, false),
        (19., 1200., STRONG_CUT, true, false),
        (19., 1299.9, STRONG_CUT - 0.00001, false, false),
        (20., 1300., 0.5, true, false),
        (60., 1149.999, 0.55, false, false),
        (60., 1150., 0.5, true, false),
        (99., 1003.75, 0.4, true, false),
        (99., 1003.74, 0.4, false, false),
        (99., 100., STRONG_CUT, true, false),
        (100., 100., 0.1, true, false),
    ] {
        let b = game(vec![sample(n, 0., s, f)]);
        let o = Opening::new(&b);
        assert_eq!((!o.hard.is_empty(), !o.watch.is_empty()), (hard, watch), "{n} {s} {f}");
    }
    for mut p in [sample(15., 0., 1200., 0.8), sample(4., 0., 2200., 0.8)] {
        for bad in [None, Some(Card { value: 0.8, band: 7, tag: None }), Some(Card { value: f64::NAN, band: 0, tag: None })] {
            p.p13 = bad;
            let b = game(vec![p.clone()]);
            let o = Opening::new(&b);
            assert!(o.hard.is_empty() && o.watch.is_empty());
        }
    }
}

#[test]
fn stable_ties_refill_and_overflow_do_not_reassign_the_bottom_two() {
    let regular = sample(400., 30., 1700., 0.56);
    for n in 0usize..=12 {
        let b = game(vec![regular.clone(); n]);
        let o = Opening::new(&b);
        let cap = n.div_ceil(2).min(3);
        assert_eq!((o.hard.len(), o.watch.len(), o.soft.len(), o.visible(2).0.len()), (cap, 0, (n - cap).min(2), cap.min(2)));
        for (p, expected) in o.hard.iter().zip(&b.enemies.players) {
            assert!(std::ptr::eq(*p, expected));
        }
        for (p, expected) in o.soft.iter().zip(b.enemies.players.iter().rev()) {
            assert!(std::ptr::eq(*p, expected));
        }
    }
    let b = game(vec![
        sample(1., 0., 2200., 0.7),
        sample(2., 0., 1900., WATCH_CUT),
        regular.clone(),
        regular,
        sample(300., 1., 1600., 0.6),
        sample(15., 0., 1500., STRONG_CUT),
        sample(5., 0., 1400., STRONG_CUT + 0.025),
    ]);
    let o = Opening::new(&b);
    let seats = |v: &[&Player]| v.iter().map(|p| b.enemies.players.iter().position(|q| std::ptr::eq(*p, q)).unwrap()).collect::<Vec<_>>();
    assert_eq!(seats(&o.hard), [2, 3, 4]);
    assert_eq!(seats(o.visible(2).0), [2, 3]);
    assert!(o.visible(2).1.is_empty());
    assert_eq!(seats(o.visible(4).1), [1]);
    assert_eq!(seats(&o.watch), [1, 5, 6]);
    assert!(o.soft.is_empty());
    assert_eq!(o.figure(o.watch[0], true), "少场靠前·单船1900");
    assert_eq!(o.figure(o.watch[1], true), "疑似转生·单船1500");
}

#[test]
fn opening_highlight_uses_the_higher_raw_band_and_damage_on_ties() {
    let mut p = sample(600., 86., 1827., 0.61);
    for (kind, wr, ratio, expected) in [
        ("Destroyer", 54.9, 1.20, "场均 13.2万"),
        ("Battleship", 55., 1.1999, "胜率 55.0%"),
        ("Cruiser", 68.6, 1.3999, "胜率 68.6%"),
        ("AirCarrier", 68.6, 1.40, "场均 13.2万"),
        ("Destroyer", 59.99, 1.20, "场均 13.2万"),
        ("Battleship", 70., 1.699, "胜率 70.0%"),
        ("Submarine", 70., 1.70, "场均 13.2万"),
    ] {
        p.ship.kind = kind.into();
        let s = p.ship_stats.as_mut().unwrap();
        s.win_rate = Some(wr);
        s.avg_damage = Some(132000.);
        s.damage_ratio = Some(ratio);
        assert_eq!(figure(p.clone(), false), format!("本船 86 场 · {expected}"));
        assert_eq!(figure(p.clone(), true), expected);
    }
}

#[test]
fn opening_highlight_requires_enough_evidence_and_uses_valid_alternatives() {
    let mut p = sample(600., 19., 1827., 0.65);
    let s = p.ship_stats.as_mut().unwrap();
    s.avg_damage = Some(132000.);
    s.damage_ratio = Some(1.4);
    s.damage_ratio_adj = Some(1.19);
    assert_eq!(figure(p.clone(), false), "单船表现 1827 · 敌方可评第 1");
    p.ship_stats.as_mut().unwrap().damage_ratio_adj = Some(1.2);
    assert_eq!(figure(p.clone(), false), "本船 19 场 · 场均 13.2万");
    p.ship.lesta = true;
    assert_eq!(figure(p.clone(), true), "单船1827");
    p.ship.lesta = false;
    p.ship_stats.as_mut().unwrap().battles = 4.;
    assert_eq!(figure(p.clone(), true), "单船1827");
    let s = p.ship_stats.as_mut().unwrap();
    s.battles = 20.;
    s.avg_damage = None;
    s.win_rate = Some(55.);
    assert_eq!(figure(p.clone(), true), "胜率 55.0%");
    let s = p.ship_stats.as_mut().unwrap();
    s.win_rate = Some(f64::NAN);
    s.avg_damage = Some(132000.);
    s.damage_ratio = Some(f64::INFINITY);
    assert_eq!(figure(p.clone(), true), "单船1827");
    p.ship_stats.as_mut().unwrap().damage_ratio = Some(1.2);
    assert_eq!(figure(p, true), "场均 13.2万");
}

#[test]
fn opening_evidence_follows_the_original_order_and_the_actual_gate() {
    let b = game(vec![
        sample(1., 1., 2500., 0.7),
        sample(300., 0., 1827., 0.6),
        sample(30., 0., 1100., STRONG_CUT),
        sample(10., 1., 1000., 0.3),
    ]);
    let o = Opening::new(&b);
    assert_eq!(o.figure(o.hard[0], false), "单船表现 1827 · 敌方可评第 2");
    assert_eq!(o.figure(o.hard[1], false), "历史实力达标 · 单船表现 1100");
    assert_eq!(o.figure(o.hard[1], true), "实力达标·单船1100");
}

#[test]
fn opening_highlight_precedes_a_reserve_or_reroll_reason() {
    for reroll in [true, false] {
        let mut seats = vec![sample(400., 30., 2100., 0.6); 3];
        seats.push(reserve(250., 30., 1700., 1680, reroll));
        seats[3].ship_stats.as_mut().unwrap().win_rate = Some(68.6);
        let b = game(seats);
        let o = Opening::new(&b);
        assert_eq!(o.figure(o.watch[0], false), "本船 30 场 · 胜率 68.6%");
        assert_eq!(o.figure(o.watch[0], true), "胜率 68.6%");
    }
}

#[test]
fn opening_missing_ship_history_uses_score_without_claiming_a_first_battle() {
    let mut p = sample(500., 0., 1827., 0.6);
    p.ship_stats = None;
    for mode in ["pvp", "ranked"] {
        let mut b = game(vec![p.clone()]);
        b.mode = mode.into();
        let o = Opening::new(&b);
        let player = o.hard[0];
        assert_eq!(o.figure(player, false), "单船表现 1827 · 敌方可评第 1");
        assert_eq!(o.figure(player, true), "单船1827");
    }
}

#[test]
fn opening_labels_distinguish_confirmed_rerolls_from_small_samples_and_absent_stats() {
    let badge = |p: Player| {
        let b = game(vec![p]);
        Opening::new(&b).row(&b.enemies.players[0]).unwrap().label().unwrap()
    };
    assert_eq!(badge(sample(2001., 0., 1827., 0.6)), "老手新船·单船1827");
    assert_eq!(badge(sample(299., 0., 1510., 0.5)), "新船·单船1510");
    assert_eq!(figure(sample(14., 4., 1543., STRONG_CUT), false), "疑似转生 · 单船与综合双高 · 单船1543");
    for n in [21., 299., 300.] {
        let mut p = sample(n, 0., 1750., 0.6);
        p.flags.reroll = true;
        assert_eq!(badge(p.clone()), "转生新船·单船1750");
        p.ship_stats = None;
        assert_eq!(badge(p), "转生·单船1750");
    }
    let mut p = sample(301., 0., 1700., 0.6);
    for b in [-1., 5.1, 302., f64::NAN, f64::INFINITY] {
        p.ship_stats.as_mut().unwrap().battles = b;
        assert_eq!(figure(p.clone(), true), "单船1700");
    }
    p.ship_stats = None;
    assert_eq!(figure(p, false), "单船表现 1700 · 敌方可评第 1");
    let mut p = sample(301., 20., 1700., 0.6);
    p.ship_stats.as_mut().unwrap().avg_damage = None;
    assert_eq!(figure(p.clone(), true), "胜率 100.0%");
    p.ship.kind = "Destroyer".into();
    p.ship_stats.as_mut().unwrap().win_rate = Some(101.);
    assert_eq!(figure(p, true), "单船1700");
}

fn output(p: Player) -> Damage {
    let b = game(vec![sample(900., 200., 2000., 0.6), p]);
    Opening::new(&b).row(&b.enemies.players[1]).unwrap().damage
}

#[test]
fn ship_output_requires_both_ratios_and_stays_separate_from_target_selection() {
    use Damage::*;
    let mut p = sample(400., 5., 1200., 0.5);
    for (b, d, z, expected) in [
        (0., 2., 1.5, Plain),
        (1., 2., 1.5, Plain),
        (4., 2., 1.5, Plain),
        (5., 1.44, 1.2, EarlyHigh),
        (5., 1.43, 1.2, Plain),
        (5., 0.56, 0.7, Plain),
        (5., 0.55, 0.7, EarlyLow),
        (10., 0.68, 0.7, Plain),
        (10., 0.67, 0.7, EarlyLow),
        (10., 1.32, 1.19, Plain),
        (10., 1.32, 1.2, EarlyHigh),
        (11., 1.9, 0.79, Plain),
        (11., 0.1, 0.8, Plain),
        (19., 1.9, 1.2, EarlyHigh),
        (20., 1.9, 1.2, Regular),
        (10., f64::INFINITY, 1.2, Plain),
        (10., 2., f64::NAN, Plain),
        (10., -1., 0.6, Plain),
    ] {
        let s = p.ship_stats.as_mut().unwrap();
        s.battles = b;
        s.damage_ratio = Some(d);
        s.damage_ratio_adj = Some(z);
        assert_eq!(output(p.clone()), expected, "{b} {d} {z}");
    }
    p.ship_stats.as_mut().unwrap().damage_ratio = None;
    assert_eq!(output(p.clone()), Plain);
    p.ship_stats.as_mut().unwrap().damage_ratio = Some(0.1);
    p.ship_stats.as_mut().unwrap().damage_ratio_adj = None;
    assert_eq!(output(p.clone()), Plain);
    p.ship_stats.as_mut().unwrap().damage_ratio_adj = Some(0.5);
    assert_eq!(output(p.clone()), EarlyLow);
    let b = game(vec![p.clone()]);
    assert_eq!(Opening::new(&b).row(&b.enemies.players[0]).unwrap().damage, Plain);
    p.ship.lesta = true;
    assert_eq!(output(p.clone()), Plain);
    p.ship.lesta = false;
    p.flags.reroll = true;
    assert_eq!(output(p.clone()), Plain);
    p.flags.reroll = false;
    p.p13.as_mut().unwrap().value = STRONG_CUT;
    assert_eq!(output(p.clone()), Plain);
    p.p13 = None;
    assert_eq!(output(p), Plain);
}

#[test]
fn only_current_random_enemy_rows_can_have_opening_hints() {
    let p = sample(2001., 5., 1827., 0.6);
    let mut b = game(vec![p.clone()]);
    b.allies.players.push(p.clone());
    let none = |b: &Battle| {
        let o = Opening::new(b);
        assert!(o.row(&b.enemies.players[0]).is_none());
        assert!(o.watch.is_empty());
    };
    for mode in ["ranked", "clan", "pve"] {
        b.mode = mode.into();
        none(&b);
        assert_eq!(Opening::new(&b).hard.len(), 1);
    }
    b.mode.clear();
    let o = Opening::new(&b);
    assert!(o.row(&b.enemies.players[0]).is_some());
    assert!(o.row(&b.allies.players[0]).is_none() && o.row(&p).is_none());
    for status in ["hidden", "pending", "failed", "bot"] {
        b.enemies.players[0].status = status.into();
        none(&b);
    }
    b.enemies.players[0] = p.clone();
    b.enemies.players[0].flags.afk_bot = true;
    none(&b);
    b.enemies.players[0] = p.clone();
    b.enemies.players[0].is_self = true;
    none(&b);
    b.enemies.players[0] = p;
    for score in [None, Some(f64::NAN), Some(f64::INFINITY)] {
        b.enemies.players[0].score = score;
        none(&b);
    }
}



fn reserve(n: f64, b: f64, score: f64, display: u32, reroll: bool) -> Player {
    let mut p = sample(n, b, score, 0.53);
    p.p20 = Some(radar_core::p20::Card { display, band: 3 });
    p.flags.reroll = reroll;
    p
}

#[test]
fn watch_keeps_every_qualified_reserve_once_and_takes_precedence_over_soft() {
    let mut seats = vec![reserve(500., 35., 2100., 1600, false); 3];
    seats.extend([
        reserve(500., 30., 2000., 1599, false),
        reserve(500., 30., 1900., 1600, false),
        reserve(500., 12., 1800., 1601, false),
        reserve(200., 0., 1700., 1602, false),
        reserve(220., 1., 1600., 1603, true),
        reserve(20., 15., 1300., 1604, false),
        reserve(20., 15., 1299., 1800, false),
        reserve(50., 35., 1000., 1500, true),
        reserve(500., 26., 900., 1606, false),
    ]);
    for p in &mut seats { p.ship_stats.as_mut().unwrap().win_rate = Some(50.); }
    let b = game(seats);
    let o = Opening::new(&b);
    let scores = |ps: &[&Player]| ps.iter().map(|p| p.score.unwrap() as u32).collect::<Vec<_>>();
    assert_eq!(scores(&o.hard), [2100, 2100, 2100]);
    assert_eq!(scores(&o.watch), [1900, 1800, 1700, 1600, 1300, 1000, 900]);
    assert!(o.soft.is_empty());
    assert_eq!(o.figure(o.watch[0], true), "实力1600");
    assert_eq!(o.figure(o.watch[1], false), "综合实力 1601");
    assert_eq!(o.figure(o.watch[2], true), "实力1602");
    assert_eq!(o.figure(o.watch[3], true), "转生");
    assert_eq!(o.figure(o.watch[5], false), "转生 · Ⅴ级以上表现强");
}

#[test]
fn missing_card_is_not_a_reserve_and_watch_suppresses_low_output() {
    let mut strong = reserve(200., 9., 1700., 1600, false);
    let s = strong.ship_stats.as_mut().unwrap();
    s.damage_ratio = Some(0.1);
    s.damage_ratio_adj = Some(0.5);
    let mut old = strong.clone();
    old.p20 = None;
    old.p13.as_mut().unwrap().value = 0.80;
    let mut reroll = old.clone();
    reroll.flags.reroll = true;
    reroll.ship_stats = None;
    let mut seats = vec![sample(500., 100., 2100., 0.71); 3];
    seats.extend([old, strong, reroll]);
    let b = game(seats);
    let o = Opening::new(&b);
    assert_eq!(o.watch.len(), 2);
    assert_eq!(o.row(o.watch[0]).unwrap().damage, Damage::Plain);
    assert_eq!(o.figure(o.watch[1], true), "转生");
    assert!(o.soft.is_empty());
}

#[test]
fn opening_counts_only_unlisted_watch_seats_and_separates_possible_from_flagged_rerolls() {
    let b = game(vec![
        sample(10., 3., 1800., 0.6),
        reserve(50., 0., 1000., 1600, true),
        sample(4., 1., 1700., 0.5),
        sample(9., 2., 1600., 0.6),
    ]);
    let o = Opening::new(&b);
    assert!(o.hard.is_empty());
    assert_eq!(o.watch.len(), 4);
    assert_eq!(o.additional_watch([true, true]), (2, 1));
    assert_eq!(o.additional_watch([false, true]), (3, 2));
    assert_eq!(o.additional_watch([true, false]), (3, 1));
    assert_eq!(o.additional_watch([false, false]), (0, 0));
}
