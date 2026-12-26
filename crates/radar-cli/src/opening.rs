//! puts the same countdown to them again and again, each time with the players of some ship classes changed over to the
//! other side, seat for seat: only how good they are moves, the ships stay. What the chance moves by, halved, is that
//! class's part, averaged over every order of changing them (Shapley). What does not turn round with the players is the
//! rest: ships, tiers, divisions, the map. The parts and the rest add up to the chance exactly.
use crate::joint::Lead;
use radar_core::live::{decoder::Decoder, divisions, model::frame_players};
use radar_core::plan_a::Mode;
use radar_model_sys::{feed_op, Feed, FrameIn, FrameOut, PlanView, SeatPlayer};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Points of win chance for our side, from even odds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Opening {
    /// The chance the parts make up: 0.5 and their sum in hundredths.
    pub p: f64,
    /// (ship class, points) of every class both sides have.
    pub classes: Vec<(String, f64)>,
    pub rest: f64,
    /// `p` is Refresh31_s's: the window shows it until the first live number.
    pub joint: bool,
    /// What 个人修正 adds to it, in points (`Overlay::joint`).
    #[serde(default)]
    pub personal: f64,
}

pub(crate) struct Ask {
    pub mode: Mode,
    pub view: PlanView,
    pub lead: Option<Lead>,
}

/// The parts of one battle, worked out on a thread of their own, one at a time, again whenever its inputs change.
#[derive(Default)]
pub(crate) struct Job {
    /// The roster in the countdown.
    frame: Option<FrameIn>,
    asked: Option<Key>,
    running: Option<Receiver<Option<Opening>>>,
    pub done: Option<Opening>,
}

/// (Refresh31_s reads this battle, input revisions, players in divisions, the battle runs: the number still moves a
/// little through the countdown)
type Key = (bool, usize, usize, bool);

/// The page shows the parts until then.
const UNTIL_S: i64 = 120;

impl Job {
    /// After every frame.
    pub fn step(&mut self, live: &Value, dec: &Decoder, key: Key, ask: impl FnOnce() -> Ask) {
        if live["stage"] == 1 && live["own"].is_object() {
            self.frame = Some(FrameIn { stage: Some(1), my_team: dec.me().and_then(|p| p.team), me: dec.me().map(|p| p.id), group: dec.group(), players: frame_players(dec), ..Default::default() });
        }
        self.advance(live["sec"].as_i64(), key, |frame| {
            let ask = ask();
            move || work_out(ask, frame)
        });
    }

    /// Stays for the answer that is being worked out: a replay is not to run ahead of it.
    pub fn wait(&mut self) {
        if let Some(rx) = self.running.take() {
            self.done = rx.recv().ok().flatten();
        }
    }

    fn advance<W: FnOnce() -> Option<Opening> + Send + 'static>(&mut self, sec: Option<i64>, key: Key, work: impl FnOnce(FrameIn) -> W) {
        match self.running.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return,
            Some(done) => (self.running, self.done) = (None, done.ok().flatten()),
            None => {}
        }
        if self.asked == Some(key) || sec.is_some_and(|s| s >= UNTIL_S) {
            return;
        }
        let Some(frame) = self.frame.clone() else { return };
        self.asked = Some(key);
        let (tx, rx) = channel();
        let work = work(frame);
        std::thread::spawn(move || tx.send(work()));
        self.running = Some(rx);
    }
}

fn logit(p: f64) -> f64 {
    let p = p.clamp(1e-6, 1.0 - 1e-6);
    (p / (1.0 - p)).ln()
}

/// Each of `n` parts' share of `v`, the value of every set of them (bit i = part i is in): they add up to
/// `v[all] - v[none]`.
fn shares(n: usize, v: &[f64]) -> Vec<f64> {
    let fact: Vec<f64> = (0..=n).scan(1.0, |f, i| { *f *= i.max(1) as f64; Some(*f) }).collect();
    let share = |i: usize| {
        (0..1usize << n)
            .filter(|s| s >> i & 1 == 0)
            .map(|s| {
                let k = s.count_ones() as usize;
                fact[k] * fact[n - k - 1] / fact[n] * (v[s | 1 << i] - v[s])
            })
            .sum()
    };
    (0..n).map(share).collect()
}

