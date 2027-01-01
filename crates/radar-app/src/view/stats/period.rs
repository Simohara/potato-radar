//! The total row doubles as a period picker. Keep the normal table height when it is closed.
use super::*;
use crate::lang::{fmt, t};

pub(super) fn trigger(pen: &mut Pen, v: &View, name: &str, x: f32, c: f32, room: f32, size: f32) {
    let hit = Hit::PeriodToggle;
    let ink = if v.stats.period_open || v.hover == Some(hit) { LINK } else { INK };
    let arrow = if v.pending_days.is_some() { "…" } else if v.stats.period_open { "▴" } else { "▾" };
    let label = format!("{name} {arrow}");
    // A long translated label or four-digit battle count can crowd the arrow.
    // Keep it visible even if the period itself has to be shortened.
    let fit = (size * (room - 1.0) / pen.wide(&label, (size, 600, ink)).max(room - 1.0)).max(MICRO);
    let style = (fit, 600, ink);
    let line = c - fit * 0.75 + base(fit * 1.5, fit);
    let width = if pen.wide(&label, style) <= room {
        pen.ell(&label, x, line, room, Align::Left, style)
    } else {
        let tail = pen.wide(arrow, style) + 3.0;
        let used = pen.ell(name, x, line, (room - tail).max(0.0), Align::Left, style);
        pen.text(arrow, x + used + 3.0, line, Align::Left, style);
        used + tail
    };
    pen.hit(Rect::new(x - 4.0, c - 18.0, width + 8.0, 36.0), hit);
}

const OPTIONS: [u16; 5] = [1, 7, 14, 30, 90];

/// One line when there is room. Wrap the custom editor as a unit on compact windows.
pub(super) fn picker(pen: &mut Pen, v: &View, days: u16, x: f32, top: f32, width: f32) -> f32 {
    if !v.stats.period_open { return 0.0; }
    let labels = OPTIONS.map(|n| if n == 1 { t("今天").trim().to_string() } else { fmt("{} 天", &[&n.to_string()]) });
    let cell = labels.iter().map(|label| pen.wide(label, (NOTE, 600, INK)) + 2.0 * S3)
        .fold(58.0_f32, f32::max).min((width - 6.0) / OPTIONS.len() as f32);
    let track = cell * OPTIONS.len() as f32 + 6.0;
    let y = top + S1;
    pen.fill(x, y, track, SEG_TRACK_H, RADIUS, SEG_TRACK);
    for (i, (n, label)) in OPTIONS.into_iter().zip(labels).enumerate() {
        let hit = Hit::PeriodDays(n);
        let r = Rect::new(x + 3.0 + i as f32 * cell, y + 3.0, cell, 28.0);
        let active = n == v.pending_days.unwrap_or(days);
        if active {
            pen.fill(r.x, r.y, r.w, r.h, 6.0, WHITE);
            pen.item(Kind::Border { rect: r, radius: 6.0, color: RULE, width: 1.0 });
        }
        let ink = (NOTE, if active { 600 } else { 400 }, if active || v.hover == Some(hit) { INK } else { MUTE });
        pen.cut(&label, r.x + cell / 2.0, r.y + base(r.h, ink.0), cell - 4.0, Align::Center, ink);
        pen.hit(r, hit);
    }
    let lead = t("自定义");
    let text = t(if v.stats.invalid_days { "请输入 1 到 365 的整数" } else { "天" });
    let pre = pen.wide(&lead, (NOTE, 400, MUTE)) + S2;
    let needed = pre + 86.0 + pen.wide(&text, (NOTE, 400, MUTE));
    let (cx, cy) = if track + 18.0 + needed > width { (x, y + 38.0) } else { (x + track + 18.0, y) };
    let r = Rect::new(cx + pre, cy + 3.0, 76.0, 28.0);
    let selected = !OPTIONS.contains(&days);
    let color = if v.stats.invalid_days { THEM } else if v.hover == Some(Hit::PeriodCustom) { LINK } else { RULE };
    let line = r.y + base(r.h, NOTE);
    pen.put(&lead, cx, line, Align::Left, (NOTE, 400, MUTE));
    pen.fill(r.x, r.y, r.w, r.h, 6.0, WHITE);
    pen.item(Kind::Border { rect: r, radius: 6.0, color, width: 1.0 });
    let hint = if selected { days.to_string() } else { "1–365".into() };
    pen.put(&hint, r.x + r.w * 0.5, line, Align::Center, (NOTE, 400, if selected { INK } else { MUTE }));
    if pen.seen(r).is_some_and(|seen| seen.h >= r.h - 0.5) { pen.hit(r, Hit::PeriodCustom); }
    pen.cut(&text, r.right() + 8.0, line, x + width - r.right() - 8.0, Align::Left, (NOTE, 400, if v.stats.invalid_days { THEM } else { MUTE }));
    cy + SEG_TRACK_H + S2 - top
}

/// Only paginate active days. The period totals, chart and tables always cover all selected days.
pub(super) fn pager(pen: &mut Pen, v: &View, page: usize, pages: usize, y: f32) {
    let (left, right) = pen.pane;
    let x = (left + right) / 2.0;
    pen.hairline(left, y, right - left);
    mid(pen, &format!("{} / {pages}", page + 1), x, y + 17.0, Align::Center, (NOTE, 400, MUTE));
    for (label, next, x) in [("‹", page.checked_sub(1), x - 56.0), ("›", (page + 1 < pages).then_some(page + 1), x + 56.0)] {
        let Some(next) = next else { continue };
        let hit = Hit::DayPage(next);
        mid(pen, label, x, y + 17.0, Align::Center, (TITLE, 600, if v.hover == Some(hit) { LINK } else { INK }));
        pen.hit(Rect::new(x - 20.0, y, 40.0, 34.0), hit);
    }
}
