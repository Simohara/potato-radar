//! The parts a finished battle is told by: 军团战 (of a clan battle), 赛后复盘, 精彩瞬间, 超常发挥 and 战犯. What they say
//! is crate::review's; `after.rs` puts them in order.
use super::parts::*;
use super::*;
use crate::review::{self, Line, Moment, Review, Stood, Tone};

/// Good news green and bad news red on a tint of the same: a stage of the strip, a moment's tag.
fn inks(tone: Tone) -> (Color, Color) {
    match tone {
        Tone::Good => (hex(0xe3f0ea), US),
        Tone::Bad => (hex(0xf7e6e6), THEM),
        Tone::Plain => (hex(0xeceef0), EVEN),
    }
}

/// Everything under 拐点 of a clan battle. Returns the bottom.
pub(super) fn review(pen: &mut Pen, r: &Review, b: &Battle, y: f32) -> f32 {
    let y = clan(pen, r, b, y);
    let y = analysis(pen, r, b, y);
    let y = moments(pen, r, b, y);
    people(pen, r, b, y)
}

/// The stages side by side, as wide as they were long: what the chance did in each, and the ships lost.
fn strip(pen: &mut Pen, r: &Review, top: f32) -> f32 {
    let (left, right) = pen.pane;
    let whole: f32 = r.stages.iter().map(|s| (s.to - s.from) as f32).sum();
    let room = right - left - S2 * (r.stages.len().max(1) - 1) as f32;
    let h = S2 + LH + LH + S2;
    let mut x = left;
    for (i, s) in r.stages.iter().enumerate() {
        let w = room * (s.to - s.from) as f32 / whole.max(1.0);
        let moved = s.p1 - s.p0;
        let tone = if moved.abs() < 0.03 { Tone::Plain } else if moved > 0.0 { Tone::Good } else { Tone::Bad };
        let (ground, ink) = inks(tone);
        pen.fill(x, top, w, h, 6.0, ground);
        if r.decided == Some(i) {
            pen.item(Kind::Border { rect: Rect::new(x, top, w, h), radius: 6.0, color: ink, width: 1.5 });
        }
        // a short stage has room for its name and its points only
        let (left, right, room) = (x + S3, x + w - S3, w - 2.0 * S3);
        let line = top + S2 + base(LH, BODY);
        let name = review::STAGES[i.min(2)];
        pen.text(name, left, line, Align::Left, SENTENCE);
        let lost = review::lost(s);
        if !lost.is_empty() && pen.width(name, SENTENCE) + S2 + pen.width(&lost, SMALL) <= room {
            pen.text(&lost, right, line, Align::Right, SMALL);
        }
        let (points, big) = (review::points(moved), (TITLE, 600, ink));
        let line = top + S2 + LH + base(LH, TITLE);
        pen.text(&points, left, line, Align::Left, big);
        let span = review::span(s);
        if pen.width(&points, big) + S2 + pen.width(&span, SMALL) <= room {
            pen.text(&span, right, line, Align::Right, SMALL);
        }
        x += w + S2;
    }
    top + h
}

/// The least width of the labels' column (two characters and `S3`), and the width of that of the times.
const LABEL: f32 = 42.0;
pub(super) const WHEN: f32 = 48.0;
const SENTENCE: Ink = (BODY, 600, INK);
pub(super) const SMALL: Ink = (TEXT, 400, MUTE);
/// A row of one line, and of a line with the small print under it.
const ONE: f32 = S2 + LH + S2;
const TWO: f32 = S2 + LH + LH_NOTE + S2;

/// A line of 长期画像 in `row`: what it is about, the sentence, the small print, the number. In a row of `ONE` the
/// small print stands beside the sentence, in a taller one under it.
fn line(pen: &mut Pen, l: &Line, row: Rect, label: f32) {
    let line = row.y + S2 + base(LH, BODY) + pen.hair / 2.0;
    let (x, right) = (row.x + INSET, row.right() - INSET);
    let figure = (BODY, 400, inks(l.figure.1).1);
    pen.text(&l.figure.0, right, line, Align::Right, figure);
    let (at, end) = (x + label, right - pen.width(&l.figure.0, figure) - S3);
    pen.text(l.label, x, line, Align::Left, SMALL);
    let w = pen.ell(&l.title, at, line, end - at, Align::Left, SENTENCE);
    if row.h <= ONE {
        pen.ell(&l.detail, at + w + S2, line, end - at - w - S2, Align::Left, SMALL);
    } else {
        pen.ell(&l.detail, at, row.y + S2 + LH + base(LH_NOTE, TEXT), end - at, Align::Left, SMALL);
    }
}

