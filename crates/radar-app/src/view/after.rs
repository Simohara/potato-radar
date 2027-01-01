//! his usual, 战犯, then 赛后复盘 and 拐点. A clan battle keeps its own page (`focus.rs`).
use super::parts::*;
use super::review::{Row, SMALL};
use super::side::blend;
use super::*;
use crate::flags;
use crate::recent::{Brief, Tip};
use crate::review::{Award, Awards, Mvp, Review};
use radar_core::awards::Fact;

/// The dark ground of the MVPs, and what is written on it.
const STAGE: Color = Color::hex(0x14171b, 1.0);
const EDGE: Color = Color::hex(0x3a4048, 1.0);
const NAME: Color = Color::hex(0xaab2ba, 1.0);
const SILVER: Color = Color::hex(0xc3cad1, 1.0);
const PALE: Color = Color::hex(0xdfe3e7, 1.0);
/// The writing on a pennant, and the dark edge that lifts it off the cloth.
const THREAD: Color = Color::hex(0xffe07a, 1.0);
const SEAM: Color = Color::hex(0x4a0003, 1.0);
/// The picture of a pennant, at half its pixels: what is on it is placed at this size.
const PENNANT: (f32, f32) = (172.0, 261.5);
/// From the bottom of a pennant to the end of the words under it.
const UNDER: f32 = 86.0;
/// A medal likewise; the ground they hang on, the gold edge of either ground, and the groove of the two looks on each.
const MEDAL: f32 = 118.0;
const CABINET: Color = Color::hex(0x1b2130, 1.0);
const RIM: Color = Color::hex(0xc9982f, 1.0);
const SLOT: Color = Color::hex(0x343d52, 1.0);
const VELVET: Color = Color::hex(0x4a1a22, 1.0);
/// The less important words before the curtain.
const ROSE: Color = Color::hex(0xcdb6b2, 1.0);

pub(super) fn after(pen: &mut Pen, m: &Model, b: &Battle, d: &Lists, v: &View, y: f32) -> f32 {
    let mut r = m.review.clone().unwrap_or_default();
    // the best of the losing side may still have played below his due: he is not blamed as well
    if let Some(a) = r.awards.as_ref().filter(|_| r.settled) {
        r.blamed.retain(|s| a.mvp.iter().all(|m| m.account != s.account));
    }
    let r = &r;
    let id = b.id().unwrap_or_default();
    let awards = r.awards.as_ref().filter(|a| r.settled && !a.mvp.is_empty());
    let mut y = y;
    // the black band clear of the line under the tab; a narrow window has the coloured strip between them
    let top = if pen.pane.0 < SIDE { y } else { y + 8.0 };
    if let Some(a) = awards {
        // the jokes, not a sum of his figures: those are on his own card (user, 2026-12-30: "侦查改这里，判词还是原来的效果")
        y = stage(pen, m, a, flags::remark(r, a, &id).filter(|_| flags::shown()), b, top);
    } else if m.past.is_none() && !r.settled && d.playback.is_none() {
        y = waiting(pen, m, b, top).unwrap_or(y);
    }
    let awarded = awards.filter(|_| flags::shown());
    if let Some(a) = awarded {
        y = podium(pen, &a.given, b, &id, v, y);
    }
    y = mine(pen, m, r, d, &id, y);
    if r.settled && (m.ended || m.past.is_some()) && d.playback.is_none()
        && let Some(summary) = &r.engagement
        && let Some(me) = b.player(summary.account)
        && me.is_self && b.mode == "pvp" && b.date_time == summary.date
        && me.ship.id.parse::<u64>().ok() == Some(summary.ship)
    {
        y = engagement(pen, summary, me, y);
    }
    if awarded.is_some() {
        y = blamed(pen, r, b, &id, y);
    } else {
        y = review::people(pen, r, b, y);
    }
    if awarded.is_none_or(|a| a.partial) {
        y = review::moments(pen, r, b, y);
    }
    y = review::analysis(pen, r, b, y);
    turns(pen, m, b, d, v, y)
}

fn engagement(pen: &mut Pen, s: &radar_core::history::fire::Summary, me: &Player, y: f32) -> f32 {
    use crate::lang::{fmt, t};
    use radar_core::history::fire::{Mark, Peak};
    let (left, right) = pen.edges();
    let (title, mut y) = (Rect::new(left, y + S4, right - left, LH), pen.heading(y, "本场交火", ""));
    pen.say(title, "contribution", Words::Text("50 分表示交换相当".into()), false, 0.0);
    let clock = |t: i32| mmss(t.into());
    let score = |m: Mark| {
        let n = format!("{:.1}", m.score);
        if m.checked { n } else { fmt("{}（未核对）", &[&n]) }
    };
    let mut line = |label: String, details: Vec<String>| {
        let runs = [(label + "  ", true), (details.join("  ·  "), false)];
        let n = lay(pen, &runs, left, y + base(LH, TEXT), right - left, LH, (TEXT, 400, SAY), (TEXT, 600, INK));
        y += n as f32 * LH + S1;
    };
    let mut details = vec![];
    let title = if let Some(m) = s.cumulative {
        details.push(fmt("截至 {} 累计 {} / 100", &[&clock(m.at), &score(m)]));
        match (m.score*10.).round() as i32 {
            501.. => "累计交换占优",
            500 => "累计交换相当",
            _ => "累计交换吃亏",
        }
    } else if s.observed>0 { "仅有分段记录" } else { "仅有实况记录" };
    if s.observed>0 {
        details.push(fmt("记录 {} 段，{} 段有评分", &[&s.observed.to_string(), &s.rated.to_string()]));
    }
    if s.interrupted { details.push(t("记录有中断").into_owned()); }
    if let Some(card) = me.p13.filter(|_|s.cumulative.is_some()) {
        details.push(fmt("平时实力 {}（独立评分）", &[&int(Some(card.on_pr()))]));
    }
    line(t(title).into_owned(), details);
    for span in &s.spans {
        let mut evidence = vec![];
        if let Some(peak) = span.peak {
            evidence.push(t(match peak {
                Peak::Damage => "记录中输出最多",
                Peak::Loss => "记录中血量净降最多",
                Peak::High => "分段评分最高",
                Peak::Low => "分段评分最低",
            }).into_owned());
        }
        if let Some(d) = span.damage { evidence.push(fmt("造成 {} 伤害", &[&int(Some(d.into()))])); }
        if let Some(h) = span.hp { evidence.push(fmt("血量净变化 {} 个百分点", &[&format!("{h:+}")])); }
        if let Some(m) = span.mark {
            let label = match (m.score*10.).round() as i32 {
                501.. => "本段占优，{} 时 {} 分",
                500 => "本段相当，{} 时 {} 分",
                _ => "本段吃亏，{} 时 {} 分",
            };
            evidence.push(fmt(label, &[&clock(m.at), &score(m)]));
        }
        let time = if span.from == span.to { clock(span.from) } else { format!("{}–{}", clock(span.from), clock(span.to)) };
        line(time, evidence);
    }
    y
}

