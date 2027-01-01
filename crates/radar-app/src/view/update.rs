//! The window about a newer release, over whatever page is on show: Argus-style release log before updating, on the
//! first start after an update, and to look back at from the left column; then the download; then why it failed.
use super::*;
use crate::changelog::{self, Entry, Kind as LogKind, Mark};
use crate::lang;
use std::cell::RefCell;
use std::rc::Rc;

const W: f32 = 420.0;
const CARD_W: f32 = 600.0;
const PAD: f32 = S6;
/// A window's title with the gap under it, and its answers.
const HEADED: f32 = LH + S3;
const BUTTON: f32 = 36.0;
/// After a failed update, in 设置 and here: the newest exe over a mirror (`Hit::Manual`).
pub(super) const MANUAL: &str = "从加速站下载新版";

const GREEN_FG: Color = Color::hex(0x1a7f37, 1.0);
const GREEN_BG: Color = Color::hex(0xe6f4ea, 1.0);
const AMBER_FG: Color = Color::hex(0x9a5b00, 1.0);
const AMBER_BG: Color = Color::hex(0xfbf0e0, 1.0);
const BLUE_FG: Color = Color::hex(0x0a64c8, 1.0);
const BLUE_BG: Color = Color::hex(0xe8f0fb, 1.0);
const BLUE_LINE: Color = Color::hex(0x9cc3ee, 1.0);
const RED_BG: Color = Color::hex(0xfbe9ea, 1.0);

const GROUP_ORDER: [LogKind; 4] = [LogKind::Heed, LogKind::New, LogKind::Better, LogKind::Fix];

/// The notes built into this exe, the newest first.
pub(crate) static OWN_LOG: LazyLock<Vec<Entry>> = LazyLock::new(|| changelog::parse(changelog::OWN));

/// Releases shown in the after-update window: after `prev` up to `running`, or just `running` when `prev` is unknown.
pub(crate) fn news_entries(prev: &str, running: &str) -> Vec<&'static Entry> {
    if prev.is_empty() {
        let ver = running.trim_start_matches('v');
        OWN_LOG.iter().filter(|e| e.version == ver).collect()
    } else {
        changelog::between(&OWN_LOG, prev, running)
    }
}

/// Releases shown in the before-update window, falling back to plain `notes` when `log()` is empty.
pub(crate) fn before_entries(r: &crate::update::Release, running: &str) -> Vec<Entry> {
    let entries = r.log(running);
    if entries.is_empty() && !r.notes.is_empty() { vec![changelog::plain(&r.version, &r.notes)] } else { entries }
}

fn kind_colors(kind: LogKind) -> (Color, Color) {
    match kind {
        LogKind::New => (GREEN_FG, GREEN_BG),
        LogKind::Better => (AMBER_FG, AMBER_BG),
        LogKind::Fix => (BLUE_FG, BLUE_BG),
        LogKind::Heed => (THEM, RED_BG),
    }
}

fn chip_width(pen: &Pen, kind: LogKind, count: usize) -> f32 {
    let name_w = pen.width(kind.name(), (NOTE, 600, INK));
    let num_w = pen.wide(&count.to_string(), (NOTE, 400, MUTE));
    S2 + 6.0 + S1 + name_w + S1 + num_w + S2
}

fn draw_chip(pen: &mut Pen, x: f32, y: f32, kind: LogKind, count: usize) -> f32 {
    let (fg, bg) = kind_colors(kind);
    let w = chip_width(pen, kind, count);
    pen.fill(x, y, w, LH, LH / 2.0, bg);
    pen.fill(x + S2, y + (LH - 6.0) / 2.0, 6.0, 6.0, 3.0, fg);
    let base_y = y + base(LH, NOTE);
    let nx = x + S2 + 6.0 + S1;
    pen.text(kind.name(), nx, base_y, Align::Left, (NOTE, 600, fg));
    let nw = pen.width(kind.name(), (NOTE, 600, fg));
    pen.put(&count.to_string(), nx + nw + S1, base_y, Align::Left, (NOTE, 400, MUTE));
    w
}

/// The lines of a note as drawn: each its pieces and how they are marked.
type Laid = Vec<Vec<(String, Mark)>>;

/// A note laid out: its lines, the lines of each point under it, its picture (number, drawn size) and its height.
struct LaidItem {
    text: Laid,
    subs: Vec<Laid>,
    picture: Option<(u8, f32, f32)>,
    height: f32,
}

struct MeasuredRelease {
    groups: Vec<(LogKind, Vec<LaidItem>)>,
    height: f32,
}

const LINE_H: f32 = LH;
/// A release's line in the list, its version as far in as what is under it: clear of the fold mark.
const HEADER: f32 = 40.0;
const CHEVRON: f32 = 16.0;
const RELEASE_IN: f32 = S3 + CHEVRON + S2;
/// A note's text this far right of its dot, and that of the points under it right of the note's.
const SUB_IN: f32 = S4;

/// A note's pieces: the lead (up to its colon) bold, the marks of `changelog::runs` kept.
fn pieces(s: &str) -> Vec<(&str, Mark)> {
    let (lead, rest) = changelog::split(s);
    changelog::runs(lead).into_iter().map(|(s, m)| (s, if m == Mark::Plain { Mark::Bold } else { m })).chain(changelog::runs(rest)).collect()
}

