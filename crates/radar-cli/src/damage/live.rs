//! The estimates of the battle being played, asked for beside the feed: it hands over what the stream told and goes on, a
//! thread of its own passes that to the library and asks the newest question only. Dropping the `Live` of a battle ends
//! its thread, so nothing of an old battle can reach the next one.
use radar_core::live::Decoder;
use radar_joint::live_damage::{Battle, Entry, Error, Mode, Strategy};
pub use radar_joint::live_damage::{Ask, Candidates, Row, Source, D19};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Battle seconds between two estimates.
const EVERY: i64 = 5;
/// The clock going back this far is a jump in the recording, not a late packet.
const JUMP: f64 = 5.0;
/// Events handed to the library at once; it takes no more than 65,536.
const AT_ONCE: usize = 8192;
/// How long the end of a battle waits for its last estimate: 0.1 s as a rule, 1.6 s seen on a busy machine.
const LAST_WAIT: Duration = Duration::from_secs(5);

/// The estimate each side's column prefers: the library's choice, unless `RADAR_DAMAGE_ALLIES` / `RADAR_DAMAGE_ENEMIES` =
/// decided_guarded, pvp_final or d19 put another first.
pub fn strategy_from_env() -> Strategy {
    let pick = |name: &str, usual| match std::env::var(name).as_deref() {
        Ok("decided_guarded") => Source::DecidedGuarded,
        Ok("pvp_final") => Source::PvpFinal,
        Ok("d19") => Source::D19,
        _ => usual,
    };
    let usual = Strategy::default();
    Strategy { allies: pick("RADAR_DAMAGE_ALLIES", usual.allies), enemies: pick("RADAR_DAMAGE_ENEMIES", usual.enemies) }
}

/// Without rows (the library failed) it takes the numbers before it off the screen.
#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub second: i32,
    pub rows: Vec<Row>,
    pub candidates: Vec<Candidates>,
    /// What the work took, and the questions it passed over for this one.
    pub took: Duration,
    pub passed_over: u64,
    /// The answer to the last question of a battle.
    pub last: bool,
    pub failed: Option<&'static str>,
}

fn why(e: Error) -> &'static str {
    match e {
        Error::Library => "library",
        Error::Invalid => "library_invalid",
        Error::Order => "library_order",
        Error::Limit => "library_limit",
    }
}

struct Batch {
    events: Vec<Entry>,
    /// The user's ship and the clock of battle second 0, once the stream has told both.
    from: Option<(i64, f64)>,
    ask: Option<Ask>,
}

pub struct Live {
    to: Option<Sender<Batch>>,
    from: Receiver<Answer>,
    /// The step of `EVERY` last asked for.
    pub(crate) asked: Option<i64>,
    /// The last question will be answered: the library knew the user's ship and the clock by then.
    pub(crate) due: bool,
    /// Clock of the last frame of the running battle.
    ran: f64,
    #[cfg(test)]
    pending_sync: usize,
    #[cfg(test)]
    from_seen: bool,
    #[cfg(test)]
    asks_sent: u64,
}

impl Live {
    /// `mode` as the arena file has it: random battles and operations have an estimate, no other mode.
    pub fn new(mode: Option<&str>, strategy: Strategy) -> Option<Self> {
        let mode = match mode? {
            "pvp" => Mode::Random,
            "pve" => Mode::Operations,
            _ => return None,
        };
        let ((to, batches), (answers, from)) = (channel(), channel());
        std::thread::Builder::new().name("damage".into()).spawn(move || work(mode, strategy, batches, answers)).ok()?;
        Some(Self {
            to: Some(to),
            from,
            asked: None,
            due: false,
            ran: 0.0,
            #[cfg(test)]
            pending_sync: 0,
            #[cfg(test)]
            from_seen: false,
            #[cfg(test)]
            asks_sent: 0,
        })
    }

    /// Hands over what the decoder has kept since the last time, and asks anew when it is time.
    pub fn tick(&mut self, dec: &mut Decoder, clock: f64, d19: Option<&D19>) {
        let second = dec.running_second();
        if second.is_some() {
            self.ran = clock;
        }
        let step = second.filter(|s| *s > 0).map(|s| s / EVERY);
        let ask = (step.is_some() && step != self.asked).then(|| {
            self.asked = step;
            Ask { clock, second: second.unwrap_or(0) as i32, d19: d19.cloned(), last: false }
        });
        self.send(dec, ask);
    }

