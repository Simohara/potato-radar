//! Settled facts only. The selection belongs to one battle and observer, never to a row number.
use super::parts::{HEADS, MARK, SAY};
use super::*;
use crate::lang::{fmt, t};
use radar_core::research::contribution::panel::{Panel, Row};

/// A choice of whose page it is, and a line of a table.
const BUTTON: f32 = 32.0;
const TABLE_ROW: f32 = 36.0;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Pick {
    pub battle: u64,
    pub viewer: i64,
    pub account: i64,
}

#[derive(Clone, Copy, Default)]
pub struct Calculation {
    pub generation: u64,
    pub waiting: bool,
    pub failed: bool,
    pub value: Option<radar_core::research::contribution::local::Estimate>,
}

fn verified<'a>(b: &Battle, r: &'a crate::review::Review) -> Option<(&'a Panel, u64)> {
    let p = r.contribution.as_ref()?;
    if !r.settled
        || !matches!(b.mode.as_str(), "pvp" | "ranked")
        || p.date != b.date_time
        || b.viewer()?.parse::<i64>().ok()? != p.viewer
        || p.rows.len() != b.everyone().count()
        || p.rows.len() > 24
    {
        return None;
    }
    for (i, row) in p.rows.iter().enumerate() {
        let team = if row.ally { &b.allies } else { &b.enemies };
        if row.account <= 0
            || p.rows[..i].iter().any(|v| v.account == row.account)
            || !team.players.iter().any(|v| {
                v.account_id.as_deref().and_then(|a| a.parse().ok()) == Some(row.account)
                    && v.ship.id.parse().ok() == Some(row.ship)
                    && v.is_self == (row.account == p.viewer)
            })
        {
            return None;
        }
    }
    Some((p, b.id()?.replace('_', "").parse().ok()?))
}

fn number(n: Option<u64>) -> String {
    int(n.map(|v| v as f64))
}
fn name(b: &Battle, account: i64, zh: bool) -> String {
    let Some(p) = b.player(account) else {
        return "–".into();
    };
    format!(
        "{} · {}",
        t(p.ship_name(zh)),
        if p.is_self {
            t("你").into_owned()
        } else {
            p.short_name()
        }
    )
}
fn rank(panel: &Panel, row: &Row, field: fn(&Row) -> Option<u64>) -> Option<usize> {
    let value = field(row)?;
    panel
        .rows
        .iter()
        .filter(|v| v.ally == row.ally)
        .try_fold(1, |n, v| Some(n + usize::from(field(v)? > value)))
}
/// `text` with its end, its middle or its start at `x`, cut to `room`; `line` is its baseline.
fn cell(pen: &mut Pen, text: &str, x: f32, line: f32, room: f32, align: Align, ink: Ink) {
    pen.cut(text, x, line, room.max(0.0), align, ink);
}
fn button(pen: &mut Pen, v: &View, at: Rect, label: &str, hit: Hit, active: bool, color: Color) {
    let ground = if active { color } else if v.hover == Some(hit) { HOVER } else { MARK };
    pen.fill(at.x, at.y, at.w, at.h, 6.0, ground);
    let ink = (NOTE, 600, if active { WHITE } else { SAY });
    cell(pen, label, at.x + at.w / 2.0, at.y + base(at.h, NOTE), at.w - S2, Align::Center, ink);
    pen.hit(at, hit);
}

pub(super) fn current(m: &Model) -> Option<(&Panel, u64)> {
    if m.playing || !(m.ended || m.past.is_some()) {
        return None;
    }
    verified(m.battle.as_ref()?, m.review.as_ref()?)
}

pub(crate) fn accepts(m: &Model, pick: Pick) -> bool {
    current(m).is_some_and(|(panel, id)| {
        pick.battle == id
            && panel.viewer == pick.viewer
            && panel.rows.iter().any(|r| r.account == pick.account)
    })
}

pub(super) fn link((panel, battle): (&Panel, u64), account: i64) -> Option<Pick> {
    panel.rows.iter().any(|p| p.account == account).then_some(Pick { battle, viewer: panel.viewer, account })
}

fn share(panel: &Panel, target: &radar_core::research::contribution::panel::Target) -> Option<f64> {
    Some(
        target.damage as f64 * 100.
            / panel
                .rows
                .iter()
                .find(|p| p.account == target.account)?
                .hp
                .filter(|&h| h > 0)? as f64,
    )
}