/// `pieces` in lines of at most `room`, each piece keeping its mark. Measured bold throughout, so a line never runs
/// over for being bolder than measured.
fn lay(pen: &Pen, pieces: &[(&str, Mark)], room: f32) -> Laid {
    lay_by(pieces, room, &|s| pen.wide(s, (TEXT, 600, INK)))
}

fn lay_by(pieces: &[(&str, Mark)], room: f32, width: &dyn Fn(&str) -> f32) -> Laid {
    let whole: String = pieces.iter().map(|p| p.0).collect();
    let marks: Vec<Mark> = pieces.iter().flat_map(|&(s, m)| std::iter::repeat_n(m, s.len())).collect();
    let mut at = 0;
    wrap(&whole, room, width)
        .into_iter()
        .map(|line| {
            // `wrap` leaves out the spaces it broke at, one or several: the line is found again past them. Not found
            // (no such text is known), it is drawn as it is, unmarked, rather than cut off a character's edge.
            let Some(skip) = whole[at..].find(line.as_str()).filter(|&s| whole[at..at + s].bytes().all(|b| b == b' ')) else {
                return vec![(line, Mark::Plain)];
            };
            at += skip;
            let end = at + line.len();
            let mut out = Vec::new();
            while at < end {
                let m = marks[at];
                let next = (at..end).find(|&k| marks[k] != m).unwrap_or(end);
                out.push((whole[at..next].to_string(), m));
                at = next;
            }
            out
        })
        .collect()
}

fn ink(mark: Mark, hue: Color) -> Ink {
    match mark {
        Mark::Plain => (TEXT, 400, INK),
        Mark::Bold => (TEXT, 600, INK),
        Mark::Hue => (TEXT, 600, hue),
    }
}

fn draw_laid(pen: &mut Pen, laid: &Laid, hue: Color, tx: f32, mut y: f32) -> f32 {
    for line in laid {
        let mut x = tx;
        for (s, mark) in line {
            pen.put(s, x, y + base(LINE_H, TEXT), Align::Left, ink(*mark, hue));
            x += pen.wide(s, ink(*mark, hue));
        }
        y += LINE_H;
    }
    y
}

fn measure_release(pen: &Pen, entry: &Entry, open: bool, box_w: f32) -> MeasuredRelease {
    if !open {
        return MeasuredRelease { groups: Vec::new(), height: HEADER };
    }
    let text_w = (box_w - RELEASE_IN - SUB_IN - INSET).max(60.0);
    let lang = crate::lang::now();
    let mut groups = Vec::new();
    let mut h = HEADER;
    for kind in GROUP_ORDER {
        let items: Vec<_> = entry.items.iter().filter(|i| i.kind == kind).collect();
        if items.is_empty() {
            continue;
        }
        if !groups.is_empty() {
            h += S2;
        }
        h += LH + S1;
        let mut laid = Vec::with_capacity(items.len());
        for item in items {
            let (lead, rest) = item.text(lang);
            let text = lay(pen, &pieces(&format!("{lead}{rest}")), text_w);
            let subs: Vec<Laid> = item.subs(lang).map(|s| lay(pen, &pieces(s), text_w - SUB_IN)).collect();
            // a picture is there once `news::fetch` took it in; till then the note goes without
            let picture = item.img(lang).and_then(|(_, sha)| crate::news::picture(sha)).map(|(i, (pw, ph))| {
                let w = (pw as f32 / crate::news::SHARP).min(text_w);
                (i, w, w * ph as f32 / pw as f32)
            });
            let lines = text.len().max(1) + subs.iter().map(Vec::len).sum::<usize>();
            let height = LINE_H * lines as f32 + S1 + picture.map_or(0.0, |p| S2 + p.2 + S2);
            h += height;
            laid.push(LaidItem { text, subs, picture, height });
        }
        groups.push((kind, laid));
    }
    h += S2;
    MeasuredRelease { groups, height: h }
}

/// `measure_release`, kept from the frames before: every frame of a scroll asks for each open release, and laying
/// one out takes tens of milliseconds.
fn measured_release(pen: &Pen, entry: &Entry, open: bool, box_w: f32) -> Rc<MeasuredRelease> {
    type Kept = (Entry, (u32, lang::Lang, usize), Rc<MeasuredRelease>);
    thread_local! {
        static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
    }
    if !open {
        return Rc::new(measure_release(pen, entry, open, box_w));
    }
    let of = (box_w.to_bits(), lang::now(), crate::news::taken());
    if let Some(m) = KEPT.with_borrow(|k| k.iter().find(|k| k.1 == of && k.0 == *entry).map(|k| k.2.clone())) {
        return m;
    }
    let m = Rc::new(measure_release(pen, entry, open, box_w));
    KEPT.with_borrow_mut(|k| {
        // twice as many as `View::fold` can hold open
        if k.len() >= 128 {
            k.clear();
        }
        k.push((entry.clone(), of, m.clone()));
    });
    m
}

