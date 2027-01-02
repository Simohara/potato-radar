//! Desktop app, one file: a window drawn with Win32 and Direct2D (the user's own toolkit, `kit`) with
//! `radar-cli serve` running beside it for as long as the window is open. The server is this same exe started
//! again with `serve`; the replay definitions are built in too (build.rs), the win models are in the linked win module. The window reads the battle, the live estimate
//! and the history on the loopback port Windows assigns to that server.
//! `radar-app PORT` opens only the window, for the server on that port; with `RADAR_PORT` set, the window starts its
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod battle;
mod changelog;
mod deficit;
mod flags;
mod fonts;
mod joint;
mod lang;
mod local_names;
mod misans;
mod news;
mod recent;
mod review;
mod takeover;
mod update;
mod view;

use kit::window::Config;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/defs.rs"));

/// The server beside the window, while there is one, with what it was started with: `watch` starts it again so.
static SERVER: Mutex<Option<Server>> = Mutex::new(None);
static PORT_REPORTED: std::sync::Condvar = std::sync::Condvar::new();
const PORT_WAIT: Duration = Duration::from_secs(15);
const STOP_GRACE: Duration = Duration::from_millis(1500);
const STOP_POLL: Duration = Duration::from_millis(25);
/// How many times `serve` has started a server: the window's follower takes the battle afresh when it moves.
pub static STARTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct Backend {
    process: Child,
    // A separate slot per launch: a late reply from a stopped child cannot redirect the next one.
    bound: Arc<OnceLock<u16>>,
}

struct Server {
    /// None when it would not start.
    child: Option<Backend>,
    port: u16,
    game: Option<PathBuf>,
    prefs: view::Prefs,
    since: Instant,
    /// Exits in a row, each soon after its start; when it is started again, once it has exited.
    fails: u32,
    due: Option<Instant>,
}

/// (Re)starts the server on `port`, following `game`, or the install played last when that is None, with the win
/// model of 设置 (`prefs.model`, `prefs.personal`).
pub fn serve(port: u16, game: Option<&Path>, prefs: view::Prefs) {
    // waited for: the port has to be free for the new one
    stop();
    let mut slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    // Bump generation after the old child has exited and before exposing the new one so every
    // reply that could come from the old child carries an older generation.
    STARTS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    let child = start_server(port, game, prefs);
    *slot = Some(Server { child, port, game: game.map(Path::to_path_buf), prefs, since: Instant::now(), fails: 0, due: None });
}

/// Whether the server the window started is running (not exited, not waiting to be started again).
pub fn running() -> bool {
    SERVER.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|s| s.child.as_mut()).is_some_and(|c| matches!(c.process.try_wait(), Ok(None)))
}

/// A positive positional port is for a window following an external server.
fn server_port(port: u16) -> Option<u16> {
    port_with_wait(port, Duration::ZERO)
}

/// Only request workers wait. The window checks readiness without waiting for the pipe or the watchdog.
fn port_with_wait(port: u16, wait: Duration) -> Option<u16> {
    if port != 0 {
        return Some(port);
    }
    let mut server = if wait.is_zero() {
        SERVER.try_lock().ok()?
    } else {
        let slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
        PORT_REPORTED.wait_timeout_while(slot, wait, |s| {
            s.as_ref().and_then(|s| s.child.as_ref()).is_some_and(|c| c.bound.get().is_none())
        }).unwrap_or_else(|e| e.into_inner()).0
    };
    let child = server.as_mut()?.child.as_mut()?;
    let port = *child.bound.get()?;
    (port != 0 && matches!(child.process.try_wait(), Ok(None))).then_some(port)
}

fn report_port(bound: &OnceLock<u16>, port: u16) {
    // Hold the same lock as the predicate above so a report cannot race the start of the wait.
    let _slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    let _ = bound.set(port);
    PORT_REPORTED.notify_all();
}

/// After a server that ran for `ran` exited, with `fails` such exits before it: the count now, and how long till it
/// 「后台退出后重起」).
fn after_exit(ran: Duration, fails: u32) -> (u32, Duration) {
    let fails = if ran >= Duration::from_secs(120) { 1 } else { fails + 1 };
    (fails, Duration::from_secs([3, 10, 30, 60][(fails as usize - 1).min(3)]))
}

