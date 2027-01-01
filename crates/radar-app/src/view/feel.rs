//! What the pointer and the user's choices set moving, as a pass over the finished page: no page draws any of it, and a
//! (`app/motion.rs`), sampled once a frame into `Fx::feel`, so that `page` stays a pure function of the view.
use super::*;

/// How many of a kind can be on their way at once; the oldest gives way.
pub const AT_ONCE: usize = 4;
/// Rows of 标签 that make way; what is further down jumps.
pub const ROWS: usize = 24;
/// The furthest a page is pulled past its end.
pub const PULL: f32 = 24.0;
/// The numbers of the left column that go to their new value instead of jumping there (`Pen::gauge`).
pub const CHANCE: usize = 0;
pub const GOAL: usize = 1;

/// Everything at rest is the default.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Feel {
    /// Some of it is still on its way: the window needs frames. A button held down stands still.
    pub moving: bool,
    pub touch: [Option<Touch>; AT_ONCE],
    /// A tick box just turned, and how large it is.
    pub pop: [Option<(Hit, f32)>; AT_ONCE],
    pub glide: [Option<Glide>; AT_ONCE],
    /// How far down each of `Page::scrolled` is pulled past its end.
    pub pull: [f32; 6],
    /// 标签: how far the dragged row is lifted, how far each is still from its place, and the one let go just now.
    pub lift: f32,
    pub rows: [f32; ROWS],
    pub dropped: Option<usize>,
    /// What is on show while it is on its way.
    pub gauge: [Option<f32>; 2],
}

/// `kit::motion::fx::Press` of one hit: 1 at rest, 0.92 held down; and its share of shade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub hit: Hit,
    pub scale: f32,
    pub shade: f32,
}

/// The mark of the chosen one goes from `from`, given from the corner of the choice `of` so that it scrolls along, to
/// where it belongs: `t` of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub of: Hit,
    pub from: Rect,
    pub t: f32,
}

impl Hit {
    /// Gives under the pointer. A tag's row lifts instead.
    pub fn gives(self) -> bool {
        !self.is_bar() && !matches!(self, Hit::NavDismiss | Hit::FeedbackInput | Hit::TagRow(_))
    }
    /// One of several of which one is on. Rows that open, are ticked or have a marker of their own are not.
    fn chooses(self) -> bool {
        !matches!(
            self,
            Hit::Day(_) | Hit::Player(..) | Hit::Open(_) | Hit::Book(..) | Hit::BookFold(_) | Hit::Help(_) | Hit::Game(_) | Hit::Toggle(_) | Hit::Pick(_) | Hit::Release(_) | Hit::TagRow(_) | Hit::NoteTag(_) | Hit::QuickTag(_) | Hit::Group(_) | Hit::Pin(_) | Hit::Section(_) | Hit::Fold(_)
        )
    }
}

/// Of the same row of choices: the same kind of hit, as high. (A switch and the list beside it may share a kind.)
pub fn same(a: (Rect, Hit), b: (Rect, Hit)) -> bool {
    std::mem::discriminant(&a.1) == std::mem::discriminant(&b.1) && (a.0.h - b.0.h).abs() < 1.0
}

/// A choice that is on, and where its mark is seen.
pub type Seen = ((Rect, Hit), Rect);

/// The pill or the underline of the choice that is on, at rest: where the choice is, and where the mark is drawn.
#[derive(Clone, Copy)]
struct Mark {
    of: (Rect, Hit),
    rect: Rect,
    /// Its `Fill`; the outline, if it has one, is next.
    at: usize,
    /// The ground one that is not on has, if they have any.
    chip: Option<usize>,
}

fn near(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 1.0)
}

