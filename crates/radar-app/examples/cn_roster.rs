use radar_core::{arena, game, live};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

include!(concat!(env!("OUT_DIR"), "/defs.rs"));

fn millis(time: SystemTime) -> i128 {
    time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos() as i128 / 1_000_000
}

fn header(path: &Path) -> Result<arena::Arena, Option<i32>> {
    let mut header = Vec::new();
    File::open(path)
        .and_then(|f| f.take((4 << 20) + 1).read_to_end(&mut header))
        .map_err(|e| e.raw_os_error())?;
    arena::parse_arena_bytes(&header).map_err(|_| None)
}

struct Battle {
    path: PathBuf,
    start: SystemTime,
    found: Instant,
    arena: arena::Arena,
}

// Like serve::following, ignore a touched file with the same dateTime. Freeze the timestamp
// used for the 20-second check, while also measuring what each new stat would have said.
fn sample(game_dir: &Path, seen: &mut HashMap<PathBuf, SystemTime>, active: &mut Option<Battle>) -> Value {
    let mut files = game::arenas(game_dir);
    files.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    let mut failed = None;
    for (path, time) in &files {
        if seen.get(path) == Some(time) {
            continue;
        }
        match header(path) {
            Ok(arena) => {
                if active
                    .as_ref()
                    .is_none_or(|b| arena.date_time.is_none() || b.arena.date_time != arena.date_time)
                {
                    *active = Some(Battle {
                        path: path.clone(),
                        start: *time,
                        found: Instant::now(),
                        arena,
                    });
                }
                seen.extend(files.iter().filter(|(_, t)| t <= time).cloned());
                break;
            }
            Err(error) => failed = Some(json!({"state":"arena", "arena_ms":millis(*time), "error":error})),
        }
    }
    let Some(Battle { path, start, arena, .. }) = active.as_ref() else {
        return failed.unwrap_or_else(|| json!({"state":"waiting"}));
    };
    let mut result = json!({"state":"arena", "arena_ms":millis(*start)});
    if let Some(date) = &arena.date_time
        && date.len() == 19
        && date.bytes().all(|b| b.is_ascii_digit() || b". :".contains(&b))
    {
        result["date"] = json!(date);
    }
    result["seats"] = json!(arena.vehicles.len());
    let replay = game::live_replay(path);
    result["beside"] = json!(replay.parent() == path.parent());
    let meta = match replay.metadata() {
        Ok(m) => m,
        Err(e) => {
            result["state"] = json!("metadata");
            result["error"] = json!(e.raw_os_error());
            return result;
        }
    };
    result["bytes"] = json!(meta.len());
    if let Ok(time) = meta.modified() {
        result["gap_ms"] = json!(millis(*start) - millis(time));
        if let Some((_, current)) = files.iter().find(|(p, _)| p == path) {
            result["current_gap_ms"] = json!(millis(*current) - millis(time));
        }
        result["skip"] = json!(start.duration_since(time).is_ok_and(|gap| gap > Duration::from_secs(2)));
    }
    let mut bytes = Vec::new();
    // Only the opening packets are needed. Keep repeated reads bounded even in a long game.
    if let Err(e) = File::open(&replay).and_then(|f| f.take(1 << 20).read_to_end(&mut bytes)) {
        result["state"] = json!("open");
        result["error"] = json!(e.raw_os_error());
        return result;
    }
    result["read"] = json!(bytes.len());
    let version = arena.client_version_from_xml.as_deref().unwrap_or_default();
    // Never pick up loose JSON from the player's working directory.
    let Ok(defs) = live::Defs::load(path, version) else {
        result["state"] = json!("defs");
        return result;
    };
    let ids = live::replay::accounts_for(defs, &bytes, &arena.vehicles);
    let mut decoded = 0;
    let mut matched = 0;
    let mut cn = 0;
    let mut own = false;
    for (name, entry) in ids {
        let Some(id) = entry.human else { continue };
        decoded += 1;
        if let Some(v) = arena.vehicles.iter().find(|v| v.name == name && !arena::is_bot_name(&name)) {
            matched += 1;
            if game::Region::from_account(id) == Some(game::Region::Cn) {
                cn += 1;
                own |= v.relation == 0;
            }
        }
    }
    result["state"] = json!("read");
    result["decoded"] = json!(decoded);
    result["matched"] = json!(matched);
    result["cn"] = json!(cn);
    result["own"] = json!(own);
    result
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let (Some(dir), Some(count)) = (args.next(), args.next().and_then(|v| v.to_str()?.parse::<usize>().ok())) else {
        eprintln!("Run cn-roster.cmd");
        std::process::exit(2);
    };
    live::defs::register(DEFS);
    let mut out = std::io::stdout().lock();
    let dir = Path::new(&dir);
    let mut seen = if args.next().is_some_and(|v| v == "--next") {
        game::arenas(dir).into_iter().collect()
    } else {
        HashMap::new()
    };
    let mut active = None;
    let waiting = Instant::now();
    for i in 0.. {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(500));
        }
        let begin = Instant::now();
        let at = millis(SystemTime::now());
        let mut row = sample(dir, &mut seen, &mut active);
        row["at"] = json!(at);
        row["cost_ms"] = json!(begin.elapsed().as_millis());
        if writeln!(out, "{row}").and_then(|_| out.flush()).is_err() {
            break;
        }
        if count > 0 && i + 1 >= count {
            break;
        }
        if active.as_ref().map_or_else(
            || waiting.elapsed() >= Duration::from_secs(900),
            |b| b.found.elapsed() >= Duration::from_secs(100),
        ) {
            break;
        }
    }
}
