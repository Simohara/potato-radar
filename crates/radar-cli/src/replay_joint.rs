//! 录像回放 by the joint models: a battle's log and its replay go through the live path's sessions once more
//! are the original model's, as logged. Nothing is written.
use crate::{capture::Capture, damage, feed::Plans, joint, opening};
use radar_core::{arena, battle, fetch::RawPlayer, game::Region, live, live::replay, ships::Catalog};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{mpsc::{sync_channel, Receiver}, Arc},
    time::{Duration, Instant},
};

#[derive(Clone)]
struct LogFrame {
    clock: f64,
    line: Arc<Value>,
    last: bool,
}

// Look ahead by one valid frame. There may be invalid lines or settled snapshots between revisions of a second.
fn log_frames(lines: impl Iterator<Item = Value>) -> impl Iterator<Item = LogFrame> {
    let mut live = lines
        .filter_map(|l| Some((l["clock"].as_f64().filter(|_| l["live"].is_object() && l["live"]["settled"] != true)?, l)))
        .peekable();
    std::iter::from_fn(move || {
        let (clock, line) = live.next()?;
        let last = live.peek().is_none_or(|(_, next)| next["live"]["sec"] != line["live"]["sec"]);
        Some(LogFrame { clock, line: Arc::new(line), last })
    })
}