/// A row of a white card: where its text starts and ends, its middle, and the baseline of its line.
pub(super) struct Row {
    pub x: f32,
    pub right: f32,
    pub c: f32,
    pub line: f32,
}
impl Row {
    /// `under`: another row stands above it.
    pub(super) fn new(pen: &mut Pen, at: Rect, under: bool) -> Row {
        if under {
            pen.hairline(at.x, at.y, at.w);
        }
        let c = at.y + at.h / 2.0 + pen.hair / 2.0;
        Row { x: at.x + INSET, right: at.right() - INSET, c, line: c - LH / 2.0 + base(LH, BODY) }
    }
}

/// Whether the whole of a line fits one row of a card `w` wide.
fn fits(pen: &mut Pen, l: &Line, label: f32, w: f32) -> bool {
    label + pen.width(&l.title, SENTENCE) + S2 + pen.width(&l.detail, SMALL) + S3 + pen.width(&l.figure.0, (BODY, 400, INK)) <= w - 2.0 * INSET
}

/// 赛后复盘: the stages as a strip, then a line each for what else the data supports; the small print under the sentence
/// where there is no room beside it.
pub(super) fn analysis(pen: &mut Pen, r: &Review, b: &Battle, y: f32) -> f32 {
    let lines = r.lines(b, pen.zh);
    if lines.is_empty() && r.stages.is_empty() {
        return y;
    }
    let top = pen.heading(y, review::TITLE, "");
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let mut at = top;
    if !r.stages.is_empty() {
        at = strip(pen, r, top) + if lines.is_empty() { 0.0 } else { S2 };
    }
    let label = lines.iter().map(|l| pen.width(l.label, SMALL) + S3).fold(LABEL, f32::max);
    let heights: Vec<f32> = lines.iter().map(|l| if l.detail.is_empty() || fits(pen, l, label, w) { ONE } else { TWO }).collect();
    pen.fill(left, at, w, heights.iter().sum(), RADIUS, WHITE);
    for (i, (l, h)) in lines.iter().zip(heights).enumerate() {
        if i > 0 {
            pen.hairline(left, at, w);
        }
        line(pen, l, Rect::new(left, at, w, h), label);
        at += h;
    }
    pen.tip(Rect::new(left, y + S4, w, at - y - S4), "review");
    at
}

/// The lines under one another from `at`. Returns the bottom.
fn rows(pen: &mut Pen, lines: &[Line], mut at: f32) -> f32 {
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    // the labels' column as wide as the widest of them: "Normal", "時間帯" are wider than "平时"
    let label = lines.iter().map(|l| pen.width(l.label, SMALL) + S3).fold(LABEL, f32::max);
    // every line in one row when all of them fit so, else every line in two
    let h = if lines.iter().all(|l| fits(pen, l, label, w)) { ONE } else { TWO };
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            pen.hairline(left, at, w);
        }
        line(pen, l, Rect::new(left, at, w, h), label);
        at += h;
    }
    at
}

/// 长期画像 at the foot of 战绩: where the user usually loses, the ships that turn 逆风 rooms, the maps that go badly.
pub(super) fn portrait(pen: &mut Pen, a: &crate::recent::Answer, v: &View, y: f32) -> f32 {
    let zh = pen.zh;
    let lines = a.portrait.lines(&|id| recent::ship_name(id, &a.ships, zh), &|map| map_name(map, v.prefs.maps));
    if lines.is_empty() {
        return y;
    }
    let top = pen.heading(y, review::PORTRAIT, "");
    let card = pen.card(top);
    let at = rows(pen, &lines, top);
    pen.grow(card, at - top);
    pen.tip(Rect::new(pen.pane.0, y + S4, pen.pane.1 - pen.pane.0, at - y - S4), "portrait");
    at
}

