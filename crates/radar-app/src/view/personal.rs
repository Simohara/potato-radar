//! A local, per-account panel above the selected period's table.
use super::{parts::*, *};
use crate::recent::{
    Answer,
    goals::{Goals, Metric},
};
use radar_core::recent::profile::Record;

fn mid_ell(pen: &mut Pen, text: &str, x: f32, c: f32, room: f32, ink: Ink) {
    let lh = ink.0 * 1.5;
    pen.ell(text, x, c - lh / 2.0 + base(lh, ink.0), room, Align::Left, ink);
}

fn button(pen: &mut Pen, v: &View, rect: Rect, hit: Hit, label: &str) {
    pen.fill(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        5.,
        if v.hover == Some(hit) { MARK } else { SOFT },
    );
    mid(
        pen,
        label,
        rect.x + rect.w / 2.,
        rect.y + rect.h / 2.,
        Align::Center,
        (13., 600, INK),
    );
    pen.hit(rect, hit);
}

fn value(m: Metric, r: &Record) -> String {
    m.value(r).map_or_else(|| "—".into(), |v| m.show(v))
}

fn tint(v: Option<f64>, cuts: &[f64; 7]) -> Color {
    hex(recent::color(recent::level(v, cuts)))
}

fn metric_color(m: Metric, v: Option<f64>) -> Color {
    tint(v, if m == Metric::Win { &recent::WIN } else { &recent::PR })
}

struct ChartPoint<'a> {
    key: &'a str,
    from: &'a str,
    to: &'a str,
    record: Record,
    total: [Option<f64>; 2],
}

const DAILY_MAX: usize = 14;

impl ChartPoint<'_> {
    fn label(&self) -> String {
        if self.from == self.to {
            self.from.to_owned()
        } else {
            format!("{}–{}", self.from, self.to)
        }
    }
}

// Game dates already use the 06:00 rollover. Epoch day zero was Thursday.
fn chart_points<'a>(days: &'a [(String, Record)], totals: &[recent::goals::Snapshot], count: usize) -> Vec<ChartPoint<'a>> {
    let weekly = count > DAILY_MAX;
    let week = |date: &str| recent::parse_day(date).map(|day| (day + 3).div_euclid(7));
    let mut offset = 0;
    let mut points = Vec::new();
    for group in days.chunk_by(|a, b| weekly && week(&a.0) == week(&b.0)) {
        let history = &totals[offset..offset + group.len()];
        offset += group.len();
        let mut active = group.iter().filter(|(_, r)| !weekly || r.total.battles > 0);
        let Some((first, initial)) = active.next() else { continue };
        let mut last = first;
        let mut record = *initial;
        for (date, day) in active {
            last = date;
            record.merge(day);
        }
        points.push(ChartPoint {
            key: first,
            from: first.get(5..10).unwrap_or("—"),
            to: last.get(5..10).unwrap_or("—"),
            record,
            total: [
                history.iter().rev().find_map(|s| s.win),
                history.iter().rev().find_map(|s| s.pr),
            ],
        });
    }
    points
}

#[test]
fn calendar_weeks_preserve_weighted_results_and_last_available_totals() {
    let (got, goals) = super::shots::personal_fixture();
    let profile = got.answer.profile.unwrap();
    let mut totals = goals.totals(&profile, false, 90);
    totals[89] = Default::default();
    let weekly = chart_points(&profile.days, &totals, 90);
    assert_eq!(weekly.len(), 14);
    assert_eq!(weekly[0].label(), "09-13");
    assert_eq!(weekly[0].record.total.battles, 8);
    assert_eq!(weekly[13].total, [totals[88].win, totals[88].pr]);
    let mut sum = Record::default();
    for point in &weekly {
        sum.merge(&point.record);
    }
    assert_eq!(sum.total, profile.pace(90).total);
    assert_eq!(sum.pr(), profile.pace(90).pr());
    let groups = chart_points(profile.period(30), &totals[60..], 30);
    assert_eq!(groups.len(), 5);
    assert_eq!(groups[0].label(), "11-12–11-15");
    assert_eq!(groups[4].label(), "12-08–12-11");
    assert_eq!(groups[4].record.win(), Some(100. * 12. / 22.));
    assert_eq!(groups[4].record.pr(), profile.pace(5).pr());
}

