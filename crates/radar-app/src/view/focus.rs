//! The pages of a battle: 重点 with its swings, and 数据. 阵容 is in roster.rs.
use super::*;

/// 重点, 阵容 or 数据 of `b`.
pub(super) fn battle(pen: &mut Pen, m: &Model, b: &Battle, d: &Lists, v: &View, mut y: f32) -> f32 {
    let clan = b.mode == "clan" || m.brief.as_ref().is_some_and(|b| b.mode == "clan");
    if let (Tab::Focus, Some(brief)) = (v.tab, m.brief.as_ref().filter(|_| clan && m.past.is_some())) {
        y = history::title(pen, brief, true, d, y);
        y = history::clan_facts(pen, brief, v, y);
    }
    if m.past.is_none() && !b.waits("stats") {
        // a replay is not the live battle: 重查 would ask the live service
        y = failed(pen, b, y, d.playback.is_none());
    }
    if v.tab == Tab::Focus && m.past.is_none() && !m.ended && !b.waits("stats") {
        y = why::card(pen, m, b, v, y);
    }
    if v.tab == Tab::Focus
        && let Some(bd) = breakdown(m, b, v.prefs.zh)
    {
        y = breakdown_card(pen, &bd, y);
    }
    if let (Tab::Focus, Some(f)) = (v.tab, m.frame.as_ref().filter(|_| !m.ended && m.past.is_none() && !b.waits("stats"))) {
        y = alerts(pen, f, b, v, y);
        y = sinking(pen, m, b, v, y);
    }
    match (v.tab, m.weighed()) {
        (Tab::Roster, _) => return roster::roster(pen, m, b, d.notes, v, y + 12.0),
        (Tab::Numbers, _) | (_, None) if b.waits("stats") => return note(pen, y, "查水表中", true),
        (Tab::Numbers, _) => return numbers(pen, m, b, v, y + 12.0),
        (Tab::Focus, Some(f)) => {
            // a clan battle has no 我方胜率支柱 (user, 2026-12-17: "cw不显示我方要保的船")
            for (ally, title, hint, color, tip) in [(false, "敌方胜率支柱", "沉了它涨多少", US, "kill_first"), (true, "我方胜率支柱", "它沉了掉多少", THEM, "protect")].into_iter().filter(|l| !l.0 || b.mode != "clan") {
                let row = |w: &ShipWeight| {
                    let p = b.player(w.account);
                    (p.map_or("?", |p| p.ship_name(v.prefs.zh)), p.map_or("", |p| kind_zh(&p.ship.kind)), vec![(pp(w.dp, 1), color)])
                };
                // user, 2026-12-12: "预警多显示,要保那个少显示点也可以,不怎么重要": one ally to keep, two enemies to sink
                let ships: Vec<_> = top2(&f.ship_weights, ally).into_iter().take(if ally { 1 } else { 2 }).collect();
                y = pen.list(y, title, hint, tip, 20.0, &ships.iter().map(|w| row(w)).collect::<Vec<_>>());
                for (i, w) in ships.iter().enumerate() {
                    let up = 48.0 * (ships.len() - i) as f32;
                    track(pen, m, v, w.account, Rect::new(pen.pane.0, y - up, pen.pane.1 - pen.pane.0, 48.0));
                }
            }
            y = turns(pen, m, b, y);
        }
        // a battle that is over has no 小心 (user, 2026-12-13: "这里就不显示小心了，就显示超常发挥的人和战犯以及他们的数据");
        // a clan battle is told by its swings first, then by who did what
        _ if !clan && (m.ended || m.past.is_some()) => y = after::after(pen, m, b, d, v, y),
        _ if m.ended || m.past.is_some() => {
            y = turns(pen, m, b, y);
            if let Some(r) = &m.review {
                y = review::review(pen, r, b, y);
            }
        }
        _ => {
            y = turns(pen, m, b, y);
            let (threats, soft) = threats_and_soft(b);
            for (title, players, tip) in [("硬茬", threats, "careful"), ("突破口", soft, "easy")] {
                let rows: Vec<_> = players.iter().map(|p| (p.ship_name(v.prefs.zh), kind_zh(&p.ship.kind), vec![(p.key_figure(), INK)])).collect();
                y = pen.list(y, title, "", tip, 20.0, &rows);
            }
        }
    }
    y
}

