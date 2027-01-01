//! What 战绩, 历史 and an opened battle share: their colours, text in CSS line boxes, the section heading, the
//! verdict tag, and the battle rows of the tables.
use super::*;
use crate::recent::{Answer, Brief, Col, Tone};

/// The sentences under the charts and in an opened battle.
// shortcut: the prototype sets these, the legends and the tags in YaHei, figures too; the app's Look has one face
pub(super) const SAY: Color = Color::hex(0x3d4650, 1.0);
/// A row under the pointer, the dividers, the table's last row.
pub(super) const SOFT: Color = Color::hex(0xf6f7f8, 1.0);
/// A line on `SOFT`, where `LINE` is too faint.
pub(super) const RULE: Color = Color::hex(0xd5dae0, 1.0);
/// Partial result from a port notice.
pub(super) const RECOVERY: Color = Color::hex(0xffefad, 1.0);
/// The day picked.
pub(super) const MARK: Color = Color::hex(0xf0f2f4, 1.0);
pub(super) const FLASH: Color = Color::hex(0xe3e7eb, 1.0);
pub(super) const THUMB: Color = Color::hex(0xc9ced4, 1.0);
pub(super) const NOLOG: Color = Color::hex(recent::NOLOG, 1.0);

pub(super) fn hex(c: u32) -> Color {
    Color::hex(c, 1.0)
}
/// What the prototype's container queries measure.
pub(super) fn cq(v: &View) -> f32 {
    v.size.0 - SIDE - 26.0
}
/// At most 480 wide: the narrowest layout.
pub(super) fn narrowest(w: f32) -> bool {
    recent::narrow(f64::from(w))
}
/// At least 641 wide: the wide layout.
pub(super) fn wide(w: f32) -> bool {
    recent::wide(f64::from(w))
}
/// The window's height where the page cares: only a low window folds the tables tighter.
pub(super) fn low(v: &View) -> Option<f64> {
    (v.size.1 <= 440.0).then_some(f64::from(v.size.1))
}
pub(super) fn today(a: &Answer) -> String {
    recent::today(&a.now)
}

/// Text in a CSS line box of 1.5 times its size, centred on `c`.
pub(super) fn mid(pen: &mut Pen, text: &str, x: f32, c: f32, align: Align, ink: Ink) {
    let lh = ink.0 * 1.5;
    pen.text(text, x, c - lh / 2.0 + base(lh, ink.0), align, ink);
}

/// Left and right edge of each column: fixed widths, and 0 for the one that takes what is left.
pub(super) fn grid(left: f32, right: f32, cols: &[f32], gap: f32) -> Vec<(f32, f32)> {
    let fixed = cols.iter().sum::<f32>() + gap * (cols.len().max(1) - 1) as f32;
    let flex = (right - left - fixed).max(0.0);
    let mut x = left;
    cols.iter()
        .map(|&w| {
            let w = if w == 0.0 { flex } else { w };
            let c = (x, x + w);
            x += w + gap;
            c
        })
        .collect()
}

/// Where `r` and `clip` overlap: what of a region can be pointed at.
pub(super) fn within(r: Rect, clip: Rect) -> Rect {
    let (x, y) = (r.x.max(clip.x), r.y.max(clip.y));
    Rect::new(x, y, (r.right().min(clip.right()) - x).max(0.0), (r.bottom().min(clip.bottom()) - y).max(0.0))
}

/// A verdict tag with its left edge at `x`, centred on `c`, at most `room` wide: a longer word ("キャリー限界", "Giant
/// Killer") steps down to `MICRO`, then its sides close in, then it is cut. A battle the app did not log only has its
/// outline.
#[allow(clippy::too_many_arguments)]
pub(super) fn tag(pen: &mut Pen, x: f32, c: f32, label: &str, tone: Tone, pad: f32, grey: bool, room: f32) -> Rect {
    let steps = [(NOTE, pad), (MICRO, pad), (MICRO, S1.min(pad))];
    let (size, pad) = steps.into_iter().find(|(size, pad)| pen.width(label, (*size, 600, INK)) + 2.0 * pad <= room).unwrap_or(steps[2]);
    let avail = (room - 2.0 * pad).max(0.0);
    let w = (pen.width(label, (size, 600, INK)) + 2.0 * pad).min(room);
    let r = Rect::new(x, c - LH_NOTE / 2.0, w, LH_NOTE);
    let fg = if grey {
        pen.item(Kind::Border { rect: r, radius: 4.0, color: hex(recent::NOLOG_LINE), width: 1.0 });
        NOLOG
    } else {
        let (bg, fg) = tone.colors();
        pen.fill(r.x, r.y, r.w, r.h, 4.0, hex(bg));
        hex(fg)
    };
    pen.ell(label, x + pad, r.y + base(LH_NOTE, size), avail, Align::Left, (size, 600, fg));
    r
}