/// Finds the mark of every row of choices: the one fill among them, or among several the dark one.
fn marks(items: &[Item<Style>], hits: &[(Rect, Hit)]) -> Vec<Mark> {
    let choices: Vec<_> = hits.iter().copied().filter(|h| h.1.chooses() && hits.iter().any(|o| o.1 != h.1 && same(*o, *h))).collect();
    let mut found: Vec<(Mark, Color)> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let Kind::Fill { rect, color, .. } = item.kind else { continue };
        let line = (1.5..=3.0).contains(&rect.h);
        if color == HOVER || !line && rect.h < 16.0 {
            continue;
        }
        let over = |r: Rect| line && rect.w >= 12.0 && rect.x >= r.x - 0.5 && rect.right() <= r.right() + 0.5 && rect.y >= r.y + r.h / 2.0 && rect.bottom() <= r.bottom() + 0.5 && rect.w >= r.w - 24.0;
        for of in choices.iter().filter(|(r, _)| near(rect, *r) || over(*r)) {
            found.retain(|(m, _)| m.of != *of);
            found.push((Mark { of: *of, rect, at, chip: None }, color));
        }
    }
    let mut marks: Vec<Mark> = Vec::new();
    for (m, color) in &found {
        let others: Vec<_> = found.iter().filter(|(o, _)| o.of != m.of && same(o.of, m.of)).collect();
        let on = others.is_empty() || *color == INK && others.iter().all(|o| o.1 != INK);
        if on && !marks.iter().any(|o| same(o.of, m.of)) {
            marks.push(Mark { chip: others.first().map(|o| o.0.at), ..*m });
        }
    }
    marks
}

/// Tick boxes, on or off, by what they are in.
pub(super) fn boxes(items: &[Item<Style>], hits: &[(Rect, Hit)]) -> Vec<(Hit, bool)> {
    // the last one that has it: a menu's hits lie before those of the page under it
    let boxed = |r: Rect| hits.iter().rev().find(|(h, hit)| hit.gives() && h.w > r.w && h.contains(r.x + r.w / 2.0, r.y + r.h / 2.0)).map(|h| h.1);
    let mut boxes: Vec<(Hit, bool)> = Vec::new();
    for i in items {
        let (rect, on) = match i.kind {
            Kind::Icon { icon: Icon::Tick, rect, .. } => (rect, true),
            Kind::Border { rect, .. } if small(rect) => (rect, false),
            _ => continue,
        };
        boxes.extend(boxed(rect).filter(|hit| !boxes.iter().any(|b| b.0 == *hit)).map(|hit| (hit, on)));
    }
    boxes
}
fn small(r: Rect) -> bool {
    r.w == r.h && (12.0..=24.0).contains(&r.w)
}

/// Puts each new item before the one that is at its place now, those of one place in the order given.
fn insert(items: &mut Vec<Item<Style>>, mut new: Vec<(usize, Kind<Style>)>) {
    new.sort_by_key(|n| n.0);
    for (at, kind) in new.into_iter().rev() {
        // of the place, but never one of a rating's block, which would keep its light colours
        let id = items.get(at).or(items.last()).map_or(("feel", 0), |i| (i.id.0, i.id.1 & !dark::LIT));
        items.insert(at, Item { id, kind });
    }
}

fn structure(kind: &Kind<Style>) -> bool {
    matches!(kind, Kind::PushClip { .. } | Kind::PopClip | Kind::PushGroup { .. } | Kind::PopGroup)
}

fn within(kind: &Kind<Style>, r: Rect, measure: &dyn TextMeasure) -> bool {
    let holds = |x: f32, y: f32, right: f32, bottom: f32| x >= r.x - 1.0 && right <= r.right() + 1.0 && y >= r.y - 0.5 && bottom <= r.bottom() + 0.5;
    match kind {
        Kind::Fill { rect, .. } | Kind::Border { rect, .. } | Kind::Icon { rect, .. } | Kind::Image { rect, .. } => holds(rect.x, rect.y, rect.right(), rect.bottom()),
        Kind::Line { points, .. } => !points.is_empty() && points.iter().all(|p| holds(p.0, p.1, p.0, p.1)),
        Kind::Text { text, x, y, align, font, size, weight, .. } | Kind::Styled { text, x, y, align, font, size, weight, .. } => {
            // where it is anchored first: only what may be inside is measured
            holds(*x, *y, *x, *y) && {
                let w = measure.width(text, Style::face(*font), *size, *weight);
                let left = x - match align { Align::Left => 0.0, Align::Center => w / 2.0, Align::Right => w };
                holds(left, *y, left + w, *y)
            }
        }
        _ => false,
    }
}

/// The items drawn inside `r`, in runs.
fn runs(items: &[Item<Style>], r: Rect, measure: &dyn TextMeasure) -> Vec<std::ops::Range<usize>> {
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if !structure(&item.kind) && within(&item.kind, r, measure) {
            match runs.last_mut() {
                Some(run) if run.end == i => run.end += 1,
                _ => runs.push(i..i + 1),
            }
        }
    }
    runs
}

