//! Local, derived observations only. No change to battle logs, packs or predictions.
use super::*;
use crate::review::Frame;
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub at: i32,
    pub score: f64,
    pub checked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub id: u32,
    pub start: i32,
    pub last: i32,
    pub mark: Option<Mark>,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub cumulative: Option<Mark>,
    pub rounds: Vec<Round>,
    pub interrupted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Peak {
    Damage,
    Loss,
    High,
    Low,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub peak: Option<Peak>,
    pub from: i32,
    pub to: i32,
    pub mark: Option<Mark>,
    pub damage: Option<u32>,
    /// Net change in remaining health, including healing. Never call this damage taken.
    pub hp: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub account: i64,
    pub ship: u64,
    pub date: String,
    pub cumulative: Option<Mark>,
    pub rated: usize,
    pub observed: usize,
    pub interrupted: bool,
    pub spans: Vec<Span>,
}

// No names, raw packets or other players' scores on disk. Bind to both teams,
// irrespective of the display's sort. Hashing also keeps user input out of paths.
fn path(logs: &Path, id: &str, owner: i64, mut seats: Vec<(i64, u64)>) -> Option<PathBuf> {
    if !is_id(id)
        || !crate::own::dir(logs)
        || !crate::own::under(logs, &logs.join("engagement-v1"))
        || seats.len() != 24
        || !seats[..12].iter().any(|s| s.0 == owner)
        || seats
            .iter()
            .enumerate()
            .any(|(i, &(a, s))| a <= 0 || s == 0 || seats[..i].iter().any(|p| p.0 == a))
    {
        return None;
    }
    seats[..12].sort_unstable();
    seats[12..].sort_unstable();
    let key = serde_json::to_vec(&(id, owner, seats)).ok()?;
    Some(
        logs.join("engagement-v1")
            .join(format!("{:x}.json", Sha256::digest(key))),
    )
}

impl Record {
    fn valid(&self, end: i32) -> bool {
        let ok = |m: Mark| (0..=end).contains(&m.at) && (0.0..=100.).contains(&m.score);
        self.cumulative.is_none_or(ok)
            && self.rounds.len() <= 1200
            && self.rounds.iter().all(|r| {
                r.id > 0
                    && (0..=r.last).contains(&r.start)
                    && r.last <= end
                    && r.mark
                        .is_none_or(|m| ok(m) && m.at >= r.start && m.at <= r.last + 20)
            })
            && self
                .rounds
                .windows(2)
                .all(|w| w[0].id < w[1].id && w[0].last < w[1].start)
    }
    pub fn save(&self, logs: &Path, id: &str, owner: i64, seats: Vec<(i64, u64)>) -> Option<()> {
        if !self.valid(1199) || self.rounds.is_empty() && self.cumulative.is_none() {
            return None;
        }
        let file = path(logs, id, owner, seats)?;
        crate::own::create_plain_dir_all(file.parent()?).ok()?;
        if !crate::own::absent(&file) && !crate::own::file(&file) {
            return None;
        }
        crate::cache::replace(&file, serde_json::to_vec(self).ok()?).ok()
    }
}

fn load(logs: &Path, id: &str, b: &Value, owner: i64, end: i32) -> Option<Record> {
    let mut seats = Vec::new();
    for side in ["allies", "enemies"] {
        let team = b[side]["players"].as_array().filter(|a| a.len() == 12)?;
        for p in team {
            seats.push((
                p["account_id"].as_str()?.parse().ok()?,
                p["ship"]["id"].as_str()?.parse().ok()?,
            ));
        }
    }
    let file = path(logs, id, owner, seats)?;
    if !crate::own::file(&file) {
        return None;
    }
    let file = std::fs::File::open(file).ok()?;
    if file.metadata().ok()?.len() > 256 * 1024 {
        return None;
    }
    let record: Record = serde_json::from_reader(file).ok()?;
    record.valid(end).then_some(record)
}

#[derive(Clone, Copy)]
struct Point {
    t: i32,
    damage: Option<u32>,
    hp: Option<f64>,
}

fn span(a: Point, b: Point, mark: Option<Mark>) -> Span {
    Span {
        peak: None,
        from: a.t,
        to: b.t,
        mark,
        damage: a.damage.zip(b.damage).and_then(|(l, r)| r.checked_sub(l)),
        hp: a.hp.zip(b.hp).map(|(l, r)| ((r - l) * 100.).round() as i32),
    }
}