/// The line of a ship, `r`: a click tracks her in 胜率解读, and she is marked in both while she is, or is pointed at.
fn track(pen: &mut Pen, m: &Model, v: &View, account: i64, r: Rect) {
    let Some(seat) = why::seat_of(m, account).filter(|_| v.prefs.why) else { return };
    pen.hit(r, Hit::Pin(seat));
    if why::lit(v, Some(seat)) {
        why::ring(pen, r);
    }
}

/// How many players' stats could not be read, and 重试 once nobody is being looked up any more.
fn failed(pen: &mut Pen, b: &Battle, mut y: f32, retry: bool) -> f32 {
    let failed: Vec<_> = b.everyone().filter(|p| p.status == "unavailable").collect();
    if failed.is_empty() {
        return y;
    }
    y += 12.0;
    let (text, line) = (format!("{} 人水表没查到", failed.len()), y + base(24.0, 16.0));
    let after = pen.pane.0 + pen.width(&text, (16.0, 400, MUTE)) + 12.0;
    pen.text(&text, pen.pane.0, line, Align::Left, (16.0, 400, MUTE));
    if failed.iter().any(|p| p.waits("stats")) {
        pen.spin(after, line);
    } else if retry {
        let w = pen.width("重查", (16.0, 600, INK));
        pen.styled("重查", after, line, Align::Left, (16.0, 600, INK), TextStyle { underline: true, ..Default::default() });
        pen.hit(Rect::new(after, y, w, 24.0), Hit::Retry);
    }
    y + 24.0
}

/// How tall the strip of 沉没风险 is.
pub const SINK_H: f32 = 58.0;
/// How long a ship named for the first time stands on yellow, and when that starts to fade.
pub const SINK_GLOW: (f32, f32) = (3.0, 2.4);

