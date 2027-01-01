//! tells it in numbers and seats (`radar_cli::story`); here they are only put to words, already in the window's language.
use super::*;
use crate::deficit::points;
use crate::lang::{fmt, t};
use super::pen::Words as Tip;
use super::side::blend;
use radar_core::live::away::{moved, shift, Away};
use radar_cli::story::{Fact, Flag, Kind as Of, Part, Row, Since, Source, Stand, Stop, Story, What, Window};

/// The pages of its details.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WhyTab {
    Last,
    Stands,
    Past,
    Recent,
    Origin,
}
impl WhyTab {
    pub(crate) const ALL: [(WhyTab, &'static str, &'static str); 5] =
        [(WhyTab::Last, "刚才", "why_last"), (WhyTab::Stands, "当前", "why_stands"), (WhyTab::Past, "余波", "why_past"), (WhyTab::Recent, "最近", "why_recent"), (WhyTab::Origin, "来源", "why_origin")];
    /// The server works these out only while they are on show.
    pub fn deep(self) -> bool {
        matches!(self, WhyTab::Past | WhyTab::Origin)
    }
}

/// How long a line with something new stands on yellow, and when that starts to fade.
pub const WHY_GLOW: (f32, f32) = SINK_GLOW;
/// How yellow it is that long after, 6 to 0: it fades a step at a time, a frame each, not as fast as the screen goes.
pub(crate) fn fade(since: f32) -> u8 {
    ((WHY_GLOW.0 - since) / 0.1).ceil().clamp(0.0, 6.0) as u8
}
/// When the next step is due.
pub(crate) fn fades_in(since: f32) -> Option<f32> {
    let step = fade(since);
    (step > 0).then(|| WHY_GLOW.0 - 0.1 * f32::from(step - 1) - since)
}
/// A line of the three (what happened, and the small print under it), and one of the details, with nothing in it wrapped.
const LINE_H: f32 = S1 + LH + LH_NOTE + S1;
const DETAIL_H: f32 = LH + S1;
/// The lines there is always room for, so that what is under them stays where it is while nothing wraps.
const LINES: usize = 3;
/// A change this long ago is not what is going on any more.
const LAST_S: i32 = 30;

fn recent(m: &Model, s: &Story, w: &Window, replay: bool) -> bool {
    let live = !replay && m.joint.as_ref().is_some_and(|j| j.battle.is_some() || j.viewer.is_some());
    let now = if live { m.frame.as_ref().and_then(|f| f.sec).map_or(s.t, |v| v.floor() as i32) } else { s.t };
    (0..=LAST_S).contains(&now.saturating_sub(w.t))
}

/// A ship or a zone, as `Hit::Pin` and the server count them.
pub(crate) fn trackable(key: u8) -> bool {
    key < 24 || (26..=30).contains(&key)
}
/// The key of a player's ship.
pub(super) fn seat_of(m: &Model, account: i64) -> Option<u8> {
    let i = m.joint.as_ref()?.seats.iter().position(|a| *a == account)?;
    u8::try_from(i).ok()
}
/// Whether the ship or zone `key` is the one tracked, or under the pointer somewhere on the page.
pub(super) fn lit(v: &View, key: Option<u8>) -> bool {
    key.is_some() && (key == v.pin || v.hover == key.map(Hit::Pin))
}
/// Round what is `lit`.
pub(super) fn ring(pen: &mut Pen, r: Rect) {
    pen.item(Kind::Border { rect: Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0), radius: 7.0, color: EVEN, width: 1.5 });
    pen.next();
}

fn side(v: f64) -> Color {
    match points(v).chars().next() {
        Some('+') => US,
        Some('−') => THEM,
        _ => MUTE,
    }
}
fn share(v: f64) -> String {
    // next to nothing is not nothing: 0% would read as sunk
    if v > 0.0 && v < 0.005 { "<1%".into() } else { format!("{:.0}%", v * 100.0) }
}
fn clock(s: i32) -> String {
    mmss(f64::from(s.max(0)))
}
fn span(from: i32, to: i32) -> String {
    if from == to { clock(from) } else { format!("{}–{}", clock(from), clock(to)) }
}
/// `word` in the window's language, then `rest`.
fn with(word: &str, rest: impl std::fmt::Display) -> String {
    format!("{} {rest}", t(word))
}
fn versus(p: [i32; 2]) -> String {
    format!("{}:{}", p[0], p[1])
}

/// Why a zone that changed hands counts against who took it: all of it and a little more was in the chance while they were
fn early(p: &Part) -> Option<String> {
    let What::Zone { from, to, .. } = &p.what else { return None };
    if p.kind != Of::Change || from[0] == to[0] {
        return None;
    }
    let word = match (to[0], points(p.v).chars().next()) {
        (1, Some('−')) => "占领途中已提前加分，占下后回落",
        (-1, Some('+')) => "占领途中已提前扣分，占下后回升",
        _ => return None,
    };
    Some(t(word).into_owned())
}

/// One thing in words: whose it is, what it is, what happened to it (and the same shorter), and the small print.
#[derive(Default)]
struct Told {
    ours: Option<bool>,
    name: String,
    what: String,
    brief: String,
    more: Vec<String>,
    /// Part of the line above.
    sub: bool,
}

struct Words<'a> {
    m: &'a Model,
    b: &'a Battle,
    zh: bool,
    /// Of a playback, which has no deep pages (`WhyTab::deep`): they would more than double the wait for it.
    replay: bool,
}

