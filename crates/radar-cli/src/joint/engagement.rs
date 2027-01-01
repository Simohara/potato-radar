//! Project only the viewer from the live model. No poll, replay or settlement input.
use radar_core::history::fire::{Mark, Record, Round};
use radar_joint::combat::{Snapshot, State};
use std::path::Path;

#[derive(Default)]
pub(super) struct Tracker {
    owner: i64,
    seats: Vec<(i64, u64)>,
    samples: Vec<Sample>,
    gap: bool,
    invalid: bool,
}
struct Sample {
    seq: u64,
    second: i32,
    cumulative: Option<Mark>,
    round: Option<Round>,
}

impl Tracker {
    pub fn observe(&mut self, owner: Option<i64>, snapshot: &Snapshot) {
        if self.invalid {
            return;
        }
        let Some(owner) = owner else {
            return;
        };
        let Some(p) = snapshot
            .players
            .iter()
            .find(|p| p.ally && p.account as i64 == owner)
        else {
            self.invalid = true;
            return;
        };
        let seats = || snapshot.players.iter().map(|p| (p.account as i64, p.ship));
        if self.seats.is_empty() {
            self.owner = owner;
            self.seats = seats().collect();
        }
        if self.owner != owner || !seats().eq(self.seats.iter().copied()) || !snapshot.valid() {
            self.invalid = true;
            return;
        }
        let t = snapshot.second;
        if let Some(last) = self.samples.last() {
            if snapshot.sequence <= last.seq {
                return;
            }
            if t < last.second {
                self.invalid = true;
                return;
            }
            self.gap |= t - last.second > 5;
            if t == last.second {
                self.samples.pop();
            }
        }
        let mark = |score: Option<f64>, at, quality: &str| {
            Some(Mark {
                score: score
                    .filter(|_| matches!(quality, "checked" | "unverified") && t - at <= 5)?,
                at,
                checked: quality == "checked",
            })
        };
        let c = &p.cumulative;
        let e = &p.engagement;
        self.gap |= e.state == State::Gap;
        let round = match (e.state, e.round_id, e.start, e.last_contact) {
            (State::Active | State::Paused, Some(id), Some(start), Some(last)) => Some(Round {
                id,
                start,
                last,
                mark: mark(e.score, e.at, &e.quality)
                    .filter(|m| m.at >= start && m.at <= last + 20),
            }),
            _ => None,
        };
        self.samples.push(Sample {
            seq: snapshot.sequence,
            second: t,
            cumulative: mark(c.score, c.at, &c.quality),
            round,
        });
    }

    pub fn gap(&mut self) {
        self.gap = true;
    }

    fn record(&self) -> Option<Record> {
        if self.invalid {
            return None;
        }
        let mut rec = Record {
            interrupted: self.gap,
            ..Default::default()
        };
        for s in &self.samples {
            if s.cumulative.is_some() {
                rec.cumulative = s.cumulative;
            }
            let Some(mut r) = s.round else {
                continue;
            };
            if let Some(last) = rec.rounds.last_mut().filter(|p| p.id == r.id) {
                if last.start != r.start || last.last > r.last {
                    return None;
                }
                r.mark = r.mark.or(last.mark);
                *last = r;
            } else {
                rec.rounds.push(r);
            }
        }
        Some(rec)
    }
    pub fn save(&self, logs: &Path, id: &str) {
        if let Some(r) = self.record() {
            r.save(logs, id, self.owner, self.seats.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use radar_joint::combat::{Engagement, Player, Rating};
    fn sample() -> Snapshot {
        let players = (0..24)
            .map(|i| Player {
                account: i + 1,
                ship: 100 + i,
                ally: i < 12,
                cumulative: Rating {
                    score: Some(80.),
                    at: 30,
                    quality: "checked".into(),
                },
                engagement: Engagement {
                    state: State::Active,
                    round_id: Some(1),
                    start: Some(25),
                    last_contact: Some(30),
                    score: Some(20.),
                    at: 30,
                    quality: "checked".into(),
                },
            })
            .collect();
        Snapshot {
            sequence: 1,
            second: 30,
            players,
            opening: None,
        }
    }
    #[test]
    fn feedback_revisions_rounds_gap_and_viewer() {
        let mut t = Tracker::default();
        let mut s = sample();
        t.observe(Some(1), &s);
        s.sequence = 2;
        s.players[0].engagement.score = Some(0.);
        t.observe(Some(1), &s);
        t.observe(Some(1), &sample());
        s.sequence = 3;
        s.second = 31;
        t.observe(Some(1), &s);
        s.sequence = 4;
        s.second = 48;
        let e = &mut s.players[0].engagement;
        (e.round_id, e.start, e.last_contact, e.at) = (Some(2), Some(48), Some(48), 47);
        t.observe(Some(1), &s);
        let r = t.record().unwrap();
        assert_eq!(r.rounds.len(), 2);
        assert_eq!(r.cumulative.unwrap().score, 80.);
        assert_eq!(r.rounds[0].mark.unwrap().score, 0.);
        assert!(r.interrupted && r.rounds[1].mark.is_none());
        t.observe(Some(2), &s);
        assert!(t.record().is_none());
    }
}