/// Text with bold parts, in lines of at most `room`, `lh` apart from the baseline `y`. Returns the number of lines.
#[allow(clippy::too_many_arguments)]
pub(super) fn flow(pen: &mut Pen, runs: &[(String, bool)], x: f32, y: f32, room: f32, lh: f32, plain: Ink, bold: Ink) -> usize {
    lay(pen, &worded(runs), x, y, room, lh, plain, bold)
}

/// Runs in the window's language: the sentence they make is worded whole, then what was bold (its figures) is found
/// in it again and made bold.
pub(super) fn worded(runs: &[(String, bool)]) -> Vec<(String, bool)> {
    let whole = plain(runs);
    let said = crate::lang::t(&whole);
    if said == whole {
        return runs.to_vec();
    }
    let (mut out, mut rest) = (Vec::new(), said.as_ref());
    for (b, _) in runs.iter().filter(|r| r.1) {
        let b = crate::lang::t(b);
        let Some(at) = rest.find(b.as_ref()).filter(|_| !b.is_empty()) else { continue };
        out.push((rest[..at].to_string(), false));
        out.push((b.to_string(), true));
        rest = &rest[at + b.len()..];
    }
    out.push((rest.to_string(), false));
    out.retain(|r| !r.0.is_empty());
    out
}

/// `flow` of runs already worded.
#[allow(clippy::too_many_arguments)]
pub(super) fn lay(pen: &mut Pen, runs: &[(String, bool)], x: f32, y: f32, room: f32, lh: f32, plain: Ink, bold: Ink) -> usize {
    // pieces that stay whole, as `wrap` cuts them, each with its weight
    let mut pieces: Vec<(String, bool)> = Vec::new();
    for (text, b) in runs {
        for c in text.chars() {
            match pieces.last_mut().filter(|(last, lb)| *lb == *b && joins(last, c)) {
                Some(last) => last.0.push(c),
                None => pieces.push((c.into(), *b)),
            }
        }
    }
    // what runs on in one line and one weight is drawn as one text, so that the glyphs space themselves
    let (mut at, mut line, mut run, mut run_x, mut run_b) = (x, 0, String::new(), x, false);
    let flush = |pen: &mut Pen, run: &mut String, run_x: f32, b: bool, line: usize| {
        if !run.is_empty() {
            pen.put(run, run_x, y + lh * line as f32, Align::Left, if b { bold } else { plain });
            run.clear();
        }
    };
    for (p, b) in &pieces {
        let ink = if *b { bold } else { plain };
        let w = pen.wide(p, ink);
        let wraps = at > x && at + w > x + room;
        if wraps || *b != run_b {
            flush(pen, &mut run, run_x, run_b, line);
            if wraps {
                (at, line) = (x, line + 1);
            }
            (run_x, run_b) = (at, *b);
            if wraps && p == " " {
                continue;
            }
        }
        run.push_str(p);
        at += w;
    }
    flush(pen, &mut run, run_x, run_b, line);
    line + 1
}
/// The sentences under the charts: 24 apart, the figures in them bold.
pub(super) fn sentences(pen: &mut Pen, runs: &[(String, bool)], x: f32, y: f32, room: f32) -> usize {
    flow(pen, runs, x, y, room, LH, (TEXT, 400, SAY), (TEXT, 600, INK))
}
pub(super) fn plain(runs: &[(String, bool)]) -> String {
    runs.iter().map(|r| r.0.as_str()).collect()
}

/// A section's title (dotted underline: it has a tip), its note, and a link at the right that leaves `reserve` free
/// before it. `y` is the bottom of what is above; returns the top of its card.
pub(super) fn heading(pen: &mut Pen, y: f32, title: &str, tip: &'static str, note: &[(String, bool)], link: Option<(String, Hit)>, reserve: f32) -> f32 {
    let (top, line) = (y + S4, heading_line(y));
    let (x, right) = pen.edges();
    let tw = pen.width(title, (HEAD, 600, INK));
    pen.text(title, x, line, Align::Left, (HEAD, 600, INK));
    pen.item(Kind::Line { points: vec![(x, line + 6.0), (x + tw, line + 6.0)], width: 1.0, color: DEAD, dash: Some((1.0, 1.0)) });
    pen.tip(Rect::new(x, top, tw, LH), tip);
    let mut end = right - reserve;
    if let Some((text, hit)) = link {
        let ink = (TEXT, 600, INK);
        let w = pen.width(&text, ink);
        pen.text(&text, end, line, Align::Right, ink);
        pen.hit(Rect::new(end - w, top, w, LH), hit);
        end -= w + S2;
    }
    let (at, room) = (x + tw + S2, end - x - tw - S2);
    let (quiet, bold) = ((TEXT, 400, MUTE), (TEXT, 400, INK));
    let note = worded(note);
    let wide: f32 = note.iter().map(|(t, b)| pen.wide(t, if *b { bold } else { quiet })).sum();
    if wide <= room {
        lay(pen, &note, at, line, f32::INFINITY, 0.0, quiet, bold);
    } else if room > 0.0 {
        pen.cut(&plain(&note), at, line, room, Align::Left, quiet);
    }
    top + LH + S2
}