fn scaled(scale: f32, r: Rect) -> Kind<Style> {
    Kind::PushGroup { dx: 0.0, dy: 0.0, scale, origin: (r.x + r.w / 2.0, r.y + r.h / 2.0), opacity: 1.0 }
}

/// How much smaller a thing this large gets when pressed: a chip as the prototype's button, 0.92; a row or a card by
/// 2 at each edge.
pub(super) fn depth(r: Rect) -> f32 {
    let size = r.w.max(r.h).max(1.0);
    let edge = (0.04 * size).min(4.8 - 2.8 * ((size - 120.0) / 200.0).clamp(0.0, 1.0));
    2.0 * edge / size
}

/// Shifts what is scrolled in `area`, and with it what can be pointed at.
pub(super) fn pull(pen: &mut Pen, area: Rect, dy: f32) {
    let Some(from) = pen.items.iter().position(|i| matches!(i.kind, Kind::PushClip { rect, .. } if near(rect, area))) else { return };
    let mut deep = 0;
    let end = pen.items[from..].iter().position(|i| {
        deep += match i.kind {
            Kind::PushClip { .. } => 1,
            Kind::PopClip => -1,
            _ => 0,
        };
        deep == 0
    });
    let end = end.map_or(pen.items.len(), |n| from + n);
    shade(&mut pen.items[from + 1..end], 1.0, 0.0, dy);
    let inside = |r: Rect| r.x >= area.x - 1.0 && r.right() <= area.right() + 1.0 && r.y >= area.y - 1.0 && r.bottom() <= area.bottom() + 1.0;
    let moved = |r: &mut Rect| {
        let (top, bottom) = ((r.y + dy).max(area.y), (r.bottom() + dy).min(area.bottom()));
        (r.y, r.h) = (top, (bottom - top).max(0.0));
    };
    pen.hits.iter_mut().filter(|(r, h)| inside(*r) && !h.is_bar()).for_each(|(r, _)| moved(r));
    pen.tips.iter_mut().filter(|(r, _)| inside(*r)).for_each(|(r, _)| moved(r));
}

/// The fill `at` this place has an outline of its own next.
fn outlined(items: &[Item<Style>], at: usize, r: Rect) -> bool {
    matches!(items.get(at + 1).map(|i| &i.kind), Some(Kind::Border { rect, .. }) if *rect == r)
}

/// Moves the mark of a choice on its way there from the one before.
fn glide(items: &mut Vec<Item<Style>>, hits: &[(Rect, Hit)], g: Glide) -> Option<Seen> {
    let (m, was) = marks(items, hits).into_iter().find_map(|m| Some((m, hits.iter().find(|h| h.1 == g.of && same(**h, m.of))?.0)))?;
    let to = m.rect;
    let go = |a: f32, b: f32| a + (b - a) * g.t;
    let seen = Rect::new(go(was.x + g.from.x, to.x), go(was.y + g.from.y, to.y), go(g.from.w, to.w).max(0.0), go(g.from.h, to.h).max(0.0));
    let n = 1 + usize::from(outlined(items, m.at, to));
    let mut mark: Vec<_> = items[m.at..m.at + n].iter().map(|i| i.kind.clone()).collect();
    for kind in &mut mark {
        if let Kind::Fill { rect, .. } | Kind::Border { rect, .. } = kind {
            *rect = seen;
        }
    }
    // under every name it passes
    let names: Vec<usize> = (0..items.len()).filter(|i| matches!(items[*i].kind, Kind::Text { x, y, .. } if hits.iter().any(|h| same(*h, m.of) && h.0.contains(x, y)))).collect();
    let place = names.first().map_or(m.at, |n| *n.min(&m.at));
    if let Some(chip) = m.chip {
        // where grounds and names alternate it cannot pass between them: it jumps
        if place < m.at {
            return None;
        }
        // a name is in the colour of the one that is on as far as the mark is over it, and in the others' elsewhere
        let ink = |on: bool| names.iter().find_map(|i| if let Kind::Text { x, y, color, .. } = items[*i].kind { (m.of.0.contains(x, y) == on).then_some(color) } else { None });
        if let (Some(on), Some(off)) = (ink(true), ink(false)) {
            let mut lit = vec![Kind::PushClip { rect: seen, radius: 0.0 }];
            for i in &names {
                let mut name = items[*i].kind.clone();
                if let Kind::Text { x, y, color, .. } = &mut items[*i].kind
                    && m.of.0.contains(*x, *y)
                {
                    *color = off;
                }
                if let Kind::Text { color, .. } = &mut name {
                    *color = on;
                }
                lit.push(name);
            }
            lit.push(Kind::PopClip);
            let after = names[names.len() - 1] + 1;
            insert(items, lit.into_iter().map(|k| (after, k)).collect());
        }
        let Kind::Fill { rect, .. } = items[chip].kind else { return None };
        let ground = items[chip..chip + 1 + usize::from(outlined(items, chip, rect))].iter().map(|i| i.kind.clone()).map(|mut k| {
            if let Kind::Fill { rect, .. } | Kind::Border { rect, .. } = &mut k {
                *rect = to;
            }
            k
        });
        mark.splice(0..0, ground);
    }
    items.drain(m.at..m.at + n);
    insert(items, mark.into_iter().map(|k| (place, k)).collect());
    Some((m.of, seen))
}

