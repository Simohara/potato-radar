//! 海猴通鉴 for macOS: the roster and live pages of the Windows app, drawn with egui and fed by `radar-cli serve`
//! over HTTP — on this machine or on the one with the game (`serve --lan`: 主辅机分离). The address comes from
//! `radar-mac HOST:PORT` or from 「设置」, kept in `mac-ui.json` under the data folder.
mod battle;
mod server;
mod views;

use battle::{Battle, Frame, Live, Past};
use eframe::egui;
use server::{FoundHost, Reply, Server};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Roster,
    Live,
    History,
    Settings,
}

/// What the polling thread brings back.
pub enum News {
    /// `/battle`: the battle as it stands; `frames` only for a new one (what `/frames` has so far).
    Battle(Battle, Vec<Frame>),
    /// `/live`: one more frame of the battle being played.
    Frame(Frame),
    /// `/history`: the battles the server has logged.
    History(Vec<Past>),
    /// `/history/<id>/curve`: where the win chance went in a logged battle.
    Curve(String, Vec<(f64, f64)>),
    /// Whether the server answered the last look.
    Up(bool),
    /// What a search of the local network found.
    Found(Vec<FoundHost>),
}

#[derive(Default)]
pub struct Model {
    pub battle: Option<Battle>,
    pub live: Option<Live>,
    /// (battle second, our win chance) of the battle being played.
    pub curve: Vec<(f64, f64)>,
    pub history: Vec<Past>,
    /// The logged battle opened in 历史.
    pub open_past: Option<String>,
    pub past_curve: Vec<(f64, f64)>,
}

pub struct App {
    pub server: Server,
    /// What the address field in 设置 holds.
    pub address: String,
    pub tab: Tab,
    pub model: Model,
    pub connected: bool,
    /// Hosts the last search found on the local network.
    pub found: Vec<FoundHost>,
    pub searching: bool,
    /// A search has finished at least once: [found] is its answer, not just the empty start.
    pub searched: bool,
    /// No address was given on the command line: a host found by the search may be taken by itself.
    auto: bool,
    /// The player opened in 阵容: his account id, or `name-index` when he has none.
    pub expanded: Option<String>,
    gen: Arc<AtomicU64>,
    tx: Sender<News>,
    rx: Receiver<News>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    #[serde(default)]
    server: String,
}

fn saved_path() -> PathBuf {
    radar_core::data::dir().join("mac-ui.json")
}

fn load_saved() -> Saved {
    std::fs::read_to_string(saved_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_saved(saved: &Saved) {
    let path = saved_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, serde_json::to_string_pretty(saved).unwrap_or_default());
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, server: Server, given: bool) -> Self {
        views::setup(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mut app = App {
            address: server.label(),
            server,
            tab: Tab::Roster,
            model: Model::default(),
            connected: false,
            found: Vec::new(),
            searching: false,
            searched: false,
            auto: !given,
            expanded: None,
            gen: Arc::new(AtomicU64::new(0)),
            tx,
            rx,
        };
        app.connect();
        if !given {
            app.search();
        }
        app
    }

    /// Follows `server` from a thread of its own; whatever it finds lands on the channel.
    pub fn connect(&mut self) {
        self.model = Model::default();
        self.connected = false;
        let mine = self.gen.fetch_add(1, Ordering::AcqRel) + 1;
        let (server, gen, tx) = (self.server.clone(), self.gen.clone(), self.tx.clone());
        std::thread::spawn(move || follow(server, gen, mine, tx));
        save_saved(&Saved { server: self.server.label() });
    }

    /// Looks for `serve` hosts on the local network (UDP broadcast); the answer lands on the channel.
    pub fn search(&mut self) {
        if self.searching {
            return;
        }
        self.searching = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(News::Found(server::discover()));
        });
    }

    /// Opens a logged battle in 历史: its roster at once, its win-chance curve from the server.
    pub fn open_past(&mut self, id: String) {
        self.model.open_past = Some(id.clone());
        self.model.past_curve.clear();
        let (server, tx) = (self.server.clone(), self.tx.clone());
        std::thread::spawn(move || {
            if let Some(curve) = server.json::<Vec<(f64, f64)>>(&format!("/history/{id}/curve")) {
                let _ = tx.send(News::Curve(id, curve));
            }
        });
    }
}