fn draw_item(pen: &mut Pen, item: &LaidItem, hue: Color, x: f32, y: f32) {
    let tx = x + RELEASE_IN + SUB_IN;
    pen.fill(x + RELEASE_IN, y + (LINE_H - 6.0) / 2.0, 6.0, 6.0, 3.0, hue);
    let mut at = draw_laid(pen, &item.text, hue, tx, y);
    for sub in &item.subs {
        pen.fill(tx, at + (LINE_H - 4.0) / 2.0, 4.0, 4.0, 2.0, MUTE);
        at = draw_laid(pen, sub, hue, tx + SUB_IN, at);
    }
    if let Some((i, w, h)) = item.picture {
        // the picture brings its own grey ground and rounded card: no border of ours
        pen.item(Kind::Image { image: Picture::News(i), rect: Rect::new(tx, at + S2, w, h), opacity: 1.0 });
        pen.next();
    }
}

/// Two version cards side by side, an arrow centred in the gap between them.
const VERSION_H: f32 = S2 + LH_NOTE + LH + S2;
const VERSION_GAP: f32 = 36.0;
struct Versions<'a> {
    left_label: &'static str,
    left_value: &'a str,
    left_translate: bool,
    right_label: &'static str,
    right_value: &'a str,
}

struct LogDialog<'a> {
    before: bool,
    title: String,
    subtitle: String,
    /// None: the log looked back at, of no one update.
    versions: Option<Versions<'a>>,
    bytes: u64,
    from_github: bool,
    entries: &'a [Entry],
}

pub(super) fn modal_fx(v: &View) -> (f32, f32, f32) {
    (
        anim::ease_at(&anim::MODAL_BG, v.fx.modal, anim::MODAL_BG_D),
        anim::ease_at(&anim::MODAL_CARD, v.fx.modal, anim::MODAL_CARD_D),
        anim::ease_at(&anim::PAGE_FADE, v.fx.modal, anim::MODAL_BG_D),
    )
}

