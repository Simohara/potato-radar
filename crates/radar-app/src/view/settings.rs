//! rows most people come for and the categories; 全部设置 has the categories at the left (narrow: on
//! top) and the one picked beside them. A row that only means something under a switch is there while that switch is on.
use super::*;
use parts::RULE;
use grid::{BODY, INSET, NOTE, ROW, S2, S3, S4, S6, TEXT};
use radar_core::streamer::Link;

/// A row's name.
const NAME: Ink = (BODY, 600, INK);
/// How high a category of 快捷设置 is. With `ROW` the page would scroll at 720.
const CELL: f32 = 40.0;
const REPLAY: &str = "录像回放（实验）";
const OPEN_FOLDER: &str = "打开插件文件夹 ›";
const DROP_FAILED: &str = "删除失败，游戏开着请先关游戏";
/// The 导入录像 row of a new install, whose older replays wait for it.
pub(super) const UNREAD: &str = "旧录像默认不读，点这里补近 30 天 ›";

impl Topic {
    /// As 全部设置 lists them.
    pub const ALL: [Topic; 8] = [Topic::Display, Topic::Replays, Topic::Game, Topic::Share, Topic::Model, Topic::Update, Topic::Keys, Topic::Lab];
    fn title(self, store: bool) -> &'static str {
        match self {
            Topic::Display => "显示",
            // not 数据, which is the 数据 tab's name and its translation
            Topic::Replays => "备份与录像",
            Topic::Game => "游戏目录",
            Topic::Share if store => "代查与统计",
            Topic::Share => "上传与统计",
            Topic::Model => "胜率模型",
            Topic::Update => "更新与反馈",
            Topic::Keys => "快捷键",
            Topic::Lab => "实验",
        }
    }
}

pub(super) fn settings(pen: &mut Pen, d: &Lists, v: &View, y: f32) -> f32 {
    pen.section("settings");
    let (left, top) = (pen.pane.0, y + 10.0);
    let views = [(Hit::Topic(None), "快捷设置"), (Hit::Topic(v.topic.or(Some(Topic::Display))), "全部设置")];
    let wide = help::switch(pen, v, left, top, views, usize::from(v.topic.is_some()));
    pen.tip(Rect::new(left, top, wide, 32.0), "set_view");
    match v.topic {
        None => quick(pen, d, v, top + 32.0),
        Some(topic) => all(pen, d, v, top + 32.0, topic),
    }
}

