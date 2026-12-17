//! The window: a top bar with the tabs and four pages — 阵容, 实况, 历史, 设置 — drawn with egui. Colours and words
//! follow radar-app's roster and live pages; the cards on a light ground are this window's own.
use crate::battle::*;
use crate::{App, Tab};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke};
use radar_core::rating::{PR_CUTS, band};

const INK: Color32 = Color32::from_rgb(0x14, 0x17, 0x1a);
const MUTE: Color32 = Color32::from_rgb(0x59, 0x62, 0x6b);
const LINE: Color32 = Color32::from_rgb(0xe3, 0xe7, 0xea);
const GROUND: Color32 = Color32::from_rgb(0xf3, 0xf5, 0xf7);
const US: Color32 = Color32::from_rgb(0x11, 0x60, 0x3f);
const THEM: Color32 = Color32::from_rgb(0xa3, 0x28, 0x2a);
const EVEN: Color32 = Color32::from_rgb(0x3d, 0x46, 0x50);
const WARN: Color32 = Color32::from_rgb(0xbd, 0x43, 0x12);
const BOSS: Color32 = Color32::from_rgb(0x79, 0x3d, 0xb6);
const GOOD: Color32 = Color32::from_rgb(0x2f, 0x80, 0x00);
const GOLD: Color32 = Color32::from_rgb(0xb3, 0x86, 0x00);

/// The eight PR bands as text on white: the same palette as radar-app's stats tables.
const BAND: [Color32; 8] = [
    Color32::from_rgb(0xcd, 0x33, 0x33),
    Color32::from_rgb(0xc2, 0x54, 0x00),
    Color32::from_rgb(0x8f, 0x6b, 0x00),
    Color32::from_rgb(0x2f, 0x80, 0x00),
    Color32::from_rgb(0x1d, 0x5c, 0x00),
    Color32::from_rgb(0x17, 0x7a, 0x93),
    Color32::from_rgb(0x79, 0x3d, 0xb6),
    Color32::from_rgb(0x58, 0x2b, 0x80),
];

/// The window once: a Chinese face from the system (egui's own fonts have none) and the light look.
pub fn setup(ctx: &egui::Context) {
    const FACES: [&str; 4] = [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/STHeiti Medium.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    for path in FACES {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("cjk".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = Color32::WHITE;
    visuals.window_fill = Color32::WHITE;
    visuals.faint_bg_color = GROUND;
    visuals.extreme_bg_color = GROUND;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, INK);
    for w in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active, &mut visuals.widgets.open] {
        w.corner_radius = CornerRadius::same(6);
    }
    visuals.selection.bg_fill = US;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(20.0));
    });
}

/// A white card on the light ground, as wide as the column it sits in.
fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
}

/// A small rounded pill of text, tinted in its colour.
fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.13))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color).strong());
        });
}

/// A fixed-width cell of a row: the text starts at its left edge, cut with … when it does not fit, so the next
/// column starts at the same place in every row.
fn cell(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(egui::vec2(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(egui::Label::new(text).truncate());
    });
}

fn band_color(score: Option<f64>) -> Color32 {
    score.map_or(MUTE, |s| BAND[usize::from(band(s, &PR_CUTS)).min(7)])
}

fn side_color(side: Side) -> Color32 {
    match side {
        Side::Ally => US,
        Side::Enemy => THEM,
        Side::Even => EVEN,
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(Color32::WHITE).inner_margin(Margin::symmetric(16, 10))).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("海猴通鉴").strong().size(20.0).color(INK));
            ui.add_space(8.0);
            for (tab, label) in [(Tab::Roster, "阵容"), (Tab::Live, "实况"), (Tab::History, "历史"), (Tab::Settings, "设置")] {
                let selected = app.tab == tab;
                let text = RichText::new(label).size(14.0).color(if selected { Color32::WHITE } else { MUTE });
                let button = egui::Button::new(text).fill(if selected { US } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).corner_radius(CornerRadius::same(7));
                if ui.add(button).clicked() {
                    app.tab = tab;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (text, color) = if app.connected {
                    (format!("● 已连接 {}", app.server.label()), US)
                } else {
                    (format!("○ 未连接 {}", app.server.label()), THEM)
                };
                ui.label(RichText::new(text).size(13.0).color(color));
                if let Some(b) = &app.model.battle {
                    ui.label(RichText::new(format!("{} · {}", map_name(&b.map), b.date_time)).size(13.0).color(MUTE));
                }
            });
        });
        ui.separator();
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(GROUND).inner_margin(Margin::symmetric(16, 12))).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match app.tab {
            Tab::Roster => roster(ui, app),
            Tab::Live => live(ui, app),
            Tab::History => history(ui, app),
            Tab::Settings => settings(ui, app),
        });
    });
}

