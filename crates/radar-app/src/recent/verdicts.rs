//! What a battle and a day are called, why, and the sentences under the charts.
use super::*;

/// The five looks of a verdict tag.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    StrongWin,
    Win,
    Loss,
    StrongLoss,
    Neutral,
}
impl Tone {
    /// Background and text.
    pub fn colors(self) -> (u32, u32) {
        match self {
            Tone::StrongWin => (WIN_GREEN, 0xffffff),
            Tone::Win => (0xe3f0ea, WIN_GREEN),
            Tone::Loss => (0xf7e6e6, LOSS_RED),
            Tone::StrongLoss => (LOSS_RED, 0xffffff),
            Tone::Neutral => (0xeceef0, 0x3d4650),
        }
    }
}

/// A battle's verdict key: its label and tone.
pub(super) const BATTLE: [(&str, &str, Tone); 32] = [
    ("miracle", "绝境翻盘", Tone::StrongWin),
    ("turned", "力挽狂澜", Tone::StrongWin),
    ("hard_carry", "海王附体", Tone::StrongWin),
    ("underdog_carry", "以下克上", Tone::StrongWin),
    ("carry", "带飞局", Tone::StrongWin),
    ("sudden_win", "暴毙躺赢", Tone::Win),
    ("steamroll", "平推局", Tone::Win),
    ("underdog_feast", "越级吃肉", Tone::Win),
    ("top_bully", "班长炸鱼", Tone::Win),
    ("feast", "吃肉局", Tone::Win),
    ("support", "支援有功", Tone::Neutral),
    ("carried", "抱大腿", Tone::Win),
    ("easy", "顺风局", Tone::Win),
    ("win", "拿下了", Tone::Win),
    ("thrown", "优势翻车", Tone::Loss),
    ("underdog_tried", "壮丁尽力", Tone::Loss),
    ("tried", "带不动", Tone::Loss),
    ("top_fail", "白当班长", Tone::StrongLoss),
    ("instant", "开局暴毙", Tone::StrongLoss),
    ("sudden", "猝死局", Tone::StrongLoss),
    ("blame", "背锅局", Tone::StrongLoss),
    ("steamrolled", "被速通", Tone::Loss),
    ("collapse", "梦幻开局", Tone::Loss),
    ("underdog_jail", "壮丁坐牢", Tone::Loss),
    ("fed_rigged", "毫无体验", Tone::Loss),
    ("fed", "逛街局", Tone::StrongLoss),
    ("rigged", "制裁局", Tone::Loss),
    ("dmg_loss", "打白工", Tone::Loss),
    ("helpless", "纯坐牢", Tone::Loss),
    ("close", "惜败局", Tone::Loss),
    ("loss", "没打过", Tone::StrongLoss),
    ("draw", "平局", Tone::Neutral),
];
/// A day's verdict key: its label, what it means and its tone.
const DAY: [(&str, &str, &str, Tone); 13] = [
    ("few", "小打两把", "不到3场。", Tone::Neutral),
    ("streak_down", "一跪到底", "连败过5场以上。", Tone::StrongLoss),
    ("streak_up", "赢麻了", "连胜过8场以上。", Tone::StrongWin),
    ("great", "今天吃肉", "胜率65%以上，PR满1550。", Tone::StrongWin),
    ("carried", "一路躺赢", "胜率满65%，但PR不到1550。", Tone::Win),
    ("sweet_then_sour", "高开低走", "前半段胜率比后半段高35个点以上。", Tone::Loss),
    ("warming_up", "渐入佳境", "前半段胜率比后半段低35个点以上。", Tone::Win),
    ("good", "小赢一手", "胜率55%到65%。", Tone::Win),
    ("even", "输输赢赢", "胜率45%到55%。", Tone::Neutral),
    ("rigged", "被制裁了", "胜率不到45%，分房波动满10%且偏逆风。", Tone::Loss),
    ("tried", "带不动", "胜率不到45%，但PR满1750。", Tone::Loss),
    ("bad", "今天坐牢", "胜率不到45%，PR在1100到1750。", Tone::Loss),
    ("tilt", "该歇了", "胜率不到45%，PR不到1100。", Tone::StrongLoss),
];