fn draw_log_dialog(pen: &mut Pen, v: &View, dlg: LogDialog<'_>) {
    pen.cover();
    pen.section(if dlg.before { "update" } else if dlg.versions.is_some() { "news" } else { "past-log" });
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });

    let card_w = CARD_W.min((w - 16.0).max(320.0));
    let inner = card_w - 2.0 * PAD;
    let refs: Vec<&Entry> = dlg.entries.iter().collect();
    let total_counts = changelog::counts(&refs);
    let n = dlg.entries.len();
    let mask = if n >= 64 { u64::MAX } else { (1u64 << n).wrapping_sub(1) };
    let all_open = n > 0 && (v.fold & mask) == mask;
    let is_open = |i: usize| i < 64 && (v.fold & (1u64 << i)) != 0;

    let toggle_label = if all_open { "折叠所有" } else { "展开所有" };
    let toggle_w = pen.width(toggle_label, (NOTE, 400, INK));
    let chips_room = (inner - toggle_w - S3).max(80.0);
    let mut chip_rows = 0usize;
    let mut chip_x = 0.0f32;
    if !total_counts.is_empty() {
        chip_rows = 1;
        for &(kind, count) in &total_counts {
            let cw = chip_width(pen, kind, count);
            if chip_x > 0.0 && chip_x + cw > chips_room {
                chip_rows += 1;
                chip_x = 0.0;
            }
            chip_x += cw + S2;
        }
    }
    let chips_h = if chip_rows == 0 {
        LH
    } else {
        chip_rows as f32 * LH + (chip_rows - 1) as f32 * S2
    };

    let has_sub = !dlg.subtitle.is_empty();
    let chrome_h = PAD
        + LH
        + if has_sub { LH_NOTE } else { 0.0 }
        + S3
        + if dlg.versions.is_some() { VERSION_H + S3 } else { 0.0 }
        + if dlg.before { LH_NOTE + S2 } else { 0.0 }
        + chips_h
        + S2
        + S4
        + BUTTON
        + PAD;
    let max_card_h = (h - 16.0).max(chrome_h);
    let avail_list_h = (max_card_h - chrome_h).max(0.0);

    // laid out once: the scroll bar keeps inside the list's right inset
    let measured: Vec<Rc<MeasuredRelease>> = dlg.entries.iter().enumerate().map(|(i, e)| measured_release(pen, e, is_open(i), inner)).collect();
    let row_height = |i: usize, m: &MeasuredRelease| {
        if is_open(i) && v.fx.release_fold.0 == Some(i) {
            let t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.release_fold.1, 0.20);
            HEADER + (m.height - HEADER) * t
        } else {
            m.height
        }
    };
    let content_h: f32 = measured.iter().enumerate().map(|(i, m)| row_height(i, m)).sum();
    let list_h = if dlg.entries.is_empty() { 0.0 } else { content_h.min(avail_list_h) };
    let card_h = chrome_h + list_h;
    let (left, top) = (((w - card_w) / 2.0).max(8.0), ((h - card_h) / 2.0).max(8.0));
    let (x, right) = (left + PAD, left + card_w - PAD);

    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + card_w / 2.0, top + card_h / 2.0), card_a, |pen| {
    pen.fill(left, top, card_w, card_h, 12.0, WHITE);

    let mut at = top + PAD;
    pen.cut(&dlg.title, x, at + base(LH, TITLE), inner, Align::Left, (TITLE, 600, INK));
    at += LH;
    if has_sub {
        pen.put(&dlg.subtitle, x, at + base(LH_NOTE, NOTE), Align::Left, (NOTE, 400, MUTE));
        at += LH_NOTE;
    }
    at += S3;

    if let Some(ver) = &dlg.versions {
        let ver_w = (inner - VERSION_GAP) / 2.0;
        // the label's line and the version's; a step under the title, which is read first
        let (label, value) = (at + S2 + base(LH_NOTE, NOTE), at + S2 + LH_NOTE + base(LH, HEAD));
        let (label_ink, room) = ((NOTE, 400, MUTE), ver_w - 2.0 * S3);
        let l_rect = Rect::new(x, at, ver_w, VERSION_H);
        pen.fill(l_rect.x, l_rect.y, l_rect.w, l_rect.h, RADIUS, WHITE);
        pen.item(Kind::Border { rect: l_rect, radius: RADIUS, color: LINE, width: 1.0 });
        pen.next();
        pen.text(ver.left_label, l_rect.x + S3, label, Align::Left, label_ink);
        if ver.left_translate {
            pen.ell(ver.left_value, l_rect.x + S3, value, room, Align::Left, (HEAD, 600, INK));
        } else {
            pen.cut(ver.left_value, l_rect.x + S3, value, room, Align::Left, (HEAD, 600, INK));
        }

        pen.put("→", x + ver_w + VERSION_GAP / 2.0, at + base(VERSION_H, BODY), Align::Center, (BODY, 400, MUTE));

        let r_rect = Rect::new(x + ver_w + VERSION_GAP, at, ver_w, VERSION_H);
        pen.fill(r_rect.x, r_rect.y, r_rect.w, r_rect.h, RADIUS, BLUE_BG);
        pen.item(Kind::Border { rect: r_rect, radius: RADIUS, color: BLUE_LINE, width: 1.0 });
        pen.next();
        pen.text(ver.right_label, r_rect.x + S3, label, Align::Left, label_ink);
        pen.cut(ver.right_value, r_rect.x + S3, value, room, Align::Left, (HEAD, 600, BLUE_FG));
        at += VERSION_H + S3;
    }

    // Meta row (before only)
    if dlg.before {
        let mb = format!("{:.1}", dlg.bytes as f64 / 1e6);
        let dl = lang::fmt("下载 {} MB", &[&mb]);
        let base_y = at + base(LH_NOTE, NOTE);
        let mut mx = x;
        pen.put(&dl, mx, base_y, Align::Left, (NOTE, 400, MUTE));
        mx += pen.wide(&dl, (NOTE, 400, MUTE)) + S4;
        pen.item(Kind::Icon { icon: Icon::Tick, rect: Rect::new(mx, at + 3.0, 14.0, 14.0), color: GREEN_FG, rotation: 0.0 });
        pen.next();
        mx += 18.0;
        pen.text("发布签名有效", mx, base_y, Align::Left, (NOTE, 400, GREEN_FG));
        mx += pen.width("发布签名有效", (NOTE, 400, GREEN_FG)) + S4;
        let src = if dlg.from_github { "优先 GitHub" } else { "优先加速站" };
        pen.text(src, mx, base_y, Align::Left, (NOTE, 400, MUTE));
        at += LH_NOTE + S2;
    }

    // Kind chips row + Expand/Collapse toggle on the right
    if !total_counts.is_empty() {
        let mut cx = x;
        let mut cy = at;
        for &(kind, count) in &total_counts {
            let cw = chip_width(pen, kind, count);
            if cx > x && cx + cw > x + chips_room {
                cx = x;
                cy += LH + S2;
            }
            draw_chip(pen, cx, cy, kind, count);
            cx += cw + S2;
        }
    }
    if n > 0 {
        let toggle_ink = (NOTE, 400, if v.hover == Some(Hit::FoldAll) { INK } else { MUTE });
        pen.text(toggle_label, right, at + base(LH, NOTE), Align::Right, toggle_ink);
        pen.hit(Rect::new(right - toggle_w - S2, at, toggle_w + 2.0 * S2, LH), Hit::FoldAll);
    }
    at += chips_h + S2;

    // Release list box
    let area = Rect::new(x, at, inner, list_h);
    let mut scroll = v.log;
    pen.log = if list_h > 0.0 { Bar::new(area, content_h, &mut scroll) } else { None };
    if list_h > 0.0 {
        let whole = pen.clip;
        pen.item(Kind::PushClip { rect: area, radius: RADIUS });
        pen.clip = parts::within(area, whole);
        let box_right = if pen.log.is_some() { x + inner - BAR } else { x + inner };
        let mut cur_y = area.y - scroll.offset();
        for (i, (entry, m)) in dlg.entries.iter().zip(&measured).enumerate() {
            let open = is_open(i);
            let rh = row_height(i, m);
            let visible = cur_y + rh >= area.y && cur_y <= area.bottom();
            if visible {
                if i > 0 {
                    pen.hairline(x, cur_y, inner);
                }
                let hdr = Rect::new(x, cur_y, box_right - x, HEADER);
                if v.hover == Some(Hit::Release(i)) {
                    pen.fill(hdr.x, hdr.y, hdr.w, hdr.h, 0.0, HOVER);
                }
                pen.hit(hdr, Hit::Release(i));
                pen.item(Kind::Icon {
                    icon: Icon::Chevron,
                    rect: Rect::new(x + S3, cur_y + (HEADER - CHEVRON) / 2.0, CHEVRON, CHEVRON),
                    color: MUTE,
                    rotation: if open { 90.0 } else { 0.0 },
                });
                pen.next();

                let hdr_base = cur_y + base(HEADER, BODY);
                let ver_text = format!("v{}", entry.version.trim_start_matches('v'));
                let mut hx = x + RELEASE_IN;
                pen.put(&ver_text, hx, hdr_base, Align::Left, (BODY, 600, INK));
                hx += pen.wide(&ver_text, (BODY, 600, INK)) + S2;

                if dlg.before && i == 0 {
                    let badge_ink = (NOTE, 600, BLUE_FG);
                    let bw = pen.width("新版本", badge_ink) + S3;
                    pen.fill(hx, hdr_base - base(LH_NOTE, NOTE), bw, LH_NOTE, 4.0, BLUE_BG);
                    pen.text("新版本", hx + bw / 2.0, hdr_base, Align::Center, badge_ink);
                    hx += bw + S2;
                }

                let count_text = lang::fmt("{} 项更改", &[&entry.items.len().to_string()]);
                let count_w = pen.wide(&count_text, (NOTE, 400, MUTE));
                pen.put(&count_text, x + inner - INSET, hdr_base, Align::Right, (NOTE, 400, MUTE));

                if !entry.date.is_empty() {
                    let date_room = (x + inner - INSET - count_w - S2 - hx).max(0.0);
                    if date_room > 20.0 {
                        pen.cut(&entry.date, hx, hdr_base, date_room, Align::Left, (NOTE, 400, MUTE));
                    }
                }
            }
            let mut body_y = cur_y + HEADER;
            if open && visible {
                let fold_t = if v.fx.release_fold.0 == Some(i) {
                    anim::ease_at(&anim::DRAWER_OPEN, v.fx.release_fold.1, 0.20)
                } else {
                    1.0
                };
                let body_clip = Rect::new(x, body_y, inner, (rh - HEADER).max(0.0));
                let mut draw_body = |pen: &mut Pen| {
                    for (gi, (kind, items)) in m.groups.iter().enumerate() {
                        if gi > 0 {
                            body_y += S2;
                        }
                        draw_chip(pen, x + RELEASE_IN, body_y, *kind, items.len());
                        body_y += LH + S1;
                        let (fg, _) = kind_colors(*kind);
                        for item in items {
                            draw_item(pen, item, fg, x, body_y);
                            body_y += item.height;
                        }
                    }
                };
                if fold_t >= 0.999 {
                    draw_body(pen);
                } else {
                    let prev_clip = pen.clip;
                    pen.item(Kind::PushClip { rect: body_clip, radius: 0.0 });
                    pen.clip = parts::within(body_clip, prev_clip);
                    pen.with_group(0.0, 5.0 * (1.0 - fold_t), 1.0, (0.0, 0.0), fold_t, |pen| {
                        draw_body(pen);
                    });
                    pen.item(Kind::PopClip);
                    pen.clip = prev_clip;
                }
            }
            cur_y += rh;
        }
        pen.item(Kind::PopClip);
        pen.clip = whole;
        pen.item(Kind::Border { rect: area, radius: RADIUS, color: LINE, width: 1.0 });
        pen.next();
        if let Some(bar) = pen.log {
            pen.bar(&bar, &scroll, Hit::LogBar, parts::THUMB);
        }
    }

    // Footer row
    let footer_y = area.bottom() + S4;
    let btn_base = footer_y + base(BUTTON, TEXT);
    let link_ink = (TEXT, 400, LINK);
    let link_w = pen.width("在 GitHub 上查看", link_ink);
    pen.text("在 GitHub 上查看", x, btn_base, Align::Left, link_ink);
    if v.hover == Some(Hit::Releases) {
        pen.fill(x, btn_base + 2.0, link_w, 1.0, 0.0, LINK);
    }
    pen.hit(Rect::new(x - S1, footer_y, link_w + S2, BUTTON), Hit::Releases);

    let (main, hit) = if dlg.before {
        ("重启并更新", Hit::UpdateNow)
    } else if dlg.versions.is_some() {
        ("知道了", Hit::Seen)
    } else {
        ("关闭", Hit::FootClose)
    };
    let ink = (TEXT, 600, WHITE);
    let wide = pen.width(main, ink) + 2.0 * S4;
    let rect = Rect::new(right - wide, footer_y, wide, BUTTON);
    pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(hit) { EVEN } else { INK } });
    pen.next();
    pen.text(main, right - wide / 2.0, btn_base, Align::Center, ink);
    pen.hit(rect, hit);

    if dlg.before {
        let ink = choice(TEXT, false, v.hover == Some(Hit::UpdateLater));
        let lw = pen.width("稍后", ink);
        pen.text("稍后", rect.x - S4, btn_base, Align::Right, ink);
        pen.hit(Rect::new(rect.x - S4 - lw - S2, footer_y, lw + 2.0 * S2, BUTTON), Hit::UpdateLater);
    }
    });
}