/// What the pages say when there is no battle on show; without a server it looks for one.
fn note(ui: &mut egui::Ui, app: &mut App) {
    ui.add_space(30.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(600.0);
        card(ui, |ui| {
            ui.add_space(14.0);
            if app.connected {
                ui.label(RichText::new("还没有对局").strong().size(18.0).color(INK));
                ui.add_space(4.0);
                ui.label(RichText::new("主机那边进随机战（或排位）就会出来。").size(13.0).color(MUTE));
            } else {
                ui.label(RichText::new("没有连上主机").strong().size(18.0).color(INK));
                ui.add_space(4.0);
                ui.label(RichText::new("开游戏的电脑上运行 radar-app.exe serve --lan，两台电脑连在同一个路由器下就行。").size(13.0).color(MUTE));
                ui.add_space(10.0);
                search_controls(ui, app);
            }
            ui.add_space(14.0);
        });
    });
}

/// 「自动寻找主机」 and the hosts the last search found: one click connects.
fn search_controls(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        let label = if app.searching { "正在寻找…" } else { "自动寻找主机" };
        let button = egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
            .fill(if app.searching { MUTE } else { US })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(7))
            .min_size(egui::vec2(140.0, 30.0));
        if ui.add_enabled(!app.searching, button).clicked() {
            app.search();
        }
        if !app.connected && !app.searching && app.searched && app.found.is_empty() {
            ui.label(RichText::new("没找到？确认主机开着 serve --lan，或者到「设置」手动填地址").size(12.0).color(MUTE));
        }
    });
    if !app.found.is_empty() {
        ui.add_space(6.0);
        let mut pick = None;
        for h in &app.found {
            let here = h.server == app.server && app.connected;
            egui::Frame::new().fill(GROUND).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (name, addr) = if h.name.is_empty() { (h.server.label(), String::new()) } else { (h.name.clone(), h.server.label()) };
                    cell(ui, 170.0, RichText::new(name).strong().size(14.0).color(INK));
                    cell(ui, 150.0, RichText::new(addr).size(12.0).color(MUTE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if here {
                            chip(ui, "当前", US);
                        } else if ui.add(egui::Button::new(RichText::new("连接").strong().color(Color32::WHITE)).fill(US).stroke(Stroke::NONE).corner_radius(CornerRadius::same(6)).min_size(egui::vec2(54.0, 24.0))).clicked() {
                            pick = Some(h.server.clone());
                        }
                    });
                });
            });
        }
        if let Some(server) = pick {
            app.address = server.label();
            app.server = server;
            app.connect();
        }
    }
}

// ---------- 阵容 ----------

fn roster(ui: &mut egui::Ui, app: &mut App) {
    if app.model.battle.is_none() {
        note(ui, app);
        return;
    }
    let Some(b) = app.model.battle.as_ref() else { return };
    let (word, side) = verdict(b.win.margin);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("开局预判").size(13.0).color(MUTE));
            ui.label(RichText::new(chance(b.win.margin)).strong().size(24.0).color(side_color(side)));
            ui.label(RichText::new(word).size(15.0).color(side_color(side)));
            if let Some(p) = app.model.live.as_ref().and_then(|l| l.p) {
                ui.add_space(18.0);
                let (now_word, now_side) = verdict(Some(p));
                ui.label(RichText::new("现在").size(13.0).color(MUTE));
                ui.label(RichText::new(chance(Some(p))).strong().size(24.0).color(side_color(now_side)));
                ui.label(RichText::new(now_word).size(15.0).color(side_color(now_side)));
            }
            if b.waits("stats") || b.waits("extras") {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("正在查玩家数据…").size(13.0).color(MUTE));
                });
            }
        });
    });
    ui.add_space(10.0);
    let expanded = &mut app.expanded;
    ui.columns(2, |cols| {
        team(&mut cols[0], &b.allies, true, expanded);
        team(&mut cols[1], &b.enemies, false, expanded);
    });
}

