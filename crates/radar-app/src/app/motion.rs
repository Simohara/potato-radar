//! The state behind `view/feel.rs`: tweens of `kit::motion` started by the pointer, and by what a page shows that the
//! page before it did not. All of them start from what is seen (GSAP's `overwrite: 'auto'`), none waits for another.
use crate::view::anim::{ENTER_D, FEEDBACK_D, SETTLE_D, STATE_D};
use crate::view::feel::{AT_ONCE, Feel, Glide, PULL, ROWS, Seen, Touch, same};
use crate::view::{Hit, Page, TAG_ROW};
use kit::motion::fx::{Pop, Press};
use kit::motion::{Spec, Tween};
use kit::scene::Rect;

/// A motion is one frame old when it is first drawn: the frame after a click differs from the one before.
const LEAD: f64 = 1.0 / 60.0;
/// How hard a notch of the wheel pulls at the end of a page.
const NOTCH: f32 = 14.0;

fn spec(d: f32, ease: &str) -> Spec {
    Spec::new(f64::from(d), ease)
}

pub(super) struct Motion {
    touches: Vec<(Hit, Press)>,
    held: Option<Hit>,
    pops: Vec<(Hit, Pop)>,
    glides: Vec<((Rect, Hit), Glide, Tween)>,
    pulls: [Tween; 6],
    lift: Tween,
    /// Where each tag's row was last, down the page, and how far it is seen from there.
    rows: Vec<(f32, Tween)>,
    dropped: Option<usize>,
    gauges: [(Option<f32>, Tween); 2],
    /// The battle the numbers are of: another one's are there at once.
    of: Option<(String, bool)>,
    marks: Vec<Seen>,
    boxes: Vec<(Hit, bool)>,
}

impl Default for Motion {
    fn default() -> Self {
        let rest = || Tween::new(0.0);
        Self { touches: Vec::new(), held: None, pops: Vec::new(), glides: Vec::new(), pulls: std::array::from_fn(|_| rest()), lift: rest(), rows: Vec::new(), dropped: None, gauges: std::array::from_fn(|_| (None, rest())), of: None, marks: Vec::new(), boxes: Vec::new() }
    }
}

impl Motion {
    pub(super) fn press(&mut self, hit: Hit, now: f64) {
        self.release(now);
        if !hit.gives() {
            return;
        }
        let at = self.touches.iter().position(|t| t.0 == hit).unwrap_or_else(|| {
            self.touches.push((hit, Press::new()));
            self.touches.len() - 1
        });
        self.touches[at].1.down(true, now - LEAD);
        self.held = Some(hit);
        if self.touches.len() > AT_ONCE {
            self.touches.remove(0);
        }
    }
    /// The button is still held: over what was pressed, or off it.
    pub(super) fn hold(&mut self, on: bool, now: f64) {
        if let Some(t) = self.held.and_then(|h| self.touches.iter_mut().find(|t| t.0 == h)) {
            t.1.down(on, now - LEAD);
        }
    }
    pub(super) fn release(&mut self, now: f64) {
        self.hold(false, now);
        self.held = None;
    }

    /// The wheel turned `notches` past the end of a page: the further it is pulled the less it gives, and it springs back.
    pub(super) fn wheel(&mut self, bar: usize, notches: f32, now: f64) {
        let (pull, now) = (&mut self.pulls[bar], now - LEAD);
        let seen = (pull.value(now) / PULL).clamp(-0.99, 0.99);
        let far = -PULL * (1.0 - seen.abs()).ln() * seen.signum() + NOTCH * notches;
        pull.to(gives(far), spec(FEEDBACK_D, "power3.out"), now);
        pull.then(0.0, spec(SETTLE_D, "back.out(1.4)"));
    }
    /// The thumb is dragged `over` past the end of its track: the page goes with the pointer.
    pub(super) fn stretch(&mut self, bar: usize, over: f32, now: f64) {
        self.pulls[bar].set(gives(over), now);
    }
    pub(super) fn slack(&mut self, now: f64) {
        for pull in self.pulls.iter_mut().filter(|p| !p.moving(now) && p.value(now) != 0.0) {
            pull.to(0.0, spec(SETTLE_D, "back.out(1.4)"), now - LEAD);
        }
    }