/// 沉没风险: the ships likely to sink within two minutes on one strip, a third of the width each (user, 2026-12-22, from
/// the mock-ups: 「C 一条横排」), under 预警 and folded to its heading while it names nobody (user, 2026-12-23: "在现有重点预警下增加",
/// "空名单折叠"). Its switch is on its heading ("沉没风险改成在重点那有个小开关").
fn sinking(pen: &mut Pen, m: &Model, b: &Battle, v: &View, y: f32) -> f32 {
    let Some(rows) = m.sinking() else { return y };
    let (left, right) = pen.pane;
    let top = pen.heading(y, "沉没风险 · 未来 2 分钟", "");
    let mid = y + 14.0 + 12.75;
    pen.check(Rect::new(right - 36.0, mid - 10.0, 20.0, 20.0), 2.0, v.prefs.sink);
    pen.hit(Rect::new(right - 46.0, y + 14.0, 46.0, 25.5), Hit::Toggle(Toggle::Sink));
    pen.tip(Rect::new(left, y + 14.0, right - left, 25.5), "sink");
    let shown: Vec<_> = rows.iter().filter_map(|r| Some((r, b.player(r.account)?))).take(3).collect();
    if !v.prefs.sink || shown.is_empty() {
        if v.prefs.sink {
            pen.text("暂无", right - 46.0, y + 14.0 + base(25.5, 17.0), Align::Right, (15.0, 400, MUTE));
        }
        return top;
    }
    let (w, h) = ((right - left) / 3.0, SINK_H);
    pen.fill(left, top, right - left, h, 8.0, WHITE);
    for (i, (r, p)) in shown.into_iter().enumerate() {
        let x = left + w * i as f32;
        if r.alert != 0 && (r.alert, true) == (v.fx.sink.0, v.fx.sink.1 < SINK_GLOW.0) {
            let k = 1.0 - ((v.fx.sink.1 - SINK_GLOW.1) / (SINK_GLOW.0 - SINK_GLOW.1)).clamp(0.0, 1.0);
            // mixed, not see-through: the round end and the square one lie over each other
            let (to, mix) = (Color::hex(0xfdf0d5, 1.0), |a: f32, b: f32| a + (b - a) * k);
            let glow = Color { r: mix(1.0, to.r), g: mix(1.0, to.g), b: mix(1.0, to.b), a: 1.0 };
            pen.fill(x, top, w, h, if i == 1 { 0.0 } else { 8.0 }, glow);
            if i != 1 {
                pen.fill(if i == 0 { x + w / 2.0 } else { x }, top, w / 2.0, h, 0.0, glow);
            }
        }
        let (ours, odds, fig) = (r.side == 0, r.odds(), (21.0, 600, INK));
        let side = if ours { US } else { THEM };
        // too narrow for the side's word: the name has its colour instead
        let wide = w >= 170.0;
        let (mut at, end) = (x + 12.0, x + w - 12.0);
        if wide {
            let (word, ink) = (if ours { "我方" } else { "敌方" }, (16.0, 600, side));
            pen.text(word, at, top + 8.0 + base(24.0, 16.0), Align::Left, ink);
            at += pen.width(word, ink) + 8.0;
        }
        pen.put(&odds, end, top + 4.25 + base(31.5, 21.0), Align::Right, fig);
        let room = (end - pen.wide(&odds, fig) - 8.0 - at).max(0.0);
        pen.ell(p.ship_name(v.prefs.zh), at, top + 5.0 + base(30.0, 20.0), room, Align::Left, (20.0, 600, if wide { INK } else { side }));
        // who sails it, as two may sail the same ship; by his number in 主播模式
        let who = if p.is_self { crate::lang::t("你").into_owned() } else { p.short_name() };
        pen.cut(&who, at, top + 35.0 + base(17.0, 13.0), (end - at).max(0.0), Align::Left, (13.0, 400, MUTE));
        let ship = crate::lang::t(p.ship_name(v.prefs.zh)).into_owned();
        let said = crate::lang::fmt("{}（{}）：2分钟内沉没的可能约 {}。", &[&ship, &who, &odds]);
        pen.say(Rect::new(x, top, w, h), "sink_ship", Words::Text(said), false, 0.0);
        track(pen, m, v, r.account, Rect::new(x, top, w, h));
    }
    for i in 1..3 {
        pen.fill(left + w * i as f32, top, pen.hair, h, 0.0, LINE);
    }
    top + h
}

/// 预警: who stands out against his own level right now, five at most, above everything else on the page. A clan
fn alerts(pen: &mut Pen, f: &Live, b: &Battle, v: &View, y: f32) -> f32 {
    let row = |a: &Alert| {
        let (p, (why, figure)) = (b.player(a.account)?, f.says(a)?);
        let why_text = format!("{}{why}", if a.ally { "我方" } else { "敌方" });
        let reason = format!("{} · {} · {}", p.short_name(), crate::lang::t(kind_zh(&p.ship.kind)), crate::lang::t(&why_text));
        Some((p.ship_name(v.prefs.zh), reason, vec![(figure, if a.ally { US } else { THEM })]))
    };
    let (span, tip) = if b.mode == "clan" { ("近 30 秒", "clan_alerts") } else { ("近 3 分钟", "alerts") };
    let rows: Vec<_> = f.alerts.iter().filter_map(row).take(5).collect();
    if !rows.is_empty() {
        return pen.list_raw(y, "预警", span, tip, 20.0, &rows);
    }
    // user, 2026-12-12: "加一行暂无": the heading stays while nobody stands out, so that it is seen to be watched
    let y = pen.list(y, "预警", span, tip, 20.0, &[("", "", Vec::new())]);
    pen.text("平静", pen.pane.0 + 16.0, y - 36.0 + base(24.0, 16.0), Align::Left, (16.0, 400, MUTE));
    y
}