/// 标签 while a row is dragged and until it has settled: it is lifted, the others go to their new places.
fn rows(items: &mut Vec<Item<Style>>, hits: &[(Rect, Hit)], measure: &dyn TextMeasure, v: &View) {
    let f = &v.fx.feel;
    let place = |i: usize| hits.iter().find(|h| h.1 == Hit::TagRow(i)).map(|h| h.0);
    let up = v.tag_drag.map(|d| d.0).or(f.dropped);
    let lifted = up.and_then(place);
    // the lifted one is drawn after all others, from its own ground on
    let own = v.tag_drag.and(lifted).and_then(|r| items.iter().rposition(|i| matches!(i.kind, Kind::Fill { rect, radius: RADIUS, .. } if rect == tags::ground(r)))).unwrap_or(items.len());
    // all of them found before the first is moved, into the place of the next
    let way = f.rows.iter().enumerate().filter(|(i, dy)| **dy != 0.0 && Some(*i) != up).filter_map(|(i, dy)| Some((runs(&items[..own], place(i)?, measure), *dy)));
    for (runs, dy) in way.collect::<Vec<_>>() {
        for run in runs {
            shade(&mut items[run], 1.0, 0.0, dy);
        }
    }
    let (Some(up), Some(r)) = (up, lifted) else { return };
    let mut row: Vec<Item<Style>> = Vec::new();
    for run in runs(items, r, measure).into_iter().rev() {
        if v.tag_drag.is_none() || run.start >= own {
            row.splice(0..0, items.drain(run));
        }
    }
    let Some(id) = row.first().map(|i| i.id) else { return };
    let dy = f.rows.get(up).copied().unwrap_or(0.0);
    shade(&mut row, 1.0, 0.0, dy);
    let ground = tags::ground(Rect::new(r.x, r.y + dy, r.w, r.h));
    let mut under = vec![scaled(1.0 + 8.0 * f.lift / r.w.max(1.0), ground)];
    if !v.prefs.dark {
        under.push(Kind::Fill { rect: Rect::new(ground.x - 1.0, ground.y + 2.0, ground.w + 2.0, ground.h + 2.0), radius: RADIUS + 1.0, color: Color::hex(0, 0.10 * f.lift.clamp(0.0, 1.0)) });
    }
    if v.tag_drag.is_none() {
        // let go: its ground stays under it over the rows it still covers, and goes as it settles
        under.push(Kind::Fill { rect: ground, radius: RADIUS, color: Color { a: f.lift.clamp(0.0, 1.0), ..if v.prefs.dark { Color::hex(0x1a2027, 1.0) } else { WHITE } } });
    }
    let last = hits.iter().filter_map(|h| matches!(h.1, Hit::TagRow(i) if i != up).then_some(h.0)).map(|r| runs(items, r, measure).last().map_or(0, |run| run.end)).max().unwrap_or(items.len());
    let whole = under.into_iter().map(|kind| Item { id, kind }).chain(row).chain([Item { id, kind: Kind::PopGroup }]);
    items.splice(last..last, whole.collect::<Vec<_>>());
}