    pub(super) fn grab(&mut self, now: f64) {
        (self.dropped, self.rows) = (None, Vec::new());
        self.lift.to(1.0, spec(FEEDBACK_D, "power3.out"), now - LEAD);
    }
    /// The dragged row `from` lands at `to`: the rows have other numbers from now on, and are where they were.
    pub(super) fn drop_row(&mut self, from: usize, to: usize, now: f64) {
        self.lift.to(0.0, spec(STATE_D, "power3.out"), now - LEAD);
        if from < self.rows.len() {
            let row = self.rows.remove(from);
            self.rows.insert(to.min(self.rows.len()), row);
        }
        self.dropped = Some(to);
    }

    /// The layout is another one: what was on show says nothing about what is now.
    pub(super) fn forget(&mut self) {
        self.glides.clear();
        self.marks.clear();
        self.boxes.clear();
    }

    /// Compares a page as it was made with the one before, whose hits were `was`: a choice that moved, a box that turned,
    /// a row that made way and a number that changed set out from what is seen. True if any did: the page has to be made again.
    pub(super) fn see(&mut self, page: &Page, was: &[(Rect, Hit)], scrolled: f32, dragged: Option<usize>, of: Option<(String, bool)>, now: f64) -> bool {
        let start = now - LEAD;
        let mut new = false;
        for &(of, _) in &page.marks {
            let Some(&(old, seen)) = self.marks.iter().find(|o| same(o.0, of) && o.0.1 != of.1) else { continue };
            // the choice it was on, as it lay on the page before
            let Some(at) = was.iter().find(|h| h.1 == old.1 && same(**h, old)).map(|h| h.0) else { continue };
            let from = Rect::new(seen.x - at.x, seen.y - at.y, seen.w, seen.h);
            let mut t = Tween::new(0.0);
            // it runs past its place by a part of the way: a smaller part of a long one, so never more than some 8
            let far = (of.0.x - seen.x).abs().max((of.0.y - seen.y).abs()) > 110.0;
            t.from_to(0.0, 1.0, spec(STATE_D, if far { "back.out(0.8)" } else { "back.out(1.4)" }), start);
            self.glides.retain(|g| !same(g.0, of));
            self.glides.push((of, Glide { of: old.1, from, t: 0.0 }, t));
            new = true;
        }
        self.marks.clone_from(&page.marks);
        for (hit, on) in &page.boxes {
            if self.boxes.iter().any(|b| b.0 == *hit && b.1 != *on) {
                self.pops.retain(|p| p.0 != *hit);
                let mut pop = Pop::new();
                pop.play(start);
                self.pops.push((*hit, pop));
                new = true;
            }
        }
        self.boxes.clone_from(&page.boxes);
        let same_battle = self.of == of;
        self.of = of;
        for ((to, tween), value) in self.gauges.iter_mut().zip(page.gauges) {
            if let (Some(old), Some(value), true) = (*to, value, same_battle) {
                if old != value {
                    tween.to(value, spec(ENTER_D, "power3.out"), start);
                    new = true;
                }
            } else {
                tween.set(value.unwrap_or(0.0), start);
            }
            *to = value;
        }
        new | self.see_rows(&page.hits, scrolled, dragged, start)
    }

    fn see_rows(&mut self, hits: &[(Rect, Hit)], scrolled: f32, dragged: Option<usize>, start: f64) -> bool {
        if dragged.is_none() && self.dropped.is_none() {
            return false;
        }
        // a row cut off by the edge of the page is shorter
        let place = |i: usize| hits.iter().find(|h| h.1 == Hit::TagRow(i)).map(|(r, _)| scrolled + if r.h < TAG_ROW - 0.5 && scrolled > 0.0 { r.bottom() - TAG_ROW } else { r.y });
        let mut new = false;
        for i in 0..ROWS {
            let Some(y) = place(i) else { continue };
            if i >= self.rows.len() {
                self.rows.resize_with(i + 1, || (y, Tween::new(0.0)));
            }
            let (at, off) = &mut self.rows[i];
            if dragged == Some(i) {
                off.set(0.0, start);
            } else if (y - *at).abs() > 0.5 {
                let ease = if self.dropped == Some(i) { spec(SETTLE_D, "back.out(1.7)") } else { spec(STATE_D, "power3.out") };
                off.from_to(*at + off.value(start) - y, 0.0, ease, start);
                new = true;
            }
            *at = y;
        }
        new
    }

