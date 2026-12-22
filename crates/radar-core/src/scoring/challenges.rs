//! The 27 challenges: single-battle feats, account totals and odd ships, each with its condition text and a
//! quip. `completed_challenges` returns the ones the statistics satisfy.
use super::{PlayerStats, ShipRecord};

pub struct Challenge {
    pub name: &'static str,
    pub cond: &'static str,
    pub desc: &'static str,
    pub check: fn(&PlayerStats, &[ShipRecord]) -> bool,
}

fn any_ship_avg_damage(ships: &[ShipRecord], target: f64) -> bool {
    ships.iter().any(|r| r.avg_damage().round() == target)
}

fn any_ship_battles_at_least(ships: &[ShipRecord], n: u64) -> bool {
    ships.iter().any(|r| r.battles >= n)
}

fn any_bb_max_scouting(ships: &[ShipRecord], threshold: u64) -> bool {
    ships.iter().any(|r| r.kind == "Battleship" && r.max_damage_scouting >= threshold)
}

fn any_high_tier_low_damage(ships: &[ShipRecord], min_tier: u8, max_avg_damage: f64) -> bool {
    ships.iter().any(|r| r.tier >= min_tier && r.battles >= 5 && r.avg_damage() <= max_avg_damage)
}

fn any_ship_mb_hit_rate(ships: &[ShipRecord], threshold: f64) -> bool {
    ships.iter().any(|r| r.tier >= 6 && r.battles >= 5 && r.main_battery_shots >= 100 && r.main_battery_hit_rate() >= threshold)
}

fn any_dd_torp_hit_rate(ships: &[ShipRecord], threshold: f64) -> bool {
    ships.iter().any(|r| r.kind == "Destroyer" && r.tier >= 6 && r.battles >= 5 && r.torpedo_shots >= 50 && r.torpedo_hit_rate() >= threshold)
}

fn cv_sub_share(ships: &[ShipRecord], threshold: f64) -> bool {
    let total: u64 = ships.iter().map(|r| r.battles).sum();
    if total == 0 {
        return false;
    }
    let cv: u64 = ships.iter().filter(|r| r.kind == "AirCarrier").map(|r| r.battles).sum();
    let sub: u64 = ships.iter().filter(|r| r.kind == "Submarine").map(|r| r.battles).sum();
    (cv + sub) as f64 / total as f64 >= threshold
}

fn low_tier_share(ships: &[ShipRecord], max_tier: u8, threshold: f64) -> bool {
    let total: u64 = ships.iter().map(|r| r.battles).sum();
    if total == 0 {
        return false;
    }
    let low: u64 = ships.iter().filter(|r| r.tier <= max_tier).map(|r| r.battles).sum();
    low as f64 / total as f64 >= threshold
}

fn black_friday_count(ships: &[ShipRecord], min: usize) -> bool {
    ships.iter().filter(|r| r.name.ends_with(" B")).count() >= min
}

fn al_collab_count(ships: &[ShipRecord], min: usize) -> bool {
    ships.iter().filter(|r| r.name.starts_with("AL ")).count() >= min
}

fn max_frags_8(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_frags_battle >= 8
}

fn max_agro(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_total_agro >= 8_000_000
}

fn max_planes(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_planes_killed >= 60
}

fn max_spotted(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_ships_spotted >= 18
}

fn max_xp(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_xp >= 6600
}

fn max_dmg(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_damage_dealt >= 400_000
}

fn max_scouting(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.max_damage_scouting >= 400_000
}

fn beast(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_ship_avg_damage(ships, 114_514.0)
}

fn true_love(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_ship_battles_at_least(ships, 10_000)
}

fn peace(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.draws >= 10
}

fn ramming(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.ramming_frags >= 200
}

fn wall_facer(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_bb_max_scouting(ships, 200_000)
}

fn cn_70(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_high_tier_low_damage(ships, 8, 4000.0)
}

fn pac(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_ship_mb_hit_rate(ships, 0.60)
}

fn torp_soul(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    any_dd_torp_hit_rate(ships, 0.15)
}

fn family_pic(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    cv_sub_share(ships, 0.60)
}

fn low_tier(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    low_tier_share(ships, 6, 0.30)
}

fn fleet_aa(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.avg_planes_killed() >= 7.0
}

fn bf(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    black_friday_count(ships, 15)
}

fn al(_: &PlayerStats, ships: &[ShipRecord]) -> bool {
    al_collab_count(ships, 10)
}

fn solo_warrior(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.achievements.get("SOLO_WARRIOR").copied().unwrap_or(0) >= 10
}

fn control_points(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.control_captured_points >= 30_000
}

fn control_dropped(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.control_dropped_points >= 10_000
}

fn torp_frags(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.torpedo_frags >= 500
}

fn sb_frags(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.second_battery_frags >= 800
}

fn survived_wins(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.survived_wins >= 1000
}

fn aircraft_frags(s: &PlayerStats, _: &[ShipRecord]) -> bool {
    s.aircraft_frags >= 1500
}