// Pick one telling action, independently of the verdict, medals and estimated XP.
fn summary(b: &Battle, panel: &Panel, row: &Row, zh: bool) -> String {
    let mut lines = Vec::new();
    let lead = row
        .targets
        .iter()
        .flatten()
        .filter_map(|e| Some((share(panel, e)?, b.player(e.account)?)))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let spotting = row.spot.filter(|&n| {
        n > 0
            && (row.damage.is_some_and(|d| n > d)
                || rank(panel, row, |r| r.spot) == Some(1) && n >= 50000)
    });
    if let Some(n) = spotting {
        lines.push(fmt("灯一开，队友打了 {}。", &[&number(Some(n))]));
    } else if let Some((fraction, p)) = lead.filter(|(n, _)| *n >= 50.) {
        let target = t(p.ship_name(zh));
        lines.push(fmt(
            "光{}这一条，就吃了满血的 {}。",
            &[&target, &pct(Some(fraction), 1)],
        ));
    } else if let Some(n) = row.kills.filter(|&n| n >= 3) {
        lines.push(fmt("送了 {} 艘回港。", &[&n.to_string()]));
    } else if let Some(n) = row
        .captured
        .filter(|&n| n > 0 && rank(panel, row, |r| r.captured) == Some(1))
    {
        lines.push(fmt("圈没白蹲，占领拿了 {} 点。", &[&n.to_string()]));
    } else if let Some(n) = row
        .defended
        .filter(|&n| n > 0 && rank(panel, row, |r| r.defended) == Some(1))
    {
        lines.push(fmt("专拆对面的台，防守拿了 {} 点。", &[&n.to_string()]));
    } else if let Some(n) = row.planes.filter(|&n| n >= 15) {
        lines.push(fmt("对面少了 {} 架飞机。", &[&n.to_string()]));
    } else if let Some(n) = row.damage {
        let damage = number(Some(n));
        lines.push(if n > 0 && rank(panel, row, |r| r.damage) == Some(1) {
            fmt("全队打得最多，{} 伤害。", &[&damage])
        } else if let Some(k) = row.kills.filter(|&k| k > 0) {
            fmt("打了 {}，送走 {} 艘。", &[&damage, &k.to_string()])
        } else {
            fmt("打了 {} 伤害。", &[&damage])
        });
    } else if let Some(n) = row.spot {
        lines.push(fmt("侦察伤害 {}。", &[&number(Some(n))]));
    }
    if let Some(n) = row.raw {
        let amount = number(Some(n));
        lines.push(if let Some(r) = rank(panel, row, |p| p.raw) {
            fmt("裸经验 {}，队内第 {}。", &[&amount, &r.to_string()])
        } else {
            fmt("裸经验 {}。", &[&amount])
        });
    } else if let Some(n) = row.xp {
        lines.push(fmt("计分板经验 {}。", &[&number(Some(n))]));
    }
    if lines.is_empty() {
        return t("这局没留下个人数据。").into_owned();
    }
    lines.join(if crate::lang::now() == crate::lang::Lang::En {
        " "
    } else {
        ""
    })
}

pub(super) fn preview(m: &Model, account: i64, zh: bool) -> Option<(Pick, String)> {
    let (panel, battle) = current(m)?;
    let row = panel.rows.iter().find(|p| p.account == account)?;
    Some((
        Pick {
            battle,
            viewer: panel.viewer,
            account,
        },
        summary(m.battle.as_ref()?, panel, row, zh),
    ))
}

/// Text that breaks at `w`; `y` is its top. Returns its bottom.
pub(super) fn paragraph(pen: &mut Pen, text: &str, x: f32, y: f32, w: f32, ink: Ink) -> f32 {
    let lines = super::pen::wrap(text, w, &|s| pen.wide(s, ink));
    for (i, line) in lines.iter().enumerate() {
        pen.put(line, x, y + base(LH, ink.0) + i as f32 * LH, Align::Left, ink);
    }
    y + LH * lines.len() as f32
}

/// Names over values, `per` to a line, across the inside of a card from `y`. Returns the bottom.
fn figures(pen: &mut Pen, named: &[(&str, Option<u64>)], per: usize, y: f32) -> f32 {
    let (left, right) = pen.edges();
    let w = (right - left) / per as f32;
    for (i, &(name, value)) in named.iter().enumerate() {
        let (x, y) = (left + (i % per) as f32 * w, y + (i / per) as f32 * (LH_NOTE + LH + S2));
        cell(pen, &t(name), x, y + base(LH_NOTE, NOTE), w - S1, Align::Left, (NOTE, 400, MUTE));
        cell(pen, &number(value), x, y + LH_NOTE + base(LH, TITLE), w - S1, Align::Left, (TITLE, 600, INK));
    }
    y + named.len().div_ceil(per) as f32 * (LH_NOTE + LH + S2) - S2
}

