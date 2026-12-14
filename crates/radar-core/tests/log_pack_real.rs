//! Measures how packing `.jsonl` battle logs with `radar_core::log_pack` affects `radar_core::history` readers.
//!
//! Run on a folder of `<yyyymmdd_hhmmss>.jsonl` logs (read-only):
//! `RADAR_LOGS=<folder of .jsonl logs> cargo test -p radar-core --release --test log_pack_real -- --ignored --nocapture`

use radar_core::{history, live::due, log_pack};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn is_battle_id(s: &str) -> bool {
    s.len() == 15 && s.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'_' } else { b.is_ascii_digit() })
}

#[derive(Default)]
struct PlayersStats {
    battles: usize,
    unexpected_battles: usize,
    /// 发挥 and 该打伤害 of a log that was never settled: kept to 1 % and to 0.1 万.
    ratio_diffs: usize,
    ratio_max: f64,
    due_diffs: usize,
    due_max: f64,
}

impl PlayersStats {
    fn check(&mut self, id: &str, label: &str, orig: Option<Value>, packed: Option<Value>) {
        let mut unexpected = Vec::new();
        match (orig, packed) {
            (None, None) => return,
            (Some(a), Some(b)) => {
                self.battles += 1;
                diff_json("", &a, &b, &mut unexpected, self);
            }
            (Some(a), None) => {
                self.battles += 1;
                unexpected.push(("$".into(), a.to_string(), "<none>".into()));
            }
            (None, Some(b)) => {
                self.battles += 1;
                unexpected.push(("$".into(), "<none>".into(), b.to_string()));
            }
        }
        if !unexpected.is_empty() {
            self.unexpected_battles += 1;
            if self.unexpected_battles <= 10 {
                for (path, before, after) in unexpected.into_iter().take(5) {
                    println!("{id} {label} {path} {before} -> {after}");
                }
            }
        }
    }

    fn print(&self, label: &str) {
        println!(
            "{label}: {} battles with them, {} with unexpected differences; ratio: {} values differ, largest {:.5}; due: {} values differ, largest {:.0}",
            self.battles, self.unexpected_battles, self.ratio_diffs, self.ratio_max, self.due_diffs, self.due_max
        );
    }
}

fn diff_json(path: &str, a: &Value, b: &Value, unexpected: &mut Vec<(String, String, String)>, stats: &mut PlayersStats) {
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            let child = |k: &str| if path.is_empty() { k.to_owned() } else { format!("{path}.{k}") };
            for (k, va) in ma {
                match mb.get(k) {
                    Some(vb) => diff_json(&child(k), va, vb, unexpected, stats),
                    None => unexpected.push((child(k), va.to_string(), "<missing>".into())),
                }
            }
            for (k, vb) in mb {
                if !ma.contains_key(k) {
                    unexpected.push((child(k), "<missing>".into(), vb.to_string()));
                }
            }
        }
        (Value::Array(la), Value::Array(lb)) => {
            if la.len() != lb.len() {
                unexpected.push((format!("{path}.len"), la.len().to_string(), lb.len().to_string()));
            } else {
                for (i, (xa, xb)) in la.iter().zip(lb).enumerate() {
                    diff_json(&format!("{path}[{i}]"), xa, xb, unexpected, stats);
                }
            }
        }
        (Value::Number(na), Value::Number(nb)) => {
            if na == nb {
                return;
            }
            if let (Some(fa), Some(fb)) = (na.as_f64(), nb.as_f64()) {
                if (fa - fb).abs() <= 1e-9 * fa.abs().max(fb.abs()).max(1.0) {
                    return;
                }
                if path.ends_with(".ratio") {
                    stats.ratio_diffs += 1;
                    stats.ratio_max = stats.ratio_max.max((fa - fb).abs());
                    return;
                }
                if path.ends_with(".due") {
                    stats.due_diffs += 1;
                    stats.due_max = stats.due_max.max((fa - fb).abs());
                    return;
                }
            }
            unexpected.push((path.to_owned(), a.to_string(), b.to_string()));
        }
        _ => {
            if a != b {
                unexpected.push((path.to_owned(), a.to_string(), b.to_string()));
            }
        }
    }
}