/// 快捷设置, all of it on show in a window 720 high: a row that needs an answer moves up into the first card, it is not
/// there twice.
fn quick(pen: &mut Pen, d: &Lists, v: &View, mut y: f32) -> f32 {
    let lost = d.games.is_empty();
    let unread = unread(d);
    let stuck = d.drop_failed && !v.store;
    let news = !v.store && !matches!(v.update, Update::Idle | Update::Checking | Update::Latest);
    if lost || unread || stuck || news || v.hotkey_conflict.contains(&true) {
        let mut card = Card::new(pen, y + S3);
        if lost {
            let row = card.row(pen, ROW);
            let say = if d.game_pick.is_empty() { "选游戏文件夹 ›" } else { d.game_pick };
            act(pen, v, row, Some(Hit::GameDir), "game_pick", "没找到游戏", say, Some(WARN));
        }
        if stuck {
            let row = card.row(pen, ROW);
            act(pen, v, row, Some(Hit::DropMod), "set_drop_mod", "删除 mod", DROP_FAILED, Some(THEM));
        }
        for slot in (0..2).filter(|i| v.hotkey_conflict[*i]) {
            let row = card.row(pen, ROW);
            hotkey(pen, v, row, slot);
        }
        if unread {
            let row = card.row(pen, ROW);
            import(pen, d, v, row, "set_import_quick");
        }
        if news {
            let row = card.row(pen, ROW);
            check(pen, d, v, row);
        }
        y = card.end(pen);
    }

    let mut card = Card::new(pen, y + S3);
    let row = card.row(pen, ROW);
    scale(pen, v, row);
    let row = card.row(pen, ROW);
    toggle(pen, v, row, Toggle::Dark);
    let row = card.row(pen, ROW);
    figs(pen, v, row);
    let row = card.row(pen, ROW);
    toggle(pen, v, row, Toggle::Yuyuko);
    let row = card.row(pen, ROW);
    let to = pen.pane.1 - INSET - 36.0;
    // a Store build leaves the friends mod to the user: the way to it, before the switch, as the first hit wins
    let folder = v.store && v.prefs.streamer && !d.mod_in;
    if folder {
        link(pen, v, row, to, Hit::OpenModFolder, OPEN_FOLDER, "set_open_mod_store");
    }
    toggle(pen, v, row, Toggle::Streamer);
    // said here only when something is wrong; 显示 always says it
    if let Some((text, color)) = friends(d, v).filter(|_| !folder && !matches!(d.friends, Some(Link::Friends(_)))) {
        let room = to - pen.pane.0 - INSET - pen.width("主播模式", NAME) - S4;
        pen.ell(&text, to, row + base(ROW, NOTE), room.max(0.0), Align::Right, (NOTE, 400, color));
    }
    // there is nothing to import without a game
    if !unread && (!lost || importing(d).is_some()) {
        let row = card.row(pen, ROW);
        import(pen, d, v, row, "set_import_quick");
    }
    if !v.hotkey_conflict[0] {
        let row = card.row(pen, ROW);
        hotkey(pen, v, row, 0);
    }
    y = card.end(pen);

    // the way on: every category
    let (left, right) = pen.pane;
    let cols = if right - left >= 440.0 { 2 } else { 1 };
    let wide = (right - left) / cols as f32;
    let mut card = Card::new(pen, y + S3);
    for line in Topic::ALL.chunks(cols) {
        let row = card.row(pen, CELL);
        for (i, &topic) in line.iter().enumerate() {
            let cell = Rect::new(left + wide * i as f32, row, wide, CELL);
            if i > 0 {
                pen.fill(cell.x, row, pen.hair, CELL, 0.0, LINE);
            }
            let hit = Hit::Topic(Some(topic));
            pen.hit(cell, hit);
            pen.tip(cell, "set_topic");
            pen.text(topic.title(v.store), cell.x + INSET, row + base(CELL, BODY), Align::Left, NAME);
            pen.put("›", cell.right() - INSET, row + base(CELL, BODY), Align::Right, choice(BODY, false, v.hover == Some(hit)));
        }
    }
    card.end(pen)
}

/// 全部设置: the categories down the left where there is room for the widest row beside them, else in strips on top.
fn all(pen: &mut Pen, d: &Lists, v: &View, y: f32, topic: Topic) -> f32 {
    let (left, right) = pen.pane;
    let names = Topic::ALL.map(|t| (t, t.title(v.store)));
    let widths = names.map(|(_, name)| pen.width(name, (TEXT, 600, INK)) + 2.0 * S3);
    let rail = widths.into_iter().fold(0.0, f32::max);
    let beside = right - left - rail - S4 >= 480.0;
    // beside: the first name level with the category's title
    let (mut x, mut at) = (left, y + if beside { 8.75 } else { S3 });
    for ((this, name), w) in names.into_iter().zip(widths) {
        let (w, h) = if beside { (rail, 36.0) } else { (w, 32.0) };
        if !beside && x > left && x + w > right + 0.5 {
            (x, at) = (left, at + h + S2);
        }
        let (hit, r) = (Hit::Topic(Some(this)), Rect::new(x, at, w, h));
        if this == topic {
            pen.fill(r.x, r.y, r.w, r.h, 6.0, WHITE);
            pen.item(Kind::Border { rect: r, radius: 6.0, color: RULE, width: 1.0 });
            pen.next();
        }
        pen.text(name, x + S3, at + base(h, TEXT), Align::Left, choice(TEXT, this == topic, v.hover == Some(hit)));
        pen.hit(r, hit);
        if beside {
            at += h + 4.0;
        } else {
            x += w + S2;
        }
    }
    if beside {
        pen.pane.0 = left + rail + S4;
    }
    let bottom = shelf(pen, d, v, if beside { y } else { at + 32.0 }, topic);
    pen.pane.0 = left;
    if beside { bottom.max(at) } else { bottom }
}