/// One moment in `row`: when, its tag in the colour of its side, the ship, who and what, the number.
fn moment(pen: &mut Pen, m: &Moment, b: &Battle, row: Rect) {
    let Some((label, what, figure)) = m.says() else { return };
    told(pen, b, row, &m.when(), (label, m.ally), m.account, &what, (&figure, INK));
}

/// Draw `text` cut to `room`, skipping it when not even one character fits before "…".
pub(super) fn fit_ell(pen: &mut Pen, text: &str, x: f32, y: f32, room: f32, ink: Ink) {
    if text.is_empty() || room <= 0.0 {
        return;
    }
    let cut = ellipsis(pen.measure, text, room, Style::face(Font::Ui), ink.0, ink.1);
    if cut != "…" {
        pen.put(&cut, x, y, Align::Left, ink);
    }
}

/// A word on a tint of its side's colour, from `x`, centred on `c`. Returns its width.
pub(super) fn side_tag(pen: &mut Pen, label: &str, ally: bool, x: f32, c: f32) -> f32 {
    let (ground, ink) = inks(if ally { Tone::Good } else { Tone::Bad });
    let w = pen.width(label, (NOTE, 600, ink)) + 12.0;
    pen.fill(x, c - 10.0, w, 20.0, 4.0, ground);
    pen.text(label, x + 6.0, c - 10.0 + base(20.0, NOTE), Align::Left, (NOTE, 600, ink));
    w
}

/// A line of 精彩瞬间 or 军团战 in `row`: when, the tag in the colour of its side, the ship, who and what, the number.
#[allow(clippy::too_many_arguments)]
fn told(pen: &mut Pen, b: &Battle, row: Rect, when: &str, (label, ally): (&str, bool), account: Option<i64>, what: &str, (figure, color): (&str, Color)) {
    let Row { mut x, right, c, line } = Row::new(pen, row, false);
    pen.text(when, x, line, Align::Left, SMALL);
    x += WHEN;
    x += side_tag(pen, label, ally, x, c) + S2;
    let ink = (BODY, 400, color);
    pen.text(figure, right, line, Align::Right, ink);
    let end = right - pen.width(figure, ink) - S3;
    let p = account.and_then(|a| b.player(a));
    let w = p.map_or(0.0, |p| pen.ell(p.ship_name(pen.zh), x, line, end - x, Align::Left, SENTENCE) + S2);
    let what_t = crate::lang::t(what);
    let small = if let Some(p) = p { format!("{} · {what_t}", p.short_name()) } else { what_t.into_owned() };
    fit_ell(pen, &small, x + w, line, end - x - w, SMALL);
}

fn clan(pen: &mut Pen, r: &Review, b: &Battle, y: f32) -> f32 {
    let lines = r.clan.as_ref().map(|c| c.told()).unwrap_or_default();
    if lines.is_empty() {
        return y;
    }
    let top = pen.heading(y, review::CLAN, "");
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let h = 44.0 * lines.len() as f32;
    pen.fill(left, top, w, h, RADIUS, WHITE);
    for (i, (who, m)) in lines.into_iter().enumerate() {
        let Some((label, what, figure)) = m.says() else { continue };
        let row = Rect::new(left, top + 44.0 * i as f32, w, 44.0);
        if i > 0 {
            pen.hairline(row.x, row.y, row.w);
        }
        // what it moved the chance by; where the model was not asked, the health it cost or the damage dealt
        let (figure, color) = who.moved(m).map_or((figure, INK), |(points, tone)| (points, inks(tone).1));
        told(pen, b, row, &m.when(), (label, who.own), Some(who.account), &what, (&figure, color));
    }
    pen.tip(Rect::new(left, y + S4, w, top + h - y - S4), "clan_marks");
    top + h
}