/// The marks go where they are seen. By the light colours, which tell a mark from a hover: before `dark::apply`.
pub(super) fn glides(pen: &mut Pen, v: &View) -> Vec<Seen> {
    let mut seen: Vec<Seen> = marks(&pen.items, &pen.hits).iter().map(|m| (m.of, m.rect)).collect();
    for g in v.fx.feel.glide.iter().flatten() {
        if let Some((of, rect)) = glide(&mut pen.items, &pen.hits, *g) {
            seen.iter_mut().filter(|m| m.0 == of).for_each(|m| m.1 = rect);
        }
    }
    seen
}

/// What is under the pointer gives, a box that turned pops, a dragged row lifts; in the colours the page ends up with:
/// `dark::apply` takes a translucent white for something else than a white.
pub(super) fn touched(pen: &mut Pen, v: &View) {
    if v.tag_drag.is_some() || v.fx.feel.dropped.is_some() {
        rows(&mut pen.items, &pen.hits, pen.measure, v);
    }
    let place = |hits: &[(Rect, Hit)], hit: Hit| hits.iter().find(|h| h.1 == hit).map(|h| h.0);
    for (hit, scale) in v.fx.feel.pop.iter().flatten() {
        let Some(r) = place(&pen.hits, *hit) else { continue };
        let mut new = Vec::new();
        for run in runs(&pen.items, r, pen.measure) {
            for (i, item) in pen.items[run.clone()].iter().enumerate() {
                if let Kind::Fill { rect, .. } | Kind::Border { rect, .. } | Kind::Icon { rect, .. } = item.kind
                    && small(rect)
                {
                    new.extend([(run.start + i, scaled(*scale, rect)), (run.start + i + 1, Kind::PopGroup)]);
                }
            }
        }
        insert(&mut pen.items, new);
    }
    for t in v.fx.feel.touch.iter().flatten() {
        let Some(r) = place(&pen.hits, t.hit) else { continue };
        let runs = runs(&pen.items, r, pen.measure);
        if t.hit == Hit::Scrub {
            // the knob grows in the hand
            let knob = runs.into_iter().flatten().find(|i| matches!(pen.items[*i].kind, Kind::Fill { rect, .. } if rect.w == rect.h));
            if let Some(i) = knob
                && let Kind::Fill { rect, .. } = pen.items[i].kind
            {
                insert(&mut pen.items, vec![(i, scaled(1.0 + 5.0 * (1.0 - t.scale), rect)), (i + 1, Kind::PopGroup)]);
            }
            continue;
        }
        let scale = 1.0 - depth(r) * (1.0 - t.scale) / 0.08;
        let ground = runs.iter().cloned().flatten().find_map(|i| match pen.items[i].kind {
            Kind::Fill { rect, radius, color } if rect.w * rect.h >= 0.5 * r.w * r.h && color.a > 0.5 => Some((i, rect, radius, color)),
            _ => None,
        });
        let mut new = Vec::new();
        for (n, run) in runs.iter().enumerate() {
            new.push((run.start, scaled(scale, r)));
            // a row has the card's ground: a wash of its own; words alone have none
            if n == 0 && ground.is_none() && r.w >= 160.0 && r.h >= 24.0 {
                new.push((run.start, Kind::Fill { rect: r, radius: 6.0, color: Color { a: t.shade * 0.45, ..if v.prefs.dark { WHITE } else { Color::hex(0, 1.0) } } }));
            }
            if let Some((i, rect, radius, color)) = ground
                && run.contains(&i)
            {
                let dark = 0.3 * color.r + 0.59 * color.g + 0.11 * color.b < 0.35;
                new.push((i + 1, Kind::Fill { rect, radius, color: Color { a: t.shade, ..if dark { WHITE } else { Color::hex(0, 1.0) } } }));
            }
            new.push((run.end, Kind::PopGroup));
        }
        insert(&mut pen.items, new);
    }
}

