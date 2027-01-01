//! Optional independent S120 lists. The legacy session is always available.
//! No model scores, position history or inventory are reconstructed from the public top three.
mod runtime;
pub(crate) use runtime::{Projection, Runtime};
use super::SinkRow;
use radar_core::live::decoder::{Decoder, JointWatermark, SinkCursor, SinkEvent, SinkObservation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// Unique per match, observer, source roster and uninterrupted generation.
    pub token: u64,
    pub viewer: i64,
    /// Canonical allies then enemies. (account, vehicle).
    pub seats: [(i64, i64); 24],
}
impl Binding {
    fn valid(&self) -> bool {
        self.token != 0
            && self.seats[..12].iter().any(|s| s.0 == self.viewer)
            && self.seats.iter().enumerate().all(|(i, &(a, v))| {
                a > 0 && v > 0 && !self.seats[..i].iter().any(|x| x.0 == a || x.1 == v)
            })
    }
    fn matches(&self, d: &Decoder) -> bool {
        let (_, seats) = d.joint_identity();
        let Some(&(_, _, team, _)) = seats.iter().find(|s| s.3 && s.1 == self.viewer) else {
            return false;
        };
        seats.len() == 24
            && self.seats.iter().enumerate().all(|(i, &(a, v))| {
                seats.contains(&(v, a, if i < 12 { team } else { 1 - team }, a == self.viewer))
            })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub token: u64,
    pub seq: u64,
    pub sec: u32,
    pub ms: u32,
    pub alive: u32,
    pub fresh: bool,
    /// Authoritative first valid S120 grid. Missing grids must never be replayed.
    pub issued: bool,
}

/// Only selected seats leave the private ranker. The mini score for each page
/// survivor is needed if a previously selected mini seat disappears mid-grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pick {
    pub seat: u8,
    pub page: f64,
    pub mini: f64,
}
#[derive(Debug)]
pub struct Ranked {
    pub frame: Frame,
    pub page: Vec<Pick>,
    pub mini: Option<(u8, f64)>,
}
pub trait Provider {
    /// Must bind to this exact live session and its full-seat scorer and ship catalogue.
    fn negotiate(&mut self, binding: Binding, version: u8, masks: [u8; 2], library: &str) -> bool;
    fn advance(
        &mut self,
        frame: Frame,
        batch: &[SinkObservation],
    ) -> Result<Option<Ranked>, &'static str>;
}
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Legacy,
    Unchanged,
    Replace {
        version: u8,
        source: u64,
        rows: Vec<SinkRow>,
        mini: Option<SinkRow>,
    },
    Clear,
}
#[derive(Default)]
struct Dual {
    binding: Option<Binding>,
    cursor: SinkCursor,
    last: Option<Frame>,
    grid: Option<Frame>,
    rows: Vec<Pick>,
    mini: Option<(u8, f64)>,
    used: u32,
    alerts: [u64; 24],
    batch: u64,
}
/// Hold the provider that actually negotiated the two lists. Switching the
/// private handle requires a fresh generation, even for an identical roster.
pub struct Channel<'a> {
    state: Dual,
    provider: &'a mut dyn Provider,
}
impl<'a> Channel<'a> {
    pub fn open(
        provider: Option<&'a mut dyn Provider>,
        binding: Binding,
        enabled: bool,
        frontend: u8,
        live: bool,
        region: &str,
        mode: &str,
        build: &str,
        library: &str,
    ) -> Option<Self> {
        let provider = provider?;
        let state = Dual::open(
            Some(&mut *provider),
            binding,
            enabled,
            frontend,
            live,
            region,
            mode,
            build,
            library,
        );
        state.binding?;
        Some(Self { state, provider })
    }
    pub fn take(&mut self, d: &Decoder, wm: &JointWatermark, f: Frame) -> Update {
        self.state.take(d, wm, self.provider, f)
    }
    pub fn stop(&mut self) -> Update {
        self.state.stop()
    }
}
impl Dual {
    fn open(
        provider: Option<&mut dyn Provider>,
        binding: Binding,
        enabled: bool,
        frontend: u8,
        live: bool,
        region: &str,
        mode: &str,
        build: &str,
        library: &str,
    ) -> Self {
        let ok = enabled
            && frontend == 2
            && live
            && region.eq_ignore_ascii_case("ASIA")
            && mode == "pvp"
            && build == "15,11,0,13699633"
            && binding.valid()
            && library == radar_joint::LIB_ID
            && library == radar_joint::PORTABLE_LIB_ID
            && provider.is_some_and(|p| p.negotiate(binding, 2, [190, 191], library));
        Self {
            binding: ok.then_some(binding),
            ..Self::default()
        }
    }
    /// Disable, discontinuity, seek, loss of capability or stall. Original list is always independently available.
    fn stop(&mut self) -> Update {
        *self = Self::default();
        Update::Legacy
    }
    fn take(
        &mut self,
        d: &Decoder,
        wm: &JointWatermark,
        provider: &mut dyn Provider,
        f: Frame,
    ) -> Update {
        let Some(b) = self.binding else {
            return Update::Legacy;
        };
        if b.token != f.token || !b.matches(d) {
            return self.stop();
        }
        if self.last == Some(f) {
            return Update::Unchanged;
        }
        let Some(batch) = d.sink_prefix(&mut self.cursor, f.token, wm, f.sec, f.ms) else {
            return self.stop();
        };
        self.step(f, &batch, provider)
    }
    fn step(&mut self, f: Frame, batch: &[SinkObservation], provider: &mut dyn Provider) -> Update {
        let Some(b) = self.binding else {
            return Update::Legacy;
        };
        if b.token != f.token
            || f.alive >> 24 != 0
            || f.sec > 1200
            || self
                .last
                .is_some_and(|p| p.seq >= f.seq || p.sec > f.sec || p.ms > f.ms)
            || batch
                .iter()
                .any(|x| x.ms >= f.ms || x.sec > f.sec || !b.seats.iter().any(|s| s.1 == x.vehicle))
            || (f.issued
                && (!(90..=1080).contains(&f.sec)
                    || !f.sec.is_multiple_of(5)
                    || self.grid.is_some_and(|g| g.sec >= f.sec)))
        {
            return self.stop();
        }
        self.last = Some(f);
        let Ok(ranked) = provider.advance(f, batch) else {
            return self.stop();
        };
        if ranked.is_some() != f.issued {
            return self.stop();
        }
        let alive = |i: u8| i < 24 && f.alive & (1 << i) != 0;
        let old = (self.rows.len(), self.mini);
        if let Some(r) = ranked {
            if r.frame != f || r.page.len() > 3 {
                return self.stop();
            }
            let mut seen = 0u32;
            let mut n = [0; 2];
            for (idx, p) in r.page.iter().enumerate() {
                if !alive(p.seat)
                    || seen & (1 << p.seat) != 0
                    || !(0.0..=1.0).contains(&p.mini)
                    || !(p.page > 0.5 && p.page <= 1.)
                {
                    return self.stop();
                }
                let side = (p.seat / 12) as usize;
                n[side] += 1;
                if n[side] > 2 - side
                    || (idx > 0 && {
                        let prev = r.page[idx - 1];
                        prev.seat / 12 > p.seat / 12
                            || (prev.seat / 12 == p.seat / 12 && prev.page < p.page)
                    })
                {
                    return self.stop();
                }
                seen |= 1 << p.seat;
            }
            if let Some((i, p)) = r.mini {
                if !alive(i)
                    || !(0.65..=1.).contains(&p)
                    || r.page.iter().any(|v| {
                        (v.seat == i && v.mini != p)
                            || (v.mini >= 0.65
                                && (v.seat / 12 < i / 12 || (v.seat / 12 == i / 12 && v.mini > p)))
                    })
                {
                    return self.stop();
                }
            } else if r.page.iter().any(|v| v.mini >= 0.65) {
                return self.stop();
            }
            let new = seen & !self.used;
            if f.fresh && new != 0 {
                self.batch += 1;
                for i in 0..24 {
                    if new & (1 << i) != 0 {
                        self.alerts[i] = self.batch;
                    }
                }
            }
            self.used |= seen;
            self.grid = Some(f);
            self.rows = r.page;
            self.mini = r.mini;
        } else {
            let Some(g) = self.grid else {
                return Update::Unchanged;
            };
            if f.sec - g.sec > 5 {
                self.rows.clear();
                self.mini = None;
            }
            self.rows.retain(|p| alive(p.seat));
            if self.mini.is_some_and(|(s, _)| !alive(s)) {
                self.mini = self
                    .rows
                    .iter()
                    .filter(|v| v.mini >= 0.65)
                    .max_by(|a, b| {
                        (b.seat / 12)
                            .cmp(&(a.seat / 12))
                            .then(a.mini.total_cmp(&b.mini))
                    })
                    .map(|v| (v.seat, v.mini));
            }
            if old == (self.rows.len(), self.mini) {
                return Update::Unchanged;
            }
        }
        if self.rows.is_empty() && self.mini.is_none() {
            return Update::Clear;
        }
        let Some(g) = self.grid else {
            return self.stop();
        };
        let row = |i: u8, p, rank, alert| SinkRow {
            account: b.seats[i as usize].0,
            side: i / 12,
            side_rank: rank,
            probability: p,
            sec: g.sec,
            alert,
        };
        let mut n = [0; 2];
        let rows = self
            .rows
            .iter()
            .map(|v| {
                let rank = &mut n[(v.seat / 12) as usize];
                *rank += 1;
                row(v.seat, v.page, *rank, self.alerts[v.seat as usize])
            })
            .collect();
        Update::Replace {
            version: 2,
            source: g.seq,
            rows,
            mini: self.mini.map(|(i, p)| row(i, p, 1, 0)),
        }
    }
}