pub(super) fn window(pen: &mut Pen, d: &Lists, v: &View) {
    let (Some(r), Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true)) = (d.release, v.update) else { return };
    if v.update == Update::Asking {
        let running = d.running.unwrap_or(crate::update::running());
        let entries = before_entries(r, running);
        let top_date = entries.first().map_or("", |e| e.date.as_str());
        let subtitle = if top_date.is_empty() { String::new() } else { lang::fmt("{} 发布", &[top_date]) };
        let new_ver = r.version.trim_start_matches('v');
        let running_ver = running.trim_start_matches('v');
        draw_log_dialog(
            pen,
            v,
            LogDialog {
                before: true,
                title: lang::fmt("海猴通鉴 v{} 已准备就绪", &[new_ver]),
                subtitle,
                versions: Some(Versions { left_label: "当前版本", left_value: running_ver, left_translate: false, right_label: "新版本", right_value: new_ver }),
                bytes: r.bytes(),
                from_github: d.from_github,
                entries: &entries,
            },
        );
        return;
    }
    pen.cover();
    pen.section("update");
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });
    let body = match v.update {
        Update::Loading(_) => LH + S4,
        _ => 2.0 * LH,
    };
    let buttons = if matches!(v.update, Update::Loading(_)) { 0.0 } else { S4 + BUTTON };
    let height = PAD + HEADED + body + buttons + PAD;
    let (left, top) = ((w - W) / 2.0, ((h - height) / 2.0).max(8.0));
    let (x, right) = (left + PAD, left + W - PAD);
    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + W / 2.0, top + height / 2.0), card_a, |pen| {
    pen.fill(left, top, W, height, 12.0, WHITE);
    // the new exe is in place and only would not start or waits on a battle: not a failed update, nothing to download again
    let in_place = matches!(v.update, Update::Broken(crate::update::STUCK) | Update::Waiting(_));
    let title = match v.update {
        Update::Loading(_) => format!("正在更新到 v{}", r.version),
        _ if in_place => format!("已更新到 v{}", r.version),
        _ => "更新没成功".into(),
    };
    let head = top + PAD + base(LH, TITLE);
    pen.text(&title, x, head, Align::Left, (TITLE, 600, INK));
    pen.text(&format!("当前 v{}", crate::update::running()), right, head, Align::Right, (NOTE, 400, MUTE));
    let at = top + PAD + HEADED;
    let line = |i: usize| at + LH * i as f32 + base(LH, TEXT);
    match v.update {
        Update::Loading(got) => {
            let mb = |bytes: u64| format!("{:.1}", bytes as f64 / 1e6);
            pen.text(&format!("正在下载 {} / {} MB", mb(got), mb(r.bytes())), x, line(0), Align::Left, (TEXT, 400, INK));
            pen.fill(x, at + LH + S2, right - x, 6.0, 3.0, LINE);
            pen.fill(x, at + LH + S2, (right - x) * (got as f32 / r.bytes().max(1) as f32).min(1.0), 6.0, 3.0, INK);
        }
        Update::Broken(why) => {
            pen.text(why, x, line(0), Align::Left, (TEXT, 400, INK));
            if !in_place {
                pen.text("旧版照常使用，可以稍后再试", x, line(1), Align::Left, (TEXT, 400, MUTE));
            }
        }
        Update::Waiting(_) => {
            pen.text("这局打完后自动重启", x, line(0), Align::Left, (TEXT, 400, INK));
        }
        _ => {}
    }
    if buttons == 0.0 {
        return;
    }
    // the answer wanted is the dark one at the right; the other is plain text beside it
    let (row, ink) = (at + body + S4, (TEXT, 600, WHITE));
    let wide = pen.width("知道了", ink) + 2.0 * S4;
    let rect = Rect::new(right - wide, row, wide, BUTTON);
    pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(Hit::UpdateLater) { EVEN } else { INK } });
    pen.next();
    pen.text("知道了", right - wide / 2.0, row + base(BUTTON, ink.0), Align::Center, ink);
    pen.hit(rect, Hit::UpdateLater);
    if in_place {
        return;
    }
    let ink = choice(TEXT, false, v.hover == Some(Hit::Manual));
    let wide = pen.width(MANUAL, ink);
    pen.text(MANUAL, rect.x - S4, row + base(BUTTON, ink.0), Align::Right, ink);
    pen.hit(Rect::new(rect.x - S4 - wide - S2, row, wide + 2.0 * S2, BUTTON), Hit::Manual);
    });
}