/// The rows of one category. What is seldom wanted is last.
fn shelf(pen: &mut Pen, d: &Lists, v: &View, y: f32, topic: Topic) -> f32 {
    let top = pen.heading(y, topic.title(v.store), "");
    let mut card = Card::new(pen, top);
    match topic {
        Topic::Display => display(pen, d, v, &mut card),
        Topic::Replays => {
            let row = card.row(pen, ROW);
            import(pen, d, v, row, "set_import");
            if importing(d).is_none() {
                let row = card.row(pen, ROW);
                tip(pen, row, "set_import");
                under(pen, |pen| name(pen, "导入范围", row));
                let days = v.import_days.unwrap_or(30);
                let ranges = [(7, "7 天"), (30, "30 天"), (90, "90 天")];
                choices(pen, row, ranges.into_iter().map(|(n, text)| (Hit::ImportDays(n), crate::lang::t(text), days == n)), v.hover);
            }
            for (i, (text, hit, key)) in [("导出数据", Hit::Export, "set_export"), ("导入数据", Hit::ImportData, "set_import_data")].into_iter().enumerate() {
                let row = card.row(pen, ROW);
                act(pen, v, row, Some(hit), key, text, or_go(d.backup[i]), None);
            }
        }
        Topic::Game => games(pen, d, v, &mut card),
        Topic::Share => {
            let row = card.row(pen, ROW);
            toggle(pen, v, row, Toggle::Relay);
            // the modes whose battles go up, a box each, on more strips of 40 in narrow windows or longer languages
            if v.prefs.relay && !v.store {
                let x = pen.pane.0 + INSET + S6;
                let room = pen.pane.1 - INSET - x;
                let h = 40.0 * mode_strips(pen, TEXT, room) as f32 + 8.0;
                let row = card.row(pen, h);
                pen.tip(Rect::new(pen.pane.0, row, pen.pane.1 - pen.pane.0, h), "set_upload");
                modes(pen, x, row + 4.0, TEXT, room, 40.0, v);
            }
            let row = card.row(pen, ROW);
            toggle(pen, v, row, Toggle::Stats);
        }
        Topic::Model => {
            for which in [Toggle::Full, Toggle::Personal] {
                let row = card.row(pen, ROW);
                toggle(pen, v, row, which);
            }
            if v.prefs.personal {
                let row = card.row(pen, ROW);
                under(pen, |pen| toggle(pen, v, row, Toggle::PersonalOperator));
            }
        }
        Topic::Update => {
            let row = card.row(pen, ROW);
            if v.store {
                act(pen, v, row, None, "set_version", "当前版本", &by_store(), None);
            } else {
                toggle(pen, v, row, Toggle::Update);
                let row = card.row(pen, ROW);
                check(pen, d, v, row);
            }
            let row = card.row(pen, ROW);
            site(pen, v, row);
            // the log as a text file, to send along with a report
            let row = card.row(pen, ROW);
            act(pen, v, row, Some(Hit::ExportLog), "set_export_log", "导出诊断日志", or_go(d.log_note), None);
            if v.store {
                let row = card.row(pen, ROW);
                act(pen, v, row, Some(Hit::Privacy), "set_privacy", "隐私政策", "potatoradar.pages.dev/privacy ›", None);
            }
        }
        Topic::Keys => {
            for slot in 0..2 {
                let row = card.row(pen, ROW);
                hotkey(pen, v, row, slot);
            }
        }
        Topic::Lab => {
            let row = card.row(pen, ROW);
            toggle(pen, v, row, Toggle::HardwareAcceleration);
            let row = card.row(pen, ROW);
            act(pen, v, row, Some(Hit::Replay), "set_replay", REPLAY, or_go(d.replay), None);
            if let Some(done) = d.replay_at {
                // the words' room is the widest they get: the bar stays where it is
                let to = pen.pane.1 - INSET - pen.width("补算中 100%", (TEXT, 400, INK)) - S3;
                let wide = (to - pen.pane.0 - INSET - S3 - pen.width(REPLAY, NAME)).clamp(0.0, 120.0);
                pen.fill(to - wide, row + 21.0, wide, 6.0, 3.0, LINE);
                pen.fill(to - wide, row + 21.0, wide * f32::from(done.min(100)) / 100.0, 6.0, 3.0, INK);
            }
        }
    }
    card.end(pen)
}