pub(super) fn draw(pen: &mut Pen, m: &Model, b: &Battle, v: &View, y: f32) -> Option<f32> {
    let (panel, battle) = current(m)?;
    let pick = |account| Pick { battle, viewer: panel.viewer, account };
    let selected = v.contribution?;
    let row = panel.rows.iter().find(|row| pick(row.account) == selected)?;
    let ((left, right), (x, end)) = (pen.pane, pen.edges());
    let w = end - x;

    // whose it is
    let top = pen.heading(y, "贡献面板", "");
    let card = pen.card(top);
    let mut y = top + S3;
    let group = |a: &Row| if a.account == panel.viewer { 0 } else if a.ally { 1 } else { 2 };
    let current = group(row);
    let tint = if row.ally { US } else { THEM };
    let mut members: Vec<_> = panel.rows.iter().filter(|v| group(v) == current).collect();
    members.sort_by_key(|p| std::cmp::Reverse(p.raw));
    let compact = w < 470.0 || v.size.1 < 570.0;
    let size = (w - 2.0 * S1) / 3.0;
    for (i, label) in ["自己", "队友", "对手"].iter().enumerate() {
        let Some(first) = panel.rows.iter().filter(|a| group(a) == i).max_by_key(|a| a.raw) else { continue };
        let id = if i == current { row.account } else { first.account };
        let at = Rect::new(x + i as f32 * (size + S1), y, size, BUTTON);
        button(pen, v, at, &t(label), Hit::Contribution(Some(pick(id))), i == current, if i == 2 { THEM } else { US });
    }
    y += BUTTON + S2;
    // a short or narrow window keeps the summary in sight: arrows instead of everybody's name
    let mut inset = 0.0;
    if compact && members.len() > 1 {
        let (i, n) = (members.iter().position(|p| p.account == row.account)?, members.len());
        for (at, label, j) in [(x, "‹", (i + n - 1) % n), (end - BUTTON, "›", (i + 1) % n)] {
            button(pen, v, Rect::new(at, y, BUTTON, BUTTON), label, Hit::Contribution(Some(pick(members[j].account))), false, tint);
        }
        inset = BUTTON + S2;
    } else if current != 0 {
        let cols = ((w / 149.0) as usize).clamp(2, 4);
        let width = (w + S1) / cols as f32;
        for (i, member) in members.iter().enumerate() {
            let at = Rect::new(x + (i % cols) as f32 * width, y + (i / cols) as f32 * (BUTTON + S1), width - S1, BUTTON);
            button(pen, v, at, &name(b, member.account, pen.zh), Hit::Contribution(Some(pick(member.account))), row.account == member.account, tint);
        }
        y += members.len().div_ceil(cols) as f32 * (BUTTON + S1) + S1;
    }
    cell(pen, &name(b, row.account, pen.zh), x + inset, y + base(BUTTON, HEAD), w - 2.0 * inset, Align::Left, (HEAD, 600, tint));
    y += BUTTON + S3;
    pen.grow(card, y - top);

    let top = pen.heading(y, "1 · 贡献总结", "");
    let card = pen.card(top);
    y = paragraph(pen, &summary(b, panel, row, pen.zh), x, top + S3, w, (BODY, 400, INK)) + S3;
    let stats = [
        ("直接伤害", row.damage),
        ("侦察伤害", row.spot),
        ("击沉", row.kills),
        ("首次发现", row.detected),
        ("占领点数", row.captured),
        ("防守点数", row.defended),
        ("击落飞机", row.planes),
        ("潜在伤害", row.potential),
    ];
    y = figures(pen, &stats, if w >= 460.0 { 4 } else { 2 }, y) + S3;
    pen.grow(card, y - top);

    let top = pen.heading(y, "2 · 逐舰明细", "");
    let card = pen.card(top);
    y = top + S2;
    let foe = |account| panel.rows.iter().any(|r| r.account == account && r.ally != row.ally);
    let targets = row.targets.as_ref().filter(|items| items.len() <= 12 && items.iter().all(|e| foe(e.account)));
    let quiet = (BODY, 400, MUTE);
    match targets {
        None => y = paragraph(pen, &t("逐舰明细缺失或未通过核对"), x, y + S1, w, quiet) + S1,
        Some(items) if items.is_empty() => y = paragraph(pen, &t("没有对敌伤害、侦察或击沉记录"), x, y + S1, w, quiet) + S1,
        Some(items) => {
            let table = w >= 460.0;
            let share_w = 80.0;
            let num = (w * 0.185).clamp(65.0, 100.0);
            let ends = [end - share_w - num, end - share_w, end];
            let first = w - share_w - 2.0 * num - S2;
            if table {
                let line = y + base(TABLE_ROW, TEXT);
                cell(pen, &t("目标舰"), x, line, first, Align::Left, HEADS);
                for (at, room, head) in [(ends[0], num, "直接伤害"), (ends[1], num, "侦察伤害"), (ends[2], share_w, "占满血")] {
                    cell(pen, &t(head), at, line, room, Align::Right, HEADS);
                }
                y += TABLE_ROW;
            }
            for (i, e) in items.iter().enumerate() {
                let mut label = name(b, e.account, pen.zh);
                if e.killed {
                    label = format!("{} · {label}", t("击沉"));
                }
                let values = [number(Some(e.damage)), number(e.spot), pct(share(panel, e), 1)];
                let hit = Hit::Contribution(Some(pick(e.account)));
                let rect = Rect::new(left, y, right - left, if table { TABLE_ROW } else { LH + LH_NOTE + LH + S3 });
                if v.hover == Some(hit) {
                    pen.fill(rect.x, rect.y, rect.w, rect.h, 0.0, HOVER);
                }
                if table || i > 0 {
                    pen.hairline(left, y, right - left);
                }
                if table {
                    let line = y + base(TABLE_ROW, TEXT);
                    cell(pen, &label, x, line, first, Align::Left, (TEXT, 600, SAY));
                    for ((at, room), value) in ends.into_iter().zip([num, num, share_w]).zip(&values) {
                        cell(pen, value, at, line, room - S1, Align::Right, (TEXT, 400, INK));
                    }
                } else {
                    let top = y + S3 / 2.0;
                    cell(pen, &label, x, top + base(LH, TEXT), w, Align::Left, (TEXT, 600, SAY));
                    for (k, (head, value)) in ["直接伤害", "侦察伤害", "占满血"].into_iter().zip(&values).enumerate() {
                        let at = x + w * k as f32 / 3.0;
                        cell(pen, &t(head), at, top + LH + base(LH_NOTE, NOTE), w / 3.0 - S1, Align::Left, (NOTE, 400, MUTE));
                        cell(pen, value, at, top + LH + LH_NOTE + base(LH, TEXT), w / 3.0 - S1, Align::Left, (TEXT, 400, INK));
                    }
                }
                pen.hit(rect, hit);
                pen.say(rect, "contribution", Words::Text("点击目标舰查看对方贡献".into()), false, 0.0);
                y = rect.bottom();
            }
        }
    }
    y += S2;
    pen.grow(card, y - top);

    let (title, top) = (Rect::new(x, y + S4, w, LH), pen.heading(y, "3 · 经验构成推算", ""));
    pen.say(title, "contribution", Words::Text("经验为非官方推算，不计入战绩。".into()), false, 0.0);
    let card = pen.card(top);
    y = figures(pen, &[("实得裸经验", row.raw), ("计分板经验", row.xp)], 2, top + S3) + S2;
    let say = (TEXT, 400, SAY);
    if let Some(e) = v.estimate.value {
        let line = fmt("估算裸经验 {}，计分板约 {}。", &[&e.raw.to_string(), &e.board.to_string()]);
        y = paragraph(pen, &line, x, y, w, (BODY, 400, INK));
        let parts = [e.personal, e.team, e.fixed].map(|n| format!("{n:.1}"));
        y = paragraph(pen, &fmt("常规估算 · 个人 {}，团队 {}，基础 {}。", &[&parts[0], &parts[1], &parts[2]]), x, y, w, say);
        if e.limited {
            y = paragraph(pen, &t("触发了经验上限，上面三项不能直接相加。"), x, y, w, say);
        }
        if e.floor {
            y = paragraph(pen, &t("估算触及零分下限，上面三项不能直接相加。"), x, y, w, say);
        }
        if let Some(n) = e.without_spot {
            y = paragraph(pen, &fmt("若去掉这人的侦察伤害，裸经验估算为 {}。", &[&n.to_string()]), x, y, w, say);
        }
        if e.fallback {
            y = paragraph(pen, &t("没有这条船的专属参数，按同级船估算。"), x, y, w, say);
        }
    } else {
        let partial = b.mode != "pvp"
            || b.everyone().any(|p| p.is_bot() || p.ship.lesta || p.ship.stand_in.is_some())
            || panel.rows.len() != 24
            || panel.rows.iter().any(|r| r.targets.is_none() || r.spot.is_none() || r.hp.is_none() || r.xp.is_none() || r.raw.is_none());
        let why = if v.estimate.waiting {
            "正在算这局的经验…"
        } else if v.estimate.failed {
            "这笔账没核过，只看实得。拆分限 WG 15.11 的完整随机战。"
        } else if partial {
            "只推算资料齐全的 12 对 12 随机战。"
        } else if panel.packet.is_none() {
            "没找到能核对的原录像，这局只看实得。"
        } else {
            "本机没有可用的经验估算器。"
        };
        y = paragraph(pen, &t(why), x, y, w, (TEXT, 400, MUTE));
    }
    y += S3;
    pen.grow(card, y - top);
    Some(y)
}
