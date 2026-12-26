//! The two links at the foot of the left column, 更新日志 (its window: `update::past`) and 致舰长, and the author's letter
//! and it is built in). In Simplified Chinese only, so offered to the two Chinese windows only.
use super::update::modal_fx;
use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const LETTER: &str = include_str!("../../assets/letter.txt");
const W: f32 = 704.0;

const BODY_COLOR: Color = Color::hex(0x2c333a, 1.0);
const QUOTE_BG: Color = Color::hex(0xf3f7f5, 1.0);
const BULLET_DOT: Color = Color::hex(0x11603f, 0.72);
const DIVIDER_MARK: Color = Color::hex(0x11603f, 0.45);

const TITLE_INK: Ink = (22.0, 700, INK);
const TITLE_H: f32 = 32.0;
const HEAD_INK: Ink = (17.5, 700, INK);
const HEAD_H: f32 = 26.0;
const HEAD_IN: f32 = 11.0;

const BODY_INK: Ink = (15.5, 400, BODY_COLOR);
const STRONG_INK: Ink = (15.5, 700, INK);
const BODY_H: f32 = 27.0;

const QUOTE_INK: Ink = (16.0, 600, INK);
const QUOTE_STRONG: Ink = (16.0, 700, INK);
const QUOTE_H: f32 = 27.0;
const QUOTE_PAD_Y: f32 = 14.0;
const QUOTE_PAD_L: f32 = 18.0;
const QUOTE_PAD_R: f32 = 16.0;

const BULLET_IN: f32 = 18.0;
const SIGN_INK: Ink = (15.0, 500, MUTE);
const SIGN_H: f32 = 26.0;

const CONTENT_TOP: f32 = 16.0;
const CONTENT_BOTTOM: f32 = 24.0;
const DIVIDER_H: f32 = 16.0;

type Line = Vec<(String, bool)>;

struct Doc {
    title: &'static str,
    blocks: Vec<RawBlock>,
}

