//! page that has them all in the order they are offered, to drag, add and delete.
use super::notebook::{tag_text, NOTE};
use super::*;
use radar_core::notes::Notes;

/// How many tags the menu has.
pub(super) const IN_MENU: usize = 5;
const ROW: f32 = 40.0;
/// The line over the menu's tags, and the one over the rest.
const CAPTION: f32 = 30.0;

/// Whom the right click was on, by the name he is noted under, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Quick {
    pub account: String,
    pub name: String,
    pub at: (f32, f32),
}

/// His name, then the first tags offered, those he has ticked. At the pointer, or on its other side where the window ends.
pub(super) fn menu(pen: &mut Pen, m: &Model, v: &View, notes: &Notes, q: &Quick) {
    const ITEM: f32 = 34.0;
    let ink = (14.0, 500, INK);
    let tags: Vec<&str> = notes.offered().take(IN_MENU).collect();
    let on = |t: &str| notes.get(&q.account).is_some_and(|n| n.tags.iter().any(|g| g == t));
    let w = tags.iter().map(|t| pen.wide(&tag_text(t), ink)).fold(84.0f32, f32::max) + 56.0;
    let h = 28.0 + ITEM * tags.len() as f32 + 4.0;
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
    pen.cut(&him.map(Player::shown_name).unwrap_or_default(), x + 14.0, y + 4.0 + base(24.0, 12.0), w - 28.0, Align::Left, (12.0, 500, MUTE));
    for (i, tag) in tags.iter().enumerate() {
        let r = Rect::new(x + 4.0, y + 28.0 + ITEM * i as f32, w - 8.0, ITEM);
        let (hit, on) = (Hit::QuickTag(i), on(tag));
        if v.hover == Some(hit) {
            pen.fill(r.x, r.y, r.w, r.h, 5.0, HOVER);
        }
        pen.put(&tag_text(tag), x + 14.0, r.y + base(ITEM, 14.0), Align::Left, if on { (14.0, 600, NOTE) } else { ink });
        if on {
            pen.item(Kind::Icon { icon: Icon::Tick, rect: Rect::new(r.right() - 24.0, r.y + 10.0, 14.0, 14.0), color: NOTE, rotation: 0.0 });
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
    CAPTION * if i < IN_MENU { 1.0 } else { 2.0 } + ROW * i as f32
}

/// Which row of `n` the one dragged `dy` down from `from` is over.
pub(crate) fn landing(from: usize, dy: f32, n: usize) -> usize {
    let far = |i: &usize| (slot(*i) - slot(from) - dy).abs();
    (0..n).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(from)
}

/// 标签: what the order is for, then the tags in it, each with how many have it, and ＋新标签. The one dragged follows the
/// pointer, the others make room where it would land.
pub(super) fn page(pen: &mut Pen, v: &View, notes: &Notes, index: &notebook::BookIndex, y: f32) -> f32 {
    let (left, width) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let mut y = y;
    pen.section("tags-said");
    for (text, ink) in [
        ("按住一行上下拖就能排序。顺序影响：", (14.0, 600, INK)),
        ("1. 阵容里右键玩家，弹出最上面 5 个标签", (14.0, 400, EVEN)),
        ("2. 一个人有几个标签时，阵容的小牌子写最靠上的那个", (14.0, 400, EVEN)),
        ("3. 点开玩家后的标签、名单里的分组，都照这个顺序排", (14.0, 400, EVEN)),
        ("只管显示，不影响评分和胜率。", (14.0, 400, MUTE)),
    ] {
        for line in wrap(&crate::lang::t(text), width - 4.0, &|t| pen.wide(t, ink)) {
            pen.put(&line, left + 2.0, y + base(22.0, 14.0), Align::Left, ink);
            y += 22.0;
        }
    }
    let top = y + 10.0;
    let tags: Vec<&str> = notes.offered().collect();
    let n = tags.len();
    let rows = if n > 0 { slot(n - 1) + ROW } else { 0.0 };
    pen.section("tags");
    pen.fill(left, top, width, rows + 44.0, 8.0, WHITE);
    let caption = |pen: &mut Pen, text: &str, at: f32| pen.text(text, left + 16.0, top + at + 4.0 + base(CAPTION - 4.0, 12.0), Align::Left, (12.0, 600, MUTE));
    if n > 0 {
        caption(pen, "右键菜单里有这几个", 0.0);
    }
    if n > IN_MENU {
        pen.hairline(left + 16.0, top + slot(IN_MENU) - CAPTION, width - 32.0);
        caption(pen, "这些点开玩家后才能贴", slot(IN_MENU) - CAPTION);
    }
    let drag = v.tag_drag.filter(|d| d.0 < n).map(|(from, dy)| (from, dy, landing(from, dy, n)));
    let row = |pen: &mut Pen, i: usize, at: f32, lifted: bool| {
        let r = Rect::new(left, top + at, width, ROW);
        let (hit, del) = (Hit::TagRow(i), Hit::TagDrop(i));
        if lifted {
            pen.fill(r.x + 6.0, r.y, r.w - 12.0, r.h, 8.0, WHITE);
            pen.item(Kind::Border { rect: Rect::new(r.x + 6.0, r.y, r.w - 12.0, r.h), radius: 8.0, color: NOTE, width: 1.5 });
        } else if drag.is_none() && (v.hover == Some(hit) || v.hover == Some(del)) {
            pen.fill(r.x + 6.0, r.y, r.w - 12.0, r.h, 8.0, HOVER);
        }
        // the grip
        for k in 0..3 {
            pen.fill(r.x + 18.0, r.y + 14.0 + 5.0 * k as f32, 12.0, 1.5, 0.0, if lifted { NOTE } else { MUTE });
        }
        let text = tag_text(tags[i]);
        let ink = (13.0, 600, WHITE);
        let w = pen.wide(&text, ink) + 16.0;
        pen.fill(r.x + 42.0, r.y + 8.0, w, 24.0, 4.0, NOTE);
        pen.put(&text, r.x + 42.0 + w / 2.0, r.y + 8.0 + base(24.0, 13.0), Align::Center, ink);
        let quiet = (13.0, 500, if v.hover == Some(del) && drag.is_none() { THEM } else { MUTE });
        let dw = pen.width("删除", quiet);
        pen.text("删除", r.right() - 16.0, r.y + base(ROW, 13.0), Align::Right, quiet);
        let count = index.sections.iter().find(|s| s.key.as_deref() == Some(tags[i])).map_or(0, |s| s.count);
        pen.text(&format!("{count} 人"), r.right() - 16.0 - dw - 20.0, r.y + base(ROW, 13.0), Align::Right, (13.0, 400, MUTE));
        // before the row: 删除 is not where it is dragged by
        pen.hit(Rect::new(r.right() - 16.0 - dw - 8.0, r.y, dw + 16.0, ROW), del);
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
    let add = Rect::new(left, top + rows, width, 44.0);
    if n > 0 {
        pen.hairline(left + 16.0, add.y, width - 32.0);
    }
    pen.text("＋新标签", left + 16.0, add.y + base(44.0, 14.0), Align::Left, choice(14.0, false, v.hover == Some(Hit::TagNew)));
    pen.hit(Rect::new(left + 8.0, add.y + 6.0, pen.width("＋新标签", (14.0, 600, INK)) + 16.0, 32.0), Hit::TagNew);
    add.bottom()
}
