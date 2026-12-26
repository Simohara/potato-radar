//! Real recordings through the live path, looked at in given battle seconds: what is on show for everybody and where it
//! comes from, the other candidates, what the stream had told by then, and that nothing later has a hand in it.
//! `RADAR_DAMAGE_REPLAYS` = recordings, `;` between; `RADAR_DAMAGE_OUT` = the file for the result, one JSON object per
//! moment, seats numbered and nobody named. Without D19: `RADAR_DAMAGE_NO_D19=1`.
use super::*;
use crate::damage::live::{tell, Ask};
use radar_core::live::{replay, Decoder, Defs};
use radar_core::{expected, fetch, game::Region, ships::Catalog};
use radar_joint::live_damage::{Battle, Entry, Event, Mode};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};

const SECONDS: [i64; 10] = [60, 120, 180, 300, 450, 480, 600, 720, 900, 1080];

/// All a decoder is told by these bytes: the events, the user's ship and the clock of battle second 0, what it missed.
fn told(defs: &Defs2, stream: &[u8]) -> (Vec<Entry>, Option<(i64, f64)>, Value) {
    let mut d = Decoder::new_shared(defs.clone());
    d.enable_ledger();
    let mut pos = 0;
    while let Some(p) = replay::next_packet(stream, &mut pos) {
        d.clock = p.time as f64;
        let _ = d.packet(p.kind, p.data);
    }
    let tap = d.ledger().unwrap();
    let from = tap.me.zip(tap.start);
    let missing = json!(tap.missing);
    (tap.take(), from, missing)
}
type Defs2 = std::sync::Arc<Defs>;

fn counts(events: &[Entry]) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for e in events {
        let name = format!("{:?}", e.event);
        *out.entry(name.split([' ', '{', '(']).next().unwrap().to_string()).or_default() += 1;
    }
    out
}

fn over(e: &Entry) -> bool {
    matches!(e.event, Event::Over | Event::Stage { stage: Some(3), .. })
}

fn prefix(all: &[Entry], clock: f64) -> &[Entry] {
    &all[..all.iter().position(|e| e.t > clock || over(e)).unwrap_or(all.len())]
}