#[test]
fn calendar_weeks_cross_new_year_and_skip_idle_weeks() {
    let mut days: Vec<_> = ["2026-12-31", "2027-01-03", "2027-01-04", "2027-01-11", "2027-01-18"]
        .map(|date| (date.to_owned(), Record::default()))
        .into();
    for i in [0, 1, 2, 4] {
        days[i].1.total.battles = 1;
    }
    let totals = [recent::goals::Snapshot::default(); 5];
    let points = chart_points(&days, &totals, 15);
    assert_eq!(
        points.iter().map(ChartPoint::label).collect::<Vec<_>>(),
        ["12-31–01-03", "01-04", "01-18"]
    );
    assert_eq!(chart_points(&days, &totals, 14).len(), 5);
}

fn selected_metric(v: &View) -> Metric {
    if v.stats.performance_pr { Metric::Pr } else { Metric::Win }
}

fn room_stats(record: &Record) -> Option<recent::Lean> {
    let l = radar_core::recent::summary::room_figures(record.rooms)?;
    Some(recent::Lean {
        n: l.n as u32,
        punish: l.punish,
        carry: l.carry,
        spread: l.spread,
        bias: l.bias,
        net: l.net,
        cell: l.cell,
        expected: l.expected,
        wins: l.wins as u32,
        sd: l.sd,
    })
}