/// The page coming in: what is on it fades and slides to its place, each line a little after the one above.
pub(super) fn arrive(items: &mut [Item<Style>], top: f32, fx: &Fx) {
    if fx.arrive >= anim::ARRIVE_D {
        return;
    }
    let mut deep = 0;
    for item in items {
        let y = match &item.kind {
            Kind::PopGroup => {
                deep -= 1;
                continue;
            }
            Kind::Fill { rect, .. } | Kind::Border { rect, .. } | Kind::Icon { rect, .. } | Kind::Image { rect, .. } | Kind::PushClip { rect, .. } => rect.y,
            Kind::Text { y, .. } | Kind::Styled { y, .. } => *y,
            Kind::Line { points, .. } => points.first().map_or(top, |p| p.1),
            Kind::PushGroup { origin, .. } => origin.1,
            Kind::PopClip => continue,
        };
        // what is in a group comes with it
        if deep == 0 {
            let t = fx.arrive - anim::STAGGER * ((y - top) / 48.0).floor().clamp(0.0, anim::STAGGERED);
            let left = 1.0 - anim::ease_at(&anim::PAGE_SLIDE, t, anim::PAGE_SLIDE_D);
            shade(std::slice::from_mut(item), anim::ease_at(&anim::PAGE_FADE, t, anim::PAGE_FADE_D), 14.0 * fx.dir * left, 0.0);
        }
        if matches!(item.kind, Kind::PushGroup { .. }) {
            deep += 1;
        }
    }
}

/// A whole percentage on its way to a new one shows what is between; everything else is as it is.
pub(super) fn counted(pen: &mut Pen, figure: String, fx: &Fx) -> String {
    match figure.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()) {
        Some(n) => format!("{}%", pen.gauge(CHANCE, n, fx).round()),
        None => figure,
    }
}