/// Whose battles the answer holds, as the switch between accounts says it: 全部账号, or one's server and name. None
/// with a single account, which needs no switch.
pub fn account_label(a: &Answer) -> Option<String> {
    if a.accounts.len() < 2 {
        return None;
    }
    let Some(one) = a.accounts.iter().find(|x| Some(x.id) == a.account) else { return Some(crate::lang::t("全部账号").into_owned()) };
    let server = crate::lang::t(recent::region_short(&one.region));
    Some(if server.is_empty() { one.name.clone() } else { format!("{server} · {}", one.name) })
}

/// How wide `account_switch` is with room enough.
pub(super) fn account_width(pen: &Pen, label: &str) -> f32 {
    pen.wide(&format!("{label} ▸"), (TEXT, 400, MUTE))
}

/// The switch between accounts from `x`, centred on `c`: a long name is cut, never the ▸ after it.
pub(super) fn account_switch(pen: &mut Pen, v: &View, label: &str, x: f32, c: f32, room: f32) {
    let on = v.hover == Some(Hit::Account);
    let ink = (TEXT, 400, if on { INK } else { MUTE });
    let room = room - pen.wide(" ▸", ink);
    let text = format!("{} ▸", ellipsis(pen.measure, label, room, Style::face(Font::Ui), ink.0, ink.1));
    let w = pen.wide(&text, ink);
    let r = Rect::new(x, c - LH / 2.0, w, LH);
    pen.put(&text, x, r.y + base(LH, TEXT), Align::Left, ink);
    if on {
        pen.fill(x, r.bottom() - 1.0, w, 1.0, 0.0, INK);
    }
    pen.hit(r, Hit::Account);
    pen.tip(r, "account");
}

/// Under the day list (or the history's title): still reading old replays, or the service stopped answering.
pub(super) fn notice(pen: &mut Pen, got: &Got, y: f32) -> f32 {
    let ((x, right), line) = (pen.edges(), y + S2 + base(LH, TEXT));
    let quiet = (TEXT, 400, MUTE);
    if got.down {
        // the link's own room makes this line 28 high, the words in its middle
        let line = line + 2.0;
        let text = recent::down_line(got.answer.now.get(11..16).unwrap_or("–"));
        let w = pen.width(&text, quiet);
        pen.text(&text, x, line, Align::Left, quiet);
        let link = (TEXT, 600, INK);
        let lw = pen.width(recent::RETRY, link);
        pen.styled(recent::RETRY, x + w + S3, line, Align::Left, link, TextStyle { underline: true, ..Default::default() });
        pen.tip(Rect::new(x, y + S2, w + lw + S3 + S2, 28.0), "down");
        pen.hit(Rect::new(x + w + S1, y + S2, lw + 2.0 * S2, 28.0), Hit::Reload);
        return y + S2 + 28.0;
    } else if let Some(import) = &got.answer.import {
        pen.spin(x, line);
        pen.ell(&recent::import_line(import), x + 21.0, line, right - (x + 21.0), Align::Left, quiet);
    } else if let (true, Some(s)) = (got.answer.syncing, got.answer.sync) {
        pen.spin(x, line);
        pen.text(&recent::sync_line(s), x + 21.0, line, Align::Left, quiet);
    } else {
        return y;
    }
    y + S2 + LH
}

/// Which kind of battle row: a column set has its widths and gaps.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Rows {
    Day,
    Pick,
    Hist,
}
pub(super) const SEG_TRACK_H: f32 = 34.0;
pub(super) const SEG_H: f32 = 28.0;
pub(super) const SEG_TRACK_PAD: f32 = 3.0;
const SEG_GAP: f32 = 2.0;
/// The sides of a segment, its label and its count, from the roomiest on.
const SEG_STEPS: [(f32, f32, f32); 5] = [(S3, TEXT, NOTE), (S2, TEXT, NOTE), (S2, NOTE, MICRO), (S2, MICRO, MICRO), (S1, MICRO, MICRO)];
pub(super) const SEG_TRACK: Color = Color::hex(0xe2e5e8, 1.0);
pub(super) const SEG_LABEL_OFF: Color = Color::hex(0x565c62, 1.0);