fn who(p: &Player) -> String {
    if p.is_self { crate::lang::t("你").into_owned() } else { p.short_name() }
}

/// A band across the pane from `top`, `h` high.
fn band(pen: &mut Pen, top: f32, h: f32, color: Color) {
    let (x, w) = (pen.clip.x, pen.clip.w);
    pen.fill(x, top, w, h, 0.0, color);
}

/// Where the two on the stage stand, of no height yet.
fn halves(pen: &Pen, top: f32) -> [Rect; 2] {
    let ((left, right), middle) = (pen.edges(), (pen.pane.0 + pen.pane.1) / 2.0);
    [Rect::new(left, top, middle - INSET - left, 0.0), Rect::new(middle + INSET, top, right - middle - INSET, 0.0)]
}

/// The line between them, `h` long.
fn split(pen: &mut Pen, [_, right]: &[Rect; 2], h: f32) {
    pen.fill(right.x - INSET, right.y, 1.0, h, 0.0, EDGE);
}

/// On the stage, from its top: the ship under the label, who, the big figure in a taller line, the lines under it.
const SHIP_AT: f32 = LH + S1;
const WHO_AT: f32 = SHIP_AT + LH;
const FIGURE_AT: f32 = WHO_AT + LH + S2;
const SMALL_AT: f32 = FIGURE_AT + LH + S2 + S1;

/// One on the stage: the label, the ship, who, the big figure and what it is, the lines under it.
fn star(pen: &mut Pen, at: Rect, (label, color): (&str, Color), p: Option<&Player>, name: String, (figure, of): (&str, &str), small: &[String]) {
    pen.ell(label, at.x, at.y + base(LH, TEXT), at.w, Align::Left, (TEXT, 400, color));
    let name_of = p.map_or("?", |p| p.ship_name(pen.zh));
    // a long name gets smaller before it is cut
    let ship = if pen.width(name_of, (TITLE, 600, WHITE)) <= at.w { TITLE } else { HEAD };
    pen.ell(name_of, at.x, at.y + SHIP_AT + base(LH, TITLE), at.w, Align::Left, (ship, 600, WHITE));
    pen.cut(&name, at.x, at.y + WHO_AT + base(LH, TEXT), at.w, Align::Left, (TEXT, 400, NAME));
    let line = at.y + FIGURE_AT + base(LH + S2, FIGURE);
    let ink = (FIGURE, 600, WHITE);
    pen.text(figure, at.x, line, Align::Left, ink);
    let after = pen.width(figure, ink) + S2;
    pen.ell(of, at.x + after, line, at.w - after, Align::Left, (TEXT, 400, NAME));
    for (i, s) in small.iter().enumerate() {
        pen.cut(s, at.x, at.y + SMALL_AT + LH * i as f32 + base(LH, TEXT), at.w, Align::Left, (TEXT, 400, PALE));
    }
}

/// The MVP of each side, and a remark about the battle under them.
fn stage(pen: &mut Pen, model: &Model, a: &Awards, remark: Option<&str>, b: &Battle, top: f32) -> f32 {
    let sides = halves(pen, top + S4);
    // a hidden or missing profile has a pull too, that of a stand-in: no rank of his (as `roster::rated_pull`). His due is
    // the ship's average (`due::counted`), and the card says so (user, 2026-12-23: "那就写隐藏，比普通玩家发挥好几倍")
    let paper: Vec<Vec<String>> = a.mvp.iter().map(|m| {
        let p = b.player(m.account);
        let (first, due) = if known(p) {
            (m.pull.map(|n| crate::lang::fmt("赛前胜率贡献第 {}", &[&n.to_string()])), "发挥是平时的 {}倍")
        } else {
            let word = if p.is_some_and(|p| p.status == "hidden") { "隐藏" } else { "未找到" };
            (Some(crate::lang::t(word).into_owned()), "发挥是普通玩家的 {}倍")
        };
        first.into_iter().chain(m.ratio.map(|r| crate::lang::fmt(due, &[&format!("{r:.1}")]))).collect()
    }).collect();
    // side by side where both of them have the room, else under one another
    let apart = paper.iter().zip(&sides).any(|(p, at)| pen.wide(&p.join(" · "), (TEXT, 400, PALE)) > at.w);
    let tall = SMALL_AT + LH * if apart { 3.0 } else { 2.0 };
    let ink = (HEAD, 600, WHITE);
    let (left, right) = pen.edges();
    let lines = remark.map(|s| super::pen::wrap(s, right - left, &|s| pen.wide(s, ink))).unwrap_or_default();
    let h = S4 + tall + if !lines.is_empty() { 2.0 * S3 + LH * lines.len() as f32 } else { 0.0 } + S4;
    band(pen, top, h, STAGE);
    split(pen, &sides, tall);
    for ((m, paper), at) in a.mvp.iter().zip(paper).zip(sides) {
        let at = Rect { h: tall, ..at };
        let label = match (m.won, m.ally, m.underdog) {
            (Some(true), _, true) => "胜方 · 越级 MVP",
            (Some(false), _, true) => "败方 · 越级 MVP",
            (None, true, true) => "我方 · 越级 MVP",
            (None, false, true) => "敌方 · 越级 MVP",
            (Some(true), _, false) => "胜方 MVP",
            (Some(false), _, false) => "败方 MVP",
            (None, true, false) => "我方 MVP",
            (None, false, false) => "敌方 MVP",
        };
        let color = if m.won == Some(false) { SILVER } else { GOLD };
        let sank = crate::lang::fmt("沉 {} 条", &[&format!("{:.0}", m.kills)]);
        let mut small = vec![m.damage.map_or(String::new(), |d| wan(Some(d)) + " · ") + &sank];
        small.extend(if apart { paper } else { vec![paper.join(" · ")] });
        let p = b.player(m.account);
        star(pen, at, (label, color), p, p.map_or(String::new(), who), (&int(Some(m.xp)), "裸经验"), &small);
        if let Some((pick, summary)) = contribution::preview(model, m.account, pen.zh) {
            pen.hit(at, Hit::Contribution(Some(pick)));
            let hint = crate::lang::t("点开看明细");
            pen.say(at, "mvp", Words::Text(format!("{summary}  {hint} ›")), false, 0.0);
        } else {
            pen.say(at, "mvp", Words::Table(mvp_tip(m, b, pen.zh), false), false, 0.0);
        }
    }
    if !lines.is_empty() {
        let y = top + S4 + tall + S3;
        pen.fill(pen.pane.0, y, pen.pane.1 - pen.pane.0, 1.0, 0.0, EDGE);
        for (i, line) in lines.iter().enumerate() {
            pen.put(line, left, y + S3 + base(LH, HEAD) + i as f32 * LH, Align::Left, ink);
        }
    }
    top + h
}

