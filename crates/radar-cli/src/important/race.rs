//! Read only the two observed bars. Never advance a clock on a timer.
use super::receipt::Stamp;

#[derive(Clone, Copy)]
struct Read {
    at: Stamp,
    progress: [f64; 2],
}
#[derive(Clone, Copy)]
struct Report {
    at: Stamp,
    side: usize,
    peak: f64,
    active: bool,
}
#[derive(Default)]
pub(super) struct Race {
    last: Option<Read>,
    prior: Option<Read>,
    streak: Option<(usize, i32, u32)>,
    report: Option<Report>,
    reset: Option<i32>,
    refreshed: bool,
}
fn estimate(prev: Read, now: Read) -> Option<[u16; 2]> {
    let mut times = [0; 2];
    for (i, time) in times.iter_mut().enumerate() {
        let p = now.progress[i];
        if p == 0. && prev.progress[i] == 0. {
            continue;
        }
        let delta = p - prev.progress[i];
        if !(0.0001..=0.03).contains(&delta) || prev.progress[i] == 0. {
            return None;
        }
        let seconds = (1. - p) / delta;
        if !(0.0..=1200.).contains(&seconds) {
            return None;
        }
        *time = (seconds.round() as u16).max(1);
    }
    Some(times)
}

impl Race {
    pub fn withdraw(&mut self) {
        self.last = None;
        self.prior = None;
        self.streak = None;
        if let Some(r) = &mut self.report {
            r.active = false;
            self.refreshed = true;
        }
    }
    pub fn take(&mut self, at: Stamp, bars: Option<[f64; 2]>, elapsed: bool) -> Option<[u16; 2]> {
        let Some(progress) = bars.filter(|p| p.iter().all(|x| (0.0..1.).contains(x))) else {
            self.withdraw();
            return None;
        };
        let now = Read { at, progress };
        let prev = self.last.replace(now)?;
        let gap = at.t - prev.at.t;
        if !(0..=1).contains(&gap) || at.ms - prev.at.ms > 2000 || at.seq != prev.at.seq + 1 {
            self.withdraw();
            self.last = Some(now);
            return None;
        }
        if gap == 1 {
            self.prior = Some(prev)
        }
        let falling = (0..2).any(|i| progress[i] < prev.progress[i]);
        if let Some(r) = &mut self.report {
            let p = progress[r.side];
            if !self.refreshed
                && self.reset.is_none()
                && at.t - r.at.t <= 20
                && at.ms - r.at.ms <= 20000
                && r.peak - p > 0.015 + f64::EPSILON
            {
                self.reset = Some(at.t);
                self.streak = None;
            }
            r.peak = r.peak.max(p);
            if falling || at.t - r.at.t >= 20 || at.ms - r.at.ms >= 20000 {
                r.active = false
            }
        }
        let times = self.prior.and_then(|p| estimate(p, now));
        let leader = times.and_then(|eta| {
            (0..2).find(|&i| (1..=15).contains(&eta[i]) && (eta[1 - i] == 0 || eta[i] < eta[1 - i]))
        });
        let Some(side) = leader.filter(|_| !falling && self.reset != Some(at.t)) else {
            self.streak = None;
            if let Some(r) = &mut self.report {
                r.active = false
            }
            return None;
        };
        if let Some(r) = &mut self.report {
            if r.active && r.side == side {
                return times;
            }
            r.active = false;
            if self.reset.is_none() || self.refreshed {
                return None;
            }
        }
        if self.streak.is_none_or(|x| x.0 != side) {
            self.streak = Some((side, at.t, at.ms))
        }
        let (_, start, since) = self.streak?;
        if at.t - start < 2 || (elapsed && at.ms - since < 3000) {
            return None;
        }
        self.refreshed = self.report.is_some();
        self.report = Some(Report {
            at,
            side,
            peak: progress[side],
            active: true,
        });
        times
    }
}
