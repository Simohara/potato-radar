//! One optional row above the history. All figures use exactly the filtered
//! history entries (before scrolling), independent of the statistics period.
use super::*;
use super::parts::*;
use crate::lang::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShipFilter {
    pub ship: Id,
    pub division: Option<u8>,
}

impl ShipFilter {
    pub(super) fn matches(self, b: &recent::Brief) -> bool {
        if self.division.is_some_and(|n| n != b.div) {
            return false;
        }
        // /recent keys already carry the Lesta suffix. A log can instead
        // carry the realm on the ship itself.
        let key = self.ship.as_str();
        if !b.ship.ends_with('L') && b.own_ship.as_ref().is_some_and(|s| s.lesta) {
            key.strip_suffix('L') == Some(b.ship.as_str())
        } else {
            key == b.ship
        }
    }
}

#[derive(Default)]
struct Totals {
    wins: usize,
    losses: usize,
    draws: usize,
    damage: f64,
}

impl Totals {
    fn from_rows<'a>(rows: impl Iterator<Item = &'a Entry>) -> Self {
        let mut total = Self::default();
        for entry in rows {
            let b = &entry.brief;
            if !entry.has_result || b.unsettled || b.recovered { continue; }
            if b.is_draw() {
                total.draws += 1;
            } else if b.win == 1 {
                total.wins += 1;
            } else {
                total.losses += 1;
            }
            total.damage += b.damage;
        }
        total
    }

    fn figures(&self, compact: bool) -> [String; 3] {
        let n = self.wins + self.losses + self.draws;
        let (wins, losses) = (self.wins.to_string(), self.losses.to_string());
        let record = match (compact, self.draws) {
            (true, 0) => fmt("{} 胜 {} 负", &[&wins, &losses]),
            (true, _) => fmt("{} 胜 {} 负 {} 平", &[&wins, &losses, &self.draws.to_string()]),
            (false, 0) => fmt("{} 场 · {} 胜 {} 负", &[&n.to_string(), &wins, &losses]),
            (false, _) => fmt("{} 场 · {} 胜 {} 负 {} 平", &[&n.to_string(), &wins, &losses, &self.draws.to_string()]),
        };
        let rate = (n > 0).then(|| self.wins as f64 * 100. / n as f64);
        let average = (n > 0).then(|| self.damage / n as f64);
        [record, recent::p2(rate), recent::sp(average)]
    }
}

