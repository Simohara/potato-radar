//! of everyone noted, with 导入好友分组.
use super::*;
use radar_core::notes::{Line, Notes, QUICK};

/// 小本本's colour: its chips ticked, and the sticker.
pub(super) const NOTE: Color = Color::hex(0x0e7c86, 1.0);
const CHIP_INK: (f32, u16) = (grid::NOTE, 600);
/// From one row of chips to the next.
const CHIP_STEP: f32 = LH + S2;
/// The ＋记一条 box, and a line.
const LINE_H: f32 = LH + S1;
/// Lines shown before 展开全部.
const SHOWN: usize = 5;
/// A person of the page's list, with his newest line and without one, and how many appear under 最近.
const PERSON: f32 = S2 + LH + LH_NOTE + S2;
const PERSON_SHORT: f32 = 36.0;
pub(crate) const RECENT: usize = 10;

/// A tag as drawn: the quick ones are the program's words and go into the window's language, the user's stay his.
pub(super) fn tag_text(tag: &str) -> String {
    if QUICK.contains(&tag) { crate::lang::t(tag).into_owned() } else { tag.to_string() }
}

/// Only shorten a tag on screen. Keep its ending so groups with a common prefix can still be told apart.
pub(super) fn fit_tag(pen: &Pen, text: String, room: f32, ink: Ink) -> (String, f32) {
    let width = pen.wide(&text, ink);
    if width <= room {
        return (text, width);
    }
    let tail = text.char_indices().rev().take(6).map(|(i, _)| &text[i..]).take_while(|s| pen.wide(s, ink) <= room * 0.5).last().unwrap_or("");
    let head = pen.ellipsis_raw(&text, (room - pen.wide(tail, ink)).max(0.0), ink);
    let label = format!("{head}{tail}");
    let width = pen.wide(&label, ink);
    (label, width)
}

/// `12-17 · 蜜蜂 · 衣阿华`: when a line was written, and in which battle, as far as known.
pub(super) fn meta(pen: &Pen, l: &Line) -> String {
    let day = crate::recent::local_date(l.at);
    let map = (!l.map.is_empty()).then(|| crate::battle::map_name(&l.map, pen.maps));
    let ship = (!l.ship_name.is_empty()).then(|| crate::battle::local_ship_name_for(&l.ship, pen.zh, l.lesta).unwrap_or(&l.ship_name).to_string());
    [Some(day[5..].to_string()), map, ship].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Where the tags to tick go, flowing over `width` from (0, 0), the chip that makes one last; and how high they are.
fn chips(pen: &Pen, choices: &[&str], width: f32) -> (Vec<(Rect, String)>, f32) {
    let (mut x, mut y, mut at) = (0.0, 0.0, Vec::new());
    for text in choices.iter().map(|t| tag_text(t)).chain([crate::lang::t("＋自定义").into_owned()]) {
        let (text, tw) = fit_tag(pen, text, width - 2.0 * S2, (CHIP_INK.0, CHIP_INK.1, INK));
        let w = tw + 2.0 * S2;
        if x > 0.0 && x + w > width {
            (x, y) = (0.0, y + CHIP_STEP);
        }
        at.push((Rect::new(x, y, w, LH), text));
        x += w + S2;
    }
    (at, y + LH)
}

/// How many of his lines are on show, and whether there are more than `SHOWN`.
fn shown(notes: &Notes, account: &str, all: bool) -> (usize, bool) {
    let n = notes.get(account).map_or(0, |n| n.lines.len());
    (if all { n } else { n.min(SHOWN) }, n > SHOWN)
}

/// How high `panel` is over `width`.
pub(super) fn panel_height(pen: &Pen, notes: &Notes, account: &str, width: f32, all: bool) -> f32 {
    let (_, high) = chips(pen, &notes.choices(account), width);
    let (lines, more) = shown(notes, account, all);
    let drop = usize::from(notes.get(account).is_some());
    high + S2 + LINE_H + S1 + (lines + usize::from(more) + drop) as f32 * LINE_H
}

/// His tags to tick, ＋记一条, then his lines newest first: grey date · map · ship, what was written (a click opens the
/// system's box on it, app/input.rs; blank takes it away), ✕; past five, 展开全部(n). All its texts stand on `x` and
/// `x + width`, the boxes under a line of text reach `S2` past them. Returns its bottom.
pub(super) fn panel(pen: &mut Pen, v: &View, notes: &Notes, account: &str, x: f32, y: f32, width: f32) -> f32 {
    let note = notes.get(account);
    let choices = notes.choices(account);
    let (at, high) = chips(pen, &choices, width);
    let on = |t: &str| note.is_some_and(|n| n.tags.iter().any(|g| g == t));
    for (i, (r, text)) in at.into_iter().enumerate() {
        let r = Rect::new(x + r.x, y + r.y, r.w, r.h);
        let (hit, ticked) = match choices.get(i) {
            Some(t) => (Hit::NoteTag(i), on(t)),
            None => (Hit::NoteMake, false),
        };
        let hover = v.hover == Some(hit);
        let (ground, ink) = match (ticked, hit) {
            (true, _) => (NOTE, WHITE),
            (false, Hit::NoteMake) => (Color { a: if hover { 0.12 } else { 0.06 }, ..INK }, MUTE),
            _ => (Color { a: if hover { 0.18 } else { 0.08 }, ..NOTE }, NOTE),
        };
        pen.fill(r.x, r.y, r.w, r.h, 4.0, ground);
        pen.put(&text, r.x + r.w / 2.0, r.y + base(LH, CHIP_INK.0), Align::Center, (CHIP_INK.0, CHIP_INK.1, ink));
        pen.hit(r, hit);
    }
    let add = Rect::new(x - S2, y + high + S2, width + 2.0 * S2, LINE_H);
    pen.fill(add.x, add.y, add.w, add.h, 4.0, if v.hover == Some(Hit::NoteAdd) { WHITE } else { Color { a: 0.7, ..WHITE } });
    pen.ell("＋记一条", x, add.y + base(add.h, TEXT), width, Align::Left, (TEXT, 400, MUTE));
    pen.hit(add, Hit::NoteAdd);
    let mut y = add.bottom() + S1;
    let (count, more) = shown(notes, account, v.note_all);
    let grey = (grid::NOTE, 400, MUTE);
    // what was written starts on one edge too, clear of the widest date
    let most = (width * 0.44).min(240.0);
    let from = x + S3 + note.into_iter().flat_map(|n| &n.lines).take(count).map(|l| pen.wide(&meta(pen, l), grey)).fold(0.0, f32::max).min(most);
    for (i, l) in note.into_iter().flat_map(|n| &n.lines).take(count).enumerate() {
        let (edit, del) = (Hit::NoteEdit(i), Hit::NoteDel(i));
        let row = Rect::new(x - S2, y, width + S2 - S6, LINE_H);
        if v.hover == Some(edit) {
            pen.fill(row.x, row.y, row.w, row.h, 4.0, Color { a: 0.7, ..WHITE });
        }
        let baseline = y + base(LINE_H, TEXT);
        let said = meta(pen, l);
        pen.cut(&said, x, baseline, most, Align::Left, grey);
        pen.cut(&l.text, from, baseline, row.right() - S1 - from, Align::Left, (TEXT, 400, INK));
        pen.hit(row, edit);
        pen.put("✕", x + width, baseline, Align::Right, (grid::NOTE, 400, if v.hover == Some(del) { THEM } else { MUTE }));
        pen.hit(Rect::new(x + width - LH_NOTE, y + S1, S6, LH_NOTE), del);
        y += LINE_H;
    }
    if more {
        let n = note.map_or(0, |n| n.lines.len());
        let text = if v.note_all { crate::lang::t("收起").into_owned() } else { format!("{}({n})", crate::lang::t("展开全部")) };
        let ink = (grid::NOTE, 400, if v.hover == Some(Hit::NoteAll) { INK } else { LINK });
        let w = pen.wide(&text, ink);
        pen.put(&text, x, y + base(LINE_H, ink.0), Align::Left, ink);
        pen.hit(Rect::new(x - S1, y, w + S2, LINE_H), Hit::NoteAll);
        y += LINE_H;
    }
    if note.is_some() {
        let ink = (grid::NOTE, 400, if v.hover == Some(Hit::BookDropPerson) { THEM } else { MUTE });
        let w = pen.width("从小本本删除", ink);
        pen.text("从小本本删除", x, y + base(LINE_H, ink.0), Align::Left, ink);
        pen.hit(Rect::new(x - S1, y, w + S2, LINE_H), Hit::BookDropPerson);
        y += LINE_H;
    }
    y
}

/// Candidate target tags for a WatchList import category: the original label first, then `notes.offered()`,
/// then the current custom target if different. Built-in `QUICK` tags keep their canonical key.
pub(crate) fn target_choices<'a>(notes: &'a Notes, orig: &'a str, current: &'a str) -> Vec<&'a str> {
    let mut all: Vec<&str> = Vec::new();
    let mut push = |t: &'a str| {
        if !t.is_empty() && !all.contains(&t) {
            all.push(t);
        }
    };
    push(orig);
    for t in notes.offered() {
        push(t);
    }
    push(current);
    all
}