impl Words<'_> {
    fn player(&self, seat: u8) -> Option<&Player> {
        self.b.player(*self.m.joint.as_ref()?.seats.get(usize::from(seat))?)
    }
    /// With who sails it where the side has two of that ship.
    fn ship(&self, seat: u8) -> String {
        let Some(p) = self.player(seat) else { return "?".into() };
        let name = t(p.ship_name(self.zh)).into_owned();
        let team = if seat < 12 { &self.b.allies } else { &self.b.enemies };
        if team.players.iter().filter(|o| o.ship.id == p.ship.id).count() < 2 {
            return name;
        }
        format!("{name} ({})", if p.is_self { t("你").into_owned() } else { p.short_name() })
    }
    fn zone(key: u8) -> String {
        t(["A点", "B点", "C点", "D点", "E点"][usize::from((key - 26).min(4))]).into_owned()
    }
    fn front(front: u8) -> String {
        t(["左路", "中路", "右路", "位置不明"][usize::from(front.min(3))]).into_owned()
    }
    /// A zone as it stands: whose, or who takes it and how far that is.
    fn hold(own: i32, cap: i32, at: Option<f64>) -> String {
        let at = at.filter(|a| *a > 0.0).map(share);
        match (cap, at) {
            (1, Some(at)) if own != 1 => with("我方在占", at),
            (-1, Some(at)) if own != -1 => with("敌方在占", at),
            (1, None) if own != 1 => t("我方在占").into_owned(),
            (-1, None) if own != -1 => t("敌方在占").into_owned(),
            _ => t(["敌方控制", "中立", "我方控制"][(own.clamp(-1, 1) + 1) as usize]).into_owned(),
        }
    }
    fn taken(by: i32) -> String {
        t(["被敌方占领", "变成中立", "被我方占领"][(by.clamp(-1, 1) + 1) as usize]).into_owned()
    }
    fn formerly(by: i32) -> String {
        t(["原属敌方", "原本中立", "原属我方"][(by.clamp(-1, 1) + 1) as usize]).into_owned()
    }

    fn fact(&self, f: &Fact) -> Told {
        let mut more = vec![];
        if let Some(h) = &f.ship {
            let hp = h.base.zip(h.hp).filter(|(a, b)| share(a.1) != share(b.1)).map(|(a, b)| [share(a.1), share(b.1)]);
            let sunk = || t("沉没").into_owned();
            let (what, brief) = match (&hp, h.sunk) {
                (Some([a, b]), Some(_)) => (format!("{} · {}", with("血量", format!("{a}→{b}")), sunk()), sunk()),
                (None, Some(_)) => (sunk(), sunk()),
                (Some([a, b]), None) => (with("血量", format!("{a}→{b}")), format!("{a}→{b}")),
                (None, None) => (t("受到攻击").into_owned(), t("受到攻击").into_owned()),
            };
            if let Some((_, by)) = &h.focus {
                let by: Vec<_> = by.iter().map(|s| self.ship(*s)).collect();
                more.push(fmt("{}条船同时打：{}", &[&by.len().to_string(), &by.join(&t("、"))]));
            }
            more.push(Self::front(f.front));
            more.extend(f.zones.iter().map(|z| t(["A点内", "B点内", "C点内", "D点内", "E点内"][usize::from(*z).min(4)]).into_owned()));
            more.push(span(f.start, f.t));
            if h.healed {
                more.push(t("中途回过血").into_owned());
            }
            return Told { ours: Some(f.key < 12), name: self.ship(f.key), what, brief, more, sub: false };
        }
        let mut what = String::new();
        if let Some(h) = &f.zone {
            // what came last: it changed hands, the taking stopped or fell back, or it goes on
            let (now, stop) = (h.now.map(|n| (n.1, n.2, Some(n.3))), h.stopped.filter(|s| h.now.is_none_or(|n| n.2 == 0 || s.0 >= n.0)));
            let flip = h.flip.filter(|x| stop.is_none_or(|s| s.0 <= x.0) && now.is_none_or(|n| n.1 == 0 || n.1 == n.0));
            what = match (flip, stop, now) {
                (Some(x), ..) => Self::taken(x.2),
                (_, Some((_, Stop::Off)), _) => t("没人占了").into_owned(),
                (_, Some((_, Stop::Back(at))), _) => with("占领退到", share(at)),
                (.., Some((own, cap, at))) => Self::hold(own, cap, at),
                _ => Self::hold(h.began[0], h.began[1], h.share),
            };
            more.extend(h.flip.map(|x| x.1).or(h.was).map(Self::formerly));
            if f.front < 3 {
                more.push(Self::front(f.front));
            }
        }
        more.push(span(f.start, f.t));
        Told { name: Self::zone(f.key), brief: what.clone(), what, more, ..Told::default() }
    }

    /// `from`..`to`: the seconds a change was measured over.
    fn part(&self, p: &Part, stand: Option<&Stand>, during: Option<(i32, i32)>) -> Told {
        let mut more = vec![];
        let ship = |what: String| Told { ours: Some(p.i < 12), name: self.ship(p.i), brief: what.clone(), what, ..Told::default() };
        let named = |name: &str, what: String| Told { name: t(name).into_owned(), brief: what.clone(), what, ..Told::default() };
        let place = |front: &u8| if *front < 3 { vec![Self::front(*front)] } else { vec![] };
        let score = |a: [i32; 2], b: [i32; 2]| format!("{}→{}", versus(a), versus(b));
        let mut told = match (&p.what, p.kind) {
            (_, Of::Now) => return self.amount(p.i, stand),
            (What::Sunk { at, front }, kind) => {
                more = place(front);
                if kind == Of::Change {
                    more.push(clock(*at));
                }
                ship(t("沉没").into_owned())
            }
            (What::Health { from, to, front }, _) => {
                more = place(front);
                let (a, b) = (share(f64::from(*from)), share(f64::from(*to)));
                Told { brief: format!("{a}→{b}"), ..ship(with("血量", format!("{a}→{b}"))) }
            }
            (What::Read { front }, _) => {
                more = place(front);
                ship(t("第一次看到血量").into_owned())
            }
            (What::Fight { front }, _) => {
                more = place(front);
                ship(t("交火变化").into_owned())
            }
            (What::Others, _) => named("其他船", t("血量与交火").into_owned()),
            (What::Score { from, to }, _) => named("比分", score(*from, *to)),
            (What::Zones, _) => named("比分与占点", String::new()),
            (What::Zone { at, from, to }, kind) => {
                more.extend(early(p));
                if kind == Of::Change {
                    more.push(clock(*at));
                }
                let what = if from[0] != to[0] { Self::taken(to[0]) } else if to[1] == 0 { t("没人占了").into_owned() } else { Self::hold(to[0], to[1], None) };
                more.extend((from[0] != to[0]).then(|| Self::formerly(from[0])));
                Told { name: Self::zone(p.i), brief: what.clone(), what, ..Told::default() }
            }
            (What::Progress { from, to }, _) => {
                let what = with("占领进度", format!("{}→{}", share(f64::from(*from)), share(f64::from(*to))));
                Told { name: Self::zone(p.i), brief: what.clone(), what, ..Told::default() }
            }
            (What::Reading, _) => Told { name: Self::zone(p.i), what: t("占点读数").into_owned(), ..Told::default() },
            (What::Front { found }, _) => {
                let ships: Vec<_> = found.iter().map(|s| self.ship(*s)).collect();
                let what = if ships.is_empty() { t("位置与视野").into_owned() } else { with("发现", ships.join(&t("、"))) };
                let front = p.i.saturating_sub(31);
                named(["左路", "中路", "右路", "位置不明"][usize::from(front.min(3))], what)
            }
            (What::Rest, _) => named(["其他信号", "时间与先前战况", "显示平滑"][usize::from(p.i.saturating_sub(35).min(2))], String::new()),
        };
        if let Some([a, b]) = p.score {
            more.push(with("比分", score(a, b)));
        }
        if let Of::Past(from, at) = p.kind {
            more.push(span(from, at));
        }
        more.extend(during.map(|(a, b)| span(a, b)));
        told.more = more;
        told
    }

    /// One of the ten amounts the chance stands on.
    fn amount(&self, i: u8, s: Option<&Stand>) -> Told {
        let i = usize::from(i.min(9));
        let name = crate::deficit::AMOUNTS[i];
        let what = s.map_or(String::new(), |s| match i {
            0 => with("存活", versus(s.alive)),
            1 => versus(s.score),
            2 => s.held.iter().map(|&(z, own, cap)| format!("{} {}", char::from(b'A' + z), Self::hold(own, cap, None))).collect::<Vec<_>>().join(" · "),
            3 => (0..3u8).map(|k| format!("{} {}:{}", Self::front(k), s.fronts[0][usize::from(k)], s.fronts[1][usize::from(k)])).collect::<Vec<_>>().join(" · "),
            // the opening's line-ups and what has moved it most since
            5 if s.since.is_some() => {
                let mut v: Vec<(String, f64)> = s.since.iter().flatten().take(3).map(|p| (self.since(s, p), p.v)).map(|(t, v)| (sentence(&t, ""), v)).collect();
                v.push((t("开局阵容").into_owned(), s.lineup));
                v.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
                v.iter().filter(|p| points(p.1) != "0").take(3).map(|(n, v)| format!("{n} {}", points(*v))).collect::<Vec<_>>().join(" · ")
            }
            _ => String::new(),
        });
        Told { name: t(name).into_owned(), brief: what.clone(), what, more: s.map(|s| with("截至", clock(s.t))).into_iter().collect(), ..Told::default() }
    }

    /// A ship, a zone or a front in 综合局势 by now.
    fn since(&self, s: &Stand, p: &Since) -> Told {
        let named = |name: String, what: String| Told { name, what, sub: true, ..Told::default() };
        match p.key {
            0..=23 => {
                let what = match p.hp {
                    Some(0.0) => t("沉没").into_owned(),
                    Some(hp) => with("血量", share(hp.into())),
                    None => String::new(),
                };
                Told { ours: Some(p.key < 12), ..named(self.ship(p.key), what) }
            }
            25 => named(t("比分").into_owned(), versus(s.score)),
            26..=30 => {
                let held = s.held.iter().find(|h| h.0 + 26 == p.key).map_or([0, 0], |h| [h.1, h.2]);
                named(Self::zone(p.key), Self::hold(held[0], held[1], None))
            }
            _ => named(Self::front(p.key.saturating_sub(31)), t("位置与视野").into_owned()),
        }
    }

    fn away(&self) -> &[Away] {
        self.m.joint.as_ref().map_or(&[], |j| &j.away)
    }
    /// The model's own `p` points at `t` (already carrying local hidden + server bias + 个人修正) as the window shows them: with
    /// those away then in it.
    fn shown(&self, p: f64, t: i32) -> f64 {
        crate::deficit::shown(self.away(), p, t)
    }
    fn named(&self, a: &Away) -> String {
        let name = self.b.player(a.account).map_or("?".into(), |p| t(p.ship_name(self.zh)));
        fmt(if a.ally { "我方 {}" } else { "敌方 {}" }, &[&name])
    }
    /// Those away at `t`, since when; None when there is nobody.
    fn gone(&self, t: i32) -> Option<Told> {
        let v: Vec<_> = self.away().iter().filter(|a| a.at(t.into())).map(|a| fmt("{} {} 起", &[&self.named(a), &mmss(a.from as f64)])).collect();
        (!v.is_empty()).then(|| Told { name: crate::lang::t("掉线").into_owned(), what: v.join(" · "), ..Told::default() })
    }
    /// Who went and who came back over a change.
    fn went(&self, w: &Window) -> Told {
        let v: Vec<_> = self.away().iter().filter_map(|a| match [w.from, w.t].map(|t| a.at(t.into())) {
            [false, true] => Some(fmt("{} 掉线", &[&self.named(a)])),
            [true, false] if a.back => Some(fmt("{} 重连", &[&self.named(a)])),
            [true, false] => Some(fmt("{} 沉没", &[&self.named(a)])),
            _ => None,
        }).collect();
        Told { name: t("掉线").into_owned(), what: v.join(" · "), ..Told::default() }
    }

    fn row(&self, r: &Row, s: &Story) -> Told {
        let window = s.window.as_ref().filter(|w| r.part.as_ref().is_some_and(|p| p.1.kind == Of::Change && p.0 == w.t));
        match (&r.fact, &r.part) {
            (Some(f), part) => {
                let mut told = self.fact(f);
                told.more.splice(0..0, part.as_ref().and_then(|(_, p)| early(p)));
                told
            }
            (None, Some((_, p))) => self.part(p, s.stand.as_ref(), window.map(|w| (w.from, w.t))),
            _ => Told::default(),
        }
    }
}