    fn send(&mut self, dec: &mut Decoder, ask: Option<Ask>) {
        let Some(tap) = dec.ledger() else { return };
        let batch = Batch { events: tap.take(), from: tap.me.zip(tap.start), ask };
        #[cfg(test)]
        {
            crate::joint::perf_tap::record_damage_batch(&batch.events, batch.from, &batch.ask);
            self.from_seen |= batch.from.is_some();
            if batch.ask.is_some() && self.from_seen {
                self.pending_sync += 1;
                self.asks_sent += 1;
            }
        }
        self.due |= batch.ask.is_some() && batch.from.is_some();
        if self.to.as_ref().is_some_and(|to| to.send(batch).is_err()) {
            self.to = None; // no library, or it failed for good
        }
    }

    /// The newest estimates since the last time.
    pub fn latest(&mut self) -> Option<Answer> {
        let mut last = None;
        for a in self.from.try_iter() {
            #[cfg(test)]
            {
                self.pending_sync = self.pending_sync.saturating_sub(1);
            }
            last = Some(a);
        }
        last
    }

    /// The answer to the question just asked, if one was: a replay is not to run ahead of it.
    pub fn wait(&mut self) -> Option<Answer> {
        std::mem::take(&mut self.due).then(|| self.from.recv_timeout(LAST_WAIT).ok()).flatten()
    }

    #[cfg(test)]
    pub(crate) fn wait_sync(&mut self) -> Option<Answer> {
        let mut last = self.latest();
        while self.pending_sync > 0 {
            if let Ok(a) = self.from.recv_timeout(LAST_WAIT) {
                self.pending_sync = self.pending_sync.saturating_sub(1);
                last = Some(a);
            } else {
                break;
            }
        }
        self.due = false;
        last
    }

    #[cfg(test)]
    pub(crate) fn asks_sent(&self) -> u64 {
        self.asks_sent
    }

    /// D19 is of the last frame of the battle, and the library takes none more than 2 s behind the end: asked as of
    /// that frame, one that came late (a busy machine, a recording played fast) still has its estimates.
    fn last_ask(&self, clock: f64, second: i32, d19: Option<&D19>) -> Ask {
        Ask { clock: d19.map_or(clock, |_| self.ran), second, d19: d19.cloned(), last: true }
    }

    /// The estimates of the whole battle, or none within `LAST_WAIT`.
    pub fn finish(mut self, dec: &mut Decoder, clock: f64, second: i32, d19: Option<&D19>) -> Option<Answer> {
        let ask = self.last_ask(clock, second, d19);
        self.send(dec, Some(ask));
        self.to.take()?;
        let until = Instant::now() + LAST_WAIT;
        loop {
            let answer = self.from.recv_timeout(until.saturating_duration_since(Instant::now())).inspect_err(|e| eprintln!("战后伤害估计没等到: {e}")).ok()?;
            if answer.last {
                return Some(answer);
            }
        }
    }
}

/// Whole packets only: the library takes no packet in two parts.
pub(crate) fn tell(session: &mut Battle, events: &[Entry]) -> Result<(), Error> {
    let mut at = 0;
    while at < events.len() {
        let mut end = (at + AT_ONCE).min(events.len());
        while end < events.len() && events[end].seq == events[end - 1].seq {
            end += 1;
        }
        session.push(&events[at..end])?;
        at = end;
    }
    Ok(())
}

/// The library's session of a battle and everything it was told, for the one after a jump.
struct Told {
    mode: Mode,
    session: Battle,
    events: Vec<Entry>,
    clock: f64,
}

impl Told {
    fn new(mode: Mode) -> Result<Self, Error> {
        Ok(Self { mode, session: Battle::new(mode)?, events: Vec::new(), clock: 0.0 })
    }

    /// A jump back forgets what came after the place jumped to, which will be told again: the library starts anew with
    /// what is left.
    fn hear(&mut self, new: Vec<Entry>) -> Result<(), Error> {
        let (mut fresh, mut jumped) = (self.events.len(), false);
        for e in new {
            if e.t < self.clock - JUMP {
                self.events.retain(|old| old.t <= e.t);
                (self.clock, jumped) = (e.t, true);
            }
            self.clock = self.clock.max(e.t);
            self.events.push(e);
        }
        if jumped {
            (self.session, fresh) = (Battle::new(self.mode)?, 0);
        }
        tell(&mut self.session, &self.events[fresh..])
    }
}