fn seg_metrics(pen: &Pen, segments: &[(recent::BattleMode, usize)], pad_x: f32, label_sz: f32, count_sz: f32) -> (Vec<f32>, f32) {
    let widths: Vec<f32> = segments
        .iter()
        .map(|(m, n)| {
            let lw = pen.width(m.label(), (label_sz, 600, INK));
            let cw = pen.width(&format!("{n} 场"), (count_sz, 400, NOLOG));
            2.0 * pad_x + lw + S1 + cw
        })
        .collect();
    let total = 2.0 * SEG_TRACK_PAD + widths.iter().sum::<f32>() + SEG_GAP * widths.len().saturating_sub(1) as f32;
    (widths, total)
}

/// Natural width of the segmented mode switch track in DIPs.
pub(super) fn mode_switch_width(pen: &Pen, segments: &[(recent::BattleMode, usize)]) -> f32 {
    let (pad_x, label, count) = SEG_STEPS[0];
    seg_metrics(pen, segments, pad_x, label, count).1
}

/// Segmented mode switch (approved mock variant B). Steps down in padding and size while wider than `max_w`
/// so labels never clip or ellipsize in tight widths or longer languages. Returns its bottom.
pub(super) fn mode_switch(
    pen: &mut Pen,
    segments: &[(recent::BattleMode, usize)],
    active: recent::BattleMode,
    v: &View,
    x: f32,
    top: f32,
    max_w: f32,
) -> f32 {
    let fits = |s: &(f32, f32, f32)| seg_metrics(pen, segments, s.0, s.1, s.2).1 <= max_w;
    let (pad_x, label_sz, count_sz) = SEG_STEPS.into_iter().find(fits).unwrap_or(SEG_STEPS[SEG_STEPS.len() - 1]);
    let (widths, total) = seg_metrics(pen, segments, pad_x, label_sz, count_sz);
    pen.fill(x, top, total, SEG_TRACK_H, RADIUS, SEG_TRACK);
    let mut rects = Vec::with_capacity(segments.len());
    let mut sx = x + SEG_TRACK_PAD;
    for &seg_w in &widths {
        rects.push(Rect::new(sx, top + SEG_TRACK_PAD, seg_w, SEG_H));
        sx += seg_w + SEG_GAP;
    }
    if let Some(active_idx) = segments.iter().position(|(m, _)| *m == active) {
        let pill = rects[active_idx];
        pen.fill(pill.x, pill.y, pill.w, pill.h, 6.0, WHITE);
        pen.item(Kind::Border { rect: pill, radius: 6.0, color: RULE, width: 1.0 });
    }
    for ((m, count), r) in segments.iter().copied().zip(rects) {
        let on = m == active;
        let hover = v.hover == Some(Hit::Mode(m));
        let label_ink = (label_sz, if on { 600 } else { 400 }, if on || hover { INK } else { SEG_LABEL_OFF });
        let count_ink = (count_sz, 400, NOLOG);
        // on the baseline of a heading beside it
        let line = r.y + base(SEG_H, HEAD);
        let lw = pen.width(m.label(), label_ink);
        pen.text(m.label(), r.x + pad_x, line, Align::Left, label_ink);
        pen.text(&format!("{count} 场"), r.x + pad_x + lw + S1, line, Align::Left, count_ink);
        pen.hit(r, Hit::Mode(m));
        pen.tip(r, "mode_switch");
    }
    top + SEG_TRACK_H
}