fn chart(pen: &mut Pen, p: &recent::goals::Personal, goals: &Goals, summary: &recent::Summary, v: &View, top: f32) -> f32 {
    let count = v.stats.personal_days.unwrap_or(7) as usize;
    let metric = selected_metric(v);
    let win = metric == Metric::Win;
    let k = usize::from(!win);
    let days = p.profile.period(count);
    let totals = goals.totals(p.profile, p.local, count);
    let points = chart_points(days, &totals, count);
    let x = pen.pane.0 + 14.;
    let w = pen.pane.1 - x - 14.;
    let local = |point: &ChartPoint| {
        if win
            && count <= DAILY_MAX
            && let Some(card) = summary.days.get(point.key)
        {
            return Some(card.total.win);
        }
        metric.value(&point.record)
    };
    let Some(latest) = points
        .iter()
        .rposition(|point| local(point).is_some() || point.total[k].is_some())
    else {
        mid_ell(
            pen,
            if win {
                "暂无随机战数据"
            } else {
                "缺少分船数据或 PR 基准"
            },
            x,
            top + 14.,
            w,
            (13., 500, MUTE),
        );
        return top + 34.;
    };
    let selected = match v.hover {
        Some(Hit::PersonalDay(i)) if (i as usize) < points.len() => i as usize,
        Some(Hit::Day(Some(day))) if count <= DAILY_MAX => days.iter().position(|(key, _)| key == day.as_str()).unwrap_or(latest),
        _ => latest,
    };
    let point = &points[selected];
    let samples = if win
        && count <= DAILY_MAX
        && let Some(card) = summary.days.get(point.key)
    {
        u64::from(card.total.battles)
    } else if win {
        point.record.total.battles
    } else {
        point.record.rated
    };
    let label = format!("{}   ·   {} 场", point.label(), samples);
    mid(pen, &label, x, top + 12., Align::Left, (13., 600, INK));
    let mut values = totals.iter().filter_map(|s| if win { s.win } else { s.pr });
    if let (Some(first), Some(last)) = (values.next(), values.next_back()) {
        let d = last - first;
        let delta = if win { format!("{d:+.2} pp") } else { format!("PR {d:+.0}") };
        mid(
            pen,
            &format!("{}  {delta}", crate::lang::t("区间变化")),
            x + w,
            top + 12.,
            Align::Right,
            (12., 500, MUTE),
        );
    }
    let daily_label = match (count > DAILY_MAX, win) {
        (true, true) => "本地周胜率",
        (true, false) => "本地周 PR",
        (false, true) => "本地每日胜率",
        (false, false) => "本地每日 PR",
    };
    let total_label = match (p.local, win) {
        (true, true) => "本地累计胜率",
        (true, false) => "本地累计 PR",
        (false, true) => "生涯总胜率",
        (false, false) => "生涯总 PR",
    };
    let goal = goals.get(metric).map(|g| g.end);
    let cols = if w < 570. { 2 } else { 3 };
    let row = top + 38.;
    for (i, (name, val)) in [(daily_label, local(point)), (total_label, point.total[k]), ("目标线", goal)]
        .into_iter()
        .enumerate()
    {
        if i == 2 && goal.is_none() {
            continue;
        }
        let l = x + (i % cols) as f32 * w / cols as f32;
        let cy = row + (i / cols) as f32 * 22.;
        let end = l + w / cols as f32 - 6.;
        let color = metric_color(metric, val);
        if i == 0 && win {
            pen.fill(l, cy - 1., 16., 2., 0., INK);
        } else if i == 0 {
            pen.fill(l, cy - 6., 10., 12., 2., color);
        } else {
            pen.item(Kind::Line {
                points: vec![(l, cy), (l + 16., cy)],
                width: 2.,
                color: if i == 2 { INK } else { color },
                dash: (i == 2).then_some((4., 2.)),
            });
            if i == 1 {
                pen.fill(l + 5., cy - 3., 6., 6., 3., color);
            }
        }
        let text = val.map_or_else(|| "—".into(), |n| metric.show(n));
        mid_ell(
            pen,
            name,
            l + 20.,
            cy,
            end - l - 24. - pen.width(&text, (13., 600, color)),
            (12., 500, MUTE),
        );
        mid(pen, &text, end, cy, Align::Right, (13., 600, color));
    }
    let start = row + 24. + if cols == 2 && goal.is_some() { 22. } else { 0. };
    if win {
        let active: Vec<_> = points
            .iter()
            .enumerate()
            .filter_map(|(i, point)| {
                let detail = (count <= DAILY_MAX).then(|| summary.days.get(point.key)).flatten();
                let rate = detail.map(|c| c.total.win).or_else(|| point.record.win())?;
                Some(super::stats::WinPoint {
                    key: point.key,
                    win: rate,
                    battles: detail.map_or(point.record.total.battles as u32, |c| c.total.battles),
                    lean: detail.and_then(|c| c.lean).or_else(|| room_stats(&point.record)),
                    detail,
                    overall: point.total[0],
                    index: i as u8,
                })
            })
            .collect();
        if !active.is_empty() {
            let period = match count {
                1 => Some("today"),
                7 => Some("7d"),
                _ => None,
            };
            let rooms = period
                .and_then(|key| summary.periods.get(key)?.as_ref()?.lean)
                .or_else(|| room_stats(&p.profile.pace(count)));
            return super::stats::win_plot(pen, &active, rooms, v, start - 8., goals);
        }
    }
    let height = 158.;
    let base = start + height;
    let left = x + 38.;
    let step = (w - 46.) / points.len() as f32;
    let cx = |i: usize| left + (i as f32 + 0.5) * step;
    let peak = points
        .iter()
        .flat_map(|p| [local(p), p.total[k]])
        .flatten()
        .chain(goal)
        .fold(2000., f64::max);
    let max = if win { 100. } else { (peak / 1000.).ceil() * 1000. };
    let y = |n: f64| base - height * (n / max) as f32;
    pen.fill(cx(selected) - step * 0.46, start, step * 0.92, height, 4., SOFT);
    for i in 0..=4 {
        let value = max * i as f64 / 4.;
        let label = if win { format!("{value:.0}%") } else { format!("{value:.0}") };
        pen.hairline(left, y(value), w - 46.);
        mid(pen, &label, left - 5., y(value), Align::Right, (11., 500, MUTE));
    }
    let bw = (step * 0.55).min(36.);
    let stride = (46. / step).ceil() as usize;
    let mut previous = None;

    for (i, point) in points.iter().enumerate() {
        let center = cx(i);
        let card = if count <= DAILY_MAX {
            summary.days.get_key_value(&days[i].0)
        } else {
            None
        };
        if let Some(n) = local(point) {
            let mut color = metric_color(metric, Some(n));
            color.a = if i == selected { 0.8 } else { 0.5 };
            let h = (base - y(n)).max(2.);
            pen.fill(center - bw / 2., base - h, bw, h, 3., color);
            if let Some((key, c)) = card {
                let hit = Rect::new(center - 10., y(n) - 10., 20., 20.);
                pen.hit(hit, Hit::Day(Some(Day::of(key))));
                if win {
                    pen.say(hit, "daily_win", Words::Text(recent::daily_win_tip(key, c)), false, 0.);
                }
                pen.fill(center - 4., y(n) - 4., 8., 8., 4., metric_color(metric, Some(n)));
            }
        }
        pen.hit(
            Rect::new(center - step / 2., start - 6., step, height + 30.),
            Hit::PersonalDay(i as u8),
        );
        if i == points.len() - 1 || (i % stride == 0 && points.len() - 1 - i >= stride) {
            let label = point.label();
            mid(
                pen,
                if step > 92. { &label } else { point.from },
                center,
                base + 17.,
                Align::Center,
                (12., 500, if i == selected { INK } else { MUTE }),
            );
        }
    }
    for (i, point) in points.iter().enumerate() {
        let Some(n) = point.total[k] else {
            previous = None;
            continue;
        };
        let pos = (cx(i), y(n));
        let color = metric_color(metric, Some(n));
        if let Some(from) = previous {
            pen.item(Kind::Line {
                points: vec![from, pos],
                width: 2.4,
                color,
                dash: None,
            });
        }
        previous = Some(pos);
        pen.fill(pos.0 - 4.5, pos.1 - 4.5, 9., 9., 4.5, WHITE);
        pen.fill(pos.0 - 3.5, pos.1 - 3.5, 7., 7., 3.5, color);
    }
    // Keep the dashed target visible even when it coincides with the cumulative line.
    if let Some(target) = goal {
        pen.item(Kind::Line {
            points: vec![(left, y(target)), (x + w - 8., y(target))],
            width: 1.5,
            color: INK,
            dash: Some((6., 4.)),
        });
    }
    base + 36.
}