fn display(pen: &mut Pen, d: &Lists, v: &View, card: &mut Card) {
    // an English window names ships and maps in English (neither row); Traditional Chinese keeps the ship-name switch
    // (zh_sg converted to Traditional vs zh_tw) while its maps stay English
    let lang = crate::lang::now();
    // 语言: each language in its own words, never translated
    let row = card.row(pen, ROW);
    tip(pen, row, "set_lang");
    name(pen, "语言", row);
    choices(pen, row, Lang::ALL.map(|(which, text)| (Hit::Lang(which), text, v.prefs.lang == which)).into_iter(), v.hover);
    let row = card.row(pen, ROW);
    scale(pen, v, row);
    let row = card.row(pen, ROW);
    toggle(pen, v, row, Toggle::Dark);
    let row = card.row(pen, ROW);
    figs(pen, v, row);
    if lang != Lang::En {
        let row = card.row(pen, ROW);
        toggle(pen, v, row, Toggle::Zh);
    }
    // 地图名: one of three; Japanese or English in a Japanese window, where Asia and China both stand for the Japanese name
    if matches!(lang, Lang::Zh | Lang::Ja) {
        let row = card.row(pen, ROW);
        tip(pen, row, "set_maps");
        name(pen, "地图名", row);
        let ja = [(Maps::Asia, "日本語"), (Maps::English, "English")];
        let shown: Vec<_> = if lang == Lang::Ja { ja.to_vec() } else { Maps::ALL.to_vec() };
        let on = |which: Maps| v.prefs.maps == which || lang == Lang::Ja && which == Maps::Asia && v.prefs.maps == Maps::China;
        choices(pen, row, shown.into_iter().map(|(which, text)| (Hit::Maps(which), text, on(which))), v.hover);
    }
    for which in [Toggle::Karma, Toggle::Yuyuko, Toggle::Streamer] {
        let row = card.row(pen, ROW);
        toggle(pen, v, row, which);
    }
    let failed = d.drop_failed && !v.store;
    let state = if failed { Some((DROP_FAILED.into(), THEM)) } else { friends(d, v) };
    let way = match v.store {
        true => (v.prefs.streamer && !d.mod_in).then_some((Hit::OpenModFolder, OPEN_FOLDER, "set_open_mod_store")),
        false => (d.mod_in || failed).then_some((Hit::DropMod, "删除 mod", "set_drop_mod")),
    };
    if state.is_none() && way.is_none() {
        return;
    }
    let row = card.row(pen, ROW);
    let (from, mut to) = (pen.pane.0 + INSET + S6, pen.pane.1 - INSET);
    if let Some((hit, label, key)) = way {
        to -= link(pen, v, row, to, hit, label, key) + S4;
    }
    let (text, color) = state.unwrap_or((if v.store { "好友 mod 需手动安装" } else { "好友 mod 在游戏目录里" }.into(), MUTE));
    pen.ell(&text, from, row + base(ROW, TEXT), (to - from).max(0.0), Align::Left, (TEXT, 400, color));
}

/// 游戏目录: the installs found; every listed row is clickable (with more than one to switch, and with one to wake
/// a stopped backend). Under them a row that picks a folder by hand (the China server's and Lesta's clients are not
/// found by themselves).
fn games(pen: &mut Pen, d: &Lists, v: &View, card: &mut Card) {
    const HIGH: f32 = 60.0;
    let (left, right) = pen.pane;
    if d.games.is_empty() {
        let row = card.row(pen, HIGH);
        pen.text("没找到游戏", left + INSET, row + base(HIGH, TEXT), Align::Left, (TEXT, 400, MUTE));
        pen.tip(Rect::new(left, row, right - left, HIGH), "game_dir");
    }
    for (i, g) in d.games.iter().enumerate() {
        let row = card.row(pen, HIGH);
        let rect = Rect::new(left, row, right - left, HIGH);
        pen.hit(rect, Hit::Game(i));
        pen.tip(rect, "game_dir");
        let room = right - left - INSET - 52.0;
        pen.ell(&g.path, left + INSET, row + 8.0 + base(24.0, BODY), room, Align::Left, NAME);
        pen.ell(&g.note, left + INSET, row + 33.0 + base(19.0, NOTE), room, Align::Left, (NOTE, 400, MUTE));
        pen.check(Rect::new(right - INSET - 20.0, row + 20.0, 20.0, 20.0), 10.0, d.game == Some(i));
    }
    let row = card.row(pen, ROW);
    act(pen, v, row, Some(Hit::GameDir), "game_pick", "手动选择", or_go(d.game_pick), None);
}