/// What the window is handed: a snapshot (`JointDisplay`) for each second from the first that says something, the last
/// frame's of that second by its clock, its curve only from where it differs from the snapshot before; the one after the
/// battle, whole; and the swings along the curve. None = the joint models have nothing to say of this battle. `tell`
/// hears how much of the replay is through.
///
/// What does not wait for each other runs side by side: the sinking warning reads the replay on a thread of its own
/// with a runner of its own; 胜率解读, the damage estimate and the parts of the opening forecast answer on theirs. Each
/// answer is put to the second it belongs to when all are through.
pub(crate) fn of_log(data: &Path, models: &Path, plans: Option<Plans>, log: &[u8], header: &Value, stream: &[u8], tell: impl Fn(f64)) -> Option<Value> {
    let mut lines = log.split(|b| *b == b'\n').filter(|l| !l.is_empty()).filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    let head = lines.next()?;
    let arena = arena::parse_arena_bytes(&serde_json::to_vec(header).ok()?).ok()?;
    let region = Region::parse(head["battle"]["region"].as_str()?)?;
    let catalog = Catalog::load_for(Some(data.join("ships-extra.json")), arena.lesta());
    let defs = live::Defs::load_cached(&models.join("defs"), arena.client_version_from_xml.as_deref()?).ok()?;
    let start = arena.date_time.as_deref().and_then(|t| joint::parse_local_battle_time_utc(t, None));
    // the runner takes a view and reads nothing of it
    let view = battle::build(&arena, region, arena.vehicles.iter().map(|v| RawPlayer::new(&v.name)).collect(), &catalog, &Default::default());
    let lane = |lanes: joint::Lanes| {
        let mut head = head.clone();
        let mut capture = Capture::new(&arena, region, "live", None, false, &catalog, &Default::default());
        // a log from before the inputs were kept has nobody's record as of then
        capture.recall(&mut head)?;
        let mut follower = live::Follower::new(live::Decoder::new_shared(defs.clone()));
        follower.decoder.enable_research();
        let mut runner = joint::JointRunner::new(joint::JointConfig::new(region, start, &capture.data["battle_meta"], &arena)).of(&arena);
        runner.lanes = lanes;
        Some((capture, follower, runner, head))
    };
    // the replay up to a frame's clock, which the log keeps as the packet's own f32
    let feed = |follower: &mut live::Follower, pos: &mut usize, clock: f64| {
        let from = *pos;
        loop {
            let at = *pos;
            if replay::next_packet(stream, pos).is_none_or(|p| p.time > clock as f32) {
                *pos = at;
                break;
            }
        }
        follower.feed(&stream[from..*pos]);
    };
    std::thread::scope(|s| {
        // soon as both are through, before the final snapshots are serialized. Dropping either reader wakes send.
        let (to_sink, sink_frames) = sync_channel(32);
        let (to_forecast, forecast_frames) = sync_channel(32);
        s.spawn(move || {
            for frame in log_frames(lines) {
                if to_sink.send(frame.clone()).is_err() || to_forecast.send(frame).is_err() {
                    break;
                }
            }
        });
        // the sinking warning at each second's last frame, and after the battle
        let sinking = s.spawn(|| {
            let (capture, mut follower, mut runner, _) = lane(joint::Lanes::Sinking)?;
            let sink = |r: &joint::JointRunner| (r.display().sink_status, r.display().sink_sec, r.display().sink_rows.clone(), r.display().sink_dual.clone());
            let (mut pos, mut out) = (0, Vec::new());
            for LogFrame { clock, line, last } in sink_frames {
                feed(&mut follower, &mut pos, clock);
                runner.on_time();
                runner.on_frame(&line, &follower.decoder, &catalog, &capture, &view);
                if last {
                    out.push(sink(&runner));
                }
            }
            runner.finish();
            Some((out, sink(&runner)))
        });

        let (capture, mut follower, mut runner, mut head) = lane(joint::Lanes::Forecast)?;
        let mut damage = damage::live::Live::new(arena.match_group.as_deref(), damage::live::strategy_from_env()).filter(|_| !arena.lesta());
        if damage.is_some() {
            follower.decoder.enable_ledger();
        }
        let seats: Option<radar_model_sys::PlanView> = serde_json::from_value(head["seats"].take()).ok();
        let mut parts = opening::Job::default();
        // each with the frame it was asked at
        let mut part_jobs: Vec<(usize, Receiver<Option<opening::Opening>>)> = Vec::new();
        let (mut asked, mut answers): (Option<usize>, Vec<(usize, damage::live::Answer)>) = (None, Vec::new());
        let (quiet_rev, quiet_sink) = (runner.display().rev, runner.display().sink_status);
        // (frame, clock, the battle is over, 胜率解读 speaks, snapshot with the new part of its curve)
        let mut steps: Vec<(usize, f64, bool, bool, joint::JointDisplay)> = Vec::new();
        let (mut curve, mut stories, mut pos) = (Vec::new(), Vec::new(), 0);
        let mut frames = Vec::<live::swings::Frame>::new();
        let mut seconds = Vec::new();
        for (i, LogFrame { clock, line, last }) in forecast_frames.into_iter().enumerate() {
            if let Ok(frame) = serde::Deserialize::deserialize(&line["live"]) {
                frames.push(frame);
            }
            feed(&mut follower, &mut pos, clock);
            tell(pos as f64 / stream.len() as f64);
            runner.on_time();
            // 胜率解读 is not waited for: its stories are read as they come
            runner.explain_replay(!last);
            runner.on_frame(&line, &follower.decoder, &catalog, &capture, &view);
            runner.explain_taken(&mut stories);
            let live = &line["live"];
            if let Some((plans, seats)) = plans.zip(seats.as_ref()) {
                let key = (runner.lead().is_some(), 0, live["divisions"].as_array().map_or(0, Vec::len), live["stage"] == 0);
                parts.step(live, &follower.decoder, key, || opening::Ask { mode: plans.mode, view: seats.clone(), lead: runner.lead().cloned() });
                part_jobs.extend(parts.running.take().map(|rx| (i, rx)));
            }
            if let Some(damage) = &mut damage {
                // one question at a time, or the older one would be passed over
                let step = follower.decoder.running_second().filter(|s| *s > 0).map(|s| s / 5);
                if step.is_some() && step != damage.asked && asked.is_some() {
                    answers.extend(asked.take().zip(damage.wait()));
                }
                damage.tick(&mut follower.decoder, clock, runner.d19());
                if damage.due && asked.is_none() {
                    asked = Some(i);
                }
            }
            if last {
                let now = runner.display();
                let same = now.curve.iter().zip(&curve).take_while(|(a, b)| a == b).count();
                curve.clone_from(&now.curve);
                seconds.push(live["sec"].as_i64().unwrap_or(-1));
                steps.push((i, clock, runner.over(), runner.explains(), joint::JointDisplay { curve: curve[same..].to_vec(), ..now.clone() }));
            }
        }
        // what 胜率解读 still works at; no end of it in 10 s = it is gone, and says nothing of the seconds after its last
        let from = Instant::now();
        while runner.explain_taken(&mut stories) && from.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let gone = (from.elapsed() >= Duration::from_secs(10)).then(|| stories.last().map_or(i32::MIN, |s| s.t));
        if let Some(damage) = &mut damage {
            answers.extend(asked.take().zip(damage.wait()));
        }
        follower.feed(&stream[pos..]);
        let d19 = runner.d19().cloned();
        runner.finish();
        let second = follower.decoder.ended().and_then(|e| e.1).unwrap_or(0) as i32;
        if let Some(answer) = damage.and_then(|d| d.finish(&mut follower.decoder, follower.clock.into(), second, d19.as_ref())) {
            runner.show_damage(answer, true);
        }
        let part_done: Vec<_> = part_jobs.into_iter().map(|(i, rx)| (i, rx.recv().ok().flatten())).collect();
        let (sinks, sink_over) = sinking.join().unwrap_or_else(|e| std::panic::resume_unwind(e))?;

        // every answer to the second it belongs to
        let opened = steps.iter().find_map(|s| s.4.combat.as_ref()?.opening.clone());
        let (mut a, mut p) = (answers.iter().peekable(), part_done.iter().peekable());
        // the battle's second so far: -1 before its first, and it stays when a frame after the end has none
        let (mut rows, mut part, mut sec) = (Vec::new(), None, -1);
        let mut shown = Vec::with_capacity(steps.len());
        for (((i, clock, over, explains, mut snap), sink), second) in steps.into_iter().zip(sinks).zip(seconds) {
            while let Some((_, x)) = a.next_if(|x| x.0 <= i) {
                rows.clone_from(&x.rows);
            }
            while let Some((_, x)) = p.next_if(|x| x.0 <= i) {
                part.clone_from(x);
            }
            snap.damage_live.clone_from(&rows);
            snap.parts.clone_from(&part);
            (snap.sink_status, snap.sink_sec, snap.sink_rows, snap.sink_dual) = sink;
            // the battle's end stops the warning, which by itself does not hear of it
            if over && !matches!(snap.sink_status, "" | "stopped") {
                snap.sink_status = "stopped";
                snap.sink_rows.clear();
                snap.sink_dual = None;
            }
            if let Some(c) = snap.combat.as_mut().filter(|c| c.opening.is_none()) {
                std::sync::Arc::make_mut(c).opening = opened.clone();
            }
            sec = sec.max(second);
            if explains && gone.is_none_or(|t| sec <= t.into()) {
                snap.story = story_at(&stories, sec);
                snap.story_seats = snap.story.as_ref().map(|_| snap.seats.clone());
            }
            let says = snap.rev != quiet_rev || snap.sink_status != quiet_sink || !rows.is_empty() || part.is_some() || snap.story.is_some();
            if says || !shown.is_empty() {
                shown.push((clock, snap));
            }
        }
        let mut over = runner.display().clone();
        (over.sink_status, over.sink_sec, over.sink_rows, over.sink_dual) = sink_over;
        over.parts = part;
        let swings = over.on_show().then(|| {
            let curve: Vec<_> = over.curve.iter().map(|c| (i64::from(c.0), c.3)).collect();
            live::swings::swings_along(&frames, &curve, &over.away)
        });
        (!shown.is_empty()).then(|| json!({ "steps": shown, "over": over, "swings": swings }))
    })
}

/// What 胜率解读 had come to by the end of second `sec`: its stories come in order, one for each second it was asked of.
fn story_at(stories: &[std::sync::Arc<radar_joint::story::Story>], sec: i64) -> Option<std::sync::Arc<radar_joint::story::Story>> {
    stories[..stories.partition_point(|s| i64::from(s.t) <= sec)].last().cloned()
}