/// What a swing is put down to, in words.
pub(super) fn cause(c: &Cause, b: &Battle, zh: bool) -> String {
    let who = || format!("{} {}", if c.ally == Some(true) { "我方" } else { "敌方" }, c.account.and_then(|a| b.player(a)).map_or("?", |p| p.ship_name(zh)));
    let (before, after) = c.hp.unwrap_or((0.0, 0.0));
    let share = |v: f64| format!("{:.0}%", v * 100.0);
    match c.kind.as_str() {
        "sink" if c.seen == Some(false) && before >= 0.99 => format!("{} 沉了(没点亮过)", who()),
        "sink" if before >= 0.6 => format!("{} 被秒({}血)", who(), share(before)),
        "sink" => format!("{} 沉了", who()),
        "m5" => "5分钟模型校准".into(),
        // user, 2026-12-17: "切换模型会显示原因未知", "军备竞赛抢占buff也会显示原因未知"
        "start" => "2分钟切换实时模型".into(),
        "pick" if c.ally == Some(true) => "我方抢到增益".into(),
        "pick" => "敌方抢到增益".into(),
        "gone" => format!("{} 掉线", who()),
        "back" => format!("{} 重连", who()),
        "health" if c.seen == Some(false) => format!("{} 血量 {:.0}%→{:.0}%(刚点亮)", who(), before * 100.0, after * 100.0),
        "health" => format!("{} 血量 {:.0}%→{:.0}%", who(), before * 100.0, after * 100.0),
        "zone" => {
            let letter = (b'A' + c.zone.unwrap_or(0).min(25) as u8) as char;
            format!("{letter}点{}", match c.owner.as_deref() {
                Some("ally") => "被我方占领",
                Some("enemy") => "被敌方占领",
                _ => "变成中立",
            })
        }
        // the owner stays, the capturer changed (20261218_194019 at 10:32 was 原因不明)
        "capture" => {
            let letter = (b'A' + c.zone.unwrap_or(0).min(25) as u8) as char;
            format!("{letter}点{}", match c.ally {
                Some(true) => "我方开始占",
                Some(false) => "敌方开始占",
                None => "没人占了",
            })
        }
        _ => "原因不明".into(),
    }
}

/// How far a swing moved the chance, as its two ends are shown rounded: "+9", "−32". The replay's chips subtracted
/// first and could say one point other than 重点 for the same swing.
pub(super) fn moved(s: &Swing) -> String {
    let (from, to) = ((s.p0 * 100.0).round(), (s.p1 * 100.0).round());
    format!("{}{:.0}", if to > from { "+" } else { "−" }, (to - from).abs())
}

/// A swing in words: when, what it is put down to, from where to where, how far, and whether it was for us.
pub(super) struct Turn {
    pub at: String,
    pub why: String,
    pub beside: String,
    pub moved: String,
    pub up: bool,
}

/// The swings of 拐点 and the note beside its heading.
pub(super) fn swings(m: &Model, b: &Battle, zh: bool) -> (Vec<Turn>, String) {
    let (shown, more) = told(&m.swings, TOLD);
    let rows = shown.iter().map(|s| {
        let (from, to) = ((s.p0 * 100.0).round(), (s.p1 * 100.0).round());
        // the largest cause; a row has no room for the second
        let why = s.causes.first().map_or("原因不明".into(), |c| cause(c, b, zh)) + if s.causes.len() > 1 { " 等" } else { "" };
        // a side about to win on points: that, not the last ships, is what the chance goes by
        let close = |i: usize| s.score.get(i).copied().flatten().filter(|v| *v >= 900.0);
        let beside = match (to > from, close(0), close(1)) {
            (true, Some(ours), _) => format!("我方已{ours:.0}分"),
            (false, _, Some(theirs)) => format!("敌方已{theirs:.0}分"),
            _ => format!("{from:.0}→{to:.0}%"),
        };
        Turn { at: mmss(s.to), why, beside, moved: moved(s), up: to > from }
    }).collect();
    (rows, if more > 0 { format!("另有 {more} 处小波动") } else { "10秒内变8个点以上".into() })
}

