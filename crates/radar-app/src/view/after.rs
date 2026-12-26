//! his usual, 战犯, then 赛后复盘 and 拐点. A clan battle keeps its own page (`focus.rs`).
use super::parts::*;
use super::review::{Row, SMALL};
use super::side::blend;
use super::*;
use crate::flags;
use crate::recent::{Brief, Tip};
use crate::review::{Award, Awards, Mvp, Review};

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
        y = stage(pen, a, flags::remark(r, a, &id).filter(|_| flags::shown()), b, top);
    } else if m.past.is_none() && !r.settled && d.playback.is_none() {
        y = waiting(pen, m, b, top).unwrap_or(y);
    }
    let awarded = awards.filter(|_| flags::shown());
    if let Some(a) = awarded {
        y = podium(pen, &a.given, b, &id, v, y);
    }
    y = mine(pen, m, r, d, y);
    if awarded.is_some() {
        y = blamed(pen, r, b, &id, y);
    } else {
        y = review::people(pen, r, b, y);
    }
    if awarded.is_none_or(|a| a.partial) {
        y = review::moments(pen, r, b, y);
    }
    y = review::analysis(pen, r, b, y);
    turns(pen, m, b, y)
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
    let w = (pen.pane.1 - pen.pane.0 - 26.0) / 2.0;
    [Rect::new(pen.pane.0, top, w, 0.0), Rect::new(pen.pane.0 + w + 52.0, top, w - 26.0, 0.0)]
}

/// The line between them, `h` long.
fn split(pen: &mut Pen, [_, right]: &[Rect; 2], h: f32) {
    pen.fill(right.x - 26.0, right.y, 1.0, h, 0.0, EDGE);
}

/// One on the stage: the label, the ship, who, the big figure and what it is, the lines under it.
fn star(pen: &mut Pen, at: Rect, (label, color): (&str, Color), p: Option<&Player>, name: String, (figure, of): (&str, &str), small: &[String]) {
    let (ship, big) = if at.w >= 200.0 { (30.0, 44.0) } else { (22.0, 34.0) };
    pen.ell(label, at.x, at.y + base(22.5, 15.0), at.w, Align::Left, (15.0, 600, color));
    let name_of = p.map_or("?", |p| p.ship_name(pen.zh));
    // a long name gets smaller before it is cut
    let ship = (ship * at.w / pen.width(name_of, (ship, 700, WHITE))).clamp(18.0, ship);
    pen.ell(name_of, at.x, at.y + 22.5 + base(40.0, ship), at.w, Align::Left, (ship, 700, WHITE));
    pen.cut(&name, at.x, at.y + 62.5 + base(22.5, 15.0), at.w, Align::Left, (15.0, 400, NAME));
    let line = at.y + 91.0 + base(48.0, big);
    let ink = (big, 600, WHITE);
    pen.text(figure, at.x, line, Align::Left, ink);
    let after = pen.width(figure, ink) + 8.0;
    pen.ell(of, at.x + after, line, at.w - after, Align::Left, (15.0, 400, NAME));
    for (i, s) in small.iter().enumerate() {
        pen.cut(s, at.x, at.y + 139.0 + 22.5 * i as f32 + base(22.5, 15.0), at.w, Align::Left, (15.0, 400, PALE));
    }
}

/// The MVP of each side, and a remark about the battle under them.
fn stage(pen: &mut Pen, a: &Awards, remark: Option<&str>, b: &Battle, top: f32) -> f32 {
    let sides = halves(pen, top + 16.0);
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
    let apart = paper.iter().zip(&sides).any(|(p, at)| pen.wide(&p.join(" · "), (15.0, 400, PALE)) > at.w);
    let tall = if apart { 206.5 } else { 184.0 };
    let h = 16.0 + tall + if remark.is_some() { 12.0 + 1.0 + 10.0 + 25.5 } else { 0.0 } + 14.0;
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
        pen.say(at, "mvp", Words::Table(mvp_tip(m, b, pen.zh), false), false, 0.0);
    }
    if let Some(s) = remark {
        let y = top + 16.0 + tall + 12.0;
        pen.fill(pen.pane.0, y, pen.pane.1 - pen.pane.0, 1.0, 0.0, EDGE);
        pen.cut(s, pen.pane.0, y + 11.0 + base(25.5, 17.0), pen.pane.1 - pen.pane.0, Align::Left, (17.0, 600, WHITE));
    }
    top + h
}