/// 精彩瞬间: the biggest first.
pub(super) fn moments(pen: &mut Pen, r: &Review, b: &Battle, y: f32) -> f32 {
    // a kind this build has no words for is left out
    let told: Vec<&Moment> = r.moments.iter().filter(|m| m.says().is_some()).collect();
    if told.is_empty() {
        return y;
    }
    let top = pen.heading(y, review::MOMENTS, "");
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let h = 44.0 * told.len() as f32;
    pen.fill(left, top, w, h, RADIUS, WHITE);
    for (i, m) in told.into_iter().enumerate() {
        let row = Rect::new(left, top + 44.0 * i as f32, w, 44.0);
        if i > 0 {
            pen.hairline(row.x, row.y, row.w);
        }
        moment(pen, m, b, row);
    }
    pen.tip(Rect::new(left, y + S4, w, top + h - y - S4), "moments");
    top + h
}

/// One of 超常发挥 or 战犯 in `cell`: the ship and how many times his due, then whose he is, who, and his numbers.
fn stood(pen: &mut Pen, s: &Stood, b: &Battle, cell: Rect) {
    let Some(p) = b.player(s.account) else { return };
    let (x, right) = (cell.x + INSET, cell.right() - INSET);
    let times = s.times();
    let w = (pen.width(&times, (TEXT, 600, WHITE)) + 12.0).max(52.0);
    let first = cell.y + S2 + base(LH, BODY);
    let at = Rect::new(right - w, cell.y + S2 + (LH - 22.5) / 2.0, w, 22.5);
    roster::pill(pen, &times, s.band, false, at, first);
    pen.ell(p.ship_name(pen.zh), x, first, at.x - S2 - x, Align::Left, SENTENCE);
    let line = cell.y + S2 + LH + base(LH_NOTE, TEXT);
    let (word, color) = if s.ally { ("我方", US) } else { ("敌方", THEM) };
    pen.text(word, x, line, Align::Left, (TEXT, 400, color));
    // the numbers whole, the name as far as there is room left
    let figures = s.figures();
    pen.text(&figures, right, line, Align::Right, SMALL);
    let after = x + pen.width(word, (TEXT, 400, color)) + S2;
    fit_ell(pen, &p.short_name(), after, line, right - pen.width(&figures, SMALL) - S2 - after, SMALL);
}

/// 超常发挥 and 战犯 face to face: who carried and who is to blame, of both sides.
pub(super) fn people(pen: &mut Pen, r: &Review, b: &Battle, y: f32) -> f32 {
    // before the results are in nobody has been judged: that is not "nobody". Nor is a battle of which nothing is told
    if !r.settled || r.best.is_empty() && r.blamed.is_empty() && r.stages.is_empty() {
        return y;
    }
    let (left, right) = pen.pane;
    let half = (right - left) / 2.0;
    let (line, title) = (heading_line(y), (HEAD, 600, INK));
    pen.text(review::BEST, left + INSET, line, Align::Left, title);
    pen.text(review::BLAMED, left + half + INSET, line, Align::Left, title);
    if pen.width(review::BLAMED, title) + S3 + pen.width(review::FIGURES, SMALL) <= half - 2.0 * INSET {
        pen.text(review::FIGURES, right - INSET, line, Align::Right, SMALL);
    }
    let top = y + S4 + LH + S2;
    let rows = r.best.len().max(r.blamed.len()).max(1) as f32;
    let h = TWO * rows;
    pen.fill(left, top, right - left, h, RADIUS, WHITE);
    pen.fill(left + half, top + S2, pen.hair, h - 2.0 * S2, 0.0, LINE);
    for (k, (list, tip)) in [(&r.best, "best"), (&r.blamed, "blamed")].into_iter().enumerate() {
        let x = left + half * k as f32;
        for (i, s) in list.iter().enumerate() {
            stood(pen, s, b, Rect::new(x, top + TWO * i as f32, half, TWO));
        }
        if list.is_empty() {
            pen.text(review::NONE, x + INSET, top + (TWO - LH) / 2.0 + base(LH, TEXT), Align::Left, SMALL);
        }
        pen.tip(Rect::new(x, y + S4, half, top + h - y - S4), tip);
    }
    top + h
}
