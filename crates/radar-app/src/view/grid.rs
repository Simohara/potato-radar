//! The one ruler of the right pane: every gap, inset, row height and type size comes from here, so that edges line up
//! from card to card and a step in importance is a step on the ramp. The roster and the mini window keep their own.
//!
//! Every text stands on one of two edges, `Pen::edges`: headings, names and sentences on the left one, notes, values,
//! links and tick boxes on the right one. Boxes (cards, segmented controls, banners) and hairlines go from `pane.0` to
//! `pane.1`. Texts of one line share the baseline of the largest.

/// Gaps, all multiples of 4: inside a line, between a name and its note, between blocks of a card, between cards,
/// between groups.
pub(super) const S1: f32 = 4.0;
pub(super) const S2: f32 = 8.0;
pub(super) const S3: f32 = 12.0;
pub(super) const S4: f32 = 16.0;
pub(super) const S6: f32 = 24.0;

/// Card edge to content: the left edge of every name and the right edge of every value.
pub(super) const INSET: f32 = S4;
pub(super) const ROW: f32 = 48.0;
/// The line box of `HEAD`, `BODY` and `TEXT`, and of `NOTE` and `MICRO`. A heading is `S4`, `LH`, `S2`: a `ROW` in all.
pub(super) const LH: f32 = 24.0;
pub(super) const LH_NOTE: f32 = 20.0;
pub(super) const RADIUS: f32 = 8.0;