/// A white card, as high as the rows put in it.
struct Card {
    at: usize,
    top: f32,
    y: f32,
}
impl Card {
    fn new(pen: &mut Pen, top: f32) -> Self {
        Card { at: pen.card(top), top, y: top }
    }
    /// The top of the next row, `h` high, under a hairline unless it is the first.
    fn row(&mut self, pen: &mut Pen, h: f32) -> f32 {
        if self.y > self.top {
            pen.hairline(pen.pane.0, self.y, pen.pane.1 - pen.pane.0);
            self.y += pen.hair;
        }
        self.y += h;
        self.y - h
    }
    fn end(self, pen: &mut Pen) -> f32 {
        pen.grow(self.at, self.y - self.top);
        self.y
    }
}

/// Draws a row that hangs on the one over it: indented.
fn under(pen: &mut Pen, draw: impl FnOnce(&mut Pen)) {
    pen.pane.0 += S6;
    draw(pen);
    pen.pane.0 -= S6;
}

fn name(pen: &mut Pen, text: &str, row: f32) {
    pen.text(text, pen.pane.0 + INSET, row + base(ROW, BODY), Align::Left, NAME);
}

fn tip(pen: &mut Pen, row: f32, key: &'static str) {
    pen.tip(Rect::new(pen.pane.0, row, pen.pane.1 - pen.pane.0, ROW), key);
}

/// A row that is one click: its name, and at the right what it does or how it went, in a colour when it needs an answer.
#[allow(clippy::too_many_arguments)]
fn act(pen: &mut Pen, v: &View, row: f32, hit: Option<Hit>, key: &'static str, text: &str, say: &str, color: Option<Color>) {
    let (left, right) = pen.pane;
    if let Some(hit) = hit {
        pen.hit(Rect::new(left, row, right - left, ROW), hit);
    }
    tip(pen, row, key);
    name(pen, text, row);
    let room = right - left - 2.0 * INSET - S4 - pen.width(text, NAME);
    let ink = color.map_or(choice(TEXT, false, hit.is_some() && v.hover == hit), |c| (TEXT, 600, c));
    pen.ell(say, right - INSET, row + base(ROW, TEXT), room.max(0.0), Align::Right, ink);
}

/// How a row's last click went, before one only the arrow.
fn or_go(say: &str) -> &str {
    if say.is_empty() { "›" } else { say }
}

/// Words at the right of a row, ending at `to`, that are a click of their own. Returns their width.
fn link(pen: &mut Pen, v: &View, row: f32, to: f32, hit: Hit, text: &str, key: &'static str) -> f32 {
    let ink = choice(TEXT, false, v.hover == Some(hit));
    let w = pen.width(text, ink);
    pen.text(text, to, row + base(ROW, TEXT), Align::Right, ink);
    let rect = Rect::new(to - w - S2, row, w + 2.0 * S2, ROW);
    pen.hit(rect, hit);
    pen.tip(rect, key);
    w
}

/// Choices at the right of a row, as they are written: the one in use dark and underlined.
fn choices(pen: &mut Pen, row: f32, list: impl DoubleEndedIterator<Item = (Hit, impl AsRef<str>, bool)>, hover: Option<Hit>) {
    choices_at(pen, row, pen.pane.1 - INSET, TEXT, list, hover);
}

/// The same ending at `x`. Returns the left edge of the first one's hit, so that a switch can share the row.
fn choices_at(pen: &mut Pen, row: f32, mut x: f32, size: f32, list: impl DoubleEndedIterator<Item = (Hit, impl AsRef<str>, bool)>, hover: Option<Hit>) -> f32 {
    for (hit, text, on) in list.rev() {
        let text = text.as_ref();
        let ink = choice(size, on, hover == Some(hit));
        let w = pen.wide(text, ink);
        pen.put(text, x, row + base(ROW, size), Align::Right, ink);
        if on {
            pen.fill(x - w, row + 37.0, w, 2.0, 0.0, INK);
        }
        pen.hit(Rect::new(x - w - S2, row, w + 2.0 * S2, ROW), hit);
        x -= w + S4;
    }
    x + S2
}