fn mvp_tip(m: &Mvp, b: &Battle, zh: bool) -> Tip {
    let mut pairs = vec![("裸经验".into(), int(Some(m.xp)))];
    pairs.extend(m.damage.map(|d| ("伤害".into(), wan(Some(d)))));
    pairs.push(("击杀".into(), format!("{:.0}", m.kills)));
    pairs.extend(m.spotting.map(|s| ("点亮伤害".into(), wan(Some(s)))));
    pairs.extend(next(m.next, b, zh, |xp| int(Some(xp))));
    let note = (m.ratio.is_some() && !known(b.player(m.account))).then_some("看不到战绩，不知道平时打多少，发挥是跟开同一条船的普通玩家比。");
    Tip { title: String::new(), pairs, note }
}

/// His stats are there to compare him with.
fn known(p: Option<&Player>) -> bool {
    p.is_some_and(|p| p.overall.is_some() && p.status == "ready")
}

/// "第二名", "岛风 · 8 颗".
fn next(n: Option<(i64, f64)>, b: &Battle, zh: bool, say: impl Fn(f64) -> String) -> Option<(String, String)> {
    let (account, v) = n?;
    Some(("第二名".into(), format!("{} · {}", b.player(account)?.ship_name(zh), say(v))))
}

/// Before the results are in: what the user did, and that the MVPs wait for them.
fn waiting(pen: &mut Pen, m: &Model, b: &Battle, top: f32) -> Option<f32> {
    let me = b.allies.players.iter().find(|p| p.is_self);
    let did = me.and_then(|p| p.account_id.as_deref()?.parse().ok()).and_then(|a: i64| m.did.iter().find(|d| d.account == a))?;
    let tall = SMALL_AT + LH;
    let h = S4 + tall + S4;
    band(pen, top, h, STAGE);
    let sides = halves(pen, top + S4);
    split(pen, &sides, tall);
    let [left, right] = sides;
    let life = did.sunk.map_or(crate::lang::t("存活").into_owned(), |s| format!("{} {}", crate::lang::t("沉没于"), mmss(s)));
    star(pen, left, ("你", GOLD), me, me.map_or(String::new(), Player::short_name), (&wan(Some(did.dealt())), "伤害"), &[life]);
    pen.text("MVP", right.x, right.y + base(LH, TEXT), Align::Left, (TEXT, 400, SILVER));
    pen.ell("等结算", right.x, right.y + SHIP_AT + base(LH, TITLE), right.w, Align::Left, (TITLE, 400, NAME));
    Some(top + h)
}

/// Characters one under another, centred on `x`, from `top`, each over its dark `edge`; the kit has no vertical text.
fn upright(pen: &mut Pen, text: &str, x: f32, top: f32, size: f32, gap: f32, edge: &[(f32, f32)]) {
    for (i, c) in text.chars().enumerate() {
        let y = top + size / 2.0 + (size + gap) * i as f32;
        for (dx, dy, color) in edge.iter().map(|(dx, dy)| (*dx, *dy, SEAM)).chain([(0.0, 0.0, THREAD)]) {
            pen.item(Kind::Text { text: c.into(), x: x + dx, y: y + dy, align: Align::Center, font: Font::Pennant, size, weight: 400, line_height: 0.0, color });
            pen.next();
        }
    }
}

/// Where a look of 领奖台 has its awards, its top at `y`.
struct Shelf {
    medals: bool,
    /// How many hang in each row (user, 2026-12-23: "1-6面都得排版吧"): three at most, and four in two pairs unless there
    /// is room for all of them.
    rows: Vec<usize>,
    mid: f32,
    cell: f32,
    /// Where the awards begin, and where the ground ends.
    body: f32,
    bottom: f32,
    /// A medal's width, and a pennant's: the first and the others.
    side: f32,
    large: f32,
    small: f32,
}
impl Shelf {
    fn new(n: usize, (left, right): (f32, f32), y: f32, medals: bool) -> Self {
        let room = right - left;
        let most = if n != 4 { 3 } else if room / 4.0 >= 170.0 { 4 } else { 2 };
        let rows: Vec<usize> = (0..n).step_by(most).map(|i| most.min(n - i)).collect();
        let cell = room / rows[0] as f32;
        // two pennants stay near each other in a wide window
        let cell = if medals { cell } else { cell.min(240.0) };
        // the middle one of three is the largest; in more than one row all of them are smaller
        let (large, small) = match (n, rows[0]) {
            (1, _) => (176.0, 176.0),
            (_, 2) if rows.len() > 1 => (150.0, 150.0),
            (_, 2) => (172.0, 172.0),
            (_, 3) if rows.len() > 1 => (164.0, 144.0),
            (_, 3) => (184.0, 158.0),
            _ => (158.0, 158.0),
        };
        let mut s = Shelf { medals, mid: (left + right) / 2.0, cell, body: y + 14.0 + 25.5 + 6.0, bottom: 0.0, side: MEDAL.min(cell), large: f32::min(large, cell + 8.0), small: f32::min(small, cell - 8.0), rows };
        let last = s.rows.len() - 1;
        s.bottom = if medals { s.top(last) + s.tall() + 14.0 } else { s.foot(last) + UNDER + 8.0 };
        s
    }
    fn middle(&self, row: usize, at: usize) -> f32 {
        self.mid + self.cell * (at as f32 - (self.rows[row] as f32 - 1.0) / 2.0)
    }
    /// The row and the place in it of award `i`. The rarest comes first: its pennant hangs in the middle.
    fn seat(&self, i: usize) -> (usize, usize) {
        let at = if self.medals || self.rows[0] != 3 || i > 2 { i } else { [1, 0, 2][i] };
        (i / self.rows[0], at % self.rows[0])
    }
    /// A medal with its words.
    fn tall(&self) -> f32 {
        self.side + 35.0 + 75.0
    }
    fn top(&self, row: usize) -> f32 {
        self.body + (self.tall() + 10.0) * row as f32
    }
    /// The width of pennant `i`.
    fn wide(&self, i: usize) -> f32 {
        if i == 0 { self.large } else { self.small }
    }
    /// Where the pennants of a row end; all of a row stand on one line.
    fn foot(&self, row: usize) -> f32 {
        self.body + 6.0 + cloth(self.large) + (cloth(self.small) + UNDER + 10.0) * row as f32
    }
}