/// First start of a newer version: what changed since the previous version, all expanded.
pub(super) fn news(pen: &mut Pen, d: &Lists, v: &View) {
    let Some(prev) = v.news else { return };
    if d.release.is_some() && matches!(v.update, Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true)) {
        return;
    }
    let running = d.running.unwrap_or(crate::update::running());
    let entries: Vec<Entry> = news_entries(prev, running).into_iter().cloned().collect();
    if entries.is_empty() {
        return;
    }
    let top_date = entries.first().map_or("", |e| e.date.as_str());
    let subtitle = if top_date.is_empty() { String::new() } else { lang::fmt("{} 发布", &[top_date]) };
    let running_ver = running.trim_start_matches('v');
    let prev_ver = prev.trim_start_matches('v');
    draw_log_dialog(
        pen,
        v,
        LogDialog {
            before: false,
            title: lang::fmt("海猴通鉴 v{} 的更新内容", &[running_ver]),
            subtitle,
            versions: Some(Versions {
                left_label: "更新前",
                left_value: if prev_ver.is_empty() { "旧版" } else { prev_ver },
                left_translate: prev_ver.is_empty(),
                right_label: "当前版本",
                right_value: running_ver,
            }),
            bytes: 0,
            from_github: false,
            entries: &entries,
        },
    );
}