impl Pen<'_> {
    /// `value`, or what is on show while it goes there from the one before.
    pub(super) fn gauge(&mut self, which: usize, value: f32, fx: &Fx) -> f32 {
        self.gauges[which] = Some(value);
        fx.feel.gauge[which].unwrap_or(value)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Flat;
    use super::*;

    fn page_at(tab: Tab, feel: Feel) -> Page {
        let v = View { tab, size: (1060.0, 720.0), scale: 1.0, fx: Fx { feel, ..Fx::default() }, ..Default::default() };
        page(&Model::default(), &Lists::default(), &v, &Flat)
    }
    fn balanced(items: &[Item<Style>]) -> bool {
        let deep = items.iter().try_fold(0i32, |n, i| match i.kind {
            Kind::PushGroup { .. } => Some(n + 1),
            Kind::PopGroup => (n > 0).then_some(n - 1),
            _ => Some(n),
        });
        deep == Some(0)
    }

    #[test]
    fn a_chip_gives_like_the_prototype_and_a_row_by_two() {
        let edge = |w: f32, h: f32| depth(Rect::new(0.0, 0.0, w, h)) * w.max(h) / 2.0;
        assert!((depth(Rect::new(0.0, 0.0, 80.0, 32.0)) - 0.08).abs() < 1e-6);
        assert!((edge(788.0, 48.0) - 2.0).abs() < 1e-3 && edge(200.0, 40.0) < 4.8);
    }

    #[test]
    fn whatever_is_pressed_gives_about_its_own_middle_and_keeps_its_place() {
        for tab in [Tab::Settings, Tab::Help, Tab::Focus] {
            let rest = page_at(tab, Feel::default());
            assert!(rest.hits.iter().any(|h| h.1.gives()));
            for (r, hit) in rest.hits.iter().copied().filter(|h| h.1.gives()) {
                let touch = Touch { hit, scale: 0.92, shade: 0.13 };
                let p = page_at(tab, Feel { touch: [Some(touch), None, None, None], ..Feel::default() });
                assert_eq!(p.hits, rest.hits, "{hit:?}: pointed at where it rests");
                assert!(balanced(&p.scene.items), "{hit:?}");
                let first = rest.hits.iter().find(|h| h.1 == hit).unwrap().0;
                let groups: Vec<_> = p.scene.items.iter().filter_map(|i| if let Kind::PushGroup { scale, origin, .. } = i.kind { Some((scale, origin)) } else { None }).collect();
                assert!(!groups.is_empty(), "{hit:?} at {r:?} does not give");
                assert!(groups.iter().all(|g| g.0 < 1.0 && g.1 == (first.x + first.w / 2.0, first.y + first.h / 2.0)), "{hit:?}");
            }
        }
    }

    /// Every row of choices is found by its hits alone, also one whose names and grounds alternate, or whose kind of hit
    /// another control has too.
    #[test]
    fn the_mark_of_a_choice_glides_under_the_names() {
        let v = View { size: (1060.0, 720.0), scale: 1.0, ..Default::default() };
        let mut pen = Pen::new(&v, &Flat);
        let slot = |i: usize| Rect::new(300.0, 100.0 + 40.0 * i as f32, 120.0, 36.0);
        for i in 0..4 {
            if i == 2 {
                pen.fill(slot(i).x, slot(i).y, 120.0, 36.0, 6.0, WHITE);
                pen.item(Kind::Border { rect: slot(i), radius: 6.0, color: LINE, width: 1.0 });
            }
            pen.text("名", slot(i).x + 12.0, slot(i).y + 24.0, Align::Left, (14.0, 400, INK));
            pen.hit(slot(i), Hit::HelpCat(i));
        }
        // the same kind of hit, not as high: another control
        pen.fill(600.0, 100.0, 80.0, 26.0, 6.0, WHITE);
        pen.hit(Rect::new(600.0, 100.0, 80.0, 26.0), Hit::HelpCat(2));
        pen.hit(Rect::new(680.0, 100.0, 80.0, 26.0), Hit::HelpCat(9));
        let found = marks(&pen.items, &pen.hits);
        assert_eq!(found.iter().map(|m| (m.of.1, m.rect)).collect::<Vec<_>>(), [(Hit::HelpCat(2), slot(2)), (Hit::HelpCat(2), Rect::new(600.0, 100.0, 80.0, 26.0))]);
        glide(&mut pen.items, &pen.hits, Glide { of: Hit::HelpCat(0), from: Rect::new(0.0, 0.0, 120.0, 36.0), t: 0.5 });
        let half = Rect::new(300.0, 140.0, 120.0, 36.0);
        assert!(matches!(pen.items[0].kind, Kind::Fill { rect, .. } if rect == half) && matches!(pen.items[1].kind, Kind::Border { rect, .. } if rect == half));
        assert!(matches!(pen.items[2].kind, Kind::Text { .. }), "under the first name");
    }

    /// Between two choices the mark is over neither: where it is seen is still told, or the next click would jump.
    #[test]
    fn a_mark_between_two_choices_is_still_known() {
        let v = View { tab: Tab::Help, size: (1060.0, 720.0), scale: 1.0, help_cat: 2, ..Default::default() };
        let from = page(&Model::default(), &Lists::default(), &View { help_cat: 0, ..v }, &Flat).hits.iter().find(|h| h.1 == Hit::HelpCat(0)).unwrap().0;
        let glide = Glide { of: Hit::HelpCat(0), from: Rect::new(0.0, 0.0, from.w, from.h), t: 0.4 };
        let p = page(&Model::default(), &Lists::default(), &View { fx: Fx { feel: Feel { glide: [Some(glide), None, None, None], ..Feel::default() }, ..Fx::default() }, ..v }, &Flat);
        let seen = p.marks.iter().find(|m| m.0.1 == Hit::HelpCat(2)).unwrap().1;
        assert!(seen.x > from.x + 5.0 && !p.hits.iter().any(|h| near(h.0, seen)));
        // and its names are drawn once more in its colour, inside it only
        assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::PushClip { rect, .. } if rect == seen)));
    }

    #[test]
    fn a_pull_takes_the_page_and_its_hits_along() {
        let v = View { tab: Tab::Settings, topic: Some(Topic::Display), size: (1060.0, 500.0), scale: 1.0, ..Default::default() };
        let of = |pull: f32| page(&Model::default(), &Lists::default(), &View { fx: Fx { feel: Feel { pull: [pull, 0.0, 0.0, 0.0, 0.0, 0.0], ..Feel::default() }, ..Fx::default() }, ..v }, &Flat);
        let (rest, down) = (of(0.0), of(10.0));
        let area = rest.pane.expect("设置 is taller than this window").area;
        let first = |p: &Page| p.hits.iter().find(|h| matches!(h.1, Hit::Lang(_))).unwrap().0;
        assert_eq!(first(&down).y, first(&rest).y + 10.0);
        assert!(down.hits.iter().filter(|h| !matches!(h.1, Hit::Tab(_) | Hit::NavTheme | Hit::Mini | Hit::Foot(_))).all(|h| h.0.bottom() <= area.bottom() + 0.5));
        assert_eq!(down.hits.iter().find(|h| h.1 == Hit::PaneBar), rest.hits.iter().find(|h| h.1 == Hit::PaneBar), "the thumb stays");
    }
}
