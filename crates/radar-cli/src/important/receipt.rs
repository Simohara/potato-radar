//! A single, ordered observer per session. No probabilities or labels enter the gate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Stamp {
    pub seq: u64,
    pub t: i32,
    pub ms: u32,
}

#[derive(Default)]
pub(super) struct Minute {
    pending: Option<Stamp>,
    expired: bool,
    closed: bool,
    pub issued: Option<Stamp>,
}
impl Minute {
    pub fn invalidate_revision(&mut self) {
        self.pending = None;
    }
    pub fn cancel(&mut self) {
        self.closed |= self.pending.is_some();
        self.pending = None;
        self.issued = None;
    }

    pub fn take(&mut self, at: Stamp, confirmed: bool) -> bool {
        if self.closed || at.t < 300 {
            return false;
        }
        if at.t == 300 {
            // Even a failed revision replaces the earlier result.
            self.pending = confirmed.then_some(at);
            return false;
        }
        self.closed = true;
        if self.pending.take().is_some_and(|src| {
            at.t <= 302
                && at.seq > src.seq
                && at.ms.checked_sub(src.ms).is_some_and(|gap| gap <= 2000)
        }) {
            self.issued = Some(at);
            return true;
        }
        false
    }

    pub fn active(&mut self, at: Stamp) -> bool {
        if self.expired || self.issued.is_none() {
            return false;
        }
        self.expired = !self.issued.is_some_and(|x| {
            (0..5).contains(&(at.t - x.t)) && at.ms.checked_sub(x.ms).is_some_and(|age| age < 5000)
        });
        !self.expired
    }
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub at: Stamp,
    pub raw: f64,
    pub shown: f64,
    pub grade: Option<(i32, u8)>,
}

fn side(p: f64, ours: bool) -> f64 {
    if ours {
        p
    } else {
        1. - p
    }
}
fn fell(t: i32, p: f64, peak: f64) -> bool {
    p > 0.5
        && match t {
            ..420 => p < 0.7,
            420..780 => p < 0.72,
            _ => p < 0.82 && peak - p >= 0.15 - f64::EPSILON,
        }
}

#[derive(Default)]
pub(super) struct Lead {
    last: Option<Sample>,
    run: i32,
    leader: Option<bool>,
    peak: f64,
    shown_peak: f64,
    high: Option<i32>,
    counted: Option<i32>,
    sent: Option<i32>,
    note: Option<(bool, i32, u8, u32)>,
}
impl Lead {
    pub fn take(&mut self, now: Sample, blocked: bool) -> Option<bool> {
        let old = self.last.replace(now)?;
        if old.at.t != now.at.t && old.at.t >= 120 {
            self.close(old, now);
        }
        let (ours, t, level, ms) = self.note?;
        if blocked
            || now.at.t / 5 != t / 5
            || now.grade != Some((t, level))
            || now.at.ms - ms >= 5000
            || side(now.shown, ours) <= 0.5
            || !fell(now.at.t, side(now.raw, ours), self.peak)
            || side(now.raw, ours) > side(old.raw, ours)
            || side(now.shown, ours) > side(old.shown, ours)
        {
            self.note = None;
            return None;
        }
        Some(ours)
    }
    fn close(&mut self, src: Sample, now: Sample) {
        let t = src.at.t;
        let p = src.raw;
        if self.leader.is_some_and(|ours| side(p, ours) < 0.5) {
            self.leader = None;
        }
        self.run = if p >= 0.8 {
            self.run.max(0) + 1
        } else if 1. - p >= 0.8 {
            self.run.min(0) - 1
        } else {
            0
        };
        if self.leader.is_none() && self.run.abs() >= 10 {
            self.leader = Some(self.run > 0);
            self.peak = 0.8;
            self.shown_peak = side(src.shown, self.run > 0);
            self.high = None;
            self.counted = None;
            self.sent = None;
        }
        let Some(ours) = self.leader else { return };
        let visible_drop = side(src.shown, ours) < self.shown_peak;
        self.shown_peak = self.shown_peak.max(side(src.shown, ours));
        if t % 5 != 0 {
            return;
        }
        let p = side(p, ours);
        self.peak = self.peak.max(p);
        let Some((_, level)) = src.grade.filter(|x| x.0 == t) else {
            return;
        };
        let cooled = |last: Option<i32>| last.is_none_or(|prev| t - prev >= 120);
        let mid = (420..780).contains(&t);
        let eligible = if level >= 2 {
            self.high = Some(t);
            let first = cooled(self.counted);
            if first {
                self.counted = Some(t);
            }
            mid && first
        } else {
            !mid && cooled(self.high) && cooled(self.sent)
        };
        if eligible
            && level > 0
            && now.at.ms - src.at.ms < 5000
            && fell(t, p, self.peak)
            && side(src.shown, ours) > 0.5
            && visible_drop
        {
            if !mid {
                self.sent = Some(now.at.t)
            }
            self.note = Some((ours, t, level, src.at.ms));
        }
    }
    pub fn expire(&mut self, ms: u32) {
        if self.note.is_some_and(|n| ms.saturating_sub(n.3) >= 5000) {
            self.note = None
        }
    }
    pub fn visible(&self) -> bool {
        self.note.is_some()
    }
}
