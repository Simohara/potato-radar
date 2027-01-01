//! Calendar buckets for the longer statistics windows. The backend already
//! assigned each battle to its 06:00 game day and filtered the requested range.
use super::*;

const WEEKLY_MAX: u16 = 90;

struct Bucket<'a> {
    // First and last active days within the selected range, including partial weeks.
    from: &'a str,
    to: &'a str,
    wins: u32,
    battles: u32,
    rooms: Vec<recent::Lean>,
}

impl Bucket<'_> {
    fn win_rate(&self) -> f64 {
        100.0 * f64::from(self.wins) / f64::from(self.battles)
    }

    fn label(&self, weekly: bool, ranges: bool) -> String {
        if !weekly {
            return self.from[..7].to_owned();
        }
        if ranges && self.from != self.to {
            format!("{} – {}", &self.from[5..], &self.to[5..])
        } else {
            self.from[5..].to_owned()
        }
    }
}

/// Use settled game-day counts in chronological order, never an average of
/// daily percentages. Day zero was Thursday, three days after Monday.
fn buckets(summary: &recent::Summary, days: u16) -> Vec<Bucket<'_>> {
    let mut result: Vec<Bucket<'_>> = Vec::new();
    #[derive(PartialEq)]
    enum Period<'a> { Week(i64), Month(&'a str) }
    let mut previous = None;
    for (date, card) in &summary.days {
        let g = &card.total;
        if g.battles == 0 { continue; }
        let Some(day) = recent::parse_day(date) else { continue };
        let period = if days <= WEEKLY_MAX { Period::Week((day + 3).div_euclid(7)) } else { Period::Month(&date[..7]) };
        if let Some(last) = result.last_mut().filter(|_| previous.as_ref() == Some(&period)) {
            last.to = date;
            last.wins += g.wins;
            last.battles += g.battles;
            last.rooms.extend(card.lean);
        } else {
            result.push(Bucket { from: date, to: date, wins: g.wins, battles: g.battles, rooms: card.lean.into_iter().collect() });
            previous = Some(period);
        }
    }
    result
}