/// 深色模式 while it is on: its three palettes beside the box, on the row it has when off, so that nothing under it moves.
fn dark_choices(pen: &mut Pen, row: f32, v: &View) {
    let (left, right) = pen.pane;
    let styles = [(DarkStyle::Original, "深海蓝"), (DarkStyle::Graphite, "石墨黑"), (DarkStyle::Fog, "雾黑")];
    let size = if right - left < 400.0 { NOTE } else { TEXT };
    let box_x = right - INSET - 20.0;
    let items = styles.into_iter().map(|(style, name)| (Hit::DarkStyle(style), crate::lang::t(name), style == v.prefs.dark_style));
    let start = choices_at(pen, row, box_x - S4, size, items, v.hover);
    pen.tip(Rect::new(start, row, box_x - S2 - start, ROW), "set_dark_style");
    for rect in [Rect::new(box_x - S2, row, right - box_x + S2, ROW), Rect::new(left, row, start - left, ROW)] {
        pen.hit(rect, Hit::Toggle(Toggle::Dark));
        pen.tip(rect, "set_dark");
    }
    pen.ell("深色模式", left + INSET, row + base(ROW, NAME.0), start - left - INSET - S2, Align::Left, NAME);
    pen.check(Rect::new(box_x, row + 14.0, 20.0, 20.0), 2.0, true);
}

/// A switch: the whole row a click, the box on the right.
fn toggle(pen: &mut Pen, v: &View, row: f32, which: Toggle) {
    let p = &v.prefs;
    if which == Toggle::Dark && p.dark {
        return dark_choices(pen, row, v);
    }
    let (text, on, key) = match which {
        Toggle::Zh => ("中文船名", p.zh, "set_zh"),
        Toggle::Dark => ("深色模式", p.dark, "set_dark"),
        Toggle::Karma => ("显示人品", p.karma, "set_karma"),
        Toggle::Yuyuko => ("近7天战绩", p.yuyuko, "set_recent"),
        Toggle::Streamer => ("主播模式", p.streamer, if v.store { "set_streamer_store" } else { "set_streamer" }),
        Toggle::Relay if v.store => ("服务器代查", p.relay, "set_relay_store"),
        Toggle::Relay => ("收集对局信息帮助进行改进", p.relay, "set_relay"),
        Toggle::Stats => ("匿名统计", p.stats, if v.store { "set_stats_store" } else { "set_stats" }),
        Toggle::Full => ("完整版胜率模型", p.model == Mode::Full, "set_model"),
        Toggle::Personal => ("个人修正", p.personal, "set_personal"),
        Toggle::PersonalOperator => ("共享个人修正", p.personal_operator, "set_personal_operator"),
        Toggle::Update => ("自动更新", p.update, "set_update"),
        Toggle::HardwareAcceleration => ("硬件加速", p.hardware_acceleration, "set_hardware_acceleration"),
        // those of 重点 itself, and the modes (`modes`)
        Toggle::Sink | Toggle::Why | Toggle::Podium | Toggle::Medals | Toggle::Upload(_) => return,
    };
    let (left, right) = pen.pane;
    pen.hit(Rect::new(left, row, right - left, ROW), Hit::Toggle(which));
    tip(pen, row, key);
    name(pen, text, row);
    pen.check(Rect::new(right - INSET - 20.0, row + 14.0, 20.0, 20.0), 2.0, on);
}

fn percent(v: &View) -> u8 {
    if v.ui_scale <= 0.0 { 100 } else { (v.ui_scale * 100.0).round() as u8 }
}

fn scale(pen: &mut Pen, v: &View, row: f32) {
    tip(pen, row, "set_scale");
    name(pen, "界面缩放", row);
    // six are all the narrowest window has room for beside the name
    let steps = [(80u8, "80%"), (90, "90%"), (100, "100%"), (110, "110%"), (150, "150%"), (200, "200%")];
    let size = if pen.pane.1 - pen.pane.0 < 520.0 { NOTE } else { TEXT };
    choices_at(pen, row, pen.pane.1 - INSET, size, steps.into_iter().map(|(pct, text)| (Hit::UiScale(pct), text, percent(v) == pct)), v.hover);
}

/// 界面设置, the web page: what 阵容 and the mini window show.
fn figs(pen: &mut Pen, v: &View, row: f32) {
    act(pen, v, row, Some(Hit::Figs), "figs", "界面设置", "›", None);
}

fn importing<'a>(d: &Lists<'a>) -> Option<&'a recent::Import> {
    d.recent.and_then(|g| g.answer.import.as_ref())
}
fn last_import<'a>(d: &Lists<'a>) -> Option<&'a recent::ImportLast> {
    d.recent.and_then(|g| g.answer.import_last.as_ref())
}
/// A new install has not read the older replays, nor been asked to.
fn unread(d: &Lists) -> bool {
    importing(d).is_none() && last_import(d).is_none() && d.recent.is_some_and(|g| g.answer.unread_before.is_some())
}