/// 导入选中的, its right edge at `right`.
fn take(pen: &mut Pen, v: &View, right: f32, top: f32) {
    let ink = (TEXT, 600, WHITE);
    let w = pen.width("导入选中的", ink) + 2.0 * S4;
    let r = Rect::new(right - w, top, w, TAKE_H);
    let ground = if v.pick == 0 { Color { a: 0.3, ..INK } } else if v.hover == Some(Hit::Take) { EVEN } else { NOTE };
    pen.fill(r.x, r.y, r.w, r.h, 6.0, ground);
    pen.text("导入选中的", r.x + r.w / 2.0, r.y + base(TAKE_H, ink.0), Align::Center, ink);
    pen.hit(r, Hit::Take);
}
const TAKE_H: f32 = 32.0;

/// The groups read from the game (or ApeRadar WatchList), each with how many are in it, to tick; then 导入选中的.
/// When `d.found_targets` is populated (WatchList import), each category row also lets the user pick which tag to
/// import it as (including existing `QUICK` / custom tags or a new custom tag). Returns its bottom.
fn picker(pen: &mut Pen, d: &Lists, v: &View, notes: &Notes, left: f32, y: f32, width: f32) -> f32 {
    if !d.found_targets.is_empty() {
        return watchlist_picker(pen, d, v, notes, left, y, width);
    }
    let (x0, room) = (left + INSET, width - 2.0 * INSET);
    let ink = (CHIP_INK.0, CHIP_INK.1, INK);
    let (mut rects, mut x, mut row) = (Vec::new(), 0.0, 0.0);
    for g in d.found.iter().take(32) {
        let count = format!(" {}", g.people.len());
        let (label, _) = fit_tag(pen, g.tag.clone(), room - 2.0 * S2 - pen.wide(&count, ink), ink);
        let label = label + &count;
        let w = pen.wide(&label, ink) + 2.0 * S2;
        if x > 0.0 && x + w > room {
            (x, row) = (0.0, row + CHIP_STEP);
        }
        rects.push((Rect::new(x0 + x, row, w, LH), label));
        x += w + S2;
    }
    let button = y + S3 + row + LH + S3;
    let high = button + TAKE_H + S3 - y;
    pen.fill(left, y, width, high, RADIUS, WHITE);
    for (i, (r, l)) in rects.iter().enumerate() {
        let r = Rect::new(r.x, y + S3 + r.y, r.w, r.h);
        let (hit, ticked) = (Hit::Group(i), v.pick & (1 << i) != 0);
        let a = if v.hover == Some(hit) { 0.18 } else { 0.08 };
        let (ground, color) = if ticked { (NOTE, WHITE) } else { (Color { a, ..NOTE }, NOTE) };
        pen.fill(r.x, r.y, r.w, r.h, 4.0, ground);
        pen.put(l, r.x + r.w / 2.0, r.y + base(LH, CHIP_INK.0), Align::Center, (CHIP_INK.0, CHIP_INK.1, color));
        pen.hit(r, hit);
    }
    take(pen, v, x0 + room, button);
    y + high
}