fn work(mode: Mode, strategy: Strategy, batches: Receiver<Batch>, answers: Sender<Answer>) {
    let Ok(mut told) = Told::new(mode) else { return };
    let mut from = None;
    while let Ok(first) = batches.recv() {
        let queue: Vec<Batch> = std::iter::once(first).chain(batches.try_iter()).collect();
        let newest = queue.iter().rposition(|b| b.ask.is_some());
        let (began, mut passed_over) = (Instant::now(), 0);
        for (i, b) in queue.into_iter().enumerate() {
            if let Err(e) = told.hear(b.events) {
                let _ = answers.send(Answer { failed: Some(why(e)), ..Default::default() });
                return;
            }
            from = b.from.or(from);
            let Some(ask) = b.ask else { continue };
            if Some(i) != newest {
                passed_over += 1;
                continue;
            }
            // asked before the batches after it are told: packets of the very same millisecond may be among them
            let Some((me, start)) = from else { continue };
            let mut answer = Answer { second: ask.second, passed_over, last: ask.last, ..Default::default() };
            match told.session.estimate_with(me, start, &ask, strategy) {
                Ok(out) => (answer.rows, answer.candidates) = (out.rows, out.candidates),
                Err(e) => answer.failed = Some(why(e)),
            }
            answer.took = began.elapsed();
            if answers.send(answer).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use radar_joint::live_damage::Event;

    fn at(seq: u64, t: f64, event: Event) -> Entry {
        Entry { seq, t, second: None, stage: None, event }
    }
    fn hit(seq: u64, t: f64, amount: f64) -> Entry {
        at(seq, t, Event::Damage { ship: 11, by: 2, amount })
    }
    fn fight() -> Vec<Entry> {
        let row = |ship, team| at(1, 1.0, Event::Row { ship, team: Some(team), max: Some(50_000.0), kind: None, bot: false, account: Some(ship * 10) });
        vec![row(1, 0), row(2, 0), row(11, 1), at(2, 30.0, Event::Health { ship: 11, hp: 50_000.0 }), hit(3, 40.0, 3_000.0)]
    }
    fn ask(clock: f64) -> Option<Ask> {
        Some(Ask { clock, second: (clock - 20.0) as i32, d19: None, last: false })
    }
    /// The answers to these batches, all waiting when the thread starts. None in a build without the library.
    fn answers(batches: Vec<(Vec<Entry>, Option<Ask>)>) -> Option<Vec<Answer>> {
        Battle::new(Mode::Operations).ok()?;
        let ((to, from), (out, answers)) = (channel(), channel());
        batches.into_iter().for_each(|(events, ask)| to.send(Batch { events, from: Some((1, 20.0)), ask }).unwrap());
        drop(to);
        work(Mode::Operations, Strategy::default(), from, out);
        Some(answers.iter().collect())
    }

    #[test]
    fn what_came_after_a_question_has_no_hand_in_its_answer() {
        let Some(alone) = answers(vec![(fight(), ask(40.0))]) else { return };
        assert!(alone[0].rows.iter().any(|r| r.account == 20 && r.value.is_some()));
        // of the same millisecond, but a packet later
        let more = answers(vec![(fight(), ask(40.0)), (vec![hit(4, 40.0, 9_000.0)], None)]).unwrap();
        assert_eq!((&more[0].rows, &more[0].candidates), (&alone[0].rows, &alone[0].candidates));
        let next = answers(vec![(fight(), ask(40.0)), (vec![hit(4, 40.0, 9_000.0)], ask(41.0))]).unwrap();
        assert_eq!((next.len(), next[0].passed_over, next[0].second), (1, 1, 21), "only the newest question is answered");
        assert_ne!(next[0].candidates, alone[0].candidates);
    }

    #[test]
    fn a_jump_back_forgets_what_came_after() {
        let Some(alone) = answers(vec![(fight(), ask(50.0))]) else { return };
        let mut late = vec![hit(4, 100.0, 9_000.0)];
        let jumped = answers(vec![(fight(), None), (late.clone(), None), (vec![at(5, 41.0, Event::Place { id: 2, at: (0.0, 0.0) })], ask(50.0))]).unwrap();
        assert_eq!((&jumped[0].rows, jumped[0].failed), (&alone[0].rows, None));
        // what the library refuses takes the numbers off the screen and says so
        late.push(hit(3, 100.0, 1.0));
        let refused = answers(vec![(fight(), None), (late, ask(100.0))]).unwrap();
        assert!(refused.len() == 1 && refused[0].rows.is_empty() && refused[0].failed == Some("library_order"));
    }

    #[test]
    fn the_last_question_is_of_the_last_frame_d19_saw() {
        let mut live = Live::new(Some("pvp"), Strategy::default()).unwrap();
        live.ran = 688.0;
        let d19 = D19 { clock: 688.0, points: vec![(20, 5_000)] };
        assert_eq!(live.last_ask(706.2, 659, Some(&d19)).clock, 688.0);
        assert_eq!(live.last_ask(706.2, 659, None).clock, 706.2, "without D19 nothing is left out");
    }

    #[test]
    fn only_random_battles_and_operations_have_one() {
        for mode in [None, Some("ranked"), Some("clan"), Some("brawl")] {
            assert!(Live::new(mode, Strategy::default()).is_none(), "{mode:?}");
        }
    }
}