pub const CHALLENGES: &[Challenge] = &[
    Challenge { name: "摧枯拉朽", cond: "最高单场击杀战舰 ≥ 8", desc: "会战兵力是11舰对4舰，优势在我", check: max_frags_8 },
    Challenge { name: "铁壁防线", cond: "最高单场潜在伤害 ≥ 8000k", desc: "这下总算能赢了…吧？", check: max_agro },
    Challenge { name: "亡牌飞行员", cond: "最高单场击毁飞机 ≥ 60", desc: "是谁给你的勇气从空中向我发起进攻", check: max_planes },
    Challenge { name: "天空之眼", cond: "最高单场侦察舰船 ≥ 18 艘", desc: "那年海战，对面只来了6舰，我甩了一下刘海，才发现右边还有12舰", check: max_spotted },
    Challenge { name: "冒险模式", cond: "最高单场经验 ≥ 6600", desc: "其他人都在干什么？", check: max_xp },
    Challenge { name: "创造模式", cond: "最高单场伤害 ≥ 400k", desc: "你说终于赢了，我说真刷爽了", check: max_dmg },
    Challenge { name: "观察模式", cond: "最高单场侦查伤害 ≥ 400k", desc: "我说终于赢了，你说真刷爽了", check: max_scouting },
    Challenge { name: "野兽先辈", cond: "任意战舰场均伤害 = 114514", desc: "发射出去的不是炮弹，是湿意罢（悲）", check: beast },
    Challenge { name: "真爱粉", cond: "任意战舰场次 ≥ 10000", desc: "onb真的遇到战舰仙人了", check: true_love },
    Challenge { name: "真正的和平", cond: "平局累计 ≥ 10 场", desc: "20达布隆的活拼什么命啊", check: peace },
    Challenge { name: "碰碰船", cond: "冲撞击沉累计 ≥ 200 艘", desc: "别怕孩子们看我肘他，不耗孩子们我漏水了", check: ramming },
    Challenge { name: "面壁者", cond: "任意战列舰最高单场侦查伤害 ≥ 200k", desc: "我也是计划的一部分？", check: wall_facer },
    Challenge { name: "CN_70", cond: "任意战斗场次 ≥ 5 场的 T8+ 战舰场均伤害 ≤ 4000", desc: "您已被移出小队", check: cn_70 },
    Challenge { name: "PAC", cond: "任意战斗场次 ≥ 5 场的 T6+ 战舰主炮命中率 ≥ 60%", desc: "没问题啊，我玩絮库夫和埃尔宾的", check: pac },
    Challenge { name: "水雷魂", cond: "任意战斗场次 ≥ 5 场的 T6+ 驱逐舰鱼雷命中率 ≥ 15%", desc: "てん こう へい か まん さい!", check: torp_soul },
    Challenge { name: "全家福", cond: "航母 + 潜艇场次占比 ≥ 60%", desc: "浮木刚用完，去打会瓦进点货", check: family_pic },
    Challenge { name: "刮宫圣手", cond: "T6 及以下场次占比 ≥ 30%", desc: "太老了，你回去吧", check: low_tier },
    Challenge { name: "舰队防空", cond: "场均击落飞机 ≥ 7", desc: "哎我怎么老贝榨啊", check: fleet_aa },
    Challenge { name: "林翩翩", cond: "拥有 ≥ 15 条黑五战舰", desc: "她说是晒黑的", check: bf },
    Challenge { name: "天青车道", cond: "拥有 ≥ 10 条 AL 联动战舰", desc: "二次元的钱真好赚", check: al },
    Challenge { name: "吸鼠坝王", cond: "获得以一当十成就 ≥ 10 次", desc: "我草终于重连回来了，唉不是怎么就剩我一个了", check: solo_warrior },
    Challenge { name: "占点狂魔", cond: "累计占点 ≥ 30000", desc: "点位在我脚下，地图在我心中", check: control_points },
    Challenge { name: "救火队长", cond: "累计反占点 ≥ 10000", desc: "点位被偷？我抢回来便是", check: control_dropped },
    Challenge { name: "鱼雷狂魔", cond: "鱼雷击杀累计 ≥ 500", desc: "敌舰：刚才是不是有什么东西过去了", check: torp_frags },
    Challenge { name: "副炮大师", cond: "副炮击杀累计 ≥ 800", desc: "叽里咕噜说什么呢 光翼展开！", check: sb_frags },
    Challenge { name: "人生赢家", cond: "存活且获胜累计 ≥ 1000", desc: "赢了，而且我还活着", check: survived_wins },
    Challenge { name: "空战王牌", cond: "航母飞机击杀累计 ≥ 1500", desc: "你的飞机，是我的经验包", check: aircraft_frags },
];

/// The challenges the statistics satisfy; none without account statistics.
pub fn completed_challenges(stats: Option<&PlayerStats>, ships: &[ShipRecord]) -> Vec<&'static Challenge> {
    let Some(stats) = stats else { return Vec::new() };
    CHALLENGES.iter().filter(|c| (c.check)(stats, ships)).collect()
}