fn mvp_tip(m: &Mvp, b: &Battle, zh: bool) -> Tip {
    let mut pairs = vec![("裸经验".into(), int(Some(m.xp)))];
    pairs.extend(m.damage.map(|d| ("伤害".into(), wan(Some(d)))));
    pairs.push(("击杀".into(), format!("{:.0}", m.kills)));
    pairs.extend(m.spotting.map(|s| ("点亮伤害".into(), wan(Some(s)))));
    pairs.extend(next(m.next, b, zh, |xp| int(Some(xp))));
    let what = if known(b.player(m.account)) { "胜率贡献按赛前战绩算，不看这局表现；发挥是这局伤害和裸经验跟自己平时比。" } else { "看不到战绩，不知道平时打多少，发挥是跟开同一条船的普通玩家比。" };
    Tip { title: "这一边裸经验最高的人".into(), pairs, note: m.ratio.map(|_| what) }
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
    let h = 16.0 + 161.5 + 14.0;
    band(pen, top, h, STAGE);
    let sides = halves(pen, top + 16.0);
    split(pen, &sides, 161.5);
    let [left, right] = sides;
    let life = did.sunk.map_or(crate::lang::t("存活").into_owned(), |s| format!("{} {}", crate::lang::t("沉没于"), mmss(s)));
    star(pen, left, ("你", GOLD), me, me.map_or(String::new(), Player::short_name), (&wan(Some(did.dealt())), "伤害"), &[life]);
    pen.text("MVP", right.x, right.y + base(22.5, 15.0), Align::Left, (15.0, 600, SILVER));
    pen.ell("等结算", right.x, right.y + 22.5 + base(40.0, 20.0), right.w, Align::Left, (20.0, 400, NAME));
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
    let top = y + 14.0;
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
    let line = top + base(25.5, 15.0);
    // how far the colours of the heading have come from those of the other look, and the pill
    let turned = |other: Color, own: Color| blend(other, own, anim::ease_at(&anim::PODIUM_FADE, t, 0.2));
    let pill = anim::ease_at(&anim::PODIUM_WORDS, t, 0.32);
    let (word, ink) = (flags::say("显示"), (15.0, 400, if !open { MUTE } else if medals { turned(ROSE, NAME) } else { turned(NAME, ROSE) }));
    let tick = Rect::new(right - 36.0, top + 2.75, 20.0, 20.0);
    if open {
        pen.item(Kind::Fill { rect: tick, radius: 2.0, color: GOLD });
        pen.item(Kind::Icon { icon: Icon::Tick, rect: tick, color: CABINET, rotation: 0.0 });
        pen.next();
    } else {
        pen.check(tick, 2.0, false);
    }
    pen.put(word, right - 46.0, line, Align::Right, ink);
    let mut x = right - 46.0 - pen.wide(word, ink);
    pen.hit(Rect::new(x, top, right - x, 25.5), Hit::Toggle(Toggle::Podium));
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
        pen.put(title, left + 2.0, top + base(25.5, 17.0), Align::Left, (17.0, 600, INK));
    } else if c + half + 8.0 <= x {
        pen.put(title, c, top + base(25.5, 22.0), Align::Center, big);
    } else {
        pen.put(title, left + 2.0, top + base(25.5, 22.0), Align::Left, big);
    }
    if !open {
        return top + 25.5;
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

/// How it went for the user: the verdict and why, then his figures against his usual ones in this ship.
fn mine(pen: &mut Pen, m: &Model, r: &Review, d: &Lists, mut y: f32) -> f32 {
    let brief = m.brief.as_ref();
    let (left, right) = pen.pane;
    // opened from the history: which battle this is
    if let Some(b) = brief.filter(|_| m.past.is_some()) {
        y = history::title(pen, b, false, d, y);
    }
    if let Some(b) = brief.filter(|b| !b.v.is_empty()) {
        y = verdict(pen, b, y + 14.0) + 12.0;
    } else {
        y += 14.0;
    }
    let bars = bars(brief, r);
    if bars.is_empty() {
        return y - 14.0;
    }
    let (label, bold, wide) = ((15.0, 400, MUTE), (19.0, 600, INK), right - left - 28.0);
    let widest = |pen: &Pen, ink: Ink, least: f32, of: &dyn Fn(&(&str, String, Option<(String, f32)>)) -> String| bars.iter().map(|b| pen.width(&of(b), ink)).fold(least, f32::max);
    let first = widest(pen, label, 40.0, &|b| b.0.into());
    let second = widest(pen, bold, 62.0, &|b| b.1.clone());
    let last = widest(pen, label, 74.0, &|b| b.2.as_ref().map_or(String::new(), |u| u.0.clone()));
    let track = (wide - first - second - last - 30.0).max(0.0);
    let team = brief.and_then(|b| Some((b, b.team_n?)));
    let h = 18.0 + 32.0 * (bars.len() + usize::from(brief.is_some())) as f32;
    pen.fill(left, y, right - left, h, 8.0, WHITE);
    let x = left + 14.0;
    for (i, (name, now, usual)) in bars.iter().enumerate() {
        let c = y + 8.0 + 32.0 * i as f32 + 16.0;
        mid(pen, name, x, c, Align::Left, label);
        mid(pen, now, x + first + 10.0 + second, c, Align::Right, bold);
        let Some((usual, share)) = usual else {
            // too few battles in this ship to say what is usual
            mid(pen, "平时 –", right - 14.0, c, Align::Right, label);
            continue;
        };
        let bar = x + first + second + 20.0;
        pen.fill(bar, c - 5.0, track, 10.0, 2.0, LINE);
        pen.fill(bar, c - 5.0, track * share, 10.0, 2.0, US);
        pen.fill(bar + track / 2.0 - 1.0, c - 9.0, 2.0, 18.0, 0.0, INK);
        mid(pen, usual, right - 14.0, c, Align::Right, label);
    }
    if let Some(b) = brief {
        let c = y + 8.0 + 32.0 * bars.len() as f32 + 16.0;
        mid(pen, "击杀", x, c, Align::Left, label);
        mid(pen, &b.kills.to_string(), x + first + 10.0 + second, c, Align::Right, bold);
        if let Some((b, n)) = team {
            let said = crate::lang::fmt("队内经验第 {} / {}", &[&b.rank.to_string(), &n.to_string()]);
            pen.cut(&said, x + first + second + 20.0, c - 11.25 + base(22.5, 15.0), wide - first - second - 20.0, Align::Left, label);
        }
    }
    pen.tip(Rect::new(left, y, right - left, h), "usual");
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

/// The verdict on the user's battle, large, and why beside it.
fn verdict(pen: &mut Pen, b: &Brief, top: f32) -> f32 {
    let (left, right) = pen.pane;
    let (label, reason) = (recent::battle_label(&b.v), recent::reason(b));
    let color = if b.is_draw() { EVEN } else if b.win == 1 { US } else { THEM };
    // a longer word ("All Dmg No Win") gets smaller rather than leave the reason no room
    let size = (38.0 * (right - left) * 0.4 / pen.width(label, (38.0, 700, color))).clamp(20.0, 38.0);
    let w = pen.width(label, (size, 700, color));
    let (x, say) = (left + w + 16.0, (15.0, 400, SAY));
    let lines = wrap(&crate::lang::t(&reason), right - x, &|t| pen.wide(t, say)).len().max(1) as f32;
    let h = (22.0 * lines).max(46.0);
    pen.text(label, left, top + (h - 46.0) / 2.0 + base(46.0, size), Align::Left, (size, 700, color));
    flow(pen, &[(reason.clone(), false)], x, top + (h - 22.0 * lines) / 2.0 + base(22.0, 15.0), right - x, 22.0, say, say);
    pen.say(Rect::new(left, top, right - left, h), "reason", Words::Text(reason), true, NAV - 17.0);
    top + h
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
    pen.put(remark, pen.pane.1 - 16.0, y + 14.0 + base(25.5, 17.0), Align::Right, (15.0, 400, MUTE));
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let h = 38.0 * all.len() as f32;
    pen.fill(left, top, w, h, 8.0, WHITE);
    for (i, (s, p)) in all.into_iter().enumerate() {
        let row = Row::new(pen, Rect::new(left, top + 38.0 * i as f32, w, 38.0), i > 0);
        let times = s.times();
        let pw = (pen.width(&times, (15.0, 600, WHITE)) + 12.0).max(52.0);
        let at = Rect::new(row.right - pw, row.c - 11.25, pw, 22.5);
        roster::pill(pen, &times, s.band, false, at, at.y + base(22.5, 15.0));
        let figures = s.figures();
        mid(pen, &figures, at.x - 10.0, row.c, Align::Right, SMALL);
        let end = at.x - 20.0 - pen.width(&figures, SMALL);
        let mut x = row.x + review::side_tag(pen, if s.ally { "我方" } else { "敌方" }, s.ally, row.x, row.c) + 10.0;
        if is_big_top(p) {
            let ink = (13.0, 600, THEM);
            let bw = pen.width("班长", ink) + 10.0;
            pen.fill(x, row.c - 10.0, bw, 20.0, 4.0, Color::hex(0xf7e6e6, 1.0));
            mid(pen, "班长", x + bw / 2.0, row.c, Align::Center, ink);
            x += bw + 8.0;
        }
        let ship = mid_ell(pen, p.ship_name(pen.zh), x, row.c, (end - x).max(0.0), (16.0, 600, INK)) + 10.0;
        review::fit_ell(pen, &who(p), x + ship, row.c - 11.25 + base(22.5, 15.0), (end - x - ship).max(0.0), SMALL);
    }
    pen.tip(Rect::new(left, y + 14.0, w, top + h - y - 14.0), "blamed");
    top + h
}

/// 拐点 of a battle that is over: when, what, from where to where, how far.
fn turns(pen: &mut Pen, m: &Model, b: &Battle, y: f32) -> f32 {
    let (rows, note) = focus::swings(m, b, pen.zh);
    if rows.is_empty() {
        return y;
    }
    let top = pen.heading(y, "拐点", &note);
    let (left, w) = (pen.pane.0, pen.pane.1 - pen.pane.0);
    let h = 38.0 * rows.len() as f32;
    pen.fill(left, top, w, h, 8.0, WHITE);
    for (i, s) in rows.into_iter().enumerate() {
        let row = Row::new(pen, Rect::new(left, top + 38.0 * i as f32, w, 38.0), i > 0);
        mid(pen, &s.at, row.x, row.c, Align::Left, SMALL);
        let figure = (19.0, 600, if s.up { US } else { THEM });
        mid(pen, &s.moved, row.right, row.c, Align::Right, figure);
        let end = row.right - pen.width(&s.moved, figure) - 10.0;
        let x = row.x + 48.0;
        let why = mid_ell(pen, &s.why, x, row.c, end - x, (16.0, 600, INK)) + 10.0;
        if pen.width(&s.beside, SMALL) <= end - x - why {
            mid(pen, &s.beside, x + why, row.c, Align::Left, SMALL);
        }
    }
    pen.tip(Rect::new(left, y + 14.0, w, top + h - y - 14.0), "swings");
    top + h
}