fn import(pen: &mut Pen, d: &Lists, v: &View, row: f32, key: &'static str) {
    if let Some(import) = importing(d) {
        return act(pen, v, row, None, key, "导入录像", &recent::import_progress(import), None);
    }
    let done = last_import(d).map(recent::import_done);
    let unread = unread(d);
    let say = match v.import_days {
        // how the last one went is of another range
        Some(7 | 90) => "›",
        _ => done.as_deref().unwrap_or(if unread { UNREAD } else { "›" }),
    };
    act(pen, v, row, Some(Hit::Import), key, "导入录像", say, unread.then_some(LINK));
}

/// The running version and what the last look for a newer one found; its colour while there is something to do about it.
fn version(d: &Lists, v: &View) -> (String, Option<Color>) {
    let found = d.release.map(|r| format!("有新版 v{}", r.version));
    let (stands, color) = match v.update {
        Update::Idle => return (format!("v{}", crate::update::running()), None),
        Update::Checking => ("正在检查", None),
        Update::Latest => ("已是最新", None),
        Update::Failed(why) => (why, Some(WARN)),
        Update::Loading(_) => ("正在更新", Some(LINK)),
        Update::Waiting(_) => ("这局打完后自动重启", None),
        Update::Found | Update::Asking | Update::Broken(_) => (found.as_deref().unwrap_or_default(), Some(LINK)),
    };
    (format!("v{} · {stands}", crate::update::running()), color)
}
/// The Store version is updated by the Store alone.
fn by_store() -> String {
    format!("v{} · 由微软商店更新", crate::update::running())
}

/// 检查更新: a click looks again, or opens the window about the one found.
fn check(pen: &mut Pen, d: &Lists, v: &View, row: f32) {
    let stuck = matches!(v.update, Update::Failed(crate::update::STUCK) | Update::Broken(crate::update::STUCK) | Update::Waiting(_));
    let (stands, color) = version(d, v);
    act(pen, v, row, (!stuck).then_some(Hit::Check), "set_check", "检查更新", &if stuck { stands } else { stands + " ›" }, color);
}

/// The website, in the browser; after an update failed, the newest exe over a mirror beside it.
fn site(pen: &mut Pen, v: &View, row: f32) {
    let (left, right) = pen.pane;
    let page = "potatoradar.pages.dev ›";
    // the first hit and the last tip that hold the pointer win
    let manual = matches!(v.update, Update::Failed(why) | Update::Broken(why) if why != crate::update::STUCK).then(|| {
        let ink = choice(TEXT, true, v.hover == Some(Hit::Manual));
        let (x, w) = (right - INSET - pen.width(page, ink) - S6, pen.width(update::MANUAL, ink));
        pen.text(update::MANUAL, x, row + base(ROW, TEXT), Align::Right, ink);
        let rect = Rect::new(x - w - S2, row, w + 2.0 * S2, ROW);
        pen.hit(rect, Hit::Manual);
        rect
    });
    pen.hit(Rect::new(left, row, right - left, ROW), Hit::Site);
    tip(pen, row, if v.store { "set_github_store" } else { "set_github" });
    if let Some(rect) = manual {
        pen.tip(rect, "set_manual");
    }
    // the QQ group for feedback, to Chinese readers only (user, 2026-12-16: "英文和日语不写qq群只有github")
    name(pen, if matches!(crate::lang::now(), Lang::Zh | Lang::Tw) { "反馈二群 1104118837" } else { "官网" }, row);
    pen.text(page, right - INSET, row + base(ROW, TEXT), Align::Right, choice(TEXT, false, v.hover == Some(Hit::Site)));
}