/// The height of a pennant `w` wide.
fn cloth(w: f32) -> f32 {
    w * PENNANT.1 / PENNANT.0
}

/// One of 领奖台: the award, its words, the two lines of its pennant and whom that is from, and who won it.
type Prize<'a> = (&'a Award, &'static flags::Kind, &'static [String; 3], &'a Player);

/// 领奖台: whoever reached the threshold of an award, as medals or pennants, unless its switch is off (user, 2026-12-23:
/// "展开后可以切换样式", "默认显示吧"). Nobody: no podium.
fn podium(pen: &mut Pen, given: &[Award], b: &Battle, battle: &str, v: &View, y: f32) -> f32 {
    let all: Vec<Prize> = given.iter().filter_map(|a| Some((a, flags::kind(a)?, flags::pennant(a, battle)?, b.player(a.account)?))).collect();
    if all.is_empty() {
        return y;
    }
    let (open, medals) = (v.prefs.podium, v.prefs.medals);
    let (left, right) = pen.pane;
    // folded it is a heading like the others
    let (top, tall) = if open { (y + 14.0, 25.5) } else { (y + S4, LH) };
    let shelf = Shelf::new(all.len(), pen.pane, y, medals);
    // the look it is leaving, on the way to this one
    let t = v.fx.podium;
    let was = (open && t < anim::PODIUM_D).then(|| Shelf::new(all.len(), pen.pane, y, !medals));
    let sized = anim::ease_at(&anim::PODIUM_HEIGHT, t - 0.12, 0.46);
    let bottom = was.as_ref().map_or(shelf.bottom, |w| w.bottom + (shelf.bottom - w.bottom) * sized);
    if open {
        let ground = Rect::new(pen.clip.x, y, pen.clip.w, bottom - y);
        if was.is_some() {
            pen.item(Kind::PushClip { rect: ground, radius: 0.0 });
            pen.next();
        }
        if medals || was.is_some() {
            band(pen, y, bottom - y, CABINET);
        }
        if let Some(s) = [Some(&shelf), was.as_ref()].into_iter().flatten().find(|s| !s.medals) {
            let lit = anim::ease_at(&anim::PODIUM_HALL, t - 0.12, 0.34);
            hall(pen, s, ground, if medals { 1.0 - lit } else { lit }, if medals { f32::INFINITY } else { t - 0.3 });
        }
        // on their way the awards pass under the heading
        if let Some(w) = &was {
            leave(pen, &all, battle, w, t);
            hang(pen, &all, battle, &shelf, t);
            pen.item(Kind::PopClip);
            pen.next();
        }
        band(pen, y, 3.0, RIM);
        band(pen, bottom - 3.0, 3.0, RIM);
    }

    // from the right: the switch, its word, and once open the two looks
    let line = if open { top + base(25.5, 15.0) } else { heading_line(y) };
    // how far the colours of the heading have come from those of the other look, and the pill
    let turned = |other: Color, own: Color| blend(other, own, anim::ease_at(&anim::PODIUM_FADE, t, 0.2));
    let pill = anim::ease_at(&anim::PODIUM_WORDS, t, 0.32);
    let (word, ink) = (flags::say("显示"), (15.0, 400, if !open { MUTE } else if medals { turned(ROSE, NAME) } else { turned(NAME, ROSE) }));
    let tick = Rect::new(right - INSET - 20.0, top + (tall - 20.0) / 2.0, 20.0, 20.0);
    if open {
        pen.item(Kind::Fill { rect: tick, radius: 2.0, color: GOLD });
        pen.item(Kind::Icon { icon: Icon::Tick, rect: tick, color: CABINET, rotation: 0.0 });
        pen.next();
    } else {
        pen.check(tick, 2.0, false);
    }
    pen.put(word, right - 46.0, line, Align::Right, ink);
    let mut x = right - 46.0 - pen.wide(word, ink);
    pen.hit(Rect::new(x, top, right - x, tall), Hit::Toggle(Toggle::Podium));
    if open {
        let half = 46.0;
        x -= 12.0 + 2.0 * half;
        pen.fill(x, top, 2.0 * half, 25.5, 6.0, if medals { blend(VELVET, SLOT, sized) } else { blend(SLOT, VELVET, sized) });
        pen.fill(x + 2.0 + half * if medals { pill } else { 1.0 - pill }, top + 2.0, half - 4.0, 21.5, 4.0, GOLD);
        for (i, look) in ["锦旗", "勋章"].into_iter().enumerate() {
            let (at, on) = (Rect::new(x + half * i as f32, top, half, 25.5), (i == 1) == medals);
            let color = if on { turned(ink.2, CABINET) } else { turned(CABINET, ink.2) };
            if !on {
                pen.hit(at, Hit::Toggle(Toggle::Medals));
            }
            pen.put(flags::say(look), at.x + half / 2.0, line, Align::Center, (15.0, if on { 600 } else { 400 }, color));
        }
    }

    let (title, big) = (flags::say("领奖台"), (22.0, 700, GOLD));
    let half = pen.wide(title, big) / 2.0;
    let c = (left + right) / 2.0;
    if !open {
        pen.put(title, left + INSET, line, Align::Left, (HEAD, 600, INK));
    } else if c + half + 8.0 <= x {
        pen.put(title, c, top + base(25.5, 22.0), Align::Center, big);
    } else {
        pen.put(title, left + 2.0, top + base(25.5, 22.0), Align::Left, big);
    }
    if !open {
        return top + tall;
    }

    if was.is_none() {
        hang(pen, &all, battle, &shelf, t);
    }
    for (i, (a, kind, ..)) in all.iter().enumerate() {
        let (row, at) = shelf.seat(i);
        let mut pairs: Vec<_> = kind.pairs.iter().zip(&a.figures).enumerate().map(|(i, ((label, form), v))| (flags::say(label).to_string(), flags::fill(form, &flags::figure(&a.kind, i, *v)))).collect();
        pairs.extend(next(a.next, b, pen.zh, |v| flags::fill(&kind.pairs[0].1, &flags::figure(&a.kind, 0, v))));
        let tip = Tip { title: flags::say(&kind.why).into(), pairs, note: None };
        let (y, h) = if medals { (shelf.top(row), shelf.tall()) } else { (shelf.foot(row) - cloth(shelf.wide(i)), cloth(shelf.wide(i)) + UNDER) };
        pen.say(Rect::new(shelf.middle(row, at) - shelf.cell / 2.0, y, shelf.cell, h), "award", Words::Table(tip, false), false, 0.0);
    }
    bottom
}