/// The player `from` in the seat and the ship of `to`.
fn seated(to: &SeatPlayer, from: &SeatPlayer) -> SeatPlayer {
    SeatPlayer {
        ally: to.ally,
        name: to.name.clone(),
        account_id: to.account_id.clone(),
        is_self: to.is_self,
        ship_id: to.ship_id.clone(),
        tier: to.tier,
        kind: to.kind.clone(),
        ship_str: to.ship_str,
        shiptool: to.shiptool,
        spec: to.spec.clone(),
        ..from.clone()
    }
}

/// The seats that change over, class by class: the sides' ships of a class in the order of their tiers, one for one.
/// What one side has more of stays where it is.
fn pairs(view: &PlanView) -> Vec<(String, Vec<(usize, usize)>)> {
    let mut sides: BTreeMap<String, [Vec<usize>; 2]> = BTreeMap::new();
    for (i, p) in view.players.iter().enumerate() {
        sides.entry(p.kind.clone()).or_default()[usize::from(!p.ally)].push(i);
    }
    for side in sides.values_mut().flatten() {
        side.sort_by_key(|i| std::cmp::Reverse(view.players[*i].tier));
    }
    sides.into_iter().map(|(k, [a, e])| (k, a.into_iter().zip(e).collect::<Vec<_>>())).filter(|(_, p)| !p.is_empty()).collect()
}

fn chance(feed: &mut Feed, ask: &Ask, frame: &FrameIn, changed: &[(usize, usize)]) -> Option<f64> {
    let mut view = ask.view.clone();
    let mut partner: HashMap<i64, i64> = HashMap::new();
    let account = |i: usize| ask.view.players[i].account_id.as_deref().and_then(|a| a.parse::<i64>().ok());
    for &(a, e) in changed {
        let (x, y) = (&ask.view.players[a], &ask.view.players[e]);
        (view.players[a], view.players[e]) = (seated(x, y), seated(y, x));
        if let (Some(x), Some(y)) = (account(a), account(e)) {
            partner.extend([(x, y), (y, x)]);
        }
    }
    for (a, _) in &mut view.session {
        *a = partner.get(a).copied().unwrap_or(*a);
    }
    feed.call::<_, ()>(feed_op::PLAN_VIEW, &view)?;
    let out: FrameOut = feed.call(feed_op::FRAME, frame)?;
    let own = out.own?;
    let p = match &ask.lead {
        None => own.with,
        // the old model's numbers are among the inputs of the new one: they change over too
        Some(lead) => lead.again(&partner, &own, &divisions::read(&out.pulls, &divisions::rates(&view.players)).1)?,
    };
    Some(logit(p)).filter(|z| z.is_finite())
}

fn work_out(mut ask: Ask, frame: FrameIn) -> Option<Opening> {
    split(&ask, &frame).or_else(|| {
        ask.lead.take()?;
        split(&ask, &frame)
    })
}

fn split(ask: &Ask, frame: &FrameIn) -> Option<Opening> {
    let mut feed = Feed::new()?;
    feed.call::<_, bool>(feed_op::PLAN, &(ask.mode.index(), false)).filter(|ok| *ok)?;
    let pairs = pairs(&ask.view);
    // bit i: class i sits where it does
    let v: Vec<f64> = (0..1usize << pairs.len())
        .map(|s| {
            let changed: Vec<_> = pairs.iter().enumerate().filter(|(i, _)| s >> i & 1 == 0).flat_map(|(_, p)| p.1.iter().copied()).collect();
            chance(&mut feed, ask, frame, &changed)
        })
        .collect::<Option<_>>()?;
    Some(Opening { joint: ask.lead.is_some(), ..points(pairs.into_iter().map(|p| p.0).collect(), &v) })
}

fn points(classes: Vec<String>, v: &[f64]) -> Opening {
    let total = v[v.len() - 1];
    let p = 1.0 / (1.0 + (-total).exp());
    let k = if total.abs() > 1e-6 { (p - 0.5) * 100.0 / total } else { 25.0 };
    let parts: Vec<f64> = shares(classes.len(), v).into_iter().map(|z| z / 2.0 * k).collect();
    Opening { p, rest: total * k - parts.iter().sum::<f64>(), classes: classes.into_iter().zip(parts).collect(), joint: false, personal: 0.0 }
}

/// The keys of a seat and of a player's record that are the seat's and not the player's.
pub(crate) const SEAT_KEYS: [&str; 7] = ["ally", "account_id", "is_self", "ship_id", "tier", "kind", "ship_str"];
pub(crate) const RECORD_KEYS: [&str; 3] = ["account_id", "ship_id", "relation"];