fn hotkey(pen: &mut Pen, v: &View, row: f32, slot: usize) {
    let mut x = pen.pane.1 - INSET;
    if v.hotkeys[slot].is_some() {
        let ink = choice(TEXT, false, v.hover == Some(Hit::HotkeyClear(slot)));
        let w = pen.width("清除", ink);
        pen.text("清除", x, row + base(ROW, TEXT), Align::Right, ink);
        pen.hit(Rect::new(x - w - 6.0, row, w + 12.0, ROW), Hit::HotkeyClear(slot));
        x -= w + 14.0;
    }
    let over = v.hover == Some(Hit::HotkeyRecord(slot));
    let asking = v.capturing_hotkey == Some(slot);
    let clash = v.hotkey_conflict[slot] && !asking;
    let (text, ink) = match v.hotkeys[slot] {
        _ if asking => ("请按键（字母、数字要配 Ctrl 或 Alt）".into(), (TEXT, 600, LINK)),
        Some(bind) => (bind.format(), if clash { (TEXT, 600, WARN) } else { choice(TEXT, true, over) }),
        None => ("未绑定".into(), choice(TEXT, false, over)),
    };
    let w = pen.width(&text, ink).max(64.0) + 18.0;
    x -= w;
    pen.fill(x, row + 10.0, w, 28.0, 6.0, Color::hex(if over { 0xdde1e5 } else { 0xe6e9ec }, 1.0));
    pen.text(&text, x + w / 2.0, row + base(ROW, TEXT), Align::Center, ink);
    pen.hit(Rect::new(x, row, w, ROW), Hit::HotkeyRecord(slot));
    let (name, from) = (["呼出/收起大窗", "切换重点/阵容"][slot], pen.pane.0 + INSET);
    pen.ell(name, from, row + base(ROW, BODY), x - from - S2, Align::Left, NAME);
    // the narrowest window has no room for the words in English: the keys are in their colour
    let ink = (NOTE, 600, WARN);
    if clash && from + pen.width(name, NAME) + pen.width("快捷键冲突", ink) + 2.0 * S2 <= x {
        pen.text("快捷键冲突", x - S2, row + base(ROW, NOTE), Align::Right, ink);
    }
}

/// Whether 主播模式's friends mod is in the game and has read the friends; none while the switch is off. A Store build
/// does not put it in, so there its missing is no fault.
fn friends(d: &Lists, v: &View) -> Option<(String, Color)> {
    Some(match d.friends? {
        Link::Friends(n) => (format!("好友 mod 已连接 · {n} 位好友"), US),
        Link::Waiting => ("好友 mod 已装，重启游戏后连上".into(), MUTE),
        Link::Unread => ("好友 mod 读不到好友".into(), THEM),
        Link::Missing if v.store => return None,
        Link::Missing => ("好友 mod 没装上".into(), THEM),
        Link::Unsupported => ("莱服暂不支持主播模式".into(), MUTE),
    })
}

/// The modes whose battles go up, in 设置 and in the window about the author's server.
const MODE_NAMES: [&str; 4] = ["随机", "排位", "军团战", "行动"];

/// Where each mode goes within `room`: (from the left, which strip), on to a new strip when the next does not fit.
fn mode_places(pen: &Pen, size: f32, room: f32) -> [(f32, usize); 4] {
    let (mut x, mut strip) = (0.0, 0);
    MODE_NAMES.map(|name| {
        let w = 28.0 + pen.width(name, (size, 400, INK));
        if x > 0.0 && x + w > room {
            (x, strip) = (0.0, strip + 1);
        }
        let at = (x, strip);
        x += w + 20.0;
        at
    })
}

/// How many strips `modes` takes within `room`.
pub(super) fn mode_strips(pen: &Pen, size: f32, room: f32) -> usize {
    mode_places(pen, size, room).iter().map(|p| p.1).max().unwrap_or(0) + 1
}

/// A box and the name of each mode, from `x`, in strips `step` high from `top`; each a click (`Toggle::Upload`) no
/// taller than its strip.
pub(super) fn modes(pen: &mut Pen, x: f32, top: f32, size: f32, room: f32, step: f32, v: &View) {
    for (i, (name, (dx, strip))) in MODE_NAMES.iter().zip(mode_places(pen, size, room)).enumerate() {
        let which = Hit::Toggle(Toggle::Upload(i));
        let ink = choice(size, false, v.hover == Some(which));
        let (x, top) = (x + dx, top + step * strip as f32);
        let w = 28.0 + pen.width(name, ink);
        pen.hit(Rect::new(x - 4.0, top, w + 8.0, step), which);
        pen.check(Rect::new(x, top + step / 2.0 - 10.0, 20.0, 20.0), 2.0, v.prefs.uploads[i]);
        pen.text(name, x + 28.0, top + (step - 24.0) / 2.0 + base(24.0, size), Align::Left, ink);
    }
}