/// A single rate per calendar period. No daily hit target is assigned to an
/// aggregate. History remains the route to a specific game day.
pub(super) fn draw(pen: &mut Pen, summary: &recent::Summary, card: &recent::Card, days: u16, clan: bool, v: &View, y: f32) -> f32 {
    let points = buckets(summary, days);
    if points.is_empty() {
        return y;
    }
    // 军团战 has no rooms to speak of, and a period the app never logged none to show: the win rate alone
    let leans: Vec<_> = points.iter().map(|p| recent::Lean::pooled(&p.rooms).filter(|_| !clan)).collect();
    let rooms = leans.iter().any(Option::is_some);
    let weekly = days <= WEEKLY_MAX;
    let title = if weekly { "每周胜率" } else { "每月胜率" };
    let top = heading(pen, y, title, if clan { "period_clan" } else { "period_trend" }, &[(recent::place(None, days), false)], None, 0.);
    let card_at = pen.card(top);
    let (left, right) = (pen.pane.0 + 60., pen.pane.1 - 20.);
    let section = pen.id;
    if rooms && v.prefs.neutral_dark() {
        pen.section("daily-plot");
    }
    // with rooms to show, the daily chart's legend, height and scale
    let (high, low, ceiling) = if rooms {
        let oy = rate_legend(pen, pen.pane.0 + INSET, pen.pane.1 - pen.pane.0 - 2. * INSET, top, false);
        let seen: Vec<_> = points.iter().zip(&leans).map(|(p, l)| (p.win_rate(), l.map(|l| l.spread))).collect();
        (oy + 22., oy + 116., 100. * recent::daily_axis(&seen).1)
    } else {
        (top + 30., top + 106., 100.)
    };
    let pos = |rate: f64| low - (low - high) * (rate / ceiling) as f32;
    let quiet = (NOTE, 400, MUTE);
    let value = (TEXT, 400, INK);
    let slot = (right - left) / points.len() as f32;
    let ranges = pen.wide("12-31 – 12-31", quiet) + 6. <= slot;
    let labels: Vec<_> = points.iter().map(|p| p.label(weekly, ranges)).collect();
    let counts: Vec<_> = points.iter().map(|p| crate::lang::fmt("{} 场", &[&p.battles.to_string()])).collect();
    let compact = points.iter().any(|p| pen.width(&recent::p2(Some(p.win_rate())), value) + 5. > slot);
    let rates: Vec<_> = points.iter().map(|p| pct(Some(p.win_rate()), if compact { 1 } else { 2 })).collect();
    let mut width = 0.0f32;
    for i in 0..points.len() {
        width = width.max(pen.wide(&labels[i], quiet)).max(pen.wide(&counts[i], quiet)).max(pen.wide(&rates[i], value));
    }
    let last = points.len() - 1;
    let margin = (width + 5.).max(slot) * 0.5;
    let step = if last == 0 { slot } else { (right - left - 2. * margin) / last as f32 };
    let x = |i: usize| left + margin + step * i as f32;
    for pct in [0., 50., ceiling] {
        let y = pos(pct);
        pen.item(Kind::Line {
            points: vec![(left, y), (right, y)], width: 1.,
            color: if pct == 50. { DEAD } else { LINE }, dash: (pct == 50.).then_some((4., 4.)),
        });
        pen.text(&format!("{}%", pct.round()), left - 8., y + 5., Align::Right, quiet);
    }
    let bar = 12f32.min(step * 0.7);
    for (i, l) in leans.iter().enumerate() {
        if let Some(l) = l {
            room_column(pen, l, x(i), bar, low, pos(100. * l.spread));
        }
    }
    let spreads: Vec<_> = leans.iter().enumerate().filter_map(|(i, l)| Some((x(i), pos(100. * l.as_ref()?.spread)))).collect();
    if spreads.len() > 1 {
        pen.item(Kind::Line { points: spreads, width: 2., color: DEAD, dash: None });
    }
    if points.len() > 1 {
        let path = points.iter().enumerate().map(|(i, p)| (x(i), pos(p.win_rate()))).collect();
        pen.item(Kind::Line { points: path, width: 2.5, color: SAY, dash: None });
    }

    // Share the same tick spacing across the date, sample size and percentage.
    // All points retain their tooltip even on a compact window.
    let stride = ((width + 5.) / step).ceil().max(1.) as usize;
    let spread_width = pen.width("100%", quiet) + 10.;
    let tops: Vec<_> = points.iter().zip(&leans).map(|(p, l)| pos(l.map_or(0., |l| 100. * l.spread).max(p.win_rate()))).collect();
    for (i, (p, lean)) in points.iter().zip(&leans).enumerate() {
        let (cx, cy) = (x(i), pos(p.win_rate()));
        let half = pen.width(&rates[i], value) / 2.;
        // Over its own marks, and over those of its neighbours where the window is too narrow to stand between them.
        let over = tops.iter().enumerate().filter(|&(j, _)| j == i || rooms && (x(j) - cx).abs() < half + 8.).map(|(_, y)| *y).fold(low, f32::min) - 11.;
        let mut rate_at = (cx, over);
        if let Some(l) = lean {
            let py = pos(100. * l.spread);
            // The higher of the two points has its figure above, the lower below: the win rate then goes beside the
            // column, or over it where the next point leaves no room.
            let beside = cx + bar / 2. + 4. + half;
            let clear = step >= bar + 8. + 3. * half && beside + half <= right;
            let under = if cy + 23. <= low - 3. { Some(cy + 23.) } else { (cy - py >= 34.).then_some(cy - 11.) };
            let spread_y;
            (rate_at, spread_y) = if py >= cy {
                (rate_at, if py + 18. <= low - 3. { Some(py + 18.) } else { (py - cy >= 30.).then_some(py - 7.) })
            } else if let Some(under) = under.filter(|_| clear) {
                ((beside, under), Some(py - 7.))
            } else {
                (rate_at, Some(py + 5.))
            };
            pen.fill(cx - 5., py - 5., 10., 10., 5., WHITE);
            pen.item(Kind::Border { rect: Rect::new(cx - 5., py - 5., 10., 10.), radius: 5., color: DEAD, width: 2. });
            let fits = stride == 1 && step >= spread_width + half + 4. && cx + spread_width <= right;
            if let Some(at) = spread_y.filter(|_| fits) {
                pen.text(&recent::spread_text(l), cx + 10., at, Align::Left, quiet);
            }
        }
        let color = if p.win_rate() >= 50. { recent::WIN_GREEN } else { recent::LOSS_RED };
        pen.fill(cx - 6., cy - 6., 12., 12., 6., hex(color));
        pen.item(Kind::Border { rect: Rect::new(cx - 6.75, cy - 6.75, 13.5, 13.5), radius: 6.75, color: WHITE, width: 1.5 });
        let mut tip = crate::lang::fmt("{} 至 {} · {} 胜 / {} 场 · 胜率 {}", &[
            p.from, p.to, &p.wins.to_string(), &p.battles.to_string(), &recent::p2(Some(p.win_rate())),
        ]);
        if let Some(l) = lean {
            tip += &recent::period_lean_tip(l);
        }
        pen.say(Rect::new(cx - step / 2., high - 8., step, low - high + 50.), "period_point", Words::Text(tip), false, 0.);
        if i == 0 || i == last || (i.is_multiple_of(stride) && last - i >= stride) {
            pen.put(&rates[i], rate_at.0, rate_at.1, Align::Center, value);
            pen.put(&labels[i], cx, low + 20., Align::Center, quiet);
            pen.put(&counts[i], cx, low + 38., Align::Center, quiet);
        }
    }
    pen.id = section;
    let mut bottom = low + 50.;
    if !clan && let Some(lean) = card.lean {
        bottom = lean_tiles(pen, &lean, pen.pane.0 + INSET, pen.pane.1 - pen.pane.0 - 2. * INSET, bottom) + S3;
    }
    pen.grow(card_at, bottom - top);
    bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(rows: &[(&str, u32, u32)]) -> recent::Summary {
        let mut summary = recent::Summary::default();
        for &(date, wins, battles) in rows {
            let total = recent::Group { wins, battles, ..Default::default() };
            summary.days.insert(date.into(), recent::Card { total, ..Default::default() });
        }
        summary
    }

    #[test]
    fn monday_weeks_cross_years_and_count_battles_instead_of_averaging_days() {
        let s = summary(&[("2020-12-30", 1, 1), ("2021-01-03", 0, 9), ("2021-01-04", 2, 2)]);
        for days in [15, 90] {
            let b = buckets(&s, days);
            assert_eq!(b.len(), 2);
            assert_eq!((b[0].label(true, true), b[0].from, b[0].to), ("12-30 – 01-03".into(), "2020-12-30", "2021-01-03"));
            assert_eq!((b[0].wins, b[0].battles, b[0].win_rate()), (1, 10, 10.0));
            assert_eq!((b[1].label(true, true), b[1].win_rate()), ("01-04".into(), 100.0));
        }
    }

    #[test]
    fn calendar_months_include_leap_day_and_skip_inactive_months() {
        let s = summary(&[("2023-12-31", 0, 1), ("2024-01-04", 0, 0), ("2024-02-01", 4, 5), ("2024-02-29", 1, 3), ("2024-03-01", 3, 4)]);
        for days in [91, 365] {
            let b = buckets(&s, days);
            assert_eq!(b.iter().map(|p| p.label(false, false)).collect::<Vec<_>>(), ["2023-12", "2024-02", "2024-03"]);
            assert_eq!((b[1].from, b[1].to, b[1].win_rate()), ("2024-02-01", "2024-02-29", 62.5));
            assert_eq!(b.iter().map(|p| p.battles).sum::<u32>(), 13);
        }
    }

    #[test]
    fn the_selected_range_not_the_number_of_active_days_chooses_the_scale() {
        let s = summary(&[("2026-06-01", 1, 2), ("2026-06-21", 0, 1)]);
        assert_eq!(buckets(&s, 90).len(), 2);
        assert_eq!(buckets(&s, 91).len(), 1);
        assert!(buckets(&summary(&[("2026-06-05", 0, 0)]), 90).is_empty());
    }

    /// A day's rooms as the core sends them, from each battle's chance and whether it was won.
    fn sent(rooms: &[(f64, bool)]) -> Option<recent::Lean> {
        let input: serde_json::Value = serde_json::from_str(include_str!("../../../../radar-core/tests/fixtures/recent_rows.json")).unwrap();
        let base: radar_core::recent::Row = serde_json::from_value(input["rows"][0].clone()).unwrap();
        let rows: Vec<_> = rooms.iter().map(|&(p, win)| {
            let mut row = base.clone();
            (row.win, row.draw, row.log.without) = (win, false, Some(p));
            row
        }).collect();
        let lean = radar_core::recent::summary::lean(&rows.iter().collect::<Vec<_>>());
        serde_json::from_value(serde_json::to_value(lean).unwrap()).unwrap()
    }

    #[test]
    fn a_weeks_rooms_are_its_battles_taken_together_not_an_average_of_days() {
        let (mon, wed) = (vec![(0.05, false)], vec![(0.6, true), (0.7, true), (0.4, false), (0.55, true)]);
        let mut s = summary(&[("2026-06-01", 0, 1), ("2026-06-02", 1, 2), ("2026-06-03", 3, 4), ("2026-06-08", 1, 1)]);
        s.days.get_mut("2026-06-01").unwrap().lean = sent(&mon);
        s.days.get_mut("2026-06-03").unwrap().lean = sent(&wed);
        let weeks = buckets(&s, 30);
        let got = recent::Lean::pooled(&weeks[0].rooms).unwrap();
        let want = sent(&[mon, wed].concat()).unwrap();
        assert_eq!((got.n, got.wins), (want.n, want.wins));
        for (a, b) in [(got.punish, want.punish), (got.carry, want.carry), (got.spread, want.spread), (got.bias, want.bias), (got.net, want.net), (got.expected, want.expected), (got.sd, want.sd)] {
            assert!((a - b).abs() < 1e-9, "{got:?} {want:?}");
        }
        assert_eq!(recent::Lean::pooled(&weeks[1].rooms), None);
    }

    /// Weeks of ten battles, each with its win rate and how far its rooms leaned (percent; `None`: not logged).
    fn weeks(rows: &[(u32, Option<u32>)]) -> recent::Summary {
        let mut s = recent::Summary::default();
        for (i, &(win, spread)) in rows.iter().enumerate() {
            let total = recent::Group { battles: 100, wins: win, win: f64::from(win), ..Default::default() };
            let lean = spread.map(|r| {
                let r = f64::from(r) / 100.;
                recent::Lean { n: 90, punish: 75. * r * r, carry: 25. * r * r, spread: r, expected: 47., wins: 50, ..Default::default() }
            });
            s.days.insert(recent::local_date(1_780_272_000 + i as u64 * 7 * 86_400), recent::Card { total, lean, ..Default::default() });
        }
        s
    }

    fn drawn(s: &recent::Summary, days: u16, clan: bool, v: &View) -> Vec<Item<Style>> {
        let mut pen = Pen::new(v, &super::super::super::tests::Flat);
        draw(&mut pen, s, &recent::Card::default(), days, clan, v, 0.);
        pen.items
    }

    #[test]
    fn each_week_stands_on_its_own_rooms_as_on_the_daily_chart() {
        let s = weeks(&[(52, Some(40)), (60, None), (44, Some(56))]);
        let v = View { size: (1060., 720.), ..Default::default() };
        let items = drawn(&s, 30, false, &v);
        let bars = |code| items.iter().filter_map(|i| match i.kind { Kind::Fill { rect, color, .. } if color == hex(code) && rect.h != 10. => Some(rect), _ => None }).collect::<Vec<_>>();
        let (against, for_) = (bars(recent::HEAD_WIND), bars(recent::TAIL_WIND));
        assert_eq!((against.len(), for_.len()), (2, 2), "a week without a record has no column");
        for (a, f) in against.iter().zip(&for_) {
            assert!((a.y - f.bottom()).abs() < 0.01 && (a.h / f.h - 3.).abs() < 0.01, "{a:?} {f:?}");
        }
        assert!(((against[1].h + for_[1].h) / (against[0].h + for_[0].h) - 1.4).abs() < 0.01);
        assert!(items.iter().any(|i| matches!(&i.kind, Kind::Line { points, color, dash: None, .. } if *color == DEAD && points.len() == 2)));
        let said = |want: &str, items: &[Item<Style>]| items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text == want));
        assert!(said("40%", &items) && said("56%", &items));
        assert!(recent::DAILY_LEGEND.iter().all(|t| said(t, &items)));
        // what the pointer is told over the first week, and over the one without a record
        let told = |i: usize| {
            let mut pen = Pen::new(&v, &super::super::super::tests::Flat);
            draw(&mut pen, &s, &recent::Card::default(), 30, false, &v, 0.);
            let at = pen.tips.iter().filter(|t| t.1 == "period_point").nth(i).unwrap().0;
            let before = pen.items.len();
            pen.bubble(&View { tip: Some((at.x + at.w / 2., at.y + 20.)), ..v });
            pen.items[before..].iter().filter_map(|i| match &i.kind { Kind::Text { text, .. } => Some(text.as_str()), _ => None }).collect::<String>()
        };
        assert!(told(0).ends_with("胜率 52.00%。90 局有分房记录：分房波动 40%，整体优劣 −20%（制裁 12.0 / 躺赢 4.0），按分房该赢 47.0 局，实际赢了 50 局"), "{}", told(0));
        assert!(told(1).ends_with("胜率 60.00%"), "{}", told(1));
        // 军团战 has no rooms to speak of
        let clan = drawn(&s, 30, true, &v);
        assert!(!recent::DAILY_LEGEND.iter().any(|t| said(t, &clan)) && !said("40%", &clan));
    }

    #[test]
    fn the_two_figures_of_a_week_meet_neither_each_other_nor_a_column() {
        let levels = [0, 8, 30, 47, 50, 53, 70, 100];
        for n in [1, 3, 5, 14] {
            for width in [480., 720., 1060., 1450.] {
                for at in 0..64 {
                    let rows: Vec<_> = (0..n).map(|i| (levels[(at + i) % 8], Some(levels[(at / 8 + i * 3) % 8]))).collect();
                    let v = View { size: (width, 720.), ..Default::default() };
                    let items = drawn(&weeks(&rows), 90, false, &v);
                    let boxes: Vec<_> = items.iter().filter_map(|i| match &i.kind {
                        Kind::Text { text, x, y, align, size, weight, .. } => {
                            let w = super::super::super::tests::Flat.width(text, Style::face(Font::Ui), *size, *weight);
                            let left = match align { Align::Left => *x, Align::Center => x - w / 2., Align::Right => x - w };
                            Some((text.clone(), Rect::new(left, y - size * 0.72, w, size * 0.72)))
                        }
                        _ => None,
                    }).collect();
                    let apart = |a: &Rect, b: &Rect| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
                    for (i, (a, ra)) in boxes.iter().enumerate() {
                        for (b, rb) in &boxes[i + 1..] {
                            assert!(apart(ra, rb), "{a} {ra:?} on {b} {rb:?}: {rows:?} at {width}");
                        }
                        // nor on a column, where neither colour leaves them legible
                        for column in items.iter().filter_map(|i| match i.kind { Kind::Fill { rect, color, .. } if [recent::HEAD_WIND, recent::TAIL_WIND].map(hex).contains(&color) => Some(rect), _ => None }) {
                            assert!(apart(ra, &column), "{a} {ra:?} on a column {column:?}: {rows:?} at {width}");
                        }
                    }
                }
            }
        }
    }
}
