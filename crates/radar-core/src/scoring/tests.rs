use super::*;

fn ship(kind: &str, tier: u8, battles: u64) -> ShipRecord {
    ShipRecord { kind: kind.into(), tier, battles, ..ShipRecord::default() }
}

#[test]
fn smooth_n_compresses_the_top_of_the_curve() {
    assert_eq!(smooth_n(-1.0), 0.0);
    assert_eq!(smooth_n(0.0), 0.0);
    assert_eq!(smooth_n(1.0), 1.0);
    assert_eq!(smooth_n(1.5), 1.5);
    assert!((smooth_n(2.0) - 1.7027325540540823).abs() < 1e-12);
    assert!((smooth_n(4.0) - 2.126381484247684).abs() < 1e-12);
    assert!((smooth_n(10.0) - 2.6256458993032474).abs() < 1e-12);
    assert!(smooth_n(10.0) < 3.0);
}

#[test]
fn normalize_wants_expected_values() {
    assert_eq!(normalize(None, Some(50_000.0), 0.4), None);
    assert_eq!(normalize(Some(50_000.0), None, 0.4), None);
    assert_eq!(normalize(Some(50_000.0), Some(0.0), 0.4), None);
    assert_eq!(normalize(Some(50_000.0), Some(50_000.0), 0.4), Some(1.0));
    assert_eq!(normalize(Some(10_000.0), Some(50_000.0), 0.4), Some(0.0)); // below the floor
    let n = normalize(Some(100_000.0), Some(50_000.0), 0.4).unwrap();
    assert!((n - smooth_n((2.0 - 0.4) / 0.6)).abs() < 1e-12);
    assert_eq!(pr(1.0, 1.0, 1.0), 1150.0);
}

#[test]
fn average_ship_scores_1150_and_a_great_one_is_held_down() {
    let mut r = ship("Cruiser", 8, 100);
    r.wins = 50;
    r.damage = 100 * 50_000;
    r.frags = 100;
    r.expected_damage = Some(50_000.0);
    r.expected_frags = Some(1.0);
    r.expected_win_rate = Some(0.50);
    assert_eq!(r.n_damage(), Some(1.0));
    assert_eq!(r.n_frags(), Some(1.0));
    assert_eq!(r.n_wins(), Some(1.0));
    assert_eq!(r.ship_pr(), Some(1150.0));

    // 2x damage, 2x frags and 60 % wins: smoothed n values hold the PR under the raw formula's 2750
    let mut great = r.clone();
    great.wins = 60;
    great.damage = 100 * 100_000;
    great.frags = 200;
    assert!((great.n_damage().unwrap() - 1.886594944116741).abs() < 1e-12);
    assert!((great.n_frags().unwrap() - 1.7384620360451546).abs() < 1e-12);
    assert!((great.n_wins().unwrap() - 1.577075339913629).abs() < 1e-12);
    assert!((great.ship_pr().unwrap() - 2078.7163726823096).abs() < 1e-9);
    let raw: f64 = 700.0 * (2.0 - 0.4) / 0.6 + 300.0 * (2.0 - 0.1) / 0.9 + 150.0 * (1.2 - 0.7) / 0.3;
    assert!((raw - 2750.0).abs() < 1e-9 && great.ship_pr().unwrap() < raw);
}

#[test]
fn kd_ratio_and_empty_records() {
    let mut r = ship("Cruiser", 8, 10);
    r.survived = 4;
    r.frags = 6;
    assert_eq!(r.kd_ratio(), 1.0);
    r.survived = 10;
    assert_eq!(r.kd_ratio(), 6.0);
    let empty = ShipRecord::default();
    assert_eq!((empty.win_rate(), empty.avg_damage(), empty.kd_ratio(), empty.ship_pr()), (0.0, 0.0, 0.0, None));
}

#[test]
fn battle_power_is_a_sigmoid_around_1550() {
    assert_eq!(battle_power(0.0), 0);
    assert_eq!(battle_power(-10.0), 0);
    assert_eq!(battle_power(1550.0), 35_000);
    assert_eq!(battle_power(1250.0), 18_825);
    assert_eq!(battle_power(1850.0), 51_174);
    assert_eq!(battle_power(1250.0) + battle_power(1850.0), 69_999);
    assert_eq!(ship_battle_power(None, 100), 0);
    assert_eq!(ship_battle_power(Some(0.0), 100), 0);
    assert_eq!(ship_battle_power(Some(1550.0), 0), 0);
    assert_eq!(ship_battle_power(Some(1550.0), 100), 15_000);
    assert_eq!(ship_battle_power(Some(1550.0), 25), 7_500);
    assert_eq!(ship_battle_power(Some(1550.0), 400), 15_000); // investment caps at 1
}