/// 拐点: where the win chance swung and why, under `y`. Returns the bottom; `y` itself when there is none.
fn turns(pen: &mut Pen, m: &Model, b: &Battle, y: f32) -> f32 {
    let (rows, note) = swings(m, b, pen.zh);
    if rows.is_empty() {
        return y;
    }
    let rows: Vec<_> = rows.into_iter().map(|s| (s.why, format!("{}　{}", s.at, s.beside), vec![(s.moved, if s.up { US } else { THEM })])).collect();
    pen.list(y, "拐点", &note, "swings", 17.0, &rows)
}

/// The track under each name of 数据, half of it each side's.
const TRACK: f32 = 96.0;

/// How far we are ahead, −1 (they lead by `full` or more) to 1; none when a side has no figure.
pub(super) fn ahead(ours: Option<f64>, theirs: Option<f64>, full: f64) -> Option<f64> {
    Some(((ours? - theirs?) / full).clamp(-1.0, 1.0))
}

/// 数据: the two sides in numbers, and what each zone is worth while the battle runs.
fn numbers(pen: &mut Pen, m: &Model, b: &Battle, v: &View, top: f32) -> f32 {
    let (a, e) = (&b.allies, &b.enemies);
    let share = |p: Option<f64>| (pct(p.map(|p| p * 100.0), 1), pct(p.map(|p| 100.0 - p * 100.0), 1));
    let ratio = |t: &Team| t.avg_damage_ratio.map_or("–".into(), |r| format!("{r:.2}"));
    let bots = |t: &Team| t.players.iter().filter(|p| p.is_bot()).count() as f64;
    // the gap against the larger of the two, full at half of it
    let rel = |o: Option<f64>, t: Option<f64>| {
        let most = o?.max(t?);
        ahead(Some(o? / most), Some(t? / most), 0.5).filter(|_| most > 0.0)
    };
    let mut rows: Vec<(String, (String, String), &str, Option<f64>)> = Vec::new();
    if let Some(r) = m.weighed().and_then(|f| f.risk.as_ref()) {
        // fewer is better
        rows.push(("2分钟连沉风险".into(), (pct(Some(r.ours * 100.0), 0), pct(Some(r.theirs * 100.0), 0)), "n_risk", ahead(Some(r.theirs * 100.0), Some(r.ours * 100.0), 20.0)));
    }
    if b.mode != "clan" {
        let fc = m.opening_p().or_else(|| m.forecast());
        let p = fc.map(|p| p * 100.0);
        rows.push((side::FORECAST.into(), share(fc), "n_forecast", ahead(p, p.map(|p| 100.0 - p), 20.0)));
    }
    // a battle from the history has no frame: its line in /recent has the same number (user, 2026-12-15: "加")
    let without = m.frame.as_ref().and_then(|f| f.own.as_ref()).map(|o| o.without).or_else(|| m.brief.as_ref().filter(|_| m.past.is_some())?.wo);
    if let Some(w) = without {
        // the same ±% as the big figure: one side's gain is the other's loss; ±20 % is as full as 60 : 40
        rows.push(("分房优劣".into(), (lean(Some(w)), lean(Some(1.0 - w))), "n_without", ahead(Some(w * 100.0), Some(100.0 - w * 100.0), 20.0)));
    }
    rows.push(("队伍均分".into(), (int(a.avg_score), int(e.avg_score)), "n_score", rel(a.avg_score, e.avg_score)));
    // two teams' averages are rarely more than a few points apart
    rows.push(("平均胜率".into(), (pct(a.avg_win_rate, 1), pct(e.avg_win_rate, 1)), "n_winrate", ahead(a.avg_win_rate, e.avg_win_rate, 5.0)));
    rows.push(("同船场均比".into(), (ratio(a), ratio(e)), "n_ratio", rel(a.avg_damage_ratio, e.avg_damage_ratio)));
    rows.extend(classes(b).into_iter().map(|(kind, ours, theirs)| (format!("{kind}均分"), (int(ours), int(theirs)), "n_class", rel(ours, theirs))));
    if bots(a) + bots(e) > 0.0 {
        rows.push(("脚本".into(), (bots(a).to_string(), bots(e).to_string()), "n_afk", ahead(Some(bots(e)), Some(bots(a)), 3.0)));
    }
    let (left, right) = (pen.pane.0 + 10.0, pen.pane.1 - 10.0);
    let middle = (right - left - 120.0) / 4.0; // of the columns beside the 120 wide one
    let head = 22.0;
    let mut y = top + 20.0 + head + 36.0 * rows.len() as f32;
    pen.fill(pen.pane.0, top, pen.pane.1 - pen.pane.0, y - top, 8.0, WHITE);
    let said = top + 10.0 + head / 2.0 - 9.75 + base(19.5, 13.0);
    pen.text("我方", left + middle, said, Align::Center, (13.0, 400, MUTE));
    pen.text("敌方", right - middle, said, Align::Center, (13.0, 400, MUTE));
    for (i, (name, (ours, theirs), tip, lead)) in rows.iter().enumerate() {
        let row = top + 10.0 + head + 36.0 * i as f32;
        let c = row + 18.0 + if i > 0 { pen.hair / 2.0 } else { 0.0 };
        if i > 0 {
            pen.hairline(left, row, right - left);
        }
        pen.tip(Rect::new(left, row, right - left, 36.0), tip);
        // C1 (user, 2026-12-17): the side ahead in its colour, the other grey, and a bar out of the middle towards it
        let lead = lead.filter(|l| *l != 0.0);
        let ink = |ahead: bool| match lead {
            None => (17.0, 600, INK),
            Some(l) if (l > 0.0) == ahead => (17.0, 600, if ahead { US } else { THEM }),
            _ => (17.0, 400, DEAD),
        };
        let figure = c - 12.75 + base(25.5, 17.0);
        pen.text(ours, left + middle, figure, Align::Center, ink(true));
        pen.text(theirs, right - middle, figure, Align::Center, ink(false));
        let mid = (left + right) / 2.0;
        pen.text(name, mid, c - 4.0 - 11.25 + base(22.5, 15.0), Align::Center, (15.0, 400, MUTE));
        pen.fill(mid - TRACK / 2.0, c + 9.0, TRACK, 3.0, 1.5, LINE);
        pen.fill(mid - 0.5, c + 7.0, 1.0, 7.0, 0.0, DEAD);
        if let Some(l) = lead {
            let w = (l.abs() as f32 * TRACK / 2.0).max(3.0);
            pen.fill(if l > 0.0 { mid - w } else { mid }, c + 9.0, w, 3.0, 1.5, if l > 0.0 { US } else { THEM });
        }
    }
    if let Some(f) = m.weighed().filter(|f| !f.zone_weights.is_empty()) {
        let row = |z: &ZoneWeight| {
            let owner = match z.owner.as_str() {
                "ally" => "我方",
                "enemy" => "敌方",
                _ => "中立",
            };
            let figure = |d: Option<f64>, word, color| Some((format!("{word} {}", pp(d?, 1)), color));
            let figures = [figure(z.if_ours, "占", US), figure(z.if_theirs, "丢", THEM)];
            ("ABCDEFGH".get(z.zone..=z.zone).unwrap_or("?"), owner, figures.into_iter().flatten().collect())
        };
        y = pen.list(y, "占点", "易手后胜率变化", "zones", 20.0, &f.zone_weights.iter().map(row).collect::<Vec<_>>());
        for (i, z) in f.zone_weights.iter().enumerate().filter(|_| v.prefs.why && m.joint.as_ref().is_some_and(|j| j.story.is_some())) {
            let (r, key) = (Rect::new(pen.pane.0, y - 48.0 * (f.zone_weights.len() - i) as f32, pen.pane.1 - pen.pane.0, 48.0), u8::try_from(z.zone + 26).ok().filter(|k| trackable(*k)));
            pen.hits.extend(key.and_then(|k| Some((pen.seen(r)?, Hit::Pin(k)))));
            if why::lit(v, key) {
                why::ring(pen, r);
            }
        }
    }
    y
}