/// Both clocks must pass before a provider may use a private position copy.
pub fn position_at(o: &SinkObservation, f: Frame, nearby_only: bool) -> Option<(i32, i32)> {
    let SinkEvent::Position(x, y) = o.event else {
        return None;
    };
    let age = f.ms.checked_sub(o.ms)?;
    (age > 0 && o.sec <= f.sec && age <= if nearby_only { 60000 } else { 10000 }).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fixture {
        rows: Vec<Pick>,
        mini: Option<(u8, f64)>,
    }
    impl Provider for Fixture {
        fn negotiate(&mut self, _: Binding, v: u8, masks: [u8; 2], _: &str) -> bool {
            v == 2 && masks == [190, 191]
        }
        fn advance(
            &mut self,
            frame: Frame,
            _: &[SinkObservation],
        ) -> Result<Option<Ranked>, &'static str> {
            Ok(frame.issued.then(|| Ranked {
                frame,
                page: self.rows.clone(),
                mini: self.mini,
            }))
        }
    }
    fn identity() -> Binding {
        Binding {
            token: 1,
            viewer: 1,
            seats: std::array::from_fn(|i| (i as i64 + 1, i as i64 + 101)),
        }
    }
    fn open(p: &mut Fixture) -> Dual {
        Dual::open(
            Some(p),
            identity(),
            true,
            2,
            true,
            "ASIA",
            "pvp",
            "15,11,0,13699633",
            radar_joint::LIB_ID,
        )
    }
    fn frame(sec: u32) -> Frame {
        Frame {
            token: 1,
            seq: sec as u64,
            sec,
            ms: sec * 1000,
            alive: 0xffffff,
            fresh: true,
            issued: sec.is_multiple_of(5),
        }
    }
    #[test]
    fn adoption_dual_transfer_expiry_and_no_rearm() {
        let mut p = Fixture {
            rows: vec![
                Pick {
                    seat: 1,
                    page: 0.8,
                    mini: 0.9,
                },
                Pick {
                    seat: 2,
                    page: 0.6,
                    mini: 0.65,
                },
                Pick {
                    seat: 15,
                    page: 0.86,
                    mini: 0.83,
                },
            ],
            mini: Some((1, 0.9)),
        };
        let mut s = open(&mut p);
        let Update::Replace { rows, .. } = s.step(frame(275), &[], &mut p) else {
            panic!()
        };
        assert!(rows.iter().all(|r| r.alert == 1));
        let mut f = frame(277);
        f.alive &= !2;
        let Update::Replace {
            source,
            mini: Some(m),
            rows,
            ..
        } = s.step(f, &[], &mut p)
        else {
            panic!()
        };
        assert_eq!(
            (source, m.account, m.sec, m.alert, m.probability, rows.len()),
            (275, 3, 275, 0, 0.65, 2)
        );
        assert_eq!(
            s.step(
                Frame {
                    issued: false,
                    ..frame(280)
                },
                &[],
                &mut p
            ),
            Update::Unchanged
        );
        assert_eq!(s.step(frame(281), &[], &mut p), Update::Clear);
        let Update::Replace { rows, .. } = s.step(frame(285), &[], &mut p) else {
            panic!()
        };
        assert!(rows.iter().all(|r| r.alert == 1));
        p.rows.clear();
        p.mini = Some((9, 0.7));
        assert!(matches!(
            s.step(frame(290), &[], &mut p),
            Update::Replace { mini: Some(_), .. }
        ));
        p.mini = None;
        assert_eq!(s.step(frame(295), &[], &mut p), Update::Clear);
        assert_eq!(s.step(frame(291), &[], &mut p), Update::Legacy);
        assert_eq!(s.step(frame(300), &[], &mut p), Update::Legacy);
    }
    #[test]
    fn adoption_wrong_capability_or_bad_packet_falls_back_atomically() {
        let mut p = Fixture::default();
        let build = "15,11,0,13699633";
        for (on, v, live, region, ver, lib) in [
            (false, 2, true, "ASIA", build, radar_joint::LIB_ID),
            (true, 1, true, "ASIA", build, radar_joint::LIB_ID),
            (true, 2, false, "ASIA", build, radar_joint::LIB_ID),
            (true, 2, true, "EU", build, radar_joint::LIB_ID),
            (
                true,
                2,
                true,
                "ASIA",
                "15,11,0,13699747",
                radar_joint::LIB_ID,
            ),
            (true, 2, true, "ASIA", build, "wrong"),
        ] {
            let mut s = Dual::open(
                Some(&mut p),
                identity(),
                on,
                v,
                live,
                region,
                "pvp",
                ver,
                lib,
            );
            assert_eq!(s.step(frame(90), &[], &mut p), Update::Legacy);
        }
        assert!(
            Dual::open(
                None,
                identity(),
                true,
                2,
                true,
                "ASIA",
                "pvp",
                build,
                radar_joint::LIB_ID
            )
            .binding
            .is_none()
        );
        for score in [0.5, f64::NAN, 1.1] {
            p.rows = vec![Pick {
                seat: 3,
                page: score,
                mini: 0.4,
            }];
            assert_eq!(open(&mut p).step(frame(90), &[], &mut p), Update::Legacy);
        }
    }
    #[test]
    fn adoption_catching_up_spends_the_first_alert_and_bad_rank_retires_candidate() {
        let mut p = Fixture {
            rows: vec![Pick {
                seat: 4,
                page: 0.72,
                mini: 0.7,
            }],
            mini: Some((4, 0.7)),
        };
        let mut s = open(&mut p);
        for f in [
            Frame {
                fresh: false,
                ..frame(90)
            },
            frame(95),
        ] {
            let Update::Replace { rows, .. } = s.step(f, &[], &mut p) else {
                panic!()
            };
            assert_eq!(rows[0].alert, 0);
        }
        p.rows.push(p.rows[0]);
        assert_eq!(s.step(frame(100), &[], &mut p), Update::Legacy);
        p.rows.pop();
        assert_eq!(s.step(frame(105), &[], &mut p), Update::Legacy);
        let mut channel = Channel::open(
            Some(&mut p),
            identity(),
            true,
            2,
            true,
            "ASIA",
            "pvp",
            "15,11,0,13699633",
            radar_joint::LIB_ID,
        )
        .unwrap();
        assert_eq!(channel.stop(), Update::Legacy);
        assert!(channel.state.binding.is_none());
    }
    #[test]
    fn adoption_position_lifetimes_are_independent() {
        let f = frame(90);
        for (age, near, exact) in [
            (0, false, false),
            (10000, true, true),
            (10001, true, false),
            (60000, true, false),
            (60001, false, false),
        ] {
            let e = SinkObservation {
                vehicle: 1,
                ordinal: 1,
                sequence: 1,
                sec: 80,
                ms: f.ms - age,
                event: SinkEvent::Position(1, 2),
            };
            assert_eq!(position_at(&e, f, true).is_some(), near);
            assert_eq!(position_at(&e, f, false).is_some(), exact);
        }
    }
    #[test]
    #[ignore = "requires frozen, anonymous selection stream from tools/adoption/verify.py"]
    fn adoption_ranked_grids() {
        use std::io::{BufRead, BufReader};
        let file = std::fs::File::open(std::env::var_os("RADAR_ADOPTION_GRID").unwrap()).unwrap();
        let mut lines = BufReader::new(file)
            .lines()
            .map(|l| {
                let line = l.unwrap();
                let mut v = line.split_whitespace();
                let mut integer = || v.next().unwrap().parse::<u32>().unwrap();
                let key = (integer(), integer(), integer(), integer());
                let (seat, rank, mini) = (integer() as u8, integer(), integer());
                let p = Pick {
                    seat,
                    page: v.next().unwrap().parse().unwrap(),
                    mini: v.next().unwrap().parse().unwrap(),
                };
                assert!(v.next().is_none());
                (key, rank, mini, p)
            })
            .peekable();
        let mut provider = Fixture::default();
        let mut s = Dual::default();
        let (mut games, mut grids, mut outside) = (0, 0, 0);
        let mut last = None;
        let mut seen = [0; 24];
        while let Some(&(key, _, _, _)) = lines.peek() {
            let (game, sec, ix, ms) = key;
            if last != Some(game) {
                games += 1;
                last = Some(game);
                s = open(&mut provider);
                seen = [0; 24];
            }
            let mut rows = vec![];
            provider.mini = None;
            while lines.peek().is_some_and(|p| p.0 == key) {
                let (_, rank, mini, p) = lines.next().unwrap();
                if rank > 0 {
                    rows.push((rank, p));
                }
                if mini > 0 {
                    assert!(provider.mini.replace((p.seat, p.mini)).is_none());
                    outside += usize::from(rank == 0);
                }
            }
            rows.sort_by_key(|(rank, p)| (p.seat / 12, *rank));
            provider.rows = rows.iter().map(|p| p.1).collect();
            let f = Frame {
                ms,
                seq: ix.into(),
                ..frame(sec)
            };
            let Update::Replace {
                version: 2,
                source,
                rows: page,
                mini,
            } = s.step(f, &[], &mut provider)
            else {
                panic!("grid {} rejected", grids)
            };
            assert_eq!(source, f.seq);
            assert_eq!(page.len(), rows.len());
            for (r, (rank, p)) in page.iter().zip(rows) {
                assert_eq!(
                    (r.account, r.side_rank, r.probability, r.sec),
                    (p.seat as i64 + 1, rank as u8, p.page, sec)
                );
                let a = &mut seen[p.seat as usize];
                if *a == 0 {
                    *a = r.alert;
                }
                assert!(*a > 0 && r.alert == *a);
            }
            assert_eq!(
                mini.map(|m| (m.account - 1, m.probability, m.alert)),
                provider.mini.map(|(i, p)| (i as i64, p, 0))
            );
            grids += 1;
        }
        eprintln!(
            "{} games, {} nonempty grids, {} mini only",
            games, grids, outside
        );
        assert_eq!((games, grids, outside), (2076, 192194, 12));
    }
}