/// `rows` ((place, row) by place) with the players of `partner` in each other's places.
pub(crate) fn exchanged(rows: &BTreeMap<u64, Value>, partner: &HashMap<i64, i64>, keep: &[&str]) -> Vec<Value> {
    let account = |v: &Value| v["account_id"].as_i64().or_else(|| v["account_id"].as_str()?.parse().ok());
    let by: HashMap<i64, &Value> = rows.values().filter_map(|v| Some((account(v)?, v))).collect();
    rows.iter()
        .map(|(i, row)| {
            let other = account(row).and_then(|a| partner.get(&a)).and_then(|a| by.get(a));
            let row = other.map_or_else(|| row.clone(), |o| {
                let mut new = (*o).clone();
                for k in keep {
                    new[*k] = row[*k].clone();
                }
                new
            });
            serde_json::json!([i, row])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn done(p: f64) -> Opening {
        Opening { p, classes: Vec::new(), rest: 0.0, joint: false, personal: 0.0 }
    }

    #[test]
    fn the_parts_and_the_rest_add_up_to_the_chance() {
        // battleships +2, destroyers −1 whichever way round, 0.3 that stays, and 0.2 only while both sit where they do
        let v = |bb: f64, dd: f64| bb * 2.0 - dd + 0.3 + if (bb, dd) == (1.0, 1.0) { 0.2 } else { 0.0 };
        let o = points(vec!["Battleship".into(), "Destroyer".into()], &[v(-1.0, -1.0), v(1.0, -1.0), v(-1.0, 1.0), v(1.0, 1.0)]);
        assert!((o.p - 1.0 / (1.0 + (-1.5f64).exp())).abs() < 1e-12);
        assert!((o.classes.iter().map(|c| c.1).sum::<f64>() + o.rest - (o.p - 0.5) * 100.0).abs() < 1e-9);
        let k = (o.p - 0.5) * 100.0 / 1.5;
        assert!((o.classes[0].1 - 2.05 * k).abs() < 1e-9 && (o.classes[1].1 + 0.95 * k).abs() < 1e-9 && (o.rest - 0.4 * k).abs() < 1e-9, "{o:?}");
        // even odds out of two sides that cancel: still points, not a division by zero
        let o = points(vec!["Cruiser".into()], &[-1.0, 0.0]);
        assert_eq!((o.p, o.classes[0].1, o.rest), (0.5, 12.5, -12.5));
    }

    #[test]
    fn players_change_places_and_leave_the_ships() {
        let row = |a: i64, ship: i64, score: i64, ally: bool| json!({"account_id": a.to_string(), "ship_id": ship, "score": score, "ally": ally});
        let rows = BTreeMap::from([(0, row(1, 11, 900, true)), (1, row(2, 22, 1500, false)), (2, row(3, 33, 700, false))]);
        let got = exchanged(&rows, &HashMap::from([(1, 2), (2, 1)]), &SEAT_KEYS);
        for (i, a, ship, score, ally) in [(0, 1, 11, 1500, true), (1, 2, 22, 900, false), (2, 3, 33, 700, false)] {
            let r = &got[i][1];
            assert_eq!((&r["account_id"], &r["ship_id"], &r["score"], &r["ally"]), (&json!(a.to_string()), &json!(ship), &json!(score), &json!(ally)));
        }
    }

    #[test]
    fn a_job_asks_again_only_for_new_inputs_and_never_after_two_minutes() {
        let mut job = Job::default();
        let wait = |job: &mut Job, sec, key| {
            for _ in 0..500 {
                job.advance(sec, key, |_| || panic!("asked twice"));
                if job.running.is_none() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("no answer");
        };
        job.advance(None, (true, 1, 0, false), |_| || Some(done(0.1)));
        assert!(job.running.is_none(), "nothing to go by before the countdown");
        job.frame = Some(FrameIn::default());
        job.advance(None, (true, 1, 0, false), |_| || Some(done(0.6)));
        wait(&mut job, None, (true, 1, 0, false));
        assert_eq!(job.done, Some(done(0.6)));
        // a late record in the first two minutes
        job.advance(Some(30), (true, 2, 0, false), |_| || Some(done(0.7)));
        assert_eq!(job.done, Some(done(0.6)), "the old parts stay until the new ones are in");
        wait(&mut job, Some(31), (true, 2, 0, false));
        assert_eq!(job.done, Some(done(0.7)));
        job.advance(Some(120), (true, 3, 0, false), |_| || Some(done(0.8)));
        assert!(job.running.is_none());
    }

    /// RADAR_TRY_DATA: a copy of the data folder, for the kept player stats and the definitions.
    #[test]
    #[ignore = "real replays: the parts of the opening chance beside the number Refresh31_s gives itself"]
    fn real_battles_come_apart() {
        use radar_core::{arena, battle, expected, fetch, game::Region, live, plan_a, ships::Catalog};
        use std::path::PathBuf;
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(async { crate::preload::start().await.unwrap() }));
        let data = PathBuf::from(std::env::var("RADAR_TRY_DATA").unwrap());
        let models = [data.join("model").join("export"), data.join("model")].into_iter().find(|p| p.join("defs").exists()).unwrap();
        let expected_file = data.join("expected.json");
        let expected = expected::cached(&expected_file).unwrap_or_default();
        let cached = radar_core::cache::PlayerCache::load(Some(data.join("players.json")));
        let mut files: Vec<PathBuf> = std::fs::read_dir(r"D:\World_of_Warships\replays").unwrap().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "wowsreplay")).collect();
        files.sort();
        // RADAR_JOINT_ONLY: just the replays with this in their names
        if let Ok(only) = std::env::var("RADAR_JOINT_ONLY") {
            files.retain(|p| p.to_string_lossy().contains(&only));
        }
        let (mut seen, mut widest) = (0, 0f64);
        for file in files.iter().rev() {
            let Ok((raw, stream)) = live::replay::read(file) else { continue };
            let Ok(arena) = arena::parse_arena_bytes(&serde_json::to_vec(&raw).unwrap()) else { continue };
            if !matches!(arena.match_group.as_deref(), Some("pvp" | "ranked")) || seen >= 40 { continue }
            let cat = Catalog::load_for(None, false);
            let names: Vec<String> = arena.vehicles.iter().map(|v| v.name.clone()).collect();
            let raws = cached.plan(Region::Asia, &names, fetch::Options::default(), u64::MAX).players;
            let view = battle::build(&arena, Region::Asia, raws.clone(), &cat, &expected);
            let plans = crate::feed::Plans::load(Mode::NoApi).unwrap();
            let Ok(mut feed) = crate::feed::LiveFeed::open(&arena, &view, &models, None, &expected_file, Some((plans, plan_a::seat::Session::default(), None))) else { continue };
            let mut cap = crate::capture::Capture::new(&arena, Region::Asia, "live", None, false, &cat, &expected);
            let seats = serde_json::to_string(&plan_a::seat::plan_view(&view, &Default::default())).unwrap();
            cap.snapshot(&seats, crate::capture::history(&raws, &arena, &cat), view.win.margin, None, 0, "full");
            feed.enable_joint(crate::joint::JointConfig::new(Region::Asia, Some(1_798_000_000), &cap.data["battle_meta"], &arena), &arena);
            let (mut pos, mut from, mut due, mut own, mut settled) = (0, 0, 1.0f32, None, 0);
            while let Some(p) = live::replay::next_packet(&stream, &mut pos) {
                if p.time < due { continue }
                if let Ok(crate::feed::Poll::Line(line)) = feed.push(&stream[from..pos]) {
                    if line["live"]["stage"] == 1 { own = line["live"]["own"]["with"].as_f64().or(own); }
                    feed.advance_joint(&line, &cat, &cap, &view);
                }
                (from, due) = (pos, p.time.floor() + 1.0);
                std::thread::sleep(std::time::Duration::from_millis(20));
                if feed.joint_display().is_some_and(|d| d.display_p.is_some() && d.parts.is_some()) || p.time > 110.0 {
                    settled += 1;
                    if settled > 25 { break }
                }
            }
            let d = feed.joint_display().unwrap();
            let name = file.file_name().unwrap().to_string_lossy()[..15].to_string();
            let Some(o) = &d.parts else { eprintln!("{name} {:?} no parts", arena.match_group); continue };
            seen += 1;
            let first = d.curve.first().map(|c| c.3);
            let on_screen = first.or(own).unwrap();
            assert_eq!(o.joint, first.is_some(), "whose number it is: {name}");
            widest = widest.max((o.p - on_screen).abs());
            assert!((o.classes.iter().map(|c| c.1).sum::<f64>() + o.rest - (o.p - 0.5) * 100.0).abs() < 1e-6);
            eprintln!("{name} {:?} old {own:.3?} parts {:.3} first {first:.3?} {:.1?} rest {:.1}", arena.match_group, o.p, o.classes, o.rest);
        }
        eprintln!("{seen} battles, at most {widest:.3} from the first number on screen");
        assert!(seen > 0);
    }
}