/// WatchList group picker: one row per category with toggle chip on the left and clickable target-tag selector on the right.
fn watchlist_picker(pen: &mut Pen, d: &Lists, v: &View, notes: &Notes, left: f32, y: f32, width: f32) -> f32 {
    let (x0, room) = (left + INSET, width - 2.0 * INSET);
    // the chips of an open drawer, `S2` inside it
    let drawer = (room - 2.0 * S2).max(80.0);
    let count = d.found.len().min(32);
    // Measure total height first so we can draw the white card background before its contents.
    let mut row_drawer_h = Vec::with_capacity(count);
    let mut content_h = S3;
    for i in 0..count {
        content_h += CHIP_STEP;
        let dh = if v.map_open == Some(i) {
            let cur = d.found_targets.get(i).map(String::as_str).unwrap_or(d.found[i].tag.as_str());
            let list = target_choices(notes, &d.found[i].tag, cur);
            let (_, ch) = chips(pen, &list, drawer);
            ch + 3.0 * S2
        } else {
            0.0
        };
        row_drawer_h.push(dh);
        content_h += dh;
    }
    let button = y + content_h + S1;
    let high = button + TAKE_H + S3 - y;
    pen.fill(left, y, width, high, RADIUS, WHITE);

    let mut cur_y = y + S3;
    let chip_ink = (CHIP_INK.0, CHIP_INK.1, INK);
    let arrow_w = pen.wide("→", (grid::NOTE, 400, MUTE));
    for (i, g) in d.found.iter().take(count).enumerate() {
        let label = format!("{} {}", g.tag, g.people.len());
        let lw = pen.wide(&label, chip_ink) + 2.0 * S2;
        let gr = Rect::new(x0, cur_y, lw, LH);
        let (ghit, ticked) = (Hit::Group(i), v.pick & (1 << i) != 0);
        let ga = if v.hover == Some(ghit) { 0.18 } else { 0.08 };
        let (gground, gcolor) = if ticked { (NOTE, WHITE) } else { (Color { a: ga, ..NOTE }, NOTE) };
        pen.fill(gr.x, gr.y, gr.w, gr.h, 4.0, gground);
        pen.put(&label, gr.x + gr.w / 2.0, gr.y + base(LH, CHIP_INK.0), Align::Center, (CHIP_INK.0, CHIP_INK.1, gcolor));
        pen.hit(gr, ghit);

        let arrow_x = gr.right() + S2;
        pen.put("→", arrow_x, cur_y + base(LH, grid::NOTE), Align::Left, (grid::NOTE, 400, MUTE));

        let target = d.found_targets.get(i).map(String::as_str).unwrap_or(g.tag.as_str());
        let open = v.map_open == Some(i);
        let remapped = target != g.tag;
        let tx = arrow_x + arrow_w + S2;
        let tlabel = format!("{} {}", tag_text(target), if open { "▴" } else { "▾" });
        let (tlabel, tw) = fit_tag(pen, tlabel, (x0 + room - tx).max(40.0) - 2.0 * S2, chip_ink);
        let tr = Rect::new(tx, cur_y, tw + 2.0 * S2, LH);
        let mhit = Hit::MapTag(i);
        let mhover = v.hover == Some(mhit);
        let (tground, tcolor) = if open || remapped {
            (Color { a: if mhover { 0.22 } else { 0.12 }, ..NOTE }, NOTE)
        } else {
            (Color { a: if mhover { 0.12 } else { 0.06 }, ..INK }, INK)
        };
        pen.fill(tr.x, tr.y, tr.w, tr.h, 4.0, tground);
        pen.put(&tlabel, tr.x + tr.w / 2.0, tr.y + base(LH, CHIP_INK.0), Align::Center, (CHIP_INK.0, CHIP_INK.1, tcolor));
        pen.hit(tr, mhit);

        cur_y += CHIP_STEP;
        if open {
            let dh = row_drawer_h[i];
            pen.fill(x0, cur_y, drawer + 2.0 * S2, dh - S2, 6.0, HOVER);
            let list = target_choices(notes, &g.tag, target);
            let (at, _) = chips(pen, &list, drawer);
            for (j, (r, text)) in at.into_iter().enumerate() {
                let r = Rect::new(x0 + S2 + r.x, cur_y + 6.0 + r.y, r.w, r.h);
                let (hit, selected) = match list.get(j) {
                    Some(t) => (Hit::PickTarget(i, j), *t == target),
                    None => (Hit::PickTargetCustom(i), false),
                };
                let hover = v.hover == Some(hit);
                let (ground, ink) = match (selected, hit) {
                    (true, _) => (NOTE, WHITE),
                    (false, Hit::PickTargetCustom(_)) => (Color { a: if hover { 0.12 } else { 0.06 }, ..INK }, MUTE),
                    _ => (Color { a: if hover { 0.18 } else { 0.08 }, ..NOTE }, NOTE),
                };
                pen.fill(r.x, r.y, r.w, r.h, 4.0, ground);
                pen.put(&text, r.x + r.w / 2.0, r.y + base(LH, CHIP_INK.0), Align::Center, (CHIP_INK.0, CHIP_INK.1, ink));
                pen.hit(r, hit);
            }
            cur_y += dh;
        }
    }

    take(pen, v, x0 + room, button);
    y + high
}