/// As wide as Inter's figures need (`Font::of`): in 16, 「21:44」 is 47, 「132 904」 66 and 「−97%」 45.
pub(super) fn row_grid(kind: Rows, cols: &[Col], w: f32) -> (&'static [f32], f32) {
    let (narrow, wide) = (narrowest(w), wide(w));
    if !cols.contains(&Col::Tag) {
        return match (narrow, wide) {
            (_, false) if cols.contains(&Col::Mistakes) => (&[50.0, 22.0, 0.0, 56.0, 74.0, 66.0], S2),
            (_, true) if cols.contains(&Col::Mistakes) => (&[52.0, 22.0, 0.0, 82.0, 82.0, 186.0], S2),
            (true, _) => (&[46.0, 20.0, 0.0, 52.0, 70.0], S2),
            (_, false) => (&[50.0, 22.0, 0.0, 56.0, 74.0], S2),
            (_, true) => (&[52.0, 22.0, 0.0, 82.0, 82.0], S2),
        };
    }
    let wo = cols.contains(&Col::Wo);
    match (kind, narrow, wide) {
        (Rows::Day, true, _) => (&[44.0, 18.0, 0.0, 84.0, 64.0, 44.0], S1),
        (Rows::Day, _, false) if wo => (&[52.0, 22.0, 0.0, 88.0, 66.0, 50.0, 50.0], S2),
        (Rows::Day, _, false) => (&[52.0, 22.0, 0.0, 88.0, 68.0, 50.0], S2),
        (Rows::Day, _, true) if wo => (&[56.0, 24.0, 0.0, 96.0, 80.0, 56.0, 78.0], S2),
        (Rows::Day, _, true) => (&[56.0, 24.0, 0.0, 96.0, 80.0, 56.0], S2),
        (Rows::Pick, true, _) => (&[44.0, 18.0, 0.0, 84.0, 64.0], S1),
        (Rows::Pick, _, false) => (&[52.0, 22.0, 0.0, 88.0, 68.0, 60.0], S2),
        (Rows::Pick, _, true) => (&[56.0, 24.0, 0.0, 96.0, 80.0, 64.0], S2),
        // the three chances are as wide as their heads and what sets them apart; 伤害 keeps `BAND` clear of them
        (Rows::Hist, true, _) => (&[46.0, 0.0, 84.0, 42.0, 36.0, 40.0], S1),
        (Rows::Hist, _, false) => (&[50.0, 0.0, 88.0, 48.0, 42.0, 46.0, 70.0], S1),
        (Rows::Hist, _, true) => (&[52.0, 22.0, 0.0, 88.0, 78.0, 74.0, 82.0, 70.0, 48.0], S1),
    }
}
/// Columns at the left are left-aligned, the figures right-aligned.
pub(super) fn left_col(c: Col) -> bool {
    matches!(c, Col::Time | Col::Result | Col::Ship | Col::Tag)
}
/// The history's three chances lie on a band that reaches this far past the last of them.
pub(super) const BAND: f32 = 6.0;
pub(super) const HEADS: Ink = (TEXT, 400, MUTE);
/// The left and right edge of that band.
pub(super) fn band(cols: &[Col], spans: &[(f32, f32)]) -> Option<(f32, f32)> {
    let at = |c| cols.iter().position(|x| *x == c).map(|i| spans[i]);
    Some((at(Col::Wo)?.0, at(Col::P5)?.1 + BAND))
}
/// A chance in the history under its head: how far its figures stand in from the column's right edge, so that two
/// digits are centred under a longer head, and where the line left of 5分钟胜率 goes, halfway to the column before.
pub(super) fn chance(pen: &Pen, col: Col, w: f32, span: (f32, f32), gap: f32, size: f32) -> (f32, f32) {
    // a head wider than its column ("Forecast") is drawn smaller to fit it: see `heads`
    let head = pen.width(recent::head(col, f64::from(w)), HEADS).min(span.1 - span.0);
    let inset = ((head - pen.width("00%", (size, 400, INK))) / 2.0).max(0.0).round();
    let widest = head.max(pen.width("100%", (size, 400, INK)) + inset);
    (inset, ((span.0 - gap + span.1 - widest) / 2.0).round())
}