/// What the pennants hang before: the curtain, and a light on each of the first row, coming on one after another from `t` = 0.
fn hall(pen: &mut Pen, s: &Shelf, ground: Rect, opacity: f32, t: f32) {
    pen.item(Kind::Image { image: Picture::Curtain, rect: ground, opacity });
    pen.next();
    for i in 0..s.rows[0] {
        let (c, w) = (s.middle(0, i), s.cell.min(200.0) * 1.24);
        let lit = anim::ease_at(&anim::PODIUM_BEAM, t - 0.07 * i as f32, 0.5);
        pen.item(Kind::Image { image: Picture::Beam, rect: Rect::new(c - w / 2.0, ground.y, w, s.foot(0) - ground.y), opacity: 0.9 * lit * opacity });
        pen.next();
    }
}

/// The awards in their places, `t` seconds after this look was picked: one after another the pennants drop in and the
/// medals spring up, their words after them (user, 2026-12-23: "A 落旗").
fn hang(pen: &mut Pen, all: &[Prize], battle: &str, s: &Shelf, t: f32) {
    for (i, prize) in all.iter().enumerate() {
        let (row, at) = s.seat(i);
        let (c, t) = (s.middle(row, at), t - 0.08 * (row * s.rows[0] + at) as f32);
        let said = anim::ease_at(&anim::PODIUM_WORDS, t - if s.medals { 0.38 } else { 0.5 }, 0.32);
        let up = 10.0 * (1.0 - said);
        if s.medals {
            let (top, grown) = (s.top(row), anim::ease_at(&anim::PODIUM_SPRING, t - 0.2, 0.55));
            pen.with_group(0.0, 0.0, 0.4 + 0.6 * grown, (c, top + s.side / 2.0), grown, |pen| medal(pen, prize, c, top, s.side));
            pen.with_group(0.0, up, 1.0, (c, top), said, |pen| medal_words(pen, prize, battle, c, top + s.side, s.cell));
        } else {
            let (foot, w) = (s.foot(row), s.wide(i));
            let (down, shown) = (anim::ease_at(&anim::PODIUM_DROP, t - 0.22, 0.62), anim::ease_at(&anim::PODIUM_FADE, t - 0.22, 0.2));
            pen.with_group(0.0, -90.0 * (1.0 - down), 1.0, (c, foot), shown, |pen| pennant(pen, prize, c, foot, w));
            pen.with_group(0.0, up, 1.0, (c, foot), said, |pen| pennant_words(pen, prize, c, foot, w, s.cell));
        }
    }
}

/// The awards of the look that was left `t` seconds ago, sinking away.
fn leave(pen: &mut Pen, all: &[Prize], battle: &str, s: &Shelf, t: f32) {
    for (i, prize) in all.iter().enumerate() {
        let (row, at) = s.seat(i);
        let gone = anim::ease_at(&anim::PODIUM_OUT, t - 0.02 * (row * s.rows[0] + at) as f32, 0.18);
        if gone >= 1.0 {
            continue;
        }
        let c = s.middle(row, at);
        pen.with_group(0.0, 16.0 * gone, 1.0, (c, s.body), 1.0 - gone, |pen| {
            if s.medals {
                medal(pen, prize, c, s.top(row), s.side);
                medal_words(pen, prize, battle, c, s.top(row) + s.side, s.cell);
            } else {
                pennant(pen, prize, c, s.foot(row), s.wide(i));
                pennant_words(pen, prize, c, s.foot(row), s.wide(i), s.cell);
            }
        });
    }
}

/// The figure under an award: "中雷 9 颗".
fn figure((a, kind, ..): &Prize) -> String {
    flags::fill(&kind.figure, &flags::figure(&a.kind, 0, a.figures.first().copied().unwrap_or(0.0)))
}

/// The ship and who, centred together on `c`; the name gives way.
fn winner(pen: &mut Pen, p: &Player, c: f32, line: f32, room: f32, bold: Ink, small: Ink) {
    let (ship, name) = (p.ship_name(pen.zh), who(p));
    let ship_w = pen.width(ship, bold).min(room);
    let name_w = pen.wide(&name, small).min((room - ship_w - 6.0).max(0.0));
    let left = c - (ship_w + 6.0 + name_w) / 2.0;
    pen.ell(ship, left, line, room, Align::Left, bold);
    review::fit_ell(pen, &name, left + ship_w + 6.0, line, name_w + 0.5, small);
}