    #[cfg(test)]
    pub(super) fn gliding(&self) -> bool {
        !self.glides.is_empty()
    }
    pub(super) fn moving(&self, now: f64) -> bool {
        self.touches.iter().any(|t| t.1.moving(now))
            || self.pops.iter().any(|p| p.1.moving(now))
            || self.glides.iter().any(|g| g.2.moving(now))
            || self.pulls.iter().any(|p| p.moving(now))
            || self.lift.moving(now)
            || self.rows.iter().any(|r| r.1.moving(now))
            || self.gauges.iter().any(|g| g.1.moving(now))
    }

    /// This frame's; what has arrived is let go of.
    pub(super) fn sample(&mut self, now: f64) -> Feel {
        let held = self.held;
        self.touches.retain(|t| held == Some(t.0) || t.1.moving(now));
        self.pops.retain(|p| p.1.moving(now));
        self.glides.retain(|g| g.2.moving(now));
        if self.dropped.is_some() && !self.lift.moving(now) && !self.rows.iter().any(|r| r.1.moving(now)) {
            (self.dropped, self.rows) = (None, Vec::new());
        }
        fn newest<T, U>(all: &[T], f: impl Fn(&T) -> U) -> [Option<U>; AT_ONCE] {
            let mut last = all.iter().rev().map(f);
            std::array::from_fn(|_| last.next())
        }
        Feel {
            moving: self.moving(now),
            // still held, but off it: at rest
            touch: newest(&self.touches, |(hit, p)| Touch { hit: *hit, scale: p.scale(now), shade: p.shade(now) }).map(|t| t.filter(|t| t.scale != 1.0 || t.shade != 0.0)),
            pop: newest(&self.pops, |(hit, p)| (*hit, p.value(now))),
            glide: newest(&self.glides, |(_, g, t)| Glide { t: t.value(now), ..*g }),
            pull: std::array::from_fn(|i| self.pulls[i].value(now)),
            lift: self.lift.value(now),
            rows: std::array::from_fn(|i| self.rows.get(i).map_or(0.0, |r| r.1.value(now))),
            dropped: self.dropped,
            gauge: std::array::from_fn(|i| self.gauges[i].1.moving(now).then(|| self.gauges[i].1.value(now))),
        }
    }
}

/// What a pull of `far` moves a page: all of the first pixel, ever less of the next, never more than `PULL`.
fn gives(far: f32) -> f32 {
    PULL * (1.0 - (-far.abs() / PULL).exp()) * far.signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_ever_less_and_springs_back() {
        let mut m = Motion::default();
        let mut last = (0.0, f32::INFINITY);
        for i in 0..6 {
            let now = 1.0 + 0.12 * f64::from(i);
            m.wheel(0, 1.0, now);
            let seen = m.sample(now + 0.1).pull[0];
            assert!(seen > last.0 && seen < PULL && seen - last.0 <= last.1 + 0.01, "{i}: {seen} after {last:?}");
            last = (seen, seen - last.0);
        }
        assert_eq!(m.sample(4.0), Feel::default());
        m.stretch(0, -400.0, 5.0);
        assert!(!m.moving(5.0) && (-PULL..-PULL + 0.1).contains(&m.sample(5.0).pull[0]), "held there");
        m.slack(6.0);
        assert!(m.moving(6.0) && m.sample(7.0) == Feel::default());
    }

    #[test]
    fn a_press_shows_at_once_and_lets_go_when_left() {
        let mut m = Motion::default();
        m.press(Hit::Check, 1.0);
        let scale = |m: &mut Motion, at: f64| m.sample(at).touch[0].map_or(1.0, |t| t.scale);
        assert!(scale(&mut m, 1.0) < 0.97, "in the very first frame");
        assert!(scale(&mut m, 2.0) == 0.92 && !m.moving(2.0), "held still");
        m.hold(false, 2.0);
        assert!(scale(&mut m, 2.1) > 0.95);
        m.hold(true, 2.1);
        assert!(scale(&mut m, 3.0) == 0.92);
        m.release(3.0);
        assert!(scale(&mut m, 3.1) > 1.0, "springs over");
        assert_eq!(m.sample(4.0), Feel::default());
        m.press(Hit::NavDismiss, 5.0);
        assert_eq!(m.sample(5.0), Feel::default());
    }
}