/// An unknown key shows itself, neutral.
pub fn battle_label(key: &str) -> &str {
    BATTLE.iter().find(|b| b.0 == key).map_or(key, |b| b.1)
}
pub fn battle_tone(key: &str) -> Tone {
    BATTLE.iter().find(|b| b.0 == key).map_or(Tone::Neutral, |b| b.2)
}
/// The full label, `今天爽吃` included; see `day_tag` for what a row shows.
pub fn day_label(key: &str) -> &str {
    DAY.iter().find(|d| d.0 == key).map_or(key, |d| d.1)
}
pub fn day_tone(key: &str) -> Tone {
    DAY.iter().find(|d| d.0 == key).map_or(Tone::Neutral, |d| d.3)
}
/// "今天…" only on today's row, and not there either at 480 and under.
pub fn day_tag(key: &str, today: bool, narrow: bool) -> &str {
    let l = day_label(key);
    if today && !narrow { l } else { l.strip_prefix("今天").unwrap_or(l) }
}
pub fn day_tip(key: &str) -> String {
    format!("这段时间{}", DAY.iter().find(|d| d.0 == key).map_or("", |d| d.2))
}

fn room_context(room: Option<TierRoom>) -> Option<String> {
    let r = room?;
    match r.role() {
        TierRole::Pulled | TierRole::BigBottom | TierRole::SmallBottom if r.is_supership_room() => Some(format!("{} 级进超战房", tier(r.my))),
        TierRole::Pulled | TierRole::BigBottom => Some(format!("{} 级进 {} 级房", tier(r.my), tier(r.top))),
        TierRole::BigTop => Some("大班长局".into()),
        _ => None,
    }
}

/// Credit only demonstrated outcomes. A spotting result does not certify a radar activation.
pub fn support_line(b: &Brief) -> Option<String> {
    use crate::lang::fmt;
    use radar_core::support::Highlight::*;
    let s = b.support.as_ref().filter(|s| matches!(b.mode.as_str(), "" | "pvp") && s.notable())?;
    let parts = s.highlights().map(|h| match h {
        SpottedDestroyers(n) => fmt("对驱逐侦察伤害 {}", &[&sp(Some(n))]),
        SpottedFleet(n) => fmt("侦察协助相当于 {}% 舰船血量", &[&format!("{:.0}", n * 100.0)]),
        HitDestroyers(n) => fmt("对驱逐伤害 {}", &[&sp(Some(n))]),
        Capture(n) => fmt("占点 {} 分", &[&sp(Some(n))]),
        Defense(n) => fmt("断占 {} 分", &[&sp(Some(n))]),
    }).collect::<Vec<_>>();
    Some(parts.join(" · "))
}

pub fn reason_tip(b: &Brief) -> String {
    let why = reason(b);
    if b.v == "support" && let Some(line) = support_line(b) {
        return format!("{} {line}", crate::lang::t(&why));
    }
    why
}