pub(super) fn summarize(logs: &Path, id: &str, b: &Value, frames: &[Frame]) -> Option<Summary> {
    if b["mode"] != "pvp" {
        return None;
    }
    let mut selves = ["allies", "enemies"]
        .into_iter()
        .flat_map(|side| b[side]["players"].as_array().into_iter().flatten())
        .filter(|p| p["is_self"] == true);
    let me = selves.next()?;
    let owner = super::battle_owner(b).0?;
    if selves.next().is_some() {
        return None;
    }
    let ship = me["ship"]["id"]
        .as_str()?
        .parse::<u64>()
        .ok()
        .filter(|v| *v > 0)?;
    let date = b["date_time"].as_str()?.to_string();
    let (settled, live) = frames.split_last()?;
    if !settled.settled || live.iter().any(|f| f.settled) {
        return None;
    }
    let mut points: Vec<Point> = Vec::new();
    for f in live {
        let Some(t) = f.sec.filter(|v| (0.0..1200.).contains(v)).map(|v| v as i32) else {
            continue;
        };
        if points.last().is_some_and(|p| p.t > t) {
            return None;
        }
        let mut rows = f.players.iter().filter(|p| p.account == Some(owner));
        let row = rows.next();
        if rows.next().is_some() {
            return None;
        }
        let damage = row
            .filter(|r| r.exact)
            .and_then(|p| p.damage)
            .filter(|d| (0.0..=f64::from(u32::MAX)).contains(d))
            .map(|v| v.round() as u32);
        let hp = f
            .ship_weights
            .iter()
            .find(|r| r.account == Some(owner))
            .map(|r| r.hp)
            .filter(|v| (0.0..=1.).contains(v));
        let point = Point { t, damage, hp };
        if let Some(last) = points.last_mut().filter(|p| p.t == t) {
            *last = point;
        } else {
            points.push(point);
        }
    }
    let end = points.last()?.t;
    let record = load(logs, id, b, owner, end).unwrap_or_default();
    let mut out = Summary {
        account: owner,
        ship,
        date,
        cumulative: record.cumulative,
        rated: record.rounds.iter().filter(|r| r.mark.is_some()).count(),
        observed: record.rounds.len(),
        interrupted: record.interrupted || points.windows(2).any(|p| p[1].t - p[0].t > 10),
        spans: vec![],
    };
    let mut spans = vec![];
    for r in &record.rounds {
        // Use the previous second as baseline. No interpolation over a break or from settlement.
        let a = points.partition_point(|p| p.t < r.start);
        let z = points.partition_point(|p| p.t <= r.last);
        let window = &points[a.saturating_sub(1)..z];
        let mut s = Span {
            peak: None,
            from: r.start,
            to: r.last,
            damage: None,
            hp: None,
            mark: r.mark,
        };
        if let [first, .., last] = window {
            if first.t == r.start - 1
                && last.t == r.last
                && window.windows(2).all(|p| {
                    p[1].t - p[0].t <= 10
                        && !matches!((p[0].damage,p[1].damage),(Some(x),Some(y)) if x>y)
                })
            {
                s = span(*first, *last, r.mark);
                s.from = r.start;
            }
        }
        if s.mark.is_some() || s.damage.is_some_and(|d| d > 0) || s.hp.is_some_and(|v| v < 0) {
            spans.push(s);
        }
    }
    if record.rounds.is_empty() {
        // Old log: compare only contiguous, observed intervals, never infer round boundaries.
        let mut a = points[0];
        for pair in points.windows(2) {
            let [l, r] = [pair[0], pair[1]];
            if r.t - l.t > 10 || l.damage.is_none() || r.damage.is_none() || r.damage < l.damage {
                a = r;
                continue;
            }
            if r.t - a.t >= 60 || r.t == end {
                let s = span(a, r, None);
                if s.damage.is_some_and(|d| d > 0) || s.hp.is_some_and(|v| v < 0) {
                    spans.push(s);
                }
                a = r;
            }
        }
    }
    // Show where output was concentrated and where most HP was lost.
    // When the log lacks counters use the extremes of the independent round scores.
    let high = spans
        .iter()
        .filter(|s| s.damage.is_some_and(|d| d > 0))
        .max_by_key(|s| s.damage)
        .or_else(|| {
            spans
                .iter()
                .filter(|s| s.mark.is_some())
                .max_by(|a, b| a.mark.unwrap().score.total_cmp(&b.mark.unwrap().score))
        });
    if let Some(s) = high {
        out.spans.push(s.clone());
    }
    let other = spans.iter().filter(|s| Some(*s) != high);
    let low = other
        .clone()
        .filter(|s| s.hp.is_some_and(|v| v < 0))
        .min_by_key(|s| s.hp)
        .or_else(|| {
            other
                .filter(|s| s.mark.is_some())
                .min_by(|a, b| a.mark.unwrap().score.total_cmp(&b.mark.unwrap().score))
        })
        .or_else(|| {
            spans
                .iter()
                .filter(|s| Some(*s) != high)
                .max_by_key(|s| s.damage)
        });
    if let Some(s) = low {
        out.spans.push(s.clone());
    }
    for s in &mut out.spans {
        let greater = |value: Option<i64>, get: fn(&Span) -> Option<i64>| {
            value.is_some_and(|v| {
                spans.iter().filter_map(get).all(|x| x <= v)
                    && spans.iter().filter_map(get).any(|x| x < v)
            })
        };
        let damage = |s: &Span| s.damage.map(i64::from);
        let lost = |s: &Span| s.hp.map(|v| -i64::from(v));
        let score = |s: &Span| s.mark.map(|m| (10. * m.score).round() as i64);
        let low = |s: &Span| s.mark.map(|m| -(10. * m.score).round() as i64);
        s.peak = if greater(damage(s), damage) {
            Some(Peak::Damage)
        } else if s.hp.is_some_and(|v| v < 0) && greater(lost(s), lost) {
            Some(Peak::Loss)
        } else if greater(score(s), score) {
            Some(Peak::High)
        } else if greater(low(s), low) {
            Some(Peak::Low)
        } else {
            None
        };
    }
    (out.cumulative.is_some() || !out.spans.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::{Afloat, Seen};
    const ID: &str = "20261231_130000";
    fn synthetic() -> (Value, Vec<Frame>) {
        let players = |first: i64| {
            (first..first+12).map(|i|json!({"is_self":i==1,"account_id":i.to_string(),"ship":{"id":(100+i).to_string()}})).collect::<Vec<_>>()
        };
        let b = json!({"mode":"pvp","date_time":"31.12.2026 13:00:00","allies":{"players":players(1)},"enemies":{"players":players(13)}});
        let mut f = (0..=120)
            .map(|t| Frame {
                sec: Some(t.into()),
                players: vec![Seen {
                    account: Some(1),
                    damage: Some(if t < 30 {
                        0.
                    } else if t < 95 {
                        40000.
                    } else {
                        40500.
                    }),
                    exact: true,
                    ..Default::default()
                }],
                ship_weights: vec![Afloat {
                    account: Some(1),
                    hp: if t < 95 { 1. } else { 0.35 },
                }],
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let mut end = f[120].clone();
        end.players[0].damage = Some(200000.);
        end.settled = true;
        f.push(end);
        (b, f)
    }
    #[test]
    fn feedback_old_log_requires_real_intervals_and_excludes_settlement() {
        let (b, mut frames) = synthetic();
        let logs = Path::new("missing-test-log");
        let read = |f: &[Frame]| summarize(logs, ID, &b, f);
        assert!(read(&frames[..121]).is_none());
        let r = read(&frames).unwrap();
        assert_eq!(r.observed, 0);
        assert_eq!(r.cumulative, None);
        assert_eq!((r.spans[0].damage, r.spans[1].hp), (Some(40000), Some(-65)));
        assert_eq!(r.spans[1].damage, Some(500));
        frames.drain(20..90);
        let r = read(&frames).unwrap();
        assert!(r.interrupted);
        assert_eq!(r.spans[0].damage, Some(500));
        frames.swap(1, 2);
        assert!(read(&frames).is_none());
        assert!(read(&frames[frames.len() - 1..]).is_none());
    }

    #[test]
    fn feedback_saved_rounds_remain_distinct_from_cumulative_and_are_bound_to_roster() {
        let (mut b, frames) = synthetic();
        let dir = std::env::temp_dir().join(format!(
            "radar-fire-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let mark = |at, score| {
            Some(Mark {
                at,
                score,
                checked: true,
            })
        };
        let mut rec = Record {
            cumulative: mark(120, 81.),
            interrupted: false,
            rounds: vec![
                Round {
                    id: 1,
                    start: 25,
                    last: 35,
                    mark: mark(35, 90.),
                },
                Round {
                    id: 2,
                    start: 91,
                    last: 97,
                    mark: mark(95, 10.),
                },
            ],
        };
        let seats = || (1..=24).map(|a| (a, 100 + a as u64)).collect();
        rec.save(&dir, ID, 1, seats()).unwrap();
        b["allies"]["players"].as_array_mut().unwrap().swap(0, 4);
        let read = |b: &Value| summarize(&dir, ID, b, &frames).unwrap();
        let r = read(&b);
        assert_eq!(r, read(&b));
        assert_eq!((r.observed, r.rated), (2, 2));
        assert_eq!(r.cumulative.unwrap().score, 81.);
        assert_eq!((r.spans[0].from, r.spans[0].to), (25, 35));
        assert_eq!(r.spans[0].damage, Some(40000));
        assert_eq!(r.spans[1].mark.unwrap().score, 10.);
        assert_eq!(r.spans[0].peak, Some(Peak::Damage));
        assert_eq!(r.spans[1].peak, Some(Peak::Loss));
        assert_eq!(r.spans[1].hp, Some(-65));
        rec.cumulative = mark(119, 72.);
        rec.save(&dir, ID, 1, seats()).unwrap();
        assert_eq!(read(&b).cumulative.unwrap().score, 72.);
        b["enemies"]["players"][0]["ship"]["id"] = json!("1234");
        assert_eq!(read(&b).cumulative, None);
        b["allies"]["players"][0]["is_self"] = json!(true);
        assert!(summarize(&dir, ID, &b, &frames).is_none());
        crate::own::remove_dir_all(&dir).unwrap();
    }
}