enum RawBlock {
    Heading(&'static str),
    Divider,
    Quote(Vec<&'static str>),
    Bullet(&'static str),
    Sign(&'static str),
    Paragraph(&'static str),
}

enum LaidBlock {
    Heading(Vec<String>),
    Divider,
    Quote { lines: Vec<Line>, height: f32 },
    Bullet(Vec<Line>),
    Sign(Vec<String>),
    Paragraph(Vec<Line>),
}

struct Laid {
    blocks: Vec<LaidBlock>,
    height: f32,
    width: f32,
}

static DOC: LazyLock<Doc> = LazyLock::new(|| parse(LETTER));

fn parse(letter: &'static str) -> Doc {
    let mut title = "";
    let mut blocks = Vec::new();
    let raw: Vec<&'static str> = letter.lines().map(|l| l.trim_end_matches('\r')).collect();
    let mut i = 0;
    while i < raw.len() {
        let line = raw[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some(t) = line.strip_prefix("# ") {
            title = t;
            i += 1;
        } else if let Some(h) = line.strip_prefix("## ") {
            blocks.push(RawBlock::Heading(h));
            i += 1;
        } else if line == "---" {
            blocks.push(RawBlock::Divider);
            i += 1;
        } else if line.starts_with("> ") {
            let mut lines = Vec::new();
            while i < raw.len() {
                if let Some(rest) = raw[i].strip_prefix("> ") {
                    lines.push(rest);
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(RawBlock::Quote(lines));
        } else if let Some(b) = line.strip_prefix("- ") {
            blocks.push(RawBlock::Bullet(b));
            i += 1;
        } else if line.starts_with("——") {
            blocks.push(RawBlock::Sign(line));
            i += 1;
        } else {
            blocks.push(RawBlock::Paragraph(line));
            i += 1;
        }
    }
    Doc { title, blocks }
}

/// Splits `text` on `**...**` spans into `(slice, bold)`. Unclosed `**` is kept plain.
fn spans(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("**") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("**") else {
            break;
        };
        if start > 0 {
            out.push((&rest[..start], false));
        }
        if end > 0 {
            out.push((&after[..end], true));
        }
        rest = &after[end + 2..];
    }
    if !rest.is_empty() || out.is_empty() {
        out.push((rest, false));
    }
    out
}

/// Wraps `text` with inline `**bold**` into lines fitting `room`. Measured with `bold_ink` so bold spans never run over.
fn wrap_spans(pen: &Pen, text: &str, room: f32, bold_ink: Ink) -> Vec<Line> {
    let parts = spans(text);
    let whole: String = parts.iter().map(|p| p.0).collect();
    let bolds: Vec<bool> = parts.iter().flat_map(|&(s, b)| std::iter::repeat_n(b, s.len())).collect();
    let mut at = 0;
    wrap(&whole, room.max(16.0), &|s| pen.wide(s, bold_ink))
        .into_iter()
        .map(|line| {
            let Some(skip) = whole[at..].find(line.as_str()).filter(|&s| whole[at..at + s].bytes().all(|b| b == b' ')) else {
                return vec![(line, false)];
            };
            at += skip;
            let end = at + line.len();
            let mut out = Vec::new();
            while at < end {
                let b = bolds[at];
                let next = (at..end).find(|&k| bolds[k] != b).unwrap_or(end);
                out.push((whole[at..next].to_string(), b));
                at = next;
            }
            out
        })
        .collect()
}

fn gap_between(prev: Option<&LaidBlock>, cur: &LaidBlock) -> f32 {
    let Some(prev) = prev else { return 0.0 };
    match (prev, cur) {
        (_, LaidBlock::Heading(_)) => 30.0,
        (LaidBlock::Heading(_), _) => 12.0,
        (_, LaidBlock::Divider) | (LaidBlock::Divider, _) => 20.0,
        (LaidBlock::Bullet(_), LaidBlock::Bullet(_)) => 8.0,
        (_, LaidBlock::Quote { .. }) | (LaidBlock::Quote { .. }, _) => 18.0,
        (_, LaidBlock::Sign(_)) => 20.0,
        _ => 13.0,
    }
}

fn block_height(block: &LaidBlock) -> f32 {
    match block {
        LaidBlock::Heading(lines) => lines.len().max(1) as f32 * HEAD_H,
        LaidBlock::Divider => DIVIDER_H,
        LaidBlock::Quote { height, .. } => *height,
        LaidBlock::Bullet(lines) | LaidBlock::Paragraph(lines) => lines.len().max(1) as f32 * BODY_H,
        LaidBlock::Sign(lines) => lines.len().max(1) as f32 * SIGN_H,
    }
}

/// The letter laid out in `room`, kept from the frames before: in the last two widths, as narrow windows may ask for
/// the one with the scroll bar and the one without.
fn laid(pen: &Pen, room: f32) -> Rc<Laid> {
    thread_local! {
        static KEPT: RefCell<VecDeque<(u32, Rc<Laid>)>> = const { RefCell::new(VecDeque::new()) };
    }
    let room = room.max(64.0);
    if let Some(hit) = KEPT.with_borrow(|k| k.iter().find(|k| k.0 == room.to_bits()).map(|k| k.1.clone())) {
        return hit;
    }
    let mut blocks = Vec::with_capacity(DOC.blocks.len());
    for raw in &DOC.blocks {
        blocks.push(match raw {
            RawBlock::Heading(h) => LaidBlock::Heading(wrap(h, (room - HEAD_IN).max(16.0), &|s| pen.wide(s, HEAD_INK))),
            RawBlock::Divider => LaidBlock::Divider,
            RawBlock::Quote(raw_lines) => {
                let wrap_w = (room - QUOTE_PAD_L - QUOTE_PAD_R).max(16.0);
                let mut lines = Vec::new();
                for l in raw_lines {
                    lines.extend(wrap_spans(pen, l, wrap_w, QUOTE_STRONG));
                }
                let height = lines.len().max(1) as f32 * QUOTE_H + 2.0 * QUOTE_PAD_Y;
                LaidBlock::Quote { lines, height }
            }
            RawBlock::Bullet(b) => LaidBlock::Bullet(wrap_spans(pen, b, (room - BULLET_IN).max(16.0), STRONG_INK)),
            RawBlock::Sign(s) => LaidBlock::Sign(wrap(s, room, &|s| pen.wide(s, SIGN_INK))),
            RawBlock::Paragraph(p) => LaidBlock::Paragraph(wrap_spans(pen, p, room, STRONG_INK)),
        });
    }
    let mut height = CONTENT_TOP + CONTENT_BOTTOM;
    for (i, block) in blocks.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| blocks.get(p));
        height += gap_between(prev, block) + block_height(block);
    }
    let built = Rc::new(Laid { blocks, height, width: room });
    KEPT.with_borrow_mut(|k| {
        k.push_back((room.to_bits(), built.clone()));
        if k.len() > 2 {
            k.pop_front();
        }
    });
    built
}

fn draw_lines(pen: &mut Pen, lines: &[Line], x: f32, mut y: f32, line_h: f32, plain: Ink, bold: Ink) -> f32 {
    for line in lines {
        let mut cx = x;
        for (text, is_bold) in line {
            let ink = if *is_bold { bold } else { plain };
            pen.put(text, cx, y + base(line_h, ink.0), Align::Left, ink);
            cx += pen.wide(text, ink);
        }
        y += line_h;
    }
    y
}

/// The links at the foot of the left column, from the top: the letter only where it can be read.
fn links() -> &'static [(&'static str, Foot)] {
    let all = &[("更新日志 ›", Foot::Log), ("致舰长 ›", Foot::Letter)];
    if matches!(crate::lang::now(), Lang::Zh | Lang::Tw) { all } else { &all[..1] }
}
/// The height of a link's row: the clock's.
pub(super) const ROW: f32 = 27.0;

/// The room they take, all as wide as the widest.
pub(super) fn foot_size(pen: &Pen) -> (f32, f32) {
    let wide = links().iter().map(|l| pen.width(l.0, (14.0, 400, WHITE))).fold(0.0, f32::max);
    (wide, ROW * links().len() as f32)
}

/// The links with their right edge at `right` and their lowest at `bottom`, where the clock stands during a battle
/// (`row` then).
/// Words alone (user, 2026-12-24: "左下角的两个按钮背景去掉,改成原来的字").
pub(super) fn foot(pen: &mut Pen, v: &View, right: f32, bottom: f32) {
    let (w, h) = foot_size(pen);
    let mut y = bottom - h;
    for &to in links() {
        link(pen, v, to, right, Align::Right, Rect::new(right - w - 8.0, y, w + 16.0, ROW));
        y += ROW;
    }
}

/// The links side by side from `x`, in the row at `y` over the map, while the clock has their place under it.
pub(super) fn row(pen: &mut Pen, v: &View, mut x: f32, y: f32) {
    for &to in links() {
        let w = pen.width(to.0, (14.0, 400, WHITE));
        link(pen, v, to, x, Align::Left, Rect::new(x - 8.0, y, w + 16.0, ROW));
        x += w + 16.0;
    }
}

fn link(pen: &mut Pen, v: &View, (text, which): (&'static str, Foot), x: f32, align: Align, area: Rect) {
    let hit = Hit::Foot(which);
    let color = Color { a: if v.hover == Some(hit) { 1.0 } else { 0.72 }, ..WHITE };
    pen.text(text, x, area.y + base(ROW, 18.0), align, (14.0, 400, color));
    pen.hit(area, hit);
}

/// The letter over whatever page is on show, scrolling when the window is too low for it.
pub(super) fn window(pen: &mut Pen, v: &View) {
    if v.foot != Some(Foot::Letter) {
        return;
    }
    pen.cover();
    pen.section("letter");
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });

    let outer_y = if h < 480.0 { 8.0 } else { 18.0 };
    let card_w = W.min((w - 16.0).max(320.0));
    let pad_x = if card_w >= 540.0 { 36.0 } else { 20.0 };
    let head_top = if h < 480.0 { 16.0 } else { 22.0 };
    let head_bot = if h < 480.0 { 12.0 } else { 14.0 };
    let foot_pad = if h < 480.0 { 12.0 } else { 16.0 };
    let header_h = head_top + TITLE_H + head_bot;
    let footer_h = foot_pad + 36.0 + foot_pad;

    let inner = card_w - 2.0 * pad_x;
    let area_w = card_w - pad_x - 10.0;
    let room = (h - 2.0 * outer_y - header_h - footer_h).max(0.0);

    let mut doc = laid(pen, inner);
    if doc.height > room {
        // Keep text clear of the scrollbar track while preserving symmetric padding on wide cards.
        let scrolled_w = inner.min(area_w - BAR - 8.0);
        if scrolled_w < inner {
            doc = laid(pen, scrolled_w);
        }
    }
    let content = doc.height;
    let shown = content.min(room);
    let card_h = header_h + shown + footer_h;
    let (left, top) = ((w - card_w) / 2.0, ((h - card_h) / 2.0).max(outer_y));
    let (x, right) = (left + pad_x, left + card_w - pad_x);

    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + card_w / 2.0, top + card_h / 2.0), card_a, |pen| {
        pen.fill(left, top, card_w, card_h, 12.0, WHITE);
        pen.put(DOC.title, x, top + head_top + base(TITLE_H, TITLE_INK.0), Align::Left, TITLE_INK);
        pen.hairline(left, top + header_h, card_w);

        let area = Rect::new(x, top + header_h, area_w, shown);
        let mut scroll = v.log;
        pen.log = Bar::new(area, content, &mut scroll);

        let whole = pen.clip;
        pen.item(Kind::PushClip { rect: area, radius: 0.0 });
        pen.clip = parts::within(area, whole);
        let mut y = area.y + CONTENT_TOP - scroll.offset();
        for (i, block) in doc.blocks.iter().enumerate() {
            let prev = i.checked_sub(1).and_then(|p| doc.blocks.get(p));
            y += gap_between(prev, block);
            match block {
                LaidBlock::Heading(lines) => {
                    let bar_h = (lines.len().max(1) as f32 * HEAD_H - 9.0).max(17.0);
                    pen.fill(x, y + 4.5, 3.0, bar_h, 1.5, US);
                    for line in lines {
                        pen.put(line, x + HEAD_IN, y + base(HEAD_H, HEAD_INK.0), Align::Left, HEAD_INK);
                        y += HEAD_H;
                    }
                }
                LaidBlock::Divider => {
                    let mid = y + DIVIDER_H / 2.0;
                    pen.hairline(x, mid, doc.width);
                    pen.fill(x + (doc.width - 36.0) / 2.0, mid - 0.5, 36.0, 2.0, 1.0, DIVIDER_MARK);
                    y += DIVIDER_H;
                }
                LaidBlock::Quote { lines, height } => {
                    let rect = Rect::new(x, y, doc.width, *height);
                    pen.item(Kind::PushClip { rect, radius: 8.0 });
                    pen.fill(x, y, doc.width, *height, 8.0, QUOTE_BG);
                    pen.fill(x, y, 4.0, *height, 0.0, US);
                    pen.item(Kind::PopClip);
                    draw_lines(pen, lines, x + QUOTE_PAD_L, y + QUOTE_PAD_Y, QUOTE_H, QUOTE_INK, QUOTE_STRONG);
                    y += *height;
                }
                LaidBlock::Bullet(lines) => {
                    pen.fill(x + 3.0, y + (BODY_H - 5.0) / 2.0, 5.0, 5.0, 2.5, BULLET_DOT);
                    y = draw_lines(pen, lines, x + BULLET_IN, y, BODY_H, BODY_INK, STRONG_INK);
                }
                LaidBlock::Sign(lines) => {
                    for line in lines {
                        pen.put(line, x + doc.width, y + base(SIGN_H, SIGN_INK.0), Align::Right, SIGN_INK);
                        y += SIGN_H;
                    }
                }
                LaidBlock::Paragraph(lines) => {
                    y = draw_lines(pen, lines, x, y, BODY_H, BODY_INK, STRONG_INK);
                }
            }
        }
        pen.item(Kind::PopClip);
        pen.clip = whole;

        if let Some(bar) = pen.log {
            pen.bar(&bar, &scroll, Hit::LogBar, parts::THUMB);
        }

        pen.hairline(left, area.bottom(), card_w);
        let (row, ink) = (area.bottom() + foot_pad, (15.0, 600, WHITE));
        let wide = pen.width("关闭", ink) + 36.0;
        let rect = Rect::new(right - wide, row, wide, 36.0);
        pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(Hit::FootClose) { EVEN } else { INK } });
        pen.next();
        pen.text("关闭", right - wide / 2.0, row + 7.0 + base(22.0, 15.0), Align::Center, ink);
        pen.hit(rect, Hit::FootClose);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The letter is edited as a text file: what the window cannot draw would show as its raw marks.
    #[test]
    fn the_letter_reads_whole_with_its_parts_in_order() {
        assert_eq!(DOC.title, "写给各位舰长的一封信");
        let heads: Vec<&str> = DOC
            .blocks
            .iter()
            .filter_map(|b| match b {
                RawBlock::Heading(h) => Some(*h),
                _ => None,
            })
            .collect();
        assert!(heads.len() == 3 && heads.iter().zip(["一、", "二、", "三、"]).all(|(h, n)| h.starts_with(n)), "{heads:?}");
        assert!(DOC.blocks.iter().any(|b| matches!(b, RawBlock::Divider)));
        assert!(matches!(DOC.blocks.last(), Some(RawBlock::Sign(s)) if *s == "——《海猴通鉴》开发者"));
        // Every ** marker must be balanced, non-empty, and never leak raw ** into rendered spans.
        for line in LETTER.lines().filter(|l| l.contains("**")) {
            let count = line.matches("**").count();
            assert!(count >= 2 && count % 2 == 0, "unbalanced bold in: {line}");
            let parsed = spans(line);
            assert!(parsed.iter().all(|(s, _)| !s.contains("**") && !s.is_empty()), "raw marker in: {parsed:?}");
        }
    }