/// Why a battle got its verdict: the condition that fired, with its own numbers.
pub fn reason(b: &Brief) -> String {
    let x = |v: Option<f64>| format!("{:.1}", v.unwrap_or(0.0));
    let at = |s: Option<f64>| s.map_or("–".into(), mmss);
    // without the team size (older answers) nobody is in the last ranks
    let last = b.team_n.is_some_and(|n| radar_core::recent::verdict::is_bottom(&b.mode, b.rank as usize, n as usize));
    let bottom_n = b.team_n.map_or(4, |n| radar_core::recent::verdict::bottom_count(&b.mode, n as usize));
    let pair = |p: Option<[u32; 2]>, i: usize| p.map_or("–".into(), |p| p[i].to_string());
    let (rank, life) = (b.rank, mmss(b.life));
    let ctx = room_context(b.room);
    let room_or = |fallback: &str| ctx.clone().unwrap_or_else(|| fallback.to_string());
    let mut text = match b.v.as_str() {
        "support" if b.win == 1 => format!("本局获胜，基础经验队内第 {rank}。"),
        "support" => format!("本局落败，基础经验队内第 {rank}。"),
        "miracle" => format!("赢了，4 分钟后胜率最低到 {}，绝境翻盘。", pc(b.pmin)),
        "turned" => format!("赢了，胜率曾跌到 {}，裸经验第 {rank} 硬扛回来。", pc(b.pmin)),
        // user, 2026-12-16: "才区区-46%"
        "hard_carry" => format!("赢了，分房优劣才区区 {}，你经验全队第一硬C下来。", lean(b.wo)),
        "underdog_carry" => format!("赢了，{}，伤害打到同船平均 {} 倍、裸经验全队第一，硬生生以下克上。", room_or("壮丁房"), x(b.dr)),
        "carry" => "赢了，全队经验拿第一。".into(),
        "sudden_win" => format!("赢了，你 {life} 就沉，躺的。"),
        "steamroll" => format!("赢了，{} 速推，剩 {} 比 {}。", at(b.duration), pair(b.left, 0), pair(b.left, 1)),
        "underdog_feast" if rank <= 3 && b.dr.is_some_and(|d| d >= 1.0) => format!("赢了，{}，伤害同船平均 {} 倍，队内经验打到第 {rank}。", room_or("壮丁房"), x(b.dr)),
        "underdog_feast" if b.dr.is_some_and(|d| d >= 1.25) => format!("赢了，{}，伤害打到同船平均 {} 倍。", room_or("壮丁房"), x(b.dr)),
        "underdog_feast" => format!("赢了，{}，带走 {} 条船。", room_or("壮丁房"), b.kills),
        "top_bully" if b.dr.is_some_and(|d| d >= 1.5) => format!("赢了，{}，伤害打到同船平均 {} 倍，带走 {} 条船。", room_or("大班长局"), x(b.dr), b.kills),
        "top_bully" => format!("赢了，{}，带走 {} 条船。", room_or("大班长局"), b.kills),
        "feast" if rank <= 3 => format!("赢了，队内经验打到第 {rank}。"),
        "feast" if b.dr.is_some_and(|d| d >= 1.5) => format!("赢了，伤害打到同船平均 {} 倍。", x(b.dr)),
        "feast" => format!("赢了，带走 {} 条船。", b.kills),
        "carried" if last => match bottom_n {
            2 => format!("赢了，裸经验排第 {rank}（倒数两名），全靠队友带。"),
            4 => format!("赢了，裸经验排第 {rank}（倒数四名），全靠队友带。"),
            n => format!("赢了，裸经验排第 {rank}（倒数 {n} 名），全靠队友带。"),
        },
        "carried" if b.dr.is_some() => format!("赢了，但伤害才同船平均 {} 倍。", x(b.dr)),
        "carried" => "赢了，全靠队友带。".into(),
        "easy" if b.wo.is_some_and(|w| w >= 0.7) => format!("赢了，分房优劣 {}，开局就顺风。", lean(b.wo)),
        "easy" => format!("赢了，4 分钟后胜率一直没低于 {}。", pc(b.pmin)),
        "win" => "赢了，正常发挥。".into(),
        "thrown" => format!("输了，胜率到过 {}，翻车了。", pc(b.pmax)),
        "underdog_tried" => format!("输了，{}，伤害打到同船平均 {} 倍，经验排第 {rank} 尽力了。", room_or("壮丁房"), x(b.dr)),
        "tried" => format!("输了，经验排第 {rank} 尽力了。"),
        "top_fail" if b.life <= 240.0 && !b.alive => format!("输了，{}，才 {life} 就白给了，拿着班长船先回港。", room_or("大班长局")),
        "top_fail" if b.dr.is_some_and(|d| d < 0.65) => format!("输了，{}，伤害才同船平均 {} 倍，白当班长了。", room_or("大班长局"), x(b.dr)),
        "top_fail" => format!("输了，{}，这局白当班长还背了锅。", room_or("大班长局")),
        "instant" => format!("输了，才 {life} 就白给了。"),
        "sudden" if b.dr.is_some() => format!("输了，{life} 就白给了，伤害仅同船场均 {} 倍。", x(b.dr)),
        "sudden" => format!("输了，{life} 就白给了。"),
        "blame" => "输了，这局背了战犯，比同水平沉得早很多、没打出作用。".into(),
        "steamrolled" => format!("输了，{} 速崩，剩 {} 比 {}。", at(b.duration), pair(b.left, 0), pair(b.left, 1)),
        "collapse" => format!("输了，前 7 分钟我方沉了 {} 条，敌方只沉 {} 条。", pair(b.lost7, 0), pair(b.lost7, 1)),
        "underdog_jail" => {
            let room_txt = room_or("壮丁房");
            if let Some(sp) = b.spared {
                if sp.by > 0 && sp.potential > 0.0 {
                    format!("输了，{room_txt}，{life} 遭 {} 船集火，潜在 {} 后早沉，不算背锅。", sp.by, crate::battle::wan(Some(sp.potential)))
                } else if sp.by > 0 {
                    format!("输了，{room_txt}，{life} 遭 {} 船集火早沉，不算背锅。", sp.by)
                } else {
                    format!("输了，{room_txt}，{life} 抗压潜在 {} 后早沉，不算背锅。", crate::battle::wan(Some(sp.potential)))
                }
            } else if b.wo.is_some_and(|w| w <= 0.30) {
                format!("输了，{room_txt}，分房优劣 {}，双重坐牢。", lean(b.wo))
            } else if !b.alive && b.life <= 360.0 {
                format!("输了，{room_txt}，{life} 被高级船送走，小船难扛。")
            } else if last {
                format!("输了，{room_txt}，队内经验排第 {rank}（倒数 {bottom_n} 名）。")
            } else if b.dr.is_some() {
                format!("输了，{room_txt}，伤害才打到同船平均 {} 倍。", x(b.dr))
            } else {
                format!("输了，{room_txt}，小船纯坐牢。")
            }
        }
        "fed_rigged" if last => format!("输了，分房优劣 {}，队内经验第 {rank}（倒数 {bottom_n} 名）。", lean(b.wo)),
        "fed_rigged" => format!("输了，分房优劣 {}，伤害 {}，不到同船平均一半。", lean(b.wo), sp(Some(b.damage))),
        "fed" if last => match bottom_n {
            2 => format!("输了，队内经验排第 {rank}，掉到倒数两名了。"),
            4 => format!("输了，队内经验排第 {rank}，掉到倒数四名了。"),
            n => format!("输了，队内经验排第 {rank}，掉到倒数 {n} 名了。"),
        },
        "fed" if b.dr.is_some() => format!("输了，伤害才打到同船平均 {} 倍。", x(b.dr)),
        "fed" => "输了，没打出作用。".into(),
        "rigged" => format!("输了，开局分房优劣才 {}。", lean(b.wo)),
        "dmg_loss" => format!("输了，伤害打了同船平均 {} 倍，可队内经验只排第 {rank}。", x(b.dr)),
        "helpless" => format!("输了，4 分钟后胜率最高也就 {}。", pc(b.pmax)),
        "close" => "输了，打到快结束还在五五开。".into(),
        "loss" => "输了，正常一局。".into(),
        "draw" => "平局。".into(),
        _ => String::new(),
    };
    if !matches!(b.v.as_str(), "underdog_carry" | "underdog_feast" | "top_bully" | "underdog_tried" | "top_fail" | "underdog_jail" | "support" | "draw" | "")
        && let Some(prefix) = ctx
    {
        // a sentence of its own: the table has `text` whole
        text = format!("{prefix}。{text}");
    }
    if b.room.is_some_and(|r| r.is_big_top()) && b.dr.is_some_and(|d| d >= 1.3) && b.rank > 2 && b.v != "top_fail" {
        text.push_str("（班长打低级船吃经验惩罚，裸经验会偏低）");
    }
    text
}