/// Starts the window's server again whenever it has exited (a port taken, no game found, a crash): before, the
/// window waited for a battle forever (user, 2026-12-18: "三个都是大问题，派新单子去修"). `stop` takes it out of
/// `SERVER` first, so a stop or a restart from 设置 is no exit here. Runs for as long as the window.
fn watch() {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let mut slot = SERVER.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = slot.as_mut() else { continue };
        if let Some(due) = s.due {
            if Instant::now() >= due {
                STARTS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                (s.child, s.since, s.due) = (start_server(s.port, s.game.as_deref(), s.prefs), Instant::now(), None);
            }
            continue;
        }
        let code = match s.child.as_mut().map(|c| c.process.try_wait()) {
            Some(Ok(None) | Err(_)) => continue,
            Some(Ok(Some(status))) => status.code().map_or("无".into(), |c| c.to_string()),
            None => "没起来".into(),
        };
        let (fails, wait) = after_exit(s.since.elapsed(), s.fails);
        (s.fails, s.due) = (fails, Some(Instant::now() + wait));
        if let Some(mut log) = server_log(&radar_core::data::dir()) {
            use std::io::Write;
            let busy = if radar_cli::in_use(&radar_core::data::dir()) { "（数据目录仍被其他进程占用）" } else { "" };
            let _ = writeln!(log, "后台退出了(退出码 {code}){busy}，{} 秒后重起", wait.as_secs());
        }
    }
}

pub fn friends_mod(game: &Path, on: bool) -> std::io::Result<()> {
    radar_core::streamer::keep_mod(game, on)
}

/// Closes `child`'s stdin pipe so `radar-cli serve` exits cleanly on EOF, polling `try_wait` up to `grace`
/// before falling back to `kill`. Returns `true` when the child exited without a forced kill.
fn stop_child(child: &mut Child, grace: Duration, poll: Duration) -> bool {
    drop(child.stdin.take());
    let step = poll.max(Duration::from_millis(1));
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                std::thread::sleep((deadline - now).min(step));
            }
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Stops the server and waits until it is gone.
pub fn stop() {
    let old = SERVER.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(|s| s.child);
    if let Some(mut old) = old {
        PORT_REPORTED.notify_all();
        if !stop_child(&mut old.process, STOP_GRACE, STOP_POLL) {
            runtime_note(format_args!("后台未在 {}ms 内自行退出，已强制结束", STOP_GRACE.as_millis()));
        }
    }
}

/// This exe as `radar-cli serve`; None when it will not start (the window then keeps waiting for a battle).
fn start_server(port: u16, game: Option<&Path>, prefs: view::Prefs) -> Option<Backend> {
    let exe = std::env::current_exe().inspect_err(|e| {
        runtime_note(format_args!("无法定位桌面程序: {e}"));
    }).ok()?;
    let mut cmd = Command::new(exe);
    let port = std::env::var("RADAR_PORT").ok().and_then(|v| v.parse::<u16>().ok()).unwrap_or(port);
    cmd.args(["serve", "--karma", "--yuyuko", "--port", &port.to_string(), "--model", prefs.model.arg()]);
    cmd.args(correcting(prefs));
    if prefs.why {
        cmd.arg("--explain");
    }
    let store = radar_core::data::store();
    cmd.args(sharing(prefs, store));
    if store {
        // Windows does not always give a child the package's identity, and the two must keep one folder
        cmd.arg("--data").arg(radar_core::data::dir());
    }
    if let Some(game) = game {
        cmd.arg("--game").arg(game);
    }
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console beside the app window
    if let Some(log) = server_log(&radar_core::data::dir()) {
        cmd.stderr(log);
    }
    launch(&mut cmd).inspect_err(|e| {
        runtime_note(format_args!("桌面端启动后台失败: {e}"));
    }).ok()
}

/// 个人修正, and whether every account here shares it: that is nothing without it.
fn correcting(prefs: view::Prefs) -> &'static [&'static str] {
    match (prefs.personal, prefs.personal_operator) {
        (false, _) => &[],
        (true, false) => &["--personal"],
        (true, true) => &["--personal", "--personal-operator"],
    }
}

