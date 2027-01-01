//! Manual microbenchmarks. Run one case per process so peak working sets are independent.
//! cargo test --profile fastrel -p radar-cli --lib serve::recent_bench::recent_5000 -- --ignored --exact --nocapture
use super::*;
use std::hint::black_box;
use std::time::Instant;
use windows_sys::Win32::System::{
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    Threading::{GetCurrentProcess, GetCurrentThread},
    WindowsProgramming::QueryThreadCycleTime,
};

fn cycles() -> u64 {
    let mut value = 0;
    // SAFETY: current-thread pseudo handle and a writable counter.
    assert_ne!(unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut value) }, 0);
    value
}

fn measure<T>(n: u32, mut run: impl FnMut() -> T) {
    drop(black_box(run()));
    let wall = Instant::now();
    let start = cycles();
    for _ in 0..n {
        drop(black_box(run()));
    }
    let used = cycles() - start;
    let elapsed = wall.elapsed().as_secs_f64();
    let mut mem = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&mem) as u32;
    // SAFETY: the handle denotes this process and the output buffer has the supplied size.
    assert_ne!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut mem, size) }, 0);
    println!("n={n} us/op={:.2} cycles/op={} peak_ws_bytes={}", elapsed * 1e6 / f64::from(n), used / u64::from(n), mem.PeakWorkingSetSize);
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(case: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("radar-bench-{case}-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(dir.join("live-log")).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn recent_case(n: usize, with_logs: bool, account: Option<i64>, iterations: u32) {
    use std::io::Write;
    let tmp = Scratch::new("recent");
    let dir = &tmp.0;
    let path = dir.join("recent.jsonl");
    let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../radar-core/tests/fixtures/recent_rows.json")).unwrap();
    let sample = fixture["rows"].as_array().unwrap();
    std::fs::write(dir.join("expected.json"), fixture["expected"].to_string()).unwrap();
    let log = b"{\"battle\":{\"win\":{\"margin\":0.55}}}\n{\"clock\":300,\"live\":{\"sec\":300,\"p\":0.6}}\n";
    let packed = radar_core::log_pack::pack(log).unwrap();
    let mut file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let latest = history::parse_battle_time("20261212_080000").unwrap();
    for i in (0..n).rev() {
        let mut r: Row = serde_json::from_value(sample[i % sample.len()].clone()).unwrap();
        let id = history::format_battle_time(latest - i as i64 * 3900).unwrap();
        r.id = id.clone();
        r.start = format!("{}-{}-{}T{}:{}:{}", &id[..4], &id[4..6], &id[6..8], &id[9..11], &id[11..13], &id[13..15]);
        r.mode = ["pvp", "ranked", "pvp", "pvp", "clan", "pvp", "pvp"][i % 7].into();
        let ru = i % 5 == 1;
        r.version = if ru { "26.12" } else { "15.11" }.into();
        r.account = Some(if ru { 10_345_678 } else { 2_000_001_000 });
        r.region = Some(if ru { game::Region::Ru } else { game::Region::Asia });
        r.name = Some(if ru { "SampleB" } else { "SampleA" }.into());
        r.room = Some(radar_core::recent::TierRoom { my: 9, min: 9, top: 10, higher: 3 });
        if with_logs {
            let (ext, bytes) = if i < 12 { ("jsonl", log.as_slice()) } else { ("pack", packed.as_slice()) };
            std::fs::write(dir.join("live-log").join(format!("{id}.{ext}")), bytes).unwrap();
        }
        serde_json::to_writer(&mut file, &r).unwrap();
        writeln!(file).unwrap();
    }
    file.flush().unwrap();
    drop(file);
    let store = Recent::open(Store::open(path));
    store.ready.store(true, Ordering::Release);
    let status = import::Status::default();
    store.recovery.revision.store(4_294_967_297, Ordering::Release);
    let query = RecentQuery::new("2026-12-12T09:00:00", account);
    let render = || recent_json(&store, &status, &[], dir, query).unwrap();
    measure(iterations, render);
    // Parse only after recording peak RSS. Hash the canonical response, not JSON field order.
    let body = render();
    println!("response_bytes={}", body.len());
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(parsed.get("stats_days").is_none());
    assert!(parsed["summary"]["periods"].get("selected").is_none());
    assert_eq!(parsed["history_revision"].as_u64(), Some(4_294_967_297));
    let returned = if account == Some(ALL) { n } else { n - n / 5 };
    assert_eq!(parsed["battles"].as_object().unwrap().len(), returned);
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    parsed.to_string().hash(&mut hash);
    println!("canonical={:016x}", hash.finish());
}

#[test]
#[ignore = "manual performance measurement"]
fn recent_250_default() {
    recent_case(250, false, None, 40);
}

#[test]
#[ignore = "manual performance measurement"]
fn recent_5000() {
    recent_case(5000, true, Some(ALL), 6);
}

#[test]
#[ignore = "manual performance measurement"]
fn recent_10000_rows_only() {
    recent_case(10000, false, Some(ALL), 6);
}