#[test]
fn battle_power_multipliers() {
    let m = battle_power_modifiers(&[], 5);
    assert_eq!((m.challenge, m.horse, m.variety, m.veteran), (1.1, 1.0, 1.0, 1.0));

    // 100 battles of one cruiser: all surface, one class, one tier
    let cruiser = ship("Cruiser", 5, 100);
    let m = battle_power_modifiers(std::slice::from_ref(&cruiser), 0);
    assert_eq!(m.horse, 1.10);
    assert_eq!(m.variety, 1.0);
    assert!((m.veteran - 1.018061799739839).abs() < 1e-12);

    // all carrier: docked
    let mut carrier = cruiser.clone();
    carrier.kind = "AirCarrier".into();
    assert_eq!(battle_power_modifiers(&[carrier], 0).horse, 0.85);

    // 3 kinds over 4 tiers: variety 1 + 0.025 + 0.012; 80 % surface still pays the full horse bonus
    let fleet = [ship("AirCarrier", 8, 100), ship("Battleship", 8, 100), ship("Cruiser", 10, 100), ship("Cruiser", 7, 100), ship("Cruiser", 6, 100)];
    let m = battle_power_modifiers(&fleet, 3);
    assert_eq!(m.challenge, 1.06);
    assert_eq!(m.horse, 1.10);
    assert!((m.variety - 1.037).abs() < 1e-12);
    assert!((m.veteran - 1.0466890750230187).abs() < 1e-12);

    let mods = BattlePowerModifiers { challenge: 1.4, horse: 1.10, variety: 1.15, veteran: 1.20 };
    assert_eq!(mods.product(), 2.1252);
    assert_eq!(apply_modifiers(0, &mods), 0);
    assert_eq!(apply_modifiers(10_000, &mods), 21_252);
}

#[test]
fn benchmarks_tables() {
    assert_eq!(benchmarks::base("win_rate"), Some([0.47, 0.50, 0.53, 0.56, 0.60]));
    assert_eq!(benchmarks::base("avg_capture_points"), Some([1.0, 2.0, 3.5, 5.0, 8.5]));
    assert_eq!(benchmarks::base("nope"), None);
    assert_eq!(benchmarks::class_factor("AirCarrier", "main_battery_hit_rate"), None);
    assert_eq!(benchmarks::class_factor("AirCarrier", "avg_damage"), Some(1.10));
    assert_eq!(benchmarks::class_factor("Submarine", "avg_potential_damage"), None);
    assert_eq!(benchmarks::class_factor("Cruiser", "avg_scouting_damage"), Some(1.0));
    assert_eq!(benchmarks::class_factor("Cruiser", "avg_xp"), Some(1.0));
    assert_eq!(benchmarks::class_factor("AlienShip", "avg_damage"), Some(1.0));
    assert_eq!(benchmarks::tier_factor("avg_damage", 10), 1.05);
    assert_eq!(benchmarks::tier_factor("avg_xp", 10), 1.02);
    assert_eq!(benchmarks::tier_factor("avg_damage", 0), 1.0);
    assert_eq!(benchmarks::tier_factor("kd_ratio", 10), 1.0);
    assert_eq!(benchmarks::tier_difficulty(10), 1.0);
    assert_eq!(benchmarks::tier_difficulty(1), 0.55);
    assert_eq!(benchmarks::tier_difficulty(12), 1.0);
}

#[test]
fn thresholds_score_ten_to_a_hundred_and_thirty() {
    let t = [100.0, 200.0, 300.0, 400.0, 500.0];
    assert_eq!(score_value(0.0, &t), 0.0);
    assert_eq!(score_value(-1.0, &t), 0.0);
    assert_eq!(score_value(50.0, &t), 5.0);
    assert_eq!(score_value(100.0, &t), 10.0);
    assert_eq!(score_value(200.0, &t), 40.0);
    assert_eq!(score_value(250.0, &t), 55.0);
    assert_eq!(score_value(300.0, &t), 70.0);
    assert_eq!(score_value(400.0, &t), 100.0);
    assert_eq!(score_value(500.0, &t), 130.0);
    assert!((score_value(750.0, &t) - 130.0 * 1.15).abs() < 1e-12);
    assert!((score_value(900.0, &t) - 149.5).abs() < 1e-9);
    assert_eq!(grade(100.0), "S");
    assert_eq!(grade(70.0), "A");
    assert_eq!(grade(40.0), "B");
    assert_eq!(grade(10.0), "C");
    assert_eq!(grade(9.99), "D");
}

