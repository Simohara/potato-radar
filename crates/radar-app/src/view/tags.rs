//! page that has them all in the order they are offered, to drag, add and delete.
use super::notebook::{fit_tag, tag_text, NOTE};
use super::*;
use radar_core::notes::Notes;

/// How many tags the menu has.
pub(super) const IN_MENU: usize = 5;
/// The height of a tag's row.
pub(crate) const TAG: f32 = 40.0;
/// The line over the menu's tags, and the one over the rest.
const CAPTION: f32 = S2 + LH_NOTE + S1;

/// The three lines a tag is dragged by.
const GRIP: f32 = 12.0;

/// Whom the right click was on, by the name he is noted under, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Quick {
    pub account: String,
    pub name: String,
    pub at: (f32, f32),
}

/// His name, then the first tags offered, those he has ticked. At the pointer, or on its other side where the window ends.
pub(super) fn menu(pen: &mut Pen, m: &Model, v: &View, notes: &Notes, q: &Quick) {
    const ITEM: f32 = 36.0;
    const TICK: f32 = 14.0;
    let ink = (TEXT, 400, INK);
    let tags: Vec<&str> = notes.offered().take(IN_MENU).collect();
    let on = |t: &str| notes.get(&q.account).is_some_and(|n| n.tags.iter().any(|g| g == t));
    let w = tags.iter().map(|t| pen.wide(&tag_text(t), ink)).fold(84.0f32, f32::max) + S3 + TICK + 2.0 * INSET;
    let w = w.min(v.size.0 - 2.0 * S2);
    let h = S1 + LH + ITEM * tags.len() as f32 + S1;
    let (x, y) = q.at;
    let x = x.min(v.size.0 - w - 8.0).max(8.0);
    let y = if y + h + 8.0 > v.size.1 { y - h } else { y }.max(8.0);
    let under = std::mem::take(&mut pen.hits);
    pen.cover();
    pen.section("quick-tags");
    pen.fill(x, y, w, h, 8.0, WHITE);
    pen.item(Kind::Border { rect: Rect::new(x, y, w, h), radius: 8.0, color: Color::hex(0xd0d5dc, 1.0), width: 1.0 });
    // as 阵容 has it: 主播模式 hides his own
    let him = m.battle.iter().flat_map(|b| b.allies.players.iter().chain(&b.enemies.players)).find(|p| p.account_id.as_deref() == Some(&q.account));
    pen.cut(&him.map(Player::shown_name).unwrap_or_default(), x + INSET, y + S1 + base(LH, grid::NOTE), w - 2.0 * INSET, Align::Left, (grid::NOTE, 400, MUTE));
    for (i, tag) in tags.iter().enumerate() {
        let r = Rect::new(x + S1, y + S1 + LH + ITEM * i as f32, w - 2.0 * S1, ITEM);
        let (hit, on) = (Hit::QuickTag(i), on(tag));
        if v.hover == Some(hit) {
            pen.fill(r.x, r.y, r.w, r.h, 5.0, HOVER);
        }
        let ink = if on { (TEXT, 600, NOTE) } else { ink };
        let (label, _) = fit_tag(pen, tag_text(tag), w - S3 - TICK - 2.0 * INSET, ink);
        pen.put(&label, x + INSET, r.y + base(ITEM, TEXT), Align::Left, ink);
        if on {
            pen.item(Kind::Icon { icon: Icon::Tick, rect: Rect::new(x + w - INSET - TICK, r.y + (ITEM - TICK) / 2.0, TICK, TICK), color: NOTE, rotation: 0.0 });
        }
        pen.next();
        pen.hit(r, hit);
    }
    // whatever else is clicked closes it; what is under it stays known, for a right click on the next player
    pen.hits.push((Rect::new(0.0, 0.0, v.size.0, v.size.1), Hit::NavDismiss));
    pen.hits.extend(under);
}

/// The top of row `i` in the card.
fn slot(i: usize) -> f32 {
    CAPTION * if i < IN_MENU { 1.0 } else { 2.0 } + TAG * i as f32
}

/// The ground of a row that is dragged or pointed at; `feel` finds the dragged one by it.
pub(super) fn ground(r: Rect) -> Rect {
    Rect::new(r.x + S2, r.y, r.w - 2.0 * S2, r.h)
}

/// Which row of `n` the one dragged `dy` down from `from` is over.
pub(crate) fn landing(from: usize, dy: f32, n: usize) -> usize {
    let far = |i: &usize| (slot(*i) - slot(from) - dy).abs();
    (0..n).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(from)
}

