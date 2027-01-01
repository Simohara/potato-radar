//! The window's state: what the server has said, and what the user has done to the page. Drawing is in view.rs.
mod client;
mod dialog;
mod stat_days;
mod input;
mod mini_win;
mod motion;
mod summon;
#[cfg(test)]
mod tests;
use crate::battle::{Battle, Model, Past, Playback};
use crate::recent::{self, Table};
use crate::update::{self, Release};
use crate::view::{self, Ask, AuthorReplyView, Band, Bar, BookSec, Day, FeedbackStatus, FeedbackView, Fx, GameRow, Got, Hit, HotkeyBind, Id, Lang, Layout, Lists, MINI, Mode, Prefs, Style, Tab, Toggle, Update, View};
use radar_core::game::{self, Found, Source};
use radar_core::contacts;
use radar_core::notes::{self, Notes, Place};
use kit::scene::{Rect, Scene, TextMeasure};
use kit::scroll::Scroll;
use kit::window::{App, Op, Pointer, Start, Waker};
use client::*;
use mini_win::{MiniEvent, MiniWin, clamp_mini_scale, clamp_mini_width};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// 1060 wide since 2026-12-16; default height `PAGE_H` since 2026-12-18.
pub const SIZE: (f32, f32) = (1060.0, view::PAGE_H);
pub const MIN: (f32, f32) = (480.0, 400.0);

const HK_TOGGLE: i32 = 1;
const HK_SWITCH: i32 = 2;

fn default_ui_scale() -> f32 {
    1.0
}

/// Seconds the pointer has to rest on something before its tip shows.
const REST: f64 = 0.5;
/// How long the old page takes to leave, and the old day to fade.
const LEAVE: f64 = 0.06;
const FADE: f64 = 0.07;

fn tab_order(tab: Tab) -> i32 {
    match tab {
        Tab::Focus => 0,
        Tab::Roster => 1,
        Tab::Numbers => 2,
        Tab::Help => 3,
        Tab::Notebook => 4,
        Tab::Stats => 5,
        Tab::History => 6,
        Tab::Settings => 7,
    }
}

/// Kept across restarts in `ui.json` beside the player cache.
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Saved {
    #[serde(default = "legacy_prefs")]
    prefs: Prefs,
    /// The install chosen in 设置; None: the one played last.
    game: Option<PathBuf>,
    /// The mini window is open; it opens again with the program.
    mini: bool,
    /// The mini window lets the mouse through; never the big one (user, 2026-12-23: "小窗锁定了直接穿透就行").
    locked: bool,
    /// The mini window's top left corner, in screen pixels.
    mini_pos: Option<(i32, i32)>,
    /// Its width before `mini_scale`, set by its left and right edges; None: `MINI.0`.
    mini_width: Option<f32>,
    /// How much larger than the rest of the program it is, set by its other edges and its corners; None: 1.
    mini_scale: Option<f32>,
    /// Of the full window.
    width: f32,
    /// User-resized height of the full window; None on first launch (uses `SIZE.1` clamped to work area).
    #[serde(default)]
    height: Option<f32>,
    /// Global UI scale multiplier (0.8 to 2.0, `Hit::UiScale`).
    #[serde(default = "default_ui_scale")]
    ui_scale: f32,
    /// Global hotkey that brings the big window over the game and puts it away (unbound by default).
    #[serde(default)]
    hotkey_toggle: Option<HotkeyBind>,
    /// Global hotkey to switch between Focus and Roster tabs (unbound by default).
    #[serde(default)]
    hotkey_switch: Option<HotkeyBind>,
    /// The width has been brought up to the 2026-12-16 window (1060) once; false in files from before.
    #[serde(default)]
    wide: bool,
    /// 匿名统计: the accounts this install has counted, never to be counted again.
    #[serde(default)]
    counted: Vec<String>,
    /// 个人修正 has been ticked once for a file from before it was on by default (user, 2026-12-16: "一次性都勾上").
    #[serde(default)]
    personal_on: bool,
    /// The friends mod of v0.1.12 and before (its timers piled up and lagged the game) has been taken out of every
    /// install once (`Radar::purge_mods`); false in files from before, and in a first start, and while an install
    /// would not let it go (tried again at the next start).
    #[serde(default)]
    mod_purged: bool,
    /// 主播模式 has been turned off for it and the user told, once, however many starts the taking out takes.
    #[serde(default)]
    mod_told: bool,
    /// Last version that ran, for the once-only after-update changelog window.
    #[serde(default)]
    seen: String,
    /// 海猴式 has been made the default once for a file from before it was on by default; false in files from before.
    #[serde(default)]
    ape_default_v1: bool,
    /// 沉没风险 has been added once to the mini panel of a file from before it; false in files from before.
    #[serde(default)]
    sink_band_v1: bool,
    /// 评分依据 has been settled once for a file from before 综合实力 was the default (`Radar::migrate_score`).
    #[serde(default)]
    score_v1: bool,
    /// 界面设置 has been clicked since the update that brought its presets; false in files from before (`View::figs_new`).
    #[serde(default)]
    figs_clicked: bool,
}
fn legacy_prefs() -> Prefs {
    Prefs { figs: crate::view::ship_first(), ..Prefs::default() }
}

impl Default for Saved {
    fn default() -> Self {
        Self { prefs: Prefs::default(), game: None, mini: false, locked: false, mini_pos: None, mini_width: None, mini_scale: None, width: SIZE.0, height: None, ui_scale: 1.0, hotkey_toggle: None, hotkey_switch: None, wide: true, counted: Vec::new(), personal_on: true, mod_purged: false, mod_told: false, seen: String::new(), ape_default_v1: true, sink_band_v1: true, score_v1: true, figs_clicked: true }
    }
}
impl Saved {
    fn mini_width(&self) -> f32 {
        self.mini_width.map_or(MINI.0, clamp_mini_width)
    }

    fn mini_scale(&self) -> f32 {
        self.mini_scale.map_or(1.0, clamp_mini_scale)
    }

    /// A window kept narrower than the roster's centre line needs gets its width once; narrowed again, it stays.
    /// 个人修正 likewise is ticked once; unticked again, it stays.
    fn upgraded(mut self) -> Self {
        if !self.wide {
            (self.width, self.wide) = (self.width.max(SIZE.0), true);
        }
        if !self.personal_on {
            (self.prefs.personal, self.personal_on) = (true, true);
        }
        // v0.1.16 let a bare letter be bound, which then could not be typed anywhere
        self.hotkey_toggle = self.hotkey_toggle.filter(|b| b.is_valid());
        self.hotkey_switch = self.hotkey_switch.filter(|b| b.is_valid());
        self
    }

    /// "代查默认勾上"). It never put v0.1.12's friends mod in: a mod found is the ordinary version's, and stays.
    fn for_store(mut self) -> Self {
        self.prefs.stats &= self.prefs.share_asked;
        self.mod_purged = true;
        self
    }
}

/// A scroll bar held by the mouse: which, and how far below the thumb's top.
#[derive(Clone, Copy)]
struct Held {
    bar: Hit,
    below: f32,
}

/// Where each motion of the page started (`kit::motion`'s clock: seconds), and what it started from.
#[derive(Default)]
struct Marks {
    out: Option<f64>,
    enter: Option<f64>,
    grow: Option<f64>,
    marker: Option<f64>,
    fold: [Option<f64>; 2],
    pick: Option<f64>,
    leave: Option<f64>,
    arrive: Option<f64>,
    help_tab: Option<f64>,
    help_cat: Option<f64>,
    roster_open: Option<f64>,
    section: (Option<usize>, Option<f64>),
    order: Option<f64>,
    /// The battle the roster was last put in order for: another one's rows do not slide.
    ordered: Option<String>,
    help_open: Option<f64>,
    feedback_open: Option<f64>,
    book_fold: (Option<usize>, Option<f64>),
    book_open: Option<f64>,
    release_fold: (Option<usize>, Option<f64>),
    modal: Option<f64>,
    had_modal: bool,
    side: Option<f64>,
    flash: Option<f64>,
    tip: Option<f64>,
    alert: Option<f64>,
    /// The mini panel's alert, by player and kind: a new one makes its band pulse.
    alerted: Option<(i64, String)>,
    /// The same of its 沉没风险 row, by player.
    sinker: Option<f64>,
    sinks: Option<i64>,
    /// 沉没风险's newest first warning of this battle, and when it came.
    sink: (u64, Option<f64>),
    /// When 局势易变 turned high; None while it is not, or is out of date.
    volatile: Option<f64>,
    /// When the mini window's open padlock began to ask to be shut; None while it does not (`view::lock_asks`).
    lock: Option<f64>,
    /// Whose first warnings these are: the battle, and whose view. They outlive a reconnection.
    heard: Option<(Option<String>, Option<String>)>,
    /// What of 胜率解读 lit up, newest first: its line, the second of the warning, and when it came.
    why: Vec<(u8, i32, f64)>,
    why_turn: Option<f64>,
    podium: Option<f64>,
}

/// No frame for this long in a running battle: the stream stands still. The game writes every second.
const STALL: f64 = 10.0;

/// The scrollbars, in the order of `Radar::bars`.
const BARS: [Hit; 6] = [Hit::PaneBar, Hit::ListBar, Hit::RowsBar, Hit::ShipsBar, Hit::LogBar, Hit::SideBar];
/// The id `opened` has while a replayed battle is on show: no battle of the history has it.
const REPLAY: &str = "replay";
/// A line of 胜率解读 lights up again this long after, unless a ship sank or a zone changed hands.
const WHY_AGAIN: f64 = 10.0;
/// At least this long between two looks for an update the server's word starts.
const HINT_GAP: std::time::Duration = std::time::Duration::from_secs(600);

/// A change of page that waits for the old one to leave.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Go {
    Tab(Tab),
    Open(Id),
    Back,
}

/// Where everything was scrolled to when a battle was opened, to be there again on the way back.
#[derive(Clone, Copy)]
struct Kept {
    ship_filter: Option<view::ShipFilter>,
    pane: Scroll,
    list: Scroll,
    rows: Scroll,
    ships: Scroll,
    topic: Option<view::Topic>,
}

/// Keep the clicked battle and turn together until its asynchronous replay arrives.
struct ReplayTarget {
    id: String,
    turn: Option<u32>,
}

/// What a playback opened from a battle covers, to be there again on the way back. None while the playback is one
/// picked in 设置, whose way back is `View::from` and `Kept`.
struct ReplayReturn {
    /// The battle it was opened from.
    id: String,
    tab: Tab,
    open: Option<(bool, usize)>,
    note_all: bool,
    pane: Scroll,
    side: Scroll,
    flash: Option<Id>,
    /// `Radar::opened` as it was; None for the live battle.
    detail: Option<(String, Model)>,
}

/// The battle opened from 战绩 or 历史, on show or under a playback: what comes late for it is for both.
fn detail<'a>(opened: &'a mut Option<(String, Model)>, under: &'a mut Option<ReplayReturn>) -> Option<&'a mut (String, Model)> {
    match under {
        Some(r) => r.detail.as_mut(),
        None => opened.as_mut(),
    }
}