/// A pennant `w` wide centred on `c`, down to `foot`.
fn pennant(pen: &mut Pen, prize: &Prize, c: f32, foot: f32, w: f32) {
    let (_, _, [first, second, from], p) = *prize;
    let k = w / PENNANT.0;
    let (x, top) = (c - w / 2.0, foot - cloth(w));
    let cloth = Rect::new(x, top, w, cloth(w));
    pen.item(Kind::Image { image: Picture::Pennant, rect: cloth, opacity: 1.0 });
    pen.next();
    let to = flags::fill("赠{}", crate::lang::t(p.ship_name(pen.zh)).as_ref());
    // a long name gets smaller, to end above the clouds
    let fit = |s: &str| (96.0 / s.chars().count() as f32).min(13.0);
    let size = fit(&to);
    upright(pen, &to, x + 140.0 * k, top + 58.0 * k, size * k, 0.0, &[(0.0, 1.0)]);
    for (line, at) in [(first, 106.0), (second, 69.0)] {
        upright(pen, flags::say(line), x + at * k, top + 55.0 * k, 31.0 * k, -1.5 * k, &[(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (1.0, 1.0)]);
    }
    let by = format!("{}{}", flags::say(from), flags::say("敬赠"));
    let size = fit(&by);
    upright(pen, &by, x + 33.0 * k, top + (154.0 - size * by.chars().count() as f32) * k, size * k, 0.0, &[(0.0, 1.0)]);
    pen.item(Kind::Image { image: Picture::Folds, rect: cloth, opacity: 0.3 });
    pen.next();
}

/// Under a pennant: the award, the figure and who.
fn pennant_words(pen: &mut Pen, prize: &Prize, c: f32, foot: f32, w: f32, cell: f32) {
    let (_, kind, _, p) = *prize;
    let size = if w > 160.0 { 22.0 } else { 19.0 };
    pen.put(flags::say(&kind.name), c, foot + 8.0 + base(28.0, size), Align::Center, (size, 700, GOLD));
    pen.put(&figure(prize), c, foot + 36.0 + base(25.5, 17.0), Align::Center, (17.0, 600, WHITE));
    winner(pen, p, c, foot + 61.5 + base(22.5, 15.0), cell - 8.0, (15.0, 600, WHITE), (15.0, 400, ROSE));
}

/// A medal `side` wide centred on `c`.
fn medal(pen: &mut Pen, prize: &Prize, c: f32, top: f32, side: f32) {
    if let Some(i) = flags::medal(prize.0) {
        pen.item(Kind::Image { image: Picture::Medal(i), rect: Rect::new(c - side / 2.0, top, side, side), opacity: 1.0 });
        pen.next();
    }
}

/// Under a medal that ends at `foot`: the award on a plate, who, the figure, and a remark.
fn medal_words(pen: &mut Pen, prize: &Prize, battle: &str, c: f32, foot: f32, cell: f32) {
    let (a, kind, _, p) = *prize;
    let (name, ink) = (flags::say(&kind.name), (16.0, 700, Color::hex(0x2a1a05, 1.0)));
    let w = pen.wide(name, ink) + 20.0;
    let plate = Rect::new(c - w / 2.0, foot + 6.0, w, 25.0);
    pen.item(Kind::Fill { rect: plate, radius: 3.0, color: Color::hex(0xe3b44a, 1.0) });
    pen.item(Kind::Border { rect: plate, radius: 3.0, color: Color::hex(0xfbe3a1, 1.0), width: 1.0 });
    pen.next();
    pen.put(name, c, plate.y + base(25.0, 16.0), Align::Center, ink);
    let row = |i: f32, size: f32| plate.y + 29.0 + 25.0 * i + base(25.0, size);
    winner(pen, p, c, row(0.0, 16.0), cell - 8.0, (16.0, 600, WHITE), (14.0, 400, NAME));
    pen.put(&figure(prize), c, row(1.0, 18.0), Align::Center, (18.0, 600, GOLD));
    let says = flags::quip(a, battle).unwrap_or_default();
    let size = (15.0 * (cell - 8.0) / pen.wide(says, (15.0, 400, SILVER))).min(15.0);
    pen.put(says, c, row(2.0, 15.0), Align::Center, (size, 400, SILVER));
}

const SPOTTING: &str = "侦察";

/// How it went for the user: the verdict with its lines, then his figures against his usual ones in this ship.
fn mine(pen: &mut Pen, m: &Model, r: &Review, d: &Lists, battle: &str, mut y: f32) -> f32 {
    let brief = m.brief.as_ref();
    let (left, right) = pen.edges();
    // opened from the history: which battle this is
    if let Some(b) = brief.filter(|_| m.past.is_some()) {
        y = history::title(pen, b, false, d, y);
    }
    // what goes between that and the next: less once the verdict is said
    let (mut gap, top) = (S4, y + S4);
    let said = brief.filter(|b| !b.v.is_empty()).map(|b| verdict(pen, b, r.awards.as_ref().map_or(&[], |a| &a.facts), battle, top));
    if let Some((end, _)) = said {
        (y, gap) = (end, S3);
    }
    if let Some((pick, summary)) = contribution::current(m).and_then(|(p, _)| contribution::preview(m, p.viewer, pen.zh)) {
        let ink = (TEXT, 400, SAY);
        let count = |pen: &Pen, x: f32| wrap(&summary, right - x, &|s| pen.wide(s, ink)).len();
        // beside the verdict where two lines do, else under it; its bar stands out to the left of the words
        let beside = said.map(|(_, edge)| edge + S3).filter(|&x| right - x >= 263.0 && count(pen, x) <= 2);
        let (x, start) = beside.map_or((left, y + gap), |x| (x, top));
        let lines = count(pen, x) as f32 * LH;
        let rect = Rect::new(x - S3, start, right - x + S3, lines.max(if beside.is_some() { y - top } else { 0.0 }));
        pen.fill(rect.x, start + S1, 3.0, rect.h - S2, 1.5, US);
        contribution::paragraph(pen, &summary, x, start + (rect.h - lines) / 2.0, right - x, ink);
        pen.hit(rect, Hit::Contribution(Some(pick)));
        pen.say(rect, "contribution", Words::Text("点开看明细".into()), false, 0.0);
        (y, gap) = (rect.bottom(), S3);
    }
    if let Some(line) = brief.and_then(recent::support_line) {
        let title = if brief.is_some_and(|b| b.v == "support") { String::new() } else { format!("{}  ", crate::lang::t("战术贡献突出")) };
        let runs = [(title, true), (line, false)];
        let lines = flow(pen, &runs, left, y + gap + base(LH, TEXT), right - left, LH, (TEXT, 400, SAY), (TEXT, 600, US));
        y += gap + lines as f32 * LH;
        gap = S3;
    }
    let mut bars = bars(brief, r);
    if bars.is_empty() {
        return y;
    }
    y += gap;
    // no average of it is kept, so it has no bar
    bars.extend(r.awards.as_ref().filter(|_| r.settled).and_then(|a| a.spotting).map(|v| (SPOTTING, wan(Some(v)), None)));
    let (label, bold, wide) = ((TEXT, 400, MUTE), (BODY, 600, INK), right - left);
    let widest = |pen: &Pen, ink: Ink, least: f32, of: &dyn Fn(&(&str, String, Option<(String, f32)>)) -> String| bars.iter().map(|b| pen.width(&of(b), ink)).fold(least, f32::max);
    let first = widest(pen, label, 40.0, &|b| b.0.into());
    let second = widest(pen, bold, 62.0, &|b| b.1.clone());
    let last = widest(pen, label, 74.0, &|b| b.2.as_ref().map_or(String::new(), |u| u.0.clone()));
    let track = (wide - first - second - last - 3.0 * S3).max(0.0);
    let team = brief.and_then(|b| Some((b, b.team_n?)));
    // a line of text and S1 over and under it, so that S2 more makes S3 at the card's edges
    let h = 2.0 * S2 + 32.0 * (bars.len() + usize::from(brief.is_some())) as f32;
    let (card, full) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    pen.fill(card, y, full, h, RADIUS, WHITE);
    let (now_x, bar) = (left + first + S3 + second, left + first + second + 2.0 * S3);
    let row = |i: usize| y + S2 + 32.0 * i as f32 + S1 + base(LH, BODY);
    for (i, (name, now, usual)) in bars.iter().enumerate() {
        let (c, line) = (y + S2 + 32.0 * i as f32 + 16.0, row(i));
        pen.text(name, left, line, Align::Left, label);
        pen.text(now, now_x, line, Align::Right, bold);
        let Some((usual, share)) = usual else {
            if *name == SPOTTING {
                continue;
            }
            // the damage's usual is the account's own, the others' an average of the battles on this computer
            let few = *name != "伤害" && r.own.as_ref().is_some_and(|o| o.few);
            pen.text(if few { "本机不足 3 场" } else { "平时 –" }, right, line, Align::Right, label);
            continue;
        };
        pen.fill(bar, c - 5.0, track, 10.0, 2.0, LINE);
        pen.fill(bar, c - 5.0, track * share, 10.0, 2.0, US);
        pen.fill(bar + track / 2.0 - 1.0, c - 9.0, 2.0, 18.0, 0.0, INK);
        pen.text(usual, right, line, Align::Right, label);
    }
    if let Some(b) = brief {
        let line = row(bars.len());
        pen.text("击杀", left, line, Align::Left, label);
        pen.text(&b.kills.to_string(), now_x, line, Align::Right, bold);
        if let Some((b, n)) = team {
            let said = crate::lang::fmt("队内经验第 {} / {}", &[&b.rank.to_string(), &n.to_string()]);
            pen.cut(&said, bar, line, right - bar, Align::Left, label);
        }
    }
    pen.tip(Rect::new(card, y, full, h), "usual");
    y + h
}

/// The user's figures: what each is, this battle's, and "平时 x" with how full the bar is (his usual fills half of it).
fn bars(b: Option<&Brief>, r: &Review) -> Vec<(&'static str, String, Option<(String, f32)>)> {
    let own = r.own.as_ref();
    let bar = |name: &'static str, own: Option<[f64; 2]>, now: Option<f64>, say: &dyn Fn(f64) -> String| {
        let usual = own.filter(|o| o[1] > 0.0).map(|o| (format!("平时 {}", say(o[1])), (o[0] / o[1] / 2.0).clamp(0.0, 1.0) as f32));
        Some((name, say(own.map(|o| o[0]).or(now)?), usual))
    };
    [
        bar("伤害", own.and_then(|o| o.damage), b.map(|b| b.damage), &|v| wan(Some(v))),
        bar("经验", own.and_then(|o| o.xp), b.and_then(|b| b.xp), &|v| int(Some(v))),
        bar("命中", own.and_then(|o| o.hit), b.filter(|b| b.shots > 0).map(|b| f64::from(b.hits) / f64::from(b.shots)), &|v| format!("{:.0}%", v * 100.0)),
        bar("存活", own.and_then(|o| o.life), b.map(|b| b.life).filter(|l| *l > 0.0), &|v| mmss(v)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// "裸经验队内第 1，击沉 2 艘，打出 319,317 伤害。", in the window's language.
fn did(facts: &[Fact]) -> String {
    use crate::lang::{fmt, now, Lang};
    let said: Vec<_> = facts.iter().map(|f| match *f {
        Fact::Sunk(s) => fmt("于 {} 沉没", &[&mmss(f64::from(s))]),
        Fact::Rank(n) => fmt("裸经验队内第 {}", &[&n.to_string()]),
        Fact::Spot(v) => fmt("侦察伤害 {}", &[&int(Some(v))]),
        Fact::Kills(v) => fmt("击沉 {} 艘", &[&int(Some(v))]),
        Fact::Cap(v) => fmt("占点 {} 分", &[&int(Some(v))]),
        Fact::Defend(v) => fmt("断占 {} 分", &[&int(Some(v))]),
        Fact::Damage(v) => fmt("打出 {} 伤害", &[&int(Some(v))]),
    }).collect();
    let (comma, stop) = match now() { Lang::En => (", ", "."), Lang::Ja => ("、", "。"), _ => ("，", "。") };
    if said.is_empty() { String::new() } else { said.join(comma) + stop }
}

#[test]
fn what_he_did_is_said_in_all_four_languages() {
    use crate::lang::{set, Lang};
    let all = [Fact::Sunk(288), Fact::Rank(3), Fact::Spot(80000.0), Fact::Kills(4.0), Fact::Cap(120.0), Fact::Defend(90.0), Fact::Damage(319317.0)];
    for (lang, end) in [(Lang::En, "319,317 damage dealt."), (Lang::Ja, "与ダメージ 319,317。"), (Lang::Tw, "造成 319,317 傷害。"), (Lang::Zh, "打出 319,317 伤害。")] {
        set(lang);
        let line = did(&all);
        assert!(line.contains("4:48") && line.ends_with(end) && (lang != Lang::En || line.is_ascii()), "{line}");
    }
    assert_eq!((did(&[Fact::Rank(1), Fact::Kills(2.0)]), did(&[])), ("裸经验队内第 1，击沉 2 艘。".into(), String::new()));
}

/// The verdict on the user's battle, large, and beside it a line on it, over what he did.
fn verdict(pen: &mut Pen, b: &Brief, facts: &[Fact], battle: &str, top: f32) -> (f32, f32) {
    let (left, right) = pen.edges();
    let (label, reason) = (recent::battle_label(&b.v), recent::reason(b));
    let color = if b.is_draw() { EVEN } else if b.win == 1 || b.v == "support" { US } else { THEM };
    // a longer word ("All Dmg No Win") gets smaller rather than leave the reason no room
    let size = if pen.width(label, (FIGURE, 600, color)) <= (right - left) * 0.4 { FIGURE } else { TITLE };
    let w = pen.width(label, (size, 600, color));
    let (x, say) = (left + w + S4, (TEXT, 400, SAY));
    let count = |pen: &Pen, s: &str| wrap(s, right - x, &|t| pen.wide(t, say)).len() as f32;
    let did = did(facts);
    // a joke, the reason in the tip alone (user, 2026-12-31: "也加上判词"); a key this build does not know has only the reason
    let first = flags::verdict(&b.v, battle).unwrap_or(&reason).to_owned();
    let above = count(pen, &crate::lang::t(&first)).max(1.0);
    let lines = above + if did.is_empty() { 0.0 } else { count(pen, &did) };
    // the first sentence on the word's baseline, the others under it
    let h = LH + S2 + LH * (lines - 1.0);
    let line = top + base(LH + S2, FIGURE);
    pen.text(label, left, line, Align::Left, (size, 600, color));
    let edge = (x + pen.width(&crate::lang::t(&first), say).max(pen.width(&did, say)) + S6).min(right);
    flow(pen, &[(first, false)], x, line, right - x, LH, say, say);
    if !did.is_empty() {
        flow(pen, &[(did, false)], x, line + LH * above, right - x, LH, say, say);
    }
    pen.say(Rect::new(left, top, edge - left, h), "reason", Words::Text(reason), true, NAV - 17.0);
    (top + h, edge)
}

/// 战犯: a line each, whoever's side he is on.
fn blamed(pen: &mut Pen, r: &Review, b: &Battle, battle: &str, y: f32) -> f32 {
    let all: Vec<_> = r.blamed.iter().filter_map(|s| Some((s, b.player(s.account)?))).collect();
    if all.is_empty() {
        return y;
    }
    let tiers = b.allies.players.iter().chain(&b.enemies.players).map(|p| p.ship.tier).filter(|&t| t > 0);
    let top_tier = tiers.clone().max().unwrap_or(0);
    let min_tier = tiers.min().unwrap_or(0);
    let is_big_top = |p: &Player| p.ship.tier > 0 && p.ship.tier == top_tier && top_tier >= min_tier + 2;
    let has_top = all.iter().any(|(_, p)| is_big_top(p));
    let top = pen.heading(y, crate::review::BLAMED, "");
    let remark = flags::blame_for(all.iter().any(|(s, _)| s.ally), has_top, battle);
    pen.put(remark, pen.edges().1, heading_line(y), Align::Right, SMALL);
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let h = 40.0 * all.len() as f32;
    pen.fill(left, top, w, h, RADIUS, WHITE);
    for (i, (s, p)) in all.into_iter().enumerate() {
        let row = Row::new(pen, Rect::new(left, top + 40.0 * i as f32, w, 40.0), i > 0);
        let times = s.times();
        let pw = (pen.width(&times, (TEXT, 600, WHITE)) + 12.0).max(52.0);
        let at = Rect::new(row.right - pw, row.c - 11.25, pw, 22.5);
        roster::pill(pen, &times, s.band, false, at, row.line);
        let figures = s.figures();
        pen.text(&figures, at.x - S2, row.line, Align::Right, SMALL);
        let end = at.x - S2 - pen.width(&figures, SMALL) - S3;
        let mut x = row.x + review::side_tag(pen, if s.ally { "我方" } else { "敌方" }, s.ally, row.x, row.c) + S2;
        if is_big_top(p) {
            let ink = (NOTE, 600, THEM);
            let bw = pen.width("班长", ink) + 12.0;
            pen.fill(x, row.c - 10.0, bw, 20.0, 4.0, Color::hex(0xf7e6e6, 1.0));
            pen.text("班长", x + bw / 2.0, row.c - 10.0 + base(20.0, NOTE), Align::Center, ink);
            x += bw + S2;
        }
        let ship = pen.ell(p.ship_name(pen.zh), x, row.line, (end - x).max(0.0), Align::Left, (BODY, 600, INK)) + S2;
        review::fit_ell(pen, &who(p), x + ship, row.line, (end - x - ship).max(0.0), SMALL);
    }
    pen.tip(Rect::new(left, y + S4, w, top + h - y - S4), "blamed");
    top + h
}

/// 拐点 of a battle that is over: when, what, from where to where, how far.
pub(super) fn turns(pen: &mut Pen, m: &Model, b: &Battle, d: &Lists, v: &View, y: f32) -> f32 {
    let (rows, note) = focus::swings(m, b, pen.zh);
    if rows.is_empty() {
        return y;
    }
    let top = pen.heading(y, "拐点", &note);
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let row_h = if b.mode == "clan" { ROW } else { 40.0 };
    let h = row_h * rows.len() as f32;
    let target = b.id().filter(|_| d.replay_at.is_none() && can_replay(m, d, v)).map(|id| Id::of(&id));
    pen.tip(Rect::new(left, y + S4, w, top + h - y - S4), "swings");
    pen.fill(left, top, w, h, RADIUS, WHITE);
    for (i, s) in rows.into_iter().enumerate() {
        let rect = Rect::new(left, top + row_h * i as f32, w, row_h);
        let time = mmss(s.to);
        let jump = target.filter(|_| s.to.is_finite() && s.to >= 0.0);
        if let Some(id) = jump {
            let hit = Hit::ReplayTurn(id, s.to as u32);
            if v.hover == Some(hit) {
                pen.fill(left, rect.y, w, row_h, 6.0, HOVER);
            }
            pen.hit(rect, hit);
            let at = mmss(f64::from((s.to as u32).saturating_sub(TURN_LEAD)));
            let tip = crate::lang::fmt("从 {} 开始复盘", &[&at]);
            pen.say(rect, "replay_turn", Words::Text(tip), true, NAV);
        }
        let row = Row::new(pen, rect, i > 0);
        let (start, ink) = if jump.is_some() {
            pen.text("▶", row.x, row.line, Align::Left, (MICRO, 600, LINK));
            (row.x + S4, (TEXT, 600, LINK))
        } else {
            (row.x, SMALL)
        };
        pen.text(&time, start, row.line, Align::Left, ink);
        let figure = (BODY, 400, if s.up { US } else { THEM });
        pen.text(&s.moved, row.right, row.line, Align::Right, figure);
        let end = row.right - pen.width(&s.moved, figure) - S3;
        let x = start + review::WHEN.max(pen.width(&time, ink) + S3);
        let why = pen.ell(&s.why, x, row.line, end - x, Align::Left, (BODY, 600, INK)) + S2;
        if pen.width(&s.beside, SMALL) <= end - x - why {
            pen.text(&s.beside, x + why, row.line, Align::Left, SMALL);
        }
    }
    top + h
}