/// 标签: what the order is for, then the tags in it, each with how many have it, and ＋新标签. The one dragged follows the
/// pointer, the others make room where it would land.
pub(super) fn page(pen: &mut Pen, v: &View, notes: &Notes, index: &notebook::BookIndex, y: f32) -> f32 {
    let ((left, width), (x, end)) = ((pen.pane.0, pen.pane.1 - pen.pane.0), pen.edges());
    let mut y = y;
    pen.section("tags-said");
    for (text, ink) in [
        ("按住一行上下拖就能排序。顺序影响：", (TEXT, 600, INK)),
        ("1. 阵容里右键玩家，弹出最上面 5 个标签", (TEXT, 400, EVEN)),
        ("2. 一个人有几个标签时，阵容的小牌子写最靠上的那个", (TEXT, 400, EVEN)),
        ("3. 点开玩家后的标签、名单里的分组，都照这个顺序排", (TEXT, 400, EVEN)),
        ("只管显示，不影响评分和胜率。", (TEXT, 400, MUTE)),
    ] {
        for line in wrap(&crate::lang::t(text), end - x, &|t| pen.wide(t, ink)) {
            pen.put(&line, x, y + base(LH, TEXT), Align::Left, ink);
            y += LH;
        }
    }
    let top = y + S3;
    let tags: Vec<&str> = notes.offered().collect();
    let n = tags.len();
    let rows = if n > 0 { slot(n - 1) + TAG } else { 0.0 };
    pen.section("tags");
    pen.fill(left, top, width, rows + ROW, RADIUS, WHITE);
    let caption = |pen: &mut Pen, text: &str, at: f32| pen.text(text, x, top + at + S2 + base(LH_NOTE, grid::NOTE), Align::Left, (grid::NOTE, 400, MUTE));
    if n > 0 {
        caption(pen, "右键菜单里有这几个", 0.0);
    }
    if n > IN_MENU {
        pen.hairline(left, top + slot(IN_MENU) - CAPTION, width);
        caption(pen, "这些点开玩家后才能贴", slot(IN_MENU) - CAPTION);
    }
    let drag = v.tag_drag.filter(|d| d.0 < n).map(|(from, dy)| (from, dy, landing(from, dy, n)));
    let row = |pen: &mut Pen, i: usize, at: f32, lifted: bool| {
        let r = Rect::new(left, top + at, width, TAG);
        let (hit, del) = (Hit::TagRow(i), Hit::TagDrop(i));
        if lifted {
            let g = ground(r);
            pen.fill(g.x, g.y, g.w, g.h, RADIUS, WHITE);
            pen.item(Kind::Border { rect: g, radius: RADIUS, color: NOTE, width: 1.5 });
        } else if drag.is_none() && (v.hover == Some(hit) || v.hover == Some(del)) {
            let g = ground(r);
            pen.fill(g.x, g.y, g.w, g.h, RADIUS, HOVER);
        }
        // the grip
        for k in 0..3 {
            pen.fill(x, r.y + 14.0 + 5.0 * k as f32, GRIP, 1.5, 0.0, if lifted { NOTE } else { MUTE });
        }
        let quiet = (grid::NOTE, 400, if v.hover == Some(del) && drag.is_none() { THEM } else { MUTE });
        let dw = pen.width("删除", quiet);
        let count = index.sections.iter().find(|s| s.key.as_deref() == Some(tags[i])).map_or(0, |s| s.count);
        let count = format!("{count} 人");
        let ink = (grid::NOTE, 600, WHITE);
        let at = x + GRIP + S3;
        let room = end - dw - S4 - pen.wide(&count, (grid::NOTE, 400, MUTE)) - S3 - at - 2.0 * S2;
        let (text, tw) = fit_tag(pen, tag_text(tags[i]), room, ink);
        let w = tw + 2.0 * S2;
        pen.fill(at, r.y + S2, w, LH, 4.0, NOTE);
        let line = r.y + base(TAG, grid::NOTE);
        pen.put(&text, at + w / 2.0, line, Align::Center, ink);
        pen.text("删除", end, line, Align::Right, quiet);
        pen.text(&count, end - dw - S4, line, Align::Right, (grid::NOTE, 400, MUTE));
        // before the row: 删除 is not where it is dragged by
        pen.hit(Rect::new(end - dw - S2, r.y, dw + 2.0 * S2, TAG), del);
        pen.hit(r, hit);
        pen.next();
    };
    for i in 0..n {
        let at = match drag {
            Some((from, ..)) if i == from => continue,
            // its place among the others, and one further from where the dragged one would land
            Some((from, _, to)) => {
                let k = i - usize::from(i > from);
                k + usize::from(k >= to)
            }
            None => i,
        };
        row(pen, i, slot(at), false);
    }
    if let Some((from, dy, _)) = drag {
        row(pen, from, (slot(from) + dy).clamp(CAPTION, slot(n - 1)), true);
    }
    let add = Rect::new(left, top + rows, width, ROW);
    if n > 0 {
        pen.hairline(left, add.y, width);
    }
    pen.text("＋新标签", x, add.y + base(ROW, TEXT), Align::Left, choice(TEXT, false, v.hover == Some(Hit::TagNew)));
    pen.hit(Rect::new(x - S2, add.y + S2, pen.width("＋新标签", (TEXT, 600, INK)) + 2.0 * S2, 32.0), Hit::TagNew);
    add.bottom()
}