/// Text with some of it bold: (text, bold).
pub type Runs = Vec<(String, bool)>;

/// The sentences under a day's chart: how the rooms that leaned went, the grid cell's line, then the rooms two tiers
/// Two lines, the tiers on the second (as the user drew it). Only for a day with WG偏心率 (`wo_n > 0`); empty when none of it applies.
pub fn say(c: &Card) -> Vec<Runs> {
    let went = |name: &str, leaned: fn(f64) -> bool| -> Runs {
        let rooms: Vec<&Brief> = c.rows.iter().filter(|r| !r.is_draw() && r.wo.is_some_and(leaned)).collect();
        let (n, won) = (rooms.len(), rooms.iter().filter(|r| r.win == 1).count());
        let how = match (n, won) {
            (0, _) => return Runs::new(),
            (1, 0) => " 局输了",
            (1, _) => " 局赢了",
            (_, 0) => " 局全输",
            _ if won == n => " 局全赢",
            _ => return vec![(format!("{name} "), false), bold(n), (" 局赢 ".into(), false), bold(won), (" 局".into(), false)],
        };
        vec![(format!("{name} "), false), bold(n), (how.into(), false)]
    };
    let rooms: Vec<Runs> = [went("顺风", |w| w > 0.55), went("逆风", |w| w < 0.45)].into_iter().filter(|r| !r.is_empty()).collect();
    let mut first = rooms.join(&("，".to_string(), false));
    if !first.is_empty() {
        first.push(("。".into(), false));
    }
    first.extend(c.lean.and_then(|l| cell_line(&l, lost_more(c))).map(|line| (format!("{line}。"), false)));
    [first, tier_line(c)].into_iter().filter(|l| !l.is_empty()).collect()
}
fn bold(n: usize) -> (String, bool) {
    (n.to_string(), true)
}
/// `12 局里 5 局被抓去高级房当壮丁，全场就我坐小孩那桌。`: the joke goes by the date, the same all day.
fn tier_line(c: &Card) -> Runs {
    let rooms: Vec<TierRoom> = c.rows.iter().filter(|r| !r.is_draw()).filter_map(|r| r.room).collect();
    let (n, up, top) = (rooms.len(), rooms.iter().filter(|r| r.is_underdog()).count(), rooms.iter().filter(|r| r.is_big_top()).count());
    let t = |s: &str| (s.to_string(), false);
    let (many_up, many_top) = (n >= 3 && up * 2 >= n, n >= 3 && top * 5 >= n * 2);
    let (mut r, jokes) = match (up, top) {
        (0, 0) => return Runs::new(),
        (_, 0) => (vec![bold(n), t(" 局里 "), bold(up), t(" 局被抓去高级房当壮丁")], TIER_COPY[usize::from(many_up)]),
        (0, _) => (vec![bold(n), t(" 局里 "), bold(top), t(" 局当班长")], TIER_COPY[2]),
        _ => (vec![bold(n), t(" 局里 "), bold(up), t(" 局当壮丁、"), bold(top), t(" 局当班长")], TIER_COPY[3]),
    };
    // what the day's wins make of it takes its turn with the others
    let against = c.lean.and_then(|l| l.cell).is_some_and(|cell| cell[0] >= 2 && cell[1] <= 2);
    let roast = if many_up && against {
        Some("又被抓壮丁又分菜队友，今天双重坐牢")
    } else if many_up && !lost_more(c) {
        Some("天天进壮丁房还能正胜率，硬骨头")
    } else if many_top && c.total.win < 45.0 {
        Some("把把当班长都能输，今天真怪不了 WG 了")
    } else if many_top && c.total.win >= 65.0 {
        Some("班长位拿到手软，今天纯属降维打击")
    } else {
        None
    };
    let turn = day_number(&c.from).rem_euclid(jokes.len() as i64 + i64::from(roast.is_some())) as usize;
    r.push((jokes.get(turn).map_or_else(|| format!("。{}。", roast.unwrap_or_default()), |joke| format!("，{joke}。")), false));
    r
}