/// What a figure is about: the change just now, what the chance stands on, or what is still felt.
fn basis(k: Of) -> &'static str {
    match k {
        Of::Change => "刚才",
        Of::Now => "当前",
        Of::Past(..) => "余波",
    }
}

/// What 胜率解读 is about, where the battle has it.
pub(super) fn told(m: &Model) -> Option<&JointDisplay> {
    m.joint.as_ref().filter(|j| j.active && j.seats.len() == 24)
}

/// 胜率解读, its switch and 详情 on its heading. Nothing where the battle has none.
pub(super) fn card(pen: &mut Pen, m: &Model, b: &Battle, v: &View, replay: bool, y: f32) -> f32 {
    let Some(j) = told(m) else { return y };
    let on = v.prefs.why;
    let ((left, right), (first, last)) = (pen.pane, pen.edges());
    let top = pen.heading(y, "胜率解读", "");
    let line = heading_line(y);
    pen.tip(Rect::new(left, y + S4, right - left, LH), "why");
    pen.check(Rect::new(last - 20.0, y + S4 + 2.0, 20.0, 20.0), 2.0, on);
    pen.hit(Rect::new(last - 30.0, y + S4, right - last + 30.0, LH), Hit::Toggle(Toggle::Why));
    if !on {
        return top;
    }
    let (open, ink) = (v.why.is_some(), (TEXT, 400, if v.hover == Some(Hit::Why) { INK } else { MUTE }));
    let (word, end) = (if open { "收起" } else { "详情" }, last - 20.0 - S3);
    let from = end - pen.width(word, ink);
    pen.text(word, end, line, Align::Right, ink);
    pen.hit(Rect::new(from, y + S4, end - from, LH), Hit::Why);
    // once, outside the sliding pages and above even a pinned row or a disconnect
    let heavy = !replay && m.important().is_some_and(|f| f.urgent || (v.why == Some(WhyTab::Recent) && f.heavy.is_some()));
    let top = if heavy {
        let card = pen.card(top);
        let told = Told {
            name: t("回港要排队了").into_owned(),
            what: t("5:01–8:00，两边都可能掉两艘以上。").into_owned(),
            more: vec![t("头班船就别抢了。").into_owned()], ..Default::default()
        };
        let h = two_lines(pen, &told, None, BODY, top, None, v, 1.0, "why_recent");
        pen.grow(card, h);
        top + h + S2
    } else { top };
    let Some(s) = &j.story else {
        // it goes on from the next second on
        pen.fill(left, top, right - left, LINE_H * LINES as f32, RADIUS, WHITE);
        pen.text("等待战况", first, top + S3 + base(LH, BODY), Align::Left, (BODY, 400, MUTE));
        return top + LINE_H * LINES as f32;
    };
    // Legacy recordings lack the binding and the live curve. Leave dated replay data alone.
    let verified;
    let s = if replay || m.past.is_some() || (j.battle.is_none() && j.viewer.is_none()) {
        s
    } else {
        verified = crate::deficit::checked(m, s);
        &verified
    };
    let words = Words { m, b, zh: v.prefs.zh, replay };
    if let Some(w) = s.window.as_ref().filter(|w| recent(m, s, w, replay)) {
        let net = format!("{} {}", span(w.from, w.t), with("净变化", points(words.shown(w.p[1], w.t) - words.shown(w.p[0], w.from))));
        let x = first + pen.width("胜率解读", (HEAD, 600, INK)) + S2;
        pen.cut(&net, x, line, (from - S3 - x).max(0.0), Align::Left, (TEXT, 400, MUTE));
    }
    let card = pen.card(top);
    let mut at = top;
    if let Some(key) = v.pin {
        at += pinned(pen, &words, s, key, v, at);
        pen.hairline(left, at, right - left);
    }
    at = under(pen, &words, j, s, v, at);
    pen.grow(card, at - top);
    at
}