pub(super) fn panel(pen: &mut Pen, a: &Answer, v: &View, y: f32) -> f32 {
    let Some(p) = a.personal(v.stats.personal_local) else {
        return y;
    };
    let r = p.record;
    let top = y + 10.;
    let card = pen.card(top);
    let x = pen.pane.0 + 14.;
    let w = pen.pane.1 - x - 14.;
    let strong = (15., 600, INK);
    let small = (13., 500, MUTE);
    let open = v.stats.personal_open;
    let source = if p.local { "本地录像" } else { "账号生涯" };
    let mut title = format!(
        "{}  ·  {} / {}",
        crate::lang::t("账号概览"),
        crate::lang::t("随机"),
        crate::lang::t(source)
    );
    if !v.prefs.streamer
        && let Some(account) = a.accounts.iter().find(|a1| Some(a1.id) == a.account)
    {
        title.push_str(&format!("  /  {}  {}", account.region, account.name));
    }
    mid_ell(pen, &title, x, top + 21., w - 24., strong);
    mid(
        pen,
        if open { "−" } else { "+" },
        x + w,
        top + 21.,
        Align::Right,
        (20., 600, INK),
    );
    pen.hit(Rect::new(x - 14., top, w + 28., 42.), Hit::Personal);
    let n = r.total.battles as f64;
    let avg = |v: u64, digits: usize| {
        if n > 0. {
            format!("{:.*}", digits, v as f64 / n)
        } else {
            "—".into()
        }
    };
    let cells = [
        ("场次", r.total.battles.to_string(), INK),
        ("胜率", value(Metric::Win, r), metric_color(Metric::Win, r.win())),
        ("PR", value(Metric::Pr, r), metric_color(Metric::Pr, Metric::Pr.value(r))),
        ("场均伤害", avg(r.total.damage, 0), tint(r.damage_ratio(), &recent::DMG)),
        ("场均击沉", avg(r.total.frags, 2), tint(r.frag_ratio(), &recent::FRAG)),
        ("场均经验", r.xp.map_or_else(|| "—".into(), |v| avg(v, 0)), INK),
    ];
    let cols = if w < 510. { 3 } else { 6 };
    let mut bottom = top + 42.;
    for row in cells.chunks(cols) {
        for (i, (label, number, color)) in row.iter().enumerate() {
            let cx = x + (i as f32 + 0.5) * w / cols as f32;
            mid(pen, label, cx, bottom + 8., Align::Center, small);
            mid(pen, number, cx, bottom + 30., Align::Center, (18., 700, *color));
        }
        bottom += 50.;
    }
    if open {
        let info = if p.local {
            if p.profile.career.is_none() {
                crate::lang::t("无账号缓存，仅统计本机随机战").into_owned()
            } else {
                crate::lang::t("本机随机战").into_owned()
            }
        } else {
            format!("{} · {} h", crate::lang::t("随机战缓存距今"), p.profile.age_hours)
        };
        let can_switch = p.profile.career.is_some() && p.profile.local.total.battles > 0;
        mid_ell(pen, &info, x, bottom + 14., w - if can_switch { 108. } else { 0. }, small);
        if can_switch {
            button(
                pen,
                v,
                Rect::new(x + w - 102., bottom, 102., 28.),
                Hit::PersonalSource,
                if p.local { "账号生涯" } else { "本地录像" },
            );
        }
        bottom += 36.;
        let coverage = format!("{}  {} / {}", crate::lang::t("PR 有基准场次"), r.rated, r.total.battles);
        mid_ell(pen, &coverage, x, bottom + 14., w - 132., small);
        button(
            pen,
            v,
            Rect::new(x + w - 126., bottom, 126., 28.),
            Hit::PrFormula,
            "WoWS Numbers ↗",
        );
        bottom += 35.;
    }
    pen.grow(card, bottom - top + 4.);
    bottom + 4.
}