fn team(ui: &mut egui::Ui, t: &Team, ally: bool, expanded: &mut Option<String>) {
    let side = if ally { US } else { THEM };
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(if ally { "我方" } else { "敌方" }).strong().size(16.0).color(side));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                chip(ui, &format!("均分 {}", int(t.avg_score)), side);
                chip(ui, &format!("均胜率 {}", pct(t.avg_win_rate, 1)), side);
            });
        });
        ui.add_space(4.0);
        for (i, p) in t.players.iter().enumerate() {
            let key = p.account_id.clone().unwrap_or_else(|| format!("{}-{i}", p.name));
            let open = expanded.as_deref() == Some(key.as_str());
            let bg = if open { GROUND } else if i % 2 == 1 { Color32::from_rgb(0xfa, 0xfb, 0xfc) } else { Color32::TRANSPARENT };
            let frame = egui::Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let tier = roman(p.ship.tier);
                        cell(ui, 26.0, RichText::new(tier).size(11.0).color(MUTE).strong());
                        cell(ui, 28.0, RichText::new(kind_zh(&p.ship.kind)).size(11.0).color(MUTE));
                        cell(ui, 116.0, RichText::new(p.ship_label()).strong().size(14.0).color(INK));
                        for (text, color) in tags(p) {
                            chip(ui, text, color);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let score = p.score.filter(|_| p.overall.is_some() && !p.flags.afk_bot);
                            ui.label(RichText::new(int(score)).strong().size(16.0).color(band_color(score)));
                        });
                    });
                    ui.horizontal(|ui| {
                        cell(ui, 70.0, RichText::new(p.short_name()).size(12.0).color(if p.is_self { US } else { MUTE }).strong());
                        match (&p.overall, p.status.as_str()) {
                            (Some(o), _) => {
                                ui.label(RichText::new(format!("{}场 · 胜率 {} · {}", int(Some(o.battles)), pct(Some(o.win_rate), 0), p.key_figure())).size(12.0).color(MUTE));
                            }
                            (None, "hidden") => {
                                ui.label(RichText::new(p.seen_text(true).unwrap_or_else(|| "隐藏战绩".into())).size(12.0).color(MUTE));
                            }
                            (None, "bot") => {
                                ui.label(RichText::new("人机").size(12.0).color(MUTE));
                            }
                            (None, "unavailable") => {
                                ui.label(RichText::new("水表没查到").size(12.0).color(WARN));
                            }
                            _ => {
                                if p.waits("stats") {
                                    ui.label(RichText::new("查水表中…").size(12.0).color(MUTE));
                                }
                            }
                        }
                    });
                    if open {
                        details(ui, p);
                    }
                });
            if frame.response.interact(Sense::click()).clicked() {
                *expanded = if open { None } else { Some(key) };
            }
        }
    });
}

/// The marks after a ship's name: text and colour.
fn tags(p: &Player) -> Vec<(&'static str, Color32)> {
    let f = &p.flags;
    let rated = p.overall.is_some() && !f.afk_bot;
    let score = p.score.filter(|_| rated);
    let mut v = Vec::new();
    if score.is_some_and(|s| s >= PR_CUTS[5]) {
        v.push(("大佬", BOSS));
    }
    if f.reroll {
        v.push(("转生", GOOD));
    }
    if f.novice {
        v.push(("新手", WARN));
    }
    if f.low_tier_monster {
        v.push(("低级炸鱼怪", WARN));
    }
    if f.afk_bot {
        v.push(("脚本", WARN));
    }
    if score.is_some_and(|s| s < PR_CUTS[0]) && !f.novice {
        v.push(("不如脚本", WARN));
    }
    if f.division_carried {
        v.push(("靠车队", THEM));
    }
    v
}