/// The lines, or with 详情 open its pages. Never both: the pages say all the lines do, some of it as of another second.
/// On the way from one to the other (`Fx::why_turn`) the card goes to its new height while the old words fade where they
/// stood and the new ones take their place, line after line. Returns the bottom.
fn under(pen: &mut Pen, words: &Words, j: &JointDisplay, s: &Story, v: &View, top: f32) -> f32 {
    let (since, (from, tall)) = (v.fx.why_turn, v.fx.why_from);
    let draw = |pen: &mut Pen, what: Option<WhyTab>, named: bool, y: f32| match what {
        Some(tab) => {
            let y = if named { y } else { tabs(pen, tab, v, words.replay, y) };
            details(pen, words, s, tab, v, y)
        }
        None => lines(pen, words, j, s, v, y),
    };
    if since >= anim::WHY_D {
        let end = draw(pen, v.why, false, top);
        pen.heights[2] = end - top;
        return end;
    }
    let (began, hits, tips) = (pen.items.len(), pen.hits.len(), pen.tips.len());
    // from page to page their names stay, and the new one comes from its side; otherwise it comes the way the card goes
    let both = from.zip(v.why);
    let y = both.map_or(top, |(_, tab)| tabs(pen, tab, v, words.replay, top));
    let (dx, dy) = match both {
        Some((was, now)) => (if now as u8 > was as u8 { 14.0 } else { -14.0 }, 0.0),
        None => (0.0, if v.why.is_some() { -10.0 } else { 10.0 }),
    };
    // nothing of the old one answers the pointer any more
    let (old, clip) = (pen.items.len(), std::mem::replace(&mut pen.clip, Rect::new(0.0, 0.0, 0.0, 0.0)));
    let ended = draw(pen, from, both.is_some(), y);
    pen.clip = clip;
    let new = pen.items.len();
    let end = draw(pen, v.why, both.is_some(), y);
    // both from the top down, a new line right behind the old one in its place: the card is never bare
    for (i, item) in pen.items[old..].iter_mut().enumerate() {
        let down = match &item.kind {
            Kind::Fill { rect, .. } => rect.y,
            Kind::Text { y, .. } => *y,
            _ => y,
        };
        let t = since - anim::WHY_STAGGER * ((down - y) / (end.max(ended) - y)).clamp(0.0, 1.0);
        if old + i < new {
            shade(std::slice::from_mut(item), 1.0 - anim::ease_at(&anim::PAGE_LEAVE, t, anim::WHY_OUT_D), 0.0, 0.0);
        } else {
            let t = t - anim::WHY_OUT_D;
            let left = 1.0 - anim::ease_at(&anim::DRAWER_OPEN, t, anim::WHY_IN_D);
            shade(std::slice::from_mut(item), anim::ease_at(&anim::PAGE_FADE, t, anim::PAGE_FADE_D), dx * left, dy * left);
        }
    }
    // the old one is gone for good once its last line is
    if since >= anim::WHY_STAGGER + anim::WHY_OUT_D {
        pen.items.drain(old..new);
    }
    let h = tall + (end - top - tall) * anim::ease_at(&anim::DRAWER_CLOSE, since, anim::WHY_CARD_D);
    let seen = Rect::new(pen.pane.0, top, pen.pane.1 - pen.pane.0, h);
    pen.items.insert(began, Item { id: pen.id, kind: Kind::PushClip { rect: seen, radius: 0.0 } });
    pen.item(Kind::PopClip);
    pen.next();
    pen.hits[hits..].iter_mut().for_each(|h| h.0 = parts::within(h.0, seen));
    pen.tips[tips..].iter_mut().for_each(|t| t.0 = parts::within(t.0, seen));
    pen.heights[2] = h;
    top + h
}