#[test]
fn single_ship_six_axes() {
    let mut r = ship("Cruiser", 8, 100);
    r.wins = 52;
    r.damage = 100 * 60_000;
    r.frags = 120;
    r.xp = 100 * 1500;
    r.main_battery_hits = 2200;
    r.main_battery_shots = 10_000;
    r.art_agro = 100 * 800_000;
    r.expected_damage = Some(60_000.0);
    r.expected_frags = Some(1.0);
    r.expected_win_rate = Some(0.52);
    let s = single_ship_scores(&r);
    assert_eq!(s.confidence, 1.0);
    let raw = |k: &str| s.scores[k].0;
    let score = |k: &str| s.scores[k].1;
    // n = 1 everywhere: the encouraging PR axis gives 65 for win rate and 60 for damage and kills
    assert_eq!(raw("胜率"), 0.52);
    assert!((score("胜率") - 65.0).abs() < 1e-12);
    assert!((score("场均伤害") - 62.82608695652174).abs() < 1e-12);
    assert_eq!(raw("击杀效率"), 1.2);
    assert!((score("击杀效率") - 90.0).abs() < 1e-12);
    assert_eq!(raw("场均经验"), 1500.0);
    assert!((score("场均经验") - 77.89473684210526).abs() < 1e-12);
    assert_eq!(raw("主炮命中"), 0.22);
    assert_eq!(score("主炮命中"), 40.0);
    assert_eq!(raw("场均抗伤"), 800_000.0);
    assert_eq!(score("场均抗伤"), 60.0);
}

#[test]
fn single_ship_confidence_and_axes_that_do_not_apply() {
    // 20 battles at tier 8: confidence 0.5 + 0.5 * 19/39
    let mut r = ship("AirCarrier", 8, 20);
    r.wins = 10;
    r.xp = 20 * 1200;
    let s = single_ship_scores(&r);
    let want = 0.5 + 0.5 * 19.0 / 39.0;
    assert!((s.confidence - want).abs() < 1e-12);
    // no expected values → no PR axis; the carrier has no main battery or potential damage → neutral 50
    assert!((s.scores["胜率"].1 - 40.0 * want).abs() < 1e-12);
    assert!((s.scores["主炮命中"].1 - 50.0 * want).abs() < 1e-12);
    assert!((s.scores["场均抗伤"].1 - 50.0 * want).abs() < 1e-12);
    assert_eq!(single_ship_scores(&ship("AirCarrier", 1, 1)).confidence, 0.5);
    assert_eq!(single_ship_scores(&ship("AirCarrier", 10, 79)).confidence, 0.5 + 0.5 * 78.0 / 79.0);
    assert_eq!(single_ship_scores(&ship("AirCarrier", 10, 80)).confidence, 1.0);
}

#[test]
fn overview_radar_axes() {
    let mut r = ship("Destroyer", 8, 100);
    r.wins = 52;
    r.damage = 100 * 60_000;
    r.frags = 120;
    r.survived = 40;
    r.xp = 100 * 1500;
    r.main_battery_hits = 2750;
    r.main_battery_shots = 10_000;
    r.damage_scouting = 100 * 22_000;
    r.art_agro = 100 * 800_000;
    let mut stats = PlayerStats::from_ships(std::slice::from_ref(&r));
    stats.control_captured_points = 350;
    let scores = overview_scores(&stats, std::slice::from_ref(&r), 1.0, 1.0, 1.0);

    // one class only: the horse axis becomes that class's battle count
    assert_eq!(scores["驱逐场次"], (100.0, 10.0));
    assert!(!scores.contains_key("🐴含量"));
    let close = |got: (f64, f64), raw: f64, score: f64| assert!((got.0 - raw).abs() < 1e-12 && (got.1 - score).abs() < 1e-9, "{got:?} != ({raw}, {score})");
    close(scores["胜率"], 0.52, 40.0); // 90 * n - 50 at n = 1
    close(scores["场均伤害"], 60_000.0, 40.0); // 60 * n - 20 at n = 1
    close(scores["场均经验"], 1500.0, 77.89473684210526);
    close(scores["击杀效率"], 2.0, 95.0909090909091);
    close(scores["主炮命中"], 0.275, 45.0);
    close(scores["副炮命中"], 0.0, 0.0);
    close(scores["场均抗伤"], 800_000.0, 122.38095238095238);
    close(scores["场均占点"], 3.5, 70.0);
    close(scores["场均侦查"], 22_000.0, 31.273291925465838);
}