/// 更新日志 at the foot of the left column: every release this build has notes of, to look back at (user, 2026-12-24:
/// "可以回看都更新了什么").
pub(super) fn past(pen: &mut Pen, v: &View) {
    if v.foot != Some(Foot::Log) {
        return;
    }
    let title = lang::t("更新日志").into_owned();
    draw_log_dialog(pen, v, LogDialog { before: false, title, subtitle: String::new(), versions: None, bytes: 0, from_github: false, entries: &OWN_LOG });
}

/// Once, at the first start of a version that ticked 个人修正 for those who had it unticked (user, 2026-12-16:
/// "一次性都勾上，在更新通知里标红"): the update window of the old version cannot colour a line, so the new one says it.
/// Likewise once, at the first start of the version that took the lagging friends mod out of every install (user,
/// 2026-12-18: "新版提示一定要加修复了导入黑名单/主播模式导致的游戏卡顿bug…主播模式按钮已关闭，需要的重新打开，用红字").
pub(super) fn told(pen: &mut Pen, v: &View) {
    if !(v.told || v.purged) || v.news.is_some() || matches!(v.update, Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true)) {
        return;
    }
    pen.cover();
    pen.section("told");
    let mut lines: Vec<(&str, Ink)> = Vec::new();
    if v.purged {
        lines.push(("修复了导入黑名单/主播模式导致的游戏卡顿bug", (TEXT, 600, THEM)));
        lines.push(("「主播模式」已关闭，需要的请在 设置 里重新打开", (TEXT, 400, THEM)));
    }
    if v.told {
        lines.push(("「个人修正」已默认打开", (TEXT, 600, THEM)));
        lines.push(("不想要可在 设置 → 高级 里关掉", (TEXT, 400, MUTE)));
    }
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });
    let height = PAD + HEADED + LH * lines.len() as f32 + S4 + BUTTON + PAD;
    let (left, top) = ((w - W) / 2.0, ((h - height) / 2.0).max(8.0));
    let (x, right) = (left + PAD, left + W - PAD);
    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + W / 2.0, top + height / 2.0), card_a, |pen| {
        pen.fill(left, top, W, height, 12.0, WHITE);
        pen.text(&format!("已更新到 v{}", crate::update::running()), x, top + PAD + base(LH, TITLE), Align::Left, (TITLE, 600, INK));
        let at = top + PAD + HEADED;
        for (i, (line, ink)) in lines.iter().enumerate() {
            pen.ell(line, x, at + LH * i as f32 + base(LH, TEXT), right - x, Align::Left, *ink);
        }
        let (row, ink) = (at + LH * lines.len() as f32 + S4, (TEXT, 600, WHITE));
        let wide = pen.width("知道了", ink) + 2.0 * S4;
        let rect = Rect::new(right - wide, row, wide, BUTTON);
        pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(Hit::Told) { EVEN } else { INK } });
        pen.next();
        pen.text("知道了", right - wide / 2.0, row + base(BUTTON, ink.0), Align::Center, ink);
        pen.hit(rect, Hit::Told);
    });
}

/// What the window about the author's server says (user, 2026-12-17: "下次更新后直接弹框告诉用户有这回事"), a paragraph each.
pub(super) const SHARE_SAYS: [&str; 3] = [
    "共享公开战绩。所选模式加密上传可关联账号与来源的对局数据，用于模型研究。详情见设置，不上传录像。",
    "「匿名统计」只记多少人、几点在用、程序版本和界面语言，不带名字和账号。",
    "「设置」里随时能改。",
];

pub(super) const SHARE_SAYS_STORE: &str = "「服务器代查」开局先向作者服务器要现成战绩，自己查不到的由它代查。只发区服、本局玩家编号（没有编号就发名字）和哪位是你，不上传战绩、对局和录像。";

