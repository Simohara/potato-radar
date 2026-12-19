//! Battle styles: first the ship-class tendency (submarines, carriers, hybrids, surface, or the dealer's pick),
//! then the styles the six-axis scores qualify the player for, strongest first.
use super::{PlayerStats, Scores, ShipRecord};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattleStyle {
    pub name: &'static str,
    pub emoji: &'static str,
    pub desc: &'static str,
    pub power: u32,
}

fn battles_where(ships: &[ShipRecord], test: impl Fn(&ShipRecord) -> bool) -> u64 {
    ships.iter().filter(|r| test(r)).map(|r| r.battles).sum()
}

fn total_battles(ships: &[ShipRecord]) -> u64 {
    ships.iter().map(|r| r.battles).sum()
}

/// By ship class: submarines at 30 % of the battles, carriers at 30 %, surface ships at 60 %.
fn class_tendency(ships: &[ShipRecord]) -> Option<BattleStyle> {
    let total = total_battles(ships);
    if total == 0 {
        return None;
    }
    let sub = battles_where(ships, |r| r.kind == "Submarine");
    let cv = battles_where(ships, |r| r.kind == "AirCarrier");
    let surface = total - sub - cv;
    let total = total as f64;
    let (sub_pct, cv_pct, surface_pct) = (sub as f64 / total, cv as f64 / total, surface as f64 / total);
    if sub_pct >= 0.30 {
        return Some(BattleStyle { name: "水下巨人", emoji: "🐋", desc: "族谱单开并不总是代表从龙之功", power: (200.0 + sub_pct * 500.0) as u32 });
    }
    if cv_pct >= 0.30 {
        return Some(BattleStyle { name: "空中小人", emoji: "✈️", desc: "别急，这组掉光还有下一组", power: (200.0 + cv_pct * 500.0) as u32 });
    }
    if surface_pct >= 0.60 {
        return Some(BattleStyle { name: "水面庶民", emoji: "🚢", desc: "我知道我在玩什么，但我别无选择", power: (100.0 + (surface_pct - 0.60) * 500.0) as u32 });
    }
    None
}

/// Any hybrid (aviation battleship, cruiser or destroyer) in the port returns the hybrid style, whatever its share.
fn hybrid_tendency(ships: &[ShipRecord]) -> Option<BattleStyle> {
    let hybrid = battles_where(ships, |r| r.is_hybrid);
    if hybrid == 0 {
        return None;
    }
    Some(BattleStyle { name: "混合战舰", emoji: "🚁", desc: "鱼与熊掌我全都要", power: (100 + hybrid).clamp(100, 800) as u32 })
}

fn hybrid_share(ships: &[ShipRecord]) -> f64 {
    let total = total_battles(ships);
    if total == 0 {
        return 0.0;
    }
    battles_where(ships, |r| r.is_hybrid) as f64 / total as f64
}

/// The share the class tendency's style stands on; surface leaves hybrids out too.
fn class_share(ships: &[ShipRecord], style_name: &str) -> f64 {
    let total = total_battles(ships);
    if total == 0 {
        return 0.0;
    }
    match style_name {
        "水下巨人" => battles_where(ships, |r| r.kind == "Submarine") as f64 / total as f64,
        "空中小人" => battles_where(ships, |r| r.kind == "AirCarrier") as f64 / total as f64,
        "水面庶民" => {
            let sub = battles_where(ships, |r| r.kind == "Submarine");
            let cv = battles_where(ships, |r| r.kind == "AirCarrier");
            let hybrid = battles_where(ships, |r| r.is_hybrid);
            (total - sub - cv - hybrid) as f64 / total as f64
        }
        _ => 0.0,
    }
}

/// The first style: the class or hybrid tendency, a tie between the two reads "小人", and no tendency at all
/// (hybrids under 45 %) is the dealer's pick.
fn tendency(ships: &[ShipRecord]) -> BattleStyle {
    let class = class_tendency(ships);
    let hybrid = hybrid_tendency(ships);
    if let Some(class_style) = class {
        if let Some(hybrid_style) = hybrid {
            let (h, c) = (hybrid_share(ships), class_share(ships, class_style.name));
            const EPS: f64 = 1e-9;
            if h > c + EPS {
                return hybrid_style;
            }
            if (h - c).abs() <= EPS {
                return BattleStyle { name: "小人", emoji: "🤡", desc: "而你 我的朋友 你是一个真正的小人", power: 0 };
            }
        }
        return class_style;
    }
    if let Some(hybrid_style) = hybrid {
        if hybrid_share(ships) >= 0.45 {
            return hybrid_style;
        }
    }
    BattleStyle { name: "翻牌子", emoji: "🎴", desc: "皇上今晚翻谁的牌子", power: 0 }
}

/// A style's strength: the points of its metrics above 40, times ten, capped at 2500.
fn style_power(metrics: &[&str], s: &BTreeMap<&str, f64>) -> u32 {
    let mut total = 0.0;
    for m in metrics {
        let v = s.get(m).copied().unwrap_or(40.0);
        if v > 40.0 {
            total += v - 40.0;
        }
    }
    (total * 10.0).clamp(0.0, 2500.0) as u32
}