fn sharing(prefs: view::Prefs, store: bool) -> Vec<String> {
    let mut args = Vec::new();
    // neither till the window about them is answered (`Prefs::share_asked`)
    if prefs.relay && prefs.share_asked {
        args.push("--relay".into());
        let modes: Vec<&str> = radar_core::upload::MODES.iter().zip(prefs.uploads).filter(|(_, on)| *on).map(|(m, _)| *m).collect();
        if store {
            args.push("--ask-only".into());
        } else if !modes.is_empty() {
            args.extend(["--upload".into(), modes.join(",")]);
        }
    }
    if prefs.stats && prefs.share_asked {
        args.extend(["--beat", update::running(), "--lang", prefs.lang.code()].map(String::from));
    }
    args
}

fn launch(cmd: &mut Command) -> std::io::Result<Backend> {
    use std::io::{BufRead, BufReader};
    let mut process = cmd.env("RADAR_REPORT_PORT", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let pipe = process.stdout.take().expect("piped stdout");
    let bound = Arc::new(OnceLock::new());
    let ready = bound.clone();
    // Game discovery may take a while. Never wait for the child on the window thread.
    std::thread::spawn(move || {
        let port = BufReader::new(pipe).lines().next().and_then(Result::ok).and_then(|s| s.parse().ok());
        report_port(&ready, port.unwrap_or(0));
    });
    Ok(Backend { process, bound })
}

/// `dir`\serve.log, to take what the server reports (each battle's timings, lookups that failed): without a console
/// that was lost, and a battle could not be looked into afterwards. Started afresh once it has passed 1 MB.
fn server_log(dir: &Path) -> Option<std::fs::File> {
    let path = radar_core::runtime_log::path(dir);
    if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() > 1 << 20) {
        let _ = radar_core::own::remove_file(&path);
    }
    if !radar_core::own::absent(&path) && !radar_core::own::file(&path) {
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    std::fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

fn runtime_note(note: std::fmt::Arguments<'_>) {
    use std::io::Write;
    if let Some(mut log) = server_log(&radar_core::data::dir()) {
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(log, "[unix={seconds}] {note}");
    }
}

/// Removes the copies of the win models older versions wrote to `parent`\app-<id>: the models are in the win module now
fn remove_unpacked(parent: &Path) {
    if !radar_core::own::dir(parent) {
        return;
    }
    for old in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        if !old.file_name().to_string_lossy().starts_with("app-") {
            continue;
        }
        if !old.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
            continue;
        }
        // a copy an older version still open is using cannot be renamed: it stays whole, and goes next time
        let mut gone = old.path().into_os_string();
        gone.push(".gone");
        let gone = PathBuf::from(gone);
        if std::fs::rename(old.path(), &gone).is_ok() {
            let _ = radar_core::own::remove_dir_all(&gone);
        }
    }
}