/// Once, until it is answered: what goes to the author's server, and the two tick boxes of 设置 that send it, to choose
/// here ("把两个复选框都放在窗口里让用户选"). After the other two windows.
pub(super) fn share(pen: &mut Pen, v: &View) {
    if !v.share_ask || v.told || v.purged || v.news.is_some() || matches!(v.update, Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true)) {
        return;
    }
    struct ShareLayout {
        w: f32,
        pad_x: f32,
        pad_y: f32,
        title_size: f32,
        title_h: f32,
        title_gap: f32,
        body_size: f32,
        line_h: f32,
        para_gap: f32,
        after_body: f32,
        box_h: f32,
        mode_h: f32,
        mode_size: f32,
        btn_gap: f32,
    }
    pen.cover();
    pen.section("share");
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });
    let (title, first, relay) = if v.store { ("代查与统计", SHARE_SAYS_STORE, "服务器代查") } else { ("对局数据上传", SHARE_SAYS[0], "收集对局信息帮助进行改进") };
    let says = [first, SHARE_SAYS[1], SHARE_SAYS[2]];
    let boxes = [(Toggle::Relay, relay, v.prefs.relay), (Toggle::Stats, "匿名统计", v.prefs.stats)];
    let base_w = (w - 32.0).min(560.0);
    let wide = (w - 32.0).clamp(base_w, 688.0);
    let full = (w - 16.0).clamp(base_w, 704.0);
    let default = ShareLayout {
        w: base_w,
        pad_x: PAD,
        pad_y: PAD,
        title_size: TITLE,
        title_h: LH,
        title_gap: S3,
        body_size: TEXT,
        line_h: LH,
        para_gap: S2,
        after_body: S3,
        box_h: 40.0,
        mode_h: 40.0,
        mode_size: TEXT,
        btn_gap: S4,
    };
    let presets = [
        ShareLayout { ..default },
        ShareLayout { w: wide, ..default },
        ShareLayout {
            w: wide,
            pad_x: S4,
            pad_y: S4,
            title_size: HEAD,
            title_h: LH,
            title_gap: S1,
            body_size: NOTE,
            line_h: LH_NOTE,
            para_gap: S1,
            after_body: S1,
            box_h: 28.0,
            mode_h: 28.0,
            mode_size: NOTE,
            btn_gap: S2,
        },
        ShareLayout {
            w: full,
            pad_x: S4,
            pad_y: S3,
            title_size: HEAD,
            title_h: LH,
            title_gap: S1,
            body_size: MICRO,
            line_h: 16.0,
            para_gap: S1,
            after_body: S1,
            box_h: LH,
            mode_h: LH,
            mode_size: MICRO,
            btn_gap: S2,
        },
    ];
    let measure = |l: &ShareLayout| {
        let room = l.w - 2.0 * l.pad_x;
        let say = (l.body_size, 400, INK);
        let paragraphs: Vec<Vec<String>> = says.iter().map(|s| wrap(&crate::lang::t(s), room, &|t| pen.wide(t, say))).collect();
        let lines = paragraphs.iter().map(Vec::len).sum::<usize>() as f32;
        let body = l.line_h * lines + l.para_gap * (paragraphs.len() - 1) as f32;
        let strips = if v.store { 0 } else { settings::mode_strips(pen, l.mode_size, room - 32.0) };
        let height = l.pad_y + l.title_h + l.title_gap + body + l.after_body + l.box_h * boxes.len() as f32 + l.mode_h * strips as f32 + l.btn_gap + BUTTON + l.pad_y;
        (room, paragraphs, strips, height)
    };
    let mut picked = None;
    for l in &presets {
        let m = measure(l);
        if m.3 + 16.0 <= h {
            picked = Some((l, m));
            break;
        }
    }
    let (l, (room, paragraphs, strips, height)) = picked.unwrap_or_else(|| {
        let l = presets.last().unwrap();
        (l, measure(l))
    });
    let (left, top) = ((w - l.w) / 2.0, ((h - height) / 2.0).max(0.0));
    let (x, right) = (left + l.pad_x, left + l.w - l.pad_x);
    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + l.w / 2.0, top + height / 2.0), card_a, |pen| {
        pen.fill(left, top, l.w, height, 12.0, WHITE);
        pen.text(title, x, top + l.pad_y + base(l.title_h, l.title_size), Align::Left, (l.title_size, 600, INK));
        let mut at = top + l.pad_y + l.title_h + l.title_gap;
        for (i, lines) in paragraphs.iter().enumerate() {
            let ink = if i == 0 { (l.body_size, 400, INK) } else { (l.body_size, 400, MUTE) };
            for line in lines {
                pen.put(line, x, at + base(l.line_h, l.body_size), Align::Left, ink);
                at += l.line_h;
            }
            if i + 1 < paragraphs.len() {
                at += l.para_gap;
            }
        }
        at += l.after_body;
        for (which, text, on) in boxes {
            let rect = Rect::new(x - S2, at, right - x + 2.0 * S2, l.box_h);
            pen.hit(rect, Hit::Toggle(which));
            pen.check(Rect::new(x, at + (l.box_h - 20.0) / 2.0, 20.0, 20.0), 2.0, on);
            pen.ell(text, x + 32.0, at + base(l.box_h, l.body_size), right - x - 32.0, Align::Left, choice(l.body_size, false, v.hover == Some(Hit::Toggle(which))));
            at += l.box_h;
            if which == Toggle::Relay && !v.store {
                settings::modes(pen, x + 32.0, at, l.mode_size, room - 32.0, l.mode_h, v);
                at += l.mode_h * strips as f32;
            }
        }
        let (row, ink) = (at + l.btn_gap, (TEXT, 600, WHITE));
        let wide = pen.width("确定", ink) + 2.0 * S6;
        let rect = Rect::new(right - wide, row, wide, BUTTON);
        pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(Hit::Shared) { EVEN } else { INK } });
        pen.next();
        pen.text("确定", right - wide / 2.0, row + base(BUTTON, ink.0), Align::Center, ink);
        pen.hit(rect, Hit::Shared);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gemini review 2026-12-18: runs of spaces where lines break put the cut off a character's edge (a panic); each
    /// line now keeps its own text and marks, whatever spaces `wrap` left out.
    #[test]
    fn spaces_at_the_breaks_never_cut_a_character() {
        let width = |s: &str| s.chars().count() as f32;
        for spaces in 1..12 {
            let text = format!("1234567{}中文==红==**粗**", " ".repeat(spaces));
            let runs = changelog::runs(&text);
            for room in 3..12 {
                let laid = lay_by(&runs, room as f32, &width);
                let drawn: String = laid.iter().flatten().map(|p| p.0.as_str()).collect();
                assert_eq!(drawn.replace(' ', ""), "1234567中文红粗", "{spaces} {room}");
                assert!(laid.iter().flatten().any(|p| p.0.contains('红') && p.1 == Mark::Hue), "{spaces} {room}");
            }
        }
    }
}