/// One battle in `row` (whose left and right edges include the padding `pad`, and that the scrollbar): a click opens it
/// unless the app did not log it. A port notice can supply damage even if the full result and rank are missing.
#[allow(clippy::too_many_arguments)]
pub(super) fn battle_row(pen: &mut Pen, a: &Answer, b: &Brief, cols: &[Col], row: Rect, pad: f32, kind: Rows, v: &View, log_id: Option<&str>, waiting: bool, imported: bool) {
    let w = cq(v);
    let narrow = narrowest(w);
    let (widths, gap) = row_grid(kind, cols, w);
    let spans = grid(row.x + pad, row.right() - pad, widths, gap);
    let logged = log_id.is_some();
    let id = Id::of(log_id.unwrap_or(&b.id));
    let clan = !cols.contains(&Col::Tag) || b.mode == "clan";
    let bare = recent::is_bare(b, clan) || b.recovered;
    let openable = recent::openable_in(b, clan);
    let grey = !openable && !logged;
    let hit = Hit::Open(id);
    if logged || openable {
        if b.recovered {
            pen.fill(row.x, row.y, row.w, row.h, 0.0, RECOVERY);
        } else if v.hover == Some(hit) {
            pen.fill(row.x, row.y, row.w, row.h, 0.0, if v.prefs.neutral_dark() { HOVER } else { SOFT });
        }
        // the first hit wins: the scrollbar's, which comes later, keeps its strip
        let strip = if kind == Rows::Pick { 0.0 } else { BAR };
        pen.hit(Rect::new(row.x, row.y, row.w - strip, row.h), hit);
    }
    if v.stats.flash == Some(id) && v.fx.flash < 0.75 {
        pen.fill(row.x, row.y, row.w, row.h, 0.0, Color { a: 1.0 - anim::ease_at(&anim::PAGE_FADE, v.fx.flash - 0.15, 0.6), ..FLASH });
    }
    pen.hairline(row.x, row.y, row.w);
    let c = row.y + row.h / 2.0 + pen.hair / 2.0;
    let size = if narrow { TEXT } else { BODY };
    // every text of the row outside a badge stands on it
    let line = c - LH / 2.0 + base(LH, size);
    let paint = |c: Color| if grey { NOLOG } else { c };
    let (big, value, none, quiet) = ((size, 600, paint(INK)), (size, 400, paint(INK)), (size, 400, paint(MUTE)), (TEXT, 400, paint(MUTE)));
    let ship = recent::brief_ship_name(b, &a.ships, pen.zh);
    let result = hex(recent::result_color(b));
    let floor = if kind == Rows::Hist { pen.clip.y + 38.0 } else { NAV - 17.0 };
    let has_pre = cols.contains(&Col::Margin);
    let (mut tag_rect, mut mistakes_rect) = (None, None);
    for (col, &(x0, x1)) in cols.iter().zip(&spans) {
        if kind == Rows::Hist && waiting && matches!(col, Col::Wo | Col::Margin | Col::P5) {
            continue;
        }
        let set = (kind == Rows::Hist && has_pre && matches!(col, Col::Wo | Col::Margin | Col::P5)).then(|| chance(pen, *col, w, (x0, x1), gap, size));
        let x = if left_col(*col) { x0 } else { x1 - set.map_or(0.0, |s| s.0) };
        let align = if left_col(*col) { Align::Left } else { Align::Right };
        let text = if bare && (*col == Col::Rank || (*col == Col::Damage && !b.recovered)) { "–".to_string() } else { recent::cell(b, *col, &ship, narrow) };
        // 分房优劣 is a ±100 scale beside two chances: tinted as in the day's two rows, so it reads as one of its own
        // (user, 2026-12-15: "分房优劣」列上底色")
        if let (Col::Wo, Rows::Hist, Some((tail, far))) = (col, kind, recent::wind(b.wo)) {
            let (tw, hue) = (pen.width(&text, value), hex(if tail { recent::TAIL_WIND } else { recent::HEAD_WIND }));
            pen.fill(x - tw - 6.0, c - 12.0, tw + 12.0, 24.0, 4.0, Color { a: recent::WIND_TINT[far - 1], ..hue });
        }
        match col {
            Col::Time if kind == Rows::Hist && !cols.contains(&Col::Result) => pen.text(&text, x, line, align, (TEXT, 600, paint(result))),
            Col::Time => pen.text(&text, x, line, align, quiet),
            Col::Result => pen.text(&text, x, line, align, (size, 600, paint(result))),
            Col::Ship if b.recovered => {
                // Recovered battles have no verdict. Use that space for long ship names on narrow rows.
                let end = cols.iter().position(|c| *c == Col::Tag).map_or(x1, |i| spans[i].1);
                let label = "对局破损";
                let ink = (NOTE, 600, hex(0xffffff));
                let bw = pen.width(label, ink) + S3;
                let name = pen.ell(&text, x, line, (end - x - bw - S2).max(0.0), Align::Left, big);
                let left = x + name + S2;
                pen.fill(left, c - 10.0, bw, 20.0, 3.0, hex(0x925500));
                mid(pen, label, left + bw / 2.0, c, Align::Center, ink);
            }
            Col::Ship => {
                if let Some((badge, bg, fg)) = (!clan).then_some(b.room).flatten().and_then(recent::room_badge) {
                    let (bg, fg) = if grey { (0xeceef0, recent::NOLOG) } else { (bg, fg) };
                    let ink = (MICRO, 600, hex(fg));
                    let bw = pen.width(badge, ink) + S2;
                    if bw + S1 < x1 - x {
                        pen.fill(x, c - 10.0, bw, 20.0, 3.0, hex(bg));
                        mid(pen, badge, x + bw / 2.0, c, Align::Center, ink);
                        pen.ell(&text, x + bw + S1, line, (x1 - x - bw - S1).max(0.0), Align::Left, big);
                    } else {
                        pen.ell(&text, x, line, x1 - x, Align::Left, big);
                    }
                } else {
                    pen.ell(&text, x, line, x1 - x, Align::Left, big);
                }
            }
            Col::Tag if bare => {}
            Col::Tag => {
                tag_rect = Some(tag(pen, x, c, &text, recent::battle_tone(&b.v), if narrow { 5.0 } else { 8.0 }, grey, x1 - x0));
            }
            Col::Rank if !bare => {
                let n = format!(" {}", b.rank);
                pen.text(&n, x, line, Align::Right, value);
                pen.text("第", x - pen.width(&n, value), line, Align::Right, none);
            }
            Col::Mistakes => {
                let text = recent::mistakes_cell(b, f64::from(w));
                let ink = if b.mistakes.is_none() || text == recent::NO_MISTAKES { none } else { value };
                let tw = pen.ell(&text, x, line, x1 - x0, align, ink);
                mistakes_rect = Some(Rect::new(x - tw, row.y, tw, row.h));
            }
            Col::Open => {
                let text = if logged || openable { "打开 ›" } else { "没记录" };
                pen.text(text, x, line, align, if logged || openable { big } else { quiet });
            }
            _ => pen.text(&text, x, line, align, if text == "–" || text == "没记录" { none } else { value }),
        }
        if let (Col::P5, Some((_, at))) = (col, set) {
            pen.fill(at, c - LH / 2.0, pen.hair, LH, 0.0, RULE);
        }
    }
    let mut tip = recent::battle_tip_for(b, &ship, clan);
    if b.recovered {
        tip.note = Some(recent::RECOVERY_NOTE);
    } else if logged {
        tip.note = imported.then_some(recent::IMPORTED_NOTE);
    }
    pen.say(row, "row", Words::Table(tip, false), true, floor);
    // after "row" so hovering the verdict tag picks its own reason tip
    if let Some(t) = tag_rect {
        pen.say(t, "reason", Words::Text(recent::reason_tip(b)), true, floor);
    }
    // the same; a battle whose results are not in yet has only the row's
    if let Some(r) = mistakes_rect.filter(|_| !bare) {
        pen.say(r, "mistakes", Words::Text(recent::mistakes_tip(b)), true, floor);
    }
    // after "row" so hovering the badge picks its own tip
    if kind == Rows::Hist
        && waiting
        && let Some((x0, x1)) = band(cols, &spans)
    {
        let ink = (NOTE, 600, MUTE);
        let mw = pen.width("待补", ink) + S3;
        let r = Rect::new((x0 + x1 - mw) / 2.0, c - 10.0, mw, 20.0);
        pen.fill(r.x, r.y, r.w, r.h, 4.0, MARK);
        mid(pen, "待补", (x0 + x1) / 2.0, c, Align::Center, ink);
        pen.tip(r, "hist_waiting");
    }
}

