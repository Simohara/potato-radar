//! Separate read cursor for an opt-in S120 provider. No effect on the joint queue or capture.
use super::{Decoder, JointWatermark, Trace};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SinkEvent {
    Use { kind: i64, work: f64 },
    Status { kind: i64, paused: bool },
    Position(i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SinkObservation {
    pub ordinal: usize,
    pub sequence: u32,
    pub vehicle: i64,
    pub sec: u32,
    pub ms: u32,
    pub event: SinkEvent,
}

#[derive(Default)]
pub struct SinkCursor {
    last: Option<(u64, u32, u32, u32)>,
    indices: [usize; 3],
    delayed: Vec<SinkObservation>,
    invalid: bool,
}

impl Decoder {
    /// Borrow before advancing the decoder. A later snapshot must not attest an earlier channel.
    pub fn sink_prefix(
        &self,
        c: &mut SinkCursor,
        token: u64,
        wm: &JointWatermark,
        sec: u32,
        ms: u32,
    ) -> Option<Vec<SinkObservation>> {
        let batch = self.research.as_deref().and_then(|t| {
            if wm.rollback_seen || wm.first_boundary_ms.is_some() {
                return None;
            }
            c.read(t, token, wm.max_seq, sec, ms)
        });
        if batch.is_none() {
            c.invalid = true;
        }
        batch
    }
}

impl SinkCursor {
    fn read(
        &mut self,
        t: &Trace,
        token: u64,
        mark: u32,
        sec: u32,
        ms: u32,
    ) -> Option<Vec<SinkObservation>> {
        if self.invalid
            || token == 0
            || t.bad_clock
            || mark != t.seq
            || self
                .last
                .is_some_and(|(id, q, s, a)| id != token || mark < q || sec < s || ms < a)
            || !["consumables", "positions"]
                .iter()
                .all(|k| t.channels.usable(k))
        {
            return None;
        }
        self.last = Some((token, mark, sec, ms));
        let uses = &t.events.consumables;
        let status = &t.events.consumable_status;
        let pos = &t.state.positions;
        let mut add = |ordinal, sequence, vehicle, at: Option<i64>, when, event| {
            if sequence == 0 || sequence > mark || vehicle <= 0 {
                return None;
            }
            self.delayed.push(SinkObservation {
                ordinal,
                sequence,
                vehicle,
                sec: u32::try_from(at?).ok()?,
                ms: when,
                event,
            });
            Some(())
        };
        for (n, &(s, a, q, v, d, k)) in uses.get(self.indices[0]..)?.iter().enumerate() {
            let kind = k?;
            if !matches!(kind, 6 | 8 | 10 | 12) {
                continue;
            }
            let work = d.filter(|x| (0.0..=86400.0).contains(x))?;
            add(
                self.indices[0] + n,
                q,
                v,
                s,
                a,
                SinkEvent::Use { kind, work },
            )?;
        }
        for (n, &(s, a, q, v, kind, paused)) in status.get(self.indices[1]..)?.iter().enumerate() {
            if matches!(kind, 6 | 8 | 10 | 12) {
                add(
                    self.indices[1] + n,
                    q,
                    v,
                    s,
                    a,
                    SinkEvent::Status {
                        kind,
                        paused: paused != 0,
                    },
                )?;
            }
        }
        for (n, &(s, a, q, v, x, z)) in pos.get(self.indices[2]..)?.iter().enumerate() {
            if t.position_flush.binary_search_by_key(&q, |f| f.0).is_ok() {
                continue;
            }
            if s.is_some() {
                add(self.indices[2] + n, q, v, s, a, SinkEvent::Position(x, z))?;
            }
        }
        self.indices = [uses.len(), status.len(), pos.len()];
        let mut batch = Vec::new();
        self.delayed.retain(|e| {
            if e.ms < ms && e.sec <= sec {
                batch.push(*e);
                false
            } else {
                true
            }
        });
        batch.sort_unstable_by_key(|e| e.sequence);
        Some(batch)
    }
}

#[cfg(feature = "test-util")]
impl Decoder {
    /// Synthetic two-team fixture, no player data, replay or collection settings.
    pub fn synthetic_sink_view(&mut self) {
        self.me = Some(123);
        self.players = (100..124)
            .map(|a| crate::live::decoder::Player {
                account: Some(a),
                team: Some(i64::from(a < 112)),
                vehicle: Some(a + 900),
                avatar: Some(a),
                id: a,
                ..Default::default()
            })
            .collect();
        self.enable_research();
        let t = self.research.as_mut().unwrap();
        t.channels.support("positions", true);
        t.channels.support("consumables", true);
        t.seq = 3;
        t.events
            .consumables
            .push((Some(85), 124000, 1, 1023, Some(10.), Some(6)));
        t.state.positions.push((Some(86), 125000, 2, 1023, 0, 0));
        t.state.positions.push((Some(87), 126000, 3, 1002, 2000, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adoption_independent_watermark_no_same_packet_or_flush() {
        let mut t = Trace::default();
        let mut c = SinkCursor::default();
        assert!(c.read(&t, 1, 0, 90, 99).is_none());
        t.channels.support("positions", true);
        t.channels.support("consumables", true);
        assert_eq!(c.read(&t, 1, 0, 90, 99), Some(vec![]));
        t.seq = 4;
        t.events.consumables.extend([
            (Some(91), 98, 1, 5, Some(9.), Some(6)),
            (Some(90), 100, 2, 5, Some(8.), Some(12)),
        ]);
        t.events.consumable_status.push((Some(90), 99, 3, 5, 6, 1));
        t.state.positions.push((Some(89), 70, 4, 5, 1, 1));
        t.position_flush.push((4, 99, Some(90)));
        let out = c.read(&t, 1, 4, 90, 100).unwrap();
        assert_eq!(out.len(), 1);
        assert!(matches!(out[0].event, SinkEvent::Status { .. }));
        assert_eq!(c.read(&t, 1, 4, 90, 101).unwrap()[0].sequence, 2);
        assert_eq!(c.read(&t, 1, 4, 91, 102).unwrap()[0].sequence, 1);
        assert_eq!(c.read(&t, 1, 4, 91, 102), Some(vec![]));
        assert!(c.read(&t, 2, 4, 91, 103).is_none());
        assert!(c.read(&t, 1, 3, 91, 103).is_none());
        t.channels.fail("consumables");
        assert!(c.read(&t, 1, 4, 91, 104).is_none());
    }
}