/// The three lines, whoever is away above them and what else goes on under them. Returns the bottom.
fn lines(pen: &mut Pen, words: &Words, j: &JointDisplay, s: &Story, v: &View, mut at: f32) -> f32 {
    let ((left, right), (first, last)) = (pen.pane, pen.edges());
    // who is away moves the number on screen, not the model's that the rest is about
    if let Some((told, &(t, _, _, p))) = j.curve.last().and_then(|c| Some((words.gone(c.0)?, c))) {
        let own = moved(p, -shift(&j.away, t.into()));
        at += two_lines(pen, &told, Some((100.0 * (p - own), basis(Of::Now))), BODY, at, None, v, 0.0, "why_row");
        pen.hairline(left, at, right - left);
    }
    // the one tracked has its line above; what came up beside the others takes its place
    let rows: Vec<_> = s.rows.iter().chain(&s.extra).filter(|r| Some(r.key) != v.pin).collect();
    let from = at;
    for (i, r) in rows.iter().take(LINES).enumerate() {
        let figure = r.part.as_ref().map(|(_, p)| (p.v, basis(p.kind)));
        // the first is what a running battle's page is opened for
        let h = two_lines(pen, &words.row(r, s), figure, if i == 0 { TITLE } else { BODY }, at, Some(r.key).filter(|k| trackable(*k)), v, glow(v, r.key), "why_row");
        if i > 0 {
            pen.hairline(left, at, right - left);
        }
        at += h;
    }
    if rows.is_empty() && (words.replay || !words.m.important().is_some_and(|f| f.urgent)) {
        pen.text("平静", first, at + S3 + base(LH, BODY), Align::Left, (BODY, 400, MUTE));
    }
    at = at.max(from + LINE_H * LINES as f32);
    if rows.len() > LINES {
        pen.hairline(left, at, right - left);
        let all: Vec<_> = rows[LINES..].iter().map(|r| words.row(r, s)).map(|t| sentence(&Told { what: t.brief.clone(), ..t }, "")).collect();
        let line = at + base(DETAIL_H, NOTE);
        at += DETAIL_H + run(pen, &with("同时", all.join(" · ")), (first, line), (first, last), LH_NOTE, (NOTE, 400, WARN)).1 - line;
    }
    at
}

/// How yellow the line of `key` is.
fn glow(v: &View, key: u8) -> f32 {
    f32::from(v.fx.why.iter().filter(|w| w.0 == key).map(|w| fade(w.1)).max().unwrap_or(0)) / 6.0
}