#[test]
fn overview_radar_mixed_classes_and_small_samples() {
    // 80 % surface, 20 % carriers: horse content shows the surface share, scored on the purity
    let fleet = [ship("Cruiser", 8, 80), ship("AirCarrier", 8, 20)];
    let stats = PlayerStats::from_ships(&fleet);
    let scores = overview_scores(&stats, &fleet, 1.0, 1.0, 1.0);
    let (raw, score) = scores["🐴含量"];
    assert!((raw - 0.8).abs() < 1e-12 && (score - 62.5).abs() < 1e-9);

    // 20 battles: the PR axes are scaled down to 0.5 + 0.5 * 19/39
    let small = [ship("Destroyer", 8, 20)];
    let scores = overview_scores(&PlayerStats::from_ships(&small), &small, 1.0, 1.0, 1.0);
    let penalty = 0.5 + 0.5 * 19.0 / 39.0;
    assert!((scores["胜率"].1 - 40.0 * penalty).abs() < 1e-12);
    assert!((scores["场均伤害"].1 - 40.0 * penalty).abs() < 1e-12);

    let empty = overview_scores(&PlayerStats::default(), &[], 0.0, 0.0, 0.0);
    assert_eq!(empty["胜率"], (0.0, 0.0));
    assert!(!empty.contains_key("🐴含量"));
}

#[test]
fn strengths_and_weaknesses() {
    let mut scores = Scores::new();
    scores.insert("a", (0.0, 90.0));
    scores.insert("b", (0.0, 10.0));
    scores.insert("c", (0.0, 50.0));
    scores.insert("d", (0.0, 30.0));
    let (strong, weak) = analyze_strengths(&scores, 2);
    assert_eq!(strong.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["a", "c"]);
    assert_eq!(weak.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["d", "b"]); // weakest last
}

fn tendency_of(ships: &[ShipRecord]) -> BattleStyle {
    infer_battle_styles(&Scores::new(), None, ships)[0]
}

#[test]
fn battle_style_tendencies() {
    let hybrid = |tier: u8, battles: u64| ShipRecord { is_hybrid: true, ..ship("Battleship", tier, battles) };
    assert_eq!(tendency_of(&[]).name, "翻牌子");
    assert_eq!(tendency_of(&[ship("Cruiser", 8, 100)]).power, 300); // surface 100 %: 100 + 0.4 * 500
    assert_eq!((tendency_of(&[ship("Submarine", 8, 100)]).name, tendency_of(&[ship("Submarine", 8, 100)]).power), ("水下巨人", 700));
    assert_eq!((tendency_of(&[ship("AirCarrier", 8, 100)]).name, tendency_of(&[ship("AirCarrier", 8, 100)]).power), ("空中小人", 700));
    assert_eq!(tendency_of(&[ship("AirCarrier", 8, 30), ship("Cruiser", 8, 70)]).name, "空中小人");
    // hybrid share equal to the surface ship's: a proper scoundrel
    assert_eq!(tendency_of(&[hybrid(8, 50), ship("Cruiser", 8, 50)]).name, "小人");
    // hybrid share above the surface classes': hybrid
    assert_eq!(tendency_of(&[hybrid(8, 60), ship("Battleship", 8, 40)]).name, "混合战舰");
    // no class tendency, hybrid share 0.5 → hybrid
    assert_eq!(tendency_of(&[hybrid(8, 50), ship("AirCarrier", 8, 25), ship("Submarine", 8, 25)]).name, "混合战舰");
    // no tendency at all: the dealer picks
    assert_eq!(tendency_of(&[hybrid(8, 20), ship("AirCarrier", 8, 25), ship("Submarine", 8, 25), ship("Cruiser", 8, 30)]).name, "翻牌子");
}