/// The battle styles of a player with these six-axis scores and ships: the tendency first, then every style
/// whose thresholds are met, strongest first. With nothing met, the average of the scores names one of three.
pub fn infer_battle_styles(scores: &Scores, _stats: Option<&PlayerStats>, ships: &[ShipRecord]) -> Vec<BattleStyle> {
    let mut result = vec![tendency(ships)];
    if scores.is_empty() {
        return result;
    }
    let s: BTreeMap<&str, f64> = scores.iter().map(|(k, v)| (*k, v.1)).collect();
    let kd = s.get("击杀效率").copied().unwrap_or(50.0);
    let dmg = s.get("场均伤害").copied().unwrap_or(50.0);
    let frags = kd; // average kills are not on the radar: kill efficiency stands in for them
    let tank = s.get("场均抗伤").copied().unwrap_or(50.0);
    let scout = s.get("场均侦查").copied().unwrap_or(50.0);
    let hit = s.get("主炮命中").copied().unwrap_or(50.0);
    let second_hit = s.get("副炮命中").copied().unwrap_or(50.0);
    let win = s.get("胜率").copied().unwrap_or(50.0);
    let xp = s.get("场均经验").copied().unwrap_or(50.0);

    let mut candidates: Vec<(BattleStyle, f64)> = Vec::new();
    let mut add = |name: &'static str, emoji: &'static str, desc: &'static str, metrics: &[&str], conf: f64| {
        candidates.push((BattleStyle { name, emoji, desc, power: style_power(metrics, &s) }, conf));
    };
    if tank >= 60.0 {
        add("抗线型", "🛡️", "爱慕还是耐揍王", &["场均抗伤"], tank);
    }
    if dmg >= 60.0 {
        add("输出型", "💥", "你问赢了输了，我说赚了", &["场均伤害"], dmg);
    }
    if scout >= 60.0 {
        add("侦察型", "👁️", "我会一直视奸你，直到永远...", &["场均侦查"], scout * 1.2);
    }
    if hit >= 60.0 {
        add("中段怪", "🎯", "没关就是没开", &["主炮命中"], hit * 1.1);
    }
    if second_hit >= 60.0 {
        add("副炮流", "💢", "主炮？那是远程武器", &["副炮命中"], second_hit * 1.1);
    }
    // close-quarters brawling: taking fire, hitting, damaging and surviving
    if tank >= 55.0 && hit >= 55.0 && dmg >= 55.0 && kd >= 40.0 {
        add("绞肉机", "🔪", "中距离是我的主场，火力拉满", &["场均抗伤", "主炮命中", "场均伤害"], tank + hit + dmg);
    }
    // sniping from the back: damage without taking fire or hitting much
    if dmg >= 70.0 && tank < 50.0 && hit < 55.0 {
        add("后排喷子", "🔭", "我在安全区开火，别问队友在干嘛", &["场均伤害"], dmg * 0.8);
    }
    // rushing in and dying
    if kd < 50.0 && (dmg >= 50.0 || frags >= 55.0) {
        add("光速下一把", "💀", "数据？我只是着急开下一把", &["场均伤害", "场均击杀"], dmg + frags - kd);
    }
    if kd >= 60.0 && win >= 50.0 {
        add("稳健型", "🧘", "我已前压至 22 公里", &["击杀效率", "胜率"], kd + win);
    }
    if win >= 85.0 && xp >= 50.0 {
        add("战术大师", "🏆", "等打赢这场仗我就回老家结婚", &["胜率", "场均经验"], win + xp);
    }
    if frags >= 60.0 && dmg < frags - 10.0 {
        add("收割型", "🪓", "K 头只是为了防止复活", &["场均击杀"], frags);
    }
    let qualifying = s.values().filter(|v| (50.0..=90.0).contains(*v)).count();
    let lowest = s.values().copied().fold(f64::INFINITY, f64::min);
    if qualifying >= 6 && lowest >= 35.0 {
        let keys: Vec<&str> = s.keys().copied().collect();
        let avg = s.values().sum::<f64>() / s.len() as f64;
        add("全能型", "⚖️", "男人，什么罐头我说", &keys, avg);
    }

    if candidates.is_empty() {
        let avg = s.values().sum::<f64>() / s.len() as f64;
        let style = if avg < 30.0 {
            BattleStyle { name: "海猴巅峰", emoji: "🌱", desc: "已严肃下载战舰世界 （游玩时长2h）", power: 0 }
        } else if avg < 50.0 {
            BattleStyle { name: "绝望之谷", emoji: "📈", desc: "请问有考虑过转会吗", power: 0 }
        } else {
            BattleStyle { name: "混合型", emoji: "🌀", desc: "又是一天新的金瓶掣签", power: 0 }
        };
        result.push(style);
        return result;
    }
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (style, _) in candidates {
        result.push(style);
    }
    result
}