/// The opened player: his ship, his solo record, karma and the last seven days.
fn details(ui: &mut egui::Ui, p: &Player) {
    ui.add_space(4.0);
    ui.separator();
    egui::Grid::new(format!("d-{}", p.name)).num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.label(RichText::new(label).size(12.0).color(MUTE));
            ui.label(RichText::new(value).size(12.0).color(INK));
            ui.end_row();
        };
        if let Some(s) = &p.ship_stats {
            row("本船", format!("{}场 · 胜率 {} · 场均 {} · 击杀 {} · 存活 {}", int(Some(s.battles)), pct(s.win_rate, 1), wan(s.avg_damage), int(s.avg_frags), pct(s.survival, 0)));
        }
        if let Some(o) = &p.overall {
            row("账号", format!("{}场 · 胜率 {}", int(Some(o.battles)), pct(Some(o.win_rate), 1)));
            if let Some(solo) = o.solo_win_rate {
                row("单排", pct(Some(solo), 1));
            }
        }
        if let Some(k) = p.karma {
            row("人品", k.to_string());
        }
        if let Some(r) = &p.recent {
            row("近7天", format!("{}场 · 胜率 {} · 场均 {}", int(Some(r.battles)), pct(Some(r.win_rate), 1), wan(Some(r.avg_damage))));
        }
        if let Some(t) = p.seen_text(false) {
            row("遇过", t);
        }
        if let Some(e) = &p.error {
            row("错误", e.clone());
        }
    });
}

// ---------- 实况 ----------

fn live(ui: &mut egui::Ui, app: &mut App) {
    if app.model.battle.is_none() || app.model.live.is_none() {
        note(ui, app);
        return;
    }
    let (Some(b), Some(frame)) = (app.model.battle.as_ref(), app.model.live.as_ref()) else { return };
    let (word, side) = verdict(frame.p);
    let (open_word, open_side) = verdict(b.win.margin);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            if let Some(sec) = frame.sec {
                ui.label(RichText::new(mmss(sec)).strong().size(14.0).color(MUTE));
            }
            ui.label(RichText::new(format!("开局 {} · {open_word}", chance(b.win.margin))).size(13.0).color(side_color(open_side)));
            if let (Some(ours), Some(theirs)) = (frame.score.first().copied().flatten(), frame.score.get(1).copied().flatten()) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("比分 {ours:.0} : {theirs:.0}")).size(13.0).color(MUTE));
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(chance(frame.p)).strong().size(40.0).color(side_color(side)));
            ui.label(RichText::new(word).size(20.0).color(side_color(side)));
        });
        ui.add_space(4.0);
        chart(ui, &app.model.curve, 128.0);
    });

    if let Some(o) = &frame.own {
        ui.add_space(10.0);
        let us = if o.division { "车队" } else { "我" };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{us}得C")).strong().size(15.0).color(INK));
                ui.label(RichText::new(format!("在队 {} · 不在 {} · 目标 {}", chance(Some(o.with)), chance(Some(o.without)), wan(Some(o.target)))).size(13.0).color(MUTE));
            });
            let done = if o.target > 0.0 { (o.dealt / o.target).clamp(0.0, 1.0) } else { 0.0 };
            let text = match o.even.filter(|e| o.target > 0.0 && *e > 0.0) {
                Some(even) => format!("已打 {} · 五五开要 {}（{}%）", wan(Some(o.dealt)), wan(Some(even)), (o.dealt / even * 100.0).round()),
                None => format!("已打 {} · 还差 {}", wan(Some(o.dealt)), wan(Some((o.target - o.dealt).max(0.0)))),
            };
            ui.add(egui::ProgressBar::new(done as f32).desired_width(ui.available_width()).corner_radius(CornerRadius::same(6)).fill(if done >= 1.0 { GOLD } else { US }));
            ui.label(RichText::new(text).size(12.0).color(MUTE));
        });
    }
    if let Some(r) = &frame.risk {
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("2分钟连沉风险").strong().size(14.0).color(INK));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("敌方 {}", pct(Some(r.theirs * 100.0), 0))).size(13.0).color(THEM));
                    ui.label(RichText::new(format!("我方 {}　", pct(Some(r.ours * 100.0), 0))).size(13.0).color(US));
                });
            });
        });
    }

    // 预警
    let alerts: Vec<(&Player, &Alert, (&'static str, String))> = frame.alerts.iter().take(5).filter_map(|a| Some((b.player(a.account)?, a, a.says()?))).collect();
    if !alerts.is_empty() {
        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(RichText::new("预警").strong().size(15.0).color(INK));
            for (p, a, (why, figure)) in alerts {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} · {}", p.short_name(), kind_zh(&p.ship.kind))).size(13.0).color(MUTE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{why} {figure}")).size(13.0).color(if a.ally { US } else { THEM }).strong());
                    });
                });
            }
        });
    }

    // 集火 / 保它; before the battle is on, the enemy's best and worst by their numbers
    ui.add_space(10.0);
    let enemies = top2(&frame.ship_weights, false);
    let allies = top2(&frame.ship_weights, true);
    let gap = 12.0;
    let half = ((ui.available_width() - gap) / 2.0).max(180.0);
    if !enemies.is_empty() || !allies.is_empty() {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(half);
                focus(ui, "集火", "沉了它涨多少", US, &enemies, b);
            });
            ui.add_space(gap);
            ui.vertical(|ui| {
                ui.set_width(half);
                focus(ui, "保它", "它沉了掉多少", THEM, &allies[..allies.len().min(1)], b);
            });
        });
    } else {
        let (threats, soft) = threats_and_soft(b);
        if !threats.is_empty() || !soft.is_empty() {
            let rows = |players: &[&Player]| -> Vec<(String, String, String)> {
                players.iter().map(|p| (p.ship_label(), kind_zh(&p.ship.kind).to_string(), p.key_figure())).collect()
            };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    named_rows(ui, "硬茬", "敌方最强的几个", THEM, &rows(&threats));
                });
                ui.add_space(gap);
                ui.vertical(|ui| {
                    ui.set_width(half);
                    named_rows(ui, "突破口", "敌方最弱的几个", US, &rows(&soft));
                });
            });
        }
    }

    // 数据: the two sides in numbers, and what the matchmaker dealt
    ui.add_space(10.0);
    card(ui, |ui| {
        ui.label(RichText::new("数据").strong().size(15.0).color(INK));
        let mut rows: Vec<(String, String, String)> = Vec::new();
        if let Some(w) = frame.own.as_ref().map(|o| o.without) {
            rows.push(("分房优劣".into(), lean(Some(w)), lean(Some(1.0 - w))));
        }
        rows.push(("队伍均分".into(), int(b.allies.avg_score), int(b.enemies.avg_score)));
        rows.push(("平均胜率".into(), pct(b.allies.avg_win_rate, 1), pct(b.enemies.avg_win_rate, 1)));
        for (kind, ours, theirs) in classes(b) {
            rows.push((format!("{kind}均分"), int(ours), int(theirs)));
        }
        egui::Grid::new("live-data").num_columns(3).spacing([28.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new("").size(12.0));
            ui.label(RichText::new("我方").size(12.0).color(MUTE));
            ui.label(RichText::new("敌方").size(12.0).color(MUTE));
            ui.end_row();
            for (name, ours, theirs) in rows {
                ui.label(RichText::new(name).size(13.0).color(MUTE));
                ui.label(RichText::new(ours).size(13.0).color(INK).strong());
                ui.label(RichText::new(theirs).size(13.0).color(INK).strong());
                ui.end_row();
            }
        });
    });
}