/// Has the server prepare `what` (`client::replay`; None = the user picked nothing), saying how far it is, on a thread of
/// its own. `replaying` is set till it is done.
fn prepare_replay(port: u16, post: Sender<News>, waker: Waker, replaying: Arc<AtomicBool>, lang: Lang, what: impl FnOnce() -> Option<String> + Send + 'static) {
    std::thread::spawn(move || {
        crate::lang::set(lang);
        let tell = |news: News| {
            let _ = post.send(news);
            waker.wake();
        };
        if let Some(what) = what() {
            tell(News::Replaying(0));
            let (over, at) = std::sync::mpsc::channel::<()>();
            let opened = std::thread::scope(|s| {
                s.spawn(|| {
                    let at = at;
                    while at.recv_timeout(std::time::Duration::from_millis(300)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                        if let Some(done) = client::replay_at(port) {
                            tell(News::Replaying(done));
                        }
                    }
                });
                let opened = replay(port, &what);
                drop(over);
                opened
            });
            // Hold the slot until the window has consumed this result. Another click must
            // not replace the pending battle or turn while its reply is in the queue.
            tell(opened);
        } else {
            replaying.store(false, Ordering::Release);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ImportFrom {
    #[default]
    Contacts,
    WatchList,
}

/// A list to import from while it is not on show, as it was last: `Radar::found` and the fields with it.
struct Listed {
    groups: Vec<radar_core::notes::Group>,
    targets: Vec<String>,
    from: ImportFrom,
    rev: u64,
    pick: u32,
    map_open: Option<usize>,
}

/// Lightweight snapshot of every input that can change the drawn `Scene` without `fx` moving.
#[derive(Clone, PartialEq)]
struct SceneKey {
    scene_gen: u64,
    size: (u32, u32),
    scale: u32,
    mini_open: bool,
    tab: Tab,
    from: Tab,
    mode: recent::BattleMode,
    ship_filter: Option<view::ShipFilter>,
    open: Option<(bool, usize)>,
    sections: u8,
    order: Option<[[u8; 12]; 2]>,
    note_all: bool,
    help: Option<usize>,
    help_tab: view::HelpTab,
    topic: Option<view::Topic>,
    help_cat: usize,
    pick: u32,
    map_open: Option<usize>,
    mod_ask: Option<Ask>,
    hover: Option<Hit>,
    tip: Option<(u32, u32)>,
    nav_menu: bool,
    tag_drag: Option<(usize, u32)>,
    ui_scale: u32,
    font_pick: Option<crate::fonts::FontSlot>,
    capturing_hotkey: Option<usize>,
    hotkeys: [Option<HotkeyBind>; 2],
    hotkey_conflict: [bool; 2],
    update: Update,
    told: bool,
    purged: bool,
    share_ask: bool,
    foot: Option<view::Foot>,
    why: Option<view::WhyTab>,
    pin: Option<u8>,
    /// The lines of 胜率解读 on yellow, and how yellow.
    lit: [(u8, u8); 4],
    fold: u64,
    news: Option<&'static str>,
    prefs: Prefs,
    scrolls: [u32; 6],
    stats_day: Option<Day>,
    stats_shown: Option<Day>,
    period: (usize, bool, bool, Option<u16>),
    stats_open: [bool; 2],
    stats_sort: Option<(recent::By, bool)>,
    stats_pick: Option<Id>,
    stats_flash: Option<Id>,
    turn: Option<u32>,
    breath: Option<u32>,
    envelope: Option<u32>,
    glint: u32,
    replies_open: bool,
    replies_unread: usize,
    blink: bool,
    hist_ptr: (usize, usize),
    recent_sig: (usize, usize, bool, bool, Option<i64>),
    live_sig: (bool, bool, bool, u64, bool, usize, usize, usize, Option<u64>),
    opened_sig: (Option<Id>, Option<u64>, view::ReplayFrom, Option<u8>, Option<(Id, usize)>),
    misc_sig: ((usize, usize, usize, usize, usize, usize, usize, usize, usize, usize), (bool, usize, usize, Option<radar_core::streamer::Link>, bool, bool, Option<i64>)),
}

/// Serialized background writer for `notes.json` so bulk imports and edits never block the UI thread on file locks,
/// full-file reads, or disk writes. Drains pending jobs on `Drop` so no edit is lost at exit.
struct NoteJob {
    seq: u64,
    account: String,
    name: String,
    now: u64,
    edit: Box<dyn FnOnce(&mut Notes, u64) + Send>,
}

enum NoteMsg {
    Edit(NoteJob),
    /// Answered in its turn: whether every change after `since` is in the file.
    Saved { since: u64, tell: Sender<bool> },
}

struct NoteWriter {
    tx: Option<Sender<NoteMsg>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl NoteWriter {
    fn new(dir: PathBuf, post: Sender<News>, wake: Box<dyn Fn() + Send>) -> Self {
        let (tx, rx) = channel::<NoteMsg>();
        let handle = std::thread::spawn(move || {
            let mut failed = 0;
            while let Ok(msg) = rx.recv() {
                let job = match msg {
                    NoteMsg::Edit(job) => job,
                    NoteMsg::Saved { since, tell } => {
                        let _ = tell.send(failed <= since);
                        continue;
                    }
                };
                let NoteJob { seq, account, name, now, edit } = job;
                // saved only when all three went through; without the lock another writer's change would be lost
                let saved = (|| {
                    let _lock = Notes::lock(&dir)?;
                    let mut notes = Notes::read(&dir)?;
                    edit(&mut notes, now);
                    notes.write(&dir)?;
                    std::io::Result::Ok(notes)
                })();
                let _ = post.send(match saved {
                    Ok(notes) => News::NotesSynced { seq, notes },
                    Err(e) => {
                        eprintln!("player notes not saved, left unchanged ({account} {name}): {e}");
                        failed = seq;
                        News::NotesFailed { seq, notes: Notes::read(&dir).ok() }
                    }
                });
                wake();
            }
        });
        Self { tx: Some(tx), handle: Some(handle) }
    }

    fn send(&self, msg: NoteMsg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(msg);
        }
    }
}

impl Drop for NoteWriter {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// How long 导出数据 waits for the notes changed before it.
const NOTES_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// `go`, once the notes `saved` answers for (`Radar::notes_saved`) are in the file; a backup without them is not made.
fn run_backup(import: bool, saved: Option<Receiver<bool>>, wait: std::time::Duration, go: impl FnOnce() -> News) -> News {
    if saved.is_none_or(|s| s.recv_timeout(wait) == Ok(true)) {
        return go();
    }
    News::Backup(import, "没导出成：小本本有改动没存上，备份会不全".into(), false)
}

pub struct Radar {
    port: u16,
    news: Receiver<News>,
    /// For the threads that ask something once; None in the tests, which ask nothing.
    post: Option<(Sender<News>, Waker)>,
    /// The follow thread asks for /recent while this is set, for the current account and time window.
    want_recent: Arc<AtomicBool>,
    /// Until when 重点 of the battle that has just ended waits for its line in /recent.
    brief_until: f64,
    selection: Arc<RecentSelection>,
    period_seq: u64,
    /// Whose battles 战绩 and 历史 show: None the account last played (user, 2026-12-25: "最近打过的号"), or one picked, or
    /// `ALL` of them together in time order, which alone is remembered (`Prefs::all_accounts`).
    account: Option<i64>,
    measure: Box<dyn TextMeasure>,
    live: Model,
    history: Option<Vec<Past>>,
    /// Last requested revision, including an in-flight request. A failed fetch clears it for retry.
    history_revision: Option<u64>,
    recent: Option<Got>,
    /// Precomputed history rows by day for the current `history` / `recent`.
    hist_days: Vec<(String, Vec<view::Entry>)>,
    /// The past battle on show, by its id.
    opened: Option<(String, Model)>,
    /// 录像回放: the replayed battle, on show as `opened` with id `REPLAY` at its second; what its row in 设置 says,
    /// whether one is being prepared (its dialog included), and whether its curve is being dragged.
    playback: Option<Playback>,
    replay: String,
    /// How much of it is prepared, in percent, while one is.
    replay_at: Option<u8>,
    replaying: Arc<AtomicBool>,
    /// The battle the one being prepared was asked for from; None = picked in 设置.
    replay_target: Option<ReplayTarget>,
    replay_return: Option<ReplayReturn>,
    /// Why the playback of a battle did not open: its id, and the words.
    battle_replay_err: Option<(String, String)>,
    scrubbing: bool,
    /// Font weight / size slider currently being dragged in 设置 → 显示.
    font_drag: Option<Hit>,
    /// The newer release found, and the lines to fetch it from.
    release: Option<(Vec<usize>, Release)>,
    /// Its window is still owed: it opens once no battle is on.
    owed: bool,
    /// The highest hinted release that has been confirmed by a signed check (`>= hinted`), and when the last hint
    /// check started (monotonic `Instant`, enforcing `HINT_GAP` even on failed/stale retries).
    hinted: Option<String>,
    hint_at: Option<std::time::Instant>,
    /// The look under way was started by the server's word, and where things stood before it: what it finds does not
    /// undo a 稍后, and if it fails or finds nothing that state comes back (Gemini review).
    hint_from: Option<Update>,
    /// The version the in-flight hint-triggered check is aiming for (`None` for startup/manual checks).
    hint_want: Option<String>,
    #[cfg(test)]
    last_check_want: Option<String>,
    #[cfg(test)]
    checks: usize,
    #[cfg(test)]
    check_hook: bool,
    #[cfg(test)]
    open_hook: bool,
    #[cfg(test)]
    opened_urls: RefCell<Vec<String>>,
    #[cfg(test)]
    data_dir_override: Option<PathBuf>,
    /// Where 导出数据 and 导入数据 post in the tests, and the zip "picked".
    #[cfg(test)]
    backup_hook: Option<(Sender<News>, PathBuf)>,
    #[cfg(test)]
    restarts: usize,
    #[cfg(test)]
    restart_ok: bool,
    #[cfg(test)]
    zoomed_override: Option<bool>,
    #[cfg(test)]
    starts_override: Option<u64>,
    /// What `fetch_of` was asked for in the tests, as `id/what`.
    #[cfg(test)]
    asked: std::cell::RefCell<Vec<String>>,
    /// What the server was last asked of 胜率解读: 0 nothing, 1 the lines, 2 the deep pages of its details too.
    explained: Option<u8>,
    /// 匿名统计: the account tried this run, counted or not; one that failed is tried at the next start.
    counting: Vec<String>,
    /// by account, and the accounts still being asked for.
    sevens: std::collections::HashMap<String, Option<crate::battle::Recent>>,
    asking: std::collections::HashSet<String>,
    ship_modes: std::collections::HashMap<(String, String), crate::battle::ShipModes>,
    // A late detail response may match both the account and the ship in the next battle.
    lineup_generation: u64,
    asking_modes: std::collections::HashSet<(String, String)>,
    view: View,
    saved: Saved,
    /// The window started the server itself, and restarts it on another install.
    own: bool,
    /// When `layout.json` was last changed as this window knows, and when it was last looked at (`kit::motion`'s clock).
    layout_at: Option<std::time::SystemTime>,
    layout_looked: f64,
    layout_checking: Arc<AtomicBool>,
    layout_epoch: u64,
    /// One 界面设置 click while the current child is starting, with an expiry on the window clock.
    layout_pending: Option<(u64, f64)>,
    /// The installs found, the one played last first, and their rows in 设置.
    games: Vec<Found>,
    game_rows: Vec<GameRow>,
    /// Why the folder picked by hand was not taken; empty before any, and once one is. Whether its dialog is open.
    game_pick: String,
    picking: Arc<AtomicBool>,
    /// 主播模式's friends mod as last looked at, and when (`tick` looks again every few seconds while 设置 is on show).
    friends: (Option<radar_core::streamer::Link>, f64),
    friends_checking: Arc<AtomicBool>,
    friends_epoch: u64,
    /// Whether any build of the install in use holds that mod, 主播模式's or 小本本's: 设置's 删除 mod shows then.
    mod_in: bool,
    /// 删除 mod could not take it all out; cleared once the mod is gone.
    drop_failed: bool,
    /// What 导出数据 and 导入数据 say on their right, and whether one of them is at work (its dialog included).
    backup: [String; 2],
    backing: Arc<AtomicBool>,
    /// How the last 导出诊断日志 went.
    log_note: String,
    /// person / pending drop tag; whether its box is open; what 导入好友分组 said last.
    notes: Notes,
    book_index: RefCell<Option<(u64, view::BookIndex)>>,
    note_writer: Option<NoteWriter>,
    note_seq: u64,
    note_acked: u64,
    /// The time the last change was given.
    note_at: u64,
    /// What `notes.json` had when last heard of, to go back to when a write fails; None: `notes` itself, nothing
    /// having been changed since it was read.
    note_saved: Option<Notes>,
    /// The change each import row last made, by `ImportFrom`: the row says so if that one fails.
    note_import: [u64; 2],
    book_open: Vec<Option<String>>,
    book: Option<(BookSec, u64)>,
    drop_tag: Option<String>,
    /// The right-click menu over 阵容, while it is open.
    quick: Option<view::Quick>,
    /// The tag dragged in 标签, and where it was taken, down the page (`View::tag_drag` has how far it is from there).
    tag_drag: Option<(String, f32)>,
    noting: Arc<AtomicBool>,
    contacts: String,
    watchlist: String,
    watchlist_picking: Arc<AtomicBool>,
    /// 导入好友分组 / 导入 ApeRadar 名单: the groups read and not yet put on, optional target tag per group (WatchList), and which row initiated them; the folder the mod would go into.
    found: Vec<radar_core::notes::Group>,
    found_targets: Vec<String>,
    found_from: ImportFrom,
    /// The list's own number, kept while it is off show: a tag typed for another is not this one's. And the last given.
    found_rev: u64,
    found_revs: u64,
    /// What the row of `found_from` said when the list came: it says the list waits for as long as it still says this.
    found_said: String,
    /// The list on show was clicked and not saved: a new one goes before it, not in its place.
    found_failed: bool,
    /// The lists 导入选中的 was clicked on, by the change that saves each; and those that failed while another was on
    /// show, each to be shown in its turn.
    saving: Vec<(u64, Listed)>,
    failed: Vec<Listed>,
    mod_at: String,
    /// 帮助和反馈: feedback card state, draft text, remaining today quota, live edit sync, sequence guard.
    feedback_open: bool,
    feedback_draft: String,
    feedback_before_edit: Option<(String, FeedbackStatus)>,
    feedback_status: FeedbackStatus,
    feedback_remaining: usize,
    feedback_quota_day: String,
    feedback_day_checked: f64,
    feedback_live: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    feedback_hwnd: Arc<AtomicIsize>,
    note_hwnd: Arc<AtomicIsize>,
    feedback_seq: u64,
    feedback_edit_seq: Option<u64>,
    replies: Vec<AuthorReplyView>,
    replies_read_floor: std::collections::HashMap<String, u32>,
    font_list: Vec<crate::fonts::FontEntry>,
    font_list_lang: Option<Lang>,
    replies_receipt_at: Option<std::time::Instant>,
    marks: Marks,
    pending: Option<Go>,
    kept: Option<Kept>,
    now: f64,
    pointer: Option<(f32, f32)>,
    pressed: Option<Hit>,
    held: Option<Held>,
    /// What the pointer is on that has a tip, and since when. Infinite after a press: no more tips of this kind until the
    /// pointer has been elsewhere.
    rest: Option<((Rect, &'static str), f64)>,
    ops: Vec<Op>,
    /// The mini window while `saved.mini` (none under test), and what the pointer is on in it.
    mini_win: Option<MiniWin>,
    mini_hover: Option<Hit>,
    /// The big window has been called up over the game (`summon`), and not clicked into since.
    raised: bool,
    /// The kit's clock at the last tick: a minimized window has none, and the mini window goes on.
    clock_sync: Option<(f64, std::time::Instant)>,
    dirty_save_at: Option<f64>,
    last_battle_tab: Tab,
    last_framed_size: (f32, f32),
    /// When the live stream last brought a frame, as `tick` first saw it; None = since the last tick.
    fed: Option<f64>,
    // what the last scene came out as
    hits: RefCell<Vec<(Rect, Hit)>>,
    tips: RefCell<Vec<(Rect, &'static str)>>,
    bars: Cell<[Option<Bar>; 6]>,
    heights: Cell<[f32; 3]>,
    spinning: Cell<bool>,
    bar_hint: Cell<bool>,
    motion: RefCell<motion::Motion>,
    scene_gen: u64,
    /// The MiSans families asked for in this run.
    fonts_asked: Vec<&'static str>,
    scene_cache: RefCell<Option<(SceneKey, Scene<Style>)>>,
}

fn finish_note(post: &Sender<News>, wake: impl FnOnce(), noting: &AtomicBool, account: String, name: String, what: Typed, text: &str, got: Option<String>) {
    if let Some(typed) = got.filter(|t| *t != text)
        && post.send(News::Noted(account, name, what, typed)).is_ok()
    {
        wake();
        return;
    }
    noting.store(false, Ordering::Release);
}

fn finish_feedback_edit(post: &Sender<News>, wake: impl FnOnce(), noting: &AtomicBool, seq: u64, outcome: input::MultiOutcome) {
    let msg = match outcome {
        input::MultiOutcome::Send(text) => News::FeedbackEdited { seq, text, send: true },
        input::MultiOutcome::Draft(text) => News::FeedbackEdited { seq, text, send: false },
        input::MultiOutcome::Cancel => News::FeedbackCanceled { seq },
    };
    if post.send(msg).is_ok() {
        wake();
        return;
    }
    noting.store(false, Ordering::Release);
}

impl Radar {
    pub fn run(config: kit::window::Config, port: u16, own: bool) -> windows::core::Result<()> {
        // Restore the preference before the first swap chain, including a saved software-only start.
        let read: Option<Saved> = kit::platform::read(&radar_core::data::dir(), "ui", |text| serde_json::from_str(text).ok());
        kit::renderer::set_hardware_acceleration(read.as_ref().is_none_or(|saved| saved.prefs.hardware_acceleration));
        kit::window::run(config, |start| Self::new(port, own, start, read))
    }

    fn new(port: u16, own: bool, start: Start, read: Option<Saved>) -> Self {
        let (sender, news) = channel();
        let want = Arc::new(AtomicBool::new(false));
        let selection = Arc::new(RecentSelection::default());
        let (post, waker, wanted, selected) = (sender.clone(), start.waker, want.clone(), selection.clone());
        std::thread::spawn(move || {
            follow(port, &wanted, &selected, |n| {
                let heard = post.send(n).is_ok();
                waker.wake();
                heard
            })
        });
        // a first start speaks the system's language; a ui.json from before the setting stays in Chinese
        // a ui.json from before 个人修正 was on by default: ticked now, and said so once
        let told = read.as_ref().is_some_and(|s| !s.personal_on);
        let had = read.is_some();
        let saved = read
            .unwrap_or_else(|| {
                let mut fresh = Saved::default();
                fresh.prefs.lang = crate::lang::Lang::system();
                fresh
            })
            .upgraded();
        let store = radar_core::data::store();
        let saved = if store { saved.for_store() } else { saved };
        crate::lang::set(saved.prefs.lang);
        let mut radar = Self::bare(port, start.measure, news, Some((sender, start.waker)), saved);
        radar.view.store = store;
        radar.want_recent = want;
        selection.choose(radar.account, recent::DEFAULT_DAYS);
        radar.selection = selection;
        radar.own = own;
        radar.notes = Notes::read(&radar_core::data::dir()).unwrap_or_default();
        // the layout from layout.json; the first start with it writes one from what ui.json had
        if Layout::read().is_none() {
            radar.write_layout();
        }
        radar.reread_layout();
        radar.migrate_ape_default();
        radar.migrate_sink_band();
        radar.migrate_score();
        if told {
            radar.view.told = true;
            radar.save();
        }
        radar.init_news(had, update::running());
        radar.want_font();
        radar.view.share_ask = !radar.view.prefs.share_asked;
        radar.relist();
        if !radar.saved.mod_purged {
            radar.purge_mods(had);
        }
        radar.friends_mod();
        if own {
            crate::serve(port, radar.chosen().map(|i| radar.games[i].path.as_path()), radar.view.prefs);
        }
        if radar.view.prefs.update {
            radar.check();
        }
        if radar.saved.mini {
            radar.open_mini();
        }
        radar
    }

    fn bump_scene(&mut self) {
        self.scene_gen = self.scene_gen.wrapping_add(1);
    }

    fn fetch_history(&mut self, revision: u64) {
        self.history_revision = Some(revision);
        self.fetch(move |port| {
            let list = get::<Vec<Past>>(port, "/history").map(|h| h.into_iter().map(Past::settled).collect());
            Some(News::History(revision, list))
        });
    }

    fn refresh_hist_days(&mut self) {
        let d = Lists { history: self.history.as_deref(), recent: self.recent.as_ref(), ..Lists::default() };
        self.hist_days = view::hist_rows(&d);
        // A refresh may change the mode shown in History, even if Stats still has the old one.
        if (self.view.ship_filter.is_some() || self.kept.is_some_and(|k| k.ship_filter.is_some()))
            && view::active_mode(self.view.mode, &view::mode_segments(&self.lists())) != self.view.mode
        {
            self.forget_ship_filter();
        }
        self.bump_scene();
    }

    fn scene_key(&self) -> SceneKey {
        let v = &self.view;
        let s = &v.stats;
        let pulsing = matches!(v.update, Update::Found | Update::Asking) && v.hover != Some(Hit::Check);
        let bouncing = v.replies_unread > 0 && v.hover != Some(Hit::FeedbackReplies);
        SceneKey {
            scene_gen: self.scene_gen,
            size: (v.size.0.to_bits(), v.size.1.to_bits()),
            scale: v.scale.to_bits(),
            mini_open: v.mini_open,
            tab: v.tab,
            from: v.from,
            mode: v.mode,
            ship_filter: v.ship_filter,
            open: v.open,
            sections: v.sections,
            order: v.order.map(|o| o.places),
            note_all: v.note_all,
            help: v.help,
            help_tab: v.help_tab,
            topic: v.topic,
            help_cat: v.help_cat,
            pick: v.pick,
            map_open: v.map_open,
            mod_ask: v.mod_ask,
            hover: v.hover,
            tip: v.tip.map(|(x, y)| (x.to_bits(), y.to_bits())),
            nav_menu: v.nav_menu,
            tag_drag: v.tag_drag.map(|(i, dy)| (i, dy.to_bits())),
            ui_scale: v.ui_scale.to_bits(),
            font_pick: v.font_pick,
            capturing_hotkey: v.capturing_hotkey,
            hotkeys: v.hotkeys,
            hotkey_conflict: v.hotkey_conflict,
            update: v.update,
            told: v.told,
            purged: v.purged,
            share_ask: v.share_ask,
            foot: v.foot,
            why: v.why,
            pin: v.pin,
            lit: v.fx.why.map(|w| (w.0, view::why_fade(w.1))),
            fold: v.fold,
            news: v.news,
            prefs: v.prefs,
            scrolls: [
                v.pane.offset().to_bits(),
                v.list.offset().to_bits(),
                s.rows.offset().to_bits(),
                s.ships.offset().to_bits(),
                v.log.offset().to_bits(),
                v.side.offset().to_bits(),
            ],
            stats_day: s.day,
            stats_shown: s.shown,
            period: (s.day_page, s.period_open, s.invalid_days, v.pending_days),
            stats_open: s.open,
            stats_sort: s.sort,
            stats_pick: s.pick,
            stats_flash: s.flash,
            turn: self.spinning.get().then(|| v.turn.to_bits()),
            breath: pulsing.then(|| v.breath.to_bits()),
            envelope: bouncing.then(|| view::envelope_dy(v.envelope, false).to_bits()),
            glint: view::figs_glint(v).to_bits(),
            replies_open: v.replies_open,
            replies_unread: v.replies_unread,
            blink: v.fx.blink(),
            hist_ptr: self.history.as_deref().map_or((0, 0), |h| (h.as_ptr() as usize, h.len())),
            recent_sig: self
                .recent
                .as_ref()
                .map_or((0, 0, false, false, None), |g| (g.answer.battles.len(), g.answer.accounts.len(), g.down, g.answer.syncing, g.answer.account)),
            live_sig: (
                self.live.battle.is_some(),
                self.live.frame.is_some(),
                self.live.review.is_some(),
                self.live.clock.to_bits(),
                self.live.ended,
                self.live.swings.len(),
                self.live.curve.len(),
                self.live.did.len(),
                self.live.joint.as_ref().map(|j| j.rev),
            ),
            opened_sig: (
                self.opened.as_ref().map(|o| Id::of(&o.0)),
                self.playback.as_ref().map(|p| p.at.to_bits()),
                v.replay_from,
                self.replay_at,
                self.battle_replay_err.as_ref().map(|(id, why)| (Id::of(id), why.len())),
            ),
            misc_sig: (
                (
                    self.games.len(),
                    self.found.len(),
                    self.book_open.len(),
                    self.replay.len(),
                    self.contacts.len(),
                    self.watchlist.len(),
                    self.backup[0].len(),
                    self.backup[1].len(),
                    self.game_pick.len(),
                    self.log_note.len(),
                ),
                (
                    self.feedback_open,
                    self.feedback_draft.len(),
                    self.feedback_remaining,
                    self.friends.0,
                    self.mod_in,
                    self.drop_failed,
                    self.account,
                ),
            ),
        }
    }

    /// Looks for the installs again, with the one picked by hand if nothing else finds it, and words their rows.
    fn relist(&mut self) {
        self.games = game::found_games();
        if let Some(picked) = self.saved.game.clone().filter(|p| game::is_game(p) && !self.games.iter().any(|g| g.path.as_os_str().eq_ignore_ascii_case(p.as_os_str()))) {
            self.games.push(game::manual(picked));
        }
        self.word_games();
    }

    /// 游戏目录's 手动选择: a dialog on a thread of its own (as `pick_replay`), starting in the install in use. One at a time.
    fn pick_game(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        if self.picking.swap(true, Ordering::AcqRel) {
            return;
        }
        let (owner, lang, folder, picking) = (dialog::owner(), self.view.prefs.lang, self.in_use().map(|i| self.games[i].path.clone()), self.picking.clone());
        std::thread::spawn(move || {
            crate::lang::set(lang);
            if let Some(dir) = dialog::pick_folder(owner, folder) {
                let _ = post.send(News::GameDir(dir));
                waker.wake();
            }
            picking.store(false, Ordering::Release);
        });
    }

    /// The folder picked by hand: followed from now on if it is a game's, else 设置 says why not.
    fn take_game(&mut self, dir: PathBuf) {
        if !game::is_game(&dir) {
            self.game_pick = "这里没有 WorldOfWarships.exe，选游戏的安装文件夹".into();
            return;
        }
        self.game_pick.clear();
        self.saved.game = Some(dir);
        self.save();
        self.relist();
        self.friends_mod();
        if let (Some(i), true) = (self.chosen(), self.own) {
            crate::serve(self.port, Some(&self.games[i].path), self.view.prefs);
            self.live = Model::default();
        }
        self.bump_scene();
    }

    fn word_games(&mut self) {
        let (auto, now) = (self.chosen().is_none(), std::time::SystemTime::now());
        self.game_rows = self.games.iter().enumerate().map(|(i, g)| GameRow { path: g.path.display().to_string(), note: game_note(g, now, auto && i == 0) }).collect();
        self.bump_scene();
    }

    /// Which of `games` the user chose, if it is still there.
    fn chosen(&self) -> Option<usize> {
        let want = self.saved.game.as_ref()?;
        self.games.iter().position(|g| g.path.as_os_str().eq_ignore_ascii_case(want.as_os_str()))
    }

    /// The install the server follows.
    fn in_use(&self) -> Option<usize> {
        self.chosen().or((!self.games.is_empty()).then_some(0))
    }

    /// A click on install `i` in 设置 (re)starts the window's server when it moves to another install, or when the server
    /// is not `running`: the row in use clicked again was the player's way to wake it, and did nothing (2026-12-18).
    fn serves_on_pick(&self, i: usize, running: bool) -> bool {
        self.own && (self.in_use() != Some(i) || !running)
    }

    /// Once, at the first start of the version that mended the friends mod (user, 2026-12-18: "下次更新时自动去玩家的每个
    /// wows目录里删除旧的mod（不管有没有）"): the mod out of every build of every install found or picked, 小本本's too,
    /// and 主播模式 off, to be ticked again by whoever wants it (which puts the mended mod in). `say`, a ui.json having
    /// been there (a version before this one ran), opens the window that says so in red. One that will not go (the
    /// old mod writing in a game left open) is tried again at the next start, without turning 主播模式 off or saying
    /// so again; meanwhile `keep_mod` brings the copy in the install in use up to this version.
    fn purge_mods(&mut self, say: bool) {
        if self.view.store {
            return;
        }
        let mut clean = true;
        for found in &self.games {
            if let Err(e) = radar_core::streamer::drop_mod(&found.path, true) {
                eprintln!("old friends mod not taken out of {}: {e}", found.path.display());
                clean = false;
            }
        }
        if !self.saved.mod_told {
            (self.view.prefs.streamer, self.view.purged, self.saved.mod_told) = (false, say, true);
        }
        self.saved.mod_purged = clean;
        self.save();
    }

    fn friends_mod(&mut self) {
        if self.view.store {
            if let Some(i) = self.in_use()
                && self.view.prefs.streamer
                && radar_core::streamer::is_lesta(&self.games[i].path)
            {
                self.view.prefs.streamer = false;
                self.save();
            }
            self.look_at_friends();
            self.bump_scene();
            return;
        }
        let mut kept = Ok(());
        if let Some(i) = self.in_use() {
            let path = self.games[i].path.clone();
            if self.view.prefs.streamer && radar_core::streamer::is_lesta(&path) {
                self.view.prefs.streamer = false;
                self.save();
            }
            kept = crate::friends_mod(&path, self.view.prefs.streamer);
        }
        self.look_at_friends();
        // shortcut: a game folder that will not take it in says nothing; friends then show as numbers, never by name.
        // One that will not let it go says so in red, as 删除 mod does (Gemini's review, 2026-12-18); one that did
        // takes back what was said before (Gemini's second review: it stuck)
        match kept {
            Err(e) if !self.view.prefs.streamer => {
                eprintln!("friends mod not taken out as 主播模式 is off: {e}");
                self.drop_failed = true;
            }
            Err(e) => eprintln!("friends mod not put in for 主播模式: {e}"),
            Ok(()) => self.drop_failed = false,
        }
        self.bump_scene();
    }

    fn look_at_friends(&mut self) {
        self.friends_epoch = self.friends_epoch.wrapping_add(1);
        let game = self.in_use().map(|i| self.games[i].path.as_path());
        let link = game.map_or(radar_core::streamer::Link::Missing, radar_core::streamer::link);
        let show = self.view.prefs.streamer || link == radar_core::streamer::Link::Unsupported;
        self.friends = (show.then_some(link), self.now);
        let check_mod = if self.view.store { radar_core::streamer::mod_in_latest } else { radar_core::streamer::mod_in };
        self.mod_in = game.is_some_and(check_mod);
        // said until the mod is gone after all (taken out by hand, or by the game closed and 删除 mod again), as far as
        // can be seen: a folder that cannot be looked into keeps it said. With 主播模式 on the mod is meant to be in
        self.drop_failed &= !self.view.prefs.streamer && game.is_some_and(radar_core::streamer::mod_maybe_in);
        self.bump_scene();
    }

    /// Background refresh of 主播模式's friends mod state for `tick()`; stays synchronous in unit tests (`post` is None).
    fn poll_friends(&mut self) {
        let Some((post, waker)) = self.post.clone() else {
            self.look_at_friends();
            return;
        };
        self.friends.1 = self.now;
        if self.friends_checking.swap(true, Ordering::AcqRel) {
            return;
        }
        let game = self.in_use().map(|i| self.games[i].path.clone());
        let streamer = self.view.prefs.streamer;
        let store = self.view.store;
        let epoch = self.friends_epoch;
        let prev_friends = self.friends.0;
        let prev_mod_in = self.mod_in;
        let prev_drop_failed = self.drop_failed;
        let flag = self.friends_checking.clone();
        std::thread::spawn(move || {
            if let Some(news) = check_friends_change(game, streamer, store, epoch, prev_friends, prev_mod_in, prev_drop_failed) {
                let _ = post.send(news);
                waker.wake();
            }
            flag.store(false, Ordering::Release);
        });
    }

    fn bare(port: u16, measure: Box<dyn TextMeasure>, news: Receiver<News>, post: Option<(Sender<News>, Waker)>, saved: Saved) -> Self {
        Self {
            port,
            news,
            post,
            want_recent: Arc::default(),
            brief_until: 0.0,
            selection: Arc::default(),
            period_seq: 0,
            account: saved.prefs.all_accounts.then_some(ALL),
            measure,
            live: Model::default(),
            history: None,
            history_revision: None,
            recent: None,
            hist_days: Vec::new(),
            opened: None,
            playback: None,
            replay: String::new(),
            replay_at: None,
            replaying: Arc::default(),
            replay_target: None,
            replay_return: None,
            battle_replay_err: None,
            scrubbing: false,
            font_drag: None,
            release: None,
            owed: false,
            hinted: None,
            hint_at: None,
            hint_from: None,
            hint_want: None,
            #[cfg(test)]
            last_check_want: None,
            #[cfg(test)]
            checks: 0,
            #[cfg(test)]
            check_hook: false,
            #[cfg(test)]
            open_hook: false,
            #[cfg(test)]
            opened_urls: RefCell::default(),
            #[cfg(test)]
            data_dir_override: None,
            #[cfg(test)]
            backup_hook: None,
            #[cfg(test)]
            restarts: 0,
            #[cfg(test)]
            restart_ok: true,
            #[cfg(test)]
            zoomed_override: None,
            #[cfg(test)]
            starts_override: None,
            #[cfg(test)]
            asked: Default::default(),
            counting: Vec::new(),
            sevens: Default::default(),
            asking: Default::default(),
            ship_modes: Default::default(),
            lineup_generation: 0,
            asking_modes: Default::default(),
            view: View {
                prefs: saved.prefs,
                mini_open: saved.mini,
                figs_new: !saved.figs_clicked,
                size: (saved.width.max(MIN.0), saved.height.unwrap_or(SIZE.1).max(MIN.1)),
                scale: 1.0,
                ui_scale: if saved.ui_scale > 0.0 { saved.ui_scale } else { 1.0 },
                hotkeys: [saved.hotkey_toggle, saved.hotkey_switch],
                ..Default::default()
            },
            own: false,
            layout_at: None,
            layout_looked: f64::NEG_INFINITY,
            layout_checking: Arc::default(),
            layout_epoch: 0,
            layout_pending: None,
            games: Vec::new(),
            game_rows: Vec::new(),
            game_pick: String::new(),
            picking: Arc::default(),
            friends: (None, 0.0),
            friends_checking: Arc::default(),
            friends_epoch: 0,
            mod_in: false,
            drop_failed: false,
            backup: Default::default(),
            backing: Arc::default(),
            log_note: String::new(),
            notes: Notes::default(),
            book_index: RefCell::default(),
            note_writer: None,
            note_seq: 0,
            note_acked: 0,
            note_at: 0,
            note_saved: None,
            note_import: [0; 2],
            book_open: Vec::new(),
            book: None,
            drop_tag: None,
            quick: None,
            tag_drag: None,
            noting: Arc::default(),
            contacts: String::new(),
            watchlist: String::new(),
            watchlist_picking: Arc::default(),
            found: Vec::new(),
            found_targets: Vec::new(),
            found_from: ImportFrom::Contacts,
            found_rev: 0,
            found_revs: 0,
            found_said: String::new(),
            found_failed: false,
            saving: Vec::new(),
            failed: Vec::new(),
            mod_at: String::new(),
            feedback_open: false,
            feedback_draft: String::new(),
            feedback_before_edit: None,
            feedback_status: FeedbackStatus::Idle,
            feedback_remaining: radar_core::feedback::DAILY_LIMIT,
            feedback_quota_day: String::new(),
            feedback_day_checked: f64::NEG_INFINITY,
            feedback_live: std::sync::Arc::default(),
            feedback_hwnd: Arc::default(),
            note_hwnd: Arc::default(),
            feedback_seq: 0,
            feedback_edit_seq: None,
            replies: Vec::new(),
            replies_read_floor: std::collections::HashMap::new(),
            font_list: Vec::new(),
            font_list_lang: None,
            replies_receipt_at: None,
            marks: Marks::default(),
            explained: None,
            pending: None,
            kept: None,
            now: 0.0,
            pointer: None,
            pressed: None,
            held: None,
            rest: None,
            ops: {
                let scale = if saved.ui_scale > 0.0 { saved.ui_scale } else { 1.0 };
                let mut ops = vec![Op::Scale(scale), Op::Framed(saved.width.max(MIN.0), saved.height.unwrap_or(SIZE.1).max(MIN.1))];
                if let Some(b) = saved.hotkey_toggle {
                    ops.push(Op::RegisterHotKey { id: HK_TOGGLE, modifiers: b.modifiers, vk: b.vk });
                }
                if let Some(b) = saved.hotkey_switch {
                    ops.push(Op::RegisterHotKey { id: HK_SWITCH, modifiers: b.modifiers, vk: b.vk });
                }
                ops
            },
            mini_win: None,
            mini_hover: None,
            raised: false,
            clock_sync: None,
            dirty_save_at: None,
            last_battle_tab: Tab::Focus,
            last_framed_size: (saved.width.max(MIN.0), saved.height.unwrap_or(SIZE.1).max(MIN.1)),
            fed: None,
            hits: RefCell::default(),
            tips: RefCell::default(),
            bars: Cell::default(),
            heights: Cell::default(),
            spinning: Cell::new(false),
            bar_hint: Cell::new(false),
            motion: RefCell::default(),
            scene_gen: 0,
            fonts_asked: Vec::new(),
            scene_cache: RefCell::new(None),
            saved,
        }
    }

    /// Reconcile optimistic reads only against a fresh poll, never a late POST snapshot.
    fn receipts_due(&mut self, items: &[radar_core::feedback::ReplyEntry], now: std::time::Instant) -> Vec<(String, u32)> {
        if self.replies_receipt_at.is_some_and(|at| now.duration_since(at).as_secs() < 60) {
            return Vec::new();
        }
        let due: Vec<_> = items.iter()
            .filter(|it| it.unread && self.replies_read_floor.get(&it.id) == Some(&it.rev))
            .map(|it| (it.id.clone(), it.rev))
            .collect();
        if !due.is_empty() {
            self.replies_receipt_at = Some(now);
        }
        due
    }

    /// Asks the server for something once, on a thread of its own.
    fn fetch(&self, what: impl FnOnce(u16) -> Option<News> + Send + 'static) {
        let Some((post, waker)) = self.post.clone() else { return };
        let port = self.port;
        std::thread::spawn(move || {
            if let Some(news) = what(port) {
                let _ = post.send(news);
                waker.wake();
            }
        });
    }

    /// Has the server work out of 胜率解读 what is on show and no more, once a battle is on.
    fn explain(&mut self) {
        let deep = self.view.tab == Tab::Focus && self.opened.is_none() && self.view.why.is_some_and(view::WhyTab::deep);
        let level = if self.view.prefs.why { 1 + u8::from(deep) } else { 0 };
        if self.live.battle.is_some() && self.explained != Some(level) {
            self.explained = Some(level);
            self.fetch(move |port| explain(port, level));
        }
    }

    /// The catalogue can re-sort a team while a row is expanded. Rebind it before installing
    /// the new rows. Until the account arrives, only a unique name and ship can identify it.
    fn update_roster(&mut self, next: Battle) {
        let mut ask = false;
        if self.opened.is_none() && (self.view.tab == Tab::Roster || self.view.open.is_some()) {
            let old = self.live.battle.as_ref();
            let same = |a: &crate::battle::Player, b: &crate::battle::Player| {
                a.ship.lesta == b.ship.lesta && a.is_self == b.is_self
                    && (a.ship.id.is_empty() || a.ship.id == b.ship.id)
                    && match &a.account_id {
                        Some(id) => b.account_id.as_ref() == Some(id),
                        None => !a.name.is_empty() && a.name == b.name,
                    }
            };
            let was = self.view.open;
            self.view.open = was.and_then(|(enemy, row)| {
                let old = old.filter(|b| b.date_time == next.date_time)?;
                let before = if enemy { &old.enemies } else { &old.allies };
                let after = if enemy { &next.enemies } else { &next.allies };
                let p = before.players.get(row)?;
                if before.players.iter().filter(|q| same(p, q)).count() != 1 {
                    return None;
                }
                let mut matches = after.players.iter().enumerate().filter(|(_, q)| same(p, q));
                let (i, q) = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                // Ask on the transition only. Ordinary updates must not keep retrying a failed query.
                ask = q.account_id.is_some() && q.status != "hidden"
                    && (p.account_id.is_none() || p.status == "hidden" || (p.ship.id.is_empty() && !q.ship.id.is_empty()));
                Some((enemy, i))
            });
            if self.view.open.is_none() {
                self.view.note_all = false;
            }
            let moved = old.is_none_or(|old| {
                [(&old.allies, &next.allies), (&old.enemies, &next.enemies)].iter().any(|(a, b)| {
                    a.players.len() != b.players.len() || a.players.iter().zip(&b.players).any(|(p, q)| !same(p, q))
                })
            });
            if moved || was != self.view.open {
                // A hit or a press from the previous layout must not operate on its replacement.
                self.hits.borrow_mut().clear();
                self.pressed = None;
            }
        }
        self.live.battle = Some(next);
        self.sevens_in();
        if ask && let Some((enemy, row)) = self.view.open {
            self.ask_seven(enemy, row);
        }
    }

    /// On-demand per-ship division modes of the opened player of the battle on show, and his 近7天 in the live one alone
    fn ask_seven(&mut self, enemy: bool, row: usize) {
        let Some(b) = self.model().battle.as_ref() else { return };
        let Some(p) = (if enemy { &b.enemies } else { &b.allies }).players.get(row) else { return };
        if p.status == "hidden" { return; }
        let Some(id) = p.account_id.clone() else { return };
        let region = b.region.clone();
        let ship_id = (!p.ship.id.is_empty()).then(|| p.ship.id.clone());
        let want_seven = self.opened.is_none() && self.view.prefs.yuyuko && !self.sevens.contains_key(&id) && self.asking.insert(id.clone());
        let want_modes = ship_id.as_ref().is_some_and(|sid| {
            let key = (id.clone(), sid.clone());
            !self.ship_modes.contains_key(&key) && self.asking_modes.insert(key)
        });
        // a battle opened again shows what is already known
        self.sevens_in();
        if !want_seven && !want_modes {
            return;
        }
        let query = SevenQuery { generation: self.lineup_generation, id, ship_id: ship_id.filter(|_| want_modes), yuyuko: want_seven };
        self.fetch(move |port| Some(seven(port, query, region)));
    }

    /// Puts the 近7天 answers into the live rows, and the per-ship mode ones into those and the opened battle's.
    fn sevens_in(&mut self) {
        let opened = self.opened.as_mut().and_then(|o| o.1.battle.as_mut());
        for (live, b) in [(true, self.live.battle.as_mut()), (false, opened)] {
            let Some(b) = b else { continue };
            for p in b.allies.players.iter_mut().chain(&mut b.enemies.players) {
                let Some(id) = p.account_id.as_deref() else { continue };
                if p.status == "hidden" {
                    p.ship_modes = None;
                    continue;
                }
                if let Some(modes) = self.ship_modes.get(&(id.to_string(), p.ship.id.clone())) {
                    p.ship_modes.get_or_insert_default().merge_details(modes);
                }
                p.pending.retain(|w| w != "seven" && w != "ship_modes");
                if self.asking_modes.contains(&(id.to_string(), p.ship.id.clone())) {
                    p.pending.push("ship_modes".into());
                }
                if live {
                    p.recent = self.sevens.get(id).cloned().flatten();
                    if self.asking.contains(id) {
                        p.pending.push("seven".into());
                    }
                }
            }
        }
        self.bump_scene();
    }

    /// Opens the after-update window when upgrading to a version with release notes to show; otherwise marks this
    /// version seen so the check does not stay pending when there is nothing to show. The pictures stay for 更新日志 till
    /// the next version's first start, which is here (user, 2026-12-24: "下个版本更新的时候再清掉那些图").
    fn init_news(&mut self, had: bool, running: &str) {
        if let Some(prev) = after_update(had, &self.saved.seen, running) {
            self.view.news = Some(prev);
            self.view.fold = u64::MAX;
            self.view.log = Scroll::default();
            let entries = view::news_entries(prev, running);
            self.fetch(move |_| {
                let dir = crate::news::dir();
                crate::news::clean(&view::OWN_LOG, &entries, &dir);
                crate::news::fetch(&entries, &dir).then_some(News::Pictures)
            });
        } else if self.saved.seen != running {
            // this version's own may be there all the same: the settings lost, or an older exe run on a newer one's data
            let entries = view::news_entries("", running);
            self.fetch(move |_| {
                crate::news::clean(&view::OWN_LOG, &entries, &crate::news::dir());
                None
            });
            self.saved.seen = running.into();
            self.save();
        }
    }

    /// The MiSans of the language on show: drawn with at once when an earlier start fetched it, else fetched, once a run.
    fn want_font(&mut self) {
        let Some(font) = crate::misans::wanted() else { return };
        let dir = crate::misans::dir();
        if !font.load(&dir) && !self.fonts_asked.contains(&font.family) {
            self.fonts_asked.push(font.family);
            self.fetch(move |_| font.fetch(&dir).then_some(News::Font(font)));
        }
    }

    /// 更新日志 at the foot of the left column: every release's notes, the newest open. An older release's pictures are
    /// there only if they still are in the folder; this version's are fetched again if any is missing.
    fn look_back(&mut self) {
        self.view.fold = 1;
        self.fetch(|_| {
            let dir = crate::news::dir();
            let kept = crate::news::fetch_over(&view::OWN_LOG.iter().collect::<Vec<_>>(), &dir, &[]);
            let own = crate::news::fetch(&view::news_entries("", update::running()), &dir);
            (kept || own).then_some(News::Pictures)
        });
    }

    /// Opens the before-update window with only the newest release expanded and the list at top.
    fn ask_update(&mut self) {
        self.owed = false;
        self.view.foot = None; // both scroll by `log`
        self.view.update = Update::Asking;
        self.view.fold = 1;
        self.view.log = Scroll::default();
    }

    /// Never in the Store version, whoever asks: a start, the server's hint or a click.
    fn can_check(&self) -> bool {
        !self.view.store && !matches!(self.view.update, Update::Checking | Update::Asking | Update::Loading(_) | Update::Waiting(_) | Update::Broken(update::STUCK) | Update::Failed(update::STUCK))
    }

    /// Whether the server's word that `v` is out (`News::Hint`) is looked into: as at a start (the signature decides),
    /// only with 自动更新 on, only for a version above any told before and above the one found already, and at most
    /// once every `HINT_GAP`, so that a server telling one thing and another cannot set the lines asked over
    #[cfg(test)]
    fn hint_wanted(&self, v: &str) -> bool {
        self.hint_wanted_at(v, std::time::Instant::now())
    }

    /// `now` is the wall's own monotonic clock, not `self.now`: that one stands still while the window is minimized
    /// or idle, and the hint arrives in `woken` before `tick` moves it (s18-c2).
    fn hint_wanted_at(&self, v: &str, now: std::time::Instant) -> bool {
        let found = self.release.as_ref().is_some_and(|(_, r)| !update::newer(v, &r.version));
        let told = self.hinted.as_deref().is_some_and(|h| !update::newer(v, h));
        let rested = self.hint_at.is_none_or(|at| now.saturating_duration_since(at) >= HINT_GAP);
        // a failed update's window (Broken) stays until the user closes it (Gemini review)
        let broken = matches!(self.view.update, Update::Broken(_));
        self.view.prefs.update && update::newer(v, update::running()) && !found && !told && rested && !broken && self.can_check()
    }

    /// Looks for a newer release, unless that or an update is under way.
    fn check(&mut self) {
        self.check_for(None);
    }

    fn check_for(&mut self, want: Option<String>) {
        if !self.can_check() {
            return;
        }
        #[cfg(test)]
        if self.check_hook {
            self.checks += 1;
            self.last_check_want = want;
            self.hint_from = None;
            self.hint_want = None;
            self.view.update = Update::Checking;
            return;
        }
        if self.post.is_none() {
            return;
        }
        self.hint_from = None;
        self.hint_want = None;
        self.view.update = Update::Checking;
        self.fetch(move |_| Some(News::Checked(update::check(want.as_deref()))));
    }

    /// to the stats release's downloads; it is kept as counted once a line took it.
    fn count(&mut self) {
        let me = self.live.battle.as_ref().and_then(|b| b.allies.players.iter().find(|p| p.is_self)?.account_id.clone());
        let Some(id) = me.filter(|id| self.view.prefs.stats && self.view.prefs.share_asked && !self.saved.counted.contains(id) && !self.counting.contains(id)) else { return };
        self.counting.push(id.clone());
        self.fetch(move |_| Some(News::Counted(id, update::count())));
    }

    /// 现在更新: the new exe is fetched, checked and put in this one's place on a thread of its own.
    fn take(&mut self) {
        if matches!(self.view.update, Update::Loading(_) | Update::Waiting(_) | Update::Broken(update::STUCK) | Update::Failed(update::STUCK)) {
            return;
        }
        let (Some((order, r)), Some((post, waker))) = (self.release.clone(), self.post.clone()) else { return };
        self.view.update = Update::Loading(0);
        std::thread::spawn(move || {
            let tell = |news| {
                let _ = post.send(news);
                waker.wake();
            };
            // a frame for every hundredth of it, not for every packet
            let (step, told) = (r.bytes() / 100, Cell::new(0));
            let taken = update::take(&order, &r, &|got| {
                if got < told.get() || got - told.get() >= step {
                    told.set(got);
                    tell(News::Loaded(got));
                }
            });
            tell(News::Taken(taken));
        });
    }

    /// The new exe is in place: this program makes way for it. Its server goes first, the new one needs the port.
    fn restart(&mut self) {
        self.view.update = Update::Idle;
        let ok = {
            #[cfg(test)]
            {
                let _: fn() -> std::io::Result<()> = update::restart;
                self.restarts += 1;
                self.restart_ok
            }
            #[cfg(not(test))]
            {
                crate::stop();
                update::restart().is_ok()
            }
        };
        if ok {
            return self.ops.push(Op::Quit);
        }
        #[cfg(not(test))]
        if self.own {
            crate::serve(self.port, self.chosen().map(|i| self.games[i].path.as_path()), self.view.prefs);
        }
        self.view.update = Update::Broken(update::STUCK);
    }

    fn data_dir(&self) -> PathBuf {
        #[cfg(test)]
        if let Some(dir) = &self.data_dir_override {
            return dir.clone();
        }
        radar_core::data::dir()
    }

    fn open_url(&self, url: impl Into<String>) {
        let url = url.into();
        #[cfg(test)]
        if self.open_hook {
            self.opened_urls.borrow_mut().push(url);
            return;
        }
        dialog::open_url(url);
    }

    fn open_manual_mod_folder(&self) -> std::io::Result<PathBuf> {
        let dir = contacts::stage_manual(&self.data_dir())?;
        let open_dir = radar_core::data::shell_path(&dir);
        self.open_url(open_dir.display().to_string());
        Ok(open_dir)
    }

    /// A battle is being played: no window about an update comes up over it.
    fn fighting(&self) -> bool {
        self.live.battle.is_some() && !self.live.ended
    }

    fn save(&mut self) {
        self.saved.prefs = self.view.prefs;
        // a setting that cannot be written is only forgotten
        if let (Ok(text), true) = (serde_json::to_string(&self.saved), self.post.is_some()) {
            let _ = kit::platform::write_atomic(&radar_core::data::dir(), "ui", &text);
        }
    }

    /// 导出数据 or 导入数据: the user picks the zip, the server writes it or takes it in, and the row says how it went.
    /// One at a time, on a thread of its own from the dialog on (`dialog::pick`).
    fn back_up(&mut self, import: bool) {
        #[cfg(test)]
        if let Some((post, zip)) = self.backup_hook.clone() {
            return self.back_up_to(import, post, || {}, move |_, _| Some(zip));
        }
        let Some((post, waker)) = self.post.clone() else { return };
        self.back_up_to(import, post, move || waker.wake(), dialog::pick);
    }

    fn back_up_to(&mut self, import: bool, post: Sender<News>, wake: impl Fn() + Send + 'static, pick: impl FnOnce(bool, isize) -> Option<PathBuf> + Send + 'static) {
        if self.backing.swap(true, Ordering::AcqRel) {
            return;
        }
        let (port, owner, backing, lang) = (self.port, dialog::owner(), self.backing.clone(), self.view.prefs.lang);
        let saved = if import { None } else { self.notes_saved() };
        std::thread::spawn(move || {
            crate::lang::set(lang);
            let tell = |news: News| {
                let _ = post.send(news);
                wake();
            };
            if let Some(zip) = pick(import, owner) {
                tell(News::Backup(import, if import { "正在导入…" } else { "正在导出…" }.into(), false));
                tell(run_backup(import, saved, NOTES_WAIT, || backup(port, import, &zip)));
            }
            backing.store(false, Ordering::Release);
        });
    }

    /// Answers once the notes changed so far are in `notes.json`, false when one the window has not heard of failed.
    /// None: none were changed since the start.
    fn notes_saved(&self) -> Option<Receiver<bool>> {
        let writer = self.note_writer.as_ref()?;
        let (tell, saved) = channel();
        writer.send(NoteMsg::Saved { since: self.note_acked, tell });
        Some(saved)
    }

    /// 导出诊断日志: the user picks the text file, and the row says how it went. Shares 导出数据's one-at-a-time.
    fn export_log(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        if self.backing.swap(true, Ordering::AcqRel) {
            return;
        }
        let (owner, backing, lang) = (dialog::owner(), self.backing.clone(), self.view.prefs.lang);
        std::thread::spawn(move || {
            crate::lang::set(lang);
            if let Some(file) = dialog::pick_log(owner) {
                let profile = std::env::var("USERPROFILE").ok();
                let saved = radar_core::runtime_log::export(&radar_core::data::dir(), &file, profile.as_deref());
                let _ = post.send(News::LogExported(log_note(&saved).into()));
                waker.wake();
            }
            backing.store(false, Ordering::Release);
        });
    }

    /// 设置 as an imported backup left them on a machine that had none: in use at once, as if read at the start. The
    /// window stays as it is (its width, the mini panel).
    fn adopt_settings(&mut self) {
        let Some(theirs) = kit::platform::read::<Saved>(&radar_core::data::dir(), "ui", |text| serde_json::from_str(text).ok()) else { return };
        let (was, used) = (self.view.prefs, self.in_use());
        (self.view.prefs, self.saved.prefs, self.saved.game) = (theirs.prefs, theirs.prefs, theirs.game);
        self.word_games();
        if was.hardware_acceleration != theirs.prefs.hardware_acceleration {
            self.apply_hardware_acceleration();
        }
        // the server runs one model and follows one install
        if self.own && ((was.model, crate::correcting(was)) != (theirs.prefs.model, crate::correcting(theirs.prefs)) || self.in_use() != used) {
            crate::serve(self.port, self.chosen().map(|i| self.games[i].path.as_path()), self.view.prefs);
            self.live = Model::default();
        }
        self.bump_scene();
    }

    /// The battle on show: the live one, or one opened from 战绩 or 历史.
    fn model(&self) -> &Model {
        self.opened.as_ref().map_or(&self.live, |o| &o.1)
    }

    /// True if the right-click menu was open.
    fn close_quick(&mut self) -> bool {
        self.bump_scene();
        self.quick.take().is_some()
    }

    fn clear_nav(&mut self) {
        self.quick = None;
        self.motion.get_mut().forget();
        self.bump_scene();
    }

    fn is_zoomed(&self) -> bool {
        #[cfg(test)]
        if let Some(zoomed) = self.zoomed_override {
            return zoomed;
        }
        self.post.as_ref().is_some_and(|(_, w)| w.is_zoomed())
    }

    fn live_starts(&self) -> u64 {
        #[cfg(test)]
        if let Some(starts) = self.starts_override {
            return starts;
        }
        crate::STARTS.load(Ordering::Acquire)
    }

    fn reset_bar_hint(&mut self) {
        self.bar_hint.set(false);
        self.view.bar_hint = false;
    }

    fn hotkey_slots(&self) -> [(i32, Option<HotkeyBind>); 2] {
        [(HK_TOGGLE, self.saved.hotkey_toggle), (HK_SWITCH, self.saved.hotkey_switch)]
    }

    fn set_capturing_hotkey(&mut self, next: Option<usize>) {
        self.transition_hotkey_capture(next, None);
    }

    fn transition_hotkey_capture(&mut self, next: Option<usize>, committed: Option<usize>) {
        let was = self.view.capturing_hotkey;
        if was == next {
            return;
        }
        self.view.capturing_hotkey = next;
        let slots = self.hotkey_slots();
        match (was, next) {
            (None, Some(_)) => {
                for (id, bind) in slots {
                    if bind.is_some() {
                        self.ops.push(Op::UnregisterHotKey(id));
                    }
                }
            }
            (Some(_), None) => {
                // On commit, register the untouched slot first so a duplicate binding conflicts on the newly edited slot;
                // on cancel, keep the previously non-conflicted slot first so ownership and conflict state do not flip.
                let order = match committed {
                    Some(slot) if slot < 2 => [1 - slot, slot],
                    _ if self.view.hotkey_conflict[0] && !self.view.hotkey_conflict[1] => [1, 0],
                    _ => [0, 1],
                };
                for i in order {
                    if let Some(b) = slots[i].1 {
                        self.ops.push(Op::RegisterHotKey { id: slots[i].0, modifiers: b.modifiers, vk: b.vk });
                    }
                }
            }
            _ => {}
        }
    }

    fn go(&mut self, tab: Tab) {
        self.close_period();
        self.layout_pending = None;
        self.reset_bar_hint();
        self.view.nav_menu = false;
        self.view.font_pick = None;
        self.set_capturing_hotkey(None);
        self.dismiss_note_input();
        self.dismiss_feedback_input();
        if matches!(tab, Tab::Focus | Tab::Roster) {
            self.last_battle_tab = tab;
        }
        // a page change still leaving (a row clicked just before) is dropped: this one is the latest
        (self.pending, self.marks.leave) = (None, None);
        if matches!(tab, Tab::Stats | Tab::History | Tab::Settings | Tab::Notebook | Tab::Help) {
            self.close_opened();
        }
        if tab == Tab::Help {
            self.refresh_feedback_quota();
        }
        if tab == Tab::Settings && self.post.is_some() {
            self.relist(); // an install added or removed while the window was open
        }
        if matches!(tab, Tab::Stats | Tab::History) {
            // what was read before stays on show until the new answers are here
            self.fetch_history(self.recent.as_ref().map_or(0, |g| g.answer.history_revision));
            self.marks.grow = Some(self.now);
        }
        if matches!(tab, Tab::Stats | Tab::History | Tab::Settings) {
            self.request_recent();
        }
        let stats = view::Stats { rows: Scroll::default(), ships: Scroll::default(), flash: None, ..self.view.stats };
        self.book_open.clear();
        self.book = None;
        self.drop_tag = None;
        (self.quick, self.tag_drag) = (None, None);
        (self.marks.roster_open, self.marks.help_open, self.marks.book_fold, self.marks.book_open) = (None, None, (None, None), None);
        let mod_ask = self.view.mod_ask.filter(|a| !matches!(a, Ask::DropTag | Ask::DropPerson(_)));
        self.view = View { tab, contribution: None, ship_filter: None, open: None, note_all: false, book_tags: false, tag_drag: None, help: None, help_cat: 0, help_tab: view::HelpTab::Help, topic: None, mod_ask, pane: Scroll::default(), list: Scroll::default(), stats, bar_hint: false, ..self.view };
        self.brief_live();
        self.bump_scene();
    }

    /// Immediate tab switch with directional elastic entrance (0ms leave delay).
    fn switch_tab(&mut self, tab: Tab) {
        if self.view.contribution.is_some() && tab == self.view.tab {
            self.show_contribution(None);
            return;
        }
        if tab == self.view.tab && self.opened.is_none() {
            return;
        }
        let dir = if self.opened.is_some() && matches!(tab, Tab::Stats | Tab::History | Tab::Settings | Tab::Notebook | Tab::Help) {
            -1.0
        } else if tab_order(tab) >= tab_order(self.view.tab) {
            1.0
        } else {
            -1.0
        };
        let side = view::side_color(self.model());
        self.go(tab);
        self.view.fx.dir = dir;
        if view::side_color(self.model()) != side {
            (self.view.fx.side_from, self.marks.side) = (side, Some(self.now));
        }
        self.marks.arrive = Some(self.now);
    }

    /// A change of page: the old one leaves first, then `go` happens.
    fn leave(&mut self, go: Go, dir: f32) {
        self.view.fx.dir = dir;
        if self.marks.leave.is_none() {
            self.marks.leave = Some(self.now);
        }
        self.pending = Some(go);
    }
    fn arrive(&mut self, go: Go) {
        let side = view::side_color(self.model());
        match go {
            Go::Tab(tab) => self.go(tab),
            Go::Open(id) => self.open(id),
            Go::Back => self.back(),
        }
        if view::side_color(self.model()) != side {
            (self.view.fx.side_from, self.marks.side) = (side, Some(self.now));
        }
        self.marks.arrive = Some(self.now);
    }

    fn open(&mut self, id: Id) {
        let Some(past) = self.history.as_ref().and_then(|h| h.iter().find(|p| p.id == id.as_str())) else { return };
        let id = past.id.clone();
        let mut m = Model::of_past(past);
        m.brief = self.recent.as_ref().and_then(|g| g.answer.battles.get(past.recent_id())).cloned();
        let from = self.view.tab;
        self.kept = Some(Kept { ship_filter: self.view.ship_filter, pane: self.view.pane, list: self.view.list, rows: self.view.stats.rows, ships: self.view.stats.ships, topic: self.view.topic });
        self.go(Tab::Focus);
        self.clear_nav();
        self.want_recent.store(true, Ordering::Relaxed);
        (self.view.from, self.view.stats.flash) = (from, Some(Id::of(&id)));
        self.fetch_of(&id, "curve", News::Curve);
        self.fetch_of(&id, "pulls", News::Pulls);
        self.fetch_of(&id, "players", News::Did);
        self.fetch_of(&id, "swings", |id, s| News::Swings(Some(id), 0, s));
        self.fetch_of(&id, "review", News::Review);
        self.opened = Some((id, m));
        self.mark_playing();
        self.bump_scene();
    }

    /// Whether the battle opened from the history is the live one, still running. A log with its result in is over;
    /// so is any other than the live one's, left early or cut off as it may be.
    fn mark_playing(&mut self) {
        let live = self.live.battle.as_ref().filter(|_| !self.live.ended).and_then(Battle::id);
        let live_started = self.live.ended
            || self.live.frame.as_ref().is_some_and(|f| f.sec.is_some() || f.stage == Some(0))
            || !self.live.did.is_empty();
        let Some((id, m)) = self.opened.as_mut() else { return };
        // the list may have the result before the live end frame comes, or without one (the server started again)
        let told = self.history.iter().flatten().any(|p| p.id == *id && (p.result.is_some() || p.duration.is_some()));
        let playing = matches!(m.past, Some((None, None))) && !told && live.as_ref() == Some(id);
        let playing_started = playing && live_started;
        let synced = playing_started && m.did.is_empty() && !self.live.did.is_empty();
        if synced {
            m.did.clone_from(&self.live.did);
            m.named.clone_from(&self.live.named);
        }
        if std::mem::replace(&mut m.playing, playing) != playing
            || std::mem::replace(&mut m.playing_started, playing_started) != playing_started
            || synced
        {
            self.bump_scene();
        }
    }

    /// 录像回放: the user picks a replay, the server finds or makes its log, and it opens at its start. One at a
    /// time, on a thread of its own from the dialog on.
    fn pick_replay(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        if self.replaying.swap(true, Ordering::AcqRel) {
            return;
        }
        let (port, owner, replaying, lang) = (self.port, dialog::owner(), self.replaying.clone(), self.view.prefs.lang);
        let folder = self.in_use().map(|i| self.games[i].path.join("replays"));
        self.replay_target = None;
        prepare_replay(port, post, waker, replaying, lang, move || Some(dialog::pick_replay(owner, folder)?.to_string_lossy().into_owned()));
    }

    /// 录像回放 of the finished battle on show, one at a time with those of 设置.
    fn replay_shown(&mut self, turn: Option<u32>) {
        let target = match &self.opened {
            Some((id, m)) => (id != REPLAY && !m.playing).then(|| id.clone()),
            None => self.ended_id(),
        };
        let Some(id) = target else { return };
        if self.replay_at.is_some() || self.replaying.swap(true, Ordering::AcqRel) {
            return;
        }
        let what = format!("id:{id}");
        (self.battle_replay_err, self.replay_target) = (None, Some(ReplayTarget { id, turn }));
        let Some((post, waker)) = self.post.clone() else { return };
        prepare_replay(self.port, post, waker, self.replaying.clone(), self.view.prefs.lang, move || Some(what));
    }

    /// The live battle's id, once it is over.
    fn ended_id(&self) -> Option<String> {
        self.live.battle.as_ref().filter(|_| self.live.ended).and_then(Battle::id)
    }

    /// A replayed battle comes in: on show at once, with the way back to 设置, or to the battle it was asked for from. Of a
    /// battle the user has left meanwhile it is dropped.
    fn show_replay(&mut self, mut p: Playback) {
        if let Some(ReplayTarget { id, turn }) = self.replay_target.take() {
            let here = match &self.opened {
                Some(o) => o.0 == id,
                None => matches!(self.view.tab, Tab::Focus | Tab::Roster | Tab::Numbers) && self.ended_id().as_ref() == Some(&id),
            };
            // a page change still leaving is one made
            if !here || self.pending.is_some() {
                self.replay.clear(); // it says 已打开
                return self.bump_scene();
            }
            if let Some(to) = turn {
                p.at = f64::from(to.saturating_sub(view::TURN_LEAD)).min(p.end);
                p.preview_turn = Some(to);
            }
            let v = &self.view;
            self.replay_return = Some(ReplayReturn { id, tab: v.tab, open: v.open, note_all: v.note_all, pane: v.pane, side: v.side, flash: v.stats.flash, detail: self.opened.take() });
            // by what it covers now: the same battle may have been opened from 历史 since
            self.view.replay_from = if self.replay_return.as_ref().is_some_and(|r| r.detail.is_some()) { view::ReplayFrom::Detail } else { view::ReplayFrom::After };
            self.go(Tab::Focus);
        } else {
            self.kept = Some(Kept { ship_filter: None, pane: self.view.pane, list: self.view.list, rows: self.view.stats.rows, ships: self.view.stats.ships, topic: self.view.topic });
            self.go(Tab::Focus);
            (self.replay_return, self.view.replay_from) = (None, view::ReplayFrom::Settings);
            self.view.from = Tab::Settings;
        }
        self.clear_nav();
        // a page left open in the live battle that a playback has not
        self.view.why = self.view.why.filter(|t| !t.deep());
        self.opened = Some((REPLAY.into(), p.model()));
        self.playback = Some(p);
        self.bump_scene();
    }

    /// The replayed battle at second `sec`, to the second.
    fn seek(&mut self, sec: f64) {
        let Some(p) = self.playback.as_mut() else { return };
        let at = sec.clamp(0.0, p.end).round();
        if at != p.at || p.preview_turn.is_some() {
            p.preview_turn = None;
            p.at = at;
            self.opened = Some((REPLAY.into(), p.model()));
            // the model is built anew: what was looked up goes in again
            self.sevens_in();
        }
    }

    /// The curve of the replay strip under the pointer at `x`: its hit area is 8 wider than the curve at each side.
    fn scrub(&mut self, x: f32) {
        let area = self.hits.borrow().iter().find(|h| h.1 == Hit::Scrub).map(|h| h.0);
        if let (Some(r), Some(end)) = (area, self.playback.as_ref().map(|p| p.end)) {
            self.seek(f64::from((x - r.x - 8.0) / (r.w - 16.0).max(1.0)) * end);
        }
    }

    /// Updates UI or numeric font weight/size live and steplessly from the slider hit rect (no disk write until pointer up).
    fn drag_font(&mut self, hit: Hit, x: f32) {
        let area = self.hits.borrow().iter().find(|h| h.1 == hit).map(|h| h.0);
        let Some(r) = area else { return };
        let t = ((x - r.x - 8.0) / (r.w - 16.0).max(1.0)).clamp(0.0, 1.0);
        match hit {
            Hit::UiFontWeight => {
                let w = view::UI_FONT_WEIGHT_MIN + (t * f32::from(view::UI_FONT_WEIGHT_MAX - view::UI_FONT_WEIGHT_MIN)).round() as u16;
                self.view.prefs.ui_font_weight = view::clamp_ui_font_weight(w);
            }
            Hit::UiFontSize => {
                let pct = view::FONT_SIZE_MIN + (t * f32::from(view::FONT_SIZE_MAX - view::FONT_SIZE_MIN)).round() as u8;
                self.view.prefs.ui_font_size = view::clamp_font_size(pct);
            }
            Hit::FontWeight => {
                let w = view::FONT_WEIGHT_MIN + (t * f32::from(view::FONT_WEIGHT_MAX - view::FONT_WEIGHT_MIN)).round() as u16;
                self.view.prefs.font_weight = view::clamp_font_weight(w);
            }
            Hit::FontSize => {
                let pct = view::FONT_SIZE_MIN + (t * f32::from(view::FONT_SIZE_MAX - view::FONT_SIZE_MIN)).round() as u8;
                self.view.prefs.font_size = view::clamp_font_size(pct);
            }
            _ => return,
        }
        self.sync_mini();
    }

    /// Asks for `/history/{id}/{what}` once; `news` says what it is when it comes.
    fn fetch_of<T: DeserializeOwned + 'static>(&self, id: &str, what: &'static str, news: fn(String, T) -> News) {
        #[cfg(test)]
        self.asked.borrow_mut().push(format!("{id}/{what}"));
        let id = id.to_string();
        self.fetch(move |port| get(port, &format!("/history/{id}/{what}")).map(|t| news(id, t)));
    }

    /// Asks for the review of the live battle if it is over and `news` says there is something new to tell it by.
    fn review_live(&self, news: bool) {
        if let Some(id) = self.live.battle.as_ref().filter(|_| news && self.live.ended).and_then(Battle::id) {
            self.fetch_of(&id, "review", News::Review);
        }
    }

    /// The first recent row can predate the settlement. Accept its verified support update
    /// without scheduling another review, and stop waiting at the existing deadline.
    fn brief_live(&mut self) {
        let id = self.live.battle.as_ref().filter(|b| self.live.ended && b.mode != "clan").and_then(Battle::id);
        let key = id.as_deref().map(|id| self.history.iter().flatten().find(|p| p.id == id).map_or(id, Past::recent_id));
        if let Some(line) = key.and_then(|id| self.recent.as_ref()?.answer.battles.get(id)) {
            let first = self.live.brief.is_none();
            if first || (line.support.is_some() && self.live.brief.as_ref().is_some_and(|b| b.support.is_none())) {
                self.live.brief = Some(line.clone());
                // Only the first row needs a new comparison against the player's usual results.
                self.review_live(first);
            }
        }
        let awaiting_support = self.live.review.as_ref().and_then(|r| r.awards.as_ref()).is_some_and(|a| a.personal_support)
            && self.live.brief.as_ref().is_some_and(|b| b.support.is_none());
        let waits = id.is_some() && (self.live.brief.is_none() || awaiting_support) && self.now < self.brief_until;
        let page = self.opened.is_some() || matches!(self.view.tab, Tab::Stats | Tab::History | Tab::Settings);
        self.want_recent.store(waits || page, Ordering::Relaxed);
    }

    /// The battle opened, if it is still the one with this id: a slow answer must not land on the battle opened after it.
    fn opened_as(&mut self, id: &str) -> Option<&mut Model> {
        detail(&mut self.opened, &mut self.replay_return).filter(|o| o.0 == id).map(|o| &mut o.1)
    }

    /// Nothing opened over the live battle any more, a playback included.
    fn close_opened(&mut self) {
        (self.opened, self.playback, self.replay_return) = (None, None, None);
        self.view.replay_from = view::ReplayFrom::Settings;
    }

    /// Back to where the battle was opened from, scrolled as it was; its row lights up. From a playback opened from a
    /// battle, back to that battle as it was.
    fn back(&mut self) {
        if let Some(r) = self.replay_return.take() {
            self.close_opened();
            // the live battle may be another one by now
            let same = r.detail.is_some() || self.ended_id().as_ref() == Some(&r.id);
            self.opened = r.detail;
            // an answer that came during the playback
            self.sevens_in();
            self.go(r.tab);
            self.clear_nav();
            if same {
                (self.view.open, self.view.note_all, self.view.pane, self.view.side, self.view.stats.flash) = (r.open, r.note_all, r.pane, r.side, r.flash);
            }
            return;
        }
        let flash = self.view.stats.flash;
        self.go(self.view.from);
        if let Some(k) = self.kept.take() {
            self.view.ship_filter = k.ship_filter;
            (self.view.pane, self.view.list, self.view.stats.rows, self.view.stats.ships, self.view.topic) = (k.pane, k.list, k.rows, k.ships, k.topic);
        }
        self.view.stats.flash = flash;
        self.marks.flash = Some(self.now);
    }

    /// Active mode's summary for the current account (as shown on 战绩).
    fn active_summary(&self) -> Option<&recent::Summary> {
        let g = self.recent.as_ref()?;
        let mode = view::active_mode(self.view.mode, &view::stats_mode_segments(&g.answer));
        g.answer.summary_for(mode.key())
    }

    /// Mode actually highlighted on the current page (accounting for per-page fallback).
    fn shown_mode(&self) -> recent::BattleMode {
        match self.view.tab {
            Tab::Stats => self.recent.as_ref().map_or(self.view.mode, |g| view::active_mode(self.view.mode, &view::stats_mode_segments(&g.answer))),
            Tab::History => view::active_mode(self.view.mode, &view::mode_segments(&self.lists())),
            _ => self.view.mode,
        }
    }

    /// A new list starts at the top. Discard targets from the previous paint.
    fn filter_history(&mut self, filter: Option<view::ShipFilter>) {
        if self.view.ship_filter == filter { return; }
        self.view.ship_filter = filter;
        self.view.stats.flash = None;
        (self.view.pane, self.view.list) = Default::default();
        self.reset_bar_hint();
        self.pressed = None;
        self.hits.borrow_mut().clear();
        self.tips.borrow_mut().clear();
        self.bump_scene();
    }

    /// An account or mode change invalidates the saved list under a detail as well.
    fn forget_ship_filter(&mut self) {
        self.filter_history(None);
        if self.kept.is_some_and(|k| k.ship_filter.is_some()) {
            self.kept = None;
        }
    }

    /// Switches the session-only mode shared by 战绩 and 历史.
    fn set_mode(&mut self, mode: recent::BattleMode) {
        if self.view.mode == mode {
            return;
        }
        self.view.mode = mode;
        self.forget_ship_filter();
        (self.view.stats.day, self.view.stats.shown, self.view.stats.pick) = (None, None, None);
        (self.view.pane, self.view.list, self.view.stats.rows, self.view.stats.ships) = Default::default();
        self.reset_bar_hint();
        self.view.stats.day_page = 0;
        self.view.stats.open = [false; 2];
        self.view.stats.flash = None;
        if mode == recent::BattleMode::Clan && matches!(self.view.stats.sort, Some((recent::By::Pr, _))) {
            self.view.stats.sort = None;
        }
        (self.marks.out, self.marks.marker) = (None, None);
        (self.marks.enter, self.marks.grow) = (Some(self.now), Some(self.now));
    }

    /// Falls back to a mode with battles when the current account has none in `self.view.mode`.
    fn sync_mode(&mut self) {
        let hist = view::mode_segments(&self.lists());
        let stats = self.recent.as_ref().map_or_else(Vec::new, |g| view::stats_mode_segments(&g.answer));
        if hist.iter().any(|(m, _)| *m == self.view.mode) || stats.iter().any(|(m, _)| *m == self.view.mode) {
            return;
        }
        let next = view::active_mode(self.view.mode, if !hist.is_empty() { &hist } else { &stats });
        if next != self.view.mode {
            self.set_mode(next);
        }
    }

    /// The rows of the day list, top down: the total, then the days newest first.
    fn day_index(&self, day: Option<Day>) -> f32 {
        let Some(day) = day else { return 0.0 };
        if !self.shows_daily_list() {
            return 1.0; // History opens just the total and this day.
        }
        self.active_summary().and_then(|s| s.days.keys().rev().position(|k| k == day.as_str()))
            .map_or(0.0, |i| (i % view::stats::DAYS_PER_PAGE + 1) as f32)
    }

    fn pick_day(&mut self, day: Option<Day>) {
        if self.view.stats.day == day {
            return;
        }
        let target_from = self.day_index(self.view.stats.day);
        self.view.fx.marker_from = if let Some(t) = self.marks.marker
            && ((self.now - t) as f32) < view::anim::DAY_MARKER_D
        {
            let k = view::anim::ease_at(&view::anim::DAY_MARKER, (self.now - t) as f32, view::anim::DAY_MARKER_D);
            self.view.fx.marker_from + (target_from - self.view.fx.marker_from) * k
        } else {
            target_from
        };
        self.view.stats.day = day;
        self.sync_day_page();
        self.view.stats.pick = None;
        self.reset_bar_hint();
        self.marks.marker = Some(self.now);
        self.marks.out = Some(self.now);
    }

    fn current_now(&self) -> f64 {
        self.clock_sync.map_or(self.now, |(base, at)| base + at.elapsed().as_secs_f64())
    }

    fn apply_hardware_acceleration(&self) {
        kit::renderer::set_hardware_acceleration(self.view.prefs.hardware_acceleration);
        self.sync_mini();
    }

    /// Draws the mini window anew, if anything on it changed.
    fn sync_mini(&self) {
        let Some(win) = &self.mini_win else { return };
        let mini = View {
            prefs: self.view.prefs,
            locked: self.saved.locked,
            hover: self.mini_hover,
            fx: self.view.fx,
            update: self.view.update,
            size: (self.saved.mini_width(), view::mini_size(&self.view.prefs.mini).1),
            scale: win.scale_now(),
            ..Default::default()
        };
        let page = view::mini(&self.live, &mini, self.measure.as_ref());
        win.set_content_height(page.wanted);
        let fx = &self.view.fx;
        let every = [
            (fx.alert.min(fx.sinker) < view::ALERT_PULSE.0).then_some(16),
            // twice as often as it turns: a tick a little late still shows each turn
            fx.volatile.is_finite().then_some((view::BLINK * 500.0) as u32),
            (!self.saved.locked && fx.lock.is_finite()).then(|| view::lock_wait(fx.lock)),
        ];
        let every = every.into_iter().flatten().min().unwrap_or(0);
        win.update(page.scene, page.hits, every);
    }

    /// The mini window as it was left. One that cannot be made counts as closed: 小窗 in the tab bar tries again.
    fn open_mini(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        let high = view::mini_size(&self.view.prefs.mini).1;
        self.mini_win = MiniWin::open(self.saved.mini_pos, (self.saved.mini_width(), high), self.saved.mini_scale(), self.view.ui_scale, post, waker);
        self.sync_mini();
        match &self.mini_win {
            Some(win) => win.show(self.saved.locked),
            None => {
                eprintln!("the mini window could not be made");
                (self.saved.mini, self.view.mini_open) = (false, false);
            }
        }
    }

    /// 小窗 opened or closed. The big window stays as it is (user, 2026-12-23: "改成独立的吧", "大窗和小窗不用联动了").
    fn mini(&mut self, on: bool) {
        (self.saved.mini, self.view.mini_open) = (on, on);
        (self.mini_win, self.mini_hover) = (None, None);
        if on {
            self.open_mini();
        }
        // the word in the tab bar changes, and the tabs may move with it
        self.clear_nav();
        self.save();
    }

    /// The big window over the game, or put away when it is in sight already: the hotkey (user, 2026-12-23:
    /// "快捷键改成呼出大窗"). The mini window stays as it is.
    fn call_up(&mut self) {
        let big = summon::window();
        if let Some(hwnd) = big.filter(|h| summon::in_sight(*h)) {
            self.raised = false;
            return summon::put_away(hwnd);
        }
        // called up in a battle it is on that battle, not on 设置 or an old one from 历史
        if self.fighting() && (self.opened.is_some() || !matches!(self.view.tab, Tab::Focus | Tab::Roster | Tab::Numbers)) {
            self.close_opened();
            self.go(self.last_battle_tab);
        }
        if let Some(hwnd) = big {
            summon::raise(hwnd);
            self.raised = true;
            if let Some(win) = &self.mini_win {
                win.on_top();
            }
        }
    }

    /// The roster's layout as `layout.json` has it now, when it changed since it was last read or written here: the
    fn reread_layout(&mut self) {
        let at = std::fs::metadata(radar_core::data::dir().join(format!("{}.json", Layout::FILE))).and_then(|m| m.modified()).ok();
        if at != self.layout_at {
            self.apply_layout(at, Layout::read());
        }
    }

    fn look_at_layout(&mut self) {
        if self.post.is_some() && self.now - self.layout_looked >= 1.0 {
            self.layout_looked = self.now;
            self.poll_layout();
        }
    }

    /// Background check of `layout.json` for `look_at_layout()`; posts `News::Layout` only when `modified()` changed.
    fn poll_layout(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        if self.layout_checking.swap(true, Ordering::AcqRel) {
            return;
        }
        let prev_at = self.layout_at;
        let epoch = self.layout_epoch;
        let flag = self.layout_checking.clone();
        std::thread::spawn(move || {
            let at = std::fs::metadata(radar_core::data::dir().join(format!("{}.json", Layout::FILE))).and_then(|m| m.modified()).ok();
            if at != prev_at {
                let layout = Layout::read();
                let _ = post.send(News::Layout { epoch, at, layout });
                waker.wake();
            }
            flag.store(false, Ordering::Release);
        });
    }

    fn apply_layout(&mut self, at: Option<std::time::SystemTime>, layout: Option<Layout>) {
        self.layout_at = at;
        if let Some(l) = layout {
            self.view.prefs.set_layout(l);
            self.clear_nav();
            self.bump_scene();
            self.sync_mini(); // as high as its bands now need
        }
    }
    /// One-shot migration for existing users: switch `layout.json` to 海猴式 once, keeping `figs`, `figs_live`, `mini`.
    fn migrate_ape_default(&mut self) {
        if self.saved.ape_default_v1 {
            return;
        }
        if self.write_layout_of(Layout { ape: true, ..self.view.prefs.layout() }) {
            self.view.prefs.ape = true;
            self.saved.ape_default_v1 = true;
            self.save();
        }
    }

    /// One-shot too: a layout.json from before 沉没风险 gets its band at the end; taken out, it stays out.
    fn migrate_sink_band(&mut self) {
        if self.saved.sink_band_v1 {
            return;
        }
        let mut layout = self.view.prefs.layout();
        let mini = &mut layout.mini;
        if !mini.contains(&Some(Band::Sink))
            && let Some(free) = mini.iter_mut().find(|b| b.is_none())
        {
            *free = Some(Band::Sink);
        }
        if self.write_layout_of(layout) {
            // as one saved from the page: a mini on show grows by the band
            self.apply_layout(self.layout_at, Some(layout));
            self.saved.sink_band_v1 = true;
            self.save();
        }
    }

    /// One-shot too (user, 2026-12-31: "如果一个用户没有设置过界面那么pr默认为船+人的综合评分，设置过就按照老设置显示"): who
    /// never saved the layout page, which has always written `group`, nor picked figures before there was one gets 综合实力.
    fn migrate_score(&mut self) {
        if self.saved.score_v1 {
            return;
        }
        let mut layout = self.view.prefs.layout();
        if layout.group.is_none() {
            let picked = layout.figs != view::FIGS && layout.figs != view::ship_first();
            layout.score = if picked { view::Rating::Ship } else { view::Rating::Strength };
        }
        if self.write_layout_of(layout) {
            self.view.prefs.score = layout.score;
            self.saved.score_v1 = true;
            self.save();
        }
    }

    fn write_layout(&mut self) {
        self.write_layout_of(self.view.prefs.layout());
    }

    fn write_layout_of(&mut self, layout: Layout) -> bool {
        // as `save`: a window under test writes nothing
        if self.post.is_none() {
            return true;
        }
        let ok = layout.write().is_ok();
        if ok {
            self.layout_epoch = self.layout_epoch.wrapping_add(1);
            self.layout_at = std::fs::metadata(radar_core::data::dir().join(format!("{}.json", Layout::FILE))).and_then(|m| m.modified()).ok();
        }
        ok
    }

    fn take_layout_port(&mut self) -> Option<u16> {
        let (launch, deadline) = self.layout_pending?;
        if self.now >= deadline || self.pending.is_some() || launch != crate::STARTS.load(Ordering::Acquire) {
            self.layout_pending = None;
            return None;
        }
        let port = crate::server_port(self.port)?;
        self.layout_pending = None;
        Some(port)
    }

    fn open_layout_if_ready(&mut self) {
        if let Some(port) = self.take_layout_port() {
            // the window's size, for the page to say what does not fit in it
            let (prefs, (w, h)) = (&self.view.prefs, self.view.size);
            dialog::open_url(format!("http://127.0.0.1:{port}/layout?key={}&lang={}&dark={}&w={w:.0}&h={h:.0}", layout_key(), prefs.lang.code(), u8::from(prefs.dark)));
        }
    }

    fn estimate_contribution(&mut self) {
        use radar_core::research::contribution::local::{Ship, calculate};
        let generation = self.view.estimate.generation.wrapping_add(1);
        self.view.estimate = Default::default();
        self.view.estimate.generation = generation;
        let Some(pick) = self.view.contribution else { return };
        let m = self.model();
        let Some(panel) = m.review.as_ref().and_then(|r| r.contribution.as_ref()).filter(|p| p.packet.is_some()) else { return };
        let Some(b) = m.battle.as_ref().filter(|b| b.mode == "pvp") else { return };
        let Some(id) = b.id() else { return };
        let Some(ships) = panel.rows.iter().map(|row| {
            let p = b.player(row.account)?;
            (!p.is_bot() && !p.ship.lesta && p.ship.stand_in.is_none()).then(|| Ship {tier:p.ship.tier, kind:p.ship.kind.clone()})
        }).collect::<Option<Vec<_>>>() else { return };
        // Recovered battles may have a different log stamp. Follow the same replay
        // directories as the review, and require its exact settlement digest in core.
        let id = self.history.iter().flatten().find(|p| p.id == id).map_or(id, |p| p.recent_id().to_owned());
        let mut dirs = Vec::with_capacity(2);
        if let Some(i) = self.in_use() {
            dirs.push(self.games[i].path.join("replays"));
        }
        dirs.push(self.data_dir().join("model").join("replays"));
        let panel = panel.clone();
        self.view.estimate.waiting = true;
        self.fetch(move |_| Some(News::Contribution(generation, calculate(&dirs, &id, &panel, &ships, pick.account, generation))));
    }

    fn show_contribution(&mut self, pick: Option<view::ContributionPick>) {
        if let Some(p) = pick {
            if !matches!(self.view.tab, Tab::Roster | Tab::Focus) || !view::accepts_contribution(self.model(), p) { return; }
            if self.view.contribution == pick { return; }
            if self.view.contribution.is_none() { self.view.contribution_from = self.view.pane; }
            self.view.pane = Scroll::default();
        } else if self.view.contribution.is_some() {
            self.view.pane = self.view.contribution_from;
        }
        self.view.contribution = pick;
        self.estimate_contribution();
        self.view.hover = None;
        self.view.tip = None;
        self.rest = None;
        self.reset_bar_hint();
        self.bump_scene();
    }

    fn click(&mut self, hit: Hit) {
        // an idle window has no ticks: a motion begins now, not when the last frame was drawn
        self.now = self.current_now();
        self.bump_scene();
        if !matches!(hit, Hit::PeriodToggle | Hit::PeriodDays(_) | Hit::PeriodCustom) {
            self.close_period();
        }
        let quick = self.quick.take();
        if hit != Hit::NavMore {
            self.view.nav_menu = false;
        }
        if !matches!(hit, Hit::HotkeyRecord(_) | Hit::HotkeyClear(_)) {
            self.set_capturing_hotkey(None);
        }
        match hit {
            Hit::NavMore => {
                self.view.nav_menu = !self.view.nav_menu;
            }
            Hit::NavDismiss => {
                self.view.nav_menu = false;
            }
            Hit::QuickTag(i) => {
                if let Some(q) = quick
                    && let Some(tag) = self.offered(i)
                {
                    self.tick_tag(&q.account, &q.name, tag);
                }
            }
            Hit::UiScale(pct) => {
                let scale = f32::from(pct) / 100.0;
                self.saved.ui_scale = scale;
                self.view.ui_scale = scale;
                self.bump_scene();
                self.ops.push(Op::Scale(scale));
                if let Some(win) = &self.mini_win {
                    win.set_global_scale(scale);
                }
                self.sync_mini();
                self.save();
            }
            Hit::HotkeyRecord(slot) if slot < 2 => {
                let next = if self.view.capturing_hotkey == Some(slot) { None } else { Some(slot) };
                self.set_capturing_hotkey(next);
            }
            Hit::HotkeyClear(slot) if slot < 2 => {
                self.view.hotkeys[slot] = None;
                self.view.hotkey_conflict[slot] = false;
                let id = if slot == 0 {
                    self.saved.hotkey_toggle = None;
                    HK_TOGGLE
                } else {
                    self.saved.hotkey_switch = None;
                    HK_SWITCH
                };
                self.set_capturing_hotkey(None);
                self.ops.push(Op::UnregisterHotKey(id));
                self.save();
            }
            Hit::HotkeyRecord(_) | Hit::HotkeyClear(_) => {
                self.set_capturing_hotkey(None);
            }
            // ShellExecuteW hands a URL to the default browser with no console flash; the page saves with the server's key
            Hit::Figs => {
                if std::mem::take(&mut self.view.figs_new) {
                    self.saved.figs_clicked = true;
                    self.save();
                }
                self.layout_pending = Some((crate::STARTS.load(Ordering::Acquire), self.now + crate::PORT_WAIT.as_secs_f64()));
                self.open_layout_if_ready();
            }
            Hit::Tab(tab) => self.switch_tab(tab),
            Hit::Topic(topic) => {
                (self.view.topic, self.view.pane) = (topic, Scroll::default());
                if topic == Some(view::Topic::Display) {
                    self.ensure_font_list();
                }
                self.reset_bar_hint();
            }
            Hit::Player(enemy, row) => {
                let this = Some((enemy, row));
                self.view.open = if self.view.open == this { None } else { this };
                self.view.note_all = false;
                self.reset_bar_hint();
                if self.view.open.is_some() {
                    self.marks.roster_open = Some(self.now);
                    self.ask_seven(enemy, row);
                }
            }
            Hit::Section(i) => {
                self.view.sections ^= 1 << i;
                self.marks.section = (Some(i), Some(self.now));
                self.reset_bar_hint();
            }
            Hit::Retry => self.fetch(|port| {
                ask(port, "POST /refresh");
                None
            }),
            Hit::Open(id) => {
                if self.history.as_ref().is_some_and(|h| h.iter().any(|p| p.id == id.as_str())) {
                    self.leave(Go::Open(id), 1.0);
                }
            }
            Hit::Back => self.leave(Go::Back, -1.0),
            Hit::PeriodToggle => {
                if self.view.tab == Tab::Stats {
                    if self.view.stats.period_open {
                        self.close_period();
                    } else {
                        self.view.stats.period_open = true;
                        self.reset_bar_hint();
                    }
                }
            }
            Hit::PeriodDays(days) => self.select_period(days),
            Hit::PeriodCustom => self.edit_period(),
            Hit::DayPage(page) => self.turn_day_page(page),
            Hit::Day(day) => self.pick_day(day),
            Hit::DayLink(day) => {
                let s = &mut self.view.stats;
                (s.day, s.shown, s.pick) = (Some(day), Some(day), None);
                self.sync_day_page();
                self.leave(Go::Tab(Tab::Stats), 1.0);
            }
            Hit::Pick(id) => {
                let s = &mut self.view.stats;
                s.pick = if s.pick == Some(id) { None } else { Some(id) };
                self.reset_bar_hint();
                self.marks.pick = Some(self.now);
            }
            Hit::Fold(table) => {
                let i = usize::from(table == Table::Ships);
                self.view.fx.fold[i].1 = self.heights.get()[i];
                self.view.stats.open[i] = !self.view.stats.open[i];
                self.marks.fold[i] = Some(self.now);
                if !self.view.stats.open[i] {
                    let s = &mut self.view.stats;
                    *if table == Table::Rows { &mut s.rows } else { &mut s.ships } = Scroll::default();
                }
                self.reset_bar_hint();
            }
            // The visible rows still belong to the previous period.
            Hit::ShipHistory(_) if self.view.pending_days.is_some() => {}
            Hit::Sort(by) => self.view.stats.sort = recent::next_sort(self.view.stats.sort, by),
            Hit::Order(by) => {
                self.view.prefs.sort = view::next_order(self.view.prefs.sort, by);
                self.save();
            }
            Hit::ShipHistory(ship) => {
                if self.view.tab == Tab::Stats && self.pending.is_none() && self.view.stats.day == self.view.stats.shown
                    && !ship.as_str().is_empty()
                {
                    self.view.mode = self.shown_mode();
                    self.switch_tab(Tab::History);
                    self.filter_history(Some(view::ShipFilter { ship, division: None }));
                }
            }
            Hit::ShipDivision(division) => {
                if self.view.tab == Tab::History && self.pending.is_none() && matches!(division, None | Some(1..=3))
                    && let Some(filter) = self.view.ship_filter
                {
                    self.filter_history(Some(view::ShipFilter { division, ..filter }));
                }
            }
            Hit::ClearShip => {
                if self.view.tab == Tab::History && self.pending.is_none() {
                    self.filter_history(None);
                }
            }
            Hit::Mode(mode) => {
                if self.shown_mode() != mode {
                    self.set_mode(mode);
                }
            }
            Hit::Reload => self.request_recent(),
            Hit::Account => self.cycle_account(),
            Hit::NavTheme | Hit::Toggle(_) => {
                let which = if let Hit::Toggle(which) = hit { which } else { Toggle::Dark };
                let p = &mut self.view.prefs;
                match which {
                    Toggle::Zh => p.zh = !p.zh,
                    Toggle::Dark => p.dark = !p.dark,
                    Toggle::HardwareAcceleration => p.hardware_acceleration = !p.hardware_acceleration,
                    Toggle::Karma => p.karma = !p.karma,
                    Toggle::Yuyuko => p.yuyuko = !p.yuyuko,
                    // ticked: on only once the user says yes in the window that asks (`Hit::ModYes`);
                    // Lesta installs do not support StreamerMode or its APIv1 friends mod
                    Toggle::Streamer if !p.streamer => {
                        if self.in_use().is_some_and(|i| radar_core::streamer::is_lesta(&self.games[i].path)) {
                            self.look_at_friends();
                            return;
                        }
                        self.ask_mod(Ask::Streamer);
                        return;
                    }
                    Toggle::Streamer => p.streamer = false,
                    Toggle::Personal => p.personal = !p.personal,
                    Toggle::PersonalOperator => p.personal_operator = !p.personal_operator,
                    Toggle::Sink => p.sink = !p.sink,
                    Toggle::Why => (p.why, self.view.why, self.marks.why_turn) = (!p.why, None, None),
                    Toggle::Podium => (p.podium, self.marks.podium) = (!p.podium, None),
                    Toggle::Medals => (p.medals, self.marks.podium) = (!p.medals, Some(self.now)),
                    Toggle::Update => p.update = !p.update,
                    Toggle::Stats => p.stats = !p.stats,
                    Toggle::Relay => p.relay = !p.relay,
                    Toggle::Upload(i) => p.uploads[i] = !p.uploads[i],
                    Toggle::Full => p.model = if p.model == Mode::Full { Mode::NoApi } else { Mode::Full },
                }
                self.save();
                if which == Toggle::HardwareAcceleration {
                    self.apply_hardware_acceleration();
                }
                if which == Toggle::Streamer {
                    self.friends_mod();
                }
                // the server runs one model (and sends the online count or not); the battle on show is followed again
                // from its start by the new one
                let told = match which {
                    Toggle::Full | Toggle::Personal | Toggle::Relay | Toggle::Stats | Toggle::Upload(_) => true,
                    Toggle::PersonalOperator => self.view.prefs.personal,
                    _ => false,
                };
                if told && self.own {
                    crate::serve(self.port, self.chosen().map(|i| self.games[i].path.as_path()), self.view.prefs);
                    self.live = Model::default();
                }
            }
            Hit::Why => self.turn_why(if self.view.why.is_some() { None } else { Some(view::WhyTab::Last) }),
            Hit::WhyTab(tab) => self.turn_why(Some(tab)),
            Hit::Contribution(pick) => self.show_contribution(pick),
            Hit::Pin(key) => self.view.pin = Some(key).filter(|k| view::trackable(*k) && self.view.pin != Some(*k)),
            Hit::Maps(which) => {
                self.view.prefs.maps = which;
                self.save();
            }
            Hit::DarkStyle(style) => {
                self.view.prefs.dark_style = style;
                self.save();
            }
            Hit::Lang(which) => {
                self.view.prefs.lang = which;
                crate::lang::set(which);
                self.want_font();
                if self.view.topic == Some(view::Topic::Display) || self.view.font_pick.is_some() {
                    self.ensure_font_list();
                }
                self.bump_scene();
                self.save();
            }
            // ShellExecuteW hands a URL to the default browser, and opens no console as `cmd /c start` would
            Hit::Site => self.open_url(view::site_url(self.view.prefs.lang)),
            Hit::Privacy => self.open_url(view::privacy_url(self.view.prefs.lang)),
            Hit::OpenModFolder if self.view.store => {
                if let Err(e) = self.open_manual_mod_folder() {
                    eprintln!("friends mod not staged: {e}");
                }
            }
            Hit::OpenModFolder => {}
            // the newest exe over the first mirror, for whoever the program could not update
            Hit::Manual => self.open_url(update::manual()),
            Hit::ImportDays(days) => self.view.import_days = Some(days),
            Hit::Import => {
                let query = self.selection.get();
                let days = self.view.import_days.take().unwrap_or(30);
                self.fetch(move |port| {
                    ask(port, &format!("POST /import?days={days}"));
                    Some(get_recent(port, query))
                });
            }
            Hit::Export => self.back_up(false),
            Hit::ImportData => self.back_up(true),
            Hit::ExportLog => self.export_log(),
            Hit::Check if self.view.update == Update::Found => self.ask_update(),
            Hit::Check => self.check(),
            Hit::UpdateNow => self.take(),
            Hit::UpdateLater => {
                // a failed or swapped update stays Failed on 知道了 (no 有新版 badge, manual link stays);
                // a deferred restart closes its notice; 稍后 on the before-update dialog leaves it Found
                self.view.update = match self.view.update {
                    Update::Broken(why) => Update::Failed(why),
                    Update::Waiting(_) => Update::Waiting(false),
                    _ => Update::Found,
                };
                if self.view.news.is_some() {
                    self.view.fold = u64::MAX;
                    self.view.log = Scroll::default();
                }
            }
            Hit::Release(i) if i < 64 => {
                self.view.fold ^= 1u64 << i;
                if (self.view.fold & (1u64 << i)) != 0 {
                    self.marks.release_fold = (Some(i), Some(self.now));
                }
            }
            Hit::Release(_) => {}
            Hit::FoldAll => {
                let n = if self.view.update == Update::Asking && let Some((_, r)) = &self.release {
                    view::before_entries(r, update::running()).len()
                } else if let Some(prev) = self.view.news {
                    view::news_entries(prev, update::running()).len()
                } else {
                    view::OWN_LOG.len()
                };
                let mask = if n >= 64 { u64::MAX } else { (1u64 << n).wrapping_sub(1) };
                self.view.fold = if n > 0 && (self.view.fold & mask) == mask { 0 } else { mask };
            }
            Hit::Releases => self.open_url("https://github.com/Simohara/potato-radar/releases"),
            Hit::Seen => {
                self.view.news = None;
                self.view.log = Scroll::default();
                let running = update::running();
                if self.saved.seen != running {
                    self.saved.seen = running.into();
                    self.save();
                }
            }
            Hit::Foot(which) => {
                (self.view.foot, self.view.log) = (Some(which), Scroll::default());
                if which == view::Foot::Log {
                    self.look_back();
                }
            }
            Hit::FootClose => self.view.foot = None,
            Hit::Told => (self.view.told, self.view.purged) = (false, false),
            // the server held back what goes to the author's server till now: started again with what was chosen
            Hit::Shared => {
                (self.view.share_ask, self.view.prefs.share_asked) = (false, true);
                self.save();
                if self.own && (self.view.prefs.relay || self.view.prefs.stats) {
                    crate::serve(self.port, self.chosen().map(|i| self.games[i].path.as_path()), self.view.prefs);
                    self.live = Model::default();
                }
                // the first start: to 设置, where the switches and the unread replays are (user, 2026-12-17: "冷启动时自动跳转到设置提示一下");
                // after the restart, so that its /recent goes to the server started again
                self.go(Tab::Settings);
            }
            Hit::Game(i) if i < self.games.len() => {
                let serves = self.serves_on_pick(i, crate::running());
                if self.chosen() != Some(i) {
                    self.saved.game = Some(self.games[i].path.clone());
                    self.save();
                    self.friends_mod();
                }
                if serves {
                    crate::serve(self.port, Some(&self.games[i].path), self.view.prefs);
                    self.live = Model::default();
                }
                self.word_games();
            }
            Hit::Game(_) => {}
            Hit::GameDir => self.pick_game(),
            Hit::Mini => self.mini(!self.saved.mini),
            Hit::MiniClose => self.mini(false),
            Hit::Lock => {
                self.saved.locked = !self.saved.locked;
                self.sync_mini();
                if let Some(win) = &self.mini_win {
                    win.set_locked(self.saved.locked);
                }
                self.save();
            }
            Hit::Replay => self.pick_replay(),
            Hit::ReplayBattle => self.replay_shown(None),
            Hit::ReplayTurn(id, to) => {
                // The list can be reordered or replaced while a button is held down.
                let m = self.model();
                if self.view.tab == Tab::Focus && view::can_replay(m, &self.lists(), &self.view)
                    && m.battle.as_ref().and_then(Battle::id).as_deref() == Some(id.as_str())
                    && m.swings.iter().any(|s| s.to.is_finite() && s.to >= 0.0 && s.to as u32 == to)
                {
                    self.replay_shown(Some(to));
                }
            }
            Hit::Node(i) => {
                if let Some(to) = self.playback.as_ref().and_then(|p| p.swings.get(i)).map(|s| s.to) {
                    self.seek(to);
                }
            }
            Hit::NoteTag(i) => {
                if let Some((account, name, _)) = self.noted()
                    && let Some(tag) = self.notes.choices(&account).get(i).map(|t| t.to_string())
                {
                    self.tick_tag(&account, &name, tag);
                }
            }
            Hit::BookTags(on) => {
                if self.view.book_tags != on {
                    self.view.book_tags = on;
                    self.view.pane = Scroll::default();
                    self.reset_bar_hint();
                }
            }
            Hit::TagDrop(i) => {
                if let Some(tag) = self.offered(i) {
                    self.drop_tag = Some(tag);
                    self.view.mod_ask = Some(Ask::DropTag);
                }
            }
            Hit::TagNew => self.type_tag(hit, Typed::NewTag),
            // not while a line's box is open: its edit would bring the deleted line back
            Hit::NoteDel(i) if !self.noting.load(Ordering::Acquire) => {
                if let Some((account, name, _)) = self.noted()
                    && let Some(line) = self.notes.get(&account).and_then(|n| n.lines.get(i).cloned())
                {
                    let (acc, nm) = (account.clone(), name.clone());
                    self.note(&account, &name, move |n, now| n.edit(&acc, &nm, &line, "", now));
                }
            }
            Hit::NoteDel(_) => {}
            Hit::NoteMake | Hit::NoteAdd | Hit::NoteEdit(_) => self.type_note(hit),
            Hit::NoteAll => {
                self.view.note_all = !self.view.note_all;
                self.reset_bar_hint();
            }
            Hit::Book(sec, account) => {
                let section = if sec == 0 {
                    Some(BookSec::Recent)
                } else {
                    self.book_index_ref().sections.get(sec - 1).map(|s| BookSec::from_section(s.key.clone()))
                };
                if let Some(section) = section {
                    let this = (section, account);
                    self.book = if self.book.as_ref() == Some(&this) { None } else { Some(this) };
                    self.view.note_all = false;
                    self.reset_bar_hint();
                    if self.book.is_some() {
                        self.marks.book_open = Some(self.now);
                    }
                }
            }
            Hit::BookFold(i) => {
                let key = self.book_index_ref().sections.get(i).map(|s| s.key.clone());
                if let Some(key) = key {
                    if let Some(pos) = self.book_open.iter().position(|k| k == &key) {
                        self.book_open.remove(pos);
                        if self.book.as_ref().is_some_and(|(sec, _)| sec.matches(&key)) {
                            self.book = None;
                            self.view.note_all = false;
                        }
                    } else {
                        self.book_open.push(key);
                        self.marks.book_fold = (Some(i), Some(self.now));
                    }
                    self.reset_bar_hint();
                }
            }
            Hit::BookDropTag(i) => {
                let tag = self.book_index_ref().sections.get(i).and_then(|s| s.key.clone());
                if let Some(tag) = tag {
                    self.drop_tag = Some(tag);
                    self.view.mod_ask = Some(Ask::DropTag);
                }
            }
            Hit::BookDropPerson => {
                if let Some((account, ..)) = self.noted()
                    && let Ok(id) = account.parse::<u64>()
                {
                    self.drop_tag = None;
                    self.view.mod_ask = Some(Ask::DropPerson(id));
                }
            }
            Hit::Contacts => self.contacts(),
            Hit::WatchList => self.pick_watchlist(),
            Hit::Help(i) => {
                self.view.help = if self.view.help == Some(i) { None } else { Some(i) };
                self.reset_bar_hint();
                if self.view.help.is_some() {
                    self.marks.help_open = Some(self.now);
                }
            }
            Hit::HelpCat(c) => {
                if self.view.help_cat != c {
                    self.view.fx.help_cat_dir = if c >= self.view.help_cat { 1.0 } else { -1.0 };
                    self.view.help_cat = c;
                    self.view.help = None;
                    self.view.pane = Scroll::default();
                    self.reset_bar_hint();
                    self.marks.help_cat = Some(self.now);
                }
            }
            Hit::HelpTab(sub) => {
                if !(self.view.store && sub == view::HelpTab::Sponsor) && self.view.help_tab != sub {
                    self.dismiss_feedback_input();
                    self.view.fx.help_tab_dir = if sub == view::HelpTab::Sponsor { 1.0 } else { -1.0 };
                    self.view.help_tab = sub;
                    self.view.pane = Scroll::default();
                    self.reset_bar_hint();
                    self.marks.help_tab = Some(self.now);
                }
            }
            Hit::SponsorAfdian if !self.view.store => self.open_url("https://ifdian.net/a/Tsurumi2778"),
            Hit::SponsorBmc if !self.view.store => self.open_url("https://buymeacoffee.com/Simohara"),
            Hit::SponsorAfdian | Hit::SponsorBmc => {}
            Hit::Feedback if self.view.prefs.share_asked => {
                self.feedback_open = !self.feedback_open;
                self.reset_bar_hint();
                if self.feedback_open {
                    self.marks.feedback_open = Some(self.now);
                    self.refresh_feedback_quota();
                    if self.feedback_remaining == 0 && matches!(self.feedback_status, FeedbackStatus::Idle) {
                        self.feedback_status = FeedbackStatus::OverQuota;
                    }
                } else {
                    self.dismiss_feedback_input();
                }
            }
            Hit::Feedback => {}
            Hit::FeedbackInput => self.open_feedback_input(),
            Hit::FeedbackSend => self.submit_feedback(),
            Hit::FeedbackCancel => {
                self.dismiss_feedback_input();
                self.feedback_seq = self.feedback_seq.wrapping_add(1);
                self.feedback_before_edit = None;
                if let Ok(mut live) = self.feedback_live.lock() {
                    *live = None;
                }
                self.feedback_open = false;
                self.reset_bar_hint();
                if matches!(self.feedback_status, FeedbackStatus::Failed(_)) {
                    self.feedback_status = FeedbackStatus::Idle;
                }
            }
            Hit::FeedbackReplies => {
                self.dismiss_feedback_input();
                self.view.nav_menu = false;
                self.view.replies_open = true;
                self.view.log = Scroll::default();
                self.marks.modal = Some(self.now);
                let mut mark_items = Vec::new();
                for r in &mut self.replies {
                    if r.unread {
                        mark_items.push((r.id.clone(), r.rev));
                        let floor = self.replies_read_floor.entry(r.id.clone()).or_insert(0);
                        *floor = (*floor).max(r.rev);
                        r.unread = false;
                        r.just_read = true;
                    }
                }
                self.view.replies_unread = 0;
                if !mark_items.is_empty() {
                    self.replies_receipt_at = Some(std::time::Instant::now());
                    let starts = self.live_starts();
                    self.fetch(move |port| mark_replies_read(port, starts, mark_items));
                }
                self.bump_scene();
            }
            Hit::FeedbackRepliesClose => {
                self.view.replies_open = false;
                for r in &mut self.replies {
                    r.just_read = false;
                }
                self.bump_scene();
            }
            // a bit of `pick` each, for the 32 listed (Gemini's second review: unguarded)
            Hit::Group(i) if i < 32 => self.view.pick ^= 1 << i,
            Hit::Group(_) => {}
            Hit::MapTag(i) if i < self.found_targets.len() => {
                self.view.map_open = if self.view.map_open == Some(i) { None } else { Some(i) };
                self.reset_bar_hint();
            }
            Hit::MapTag(_) => {}
            Hit::PickTarget(i, choice) if i < self.found.len() && i < self.found_targets.len() => {
                let picked = view::watchlist_target_choices(&self.notes, &self.found[i].tag, &self.found_targets[i]).get(choice).map(|s| (*s).to_string());
                if let Some(tag) = picked {
                    self.found_targets[i] = tag;
                    if i < 32 {
                        self.view.pick |= 1 << i;
                    }
                    self.view.map_open = None;
                    self.reset_bar_hint();
                }
            }
            Hit::PickTarget(_, _) => {}
            Hit::PickTargetCustom(i) => self.type_target(i),
            Hit::Take if self.view.pick != 0 => {
                // the 32 listed only: `pick` has a bit each (Gemini's review, 2026-12-18: a 33rd shifted past it)
                let listed = self.found.len().min(32);
                // a tick on a row this list does not have picks nothing
                self.view.pick &= ((1u64 << listed) - 1) as u32;
                let pick = self.view.pick;
                if pick == 0 {
                    return;
                }
                let chosen = self
                    .found
                    .iter()
                    .take(listed)
                    .enumerate()
                    .filter(|(i, _)| pick & (1 << i) != 0)
                    .map(|(i, g)| {
                        let mut g = g.clone();
                        if let Some(t) = self.found_targets.get(i).filter(|t| !t.is_empty()) {
                            g.tag = t.clone();
                        }
                        g
                    })
                    .collect();
                let queued = self.took(chosen);
                let list = self.lift();
                self.saving.extend(queued.map(|seq| (seq, list)));
                self.show_failed();
            }
            Hit::Take => {}
            Hit::ModYes => match self.view.mod_ask.take() {
                Some(Ask::Streamer) => {
                    self.view.prefs.streamer = true;
                    self.save();
                    if self.view.store
                        && !self.mod_in
                        && let Err(e) = self.open_manual_mod_folder()
                    {
                        eprintln!("friends mod not staged for 主播模式: {e}");
                    }
                    self.friends_mod();
                }
                Some(Ask::Notes) if self.view.store => {
                    let said = match self.open_manual_mod_folder() {
                        Ok(_) => "已打开插件文件夹：把 PotatoRadarFriends 复制到游戏 PnFMods 目录，重启游戏进港后再点导入",
                        Err(e) => {
                            eprintln!("friends mod not staged: {e}");
                            "插件文件夹没打开，数据目录写不进去"
                        }
                    };
                    self.contacts = crate::lang::t(said).into_owned();
                    self.look_at_friends();
                }
                Some(Ask::Notes) => {
                    let Some(game) = self.in_use().map(|i| self.games[i].path.clone()) else { return };
                    let said = match contacts::install(&game) {
                        Ok(_) => "mod 已装好：重启游戏、进港后再点一次导入",
                        Err(e) => {
                            eprintln!("friends mod not installed in {}: {e}", game.display());
                            "mod 没装上，游戏目录写不进去"
                        }
                    };
                    self.contacts = crate::lang::t(said).into_owned();
                    self.look_at_friends();
                }
                Some(Ask::DropTag) => {
                    if let Some(tag) = self.drop_tag.take() {
                        self.note("", "", move |n, _| {
                            n.drop_tag(&tag);
                        });
                    }
                }
                Some(Ask::DropPerson(id)) => {
                    let acc = id.to_string();
                    let acc_bg = acc.clone();
                    self.note(&acc, "", move |n, _| n.remove(&acc_bg));
                }
                Some(Ask::NotSaved) | None => {}
            },
            // the mod out of every build, whoever put it in; 主播模式 off too, as on it would put the mod back at the next start
            Hit::DropMod if self.view.store => {}
            Hit::DropMod => {
                self.view.prefs.streamer = false;
                self.save();
                let gone = self.in_use().map(|i| self.games[i].path.clone()).map_or(Ok(()), |game| {
                    let gone = radar_core::streamer::drop_mod(&game, true);
                    if let Err(e) = &gone {
                        eprintln!("friends mod not taken out of {}: {e}", game.display());
                    }
                    gone
                });
                self.look_at_friends();
                // after the look: a folder it could not see into is no reason to say it went (Gemini's second review)
                self.drop_failed = gone.is_err();
                // the groups it read, not yet put on, go with it (user, 2026-12-18: "加上"), once it has gone; an ApeRadar
                // list never came from it and stays, and so do groups already clicked that could not be saved
                if gone.is_ok() && !self.mod_in && self.found_from == ImportFrom::Contacts && !self.found_failed {
                    self.lift();
                    self.unsay_found();
                    self.show_failed();
                }
            }
            // 主播模式 stays off: on, it would put the mod in at every start; deletes leave everything unchanged
            Hit::ModNo => {
                self.drop_tag = None;
                if self.view.mod_ask.take() == Some(Ask::Notes) {
                    self.contacts = crate::lang::t("没装 mod，没导入").into_owned();
                }
            }
            // dragged (`pointer`)
            Hit::TagRow(_) => {}
            Hit::FontPick(slot) => {
                self.ensure_font_list();
                self.view.font_pick = Some(slot);
                self.view.log = Scroll::default();
                if let Some(fam) = self.view.prefs.font_family(slot)
                    && let Some(pos) = self.font_list.iter().position(|e| e.family == fam)
                {
                    let total = (1 + self.font_list.len()) as f32 * 38.0;
                    let view_h = ((self.view.size.1 - 48.0).clamp(280.0, 540.0) - 116.0).max(60.0);
                    self.view.log.fit(view_h, total);
                    self.view.log.jump(((pos + 1) as f32 * 38.0 - view_h / 2.0).max(0.0));
                }
            }
            Hit::FontChoose(which) => {
                if let Some(slot) = self.view.font_pick {
                    let family = which.and_then(|i| self.font_list.get(i)).map(|e| e.family);
                    self.view.prefs.set_font_family(slot, family);
                    self.reset_bar_hint();
                    self.sync_mini();
                    self.save();
                }
            }
            Hit::FontPickClose => {
                self.view.font_pick = None;
            }
            Hit::FontReset => {
                self.view.prefs.ui_font = crate::fonts::FontFamily(None);
                self.view.prefs.ui_font_weight = view::UI_FONT_WEIGHT_DEFAULT;
                self.view.prefs.ui_font_size = view::FONT_SIZE_DEFAULT;
                self.view.prefs.num_font = crate::fonts::FontFamily(None);
                self.view.prefs.font_weight = view::FONT_WEIGHT_DEFAULT;
                self.view.prefs.font_size = view::FONT_SIZE_DEFAULT;
                self.reset_bar_hint();
                self.sync_mini();
                self.save();
            }
            Hit::UiFontWeight | Hit::UiFontSize | Hit::FontWeight | Hit::FontSize => {}
            Hit::Scrub | Hit::PaneBar | Hit::ListBar | Hit::RowsBar | Hit::ShipsBar | Hit::LogBar | Hit::SideBar => {}
        }
    }

    /// Whom 小本本 is about, by account and name: the player opened in 小本本's page, or in the battle on show; and the
    /// battle a line written now is written in (his map and ship, when he is in the one on show).
    fn noted(&self) -> Option<(String, String, Place)> {
        let b = self.model().battle.as_ref();
        let place = |p: &crate::battle::Player| Place { map: b.map_or_else(String::new, |b| b.map.clone()), ship: p.ship.id.clone(), ship_name: p.ship.name.clone(), lesta: p.ship.lesta };
        if self.view.tab == Tab::Notebook {
            let account = self.book.as_ref()?.1;
            let name = self.notes.get(&account.to_string()).map(|n| n.name.clone()).unwrap_or_default();
            let here = b.and_then(|b| b.player(account as i64)).map(place).unwrap_or_default();
            return Some((account.to_string(), name, here));
        }
        let (enemy, row) = self.view.open?;
        let b = b?;
        let p = if enemy { &b.enemies } else { &b.allies }.players.get(row)?;
        Some((p.account_id.clone()?, p.name.clone(), place(p)))
    }

    fn book_index_ref(&self) -> std::cell::Ref<'_, view::BookIndex> {
        let rev = self.notes.rev();
        let stale = self.book_index.borrow().as_ref().is_none_or(|(r, _)| *r != rev);
        if stale {
            *self.book_index.borrow_mut() = Some((rev, view::BookIndex::build(&self.notes)));
        }
        std::cell::Ref::map(self.book_index.borrow(), |opt| &opt.as_ref().unwrap().1)
    }

    /// Drops open foldable sections and an opened person row that no longer exist in `self.notes`.
    fn prune_book(&mut self) {
        let rev = self.notes.rev();
        if self.book_index.borrow().as_ref().is_none_or(|(r, _)| *r != rev) {
            *self.book_index.borrow_mut() = Some((rev, view::BookIndex::build(&self.notes)));
        }
        let cache = self.book_index.borrow();
        let idx = &cache.as_ref().unwrap().1;
        self.book_open.retain(|k| idx.sections.iter().any(|s| &s.key == k));
        let drop_book = self.book.as_ref().is_some_and(|(sec, id)| {
            let acc = id.to_string();
            !match sec {
                BookSec::Recent => idx.recent.by_id.contains_key(id),
                BookSec::Tag(tag) => self.notes.get(&acc).is_some_and(|n| n.tags.iter().any(|t| t == tag)),
                BookSec::Untagged => self.notes.get(&acc).is_some_and(|n| n.tags.is_empty() && !n.lines.is_empty()),
            }
        });
        drop(cache);
        if drop_book {
            self.book = None;
            self.view.note_all = false;
        }
    }

    /// from. Without this version of the mod in the build the game runs, the window asking whether to put it in opens
    /// (user, 2026-12-17: "要确认安装mod"; "弹窗要标红显示重启游戏，否则mod不会加载，mod只读一次").
    fn contacts(&mut self) {
        let Some(game) = self.in_use().map(|i| self.games[i].path.clone()) else {
            self.contacts = crate::lang::t("没找到游戏目录").into_owned();
            return;
        };
        if radar_core::streamer::is_lesta(&game) {
            self.contacts = crate::lang::t("莱服暂不支持导入好友分组").into_owned();
            return;
        }
        if !contacts::installed(&game) {
            self.ask_mod(Ask::Notes);
            return;
        }
        let t = |s: &str| crate::lang::t(s).into_owned();
        match contacts::read(&game) {
            Some(c) if c.how == "hub" => {
                let groups = c.groups(&t("好友"), &t("黑名单"));
                let read = !groups.is_empty();
                self.found(groups);
                // read into memory first, then the mod out of the game (主播模式 on: kept for it). An empty list is
                // not done: its read 5 minutes on may still find the groups (Gemini's review, 2026-12-18)
                let used = if read && !self.view.store { contacts::used(&game, self.view.prefs.streamer) } else { Ok(()) };
                self.look_at_friends();
                if let Err(e) = used {
                    eprintln!("friends mod not taken out of {} after the import: {e}", game.display());
                    // 主播模式 on keeps the mod anyway: only the 小本本 mark failed to go, nothing to tell
                    if !self.view.prefs.streamer {
                        // 设置 shows 删除 mod while it says so, even where the folder could not be looked into
                        self.drop_failed = true;
                        self.contacts = t("读到了，但 mod 没删掉：先导入，再关游戏到 设置 → 主播模式 点「删除 mod」");
                        self.found_said = self.contacts.clone();
                    }
                }
            }
            _ => self.contacts = t("mod 已装好，还没读到名单：重启游戏、进港后再点一次"),
        }
    }

    /// The window asking whether the friends mod may go into the game (or guiding manual install in Store builds),
    /// saying where it goes.
    fn ask_mod(&mut self, ask: Ask) {
        self.drop_tag = None;
        let game = self.in_use().map(|i| self.games[i].path.clone());
        self.mod_at = game.map_or_else(String::new, |g| {
            let target = contacts::dir(&g);
            let path = if self.view.store { target.as_deref().and_then(std::path::Path::parent) } else { target.as_deref() };
            path.map_or_else(|| g.display().to_string(), |d| d.display().to_string())
        });
        self.view.mod_ask = Some(ask);
    }

    /// 导入 ApeRadar 名单: picks a `WatchList.json` on a thread of its own (read-only) and parses its categories for the group picker.
    fn pick_watchlist(&mut self) {
        let Some((post, waker)) = self.post.clone() else { return };
        if self.watchlist_picking.swap(true, Ordering::AcqRel) {
            return;
        }
        let (owner, picking, lang) = (dialog::owner(), self.watchlist_picking.clone(), self.view.prefs.lang);
        std::thread::spawn(move || {
            crate::lang::set(lang);
            if let Some(path) = dialog::pick_watchlist(owner) {
                let t = |s: &str| crate::lang::t(s).into_owned();
                let res = notes::read_aperadar_watchlist(&path, &t("正面"), &t("负面"), &t("外挂/脚本")).map_err(|e| {
                    eprintln!("ApeRadar WatchList not read ({}): {e}", path.display());
                    if e.kind() == std::io::ErrorKind::InvalidData {
                        t("文件格式不对，请选 ApeRadar 的 WatchList.json")
                    } else {
                        t("文件没读出来")
                    }
                });
                let _ = post.send(News::WatchList(res));
                waker.wake();
            }
            picking.store(false, Ordering::Release);
        });
    }

    /// The groups read from the game, to pick from before any goes on.
    fn found(&mut self, groups: Vec<radar_core::notes::Group>) {
        self.contacts = crate::lang::t(if groups.is_empty() { "游戏里没读到好友和分组" } else { "读到了，选要导入的分组" }).into_owned();
        self.offer(ImportFrom::Contacts, groups, Vec::new());
    }

    /// The groups read from an ApeRadar `WatchList.json`, to pick from before any goes on.
    fn found_watchlist(&mut self, groups: Vec<radar_core::notes::Group>) {
        self.watchlist = crate::lang::t(if groups.is_empty() { "文件里没有可导入的名单" } else { "读到了，选要导入的分组" }).into_owned();
        let targets = groups.iter().map(|g| g.tag.clone()).collect();
        self.offer(ImportFrom::WatchList, groups, targets);
        self.bump_scene();
    }

    /// A list just read takes the place of the one waiting to be imported, of either kind; one with nobody in it does
    /// not. One that failed to be saved is not lost to it: it goes behind.
    fn offer(&mut self, from: ImportFrom, groups: Vec<radar_core::notes::Group>, targets: Vec<String>) {
        if groups.is_empty() {
            return;
        }
        if self.found_failed {
            let list = self.lift();
            self.failed.push(list);
        }
        if from != self.found_from {
            self.unsay_found();
        }
        self.found_revs += 1;
        self.show(Listed { groups, targets, from, rev: self.found_revs, pick: 0, map_open: None });
        self.found_said = self.found_row().clone();
    }

    /// Takes the list off show.
    fn lift(&mut self) -> Listed {
        self.found_failed = false;
        Listed {
            groups: std::mem::take(&mut self.found),
            targets: std::mem::take(&mut self.found_targets),
            from: self.found_from,
            rev: self.found_rev,
            pick: std::mem::take(&mut self.view.pick),
            map_open: self.view.map_open.take(),
        }
    }

    /// Puts `list` on show. Until it is drawn, a click or a press begun before is on the one it replaces and does not
    /// count (as in `notes_moved`).
    fn show(&mut self, list: Listed) {
        (self.found, self.found_targets, self.found_from, self.found_rev) = (list.groups, list.targets, list.from, list.rev);
        (self.view.pick, self.view.map_open) = (list.pick, list.map_open);
        self.hits.borrow_mut().clear();
        self.pressed = None;
        self.bump_scene();
    }

    /// With nothing on show, the next import that was not saved is there to be made again, and its row says so.
    fn show_failed(&mut self) {
        if self.found.is_empty() && !self.failed.is_empty() {
            let list = self.failed.remove(0);
            self.show(list);
            self.found_failed = true;
            *self.found_row() = crate::lang::t("没导入成：小本本没存上").into_owned();
        }
    }

    fn found_row(&mut self) -> &mut String {
        match self.found_from {
            ImportFrom::Contacts => &mut self.contacts,
            ImportFrom::WatchList => &mut self.watchlist,
        }
    }

    /// The list is not there to import any more: its row stops saying it waits. Anything it has said since stays.
    fn unsay_found(&mut self) {
        let said = std::mem::take(&mut self.found_said);
        let row = self.found_row();
        if *row == said {
            row.clear();
        }
    }

    /// The groups picked for import, put on: how many people that changed, and how many each group has. The change that
    /// is to save them, when one was queued.
    fn took(&mut self, groups: Vec<radar_core::notes::Group>) -> Option<u64> {
        let before = self.note_seq;
        let each: Vec<String> = groups
            .iter()
            .map(|g| {
                let shown = if notes::QUICK.contains(&g.tag.as_str()) { crate::lang::t(&g.tag).into_owned() } else { g.tag.clone() };
                format!("{shown} {}", g.people.len())
            })
            .collect();
        let changed = self.note("", "", move |n, now| n.import(&groups, now));
        self.note_import[self.found_from as usize] = self.note_seq;
        let summary = format!("{} · {}", crate::lang::t(&format!("新贴了 {} 人", changed)), each.join(" · "));
        match self.found_from {
            ImportFrom::Contacts => self.contacts = summary,
            ImportFrom::WatchList => self.watchlist = summary,
        }
        (self.note_seq != before).then_some(self.note_seq)
    }

    /// `notes` is not what is drawn any more: until it is drawn again, neither a click nor a press begun before counts,
    /// as it would land on whoever or whatever has moved into that place.
    fn notes_moved(&mut self) {
        self.prune_book();
        self.hits.borrow_mut().clear();
        self.pressed = None;
        (self.tag_drag, self.view.tag_drag) = (None, None);
        self.bump_scene();
    }

    /// 玩家备注: updates `self.notes` immediately in memory for responsive UI and persists under `Notes::lock` on a
    /// serialized background thread (re-reading from disk so backup imports in between are kept; unreadable files are
    /// never overwritten). `f` runs on both, which differ after a failure or an import: it names what it changes, never
    /// by its place. Tests without a writer stay purely in memory.
    fn note<R>(&mut self, account: &str, name: &str, f: impl Fn(&mut Notes, u64) -> R + Send + 'static) -> R {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // never the same second twice: the same words again would get one time here, another in a file without the first
        let now = now.max(self.note_at + 1);
        self.note_at = now;
        if self.note_writer.is_none()
            && let Some((post, waker)) = self.post.clone()
        {
            self.note_writer = Some(NoteWriter::new(radar_core::data::dir(), post, Box::new(move || waker.wake())));
        }
        if self.note_writer.is_some() && self.note_saved.is_none() {
            self.note_saved = Some(self.notes.clone());
        }
        let res = f(&mut self.notes, now);
        self.notes_moved();
        if let Some(writer) = &self.note_writer {
            self.note_seq = self.note_seq.wrapping_add(1);
            writer.send(NoteMsg::Edit(NoteJob {
                seq: self.note_seq,
                account: account.to_string(),
                name: name.to_string(),
                now,
                edit: Box::new(move |n, t| {
                    let _ = f(n, t);
                }),
            }));
        }
        res
    }

    /// The tag offered in this place.
    fn offered(&self, i: usize) -> Option<String> {
        self.notes.offered().nth(i).map(String::from)
    }

    /// Puts `tag` on him or takes it off, the other of what was shown when clicked, whatever the file has.
    fn tick_tag(&mut self, account: &str, name: &str, tag: String) {
        let (acc, nm) = (account.to_string(), name.to_string());
        let has = move |n: &Notes, acc: &str, tag: &str| n.get(acc).is_some_and(|n| n.tags.iter().any(|t| t == tag));
        let had = has(&self.notes, account, &tag);
        self.note(account, name, move |n, now| {
            if has(n, &acc, &tag) == had {
                n.toggle(&acc, &nm, &tag, now);
            }
        });
    }

    /// The dragged tag goes with the pointer, `y` down the window; the wheel may have moved the page under it.
    fn drag_tag(&mut self, y: f32) {
        if let (Some((_, from)), Some((_, dy))) = (&self.tag_drag, &mut self.view.tag_drag) {
            *dy = y + self.view.pane.offset() - from;
        }
    }

    /// Lets the dragged tag go where it is.
    fn drop_dragged(&mut self, y: f32) {
        self.drag_tag(y);
        let (Some((tag, _)), Some((from, dy))) = (self.tag_drag.take(), self.view.tag_drag.take()) else { return };
        self.bump_scene();
        let mut all: Vec<String> = self.notes.offered().map(String::from).collect();
        let to = view::tag_landing(from, dy, all.len());
        let now = self.current_now();
        self.motion.get_mut().drop_row(from, to, now);
        if to != from {
            all.remove(from);
            let before = all.into_iter().nth(to);
            self.note("", "", move |n, _| n.move_tag(&tag, before.as_deref()));
        }
    }

    /// The system's one-line box over the chip or the text line just clicked (`input::ask`), on a thread of its own;
    /// what is typed comes back as `News::Noted`. One at a time.
    fn type_note(&mut self, hit: Hit) {
        let Some((post, waker)) = self.post.clone() else { return };
        let (Some((account, name, place)), Some(mut at)) = (self.noted(), self.hits.borrow().iter().find(|h| h.1 == hit).map(|h| h.0)) else { return };
        let line = |i: usize| self.notes.get(&account).and_then(|n| n.lines.get(i).cloned());
        let (what, text, max) = match hit {
            Hit::NoteMake => (Typed::Tag, String::new(), notes::TAG_MAX),
            Hit::NoteEdit(i) => match line(i) {
                Some(line) => (Typed::Edit(line.clone()), line.text, notes::TEXT_MAX),
                None => return,
            },
            _ => (Typed::Add(place), String::new(), notes::TEXT_MAX),
        };
        if self.noting.swap(true, Ordering::AcqRel) {
            return;
        }
        if hit == Hit::NoteMake {
            (at.y, at.w, at.h) = (at.y - 2.0, at.w.max(140.0), at.h + 4.0);
        }
        input::arm_multiline(&self.note_hwnd);
        let (owner, scale, noting, hwnd_slot) = (dialog::owner(), self.view.scale.max(0.5), self.noting.clone(), self.note_hwnd.clone());
        std::thread::spawn(move || {
            let got = input::ask(owner, at, scale, &text, max, hwnd_slot);
            finish_note(&post, || waker.wake(), &noting, account, name, what, &text, got);
        });
    }

    /// One-line input box over `＋自定义` in the WatchList target-tag selector.
    fn type_target(&mut self, idx: usize) {
        if idx < self.found_targets.len() {
            self.type_tag(Hit::PickTargetCustom(idx), Typed::MapTag(self.found_rev, idx));
        }
    }

    /// The box over `hit`, for the name of a tag that is not put on whoever is opened.
    fn type_tag(&mut self, hit: Hit, what: Typed) {
        let Some((post, waker)) = self.post.clone() else { return };
        let Some(mut at) = self.hits.borrow().iter().find(|h| h.1 == hit).map(|h| h.0) else { return };
        if self.noting.swap(true, Ordering::AcqRel) {
            return;
        }
        (at.y, at.w, at.h) = (at.y - 2.0, at.w.max(140.0), at.h + 4.0);
        input::arm_multiline(&self.note_hwnd);
        let (owner, scale, noting, hwnd_slot) = (dialog::owner(), self.view.scale.max(0.5), self.noting.clone(), self.note_hwnd.clone());
        std::thread::spawn(move || {
            let got = input::ask(owner, at, scale, "", notes::TAG_MAX, hwnd_slot);
            finish_note(&post, || waker.wake(), &noting, String::new(), String::new(), what, "", got);
        });
    }

    fn dismiss_note_input(&self) {
        input::dismiss_multiline(&self.note_hwnd);
    }

    fn dismiss_feedback_input(&self) {
        input::dismiss_multiline(&self.feedback_hwnd);
    }

    fn apply_feedback_quota(&mut self, remaining: usize) {
        self.feedback_remaining = remaining;
        if remaining > 0 && matches!(self.feedback_status, FeedbackStatus::OverQuota) {
            self.feedback_status = FeedbackStatus::Idle;
        }
        self.bump_scene();
    }

    fn refresh_feedback_quota_for_day(&mut self, data_dir: &std::path::Path, today: &str) {
        self.feedback_quota_day.clear();
        self.feedback_quota_day.push_str(today);
        self.feedback_day_checked = self.now;
        let remaining = radar_core::feedback::quota_remaining(data_dir, today);
        self.apply_feedback_quota(remaining);
    }

    fn refresh_feedback_quota(&mut self) {
        let today = local_today();
        self.refresh_feedback_quota_for_day(&radar_core::data::dir(), &today);
    }

    fn check_feedback_day_rollover(&mut self, now: f64, data_dir: &std::path::Path, today: &str) {
        if self.view.tab == Tab::Help && self.view.help_tab == view::HelpTab::Help && self.feedback_open && now - self.feedback_day_checked >= 5.0 {
            self.feedback_day_checked = now;
            if self.feedback_quota_day != today {
                self.refresh_feedback_quota_for_day(data_dir, today);
            }
        }
    }

    fn begin_feedback_edit(&mut self) -> (u64, String) {
        self.feedback_seq = self.feedback_seq.wrapping_add(1);
        let seq = self.feedback_seq;
        self.feedback_edit_seq = Some(seq);
        input::arm_multiline(&self.feedback_hwnd);
        let draft = self.feedback_draft.clone();
        self.feedback_before_edit = Some((draft.clone(), self.feedback_status.clone()));
        if let Ok(mut live) = self.feedback_live.lock() {
            *live = Some(draft.clone());
        }
        (seq, draft)
    }

    fn open_feedback_input(&mut self) {
        if matches!(self.feedback_status, FeedbackStatus::Sending) {
            return;
        }
        let Some((post, waker)) = self.post.clone() else { return };
        let Some(at) = self.hits.borrow().iter().find(|h| h.1 == Hit::FeedbackInput).map(|h| h.0) else { return };
        if self.noting.swap(true, Ordering::AcqRel) {
            return;
        }
        let (seq, draft) = self.begin_feedback_edit();
        let (owner, scale, noting, live, hwnd_slot) = (dialog::owner(), self.view.scale.max(0.5), self.noting.clone(), self.feedback_live.clone(), self.feedback_hwnd.clone());
        let (post_live, waker_live) = (post.clone(), waker);
        std::thread::spawn(move || {
            let outcome = input::ask_multiline(owner, at, scale, &draft, radar_core::feedback::MAX_CHARS, live, hwnd_slot, move |text| {
                let _ = post_live.send(News::FeedbackLive { seq, text });
                waker_live.wake();
            });
            finish_feedback_edit(&post, || waker.wake(), &noting, seq, outcome);
        });
    }

    fn submit_feedback(&mut self) {
        if !self.view.prefs.share_asked || matches!(self.feedback_status, FeedbackStatus::Sending) {
            return;
        }
        self.dismiss_feedback_input();
        self.feedback_before_edit = None;
        if let Ok(mut live) = self.feedback_live.lock()
            && let Some(text) = live.take()
        {
            self.feedback_draft = text;
        }
        self.refresh_feedback_quota();
        if self.feedback_remaining == 0 {
            self.feedback_status = FeedbackStatus::OverQuota;
            return;
        }
        let Ok(normalized) = radar_core::feedback::normalize_text(&self.feedback_draft) else {
            if !self.feedback_draft.trim().is_empty() {
                self.feedback_status = FeedbackStatus::Failed("输入超 500 字或 30 行".into());
            }
            return;
        };
        self.feedback_seq = self.feedback_seq.wrapping_add(1);
        self.feedback_status = FeedbackStatus::Sending;
        let ui_lang = match self.view.prefs.lang {
            Lang::Zh => "zh",
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Tw => "tw",
        };
        let ship_name_lang = if self.view.prefs.zh { "zh" } else { "en" };
        let app_version = crate::update::running();
        self.fetch(move |port| Some(send_feedback(port, &normalized, app_version, ui_lang, ship_name_lang)));
    }

    /// What a scroll bar moves.
    fn scroll(&mut self, bar: Hit) -> Option<(&mut Scroll, Bar)> {
        let [pane, list, rows, ships, log, side] = self.bars.get();
        match bar {
            Hit::PaneBar => Some((&mut self.view.pane, pane?)),
            Hit::ListBar => Some((&mut self.view.list, list?)),
            Hit::RowsBar => Some((&mut self.view.stats.rows, rows?)),
            Hit::ShipsBar => Some((&mut self.view.stats.ships, ships?)),
            Hit::LogBar => Some((&mut self.view.log, log?)),
            Hit::SideBar => Some((&mut self.view.side, side?)),
            _ => None,
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.borrow().iter().find(|(r, _)| r.contains(x, y)).map(|h| h.1)
    }

    /// What there has a tip.
    fn told(&self, x: f32, y: f32) -> Option<(Rect, &'static str)> {
        self.tips.borrow().iter().rev().find(|(r, _)| r.contains(x, y)).copied()
    }

    /// The live battle is under way, by the frames so far.
    fn running(&self) -> bool {
        self.live.frame.is_some() && !self.live.ended
    }

    /// The first warnings of a snapshot, each lit up once a battle and view, however often the stream is taken up again.
    /// What the first snapshot of a battle brings was said before the window looked: kept as heard, not lit up.
    fn hear(&mut self) {
        let Some(j) = &self.live.joint else { return };
        let rows = if j.sink_dual.is_some() { self.live.sinking().unwrap_or_default() } else { &j.sink_rows };
        let newest = rows.iter().map(|r| r.alert).max().unwrap_or(0);
        let news: Vec<_> = j.story.iter().flat_map(view::why_news).collect();
        let of = self.live.battle.as_ref().map_or((None, None), |b| (b.id(), b.viewer().map(str::to_string)));
        if self.marks.heard.as_ref() != Some(&of) {
            (self.marks.heard, self.marks.sink) = (Some(of), (newest, None));
            self.marks.why = news.iter().map(|n| (n.0, n.1, f64::NEG_INFINITY)).collect();
            return;
        }
        if newest > self.marks.sink.0 {
            self.marks.sink = (newest, Some(self.now));
        }
        for (key, at, urgent) in news {
            // once for each warning, and not again and again while it goes on
            if !self.marks.why.iter().any(|w| w.0 == key && (w.1 == at || !urgent && self.now - w.2 < WHY_AGAIN)) {
                self.marks.why.insert(0, (key, at, self.now));
            }
        }
        self.marks.why.truncate(12);
    }

    /// The mini panel's alert, or its ship about to sink, is another one than before: its band pulses.
    fn note_alert(&mut self) {
        let alerted = view::pressing(&self.live).filter(|_| !self.live.ended).map(|p| (p.account, p.kind.to_string()));
        if alerted != self.marks.alerted {
            self.marks.alert = alerted.as_ref().map(|_| self.now);
            self.marks.alerted = alerted;
        }
        let sinks = view::sinker(&self.live).filter(|_| !self.live.ended && self.view.prefs.sink).map(|p| p.account);
        if sinks != self.marks.sinks {
            (self.marks.sinker, self.marks.sinks) = (sinks.map(|_| self.now), sinks);
        }
    }

    /// 详情 of 胜率解读 opens on `to`, turns to it, or shuts; from the height it has just now, on its way or not.
    fn turn_why(&mut self, to: Option<view::WhyTab>) {
        if to == self.view.why {
            return;
        }
        self.view.fx.why_from = (self.view.why, self.heights.get()[2]);
        (self.view.why, self.marks.why_turn) = (to, Some(self.now));
        self.reset_bar_hint();
    }

    /// The motions as seconds since they started, for the view.
    /// Puts the roster in the order it is sorted by. In the same battle the rows slide there from where they are (user,
    /// 2026-12-31: "动画也没做").
    fn arrange(&mut self, now: f64, busy: bool) {
        let order = view::Order::keep(self.view.order, self.model(), &self.view, now, busy);
        let battle = self.model().battle.as_ref().map(|b| &b.date_time);
        let same = battle == self.marks.ordered.as_ref();
        if !same {
            self.marks.ordered = battle.cloned();
        }
        let (was, is) = (self.view.order.map(|o| o.places), order.map(|o| o.places));
        self.view.order = order;
        if was == is || !same || self.view.tab != Tab::Roster {
            return;
        }
        let mut from = [[f32::INFINITY; 12]; 2];
        for (r, hit) in self.hits.borrow().iter() {
            if let Hit::Player(enemy, i @ 0..12) = *hit {
                // on its way still: from where it is seen
                let nth = was.map_or(i as u8, |p| p[usize::from(enemy)][i]);
                from[usize::from(enemy)][i] = r.y + self.view.fx.slide(enemy, i, nth, r.y);
            }
        }
        // this frame is the first of it: `sample` has been
        self.marks.order = Some(now);
        self.view.fx = Fx { order: 0.0, order_from: from, regrouped: was.is_some() != is.is_some() && self.view.prefs.together(), ..self.view.fx };
    }

    fn sample(&mut self, now: f64) {
        let high = self.live.volatility().is_some_and(|(v, stale)| v.high() && !stale);
        self.marks.volatile = high.then(|| self.marks.volatile.unwrap_or(now));
        self.marks.lock = view::lock_asks(&self.live, self.saved.locked).then(|| self.marks.lock.unwrap_or(now));
        let since = |m: Option<f64>| m.map_or(f32::INFINITY, |t| (now - t) as f32);
        let m = &self.marks;
        let fx = Fx {
            out: since(m.out),
            enter: since(m.enter),
            grow: since(m.grow),
            marker: since(m.marker),
            fold: [(since(m.fold[0]), self.view.fx.fold[0].1), (since(m.fold[1]), self.view.fx.fold[1].1)],
            pick: since(m.pick),
            leave: since(m.leave),
            arrive: since(m.arrive),
            help_tab: since(m.help_tab),
            help_cat: since(m.help_cat),
            roster_open: since(m.roster_open),
            section: (m.section.0, since(m.section.1)),
            order: since(m.order),
            help_open: since(m.help_open),
            feedback_open: since(m.feedback_open),
            book_fold: (m.book_fold.0, since(m.book_fold.1)),
            book_open: since(m.book_open),
            release_fold: (m.release_fold.0, since(m.release_fold.1)),
            modal: since(m.modal),
            side: since(m.side),
            flash: since(m.flash),
            tip: since(m.tip),
            alert: since(m.alert),
            sinker: since(m.sinker),
            sink: (m.sink.0, since(m.sink.1)),
            why: std::array::from_fn(|i| m.why.get(i).map_or((u8::MAX, f32::INFINITY), |w| (w.0, since(Some(w.2))))),
            why_turn: since(m.why_turn),
            volatile: since(m.volatile),
            // a stream that stands still in the first minute does not keep it asking
            lock: Some(since(m.lock)).filter(|t| *t < view::LOCK_ASKS).unwrap_or(f32::INFINITY),
            podium: since(m.podium),
            ..self.view.fx
        };
        self.view.fx = fx;
    }

    fn has_modal(&self) -> bool {
        let update_modal = self.release.is_some()
            && matches!(self.view.update, Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true));
        update_modal || self.view.news.is_some() || self.view.told || self.view.purged || self.view.share_ask || self.view.mod_ask.is_some() || self.view.foot.is_some() || self.view.replies_open || self.view.font_pick.is_some()
    }

    fn ensure_font_list(&mut self) {
        let lang = self.view.prefs.lang;
        if self.font_list_lang != Some(lang) {
            self.font_list = crate::fonts::system_fonts(lang);
            self.font_list_lang = Some(lang);
            self.bump_scene();
        }
    }

    /// True when another modal drawn after `help::replies_window` in `view::page` sits above it.
    fn replies_covered(&self) -> bool {
        let update_modal = self.release.is_some()
            && matches!(self.view.update, Update::Asking | Update::Loading(_) | Update::Broken(_) | Update::Waiting(true));
        update_modal
            || self.view.foot == Some(view::Foot::Log)
            || self.view.news.is_some()
            || self.view.told
            || self.view.purged
            || self.view.share_ask
            || self.view.mod_ask.is_some()
            || self.view.font_pick.is_some()
    }

    /// The old day has faded: the new one comes in, its numbers counting from the old ones.
    fn swap_day(&mut self, now: f64) {
        let s = self.view.stats;
        if s.shown == s.day || self.marks.out.is_some_and(|t| now - t < FADE) {
            return;
        }
        if let Some(sum) = self.active_summary() {
            let card = |d: Option<Day>| d.and_then(|d| sum.days.get(d.as_str())).or_else(|| sum.window());
            if let Some(old) = card(s.shown) {
                self.view.fx.from = view::stats::numbers(&old.total);
            }
        }
        self.view.stats.shown = s.day;
        self.reset_bar_hint();
        (self.marks.enter, self.marks.grow) = (Some(now), Some(now));
    }

    fn lists(&self) -> Lists<'_> {
        let me = match self.recent.as_ref().map_or(&[][..], |g| &g.answer.accounts) {
            // answers from before accounts were listed: the battle's own name
            [] => self.live.battle.as_ref().and_then(|b| b.allies.players.iter().find(|p| p.is_self)).or_else(|| self.history.as_ref()?.first()?.own()).map(|p| p.name.as_str()),
            [one] => Some(one.name.as_str()),
            _ => None,
        };
        let feedback = (self.view.tab == Tab::Help && self.view.help_tab == view::HelpTab::Help).then_some(FeedbackView {
            open: self.feedback_open,
            draft: &self.feedback_draft,
            remaining: self.feedback_remaining,
            status: &self.feedback_status,
        });
        let battle_replay_err = self.battle_replay_err.as_ref().filter(|(id, _)| match &self.opened {
            Some(o) => o.0 == *id,
            None => self.ended_id().as_ref() == Some(id),
        });
        Lists { history: self.history.as_deref(), recent: self.recent.as_ref(), hist_days: (!self.hist_days.is_empty()).then_some(self.hist_days.as_slice()), book_index: None, font_list: &self.font_list, me, games: &self.game_rows, game: self.in_use(), game_pick: &self.game_pick, backup: [&self.backup[0], &self.backup[1]], log_note: &self.log_note, release: self.release.as_ref().map(|r| &r.1), playback: self.playback.as_ref().filter(|_| self.opened.as_ref().is_some_and(|o| o.0 == REPLAY)), replay: &self.replay, replay_at: self.replay_at, battle_replay_err: battle_replay_err.map_or("", |e| e.1.as_str()), notes: Some(&self.notes), contacts: &self.contacts, watchlist: &self.watchlist, found: &self.found, found_targets: &self.found_targets, mod_at: &self.mod_at, friends: self.friends.0.filter(|l| self.view.prefs.streamer || *l == radar_core::streamer::Link::Unsupported), mod_in: self.mod_in, drop_failed: self.drop_failed, book_open: &self.book_open, book: self.book.as_ref(), drop_tag: self.drop_tag.as_deref(), quick: self.quick.as_ref(), from_github: self.release.as_ref().is_some_and(|r| r.0.first() == Some(&0)), running: None, feedback, replies: &self.replies }
    }

    fn cycle_account(&mut self) {
        let Some(g) = self.recent.as_ref() else { return };
        let accounts = &g.answer.accounts;
        if accounts.len() <= 1 {
            return;
        }
        // the account last played -> the others -> all accounts -> the one last played again
        let next = if self.account == Some(ALL) {
            None
        } else {
            let at = self.account.and_then(|id| accounts.iter().position(|a| a.id == id)).unwrap_or(0);
            Some(accounts.get(at + 1).map_or(ALL, |a| a.id))
        };
        self.account = next;
        self.forget_ship_filter();
        if self.view.prefs.all_accounts != (next == Some(ALL)) {
            self.view.prefs.all_accounts = next == Some(ALL);
            self.save();
        }
        self.selection.choose(next, self.requested_days());
        self.refresh_hist_days();
        self.view.stats.day_page = 0;
        (self.view.stats.day, self.view.stats.shown, self.view.stats.pick) = (None, None, None);
        (self.view.pane, self.view.list, self.view.stats.rows, self.view.stats.ships) = Default::default();
        self.reset_bar_hint();
        self.request_recent();
    }
}

/// Whether the first start of a newer version should open the after-update window, and with which previous version.
fn after_update(had: bool, seen: &str, running: &str) -> Option<&'static str> {
    if !had {
        return None;
    }
    if !seen.is_empty() && !update::newer(running, seen) {
        return None;
    }
    if view::news_entries(seen, running).is_empty() {
        return None;
    }
    Some(if seen.is_empty() { "" } else { Box::leak(seen.to_owned().into_boxed_str()) })
}

/// Where an install was found and when it was last played; `auto` when the server follows it without being told to.
fn game_note(g: &Found, now: std::time::SystemTime, auto: bool) -> String {
    let source = match g.source {
        Source::GameCenter => "WG 游戏中心",
        Source::Steam => "Steam",
        Source::Beside => "本程序所在的文件夹",
        Source::Manual => "手动选的",
    };
    let days = g.played.and_then(|t| now.duration_since(t).ok()).map(|d| d.as_secs() / 86_400);
    let when = match days {
        None if g.played.is_some() => "最近一局：今天".into(), // a clock set back
        None => "没有对局".into(),
        Some(0) => "最近一局：今天".into(),
        Some(d @ 1..=29) => format!("最近一局：{d} 天前"),
        Some(d @ 30..=364) => format!("最近一局：{} 个月前", d / 30),
        Some(d) => format!("最近一局：{} 年前", d / 365),
    };
    if auto { format!("{source} · {when} · 自动选的") } else { format!("{source} · {when}") }
}

impl App for Radar {
    type Look = Style;

    fn tick(&mut self, now: f64, size: (f32, f32), scale: f32) {
        let moved = size != self.view.size || scale != self.view.scale;
        self.now = now;
        let fed = *self.fed.get_or_insert(now);
        if !self.live.stalled && self.running() && now - fed >= STALL {
            self.live.stalled = true;
            self.bump_scene();
        }
        self.clock_sync = Some((now, std::time::Instant::now()));
        if self.raised && summon::settle() {
            self.raised = false;
        }
        self.open_layout_if_ready();
        (self.view.size, self.view.scale) = (size, scale);
        if moved {
            self.reset_bar_hint();
            self.clear_nav();
        }
        let zoomed = self.is_zoomed();
        if !zoomed && size != self.last_framed_size && size.0 >= MIN.0 && size.1 >= MIN.1 {
            self.last_framed_size = size;
            self.saved.width = size.0;
            self.saved.height = Some(size.1);
            self.dirty_save_at = Some(now);
        }
        if let Some(at) = self.dirty_save_at
            && now - at >= 0.4
        {
            self.dirty_save_at = None;
            self.save();
        }
        self.view.turn = (now / 0.8).fract() as f32;
        self.view.breath = (now / 2.4).fract() as f32;
        self.view.envelope = (now / 2.4).fract() as f32;
        self.explain();
        let prev_pane = self.view.pane.offset();
        let [pane, list, rows, ships, log, side] = self.bars.get();
        self.view.bar_hint = self.bar_hint.get();
        let s = &mut self.view.stats;
        for (scroll, bar) in [(&mut self.view.pane, pane), (&mut self.view.list, list), (&mut s.rows, rows), (&mut s.ships, ships), (&mut self.view.log, log), (&mut self.view.side, side)] {
            Bar::fit(bar, scroll);
            scroll.tick(now);
        }
        let pane_moved = (self.view.pane.offset() - prev_pane).abs() > 0.5;
        if let (Some(go), Some(t)) = (self.pending, self.marks.leave)
            && now - t >= LEAVE
        {
            (self.pending, self.marks.leave) = (None, None);
            self.arrive(go);
        }
        self.swap_day(now);
        // Keep full-width re-measurement active through a closing Stats table animation and its final frame.
        for i in 0..2 {
            if !self.view.stats.open[i]
                && let Some(t) = self.marks.fold[i]
            {
                self.reset_bar_hint();
                if (now - t) as f32 >= view::anim::DRAWER_CLOSE_D {
                    self.marks.fold[i] = None;
                }
            }
        }
        // the same for 胜率解读, whose lines may fit only at full width
        if let Some(t) = self.marks.why_turn {
            self.reset_bar_hint();
            if (now - t) as f32 >= view::anim::WHY_D {
                self.marks.why_turn = None;
            }
        }
        if self.view.tab == Tab::Help && self.view.help_tab == view::HelpTab::Help && self.feedback_open && now - self.feedback_day_checked >= 5.0 {
            self.check_feedback_day_rollover(now, &radar_core::data::dir(), &local_today());
        }
        // saved from the layout page: on show within a second
        self.look_at_layout();
        // the game writes friends.json some seconds after it starts, and the mod may be taken out by hand: 设置 follows
        // (and a failed delete is looked at again while said, though no mod could be seen: Gemini's third review)
        if self.view.tab == Tab::Settings && (self.view.prefs.streamer || self.mod_in || self.drop_failed) && now - self.friends.1 >= 3.0 {
            self.poll_friends();
        }
        if self.owed && self.view.update == Update::Found && !self.fighting() && !self.has_modal() {
            self.ask_update();
        }
        if self.view.stats.period_open && (moved || pane_moved || self.has_modal()) {
            self.dismiss_note_input();
        }
        // any window over the page (the update ones as view/update.rs draws them) takes the floating box away
        if moved || pane_moved || self.view.tab != Tab::Help || self.view.help_tab != view::HelpTab::Help || !self.feedback_open || self.has_modal() {
            self.dismiss_feedback_input();
        }
        let on = self.pointer.filter(|_| self.held.is_none() && self.quick.is_none() && self.tag_drag.is_none()).and_then(|(x, y)| self.told(x, y));
        if on != self.rest.map(|r| r.0) {
            let quiet = self.rest.filter(|r| r.1.is_infinite()).map(|r| r.0.1);
            self.rest = on.map(|t| (t, if quiet == Some(t.1) { f64::INFINITY } else { now }));
        }
        let tip = self.pointer.filter(|_| self.rest.is_some_and(|(_, since)| now - since >= REST));
        self.marks.tip = match (tip, self.view.tip) {
            (Some(_), None) => Some(now),
            (Some(_), Some(_)) => self.marks.tip,
            (None, _) => None,
        };
        self.view.tip = tip;
        if let Some((_, y)) = self.pointer {
            self.drag_tag(y);
        }
        let modal_now = self.has_modal();
        if modal_now || self.view.tab != Tab::Settings {
            self.set_capturing_hotkey(None);
        }
        if !self.marks.had_modal && modal_now {
            self.marks.modal = Some(now);
        }
        self.marks.had_modal = modal_now;
        self.sample(now);
        self.view.hover = self.held.map(|h| h.bar).or_else(|| self.pointer.and_then(|(x, y)| self.hit(x, y)));
        // no row moves under the pointer, an opened player or the right-click menu
        let busy = matches!(self.view.hover, Some(Hit::Player(..))) || self.view.open.is_some() || self.quick.is_some();
        self.arrange(now, busy);
        self.sync_mini();
    }

    fn scene(&self) -> Scene<Style> {
        let mut motion = self.motion.borrow_mut();
        let mut v = View { fx: Fx { feel: motion.sample(self.now), ..self.view.fx }, ..self.view };
        // a button held down stands still, and is not the page at rest
        let mut fx_active = v.fx.moving() || v.fx.feel != Default::default();
        let key = (!fx_active).then(|| self.scene_key());
        if let Some(ref k) = key
            && let Some((ref cached_k, ref cached_scene)) = *self.scene_cache.borrow()
            && cached_k == k
        {
            return cached_scene.clone();
        }
        let book_idx = (self.view.tab == Tab::Notebook).then(|| self.book_index_ref());
        let mut d = self.lists();
        d.book_index = book_idx.as_deref();
        let mut page = view::page(self.model(), &d, &v, self.measure.as_ref());
        let of = self.model().battle.as_ref().map(|b| (b.date_time.clone(), self.model().past.is_some()));
        let mut see = |page: &view::Page| motion.see(page, &self.hits.borrow(), self.view.pane.offset(), self.view.tag_drag.map(|d| d.0), of.clone(), self.now).then(|| motion.sample(self.now));
        // something set out: this frame has it already
        if let Some(feel) = see(&page) {
            fx_active = true;
            v.fx.feel = feel;
            page = view::page(self.model(), &d, &v, self.measure.as_ref());
            see(&page);
        }
        drop(motion);
        let has_spinner = page.spinning
            && page.scene.items.iter().any(|item| matches!(item.kind, kit::scene::Kind::Icon { icon: view::Icon::Spin, .. }));
        if self.view.stats.period_open && self.noting.load(Ordering::Acquire) {
            let field = |hits: &[(Rect, Hit)]| hits.iter().find(|h| h.1 == Hit::PeriodCustom).map(|h| h.0);
            if field(&self.hits.borrow()) != field(&page.hits) {
                self.dismiss_note_input();
            }
        }
        self.hits.replace(page.hits);
        self.tips.replace(page.tips);
        self.bars.set([page.pane, page.list, page.rows, page.ships, page.log, page.side]);
        self.heights.set(page.heights);
        self.spinning.set(has_spinner);
        self.bar_hint.set(page.has_bar);
        let scene = page.scene;
        *self.scene_cache.borrow_mut() = if !fx_active {
            // Recompute key after updating `spinning` so a newly appeared spinner invalidates on the next turn.
            Some((self.scene_key(), scene.clone()))
        } else {
            None
        };
        scene
    }

    fn animating(&self) -> bool {
        let s = &self.view.stats;
        let scrolls = [self.view.pane, self.view.list, s.rows, s.ships, self.view.log, self.view.side].iter().any(Scroll::moving);
        self.spinning.get() || scrolls || self.view.fx.moving() || self.motion.borrow().moving(self.now) || self.pending.is_some() || self.layout_pending.is_some() || s.shown != s.day
    }

    fn next_wake(&self) -> Option<f64> {
        let mut soonest: Option<f64> = None;
        let mut want = |secs: f64| {
            let s = secs.max(0.016);
            soonest = Some(soonest.map_or(s, |cur| cur.min(s)));
        };
        if self.view.tip.is_none()
            && let Some((_, since)) = self.rest
            && since.is_finite()
        {
            want(since + REST - self.now);
        }
        if matches!(self.view.update, Update::Found | Update::Asking) && self.view.hover != Some(Hit::Check) {
            want(0.08);
        }
        if self.view.replies_unread > 0 && self.view.hover != Some(Hit::FeedbackReplies) || self.view.glints() {
            let p = self.view.envelope.rem_euclid(1.0);
            if p < 0.28 {
                want(0.033);
            } else {
                want(f64::from(((1.0 - p) * 2.4).max(0.033)));
            }
        }
        if self.view.fx.volatile.is_finite() {
            want(f64::from(view::BLINK - self.view.fx.volatile % view::BLINK));
        }
        if let Some(at) = self.dirty_save_at {
            want(at + 0.4 - self.now);
        }
        if let Some(at) = self.fed.filter(|_| self.running() && !self.live.stalled) {
            want(at + STALL - self.now);
        }
        if self.post.is_some() {
            want(self.layout_looked + 1.0 - self.now);
        }
        for secs in self.view.fx.why.iter().filter_map(|w| view::why_fades_in(w.1)) {
            want(f64::from(secs));
        }
        soonest
    }

    fn woken(&mut self) {
        // the big window has no ticks while minimized, and the mini window goes on
        if self.mini_win.is_some() {
            self.now = self.current_now();
        }
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Battle(starts, b, frames) => {
                    if starts != self.live_starts() {
                        continue;
                    }
                    self.bump_scene();
                    if !self.live.battle.as_ref().is_some_and(|old| old.id() == b.id() && old.viewer() == b.viewer()) {
                        if self.opened.is_none() && self.view.contribution.take().is_some() {
                            self.view.pane = Scroll::default();
                        }
                        // the seats are others now
                        (self.view.why, self.view.pin, self.marks.why_turn) = (None, None, None);
                    }
                    // a server started over knows nothing of the details
                    self.explained = None;
                    self.live = Model { battle: Some(b), ..Default::default() };
                    self.fed = None;
                    // a new battle asks again; what the server kept from the last day answers at once
                    self.lineup_generation = self.lineup_generation.wrapping_add(1);
                    (self.sevens, self.asking, self.ship_modes, self.asking_modes) = Default::default();
                    self.sevens_in();
                    frames.into_iter().for_each(|f| self.live.add(f));
                    self.review_live(true);
                    if self.opened.is_none() {
                        // the battle is what the page is for: a letter or release log left open does not stand over it
                        if self.view.tab == Tab::Roster {
                            self.hits.borrow_mut().clear();
                            self.pressed = None;
                        }
                        (self.view.open, self.view.foot) = (None, None);
                        self.quick = None;
                    }
                }
                News::Update(starts, b) => {
                    if starts != self.live_starts() {
                        continue;
                    }
                    self.update_roster(b);
                }
                News::Joint(starts, j) => {
                    if starts != self.live_starts() {
                        continue;
                    }
                    self.bump_scene();
                    if self.live.take_joint(j) {
                        self.hear();
                        self.note_alert();
                    }
                }
                News::Seven(SevenQuery { generation, id, ship_id, yuyuko }, recent, modes) => {
                    if generation != self.lineup_generation {
                        continue;
                    }
                    if let Some(sid) = ship_id
                        && self.asking_modes.remove(&(id.clone(), sid.clone()))
                        && let Some(m) = modes
                    {
                        self.ship_modes.insert((id.clone(), sid), m);
                    }
                    if yuyuko && self.asking.remove(&id) && let Some(recent) = recent {
                        self.sevens.insert(id, recent);
                    }
                    self.sevens_in();
                }
                // the first frame is taken whatever its clock (a new battle's may be 0.0, `Model::default`'s clock)
                News::Frame(starts, f) if starts == self.live_starts() && (self.live.frame.is_none() || f.clock != self.live.clock) => {
                    self.bump_scene();
                    (self.fed, self.live.stalled) = (None, false);
                    // once when the battle ends, and again when its results are in
                    let news = !self.live.ended || !f.live.players.is_empty();
                    self.live.add(f);
                    self.mark_playing();
                    if let Some((_, m)) = self.opened.as_mut()
                        && m.playing_started
                        && !self.live.did.is_empty()
                    {
                        m.did.clone_from(&self.live.did);
                        m.named.clone_from(&self.live.named);
                        self.bump_scene();
                    }
                    self.note_alert();
                    self.review_live(news);
                }
                News::Frame(_, _) => {}
                News::History(revision, list) => {
                    if self.history_revision.is_some_and(|wanted| wanted != revision) {
                        continue;
                    }
                    let Some(list) = list else {
                        self.history_revision = None;
                        continue;
                    };
                    let mut reload = None;
                    if let Some((id, m)) = detail(&mut self.opened, &mut self.replay_return)
                        && let Some(p) = list.iter().find(|p| p.id == *id)
                    {
                        m.past = Some((p.result, p.duration));
                        if m.recovery.as_ref().map(|r| r.damage) != p.recovery.as_ref().map(|r| r.damage) {
                            reload = Some(id.clone());
                        }
                        m.recovery.clone_from(&p.recovery);
                        if let Some(b) = self.recent.as_ref().and_then(|g| g.answer.battles.get(p.recent_id())) {
                            m.brief = Some(b.clone());
                        }
                    }
                    if let Some(id) = reload {
                        self.fetch_of(&id, "players", News::Did);
                        self.fetch_of(&id, "review", News::Review);
                    }
                    self.history = Some(list);
                    self.refresh_hist_days();
                    if self.recent.is_some() {
                        self.sync_mode();
                    }
                }
                // a failed ask keeps what was read before, and says so
                News::Recent(query, _) if query != self.selection.get() => continue,
                News::Recent(_, None) => {
                    if let Some(g) = self.recent.as_mut() {
                        self.selection.choose(self.account, g.answer.window_days());
                        self.view.pending_days = None;
                        g.down = true;
                        self.bump_scene();
                    }
                }
                News::Recent(_, Some(answer)) => {
                    if answer.window_days() != self.requested_days() { continue; }
                    // the account picked is gone from the records: back to the one last played
                    if self.account.is_some_and(|id| id != ALL && !answer.accounts.iter().any(|a| a.id == id)) {
                        self.account = None;
                        self.selection.choose(None, self.requested_days());
                    }
                    let want = match self.account {
                        None => answer.accounts.first().map(|a| a.id),
                        id => id.filter(|id| *id != ALL),
                    };
                    // an answer to what was asked for before the last click
                    if answer.account != want {
                        continue;
                    }
                    let changed = self.recent.as_ref().is_some_and(|g| g.answer.window_days() != answer.window_days());
                    self.view.pending_days = None;
                    if self.history_revision != Some(answer.history_revision)
                        && (matches!(self.view.tab, Tab::Stats | Tab::History) || self.opened.is_some())
                    {
                        self.fetch_history(answer.history_revision);
                    }
                    if let Some((id, m)) = detail(&mut self.opened, &mut self.replay_return)
                        && let Some(line) = answer.battles.get(self.history.iter().flatten().find(|p| p.id == *id).map_or(id.as_str(), Past::recent_id))
                        && (m.brief.is_none() || (line.support.is_some() && m.brief.as_ref().is_some_and(|b| b.support.is_none())))
                    {
                        let first = m.brief.is_none();
                        m.brief = Some(line.clone());
                        if first {
                            // as in `brief_live`: its review may have been told without that line
                            let id = id.clone();
                            self.fetch_of(&id, "review", News::Review);
                        }
                    }
                    if self.recent.as_ref().is_some_and(|g| g.answer.account != answer.account) {
                        self.forget_ship_filter();
                    }
                    self.recent = Some(Got { answer, down: false });
                    if changed {
                        self.close_period();
                        self.view.stats = view::Stats { sort: self.view.stats.sort, ..Default::default() };
                        if self.view.tab == Tab::Stats {
                            self.view.pane = Scroll::default();
                            self.hits.borrow_mut().clear();
                            self.pressed = None;
                            self.reset_bar_hint();
                        }
                        (self.marks.out, self.marks.marker) = (None, None);
                        self.marks.grow = Some(self.now);
                    }
                    self.brief_live();
                    self.refresh_hist_days();
                    self.sync_mode();
                    self.sync_day_page();
                }
                News::Curve(id, curve) => {
                    if let Some(m) = self.opened_as(&id) {
                        m.curve = curve;
                        self.bump_scene();
                    }
                }
                News::Pulls(id, pulls) => {
                    if let Some(m) = self.opened_as(&id)
                        && !pulls.is_empty()
                    {
                        m.frame.get_or_insert_with(Default::default).pulls = pulls;
                        self.bump_scene();
                    }
                }
                News::Did(id, did) => {
                    if let Some(m) = self.opened_as(&id) {
                        m.did = did;
                        self.bump_scene();
                    }
                }
                News::Swings(None, starts, swings) => {
                    if starts != self.live_starts() {
                        continue;
                    }
                    self.live.swings = swings;
                    self.bump_scene();
                }
                News::LogExported(note) => {
                    self.log_note = note;
                    self.bump_scene();
                }
                News::Backup(import, note, settings) => {
                    self.backup[usize::from(import)] = note;
                    if import
                        && self.note_seq == self.note_acked
                        && let Ok(notes) = Notes::read(&radar_core::data::dir())
                    {
                        self.notes = notes;
                        self.note_saved = None;
                        self.notes_moved();
                    }
                    if settings {
                        self.adopt_settings();
                    }
                    self.bump_scene();
                }
                News::Checked(_) if matches!(self.view.update, Update::Broken(update::STUCK) | Update::Failed(update::STUCK) | Update::Waiting(_)) => {}
                News::Checked(Ok(Some(found))) => {
                    // a look the server's word started that brings no release above the one put off with 稍后: still
                    // put off (Codex review); any other look offers what it found, as before
                    let hint_from = self.hint_from.take();
                    let hint_want = self.hint_want.take();
                    if let Some(want) = hint_want {
                        // Only lock out future retries for `want` once a signed release >= want actually arrived.
                        if !update::newer(&want, &found.1.version)
                            && self.hinted.as_deref().is_none_or(|h| update::newer(&want, h))
                        {
                            self.hinted = Some(want);
                        }
                    }
                    let older = self.release.as_ref().is_some_and(|(_, r)| update::newer(&r.version, &found.1.version));
                    let held = self.release.as_ref().is_some_and(|(_, r)| !update::newer(&found.1.version, &r.version));
                    if let (Some(was), true) = (hint_from, held) {
                        // a stale line answering with the release held already, or an older one: keep the held one,
                        // its prior update state, and whether its window is owed (s18-c1, s19-c1)
                        self.view.update = was;
                    } else {
                        if !older {
                            self.release = Some(found);
                        }
                        (self.owed, self.view.update) = (true, Update::Found);
                        self.bump_scene();
                    }
                }
                // a look the server's word started that fails or finds nothing leaves things as they were, and leaves
                // `hinted` unchanged so the same version may be retried after `HINT_GAP` once mirrors catch up
                News::Checked(Ok(None)) => {
                    self.hint_want = None;
                    self.view.update = self.hint_from.take().unwrap_or(Update::Latest);
                }
                News::Checked(Err(why)) => {
                    self.hint_want = None;
                    self.view.update = self.hint_from.take().unwrap_or(Update::Failed(why));
                }
                News::Loaded(got) => self.view.update = Update::Loading(got),
                News::Counted(id, true) => {
                    self.saved.counted.push(id);
                    self.save();
                }
                News::Counted(_, false) => {}
                News::Hint(v) => {
                    let now = std::time::Instant::now();
                    if self.hint_wanted_at(&v, now) {
                        let was = self.view.update;
                        self.hint_at = Some(now);
                        self.check_for(Some(v.clone()));
                        if self.view.update == Update::Checking {
                            self.hint_from = Some(was);
                            self.hint_want = Some(v);
                        }
                    }
                }
                News::Pictures => self.bump_scene(),
                News::Font(font) => {
                    font.load(&crate::misans::dir());
                    self.sync_mini();
                    self.bump_scene();
                }
                News::Taken(Ok(())) if self.fighting() => self.view.update = Update::Waiting(true),
                News::Taken(Ok(())) => self.restart(),
                News::Taken(Err(why)) => self.view.update = Update::Broken(why),
                News::Contribution(generation, value) => {
                    if self.view.estimate.waiting && self.view.estimate.generation == generation
                        && self.view.contribution.is_some_and(|p| view::accepts_contribution(self.model(), p))
                    {
                        self.view.estimate.waiting = false;
                        self.view.estimate.failed = value.is_none();
                        self.view.estimate.value = value;
                        self.bump_scene();
                    }
                }
                News::Review(id, review) => {
                    let revised = self.view.contribution.is_some()
                        && self.model().battle.as_ref().and_then(Battle::id).as_ref() == Some(&id)
                        && self.model().review.as_ref().and_then(|r| r.contribution.as_ref()) != review.contribution.as_ref();
                    if self.live.battle.as_ref().and_then(Battle::id).is_some_and(|live| live == id) {
                        // its replay is read into /recent a little after the results are in
                        if review.settled && self.live.review.as_ref().is_none_or(|r| !r.settled) {
                            self.brief_until = self.now + 120.0;
                        }
                        self.live.review = Some(review.clone());
                        self.brief_live();
                        self.bump_scene();
                    }
                    if let Some(m) = self.opened_as(&id) {
                        m.review = Some(review);
                        self.bump_scene();
                    }
                    if self.view.contribution.is_some_and(|p| !view::accepts_contribution(self.model(), p)) {
                        self.show_contribution(None);
                    }
                    if revised { self.estimate_contribution(); }
                }
                News::Replaying(done) => {
                    if self.replay_at != Some(done) {
                        self.replay = format!("补算中 {done}%");
                        self.replay_at = Some(done);
                        self.bump_scene();
                    }
                }
                News::Replay(Ok((p, note))) => {
                    self.replaying.store(false, Ordering::Release);
                    self.replay = note;
                    self.replay_at = None;
                    self.show_replay(p);
                }
                News::Replay(Err(why)) => {
                    self.replaying.store(false, Ordering::Release);
                    self.replay_at = None;
                    match self.replay_target.take() {
                        None => self.replay = why,
                        Some(ReplayTarget { id, .. }) => {
                            self.replay.clear();
                            self.battle_replay_err = Some((id, why));
                        }
                    }
                    self.bump_scene();
                }
                News::GameDir(dir) => self.take_game(dir),
                News::PeriodText(seq, text) => {
                    self.noting.store(false, Ordering::Release);
                    if seq == self.period_seq && !self.has_modal() {
                        let value = text.trim();
                        let days = value.parse::<u16>().ok().filter(|_| value.bytes().all(|b| b.is_ascii_digit()));
                        self.select_period(days.unwrap_or(0));
                    }
                }
                News::Noted(account, name, what, typed) => {
                    self.noting.store(false, Ordering::Release);
                    self.pressed = None;
                    if let Typed::MapTag(rev, idx) = what {
                        let tag: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(notes::TAG_MAX).collect();
                        if !tag.is_empty() && rev == self.found_rev && idx < self.found_targets.len() {
                            self.found_targets[idx] = tag;
                            if idx < 32 {
                                self.view.pick |= 1 << idx;
                            }
                            self.view.map_open = None;
                            self.reset_bar_hint();
                            self.bump_scene();
                        }
                    } else {
                        let (acc, nm) = (account.clone(), name.clone());
                        self.note(&account, &name, move |n, now| match &what {
                            Typed::Tag => n.make(&acc, &nm, &typed, now),
                            Typed::NewTag => n.new_tag(&typed),
                            Typed::Add(place) => n.add(&acc, &nm, &typed, place, now),
                            Typed::Edit(line) => n.edit(&acc, &nm, line, &typed, now),
                            Typed::MapTag(..) => unreachable!(),
                        });
                    }
                }
                News::WatchList(Ok(groups)) => self.found_watchlist(groups),
                // what waits to be imported stays: the friends read may be gone from the game by now
                News::WatchList(Err(why)) => {
                    self.watchlist = why;
                    self.bump_scene();
                }
                News::NotesSynced { seq, notes } => {
                    self.note_acked = seq;
                    self.saving.retain(|(s, _)| *s != seq);
                    if seq == self.note_seq && self.notes != notes {
                        self.notes = notes.clone();
                        self.notes_moved();
                    }
                    self.note_saved = Some(notes);
                }
                News::NotesFailed { seq, notes } => {
                    self.note_acked = seq;
                    if notes.is_some() {
                        self.note_saved = notes;
                    }
                    // with later ones still to be written, what the last of them leaves is shown
                    if seq == self.note_seq
                        && let Some(saved) = self.note_saved.clone()
                    {
                        self.notes = saved;
                    }
                    for (made, row) in self.note_import.into_iter().zip([&mut self.contacts, &mut self.watchlist]) {
                        if seq == made {
                            *row = crate::lang::t("没导入成：小本本没存上").into_owned();
                        }
                    }
                    // behind the list on show, if there is one
                    if let Some(i) = self.saving.iter().position(|(s, _)| *s == seq) {
                        self.failed.push(self.saving.remove(i).1);
                        self.show_failed();
                    }
                    self.drop_tag = None;
                    self.view.mod_ask = Some(Ask::NotSaved);
                    self.notes_moved();
                }
                News::Swings(Some(id), _, swings) => {
                    if let Some(m) = self.opened_as(&id) {
                        m.swings = swings;
                        self.bump_scene();
                    }
                }
                News::FeedbackLive { seq, text } => {
                    if seq == self.feedback_seq {
                        self.feedback_draft = text;
                        if matches!(self.feedback_status, FeedbackStatus::Sent(_) | FeedbackStatus::Failed(_)) {
                            self.feedback_status = FeedbackStatus::Idle;
                        }
                        self.bump_scene();
                    }
                }
                News::FeedbackEdited { seq, text, send } => {
                    if self.feedback_edit_seq == Some(seq) {
                        self.feedback_edit_seq = None;
                        self.noting.store(false, Ordering::Release);
                        if self.pressed == Some(Hit::FeedbackInput) {
                            self.pressed = None;
                        }
                    }
                    if seq == self.feedback_seq {
                        self.feedback_before_edit = None;
                        if let Ok(mut live) = self.feedback_live.lock() {
                            *live = None;
                        }
                        self.feedback_draft = text;
                        if matches!(self.feedback_status, FeedbackStatus::Sent(_) | FeedbackStatus::Failed(_)) {
                            self.feedback_status = FeedbackStatus::Idle;
                        }
                        self.bump_scene();
                        if send {
                            self.submit_feedback();
                        }
                    }
                }
                News::FeedbackCanceled { seq } => {
                    if self.feedback_edit_seq == Some(seq) {
                        self.feedback_edit_seq = None;
                        self.noting.store(false, Ordering::Release);
                        if self.pressed == Some(Hit::FeedbackInput) {
                            self.pressed = None;
                        }
                    }
                    if seq == self.feedback_seq {
                        if let Ok(mut live) = self.feedback_live.lock() {
                            *live = None;
                        }
                        if let Some((draft, status)) = self.feedback_before_edit.take() {
                            self.feedback_draft = draft;
                            self.feedback_status = status;
                        }
                        self.bump_scene();
                    }
                }
                News::FeedbackDone(reply) => {
                    self.feedback_before_edit = None;
                    match reply {
                        FeedbackReply::Sent { id, remaining } => {
                            self.feedback_draft.clear();
                            self.feedback_remaining = remaining;
                            self.feedback_quota_day = local_today();
                            self.feedback_day_checked = self.now;
                            self.feedback_status = FeedbackStatus::Sent(id);
                        }
                        FeedbackReply::Quota => {
                            self.feedback_remaining = 0;
                            self.feedback_quota_day = local_today();
                            self.feedback_day_checked = self.now;
                            self.feedback_status = FeedbackStatus::OverQuota;
                        }
                        FeedbackReply::Failed(reason) => {
                            self.feedback_status = FeedbackStatus::Failed(reason);
                        }
                    }
                    self.bump_scene();
                }
                News::FeedbackReplies { starts, items, from_mark_read } => {
                    if starts != self.live_starts() {
                        continue;
                    }
                    if !from_mark_read {
                        let due = self.receipts_due(&items, std::time::Instant::now());
                        if !due.is_empty() {
                            self.fetch(move |port| mark_replies_read(port, starts, due));
                        }
                    }
                    let prev_just: std::collections::HashSet<(String, u32)> = if self.view.replies_open {
                        self.replies.iter().filter(|r| r.just_read).map(|r| (r.id.clone(), r.rev)).collect()
                    } else {
                        std::collections::HashSet::new()
                    };
                    let next: Vec<AuthorReplyView> = if from_mark_read {
                        let mut by_id: std::collections::HashMap<String, AuthorReplyView> = self
                            .replies
                            .iter()
                            .cloned()
                            .map(|mut r| {
                                r.just_read = prev_just.contains(&(r.id.clone(), r.rev));
                                (r.id.clone(), r)
                            })
                            .collect();
                        for it in items {
                            if !it.unread {
                                let floor = self.replies_read_floor.entry(it.id.clone()).or_insert(0);
                                *floor = (*floor).max(it.rev);
                            }
                            let floor = self.replies_read_floor.get(&it.id).copied().unwrap_or(0);
                            let unread = it.unread && it.rev > floor;
                            let just_read = prev_just.contains(&(it.id.clone(), it.rev));
                            match by_id.get_mut(&it.id) {
                                Some(cur) if cur.rev > it.rev => {
                                    cur.unread = cur.unread && cur.rev > floor;
                                }
                                Some(cur) if cur.rev == it.rev => {
                                    cur.unread = cur.unread && unread;
                                    cur.just_read = just_read;
                                }
                                _ => {
                                    by_id.insert(
                                        it.id.clone(),
                                        AuthorReplyView {
                                            id: it.id,
                                            rev: it.rev,
                                            text: it.text,
                                            replied_at_utc: it.replied_at_utc,
                                            orig_text: it.orig_text,
                                            unread,
                                            just_read,
                                        },
                                    );
                                }
                            }
                        }
                        let mut merged: Vec<AuthorReplyView> = by_id.into_values().collect();
                        merged.sort_by(|a, b| b.replied_at_utc.cmp(&a.replied_at_utc).then_with(|| b.id.cmp(&a.id)));
                        merged
                    } else {
                        items
                            .into_iter()
                            .map(|it| {
                                if !it.unread {
                                    let floor = self.replies_read_floor.entry(it.id.clone()).or_insert(0);
                                    *floor = (*floor).max(it.rev);
                                }
                                let floor = self.replies_read_floor.get(&it.id).copied().unwrap_or(0);
                                let unread = it.unread && it.rev > floor;
                                let just_read = prev_just.contains(&(it.id.clone(), it.rev));
                                AuthorReplyView {
                                    id: it.id,
                                    rev: it.rev,
                                    text: it.text,
                                    replied_at_utc: it.replied_at_utc,
                                    orig_text: it.orig_text,
                                    unread,
                                    just_read,
                                }
                            })
                            .collect()
                    };
                    let unread = next.iter().filter(|r| r.unread).count();
                    if self.replies != next || self.view.replies_unread != unread {
                        self.replies = next;
                        self.view.replies_unread = unread;
                        self.bump_scene();
                    }
                }
                News::Layout { epoch, at, layout } => {
                    if epoch == self.layout_epoch {
                        self.apply_layout(at, layout);
                    }
                }
                News::Friends { epoch, game, streamer, link, mod_in, maybe_in } => {
                    let cur_game = self.in_use().map(|i| self.games[i].path.as_path());
                    if epoch == self.friends_epoch && cur_game == game.as_deref() && streamer == self.view.prefs.streamer {
                        let next_friends = (streamer || link == radar_core::streamer::Link::Unsupported).then_some(link);
                        let next_drop_failed = self.drop_failed && !streamer && maybe_in;
                        if self.friends.0 != next_friends || self.mod_in != mod_in || self.drop_failed != next_drop_failed {
                            self.bump_scene();
                        }
                        self.friends.0 = next_friends;
                        self.mod_in = mod_in;
                        self.drop_failed = next_drop_failed;
                    }
                }
                News::Mini(ev) => match ev {
                    MiniEvent::Hover(hit) => self.mini_hover = hit,
                    MiniEvent::Click(hit) => self.click(hit),
                    MiniEvent::Sizing { width, scale } => (self.saved.mini_width, self.saved.mini_scale) = (Some(width), Some(scale)),
                    MiniEvent::Settled(pos) => {
                        self.saved.mini_pos = Some(pos);
                        self.save();
                    }
                    MiniEvent::Tick => {}
                    // the layout page's changes reach it while the big window is minimized too
                    MiniEvent::Poll => self.look_at_layout(),
                },
            }
        }
        self.mark_playing();
        // the new exe waits for this battle's end: seen in its frames, which come here also while minimized (no tick
        // then). A battle cleared from the page (a setting that restarts the server, another game) is not over:
        // it is waited for again (Codex review)
        if matches!(self.view.update, Update::Waiting(_)) && self.live.battle.is_some() && self.live.ended {
            self.restart();
        }
        self.count();
        if self.mini_win.is_some() {
            self.sample(self.now);
            self.sync_mini();
        }
    }

    fn pointer(&mut self, kind: Pointer, x: f32, y: f32) {
        let hit = if kind == Pointer::Leave { None } else { self.hit(x, y) };
        self.pointer = (kind != Pointer::Leave).then_some((x, y));
        let now = self.current_now();
        self.motion.get_mut().hold(hit.is_some() && hit == self.pressed, now);
        match kind {
            Pointer::Down => {
                if hit.is_none() {
                    self.view.nav_menu = false;
                    self.set_capturing_hotkey(None);
                }
                self.pressed = hit;
                if let Some(hit) = hit {
                    self.motion.get_mut().press(hit, now);
                }
                self.rest = self.told(x, y).map(|t| (t, f64::INFINITY));
                self.held = hit.and_then(|bar| {
                    let (scroll, b) = self.scroll(bar)?;
                    Some(Held { bar, below: y - scroll.thumb(b.track())?.y })
                });
                if let Some(Hit::TagRow(i)) = hit {
                    self.tag_drag = self.offered(i).map(|t| (t, y + self.view.pane.offset()));
                    self.view.tag_drag = Some((i, 0.0));
                    self.motion.get_mut().grab(now);
                }
                self.scrubbing = hit == Some(Hit::Scrub);
                if self.scrubbing {
                    self.scrub(x);
                }
                if matches!(hit, Some(Hit::UiFontWeight | Hit::UiFontSize | Hit::FontWeight | Hit::FontSize)) {
                    self.font_drag = hit;
                    self.drag_font(hit.unwrap(), x);
                }
            }
            Pointer::Move if self.scrubbing => self.scrub(x),
            Pointer::Move if self.font_drag.is_some() => {
                if let Some(h) = self.font_drag {
                    self.drag_font(h, x);
                }
            }
            Pointer::Move => {
                self.drag_tag(y);
                if let Some(held) = self.held
                    && let Some((scroll, b)) = self.scroll(held.bar)
                {
                    let (track, to) = (b.track(), y - held.below);
                    scroll.drag(track, to);
                    let over = scroll.thumb(track).map_or(0.0, |t| t.y - to);
                    if let Some(i) = BARS.iter().position(|b| *b == held.bar) {
                        self.motion.get_mut().stretch(i, if over.abs() < 0.5 { 0.0 } else { over }, now);
                    }
                }
            }
            Pointer::Up => {
                (self.held, self.scrubbing) = (None, false);
                if self.font_drag.take().is_some() {
                    self.reset_bar_hint();
                    self.save();
                }
                self.motion.get_mut().release(now);
                self.motion.get_mut().slack(now);
                self.drop_dragged(y);
                if let Some(hit) = self.pressed.take().filter(|p| Some(*p) == hit) {
                    self.click(hit);
                }
            }
            Pointer::Leave => {}
        }
    }

    fn right_click(&mut self, x: f32, y: f32) {
        let hit = self.hit(x, y);
        // on the menu itself: it stays
        if matches!(hit, Some(Hit::QuickTag(_))) {
            return;
        }
        self.close_quick();
        self.view.nav_menu = false;
        if !matches!(hit, Some(Hit::Player(..) | Hit::Contribution(Some(_)) | Hit::NavDismiss)) || self.notes.offered().next().is_none() {
            return;
        }
        // past the backdrop of an open menu: on to the next player with one click. A window over the page leaves none
        let player = self.hits.borrow().iter().find_map(|(r, h)| if let Hit::Player(enemy, row) = *h && r.contains(x, y) { Some((enemy, row)) } else { None });
        if let Some((enemy, row)) = player
            && let Some(b) = self.model().battle.as_ref()
            && let Some(p) = if enemy { &b.enemies } else { &b.allies }.players.get(row)
            && let Some(account) = p.account_id.clone()
        {
            self.quick = Some(view::Quick { account, name: p.name.clone(), at: (x, y) });
            (self.rest, self.pressed) = (None, None);
        }
    }

    fn wheel(&mut self, x: f32, y: f32, notches: f32) {
        self.close_quick();
        let [pane, list, rows, ships, log, side] = self.bars.get();
        let h = self.view.size.1;
        let on = |b: Option<Bar>| b.is_some_and(|b| b.area.contains(x, y));
        if self.has_modal() {
            if on(log) {
                Bar::fit(log, &mut self.view.log);
                if !self.view.log.wheel(notches) && !self.view.log.moving() {
                    let now = self.current_now();
                    self.motion.get_mut().wheel(4, notches, now);
                }
            }
            return;
        }
        if on(side) && self.view.side.wheel(notches) {
            return;
        }
        // a folded table takes the wheel only while all of it is in sight, and gives it to the page at its end
        let whole = |b: Option<Bar>| b.is_some_and(|b| b.area.y >= 52.5 && b.area.bottom() <= h + 0.5);
        let s = &mut self.view.stats;
        let past = |s: &Scroll| !s.moving() && s.max() > 0.0;
        let taken = (on(rows) && whole(rows) && s.rows.wheel(notches)) || (on(ships) && whole(ships) && s.ships.wheel(notches)) || (on(list) && self.view.list.wheel(notches));
        let end = if taken {
            None
        } else if on(pane) {
            self.dismiss_feedback_input();
            (!self.view.pane.wheel(notches) && past(&self.view.pane)).then_some(0)
        } else if on(list) {
            past(&self.view.list).then_some(1)
        } else {
            (on(side) && past(&self.view.side)).then_some(5)
        };
        if let Some(bar) = end {
            let now = self.current_now();
            self.motion.get_mut().wheel(bar, notches, now);
        }
    }

    fn hand(&self) -> bool {
        self.view.hover.is_some_and(|h| !h.is_bar() && h != Hit::NavDismiss)
    }

    fn hotkey(&mut self, id: i32) {
        self.set_capturing_hotkey(None);
        self.view.nav_menu = false;
        self.dismiss_note_input();
        self.dismiss_feedback_input();
        (self.pending, self.marks.leave) = (None, None);
        match id {
            HK_TOGGLE => self.call_up(),
            HK_SWITCH => {
                let next = if self.view.tab == Tab::Focus { Tab::Roster } else { Tab::Focus };
                self.go(next);
            }
            _ => {}
        }
    }

    fn hotkey_registered(&mut self, id: i32, ok: bool) {
        if id == HK_TOGGLE {
            self.view.hotkey_conflict[0] = !ok;
        } else if id == HK_SWITCH {
            self.view.hotkey_conflict[1] = !ok;
        }
    }

    fn focus_lost(&mut self) {
        self.close_quick();
        let now = self.current_now();
        self.motion.get_mut().release(now);
        if let (_, Some((i, _))) = (self.tag_drag.take(), self.view.tag_drag.take()) {
            self.motion.get_mut().drop_row(i, i, now);
        }
        if self.font_drag.take().is_some() {
            self.reset_bar_hint();
            self.save();
        }
        self.set_capturing_hotkey(None);
    }

    fn key_down(&mut self, vk: u32, modifiers: u32) -> bool {
        if vk == 0x1B && self.view.font_pick.is_some() {
            self.view.font_pick = None;
            return true;
        }
        if vk == 0x1B && self.view.replies_open {
            if self.replies_covered() {
                return false;
            }
            self.view.replies_open = false;
            for r in &mut self.replies {
                r.just_read = false;
            }
            self.bump_scene();
            return true;
        }
        if vk == 0x1B && self.view.tab == Tab::Stats && self.view.stats.period_open && !self.has_modal() {
            self.close_period();
            return true;
        }
        if vk == 0x1B && self.close_quick() {
            return true;
        }
        let Some(slot) = self.view.capturing_hotkey else {
            return false;
        };
        if vk == 0x1B && modifiers == 0 {
            self.set_capturing_hotkey(None);
            return true;
        }
        let bind = HotkeyBind { modifiers, vk };
        // still waiting for a key: the row says which ones do
        if !bind.is_valid() {
            return true;
        }
        self.view.hotkeys[slot] = Some(bind);
        self.view.hotkey_conflict[slot] = false;
        if slot == 0 {
            self.saved.hotkey_toggle = Some(bind);
        } else {
            self.saved.hotkey_switch = Some(bind);
        }
        self.transition_hotkey_capture(None, Some(slot));
        self.save();
        true
    }

    fn take_ops(&mut self) -> Vec<Op> {
        std::mem::take(&mut self.ops)
    }
}

fn check_friends_change(
    game: Option<PathBuf>,
    streamer: bool,
    store: bool,
    epoch: u64,
    prev_friends: Option<radar_core::streamer::Link>,
    prev_mod_in: bool,
    prev_drop_failed: bool,
) -> Option<News> {
    let link = game.as_deref().map_or(radar_core::streamer::Link::Missing, radar_core::streamer::link);
    let check_mod = if store { radar_core::streamer::mod_in_latest } else { radar_core::streamer::mod_in };
    let mod_in = game.as_deref().is_some_and(check_mod);
    let maybe_in = !streamer && game.as_deref().is_some_and(radar_core::streamer::mod_maybe_in);
    let next_friends = (streamer || link == radar_core::streamer::Link::Unsupported).then_some(link);
    let next_drop_failed = prev_drop_failed && !streamer && maybe_in;
    (next_friends != prev_friends || mod_in != prev_mod_in || next_drop_failed != prev_drop_failed)
        .then_some(News::Friends { epoch, game, streamer, link, mod_in, maybe_in })
}

fn local_today() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