/// The day chart's subtitle: `12-11 · 分房波动 **53%** · 整体优劣 **−16%**`.
pub fn lean_line(place: &str, lean: Option<&Lean>) -> Runs {
    let Some(l) = lean else { return vec![(place.to_string(), false)] };
    vec![(format!("{place} · 分房波动 "), false), (spread_text(l), true), (" · 整体优劣 ".into(), false), (net_text(l), true)]
}
/// The subtitles' "where": the period or the day.
pub fn place(day: Option<&str>, days: u16) -> String {
    if let Some(d) = day { return d.get(5..).unwrap_or(d).to_string(); }
    if days == 1 { return crate::lang::t("今天").trim().to_owned(); }
    crate::lang::fmt("近 {} 天", &[&days.to_string()])
}
/// The day chart's title.
pub fn hand_title(today: bool) -> &'static str {
    if today { "今天分房顺不顺" } else { "这天分房顺不顺" }
}
/// Instead of the day chart, for a day without WG偏心率.
pub const NO_WO_DAY: &str = "这天没记分房优劣，12-11 晚起才有。";
/// Under the 7-day chart: `12-09、12-10 没有 WG偏心率的记录。`
pub fn no_wo_days(days: &[&str]) -> Option<String> {
    (!days.is_empty()).then(|| format!("{} 没记分房优劣。", days.iter().map(|d| d.get(5..).unwrap_or(d)).collect::<Vec<_>>().join("、")))
}
/// The 7-day chart: the win-rate line, the spread's dashed line, and the two parts stacked under it.
pub const DAILY_LEGEND: [&str; 4] = ["实际胜率", "分房波动", "制裁", "躺赢"];
/// The two hues of the 分房 row, and the tile of a battle without the number (only when some are).
pub const HAND_LEGEND: [&str; 3] = ["顺风", "逆风", "– 无记录"];
/// The day chart's two rows, top to bottom.
pub const HAND_ROWS: [&str; 2] = ["分房", "结果"];