/// One column of 集火/保它 or 硬茬/突破口: a card of its own, so the two columns line up apart.
fn boxed(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    card(ui, add);
}

fn row_header(ui: &mut egui::Ui, title: &str, hint: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong().size(14.0).color(color));
        ui.label(RichText::new(hint).size(12.0).color(MUTE));
    });
}

/// 集火 or 保它: the ship, its kind and what its sinking is worth.
fn focus(ui: &mut egui::Ui, title: &str, hint: &str, color: Color32, rows: &[&ShipWeight], b: &Battle) {
    boxed(ui, |ui| {
        row_header(ui, title, hint, color);
        if rows.is_empty() {
            ui.label(RichText::new("–").size(13.0).color(MUTE));
        }
        for w in rows {
            let (name, kind) = match b.player(w.account) {
                Some(p) => (p.ship_label(), kind_zh(&p.ship.kind).to_string()),
                None => (format!("?{}", w.account), String::new()),
            };
            ui.horizontal(|ui| {
                cell(ui, 112.0, RichText::new(name).strong().size(14.0).color(INK));
                cell(ui, 28.0, RichText::new(kind).size(12.0).color(MUTE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(pp(w.dp, 1)).strong().size(14.0).color(color));
                });
            });
        }
    });
}

/// A column of the pre-battle lists: ship, kind, his one key figure.
fn named_rows(ui: &mut egui::Ui, title: &str, hint: &str, color: Color32, rows: &[(String, String, String)]) {
    boxed(ui, |ui| {
        row_header(ui, title, hint, color);
        for (name, kind, figure) in rows {
            ui.horizontal(|ui| {
                cell(ui, 112.0, RichText::new(name.clone()).strong().size(14.0).color(INK));
                cell(ui, 28.0, RichText::new(kind.clone()).size(12.0).color(MUTE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(figure.clone()).size(13.0).color(MUTE));
                });
            });
        }
    });
}