pub(super) fn bar<'a>(pen: &mut Pen, v: &View, filter: ShipFilter, a: &recent::Answer, rows: impl Iterator<Item = &'a Entry>, top: f32) -> f32 {
    let (left, right) = pen.edges();
    let width = right - left;
    let narrow = width < 640.;
    let gap = if width < 420. { S1 } else if narrow { S2 } else { S4 };
    let size = if narrow { NOTE } else { TEXT };
    let y = top + SEG_TRACK_H * 0.5;
    let [record, rate, damage] = Totals::from_rows(rows).figures(narrow);
    let mut results = if narrow {
        fmt("{} · {} · 均伤 {}", &[&record, &rate, &damage])
    } else {
        fmt("{} · 胜率 {} · 场均伤害 {}", &[&record, &rate, &damage])
    };
    let labels = ["全部", "单排", "双排", "三排"];
    let button_size = if width < 420. { 11. } else if narrow { MICRO } else { TEXT };
    let longest = labels.iter().map(|s| pen.width(s, (button_size, 600, INK))).fold(0., f32::max);
    let cell = if width < 420. {
        (longest + 4.).max(30.)
    } else if narrow {
        (longest + 8.).max(36.)
    } else {
        (longest + 2. * S3).max(56.)
    };
    let track = cell * 4. + 2. * SEG_TRACK_PAD;
    let max_results = (right - left - track - 2. * gap - if width < 420. { 48. } else if narrow { 64. } else { 120. }).max(1.);
    let tip = fmt("{}。仅统计下方列表中有完整结算的对局。", &[&results]);
    if pen.wide(&results, (11., 600, INK)) > max_results - 2. {
        // Keep the three numbers together. The full wording is in the hover tip.
        let gap = if width < 420. { " " } else { "  " };
        results = format!("{}{gap}{rate}{gap}{damage}", record.replace(' ', ""));
    }
    let want = pen.wide(&results, (size, 600, INK));
    let figure_size = (size * (max_results - 2.) / want).clamp(11., size);
    let ink = (figure_size, 600, INK);
    let result_w = pen.wide(&results, ink).min(max_results);
    pen.cut(&results, right, y - figure_size * 0.75 + base(figure_size * 1.5, figure_size), result_w, Align::Right, ink);
    pen.say(Rect::new(right - result_w, top, result_w, SEG_TRACK_H), "row", Words::Text(tip), false, 0.);

    let x = (left + if narrow { 120. } else { 190. }).min(right - result_w - track - gap);
    let key = filter.ship.as_str();
    let mut name = recent::ship_name(key, &a.ships, pen.zh);
    if key.ends_with('L') { name.push_str(" · RU"); }
    let name_room = (x - left - gap - 24.).max(0.);
    let clear_hover = v.hover == Some(Hit::ClearShip);
    let color = if clear_hover { LINK } else { INK };
    let name_size = if narrow { TEXT } else { BODY };
    let used = pen.ell(&name, left, y - name_size * 0.75 + base(name_size * 1.5, name_size), name_room, Align::Left, (name_size, 600, color));
    mid(pen, "×", left + used + S3, y, Align::Center, (HEAD, 400, if clear_hover { LINK } else { MUTE }));
    let clear = Rect::new(left - S2, top, used + S2 + S6, SEG_TRACK_H);
    pen.hit(clear, Hit::ClearShip);
    pen.say(clear, "row", Words::Text(fmt("清除舰艇筛选 · {}", &[&name])), false, 0.);

    pen.fill(x, top, track, SEG_TRACK_H, RADIUS, SEG_TRACK);
    for (i, label) in labels.iter().enumerate() {
        let division = (i > 0).then_some(i as u8);
        let hit = Hit::ShipDivision(division);
        let r = Rect::new(x + SEG_TRACK_PAD + i as f32 * cell, top + SEG_TRACK_PAD, cell, SEG_H);
        let on = filter.division == division;
        if on {
            pen.fill(r.x, r.y, r.w, r.h, 6., WHITE);
            pen.item(Kind::Border { rect: r, radius: 6., color: RULE, width: 1. });
        }
        let color = if on || v.hover == Some(hit) { INK } else { SEG_LABEL_OFF };
        mid(pen, label, r.x + cell * 0.5, y, Align::Center, (button_size, if on { 600 } else { 400 }, color));
        pen.hit(r, hit);
    }
    top + SEG_TRACK_H + S2
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::Flat;
    use crate::recent::{Answer, Brief, ShipInfo};

    fn entry(brief: Brief) -> Entry {
        Entry { brief, has_result: true, logged: false, waiting: false, imported: false }
    }

    #[test]
    fn count_complete_results_including_zero_damage_and_both_draw_formats() {
        let rows = [
            entry(Brief { win: 1, damage: 90_000., ..Default::default() }),
            entry(Brief { damage: 0., ..Default::default() }),
            entry(Brief { draw: true, mode: "clan".into(), damage: 20_000., ..Default::default() }),
            entry(Brief { v: "draw".into(), damage: 40_000., ..Default::default() }),
            entry(Brief { win: 1, unsettled: true, damage: 50_000., ..Default::default() }),
            entry(Brief { recovered: true, damage: 40_000., ..Default::default() }),
            Entry { has_result: false, logged: true, ..entry(Brief::default()) },
        ];
        crate::lang::set(Lang::Zh);
        assert_eq!(Totals::from_rows(rows.iter()).figures(false), ["4 场 · 1 胜 1 负 2 平", "25.00%", "37 500"]);
        assert_eq!(Totals::from_rows(rows[4..].iter()).figures(true), ["0 胜 0 负", "–", "–"]);
    }

    #[test]
    fn realm_and_division_are_independent_and_unknown_groups_only_match_all() {
        let wg = ShipFilter { ship: Id::of("3552524080"), division: None };
        let ru = ShipFilter { ship: Id::of("3552524080L"), ..wg };
        let mut b = Brief { ship: "3552524080".into(), ..Default::default() };
        for div in 0..=4 {
            b.div = div;
            assert!(wg.matches(&b) && !ru.matches(&b));
            for i in 1..=3 {
                assert_eq!(ShipFilter { division: Some(i), ..wg }.matches(&b), i == div);
            }
        }
        b.own_ship = Some(ShipInfo { lesta: true, ..Default::default() });
        assert!(ru.matches(&b) && !wg.matches(&b));
        b.ship.push('L');
        assert!(ru.matches(&b) && !wg.matches(&b));
    }

    #[test]
    fn the_ship_bar_fits_one_line_in_all_languages_and_counts_offscreen_rows() {
        let filter = ShipFilter { ship: Id::of("example"), division: None };
        let mut a = Answer::default();
        a.ships.insert("example".into(), ShipInfo { name: "A ship name longer than the available width".into(), ..Default::default() });
        let mut rows = vec![];
        for i in 0..80 {
            rows.push(entry(Brief { ship: "example".into(), win: u8::from(i >= 40), damage: 80_000., ..Default::default() }));
        }
        let days = vec![("2026-12-30".to_owned(), rows)];
        let got = Got { answer: a, down: false };
        let data = Lists { hist_days: Some(&days), recent: Some(&got), ..Default::default() };
        for (lang, _) in Lang::ALL {
            for (width, height) in [(480., 440.), (640., 440.), (640., 720.), (840., 720.), (1060., 720.), (1366., 768.), (2560., 1440.)] {
                let prefs = Prefs { lang, zh: false, ..Default::default() };
                let v = View { tab: Tab::History, ship_filter: Some(filter), prefs, size: (width, height), ..Default::default() };
                let p = super::super::page(&Model::default(), &data, &v, &Flat);
                assert!(p.list.is_some());
                assert!(p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. }
                    if text.contains("50.00%") && text.contains("80 000"))), "{width} {lang:?} {:?}",
                    p.scene.items.iter().filter_map(|i| match &i.kind {
                        Kind::Text { text, .. } if text.contains('%') => Some(text), _ => None,
                    }).take(4).collect::<Vec<_>>());
                let mut pen = Pen::new(&v, &Flat);
                bar(&mut pen, &v, filter, &got.answer, days[0].1.iter(), 100.);
                assert_eq!(pen.hits.len(), 5);
                assert!(pen.hits.windows(2).all(|w| w[0].0.right() <= w[1].0.x + 0.01));
                assert!(pen.hits.iter().all(|(r, _)| r.x >= pen.pane.0 && r.right() <= pen.pane.1 && r.y >= 100. && r.bottom() <= 134.));
            }
        }
        crate::lang::set(Lang::Zh);
    }
}