#[test]
#[ignore = "real recordings: RADAR_DAMAGE_REPLAYS"]
fn live_damage_at_checkpoints() {
    let files = std::env::var("RADAR_DAMAGE_REPLAYS").expect("RADAR_DAMAGE_REPLAYS");
    let mut out = std::fs::File::create(std::env::var("RADAR_DAMAGE_OUT").expect("RADAR_DAMAGE_OUT")).unwrap();
    let no_d19 = std::env::var_os("RADAR_DAMAGE_NO_D19").is_some();
    assert!(radar_joint::warm_up());
    let data = radar_core::data::dir();
    let models = data.join("model").join("export");
    let expected_file = data.join("expected.json");
    let expected = expected::cached(&expected_file).unwrap_or_default();
    let cached = radar_core::cache::PlayerCache::load(Some(data.join("players.json")));
    for (n, file) in files.split(';').enumerate() {
        let (raw, stream) = replay::read(file.as_ref()).unwrap();
        let mut arena = arena::parse_arena_bytes(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let cat = Catalog::load_for(None, false);
        let names: Vec<String> = arena.vehicles.iter().map(|v| v.name.clone()).collect();
        let raws = cached.plan(Region::Asia, &names, fetch::Options::default(), u64::MAX).players;
        let view = battle::build(&arena, Region::Asia, raws.clone(), &cat, &expected);
        let mut feed = LiveFeed::open(&arena, &view, &models, None, &expected_file, None).unwrap();
        let mut cap = crate::capture::Capture::new(&arena, Region::Asia, "live", None, false, &cat, &expected);
        let seats = serde_json::to_string(&seat::plan_view(&view, &Default::default())).unwrap();
        cap.snapshot(&seats, crate::capture::history(&raws, &arena, &cat), view.win.margin, None, 0, "full");
        // the library takes no battle of before it was made
        let start = if no_d19 { None } else { Some(1_798_000_000) };
        feed.enable_joint(crate::joint::JointConfig::new(Region::Asia, start, &cap.data["battle_meta"], &arena), &arena);
        let mode = arena.match_group.take().unwrap_or_default();
        let kind = if mode == "pve" { Mode::Operations } else { Mode::Random };
        let defs = Defs::load_cached(&models.join("defs"), arena.client_version_from_xml.as_deref().unwrap()).unwrap();
        let (all, from, _) = told(&defs, &stream);
        let (me, began) = from.expect("a battle that began");
        let end = all.iter().find(|e| over(e)).map_or(f64::MAX, |e| e.t);

        let (mut pos, mut fed, mut due) = (0, 0, 1.0f32);
        let mut wanted = SECONDS.to_vec();
        let mut last: Option<(Ask, usize, f64)> = None;
        let mut seat_of: BTreeMap<i64, String> = BTreeMap::new();
        let mut check = |feed: &LiveFeed, ask: &Ask, fed: usize, waited: f64, label: &str| {
            let shown = &feed.joint_display().unwrap().damage_live;
            let (cut, from_cut, missing) = told(&defs, &stream[..fed]);
            // the whole recording, but for later packets of that very millisecond, which had not come yet
            let arrived = cut.last().unwrap().seq;
            let ask = &Ask { clock: (ask.clock * 1000.0).round() / 1000.0, ..ask.clone() };
            let all: Vec<Entry> = all.iter().filter(|e| e.seq <= arrived || e.t > ask.clock).cloned().collect();
            assert!(all.len() > cut.len(), "nothing follows to be kept out");
            assert!(prefix(&cut, ask.clock) == prefix(&all, ask.clock), "{file} {label}: a later packet changed what was told");
            assert_eq!(from_cut, Some((me, began)));
            let [a, b] = [&cut, &all].map(|e| {
                let mut session = Battle::new(kind).unwrap();
                tell(&mut session, e).unwrap();
                session.estimate(me, began, ask).unwrap()
            });
            assert_eq!((&a.rows, &a.candidates), (&b.rows, &b.candidates), "{file} {label}: a later packet changed it");
            assert_eq!(shown, &a.rows, "{file} {label}: the live path shows something else");
            let rows: Vec<Value> = a.rows.iter().zip(&a.candidates).map(|(r, c)| {
                let next = seat_of.len() + 1;
                let seat = seat_of.entry(r.account).or_insert_with(|| format!("P{next}")).clone();
                let ours = view.allies.players.iter().any(|p| p.account_id.as_deref() == Some(r.account.to_string().as_str()));
                let d19 = ask.d19.as_ref().and_then(|d| d.points.iter().find(|p| p.0 == r.account)).map(|p| p.1);
                json!({"seat": seat, "ally": ours, "value": r.value, "source": r.source, "reason": r.reason, "decided_guarded": c.decided_guarded, "pvp_final": c.pvp_final, "final3": c.final3, "d19": d19})
            }).collect();
            let told = json!(counts(prefix(&all, ask.clock)));
            writeln!(out, "{}", json!({"battle": n, "mode": mode, "at": label, "second": ask.second, "waited_ms": waited, "rows": rows, "told": told, "unread": missing})).unwrap();
        };
        while let Some(p) = replay::next_packet(&stream, &mut pos) {
            if p.time < due && pos < stream.len() {
                continue;
            }
            due = p.time.floor() + 1.0;
            let piece = &stream[fed..pos];
            fed = pos;
            let Ok(Poll::Line(line)) = feed.push(piece) else { continue };
            let before = feed.damage.as_ref().and_then(|l| l.asked);
            feed.advance_joint(&line, &cat, &cap, &view);
            let asked = feed.damage.as_ref().and_then(|l| l.asked);
            if asked == before || f64::from(feed.follower.clock) >= end {
                continue;
            }
            let second = feed.follower.decoder.running_second().unwrap();
            let ask = Ask { clock: feed.follower.clock.into(), second: second as i32, d19: feed.joint.as_ref().unwrap().d19().cloned(), last: false };
            let now = Instant::now();
            while feed.joint_display().unwrap().damage_live.first().is_none_or(|r| r.second != ask.second) {
                assert!(now.elapsed() < Duration::from_secs(20), "{file} {second}: no answer");
                std::thread::sleep(Duration::from_millis(1));
                feed.idle_joint();
            }
            let waited = now.elapsed().as_secs_f64() * 1000.0;
            if wanted.first().is_some_and(|w| second >= *w) {
                let label = wanted.remove(0).to_string();
                check(&feed, &ask, fed, waited, &label);
            }
            last = Some((ask, fed, waited));
        }
        let (ask, fed, waited) = last.expect("a battle that began");
        check(&feed, &ask, fed, waited, "before the end");
        feed.finish_joint();
        // only to judge by, never read before; the results of a battle the recorder left early say what came after
        let seen: Vec<(i64, i64)> = seat_of.keys().map(|a| (*a, 0)).collect();
        let real = replay::results(&stream).filter(|_| end < f64::MAX).and_then(|r| replay::final_damage(&r, &seen)).unwrap_or_default();
        let after: Vec<Value> = feed.joint_display().unwrap().damage_final.iter().map(|c| json!({"seat": seat_of.get(&c.account), "decided_guarded": c.decided_guarded, "pvp_final": c.pvp_final, "final3": c.final3, "real": real.get(&c.account)})).collect();
        writeln!(out, "{}", json!({"battle": n, "mode": mode, "at": "after", "final": after})).unwrap();
        eprintln!("{n} {mode}: {} moments, {} players", 1 + SECONDS.len() - wanted.len(), seat_of.len());
    }
    let g = crate::joint::global_telemetry().lock().unwrap();
    eprintln!("answers {} passed over {} sources {:?} reasons {:?}\ntook {:?}", g.damage_answers, g.damage_passed_over, g.damage_sources, g.damage_reasons, g.lat_damage.summary());
}