/// The column heads of a battle table, on the page's edges as the rows are: the scrollbar lies in the right inset.
pub(super) fn battle_heads(pen: &mut Pen, cols: &[Col], kind: Rows, top: f32, v: &View) {
    let w = cq(v);
    let (left, right) = pen.edges();
    let (widths, gap) = row_grid(kind, cols, w);
    let spans = grid(left, right, widths, gap);
    let line = top + base(32.0, TEXT);
    let has_pre = cols.contains(&Col::Margin);
    let ink = HEADS;
    for (col, &(x0, x1)) in cols.iter().zip(&spans) {
        let text = recent::head(*col, f64::from(w));
        let x = if left_col(*col) { x0 } else { x1 };
        if left_col(*col) {
            pen.text(text, x, line, Align::Left, ink);
        } else {
            // a figure's head stays in its column ("Forecast" over a narrow 预判): smaller, down to `MICRO`, then cut
            let room = x1 - x0;
            let size = [TEXT, NOTE, MICRO].into_iter().find(|s| pen.width(text, (*s, ink.1, ink.2)) <= room).unwrap_or(MICRO);
            pen.ell(text, x, line, room, Align::Right, (size, ink.1, ink.2));
        }
        if kind == Rows::Hist && has_pre && *col == Col::P5 {
            let size = if narrowest(w) { TEXT } else { BODY };
            let at = chance(pen, *col, w, (x0, x1), gap, size).1;
            pen.fill(at, top + S1, pen.hair, LH, 0.0, RULE);
        }
        if let Some(t) = recent::head_tip(*col, kind == Rows::Hist) {
            let tw = pen.width(text, ink);
            let r = if left_col(*col) { Rect::new(x0, top + S1, tw, LH) } else { Rect::new(x1 - tw, top + S1, tw, LH) };
            pen.say(r, "head", Words::Text(t.into()), false, 0.0);
        }
    }
}

/// A grey strip across a table that says what changes below it.
pub(super) fn divider(pen: &mut Pen, left: f32, right: f32, y: f32, text: &str) {
    pen.fill(left, y, right - left, LH, 0.0, SOFT);
    pen.hairline(left, y, right - left);
    pen.text(text, (left + right) / 2.0, y + base(LH, TEXT), Align::Center, (TEXT, 400, MUTE));
}