/// `text` from `at` on, then from `left` on lines `lh` apart. It breaks between its parts; one with no room on a line of
/// its own breaks where any text does. Returns where it ends.
fn run(pen: &mut Pen, text: &str, at: (f32, f32), (left, right): (f32, f32), lh: f32, ink: Ink) -> (f32, f32) {
    if text.is_empty() {
        return at;
    }
    let mut lines = vec![String::new()];
    for part in text.split(" · ") {
        let room = right - if lines.len() == 1 { at.0 } else { left };
        let last = lines.last_mut().unwrap();
        let more = if last.is_empty() { part.to_owned() } else { format!("{last} · {part}") };
        if pen.wide(&more, ink) <= room {
            *last = more;
        } else {
            lines.extend(wrap(part, right - left, &|s| pen.wide(s, ink)));
        }
    }
    let mut end = at;
    for (i, line) in lines.iter().enumerate() {
        let from = (if i == 0 { at.0 } else { left }, at.1 + lh * i as f32);
        end = (if line.is_empty() { from.0 } else { from.0 + pen.cut(line, from.0, from.1, right - from.0, Align::Left, ink) }, from.1);
    }
    end
}

/// Whose, what and how over where, when and who; how far it moves the chance at the right. Its name in `size`, and in
/// `TITLE` the figure too. Returns its height.
#[allow(clippy::too_many_arguments)]
fn two_lines(pen: &mut Pen, told: &Told, figure: Option<(f64, &'static str)>, size: f32, y: f32, key: Option<u8>, v: &View, glow: f32, tip: &'static str) -> f32 {
    let mut r = Rect::new(pen.pane.0, y, pen.pane.1 - pen.pane.0, LINE_H);
    let under = pen.items.len();
    if glow > 0.0 {
        pen.fill(r.x, r.y, r.w, r.h, RADIUS, blend(WHITE, Color::hex(0xfdf0d5, 1.0), glow));
    } else if key.is_some() && v.hover == key.map(Hit::Pin) {
        pen.fill(r.x, r.y, r.w, r.h, RADIUS, HOVER);
    }
    let filled = pen.items.len() > under;
    let (one, two) = (r.y + S1 + base(LH, size), r.y + S1 + LH + base(LH_NOTE, NOTE));
    let (left, mut end) = pen.edges();
    if let Some((points_, word)) = figure {
        let (text, ink) = (points(points_), (size, if size > HEAD { 600 } else { 400 }, side(points_)));
        pen.put(&text, end, one, Align::Right, ink);
        pen.text(word, end, two, Align::Right, (NOTE, 400, MUTE));
        end -= pen.wide(&text, ink).max(pen.width(word, (NOTE, 400, MUTE))) + S3;
    }
    let small = told.more.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    let mut x = whose(pen, told, left, one);
    x += pen.cut(&told.name, x, one, end - x, Align::Left, (size, 600, INK)) + S2;
    let more = run(pen, &told.what, (x, one), (left, end), LH, (BODY, 400, INK)).1 - one;
    r.h += run(pen, &small, (left, two + more), (left, end), LH_NOTE, (NOTE, 400, MUTE)).1 - two;
    if filled {
        pen.grow(under, r.h);
    }
    if key.is_some() && key == v.pin {
        pen.fill(r.x, r.y + S2, 3.0, r.h - 2.0 * S2, 1.5, INK);
    }
    if let Some(key) = key {
        pen.hit(r, Hit::Pin(key));
    }
    pen.say(r, tip, Tip::Text(sentence(told, &small)), false, 0.0);
    r.h
}

/// 我方 or 敌方 in its colour; where what follows starts.
fn whose(pen: &mut Pen, told: &Told, x: f32, line: f32) -> f32 {
    let Some(ours) = told.ours else { return x };
    let (word, ink) = (if ours { "我方" } else { "敌方" }, (TEXT, 400, if ours { US } else { THEM }));
    pen.text(word, x, line, Align::Left, ink);
    x + pen.width(word.trim_end(), ink) + S2
}

/// All of it on one line, for the tip: nothing in it is cut.
fn sentence(told: &Told, small: &str) -> String {
    let side = told.ours.map_or(String::new(), |o| t(if o { "我方" } else { "敌方" }).trim_end().to_owned());
    [side, told.name.clone(), told.what.clone(), small.to_owned()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The one tracked: how it stands now, whether something is going on with it or not. Returns its height.
fn pinned(pen: &mut Pen, words: &Words, s: &Story, key: u8, v: &View, y: f32) -> f32 {
    let known = s.live.iter().chain(&s.recent).find(|f| f.key == key);
    let mut told = match known {
        Some(f) => words.fact(f),
        None if key < 24 => Told { ours: Some(key < 12), name: words.ship(key), more: vec![t("近 5 分钟没事").into_owned()], ..Told::default() },
        None => Told { name: Words::zone(key), more: vec![t("近 5 分钟没事").into_owned()], ..Told::default() },
    };
    let now = if key < 24 {
        let weights = words.m.frame.as_ref().map_or(&[][..], |f| &f.ship_weights);
        let account = words.m.joint.as_ref().and_then(|j| j.seats.get(usize::from(key)).copied()).unwrap_or(0);
        match weights.iter().find(|w| w.account == account) {
            Some(w) if w.seen => with("现在", share(w.hp)),
            Some(_) => t("未点亮").into_owned(),
            None => String::new(),
        }
    } else {
        let held = s.stand.iter().flat_map(|s| &s.held).find(|h| h.0 + 26 == key).map(|h| Words::hold(h.1, h.2, None));
        if known.is_some() { String::new() } else { held.unwrap_or_else(|| Words::hold(0, 0, None)) }
    };
    if known.is_none() {
        (told.brief, told.what) = (now.clone(), now);
    } else if !now.is_empty() {
        told.more.insert(0, now);
    }
    told.more.insert(0, t("追踪中").into_owned());
    // what the last change says of it, or else what is still felt of it
    let changed = s.window.iter().filter(|w| recent(words.m, s, w, words.replay)).flat_map(|w| {
        let net = words.shown(w.p[1], w.t) - words.shown(w.p[0], w.from);
        w.main.iter().filter(move |p| net * p.v > 0.0).chain(&w.parts)
    }).find(|p| p.i == key);
    let felt = s.stand.iter().flat_map(|s| &s.past).find(|p| p.i == key);
    told.more.extend(changed.and_then(early));
    let figure = changed.or(felt).map(|p| (p.v, basis(p.kind)));
    two_lines(pen, &told, figure, BODY, y, Some(key), v, glow(v, key), "why_pin")
}

/// The names of the pages, a bar under the one on show. Returns the bottom.
fn tabs(pen: &mut Pen, tab: WhyTab, v: &View, replay: bool, y: f32) -> f32 {
    let mut x = pen.edges().0;
    let mut now = (0.0, 0.0);
    for (to, name, tip) in WhyTab::ALL.into_iter().filter(|t| !(replay && t.0.deep())) {
        let ink = choice(TEXT, tab == to, v.hover == Some(Hit::WhyTab(to)));
        let w = pen.width(name, ink);
        pen.text(name, x, y + S2 + base(LH, TEXT), Align::Left, ink);
        if tab == to {
            now = (x, w);
        }
        let r = Rect::new(x - S2, y + S1, w + 2.0 * S2, LH + S2);
        pen.hit(r, Hit::WhyTab(to));
        pen.tip(r, tip);
        x += w + S4;
    }
    pen.fill(now.0, y + S2 + LH, now.1, 2.0, 0.0, INK);
    y + S2 + LH + S2
}

/// What the page `tab` says, under the names. Returns the bottom.
fn details(pen: &mut Pen, words: &Words, s: &Story, tab: WhyTab, v: &View, mut y: f32) -> f32 {
    let edges = pen.edges();
    let head = |pen: &mut Pen, text: &str, y: f32| {
        let line = y + base(LH_NOTE, NOTE);
        y + LH_NOTE + S1 + run(pen, text, (edges.0, line), edges, LH_NOTE, (NOTE, 400, MUTE)).1 - line
    };
    // the deep pages come with the server's next working out
    let origin = s.origin.as_ref();
    match tab {
        WhyTab::Last => match &s.window {
            None => y = head(pen, &t("还没有明显变化"), y),
            Some(w) => {
                y = head(pen, &format!("{} · {:.1}%→{:.1}%", span(w.from, w.t), words.shown(w.p[0], w.from), words.shown(w.p[1], w.t)), y);
                y = last(pen, words, w, y);
            }
        },
        WhyTab::Stands => match &s.stand {
            None => y = head(pen, &t("计算中"), y),
            Some(s) => {
                y = head(pen, &format!("{} · {:.1}%", with("截至", clock(s.t)), words.shown(s.p, s.t)), y);
                for i in 0..10u8 {
                    let mut told = words.amount(i, Some(s));
                    told.more = vec![];
                    if i == 5 {
                        // its lines follow
                        told.what = String::new();
                        told.more.extend((s.since.is_none() && s.amounts[5].abs() >= 1.0).then(|| t("缺开局数据，拆不到船").into_owned()));
                    }
                    y = one_line(pen, &told, &points(s.amounts[usize::from(i)]), side(s.amounts[usize::from(i)]), None, v, y);
                    if let (5, Some(since)) = (i, &s.since) {
                        y = overall(pen, words, s, since, v, y);
                    }
                }
                if points(s.hidden) != "0" {
                    let told = Told { name: t("隐藏战绩估计").into_owned(), ..Told::default() };
                    y = one_line(pen, &told, &points(s.hidden), side(s.hidden), None, v, y);
                }
                if points(s.personal) != "0" {
                    let told = Told { name: t("个人修正").into_owned(), ..Told::default() };
                    y = one_line(pen, &told, &points(s.personal), side(s.personal), None, v, y);
                }
                if let Some(told) = words.gone(s.t) {
                    let by = words.shown(s.p, s.t) - s.p;
                    y = one_line(pen, &told, &points(by), side(by), None, v, y);
                }
            }
        },
        WhyTab::Past => {
            let past = origin.map(|o| &o.stand).or(s.stand.as_ref());
            if past.is_none_or(|p| p.past.is_empty()) {
                y = head(pen, &t(if past.is_some() { "暂无" } else { "计算中" }), y);
            }
            let mut felt: Vec<_> = past.iter().flat_map(|p| &p.past).collect();
            felt.sort_by(|a, b| b.v.abs().total_cmp(&a.v.abs()));
            for p in felt.into_iter().take(12) {
                y = one_line(pen, &words.part(p, None, None), &points(p.v), side(p.v), Some(p.i), v, y);
            }
        }
        WhyTab::Recent => {
            if s.recent.is_empty() && (words.replay || !words.m.important().is_some_and(|f| f.heavy.is_some())) {
                y = head(pen, &t("暂无"), y);
            }
            for f in &s.recent {
                y = one_line(pen, &words.fact(f), &clock(f.alert), MUTE, Some(f.key), v, y);
            }
        }
        WhyTab::Origin => match origin {
            None => y = head(pen, &t("计算中"), y),
            Some(o) => {
                y = head(pen, &with("截至", clock(o.stand.t)), y);
                y = source(pen, words, o, v, y);
            }
        },
    }
    y + S3
}

/// 综合局势 of 当前 by ship, zone and front, the largest first. With the line-ups and the small ones it is all of it.
fn overall(pen: &mut Pen, words: &Words, s: &Stand, since: &[Since], v: &View, mut y: f32) -> f32 {
    let (told, rest) = since.split_at(since.len().min(5));
    for p in told {
        y = one_line(pen, &words.since(s, p), &points(p.v), side(p.v), Some(p.key), v, y);
    }
    let small = s.amounts[5] - s.lineup - told.iter().map(|p| p.v).sum::<f64>();
    let line = |pen: &mut Pen, name: String, v_: f64, y: f32| one_line(pen, &Told { name, sub: true, ..Told::default() }, &points(v_), side(v_), None, v, y);
    if !rest.is_empty() {
        y = line(pen, fmt("其余 {} 项", &[&rest.len().to_string()]), small, y);
    }
    line(pen, t("开局阵容").into_owned(), s.lineup, y)
}

/// The last change taken apart: the largest part that way, whatever goes against it, the rest in one. All of it adds up.
fn last(pen: &mut Pen, words: &Words, w: &Window, mut y: f32) -> f32 {
    let none = View::default();
    for p in w.main.iter().chain(&w.parts) {
        y = one_line(pen, &words.part(p, None, None), &points(p.v), side(p.v), None, &none, y);
    }
    let net = words.shown(w.p[1], w.t) - words.shown(w.p[0], w.from);
    let away = net - (w.p[1] - w.p[0]);
    let went = words.went(w);
    let show_away = away.abs() >= 0.05
        && shift(words.away(), w.from.into()) != shift(words.away(), w.t.into())
        && !went.what.is_empty();
    let rest_val = if show_away {
        y = one_line(pen, &went, &points(away), side(away), None, &none, y);
        w.rest
    } else {
        w.rest + away
    };
    if w.main.is_none() {
        let told = Told { name: t("没有单一主因").into_owned(), ..Told::default() };
        y = one_line(pen, &told, "", MUTE, None, &none, y);
    }
    let rest = Told { name: t("其余小项").into_owned(), ..Told::default() };
    y = one_line(pen, &rest, &points(rest_val), side(rest_val), None, &none, y);
    let all = Told { name: t("合计").into_owned(), ..Told::default() };
    pen.hairline(pen.pane.0, y, pen.pane.1 - pen.pane.0);
    one_line(pen, &all, &points(net), side(net), None, &none, y)
}

/// Whose records: 双方战绩 of 当前 taken apart.
fn source(pen: &mut Pen, words: &Words, o: &Source, v: &View, mut y: f32) -> f32 {
    let line = |pen: &mut Pen, told: &Told, v_: f64, key: Option<u8>, y: f32| one_line(pen, told, &points(v_), side(v_), key, v, y);
    let mut seats: Vec<(u8, [f64; 2])> = (0..).zip(o.seats.iter().copied()).collect();
    seats.sort_by(|a, b| b.1[0].abs().total_cmp(&a.1[0].abs()));
    let (told, rest) = seats.split_at(seats.len().min(12));
    y = line(pen, &Told { name: t("双方战绩").into_owned(), ..Told::default() }, o.stand.amounts[6], None, y);
    for (seat, [sum, off]) in told {
        let mut more = vec![words.player(*seat).map_or(String::new(), |p| p.short_name())];
        more.extend((*off >= 0.05).then(|| with("次序误差", format!("±{off:.1}"))));
        y = line(pen, &Told { ours: Some(*seat < 12), name: words.ship(*seat), more, sub: true, ..Told::default() }, *sum, Some(*seat), y);
    }
    line(pen, &Told { name: fmt("其余 {} 条船", &[&rest.len().to_string()]), sub: true, ..Told::default() }, rest.iter().map(|s| s.1[0]).sum(), None, y)
}

/// A line of the details, or more of them where it finds no room.
fn one_line(pen: &mut Pen, told: &Told, figure: &str, color: Color, key: Option<u8>, v: &View, y: f32) -> f32 {
    let mut r = Rect::new(pen.pane.0, y, pen.pane.1 - pen.pane.0, DETAIL_H);
    let key = key.filter(|k| trackable(*k));
    let under = pen.items.len();
    let hovered = key.is_some() && v.hover == key.map(Hit::Pin);
    if hovered {
        pen.fill(r.x + 6.0, r.y, r.w - 12.0, r.h, 5.0, HOVER);
    }
    let (line, fig) = (y + base(DETAIL_H, BODY), (BODY, 400, color));
    let (first, last) = pen.edges();
    pen.put(figure, last, line, Align::Right, fig);
    let end = last - pen.wide(figure, fig) - S3;
    let left = first + if told.sub { S4 } else { 0.0 };
    let x = whose(pen, told, left, line);
    let small = told.more.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
    let mut at = (x + pen.cut(&told.name, x, line, end - x, Align::Left, (BODY, 600, INK)) + S2, line);
    if !told.what.is_empty() {
        at = run(pen, &told.what, at, (left, end), LH_NOTE, (TEXT, 400, INK));
        at.0 += S2;
    }
    r.h += run(pen, &small, at, (left, end), LH_NOTE, (NOTE, 400, MUTE)).1 - line;
    if hovered {
        pen.grow(under, r.h);
    }
    if let Some(key) = key {
        pen.hit(r, Hit::Pin(key));
    }
    pen.say(r, "why_part", Tip::Text(sentence(told, &small)), false, 0.0);
    y + r.h
}

/// What came up in the newest seconds of `s`, to light up: its line, when, and whether that cannot wait.
pub(crate) fn news(s: &Story) -> impl Iterator<Item = (u8, i32, bool)> + '_ {
    let new = |f: &&Fact| f.alert >= s.t - 5;
    s.rows.iter().chain(&s.extra).filter_map(|r| r.fact.as_ref()).filter(new).map(|f| (f.key, f.alert, f.flags.iter().any(|x| matches!(x, Flag::Sink | Flag::Flip))))
}
