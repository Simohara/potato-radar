//! 自动标记 on 小本本: 海猴 / 脏车 / 大佬, each rule with its own switch and line, and the one-click over the local
//! battle records. The marks are the ordinary tags in Notes: there is no list of its own.
use super::notebook::{NOTE, tag_text};
use super::*;
use radar_core::notes::{Notes, AUTO_TAGS};

const PAD: f32 = 16.0;
const HEAD: f32 = 44.0;

fn number(v: f64) -> String {
    if v.fract() == 0.0 { int(Some(v)) } else { format!("{v}") }
}

/// The whole card: fold in the header; one row per rule (switch, tag name and line with its editable threshold);
/// then the one-click over the local battle records, with the count or its brief result at the right. Returns its
/// bottom.
pub(super) fn card(pen: &mut Pen, notes: &Notes, d: &Lists, v: &View, left: f32, top: f32, width: f32) -> f32 {
    let card = pen.card(top);
    let x0 = left + PAD;
    let xr = left + width - PAD;
    let mut y = top;
    let auto = &notes.auto_mark;
    let marked = notes.people.values().filter(|n| n.tags.iter().any(|t| AUTO_TAGS.contains(&t.as_str()))).count();

    // ── the header: fold arrow, title and how many carry one of the auto-mark tags
    if v.hover == Some(Hit::BlFold) {
        pen.fill(left, top, width, HEAD - 2.0, 7.0, HOVER);
    }
    pen.hit(Rect::new(left, top, width, HEAD), Hit::BlFold);
    pen.put(if d.bl_open { "▾" } else { "▸" }, x0, top + base(HEAD, 14.0), Align::Left, (14.0, 600, MUTE));
    let title = crate::lang::t("自动标记").into_owned();
    let title_ink = (16.0, 600, INK);
    let title_w = pen.wide(&title, title_ink);
    pen.put(&title, x0 + 18.0, top + base(HEAD, 16.0), Align::Left, title_ink);
    let count = crate::lang::fmt("已标记 {} 人", &[&marked.to_string()]);
    pen.put(&format!("· {count}"), x0 + 18.0 + title_w + 8.0, top + base(HEAD, 14.0), Align::Left, (14.0, 400, MUTE));
    y += HEAD;

    if !d.bl_open {
        pen.grow(card, y - top);
        return y;
    }

    // ── what the rules do: one sentence, wrapped
    let said = crate::lang::t("读取对局时，按下面的标准自动贴标签，每项可单独开关；「从本地对局记录一键标记」会按已开启的标准重判历史对局里的所有玩家。").into_owned();
    let lines = wrap(&said, xr - x0, &|s| pen.wide(s, (13.0, 400, MUTE)));
    for line in &lines {
        pen.put(line, x0, y + base(20.0, 13.0), Align::Left, (13.0, 400, MUTE));
        y += 20.0;
    }
    y += 8.0;

    // ── the three rules, one to a line: switch, tag, its standard and the editable number
    for (rule, &tag) in AUTO_TAGS.iter().enumerate() {
        let on = auto.enabled(rule);
        let toggle_text = if on { crate::lang::t("已开启").into_owned() } else { crate::lang::t("已关闭").into_owned() };
        let tink = (12.0, 600, if on { WHITE } else { MUTE });
        let tw = pen.wide(&toggle_text, tink) + 20.0;
        let toggle = Rect::new(x0, y + 3.0, tw, 24.0);
        let hov = v.hover == Some(Hit::BlRule(rule));
        let ground = if on {
            if hov { EVEN } else { NOTE }
        } else if hov {
            Color { a: 0.18, ..INK }
        } else {
            Color { a: 0.08, ..INK }
        };
        pen.fill(toggle.x, toggle.y, toggle.w, toggle.h, 4.0, ground);
        pen.put(&toggle_text, toggle.x + toggle.w / 2.0, toggle.y + base(24.0, 12.0), Align::Center, tink);
        pen.hit(toggle, Hit::BlRule(rule));

        let name = tag_text(tag);
        let name_ink = (14.0, 600, INK);
        pen.put(&name, x0 + tw + 10.0, y + base(30.0, 14.0), Align::Left, name_ink);

        let lx = x0 + tw + 10.0 + pen.wide(&name, name_ink) + 10.0;
        let base_y = y + base(30.0, 13.0);
        let lead_key = match rule {
            0 => "平均基础经验低于",
            1 => "三排率高于",
            _ => "平均基础经验高于",
        };
        let lead = crate::lang::t(lead_key).into_owned();
        let lead_w = pen.wide(&lead, (13.0, 400, INK));
        pen.put(&lead, lx, base_y, Align::Left, (13.0, 400, INK));

        let value = number(auto.threshold(rule));
        let vink = (14.0, 700, WHITE);
        let cw = pen.wide(&value, vink) + 18.0;
        let chip = Rect::new(lx + lead_w + 6.0, y + 3.0, cw, 24.0);
        let hov = v.hover == Some(Hit::BlThreshold(rule));
        pen.fill(chip.x, chip.y, chip.w, chip.h, 4.0, if hov { EVEN } else { NOTE });
        pen.put(&value, chip.x + chip.w / 2.0, chip.y + base(24.0, 14.0), Align::Center, vink);
        let mut rx = chip.right();
        let edit = crate::lang::t("修改").into_owned();
        let leink = (13.0, 500, if hov { INK } else { LINK });
        let ew = pen.wide(&edit, leink);
        if rule == 1 {
            // 脏车: the shortened standard on the same line; the win-rate and division/ship checks still apply
            let trail = crate::lang::t("%，且驾驶特定船只").into_owned();
            let room = (xr - rx - 8.0 - ew).max(0.0);
            rx += pen.cut(&trail, rx, base_y, room, Align::Left, (13.0, 400, INK));
        }
        rx += 8.0;
        pen.put(&edit, rx, base_y, Align::Left, leink);
        pen.hit(Rect::new(chip.x, y, (rx + ew - chip.x).max(0.0), 30.0), Hit::BlThreshold(rule));
        y += 30.0 + 8.0;
        if rule + 1 < AUTO_TAGS.len() {
            pen.hairline(x0, y - 4.0, xr - x0);
        }
    }
    if !d.bl_error.is_empty() {
        pen.cut(d.bl_error, x0, y + base(22.0, 13.0), xr - x0, Align::Left, (13.0, 500, THEM));
        y += 22.0;
    }
    y += 4.0;

    // ── one click re-judges every player in the local battle records with the rules switched on; the count of
    //    local battles stays at the right, and for two seconds the result of the click sits between it and the button
    let local_label = crate::lang::t("从本地对局记录一键标记").into_owned();
    let local_ink = (13.0, 600, WHITE);
    let local_w = pen.wide(&local_label, local_ink) + 28.0;
    let local = Rect::new(x0, y, local_w, 30.0);
    let local_ground = if v.hover == Some(Hit::BlLocal) { EVEN } else { NOTE };
    pen.fill(local.x, local.y, local.w, local.h, 6.0, local_ground);
    pen.put(&local_label, local.x + local.w / 2.0, local.y + base(30.0, 13.0), Align::Center, local_ink);
    pen.hit(local, Hit::BlLocal);
    let baseline = y + base(30.0, 13.0);
    let (count, count_ink) = match d.history {
        None => (crate::lang::t("读取本地对局记录中…").into_owned(), (13.0, 400, MUTE)),
        Some(h) => (crate::lang::fmt("本机 {} 局", &[&h.len().to_string()]), (13.0, 400, MUTE)),
    };
    let count_room = (xr - local.right() - 12.0).max(0.0);
    let count_w = pen.wide(&count, count_ink).min(count_room);
    pen.cut(&count, xr, baseline, count_w, Align::Right, count_ink);
    if let Some(flash) = d.bl_flash {
        let from = local.right() + 12.0;
        let room = (xr - count_w - 12.0 - from).max(0.0);
        if room > 12.0 {
            pen.cut(flash, from, baseline, room, Align::Left, (13.0, 600, NOTE));
        }
    }
    y += 30.0 + 12.0;
    pen.grow(card, y - top);
    y
}