fn main() {
    radar_core::live::defs::register(DEFS);
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some("serve") {
        if let Err(e) = radar_cli::run() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    runtime_note(format_args!("桌面端启动，版本 {}", env!("CARGO_PKG_VERSION")));
    let given: Option<u16> = arg.and_then(|a| a.parse().ok());
    let port = given.unwrap_or(radar_cli::DEFAULT_PORT);
    let config = Config { title: "海猴通鉴", class: "PotatoRadar", size: app::SIZE, min: app::MIN, icon: Some(1) };
    // the window starts its own server (Radar::new) unless it was given one
    if given.is_none() {
        let outcome = takeover::close_others(&radar_core::data::dir());
        if outcome != takeover::Outcome::Free {
            runtime_note(format_args!("{}", outcome.diagnostic()));
        }
    }
    // what an update left behind: the program this one replaced
    if !radar_core::data::store() {
        std::thread::spawn(update::clean);
    }
    std::thread::spawn(|| remove_unpacked(&radar_core::data::dir().join("model")));
    std::thread::spawn(|| update::place(&radar_core::data::dir()));
    if given.is_none() {
        std::thread::spawn(watch);
    }
    let closed = app::Radar::run(config, port, given.is_none());
    stop();
    closed.inspect_err(|e| runtime_note(format_args!("窗口打不开: {e:?}"))).expect("窗口打不开");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that exits is started again, slower each time it dies at its start, never giving up; one that had run a
    /// while starts the count afresh (2026-12-18: an exited server left the window waiting forever).
    #[test]
    fn an_exited_server_is_started_again_slower_each_time() {
        let soon = Duration::from_secs(1);
        let mut fails = 0;
        let mut waits = Vec::new();
        for _ in 0..6 {
            let wait;
            (fails, wait) = after_exit(soon, fails);
            waits.push(wait.as_secs());
        }
        assert_eq!(waits, [3, 10, 30, 60, 60, 60]);
        assert_eq!(after_exit(Duration::from_secs(600), fails), (1, Duration::from_secs(3)));
    }

    /// 共享个人修正 is told to the server with 个人修正 only; without that it is nothing, and turning it restarts nothing.
    #[test]
    fn the_server_is_told_whose_battles_correct_the_number() {
        let args = |personal, personal_operator| correcting(view::Prefs { personal, personal_operator, ..Default::default() });
        assert_eq!([args(false, false), args(false, true)], [&[] as &[&str]; 2]);
        assert_eq!(args(true, false), ["--personal"]);
        assert_eq!(args(true, true), ["--personal", "--personal-operator"]);
        assert_eq!(correcting(view::Prefs::default()), ["--personal"]);
        // a ui.json from before it was there
        assert!(!serde_json::from_str::<view::Prefs>("{}").unwrap().personal_operator);
    }

    /// The Store version asks and counts, and never uploads, whatever modes a ui.json of the ordinary one has ticked.
    #[test]
    fn the_store_version_only_asks() {
        let prefs = view::Prefs { share_asked: true, stats: false, ..Default::default() };
        assert_eq!(sharing(prefs, true), ["--relay", "--ask-only"]);
        assert_eq!(sharing(prefs, false), ["--relay", "--upload", "pvp,ranked,clan,pve"]);
        let count = view::Prefs { relay: false, stats: true, ..prefs };
        assert_eq!(sharing(count, true), sharing(count, false));
        assert!(sharing(view::Prefs { share_asked: false, stats: true, ..prefs }, true).is_empty(), "not till the window is answered");
    }

    /// The compiled build's own sharing flags follow the `msix` Cargo feature.
    #[test]
    fn build_sharing_matches_msix_feature() {
        let prefs = view::Prefs { share_asked: true, stats: false, ..Default::default() };
        let args = sharing(prefs, radar_core::data::store());
        if cfg!(feature = "msix") {
            assert_eq!(args, ["--relay", "--ask-only"]);
        } else {
            assert_eq!(args, ["--relay", "--upload", "pvp,ranked,clan,pve"]);
        }
    }

    #[test]
    fn the_copies_of_older_versions_go() {
        let parent = std::env::temp_dir().join(format!("potato-radar-old-copies-{}", std::process::id()));
        std::fs::create_dir_all(parent.join("export")).unwrap();
        for old in ["app-1", "app-2/defs"] {
            std::fs::create_dir_all(parent.join(old)).unwrap();
        }
        std::fs::write(parent.join("app-1").join("win_live.json"), b"{}").unwrap();
        remove_unpacked(&parent);
        let left: Vec<String> = std::fs::read_dir(&parent).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        std::fs::remove_dir_all(&parent).unwrap();
        assert_eq!(left, ["export"]);
    }

    #[test]
    fn remove_unpacked_skips_files_avoids_dot_collision_and_ignores_junctions() {
        let root = std::env::temp_dir().join(format!("potato-radar-unpacked-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let parent = root.join("model");
        std::fs::create_dir_all(parent.join("export")).unwrap();
        std::fs::create_dir_all(parent.join("app-1.2")).unwrap();
        std::fs::create_dir_all(parent.join("app-1.3")).unwrap();
        std::fs::write(parent.join("app-1.2").join("win_live.json"), b"{}").unwrap();
        std::fs::write(parent.join("app-1.3").join("win_live.json"), b"{}").unwrap();
        std::fs::write(parent.join("app-notes.txt"), b"keep").unwrap();
        std::fs::write(parent.join("app-1.gone"), b"keep").unwrap();

        #[cfg(windows)]
        let outside = {
            let o = root.join("outside");
            std::fs::create_dir_all(&o).unwrap();
            std::fs::write(o.join("keep.txt"), b"keep").unwrap();
            radar_core::own::junction(&parent.join("app-x"), &o).unwrap();
            o
        };

        remove_unpacked(&parent);

        assert!(!parent.join("app-1.2").exists());
        assert!(!parent.join("app-1.3").exists());
        assert!(parent.join("export").is_dir());
        assert_eq!(std::fs::read(parent.join("app-notes.txt")).unwrap(), b"keep");
        assert!(!parent.join("app-notes.gone").exists());
        assert_eq!(std::fs::read(parent.join("app-1.gone")).unwrap(), b"keep");

        #[cfg(windows)]
        {
            assert!(!radar_core::own::absent(&parent.join("app-x")));
            assert!(outside.join("keep.txt").is_file());

            let outside2 = root.join("outside2");
            std::fs::create_dir_all(outside2.join("app-1")).unwrap();
            std::fs::write(outside2.join("app-1").join("win_live.json"), b"{}").unwrap();
            let linked_parent = root.join("linked-model");
            radar_core::own::junction(&linked_parent, &outside2).unwrap();
            remove_unpacked(&linked_parent);
            assert!(outside2.join("app-1").join("win_live.json").is_file());
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    /// Helper subprocess for `stop_child` tests; exits immediately when run as a normal unit test.
    #[test]
    fn stop_child_helper() {
        let Some(mode) = std::env::var_os("RADAR_STOP_TEST_MODE") else {
            return;
        };
        match mode.to_string_lossy().as_ref() {
            "eof" => {
                println!("\nready");
                let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            }
            "hang" => {
                println!("\nready");
                std::thread::sleep(Duration::from_secs(30));
            }
            "fast" => {}
            _ => {}
        }
    }

    #[test]
    fn stop_child_prefers_stdin_eof_and_falls_back_to_kill() {
        use std::io::{BufRead, BufReader};

        let spawn = |mode: &str| {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::stop_child_helper", "--nocapture"])
                .env("RADAR_STOP_TEST_MODE", mode)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        };

        // 1. Child observing stdin EOF exits cleanly with status 0, without kill().
        // Keep the stdout pipe open until after the child exits so libtest can flush its summary cleanly.
        let mut graceful = spawn("eof");
        let mut graceful_out = BufReader::new(graceful.stdout.take().unwrap()).lines();
        assert!(graceful_out.by_ref().map_while(Result::ok).any(|l| l == "ready"));
        assert!(stop_child(&mut graceful, Duration::from_millis(1500), STOP_POLL));
        drop(graceful_out);
        let status = graceful.try_wait().unwrap().expect("graceful child should have exited");
        assert!(status.success(), "graceful child should exit cleanly on stdin EOF, got {status:?}");

        // 2. Child ignoring stdin EOF is killed after grace expires and reaped.
        let mut stuck = spawn("hang");
        let mut stuck_out = BufReader::new(stuck.stdout.take().unwrap()).lines();
        assert!(stuck_out.by_ref().map_while(Result::ok).any(|l| l == "ready"));
        let start = Instant::now();
        assert!(!stop_child(&mut stuck, Duration::from_millis(120), Duration::from_millis(20)));
        drop(stuck_out);
        assert!(start.elapsed() >= Duration::from_millis(100));
        assert!(stuck.try_wait().unwrap().is_some(), "killed child should be reaped");

        // 3. Child already exited returns graceful immediately even with zero grace.
        let mut fast = spawn("fast");
        let _ = std::io::copy(&mut fast.stdout.take().unwrap(), &mut std::io::sink());
        let deadline = Instant::now() + Duration::from_secs(2);
        while fast.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(stop_child(&mut fast, Duration::ZERO, STOP_POLL));

        // 4. `stop()` removes the server from `SERVER` and lets an EOF-aware child exit gracefully.
        let mut managed = spawn("eof");
        let mut managed_out = BufReader::new(managed.stdout.take().unwrap()).lines();
        assert!(managed_out.by_ref().map_while(Result::ok).any(|l| l == "ready"));
        *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Server {
            child: Some(Backend { process: managed, bound: Arc::new(OnceLock::new()) }),
            port: 0,
            game: None,
            prefs: view::Prefs::default(),
            since: Instant::now(),
            fails: 0,
            due: None,
        });
        stop();
        drop(managed_out);
        assert!(!running());
        assert!(SERVER.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    }
}