    #[test]
    fn inline_spans_preserve_text_and_bold_runs() {
        assert_eq!(spans("普通文字"), vec![("普通文字", false)]);
        assert_eq!(spans("**整句加粗**"), vec![("整句加粗", true)]);
        assert_eq!(
            spans("前一种局，**最早从什么时候就该回头了？**后一种局，**还能赢吗？**"),
            vec![
                ("前一种局，", false),
                ("最早从什么时候就该回头了？", true),
                ("后一种局，", false),
                ("还能赢吗？", true),
            ]
        );
    }

    #[test]
    fn letter_scroll_bounds_and_dpi_layout_are_clean() {
        for (size, scale) in [((1060.0, PAGE_H), 1.0), ((1060.0, PAGE_H), 1.5), (crate::app::MIN, 1.0)] {
            let mut log = Scroll::default();
            log.fit(0.0, 1e6);
            log.jump(1e5);
            let v = View { size, scale, foot: Some(Foot::Letter), log, ..Default::default() };
            let p = super::super::page(&Model::default(), &Lists::default(), &v, &super::super::shots::Approx);
            let bar = p.log.expect("letter overflows and scrolls");
            let sig = p.scene.items.iter().find_map(|i| match &i.kind {
                Kind::Text { text, y, align, .. } if text == "——《海猴通鉴》开发者" => Some((*y, *align)),
                _ => None,
            });
            let (sy, align) = sig.expect("signature rendered");
            assert_eq!(align, Align::Right);
            assert!(sy > bar.area.y && sy + SIGN_H * 0.5 < bar.area.bottom(), "sig y={sy} outside {:?}", bar.area);
        }
    }
}