pub(super) const MOD_WARNS: [&str; 2] = ["装好后要重启游戏，否则插件不会加载。", "插件每次开游戏、进港后只读一次名单，之后不再读：游戏里改了好友或分组，重启游戏后才算。"];

/// What the shared confirm window says (already in the window's language): title, body paragraphs, optional red
/// warnings, two buttons (the second blank: only one), and whether to show `d.mod_at`.
fn ask_content(d: &Lists, store: bool, ask: Ask) -> (String, Vec<String>, Vec<String>, [&'static str; 2], bool) {
    let t = |s: &str| crate::lang::t(s).into_owned();
    match ask {
        Ask::Notes if store => (
            t("手动安装好友分组插件"),
            vec![
                t("微软商店版不会向游戏目录写入或删除任何文件。导入好友分组需要由你手动放入只读好友插件："),
                t("1. 点下方「打开插件文件夹」，将里面的 PotatoRadarFriends 文件夹复制到下面显示的 PnFMods 目录（没有 res_mods\\PnFMods 时手动新建；若 res_mods 下没有 PnFModsLoader.py，把同目录的空文件 PnFModsLoader.py 一并放进 res_mods）。"),
                t("2. 重启游戏并进港一次，再回来点「导入好友分组」。不再使用时请手动删除游戏目录里的 PotatoRadarFriends。"),
            ],
            MOD_WARNS.into_iter().map(t).collect(),
            ["打开插件文件夹", "取消"],
            true,
        ),
        Ask::Notes => (
            t("装好友分组插件"),
            vec![
                t("导入好友分组要往游戏里装一个只读的小插件：它只读好友、分组和黑名单，写进它自己的文件夹，不改游戏别的东西。"),
                t("读到名单后插件自动删掉(开着主播模式时留给主播模式用)，下次导入要重新装。"),
            ],
            MOD_WARNS.into_iter().map(t).collect(),
            ["装", "不装"],
            true,
        ),
        Ask::Streamer if store => {
            let mut says = vec![
                t("别人的名字从下一局起显示成编号，不用重启游戏。"),
                t("编号规则同步游戏里主播插件「主播福音-屏蔽全场id」的设置(名字前缀，本人、车队、军团改不改名)，每局开局读一次；没装它就按它的默认规则。"),
                t("微软商店版不会向游戏目录写入或删除任何文件，不装好友插件也能正常隐藏 ID。如需让好友保留真名，请点击下方按钮打开插件文件夹，手动将 PotatoRadarFriends 复制到下面显示的 PnFMods 目录并重启游戏进港（不用时手动删除）。"),
            ];
            if d.mod_in {
                says.pop();
                says.push(t("已在游戏目录检测到只读好友插件，开启后好友将按规则保留真名。微软商店版不会修改或删除游戏目录文件。"));
            }
            let warns = if d.mod_in { Vec::new() } else { MOD_WARNS.into_iter().map(t).collect() };
            let yes = if d.mod_in { "启用" } else { "启用并打开文件夹" };
            (t("打开主播模式"), says, warns, [yes, "取消"], !d.mod_in)
        }
        Ask::Streamer => (
            t("打开主播模式"),
            vec![
                t("别人的名字从下一局起显示成编号，不用重启游戏。"),
                t("编号规则同步游戏里主播插件「主播福音-屏蔽全场id」的设置(名字前缀，本人、车队、军团改不改名)，每局开局读一次；没装它就按它的默认规则。"),
                t("好友要照常显示真名，得往游戏里装一个只读的小插件：它只读好友，写进它自己的文件夹，不改游戏别的东西。取消勾选会删掉它，小本本要用的除外。"),
            ],
            MOD_WARNS.into_iter().map(t).collect(),
            ["装并打开", "取消"],
            true,
        ),
        Ask::DropTag => {
            let raw = d.drop_tag.unwrap_or("");
            let name = tag_text(raw);
            let (mut lost, mut left) = (0usize, 0usize);
            for n in d.notes.into_iter().flat_map(|ns| ns.people.values()) {
                if n.tags.iter().any(|t| t == raw) {
                    lost += 1;
                    if n.tags.iter().all(|t| t == raw) && n.lines.is_empty() {
                        left += 1;
                    }
                }
            }
            let lost_s = lost.to_string();
            let first = if lost == 0 {
                crate::lang::fmt("没有人贴着「{}」。", &[&name])
            } else if left > 0 {
                let left_s = left.to_string();
                crate::lang::fmt("{} 人会去掉「{}」标签，其中 {} 人没有别的标签和记录，会从小本本删除。", &[&lost_s, &name, &left_s])
            } else {
                crate::lang::fmt("{} 人会去掉「{}」标签，没人会从小本本删除。", &[&lost_s, &name])
            };
            (
                crate::lang::fmt("删掉标签「{}」", &[&name]),
                [first, t("以后贴标签时不再列出它，想要就再新建一个同名的。")]
                    .into_iter()
                    .chain((lost > 0).then(|| t("删了没法撤销，只能从之前「导出数据」的备份里恢复。")))
                    .collect(),
                Vec::new(),
                ["删除", "取消"],
                false,
            )
        }
        Ask::DropPerson(id) => {
            let note = d.notes.and_then(|ns| ns.get(&id.to_string()));
            let name = note.filter(|n| !n.name.is_empty()).map_or_else(|| id.to_string(), |n| n.name.clone());
            let (tags, lines) = note.map_or((0, 0), |n| (n.tags.len(), n.lines.len()));
            let (tags_s, lines_s) = (tags.to_string(), lines.to_string());
            (
                crate::lang::fmt("从小本本删除 {}", &[&name]),
                vec![
                    crate::lang::fmt("会删掉他的全部 {} 个标签和 {} 条记录，把他从小本本删除。", &[&tags_s, &lines_s]),
                    t("删了没法撤销，只能从之前「导出数据」的备份里恢复。"),
                ],
                Vec::new(),
                ["删除", "取消"],
                false,
            )
        }
        Ask::NotSaved => (
            t("小本本没存上"),
            vec![
                t("刚才的改动没写进硬盘，小本本会退回硬盘里存着的内容，要的话请再记一次。"),
                t("一直存不上，就看看数据目录里的 notes.json 和 notes.lock 是不是只读，或者正被别的程序占着。"),
            ],
            Vec::new(),
            ["知道了", ""],
            false,
        ),
    }
}

/// The shared confirm window (`View::mod_ask`): mod install asks, 小本本 deletes and its failed writes. Over everything else.
pub(super) fn ask_mod(pen: &mut Pen, d: &Lists, v: &View) {
    let Some(ask) = v.mod_ask else { return };
    let (title, says, warns, [yes, no], show_path) = ask_content(d, v.store, ask);
    pen.cover();
    pen.section("mod-ask");
    let (w, h) = v.size;
    let bg_a = anim::ease_at(&anim::MODAL_BG, v.fx.modal, anim::MODAL_BG_D);
    let card_s = anim::ease_at(&anim::MODAL_CARD, v.fx.modal, anim::MODAL_CARD_D);
    let card_a = anim::ease_at(&anim::PAGE_FADE, v.fx.modal, anim::MODAL_BG_D);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });
    // wider in a wider window: fewer lines
    let wide = (w - 48.0).clamp(520.0, 680.0);
    const BUTTON: f32 = 36.0;
    let room = wide - 2.0 * S6;
    let say = (TEXT, 400, INK);
    let warn = (TEXT, 400, THEM);
    let first: Vec<Vec<String>> = says.iter().map(|s| wrap(s, room, &|t| pen.wide(t, say))).collect();
    let warns: Vec<Vec<String>> = warns.iter().map(|s| wrap(s, room, &|t| pen.wide(t, warn))).collect();
    let lines = first.iter().chain(&warns).map(Vec::len).sum::<usize>();
    let path_h = if show_path { LH_NOTE } else { 0.0 };
    let height = S6 + LH + S3 + LH * lines as f32 + S2 * (first.len() + warns.len()) as f32 + path_h + S4 + BUTTON + S6;
    // no taller than the window: in a low one the text is cut above the answers, which stay in sight
    let height = height.min(h - 16.0);
    let (left, top) = ((w - wide) / 2.0, ((h - height) / 2.0).max(8.0));
    let (x, right) = (left + S6, left + wide - S6);
    let buttons = top + height - S6 - BUTTON;
    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + wide / 2.0, top + height / 2.0), card_a, |pen| {
        pen.fill(left, top, wide, height, 12.0, WHITE);
        let whole = pen.clip;
        let text = Rect::new(left, top, wide, (buttons - S4 - top).max(0.0));
        pen.item(Kind::PushClip { rect: text, radius: 0.0 });
        pen.clip = super::parts::within(text, whole);
        pen.cut(&title, x, top + S6 + base(LH, TITLE), room, Align::Left, (TITLE, 600, INK));
        let mut at = top + S6 + LH + S3;
        for (lines, ink) in first.iter().map(|l| (l, say)).chain(warns.iter().map(|l| (l, warn))) {
            for line in lines {
                pen.put(line, x, at + base(LH, ink.0), Align::Left, ink);
                at += LH;
            }
            at += S2;
        }
        if show_path {
            pen.ell(d.mod_at, x, at + base(LH_NOTE, grid::NOTE), room, Align::Left, (grid::NOTE, 400, MUTE));
        }
        pen.item(Kind::PopClip);
        pen.clip = whole;
        let (at, mut end) = (buttons, right);
        for (hit, label, main) in [(Hit::ModYes, yes, true), (Hit::ModNo, no, false)].into_iter().filter(|b| !b.1.is_empty()) {
            let ink = (TEXT, 600, if main { WHITE } else { INK });
            let wide = pen.width(label, ink) + 2.0 * S6;
            let r = Rect::new(end - wide, at, wide, BUTTON);
            let hover = v.hover == Some(hit);
            let ground = match (main, hover) {
                (true, false) => INK,
                (true, true) => EVEN,
                (false, false) => Color { a: 0.06, ..INK },
                (false, true) => Color { a: 0.12, ..INK },
            };
            pen.fill(r.x, r.y, r.w, r.h, 6.0, ground);
            pen.text(label, r.x + wide / 2.0, r.y + base(BUTTON, ink.0), Align::Center, ink);
            pen.hit(r, hit);
            end -= wide + S2;
        }
    });
}