/// Type, most important first. Names and headings are 600, values and sentences 400: colour says good or bad, size
/// says where to look first.
pub(super) const FIGURE: f32 = 28.0;
pub(super) const TITLE: f32 = 20.0;
pub(super) const HEAD: f32 = 17.0;
pub(super) const BODY: f32 = 16.0;
pub(super) const TEXT: f32 = 15.0;
pub(super) const NOTE: f32 = 13.0;
pub(super) const MICRO: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::super::shots::Approx;
    use super::super::tests::{answer, contribution_match, engaged, explained, fixture, important_scene, logged, play, podium, replayed, sinking, taken_apart};
    use super::super::*;

    const RAMP: [f32; 7] = [FIGURE, TITLE, HEAD, BODY, TEXT, NOTE, MICRO];

    /// Every page but 阵容, 设置 and what lies over a page, by name.
    fn pages(size: (f32, f32), lang: Lang) -> Vec<(&'static str, Page)> {
        let got = answer();
        let (history, day) = (logged(&got), got.answer.summary.days.keys().next_back().map(|k| Day::of(k)));
        let brief = got.answer.battles.values().find(|b| recent::openable(b) && b.v == "feast").cloned();
        let (mut live, before) = (Model { battle: Some(fixture()), ..Default::default() }, Model { battle: Some(fixture()), ..Default::default() });
        play(&mut live);
        let foes: Vec<i64> = fixture().enemies.players.iter().filter_map(|p| p.account_id.as_ref()?.parse().ok()).take(2).collect();
        live.frame.as_mut().unwrap().alerts = foes.iter().map(|a| Alert { account: *a, ally: false, kind: "burst".into(), value: 62_000.0 }).collect();
        let over = Model { battle: Some(fixture()), ended: true, review: Some(podium()), brief: brief.clone(), ..Default::default() };
        let opened = Model { battle: Some(fixture()), past: Some((Some(Outcome::Win), Some(1200.0))), review: Some(podium()), brief, ..Default::default() };
        let ours = fixture().allies.players.len();
        let replay = replayed();
        let mut notes = radar_core::notes::Notes::default();
        let place = radar_core::notes::Place { map: "19_OC_prey".into(), ship: "PJSD012".into(), ship_name: "Shimakaze".into(), lesta: false };
        for (i, name) in ["Player_01", "Player_02"].into_iter().enumerate() {
            (0..7).for_each(|k| notes.add(&i.to_string(), name, "配合默契，防空护航", &place, 1_797_400_000 + k));
        }
        notes.import(&[radar_core::notes::Group { tag: "好友".into(), people: vec![("7".into(), "Friend_07".into())] }], 1_797_400_000);
        let lists = Lists { history: Some(&history), recent: Some(&got), notes: Some(&notes), me: Some("Player_02"), ..Default::default() };
        // the settled facts of a battle and the page they open
        let settled = contribution_match();
        let pick = contribution::link(contribution::current(&settled).unwrap(), settled.review.as_ref().unwrap().contribution.as_ref().unwrap().rows[0].account);
        let base = View { size, scale: 1.0, prefs: Prefs { lang, podium: false, ..Default::default() }, ..Default::default() };
        let at = |tab: Tab| View { tab, ..base };
        let draw = |m: &Model, d: &Lists, v: View| page(m, d, &v, &Approx);
        vec![
            ("waiting", draw(&Model::default(), &lists, at(Tab::Focus))),
            ("before", draw(&before, &lists, at(Tab::Focus))),
            ("live", draw(&live, &lists, at(Tab::Focus))),
            ("sinking", draw(&sinking(&[(0, 0.72, 2), (1, 0.503, 1), (ours, 0.64, 1)]), &lists, at(Tab::Focus))),
            ("explained", draw(&explained(), &lists, at(Tab::Focus))),
            ("important", draw(&important_scene(), &lists, at(Tab::Focus))),
            ("engaged", draw(&engaged(), &lists, at(Tab::Focus))),
            ("settled", draw(&settled, &lists, at(Tab::Focus))),
            ("contribution", draw(&settled, &lists, View { contribution: pick, ..at(Tab::Focus) })),
            ("breakdown", draw(&taken_apart(), &lists, at(Tab::Focus))),
            ("numbers", draw(&live, &lists, at(Tab::Numbers))),
            ("over", draw(&over, &lists, at(Tab::Focus))),
            ("opened", draw(&opened, &lists, View { from: Tab::History, ..at(Tab::Focus) })),
            ("stats", draw(&Model::default(), &lists, at(Tab::Stats))),
            ("day", draw(&Model::default(), &lists, View { stats: Stats { day, shown: day, open: [true; 2], ..Default::default() }, ..at(Tab::Stats) })),
            ("history", draw(&Model::default(), &lists, at(Tab::History))),
            ("notebook", draw(&Model::default(), &lists, at(Tab::Notebook))),
            ("tags", draw(&Model::default(), &lists, View { book_tags: true, ..at(Tab::Notebook) })),
            ("help", draw(&Model::default(), &lists, View { help: Some(0), ..at(Tab::Help) })),
            ("sponsor", draw(&Model::default(), &lists, View { help_tab: HelpTab::Sponsor, ..at(Tab::Help) })),
            ("replay", draw(&replay.model(), &Lists { playback: Some(&replay), ..lists }, at(Tab::Focus))),
        ]
    }

    /// A text of a page: its two ends, how it is aligned, its middle.
    struct Said<'a> {
        text: &'a str,
        ends: (f32, f32),
        align: Align,
        y: f32,
        size: f32,
        weight: u16,
    }

    fn said(p: &Page) -> Vec<Said<'_>> {
        p.scene.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, x, y, align, size, weight, .. } | Kind::Styled { text, x, y, align, size, weight, .. } if !text.trim().is_empty() => {
                let w = Approx.width(text, Style::face(Font::Ui), *size, *weight);
                let left = match align {
                    Align::Left => *x,
                    Align::Center => x - w / 2.0,
                    Align::Right => x - w,
                };
                Some(Said { text, ends: (left, left + w), align: *align, y: *y, size: *size, weight: *weight })
            }
            _ => None,
        }).collect()
    }

    /// Two edges for the whole pane: a text that starts in the inset, or within one of the left edge, starts on it, and
    /// one that ends there at the right ends on it. What stands in a box of its own (a tag, a tile, a button) goes by
    /// the box, whose side is on the edge.
    #[test]
    fn every_page_stands_on_two_edges() {
        let mut off = Vec::new();
        for width in [720.0, 840.0, 1060.0] {
            for (name, p) in pages((width, 6000.0), Lang::Zh) {
                let (pane, gutter) = ((SIDE + 26.0, width - 26.0), if p.pane.is_some() { BAR } else { 0.0 });
                let (left, right) = (pane.0 + INSET, pane.1 - INSET - gutter);
                let boxes: Vec<Rect> = p.scene.items.iter().filter_map(|i| match &i.kind {
                    Kind::Fill { rect, .. } | Kind::Border { rect, .. } if rect.h > 12.0 && rect.w < pane.1 - pane.0 - gutter - 1.0 => Some(*rect),
                    _ => None,
                }).collect();
                let near = |a: f32, b: f32| (a - b).abs() < 0.6;
                let boxed = |x: f32, y: f32| boxes.iter().any(|r| r.contains(x, y));
                // the swatch of a legend stands on the edge, not the word after it
                let swatch = |y: f32| p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Fill { rect, .. } if rect.h <= 12.0 && rect.w == rect.h && near(rect.x, left) && (rect.y + rect.h / 2.0 - y).abs() < 6.0));
                let all = said(&p);
                // the strip of a playback goes the whole width of the window
                let foot = p.scene.height - if name == "replay" { playback::STRIP } else { 0.0 };
                for t in all.iter().filter(|t| t.ends.0 >= SIDE && t.y < foot) {
                    if t.align == Align::Left && t.ends.0 < left + INSET && !near(t.ends.0, left) && !boxed(t.ends.0, t.y) && !swatch(t.y) {
                        off.push(format!("{width} {name}: {:?} starts at {:+.1} of the left edge", t.text, t.ends.0 - left));
                    }
                    let far = if t.y < NAV { width - 26.0 - INSET } else { right };
                    // 第 before its number
                    let goes_on = all.iter().any(|n| (n.y - t.y).abs() < 2.0 && near(n.ends.0, t.ends.1) && near(n.ends.1, far));
                    if t.align == Align::Right && t.ends.1 > far - INSET && !near(t.ends.1, far) && !boxed(t.ends.1 - 1.0, t.y) && !goes_on {
                        off.push(format!("{width} {name}: {:?} ends at {:+.1} of the right edge", t.text, t.ends.1 - far));
                    }
                }
            }
        }
        assert!(off.is_empty(), "{} off the edges:\n{}", off.len(), off.join("\n"));
    }

    /// Seven sizes and two weights, the left column's big figure and its word aside.
    #[test]
    fn every_size_is_on_the_ramp() {
        let mut off = Vec::new();
        for lang in [Lang::Zh, Lang::En] {
            for width in [720.0, 1060.0] {
                for (name, p) in pages((width, 6000.0), lang) {
                    for t in said(&p).iter().filter(|t| !RAMP.contains(&t.size) || ![400, 600].contains(&t.weight)) {
                        if t.ends.0 < SIDE && t.y < 120.0 {
                            continue;
                        }
                        off.push(format!("{lang:?} {width} {name}: {:?} is {}/{}", t.text, t.size, t.weight));
                    }
                }
            }
        }
        crate::lang::set(Lang::Zh);
        assert!(off.is_empty(), "{} off the ramp:\n{}", off.len(), off.join("\n"));
    }
}