#[test]
fn battle_styles_from_scores() {
    let scores = |pairs: &[(&'static str, f64)]| -> Scores { pairs.iter().map(|(k, v)| (*k, (*v, *v))).collect() };
    let ships = [ship("Cruiser", 8, 100)];
    // tank 80 → 抗线型 (power 400); damage 70 → 输出型 (power 300); strongest first
    let list = infer_battle_styles(&scores(&[("场均抗伤", 80.0), ("场均伤害", 70.0)]), None, &ships);
    assert_eq!(list.iter().map(|s| s.name).collect::<Vec<_>>(), ["水面庶民", "抗线型", "输出型"]);
    assert_eq!((list[1].power, list[2].power), (400, 300));
    // nothing qualifies: the average of the axes names one of three
    let weakest = infer_battle_styles(&scores(&[("胜率", 20.0), ("场均伤害", 20.0)]), None, &ships);
    assert_eq!(weakest.last().unwrap().name, "海猴巅峰");
    let low = infer_battle_styles(&scores(&[("胜率", 45.0), ("场均伤害", 45.0)]), None, &ships);
    assert_eq!(low.last().unwrap().name, "绝望之谷");
    let mixed = infer_battle_styles(&scores(&[("胜率", 80.0), ("场均经验", 90.0), ("场均伤害", 45.0), ("场均抗伤", 45.0), ("主炮命中", 45.0), ("场均侦查", 45.0), ("击杀效率", 50.0)]), None, &ships);
    assert_eq!(mixed.last().unwrap().name, "混合型");
    // six axes in [50, 90] with the lowest at 35 or more: all-round
    let all_round = infer_battle_styles(&scores(&[("胜率", 60.0), ("场均伤害", 60.0), ("场均抗伤", 60.0), ("主炮命中", 60.0), ("场均侦查", 60.0), ("场均经验", 60.0), ("击杀效率", 60.0)]), None, &ships);
    assert!(all_round.iter().any(|s| s.name == "全能型"));
    // no scores: the tendency alone
    assert_eq!(infer_battle_styles(&Scores::new(), None, &ships).len(), 1);
}

#[test]
fn challenges_complete() {
    assert_eq!(CHALLENGES.len(), 27);
    assert!(completed_challenges(None, &[]).is_empty());

    let mut stats = PlayerStats {
        max_frags_battle: 8,
        max_total_agro: 8_000_000,
        max_planes_killed: 60,
        max_ships_spotted: 18,
        max_xp: 6600,
        max_damage_dealt: 400_000,
        max_damage_scouting: 400_000,
        draws: 10,
        ramming_frags: 200,
        control_captured_points: 30_000,
        control_dropped_points: 10_000,
        torpedo_frags: 500,
        second_battery_frags: 800,
        survived_wins: 1000,
        aircraft_frags: 1500,
        ..PlayerStats::default()
    };
    stats.achievements.insert("SOLO_WARRIOR".into(), 10);
    let done: Vec<&str> = completed_challenges(Some(&stats), &[]).iter().map(|c| c.name).collect();
    for name in ["摧枯拉朽", "铁壁防线", "亡牌飞行员", "天空之眼", "冒险模式", "创造模式", "观察模式", "真正的和平", "碰碰船", "吸鼠坝王", "占点狂魔", "救火队长", "鱼雷狂魔", "副炮大师", "人生赢家", "空战王牌"] {
        assert!(done.contains(&name), "{name}");
    }
    assert!(!done.contains(&"野兽先辈") && !done.contains(&"林翩翩"));

    // ship-based challenges
    let mut beast = ship("Cruiser", 8, 10);
    beast.damage = 10 * 114_514;
    let mut scout = ship("Battleship", 8, 10);
    scout.max_damage_scouting = 200_000;
    let mut gun = ship("Destroyer", 10, 5);
    gun.main_battery_shots = 100;
    gun.main_battery_hits = 60;
    let mut torp = ship("Destroyer", 6, 5);
    torp.torpedo_shots = 50;
    torp.torpedo_hits = 8;
    let mut fleet: Vec<ShipRecord> = (0..15).map(|i| ShipRecord { name: format!("Ship{i} B"), ..ship("Battleship", 8, 1) }).collect();
    fleet.extend((0..10).map(|i| ShipRecord { name: format!("AL Ship{i}"), ..ship("Cruiser", 8, 1) }));
    let forever = ship("Cruiser", 6, 10_000); // most battles at tier 6: low-tier share 30 %+
    let mut ships = vec![beast, scout, gun, torp, ship("Battleship", 8, 5), forever];
    ships.extend(fleet);
    let done: Vec<&str> = completed_challenges(Some(&PlayerStats::default()), &ships).iter().map(|c| c.name).collect();
    for name in ["野兽先辈", "真爱粉", "面壁者", "CN_70", "PAC", "水雷魂", "林翩翩", "天青车道", "刮宫圣手"] {
        assert!(done.contains(&name), "{name}");
    }
}