#[cfg(test)]
mod tests {
    use super::super::shots::Approx;
    use super::super::tests::Flat;
    use super::*;

    /// All 31 battle verdict keys from `crate::recent::verdicts::BATTLE`.
    const BATTLE_KEYS: [&str; 31] = [
        "miracle",
        "turned",
        "hard_carry",
        "underdog_carry",
        "carry",
        "sudden_win",
        "steamroll",
        "underdog_feast",
        "top_bully",
        "feast",
        "carried",
        "easy",
        "win",
        "thrown",
        "underdog_tried",
        "tried",
        "top_fail",
        "instant",
        "sudden",
        "blame",
        "steamrolled",
        "collapse",
        "underdog_jail",
        "fed_rigged",
        "fed",
        "rigged",
        "dmg_loss",
        "helpless",
        "close",
        "loss",
        "draw",
    ];

    struct ResetLang;
    impl Drop for ResetLang {
        fn drop(&mut self) {
            crate::lang::set(Lang::Zh);
        }
    }

    #[test]
    fn english_battle_verdict_tags_fit_without_truncation() {
        let _reset = ResetLang;
        let answer = Answer::default();
        let measures: [(&str, &dyn TextMeasure); 2] = [("Approx", &Approx), ("Flat", &Flat)];

        for (mname, measure) in measures {
            for w in [720.0, 840.0, 1100.0] {
                let v = View { size: (w, PAGE_H), scale: 1.0, prefs: Prefs { lang: Lang::En, ..Default::default() }, ..Default::default() };
                let cw = cq(&v);
                let cases = [
                    ("Day(wo)", Rows::Day, recent::battle_cols(f64::from(cw), true)),
                    ("Day", Rows::Day, recent::battle_cols(f64::from(cw), false)),
                    ("Hist", Rows::Hist, recent::hist_cols(f64::from(cw))),
                    ("Pick", Rows::Pick, recent::picked_cols(f64::from(cw))),
                ];

                for (cname, kind, cols) in &cases {
                    for &key in &BATTLE_KEYS {
                        let zh = recent::battle_label(key);
                        assert_ne!(zh, key, "unknown battle verdict key {key}");

                        let mut pen = Pen::new(&v, measure);
                        let expected = crate::lang::t(zh).into_owned();
                        assert!(!expected.chars().any(|c| c >= '\u{2e80}'), "untranslated verdict {key}: {expected}");

                        let row = Rect::new(pen.pane.0, 100.0, pen.pane.1 - pen.pane.0, 36.0);
                        let brief = Brief {
                            id: "20261226_120000".into(),
                            ship: "1".into(),
                            t: "12:00".into(),
                            win: u8::from(matches!(recent::battle_tone(key), Tone::StrongWin | Tone::Win)),
                            damage: 98_765.0,
                            rank: 3,
                            wo: Some(0.45),
                            margin: Some(0.52),
                            p5: Some(0.55),
                            v: key.into(),
                            ..Default::default()
                        };
                        battle_row(&mut pen, &answer, &brief, cols, row, INSET, *kind, &v, Some(&brief.id), false, false);

                        let drawn: Vec<&str> = pen
                            .items
                            .iter()
                            .filter_map(|item| match &item.kind {
                                Kind::Text { text, .. } => Some(text.as_str()),
                                _ => None,
                            })
                            .collect();
                        assert!(
                            drawn.iter().any(|&text| text == expected),
                            "{mname} w={w} {cname} key={key}: expected untruncated tag {expected:?}, got {drawn:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn ship_column_keeps_readable_width_at_720_and_1100() {
        for (w, min_ship) in [(720.0, 140.0), (1100.0, 240.0)] {
            let v = View { size: (w, PAGE_H), scale: 1.0, ..Default::default() };
            let cw = cq(&v);
            let pen = Pen::new(&v, &Approx);
            let cases = [
                ("Day(wo)", Rows::Day, recent::battle_cols(f64::from(cw), true)),
                ("Day", Rows::Day, recent::battle_cols(f64::from(cw), false)),
                ("Hist", Rows::Hist, recent::hist_cols(f64::from(cw))),
                ("Pick", Rows::Pick, recent::picked_cols(f64::from(cw))),
            ];
            let (left, right) = pen.edges();
            for (cname, kind, cols) in cases {
                let (widths, gap) = row_grid(kind, &cols, cw);
                let spans = grid(left, right, widths, gap);
                let ship_idx = cols.iter().position(|&c| c == Col::Ship).unwrap();
                let ship_w = spans[ship_idx].1 - spans[ship_idx].0;
                assert!(ship_w >= min_ship, "w={w} {cname}: Col::Ship width {ship_w:.1} < {min_ship}");
            }
        }
    }
}