pub(super) fn performance(
    pen: &mut Pen,
    p: &recent::goals::Personal,
    goals: &Goals,
    summary: &recent::Summary,
    v: &View,
    y: f32,
) -> f32 {
    let r = p.record;
    let metric = selected_metric(v);
    let strong = (15., 600, INK);
    let small = (13., 500, MUTE);
    let x = pen.pane.0 + 14.;
    let w = pen.pane.1 - x - 14.;
    let count = v.stats.personal_days.unwrap_or(7) as usize;
    let title = if count > DAILY_MAX { "每周表现" } else { "每日表现" };
    mid(pen, title, x - 12., y + 27., Align::Left, (17., 600, INK));
    pen.say(
        Rect::new(x - 12., y + 13., pen.width(title, (17., 600, INK)), 28.),
        "daily",
        Words::Text(
            crate::lang::t(if metric == Metric::Win {
                "实际胜率与分房波动按对局统计，虚线为目标"
            } else {
                "柱为本地表现，实线为累计表现，虚线为目标"
            })
            .into_owned(),
        ),
        false,
        0.,
    );
    for (pr, label) in [(false, "胜率"), (true, "PR")] {
        let rect = Rect::new(x + w - if pr { 52. } else { 120. }, y + 13., 62., 28.);
        button(pen, v, rect, Hit::PerformancePr(pr), label);
        if pr == v.stats.performance_pr {
            pen.fill(rect.x + 5., rect.y + 26., rect.w - 10., 2., 1., INK);
        }
    }
    let top = y + 49.;
    let card = pen.card(top);
    let mut bottom = top + 12.;
    let pace = &p.profile.pace(count);
    let width = (w - 24.) / 5.;
    for (i, (n, label)) in [
        (1, "今天"),
        (7, "近 7 天"),
        (14, "近 14 天"),
        (30, "近 30 天"),
        (90, "近 90 天"),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(x + i as f32 * (width + 6.), bottom, width, 29.);
        button(pen, v, rect, Hit::PersonalPeriod(n), label);
        if n as usize == count {
            pen.fill(rect.x + 6., bottom + 27., width - 12., 2., 1., INK);
        }
    }
    bottom += 40.;
    let period = match count {
        1 => "本地今天",
        7 => "本地近 7 天",
        14 => "本地近 14 天",
        90 => "本地近 90 天",
        _ => "本地近 30 天",
    };
    let mut recent = format!("{}  ·  {}", crate::lang::t(period), pace.total.battles);
    if count > DAILY_MAX {
        recent.push_str(&format!("  ·  {}", crate::lang::t("周一起算")));
    }
    mid_ell(pen, &recent, x, bottom + 10., w - 164., strong);
    for (metric, offset) in [(Metric::Win, 92.), (Metric::Pr, 0.)] {
        let prefix = if metric == Metric::Pr { "PR " } else { "" };
        mid(
            pen,
            &format!("{prefix}{}", value(metric, pace)),
            x + w - offset,
            bottom + 10.,
            Align::Right,
            (15., 600, metric_color(metric, metric.value(pace))),
        );
    }
    bottom += 26.;
    bottom = chart(pen, p, goals, summary, v, bottom);
    mid_ell(pen, "按近期表现推算未来 100 场，非达成概率", x, bottom + 9., w, small);
    bottom += 28.;
    {
        let win = metric == Metric::Win;
        let label = if win { "胜率目标（百分点）" } else { "PR 目标" };
        pen.hairline(x, bottom, w);
        bottom += 18.;
        mid(pen, label, x, bottom, Align::Left, strong);
        let goal = goals.get(metric);
        if let Some(t) = goal {
            let end = metric.show(t.end);
            let start = format!("{} → ", metric.show(t.start));
            let at = x + w - pen.width(&end, strong);
            mid(
                pen,
                &start,
                at,
                bottom,
                Align::Right,
                (15., 600, metric_color(metric, Some(t.start))),
            );
            mid(
                pen,
                &end,
                x + w,
                bottom,
                Align::Right,
                (15., 600, metric_color(metric, Some(t.end))),
            );
        }
        bottom += 18.;
        let current = metric.value(r);
        if current.is_some() {
            let steps = if win {
                [(-10, "−1"), (-1, "−0.1"), (1, "+0.1"), (10, "+1")]
            } else {
                [(-100, "−100"), (-10, "−10"), (10, "+10"), (100, "+100")]
            };
            let bw = (w - 30.) / 6.;
            for (i, (delta, text)) in steps.into_iter().enumerate() {
                let rect = Rect::new(x + i as f32 * (bw + 6.), bottom, bw, 28.);
                button(pen, v, rect, Hit::PersonalGoal(metric, delta), text);
            }
            button(
                pen,
                v,
                Rect::new(x + 4. * (bw + 6.), bottom, bw, 28.),
                Hit::EditGoal(metric),
                "手动",
            );
            button(
                pen,
                v,
                Rect::new(x + 5. * (bw + 6.), bottom, bw, 28.),
                Hit::PersonalGoal(metric, 0),
                "清除",
            );
            bottom += 36.;
            if v.stats.goal_error == Some(metric) {
                let error = if win {
                    "请输入高于起点且不超过 100% 的胜率，最多两位小数"
                } else {
                    "请输入高于起点的整数 PR"
                };
                mid_ell(pen, error, x, bottom + 8., w, (12., 500, hex(recent::LOSS_RED)));
                bottom += 24.;
            }
        } else {
            mid_ell(
                pen,
                if win {
                    "暂无随机战数据"
                } else {
                    "缺少分船数据或 PR 基准"
                },
                x,
                bottom + 10.,
                w,
                small,
            );
            bottom += 28.;
        }
        if let (Some(g), Some(current)) = (goal, current) {
            let progress = g.progress(current);
            pen.fill(x, bottom, w, 5., 2.5, MARK);
            if progress > 0. {
                pen.fill(x, bottom, w * progress as f32, 5., 2.5, metric_color(metric, Some(current)));
            }
            bottom += 20.;
            let samples = if win { pace.total.battles } else { pace.rated };
            let projected = (samples >= 10).then(|| metric.projected(r, pace)).flatten();
            let status = if current >= g.end {
                "已达成"
            } else if win && g.needed_wins(r) > 100 {
                "100 场内无法达成"
            } else if samples < 10 {
                "所选时段不足 10 场"
            } else if projected.is_some_and(|v| v >= g.end) {
                "按近期表现可达"
            } else {
                "需提高近期表现"
            };
            let line = format!(
                "{}  ·  {:.0}%   {}",
                crate::lang::t("进度"),
                progress * 100.,
                crate::lang::t(status)
            );
            mid_ell(pen, &line, x, bottom, w, strong);
            bottom += 22.;
            let mut detail = false;
            if win && current < g.end {
                mid(
                    pen,
                    &format!("{}  {} / 100", crate::lang::t("需胜"), g.needed_wins(r)),
                    x,
                    bottom,
                    Align::Left,
                    small,
                );
                detail = true;
            }
            if let Some(v) = projected {
                mid(
                    pen,
                    &format!("{}  {}", crate::lang::t("预计"), metric.show(v)),
                    x + w,
                    bottom,
                    Align::Right,
                    (13., 600, metric_color(metric, Some(v))),
                );
                detail = true;
            }
            if detail {
                bottom += 22.;
            }
        }
    }
    pen.grow(card, bottom - top + 4.);
    bottom + 4.
}