/// Foldable section keys on 小本本: each tag anyone has in `Notes::offered()` order (plus any extra tag on someone),
/// then `None` for 未贴标签 if anyone has lines with no tag.
#[cfg(test)]
pub(crate) fn section_keys(notes: &Notes) -> Vec<Option<String>> {
    BookIndex::build(notes).sections.into_iter().map(|s| s.key).collect()
}

fn section_keys_from(notes: &Notes, people: &[(&str, &radar_core::notes::Note)]) -> Vec<Option<String>> {
    let mut present: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut has_untagged = false;
    for n in notes.people.values() {
        if n.tags.is_empty() && !n.lines.is_empty() {
            has_untagged = true;
        }
        for t in &n.tags {
            present.insert(t.as_str());
        }
    }
    let mut out: Vec<Option<String>> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for t in notes.offered() {
        if present.contains(t) && seen.insert(t) {
            out.push(Some(t.to_string()));
        }
    }
    // Only order extra tags (not in offered()) by recency; avoids scanning `people` in the common case.
    if seen.len() < present.len() {
        for (_, n) in people {
            for t in &n.tags {
                if seen.insert(t.as_str()) {
                    out.push(Some(t.clone()));
                }
            }
        }
    }
    if has_untagged {
        out.push(None);
    }
    out
}