impl App {
    fn take(&mut self) {
        while let Ok(news) = self.rx.try_recv() {
            match news {
                News::Battle(b, frames) => {
                    let fresh = self.model.battle.as_ref().is_none_or(|old| old.date_time != b.date_time);
                    if fresh {
                        self.model.curve = frames.iter().filter_map(|f| Some((f.live.sec?, f.live.p?))).collect();
                        self.model.live = frames.last().map(|f| f.live.clone());
                        self.model.open_past = None;
                        self.expanded = None;
                    }
                    self.model.battle = Some(b);
                }
                News::Frame(f) => {
                    if let (Some(sec), Some(p)) = (f.live.sec, f.live.p) {
                        self.model.curve.push((sec, p));
                    }
                    self.model.live = Some(f.live);
                }
                News::History(history) => {
                    self.model.history = history;
                    if let Some(id) = self.model.open_past.clone() {
                        if !self.model.history.iter().any(|p| p.id == id) {
                            self.model.open_past = None;
                        }
                    }
                    // the newest battle opens by itself, so the page is never blank
                    if self.model.open_past.is_none() {
                        if let Some(id) = self.model.history.first().map(|p| p.id.clone()) {
                            self.open_past(id);
                        }
                    }
                }
                News::Curve(id, curve) => {
                    if self.model.open_past.as_deref() == Some(id.as_str()) {
                        self.model.past_curve = curve;
                    }
                }
                News::Up(up) => self.connected = up,
                News::Found(list) => {
                    self.searching = false;
                    self.searched = true;
                    self.found = list;
                    // no address on the command line and nothing connected yet: take the host the network answered with
                    if self.auto && !self.connected {
                        if let Some(first) = self.found.first().cloned() {
                            self.address = first.server.label();
                            self.server = first.server;
                            self.connect();
                        }
                    }
                }
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take();
        views::draw(self, ctx);
        // the polling thread has no context of its own: wake up often enough to take what it brings
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

/// Follows the server: `/battle` every second (a new battle brings its frames too), `/live` while one runs,
/// `/history` every fifth look. Ends when a newer `connect` bumps the generation.
fn follow(server: Server, gen: Arc<AtomicU64>, mine: u64, tx: Sender<News>) {
    let (mut shown, mut date, mut clock, mut seen_history) = (String::new(), String::new(), f64::NAN, String::new());
    let (mut n, mut up) = (0u32, None);
    while gen.load(Ordering::Acquire) == mine {
        n += 1;
        let reachable = match server.get_reply("/battle", Duration::from_secs(10)) {
            Reply::Body(text) => {
                if text != shown {
                    if let Ok(b) = serde_json::from_str::<Battle>(&text) {
                        let fresh = b.date_time != date;
                        let frames: Vec<Frame> = if fresh {
                            date = b.date_time.clone();
                            clock = f64::NAN;
                            server.json("/frames").unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        if tx.send(News::Battle(b, frames)).is_err() {
                            return;
                        }
                        shown = text;
                    }
                }
                true
            }
            Reply::Empty => true,
            Reply::Down => false,
        };
        if up != Some(reachable) {
            up = Some(reachable);
            if !reachable {
                // the next server is taken whole again
                shown.clear();
                date.clear();
                clock = f64::NAN;
            }
            if tx.send(News::Up(reachable)).is_err() {
                return;
            }
        }
        if reachable {
            if let Some(f) = server.json::<Frame>("/live") {
                if f.clock != clock {
                    clock = f.clock;
                    if tx.send(News::Frame(f)).is_err() {
                        return;
                    }
                }
            }
            if n % 5 == 1 {
                if let Reply::Body(text) = server.get_reply("/history", Duration::from_secs(20)) {
                    if text != seen_history {
                        if let Ok(list) = serde_json::from_str::<Vec<Past>>(&text) {
                            seen_history = text;
                            if tx.send(News::History(list.into_iter().map(Past::settled).collect())).is_err() {
                                return;
                            }
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if reachable { 900 } else { 1500 }));
    }
}

fn main() -> eframe::Result<()> {
    let saved = load_saved();
    let given = std::env::args().nth(1).and_then(|a| Server::parse(&a));
    let server = given.clone().or_else(|| Server::parse(&saved.server)).unwrap_or(Server { host: "127.0.0.1".into(), port: Server::DEFAULT_PORT });
    let with_arg = given.is_some();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1060.0, 640.0]).with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("海猴通鉴", options, Box::new(move |cc| Ok(Box::new(App::new(cc, server, with_arg)))))
}