/// The win-chance curve across the battle so far: the even line dashed at the middle, the latest point marked.
fn chart(ui: &mut egui::Ui, curve: &[(f64, f64)], height: f32) {
    let (resp, painter) = ui.allocate_painter(egui::vec2(ui.available_width(), height), Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, CornerRadius::same(8), GROUND);
    let inner = rect.shrink2(egui::vec2(14.0, 12.0));
    let y_of = |p: f64| inner.bottom() - (p.clamp(0.0, 1.0) as f32) * inner.height();
    // the even line, dashed
    let mut x = inner.left();
    while x < inner.right() {
        let end = (x + 5.0).min(inner.right());
        painter.line_segment([egui::pos2(x, y_of(0.5)), egui::pos2(end, y_of(0.5))], Stroke::new(1.0_f32, MUTE.gamma_multiply(0.35)));
        x += 10.0;
    }
    for (p, text) in [(1.0, "100%"), (0.0, "0%")] {
        painter.text(egui::pos2(inner.left() + 2.0, y_of(p)), if p > 0.5 { Align2::LEFT_TOP } else { Align2::LEFT_BOTTOM }, text, FontId::proportional(10.0), MUTE);
    }
    let points: Vec<(f64, f64)> = curve.iter().copied().filter(|(s, p)| s.is_finite() && p.is_finite()).collect();
    let t_max = points.iter().map(|(s, _)| *s).fold(60.0, f64::max).max(1.0);
    let at = |s: f64, p: f64| egui::pos2(inner.left() + ((s / t_max) as f32) * inner.width(), y_of(p));
    if points.len() >= 2 {
        let line: Vec<egui::Pos2> = points.iter().map(|(s, p)| at(*s, *p)).collect();
        // the area under the line, one quad per segment: any curve fills right, without a mesh to triangulate
        let fill = Color32::from_rgb(0xdd, 0xea, 0xe3);
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            painter.add(egui::Shape::convex_polygon(vec![a, b, egui::pos2(b.x, inner.bottom()), egui::pos2(a.x, inner.bottom())], fill, Stroke::NONE));
        }
        painter.add(egui::Shape::line(line, Stroke::new(2.2_f32, US)));
    }
    if let Some((s, p)) = points.last() {
        let color = if *p >= 0.5 { US } else { THEM };
        let pos = at(*s, *p);
        painter.circle_filled(pos, 4.0, color);
        painter.circle_filled(pos, 2.0, Color32::WHITE);
        painter.text(egui::pos2((pos.x - 8.0).max(inner.left() + 26.0), pos.y - 8.0), Align2::RIGHT_BOTTOM, format!("{:.0}%", p * 100.0), FontId::proportional(13.0), color);
    }
}

// ---------- 历史 ----------