/// A row of the list: one line for someone with no lines written (a whole imported group of them stays short; user,
/// 2026-12-18), two with his newest line under the name.
fn row_h(n: &radar_core::notes::Note) -> f32 {
    if n.lines.is_empty() { PERSON_SHORT } else { PERSON }
}

/// Precomputed row entry in a 小本本 section so frame rendering does zero sorting, filtering or `u64` parsing.
#[derive(Clone, Debug)]
pub(crate) struct BookRow {
    pub account: String,
    pub id: u64,
    pub h: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BookSection {
    pub key: Option<String>,
    pub count: usize,
    pub rows: Vec<BookRow>,
    /// Cumulative collapsed heights: `prefix_y[i]` is the top offset of `rows[i]`, `prefix_y[rows.len()]` is total height.
    pub prefix_y: Vec<f32>,
    pub by_id: std::collections::HashMap<u64, usize>,
}

impl BookSection {
    fn new(key: Option<String>) -> Self {
        Self { key, count: 0, rows: Vec::new(), prefix_y: vec![0.0], by_id: std::collections::HashMap::new() }
    }

    fn push(&mut self, account: &str, note: &radar_core::notes::Note) {
        self.count += 1;
        if let Ok(id) = account.parse::<u64>() {
            let h = row_h(note);
            let idx = self.rows.len();
            let next_y = *self.prefix_y.last().unwrap_or(&0.0) + h;
            self.rows.push(BookRow { account: account.to_string(), id, h });
            self.prefix_y.push(next_y);
            self.by_id.entry(id).or_insert(idx);
        }
    }