fn same_swing(a: &Value, b: &Value) -> bool {
    let (Some(ca), Some(cb)) = (a["causes"].as_array(), b["causes"].as_array()) else {
        return false;
    };
    a["from"] == b["from"]
        && a["to"] == b["to"]
        && ca.len() == cb.len()
        && ca.iter().zip(cb).all(|(x, y)| x["kind"] == y["kind"] && x["account"] == y["account"] && x["zone"] == y["zone"])
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

#[test]
#[ignore]
fn packed_logs_read_the_same() {
    let Some(orig_dir) = env_path("RADAR_LOGS") else {
        println!("skipped: RADAR_LOGS is not set");
        return;
    };
    let data_dir = env_path("RADAR_DATA")
        .or_else(|| env_path("LOCALAPPDATA").map(|p| p.join("potato-radar")))
        .unwrap_or_default();
    let results_path = data_dir.join("history-results.json");
    let ctx = due::Ctx::load(&data_dir.join("expected.json"));
    if ctx.is_none() {
        println!("players_judged: skipped (Ctx::load returned None for data={})", data_dir.display());
    }

    let pack_dir = std::env::temp_dir().join(format!("potato-radar-log-pack-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pack_dir);
    std::fs::create_dir_all(&pack_dir).expect("create temp dir");
    let _cleanup = TempDir(pack_dir.clone());

    let mut ids: Vec<String> = std::fs::read_dir(&orig_dir)
        .expect("read RADAR_LOGS")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".jsonl").map(str::to_owned))
        .filter(|id| is_battle_id(id))
        .collect();
    ids.sort();

    let (mut pack_time, mut unpack_time) = (Duration::ZERO, Duration::ZERO);
    let mut sizes: Vec<(String, usize, usize)> = Vec::with_capacity(ids.len());
    for id in &ids {
        let raw = std::fs::read(orig_dir.join(format!("{id}.jsonl"))).unwrap_or_else(|e| panic!("{id}: read jsonl: {e}"));
        let t0 = Instant::now();
        let packed = log_pack::pack(&raw).unwrap_or_else(|e| panic!("{id}: pack failed: {e:#}"));
        pack_time += t0.elapsed();
        std::fs::write(pack_dir.join(format!("{id}.pack")), &packed).unwrap_or_else(|e| panic!("{id}: write pack: {e}"));
        let t1 = Instant::now();
        let back = log_pack::unpack(&packed).unwrap_or_else(|e| panic!("{id}: unpack failed: {e:#}"));
        unpack_time += t1.elapsed();
        // what `history::Settler` asks before it removes the original
        log_pack::same(&raw, &back).unwrap_or_else(|e| panic!("{id}: {e:#}"));
        sizes.push((id.clone(), raw.len(), packed.len()));
    }

    let (mut curve_battles, mut curve_diff_points) = (0usize, 0usize);
    let mut curve_max: Option<(f64, String, f64)> = None;
    let (mut players_stats, mut judged_stats) = (PlayersStats::default(), PlayersStats::default());
    let (mut swings_battles, mut swings_non_empty, mut swings_changed) = (0usize, 0usize, 0usize);
    let (mut max_p0, mut max_p1, mut max_rest, mut max_points) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    // what a row of recent.jsonl takes from the log: [margin, without, with, pmin, pmax, late, p5], and the 战犯 mark
    let (mut facts_battles, mut facts_blame, mut facts_max) = (0usize, 0usize, [0.0f64; 7]);

    for (id, _, _) in &sizes {
        if let Some(orig) = history::curve(&orig_dir, id) {
            let packed = history::curve(&pack_dir, id).unwrap_or_else(|| panic!("{id}: packed curve is None"));
            curve_battles += 1;
            if orig.len() != packed.len() || orig.iter().zip(&packed).any(|(a, b)| a.0 != b.0) {
                curve_diff_points += 1;
                println!("curve points differ: {id} (orig {}, packed {})", orig.len(), packed.len());
            } else {
                for ((sec, p0), (_, p1)) in orig.iter().zip(&packed) {
                    let d = (p0 - p1).abs();
                    if curve_max.as_ref().is_none_or(|m| d > m.0) {
                        curve_max = Some((d, id.clone(), *sec));
                    }
                }
            }
        }

        players_stats.check(id, "players", history::players(&orig_dir, id), history::players(&pack_dir, id));

        // the user's own account, as `recent::store` takes it from the replay: here from the battle on the first line
        let head = std::fs::read_to_string(orig_dir.join(format!("{id}.jsonl"))).ok().and_then(|t| serde_json::from_str::<Value>(t.lines().next()?).ok()).unwrap_or_default();
        let me = head["battle"]["allies"]["players"].as_array().into_iter().flatten().find(|p| p["is_self"] == true).and_then(|p| p["account_id"].as_str()?.parse::<i64>().ok());
        let facts = |dir: &std::path::Path| radar_core::recent::log::facts(&dir.join(format!("{id}.jsonl")), me.unwrap_or(0));
        let (a, b) = (facts(&orig_dir), facts(&pack_dir));
        facts_battles += 1;
        facts_blame += usize::from(a.blame != b.blame);
        for (slot, (x, y)) in facts_max.iter_mut().zip([(a.margin, b.margin), (a.without, b.without), (a.with, b.with), (a.pmin, b.pmin), (a.pmax, b.pmax), (a.late, b.late), (a.p5, b.p5)]) {
            assert_eq!(x.is_some(), y.is_some(), "{id}: a fact of the log is there in one and not in the other");
            *slot = slot.max((x.unwrap_or(0.0) - y.unwrap_or(0.0)).abs());
        }
        if let Some(ctx) = &ctx {
            judged_stats.check(
                id,
                "players_judged",
                history::players_judged(&orig_dir, id, ctx, &results_path),
                history::players_judged(&pack_dir, id, ctx, &results_path),
            );
        }

        if let Some(orig) = history::swings(&orig_dir, id) {
            let packed = history::swings(&pack_dir, id).unwrap_or_else(|| panic!("{id}: packed swings is None"));
            swings_battles += 1;
            if !orig.is_empty() || !packed.is_empty() {
                swings_non_empty += 1;
            }
            let ov = serde_json::to_value(&orig).unwrap();
            let pv = serde_json::to_value(&packed).unwrap();
            let (oa, pa) = (ov.as_array().unwrap(), pv.as_array().unwrap());
            if oa.len() != pa.len() || oa.iter().zip(pa).any(|(a, b)| !same_swing(a, b)) {
                swings_changed += 1;
                println!("swings changed: {id}");
                for a in oa.iter().filter(|a| !pa.iter().any(|b| same_swing(a, b))) {
                    println!("- {a}");
                }
                for b in pa.iter().filter(|b| !oa.iter().any(|a| same_swing(a, b))) {
                    println!("+ {b}");
                }
            }
            for a in oa {
                if let Some(b) = pa.iter().find(|b| same_swing(a, b)) {
                    for (slot, key) in [(&mut max_p0, "p0"), (&mut max_p1, "p1"), (&mut max_rest, "rest")] {
                        if let (Some(x), Some(y)) = (a[key].as_f64(), b[key].as_f64()) {
                            *slot = slot.max((x - y).abs());
                        }
                    }
                    if let (Some(ca), Some(cb)) = (a["causes"].as_array(), b["causes"].as_array()) {
                        for (x, y) in ca.iter().zip(cb) {
                            if let (Some(px), Some(py)) = (x["points"].as_f64(), y["points"].as_f64()) {
                                max_points = max_points.max((px - py).abs());
                            }
                        }
                    }
                }
            }
        }
    }

    let n = sizes.len();
    let total_before: u64 = sizes.iter().map(|s| s.1 as u64).sum();
    let total_after: u64 = sizes.iter().map(|s| s.2 as u64).sum();
    let pct = if total_before > 0 { total_after as f64 * 100.0 / total_before as f64 } else { 0.0 };
    println!("logs: {n}");
    println!("bytes: {total_before} -> {total_after} ({pct:.2} %)");
    if n > 0 {
        let mut by_packed: Vec<_> = sizes.iter().map(|s| (s.2, s.0.as_str())).collect();
        by_packed.sort_unstable();
        let median = by_packed[n / 2].0;
        let (min_sz, min_id) = by_packed[0];
        let (max_sz, max_id) = by_packed[n - 1];
        println!("packed size: median {median}, largest {max_sz} ({max_id}), smallest {min_sz} ({min_id})");
        println!(
            "time: packing {:.1} s ({:.0} ms a log), unpacking {:.1} s ({:.0} ms a log)",
            pack_time.as_secs_f64(),
            pack_time.as_secs_f64() * 1000.0 / n as f64,
            unpack_time.as_secs_f64(),
            unpack_time.as_secs_f64() * 1000.0 / n as f64
        );
    }
    match curve_max {
        Some((d, id, sec)) => println!("curve: {curve_battles} battles with one, {curve_diff_points} with different points, largest difference {d:.7} ({id} at second {sec})"),
        None => println!("curve: {curve_battles} battles with one, {curve_diff_points} with different points, largest difference none"),
    }
    players_stats.print("players");
    if ctx.is_some() {
        judged_stats.print("players_judged");
    }
    println!("recent rows: {facts_battles} logs, {facts_blame} with a different 战犯 mark; largest difference of [margin, without, with, pmin, pmax, late, p5]: {facts_max:.7?}");
    println!(
        "swings: {swings_battles} battles with a list ({swings_non_empty} non-empty), {swings_changed} with a changed list (printed above); same swings: largest difference p0 {max_p0:.5}, p1 {max_p1:.5}, rest {max_rest:.5}, points {max_points:.5}"
    );
}