fn history(ui: &mut egui::Ui, app: &mut App) {
    if app.model.history.is_empty() {
        note(ui, app);
        return;
    }
    let selected = app.model.open_past.clone();
    let mut open: Option<String> = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(300.0);
            card(ui, |ui| {
                ui.label(RichText::new("最近的对局").strong().size(15.0).color(INK));
                ui.add_space(2.0);
                egui::ScrollArea::vertical().id_salt("history-list").max_height(560.0).show(ui, |ui| {
                    for p in &app.model.history {
                        let own = p.own().map(|o| o.ship_label()).unwrap_or_default();
                        let (res, color) = match p.result {
                            Some(Outcome::Win) => ("胜", US),
                            Some(Outcome::Loss) => ("负", THEM),
                            Some(Outcome::Draw) => ("平", EVEN),
                            None => ("–", MUTE),
                        };
                        let is_sel = selected.as_deref() == Some(p.id.as_str());
                        let ink = if is_sel { Color32::WHITE } else { INK };
                        let soft = if is_sel { Color32::WHITE } else { MUTE };
                        let row = egui::Frame::new()
                            .fill(if is_sel { US } else { Color32::TRANSPARENT })
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    cell(ui, 18.0, RichText::new(res).size(12.0).color(if is_sel { Color32::WHITE } else { color }).strong());
                                    cell(ui, 96.0, RichText::new(own).size(13.0).color(ink).strong());
                                    cell(ui, 84.0, RichText::new(map_name(&p.battle.map)).size(12.0).color(soft));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(p.battle.date_time.get(11..16).unwrap_or("")).size(12.0).color(soft));
                                    });
                                });
                            });
                        if row.response.interact(Sense::click()).clicked() {
                            open = Some(p.id.clone());
                        }
                    }
                });
            });
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            card(ui, |ui| {
                let Some(p) = app.model.open_past.as_ref().and_then(|id| app.model.history.iter().find(|p| &p.id == id)) else {
                    ui.add_space(18.0);
                    ui.label(RichText::new("← 选一局，看它的阵容和胜率曲线").size(13.0).color(MUTE));
                    ui.add_space(18.0);
                    return;
                };
                let (word, side) = verdict(p.battle.win.margin);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(map_name(&p.battle.map)).strong().size(16.0).color(INK));
                    ui.label(RichText::new(&p.battle.date_time).size(13.0).color(MUTE));
                    ui.label(RichText::new(format!("开局 {word} {}", chance(p.battle.win.margin))).size(13.0).color(side_color(side)));
                    if let Some(d) = p.duration {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("时长 {}", mmss(d))).size(13.0).color(MUTE));
                        });
                    }
                });
                ui.add_space(4.0);
                chart(ui, &app.model.past_curve, 150.0);
                ui.add_space(8.0);
                let mut unused = None;
                ui.columns(2, |cols| {
                    team(&mut cols[0], &p.battle.allies, true, &mut unused);
                    team(&mut cols[1], &p.battle.enemies, false, &mut unused);
                });
            });
        });
    });
    if let Some(id) = open {
        app.open_past(id);
    }
}

// ---------- 设置 ----------

fn settings(ui: &mut egui::Ui, app: &mut App) {
    ui.set_max_width(720.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("主机").strong().size(16.0).color(INK));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (state, color) = if app.connected {
                    (format!("● 已连接 {}", app.server.label()), US)
                } else if app.searching {
                    ("正在寻找…".to_string(), MUTE)
                } else {
                    (format!("○ 未连接 {}", app.server.label()), THEM)
                };
                ui.label(RichText::new(state).size(13.0).color(color));
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new("主机（开游戏的电脑）运行 radar-app.exe serve --lan；同一路由器下的这台电脑会自动找到它，点一下就连上，以后打开自动连。").size(13.0).color(MUTE));
        ui.add_space(8.0);
        search_controls(ui, app);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("或手动填地址").size(12.0).color(MUTE));
            let edit = ui.add(egui::TextEdit::singleline(&mut app.address).desired_width(170.0).hint_text("192.168.1.20:5174"));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("连接").clicked() || enter {
                if let Some(server) = crate::server::Server::parse(&app.address) {
                    app.address = server.label();
                    app.server = server;
                    app.connect();
                }
            }
        });
    });
    ui.add_space(10.0);
    card(ui, |ui| {
        ui.label(RichText::new("怎么用").strong().size(15.0).color(INK));
        ui.add_space(2.0);
        for line in [
            "1. 主机（开游戏、装有 radar-app.exe 的电脑）运行：radar-app.exe serve --lan，它会打印局域网地址。",
            "2. 这台 Mac 打开 radar-mac：自动寻找局域网里的主机并连上；也可以随时点「自动寻找主机」。",
            "3. 主机进随机战或排位，这里就会出现阵容和实况；主机算好一切，这台电脑只负责显示。",
        ] {
            ui.label(RichText::new(line).size(13.0).color(MUTE));
        }
    });
    ui.add_space(10.0);
    card(ui, |ui| {
        ui.label(RichText::new("数据目录").strong().size(15.0).color(INK));
        ui.label(RichText::new(radar_core::data::dir().display().to_string()).size(13.0).color(MUTE));
    });
}