    fn base_height(&self) -> f32 {
        *self.prefix_y.last().unwrap_or(&0.0)
    }
}

/// Cached sorted & grouped index for 小本本, rebuilt only when `Notes::rev()` changes.
#[derive(Clone, Debug, Default)]
pub(crate) struct BookIndex {
    pub total: usize,
    pub recent: BookSection,
    pub sections: Vec<BookSection>,
}

impl BookIndex {
    pub(crate) fn build(notes: &Notes) -> Self {
        let everyone = notes.recent();
        let total = everyone.len();
        let mut recent = BookSection::new(None);
        for &(acc, n) in &everyone[..total.min(RECENT)] {
            recent.push(acc, n);
        }
        let keys = section_keys_from(notes, &everyone);
        let mut by_tag: std::collections::HashMap<&str, usize> = std::collections::HashMap::with_capacity(keys.len());
        let mut untagged_idx = None;
        for (i, key) in keys.iter().enumerate() {
            match key.as_deref() {
                Some(t) => {
                    by_tag.insert(t, i);
                }
                None => untagged_idx = Some(i),
            }
        }
        let mut sections: Vec<BookSection> = keys.iter().cloned().map(BookSection::new).collect();
        // Track last pushed person index per section so duplicate tags on one person still emit one row.
        let mut last_seen = vec![usize::MAX; sections.len()];
        for (p_idx, &(acc, n)) in everyone.iter().enumerate() {
            if n.tags.is_empty() && !n.lines.is_empty() {
                if let Some(si) = untagged_idx {
                    sections[si].push(acc, n);
                }
            } else {
                for t in &n.tags {
                    if let Some(&si) = by_tag.get(t.as_str())
                        && last_seen[si] != p_idx
                    {
                        last_seen[si] = p_idx;
                        sections[si].push(acc, n);
                    }
                }
            }
        }
        Self { total, recent, sections }
    }
}

/// How much an opened person takes under his row: the panel, `S2` over and under it.
fn opened_h(pen: &Pen, notes: &Notes, note_all: bool, account: &str, width: f32) -> f32 {
    S2 + panel_height(pen, notes, account, width - 2.0 * INSET, note_all) + S2
}

fn rows_height_sec(pen: &Pen, notes: &Notes, note_all: bool, open_id: Option<u64>, sec: &BookSection, width: f32, open_t: f32) -> f32 {
    let extra = open_id
        .and_then(|id| sec.by_id.get(&id).copied())
        .map_or(0.0, |idx| opened_h(pen, notes, note_all, &sec.rows[idx].account, width) * open_t);
    sec.base_height() + extra
}

#[allow(clippy::too_many_arguments)]
fn draw_rows_sec(pen: &mut Pen, v: &View, notes: &Notes, sec_idx: usize, open_id: Option<u64>, sec: &BookSection, left: f32, right: f32, start_y: f32, first_hairline: bool) -> f32 {
    let open_t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.book_open, anim::DRAWER_OPEN_D);
    let open_a = anim::ease_at(&anim::PAGE_FADE, v.fx.book_open, anim::PAGE_FADE_D);
    let open_pos = open_id.and_then(|id| sec.by_id.get(&id).copied());
    let open_extra = open_pos.map_or(0.0, |idx| opened_h(pen, notes, v.note_all, &sec.rows[idx].account, right - left) * open_t);
    let end_all = start_y + sec.base_height() + open_extra;
    let vis_top = pen.clip.y;
    let vis_bot = pen.clip.bottom() + 0.5;
    if sec.rows.is_empty() || end_all < vis_top || start_y > vis_bot {
        return end_all;
    }
    let row_top = |idx: usize| -> f32 {
        start_y + sec.prefix_y[idx] + if open_pos.is_some_and(|op| idx > op) { open_extra } else { 0.0 }
    };
    let row_end = |idx: usize| -> f32 {
        row_top(idx) + sec.rows[idx].h + if open_pos == Some(idx) { open_extra } else { 0.0 }
    };
    // Binary search for the first row intersecting `[vis_top, vis_bot]`.
    let (mut lo, mut hi) = (0usize, sec.rows.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if row_end(mid) < vis_top {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    for idx in lo..sec.rows.len() {
        let mut y = row_top(idx);
        if y > vis_bot {
            break;
        }
        let row = &sec.rows[idx];
        let Some(n) = notes.get(&row.account) else { continue };
        let is_open = open_pos == Some(idx);
        let rh = row.h;
        let hit = Hit::Book(sec_idx, row.id);
        if first_hairline || idx > 0 {
            pen.hairline(left, y, right - left);
        }
        let r = Rect::new(left, y, right - left, rh);
        if v.hover == Some(hit) || is_open {
            pen.fill(r.x, r.y, r.w, r.h, 8.0, HOVER);
        }
        pen.hit(r, hit);
        let (x, end) = (left + INSET, right - INSET);
        let first = y + if n.lines.is_empty() { (rh - LH) / 2.0 } else { S2 } + base(LH, BODY);
        let count = format!("{} 条", n.lines.len());
        let cw = pen.width(&count, (TEXT, 400, MUTE));
        pen.text(&count, end, first, Align::Right, (TEXT, 400, MUTE));
        let name = if n.name.is_empty() { row.account.as_str() } else { n.name.as_str() };
        let mut at = x + pen.cut(name, x, first, (end - x - cw) * 0.5, Align::Left, (BODY, 600, INK)) + S2;
        for tag in &n.tags {
            let text = tag_text(tag);
            let ink = (grid::NOTE, 600, WHITE);
            let w = pen.wide(&text, ink) + S3;
            if at + w > end - S2 - cw {
                break;
            }
            pen.fill(at, first - base(LH_NOTE, ink.0), w, LH_NOTE, 3.0, NOTE);
            pen.put(&text, at + w / 2.0, first, Align::Center, ink);
            at += w + S1;
        }
        if let Some(l) = n.lines.first() {
            let said = format!("{}  {}", meta(pen, l), l.text);
            pen.cut(&said, x, y + S2 + LH + base(LH_NOTE, grid::NOTE), end - x, Align::Left, (grid::NOTE, 400, MUTE));
        }
        y += rh;
        if is_open {
            let start = y + S2;
            if open_t >= 0.999 && open_a >= 0.999 {
                let _ = panel(pen, v, notes, &row.account, x, start, end - x);
            } else {
                let first_item = pen.items.len();
                let first_hit = pen.hits.len();
                let full_bottom = panel(pen, v, notes, &row.account, x, start, end - x) + S2;
                let clip_h = ((full_bottom - y) * open_t).max(0.0);
                let area = Rect::new(left, y, right - left, clip_h);
                for h in &mut pen.hits[first_hit..] {
                    h.0 = super::parts::within(h.0, area);
                }
                let id = pen.id;
                pen.items.splice(first_item..first_item, [
                    Item { id, kind: Kind::PushClip { rect: area, radius: 0.0 } },
                    Item { id, kind: Kind::PushGroup { dx: 0.0, dy: 6.0 * (1.0 - open_t), scale: 1.0, origin: (0.0, 0.0), opacity: open_a } },
                ]);
                pen.item(Kind::PopGroup);
                pen.item(Kind::PopClip);
                pen.next();
            }
        }
    }
    end_all
}

/// 小本本: its two pages, 标签 (`tags::page`) and 名单: 导入好友分组, then 最近 (10 people, always open), then foldable
/// tag sections and 未贴标签.
pub(super) fn page(pen: &mut Pen, d: &Lists, v: &View, y: f32) -> f32 {
    let Some(notes) = d.notes else { return y };
    let owned_index;
    let index = match d.book_index {
        Some(idx) => idx,
        None => {
            owned_index = BookIndex::build(notes);
            &owned_index
        }
    };
    let ((left, right), (x, end)) = (pen.pane, pen.edges());
    let pages = [(Hit::BookTags(false), "名单"), (Hit::BookTags(true), "标签")];
    help::switch(pen, v, left, y + S3, pages, usize::from(v.book_tags));
    let top = y + S3 + 32.0 + S3;
    if v.book_tags {
        return tags::page(pen, v, notes, index, top);
    }
    pen.text(&format!("{} 人", index.total), end, y + S3 + base(32.0, TEXT), Align::Right, (TEXT, 400, MUTE));
    // 导入好友分组 + 导入 ApeRadar 名单: one two-row card, both feeding into the group picker below.
    let (pitch, name) = (ROW + pen.hair, (BODY, 400, INK));
    pen.fill(left, top, right - left, ROW + pitch, RADIUS, WHITE);
    let r = Rect::new(left, top, right - left, ROW);
    pen.hit(r, Hit::Contacts);
    pen.tip(r, if v.store { "book_import_store" } else { "book_import" });
    pen.text("导入好友分组", x, top + base(ROW, BODY), Align::Left, name);
    let said = if d.contacts.is_empty() { "›" } else { d.contacts };
    let label = pen.width("导入好友分组", name);
    pen.ell(said, end, top + base(ROW, BODY), end - x - S6 - label, Align::Right, choice(TEXT, false, v.hover == Some(Hit::Contacts)));
    let wl_top = top + pitch;
    pen.hairline(left, wl_top - pen.hair, right - left);
    let wr = Rect::new(left, wl_top, right - left, ROW);
    pen.hit(wr, Hit::WatchList);
    pen.tip(wr, "book_watchlist");
    pen.text("导入 ApeRadar 名单", x, wl_top + base(ROW, BODY), Align::Left, name);
    let wl_said = if d.watchlist.is_empty() { "›" } else { d.watchlist };
    let wl_label = pen.width("导入 ApeRadar 名单", name);
    pen.ell(wl_said, end, wl_top + base(ROW, BODY), end - x - S6 - wl_label, Align::Right, choice(TEXT, false, v.hover == Some(Hit::WatchList)));
    let mut y = wl_top + ROW;
    if !d.found.is_empty() {
        y = picker(pen, d, v, notes, left, y + S4, right - left);
    }
    if index.total == 0 {
        pen.text("还没记过人：在阵容里点开某人，就能贴标签、记一条", x, y + S4 + base(LH, TEXT), Align::Left, (TEXT, 400, MUTE));
        return y + S4 + LH;
    }
    // 最近: the 10 most recently changed people, always open
    let top = pen.heading(y, "最近", "");
    let open_recent = d.book.and_then(|(s, id)| (*s == BookSec::Recent).then_some(*id));
    let open_t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.book_open, anim::DRAWER_OPEN_D);
    let height = rows_height_sec(pen, notes, v.note_all, open_recent, &index.recent, right - left, open_t);
    pen.fill(left, top, right - left, height, RADIUS, WHITE);
    let mut y = draw_rows_sec(pen, v, notes, 0, open_recent, &index.recent, left, right, top, false) + S4;

    // One foldable section per tag in offered() order, then 未贴标签: one stack, closer together than to 最近
    for (i, sec) in index.sections.iter().enumerate() {
        let key = &sec.key;
        let open = d.book_open.contains(key);
        let open_id = d.book.and_then(|(s, id)| s.matches(key).then_some(*id));
        let (fold_t, fold_a) = if v.fx.book_fold.0 == Some(i) {
            (
                anim::ease_at(&anim::DRAWER_OPEN, v.fx.book_fold.1, anim::DRAWER_OPEN_D),
                anim::ease_at(&anim::PAGE_FADE, v.fx.book_fold.1, anim::PAGE_FADE_D),
            )
        } else {
            (1.0, 1.0)
        };
        let full_body_h = if open { rows_height_sec(pen, notes, v.note_all, open_id, sec, right - left, open_t) } else { 0.0 };
        let body_h = full_body_h * fold_t;
        pen.fill(left, y, right - left, ROW + body_h, RADIUS, WHITE);
        let hr = Rect::new(left, y, right - left, ROW);
        let hovered = v.hover == Some(Hit::BookFold(i)) || (key.is_some() && v.hover == Some(Hit::BookDropTag(i)));
        if hovered {
            pen.fill(hr.x, hr.y, hr.w, hr.h, RADIUS, HOVER);
        }
        // the caret hangs in the inset: the tag stands on the edge of the names under it
        let line = y + base(ROW, BODY);
        pen.put(if open { "▾" } else { "▸" }, left + INSET / 2.0, line, Align::Center, (grid::NOTE, 400, MUTE));
        let title = match key {
            Some(tag) => tag_text(tag),
            None => crate::lang::t("未贴标签").into_owned(),
        };
        let count = format!("· {}", crate::lang::t(&format!("{} 人", sec.count)));
        let drop = (grid::NOTE, 400, if v.hover == Some(Hit::BookDropTag(i)) { THEM } else { MUTE });
        let dw = pen.width("删掉这组", drop);
        let room = end - x - dw - S4 - S2 - pen.wide(&count, (TEXT, 400, MUTE));
        let (title, tw) = fit_tag(pen, title, room, (BODY, 600, INK));
        pen.put(&title, x, line, Align::Left, (BODY, 600, INK));
        pen.put(&count, x + tw + S2, line, Align::Left, (TEXT, 400, MUTE));
        if key.is_some() && (open || hovered) {
            // Registered before BookFold so clicking 删掉这组 wins over toggling the header.
            pen.hit(Rect::new(end - dw - S2, y, dw + 2.0 * S2, ROW), Hit::BookDropTag(i));
            pen.text("删掉这组", end, line, Align::Right, drop);
        }
        pen.hit(hr, Hit::BookFold(i));
        y += ROW;
        if open {
            if fold_t >= 0.999 && fold_a >= 0.999 {
                y = draw_rows_sec(pen, v, notes, i + 1, open_id, sec, left, right, y, true);
            } else {
                let whole = pen.clip;
                let area = Rect::new(left, y, right - left, body_h);
                pen.item(Kind::PushClip { rect: area, radius: 0.0 });
                pen.clip = super::parts::within(area, whole);
                pen.with_group(0.0, 6.0 * (1.0 - fold_t), 1.0, (0.0, 0.0), fold_a, |pen| {
                    draw_rows_sec(pen, v, notes, i + 1, open_id, sec, left, right, y, true);
                });
                pen.item(Kind::PopClip);
                pen.clip = whole;
                y += body_h;
            }
        }
        y += S2;
    }
    y
}