fn signed_int(v: f64) -> String {
    let r = v.round();
    if r == 0.0 { "0".into() } else { format!("{}{}", if r < 0.0 { "−" } else { "+" }, r.abs()) }
}

/// 开局胜率拆解: what the opening win chance is made of, for the first two minutes of a battle.
pub(super) struct Breakdown {
    /// In percent, as the card says it.
    pub p: i32,
    /// (name, what it goes by, points from 50 %), the worst for us first and the rest last: 50 and these make up `p`.
    pub rows: Vec<(&'static str, Said, i32)>,
    /// The two best of theirs and the two worst of ours, the user aside.
    pub names: [(&'static str, String); 2],
}

/// Words one after the other, each in its colour.
type Said = Vec<(String, Color)>;

/// `parts` in whole points that add up to `total`: rounded down, and the points left go to who lost most by it.
fn whole(parts: &[f64], total: i32) -> Vec<i32> {
    let mut out: Vec<i32> = parts.iter().map(|x| x.floor() as i32).collect();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| (parts[*b] - parts[*b].floor()).total_cmp(&(parts[*a] - parts[*a].floor())));
    let left = (total - out.iter().sum::<i32>()).max(0) as usize;
    order.iter().take(left).for_each(|i| out[*i] += 1);
    out
}

pub(super) fn breakdown(m: &Model, b: &Battle, zh: bool) -> Option<Breakdown> {
    if m.ended || m.past.is_some() || b.mode == "clan" || b.waits("stats") || m.frame.as_ref()?.sec.is_some_and(|s| s >= 120.0) {
        return None;
    }
    let parts = m.joint.as_ref()?.parts.as_ref()?;
    // whom a score can be read of: not 脚本, and a hidden record by its estimate
    let rated = |players: &[Player]| -> Vec<(f64, usize)> {
        players.iter().enumerate().filter(|(_, p)| !p.is_bot()).filter_map(|(i, p)| Some((p.score.or(p.estimate.map(|e| e.pr))?, i))).collect()
    };
    let (ours, theirs) = (rated(&b.allies.players), rated(&b.enemies.players));
    let average = |rated: &[(f64, usize)], team: &Team, kind: &str| {
        let of: Vec<f64> = rated.iter().filter(|r| team.players[r.1].ship.kind == kind).map(|r| r.0).collect();
        (!of.is_empty()).then(|| of.iter().sum::<f64>() / of.len() as f64)
    };
    let p = (parts.p * 100.0).round() as i32;
    let points: Vec<f64> = parts.classes.iter().map(|c| c.1).chain([parts.rest, parts.personal]).collect();
    let mut points = whole(&points, p - 50);
    let (personal, rest) = (points.pop()?, points.pop()?);
    let mut rows: Vec<_> = parts.classes.iter().zip(points).map(|((kind, _), n)| {
        let said = match (average(&ours, &b.allies, kind), average(&theirs, &b.enemies, kind)) {
            (Some(a), Some(e)) => {
                // each side's average by how strong it is, as in 阵容
                let words = crate::lang::t("均分 {} vs {}");
                let mut scores = [a, e].map(|s| (int(Some(s)), roster::score_color(s))).into_iter();
                words.split("{}").flat_map(|w| [Some((w.to_owned(), INK)), scores.next()]).flatten().collect()
            }
            _ => Said::new(),
        };
        (kind_zh(KIND_KEYS.iter().find(|k| *k == kind).copied().unwrap_or("Unknown")), said, n)
    }).collect();
    rows.sort_by_key(|r| r.2);
    rows.push(("其他", vec![(crate::lang::t("船只、等级、组队、地图").into_owned(), INK)], rest));
    if personal != 0 {
        rows.push(("个人修正", vec![(crate::lang::t("本机近期对局").into_owned(), INK)], personal));
    }
    let two = |mut rated: Vec<(f64, usize)>, team: &Team, best: bool| {
        // nobody is named the best or the weakest on an estimate
        rated.retain(|r| !team.players[r.1].is_self && team.players[r.1].status != "hidden");
        rated.sort_by(|a, b| if best { b.0.total_cmp(&a.0) } else { a.0.total_cmp(&b.0) });
        rated.iter().take(2).map(|(s, i)| format!("{} {}", crate::lang::t(team.players[*i].ship_name(zh)), int(Some(*s)))).collect::<Vec<_>>().join(" · ")
    };
    let names = [("敌方最强", two(theirs, &b.enemies, true)), ("我方最弱", two(ours, &b.allies, false))];
    Some(Breakdown { p, rows, names })
}

const KIND_KEYS: [&str; 5] = ["AirCarrier", "Battleship", "Cruiser", "Destroyer", "Submarine"];

fn breakdown_card(pen: &mut Pen, bd: &Breakdown, y: f32) -> f32 {
    let top = y + 12.0;
    let (left, right) = pen.pane;
    let card = pen.card(top);
    let side = |n: i32| match n {
        1.. => US,
        0 => MUTE,
        _ => THEM,
    };
    let (x, rx) = (left + 16.0, right - 14.0);
    let (title, figure, note) = ((16.0, 700, INK), (16.0, 700, side(bd.p - 50)), (13.0, 400, MUTE));
    let head = top + 12.0 + base(22.0, 16.0);
    pen.text("开局胜率拆解", x, head, Align::Left, title);
    let at = x + pen.width("开局胜率拆解", title) + 8.0;
    let p = format!("{}%", bd.p);
    pen.put(&p, at, head, Align::Left, figure);
    if at + pen.wide(&p, figure) + 12.0 + pen.width("从50%算起", note) <= rx {
        pen.text("从50%算起", rx, head, Align::Right, note);
    }
    let mut cy = top + 42.0;
    pen.hairline(left + 12.0, cy, right - left - 24.0);
    cy += 6.0;
    let label = (13.5, 600, MUTE);
    let names = bd.names.iter().filter(|n| !n.1.is_empty());
    let column = bd.rows.iter().map(|r| r.0).chain(names.clone().map(|n| n.0)).map(|l| pen.width(l, label)).fold(0.0, f32::max).min(115.0) + 12.0;
    let mut row = |pen: &mut Pen, name: &str, detail: &[(String, Color)], points: Option<i32>| {
        let line = cy + base(24.0, 13.5);
        pen.ell(name, x, line, column - 6.0, Align::Left, label);
        let mut end = rx;
        if let Some(n) = points {
            let (text, ink) = (signed_int(f64::from(n)), (13.5, 700, side(n)));
            pen.put(&text, rx, line, Align::Right, ink);
            end -= pen.wide(&text, ink) + 10.0;
        }
        let mut at = x + column;
        for (words, color) in detail {
            let ink = (13.5, if *color == INK { 400 } else { 600 }, *color);
            pen.cut(words, at, line, (end - at).max(0.0), Align::Left, ink);
            at += pen.wide(words, ink);
        }
        cy += 24.0;
    };
    for (name, detail, n) in &bd.rows {
        row(pen, name, detail, Some(*n));
    }
    for (name, detail) in names {
        row(pen, name, &[(detail.clone(), INK)], None);
    }
    let bottom = cy + 10.0;
    pen.grow(card, bottom - top);
    pen.item(Kind::Border { rect: Rect::new(left, top, right - left, bottom - top), radius: 8.0, color: LINE, width: 1.0 });
    pen.next();
    pen.fill(left, top, 4.0, bottom - top, 2.0, side(bd.p - 50));
    pen.tip(Rect::new(left, top, right - left, bottom - top), "breakdown");
    bottom
}
