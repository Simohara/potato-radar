//! 阵容: the two teams side by side, each player on two lines, their scores face to face on the centre line (user,
//! 2026-12-16: the 「中轴」 layout, target/proto/roster-c.html); a click opens that player under his row.
use super::*;
use crate::battle::opening::{self, Opening, Row};
use crate::recent::{level, DMG, PR, WIN};
use super::notebook::{self, NOTE};
use radar_core::notes::{Note, Notes};
use radar_core::p13::Tag;

/// A row's own redraw sections, ours then theirs.
const ROWS: [[&str; 12]; 2] = [
    ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10", "a11"],
    ["e0", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9", "e10", "e11"],
];

/// The eight levels of the stats page as text on white: its yellow, light green and cyan darkened until each reads at
/// 4.5:1 (impeccable, 2026-12-16), the dark green pushed further to stay apart from the green.
const LT: [u32; 8] = [0xcd3333, 0xc25400, 0x8f6b00, 0x2f8000, 0x1d5c00, 0x177a93, 0x793db6, 0x582b80];
/// The damage bands (`BANDS`) as text on white, the same way.
const BT: [u32; 7] = [0xcf3030, 0xc25400, 0x8f6b00, 0x24804a, 0x2368b8, 0x7c42c4, 0x47208c];
/// The damage block's colours: `BANDS`, the green and blue darker for its white text.
const BLOCK: [u32; 7] = [0xcf3030, 0xe7781b, 0xd9a800, 0x24804a, 0x226fc2, 0x8a4ed6, 0x47208c];
/// A pull (points a 50:50 battle moves): where each of its eight colours starts, and the colours, grey in the middle.
const PULL: [f64; 7] = [-8.0, -4.0, -1.5, 1.5, 4.0, 8.0, 12.0];
const PULL_COLORS: [u32; 8] = [0xcd3333, 0xc25400, 0xb08a00, 0x9aa1a8, 0x2f8000, 0x177a93, 0x793db6, 0x582b80];
/// The same as the ground of the front block (A 主次), deeper and brighter since 2026-12-22 (user: "那个背景颜色再深+亮眼一些"),
pub(super) const PULL_GROUND: [u32; 8] = [0xff9998, 0xffb465, 0xf6d549, 0xc9d2dd, 0x9bdb72, 0x65d1e9, 0xce9cf9, 0xa887ff];
/// Dark ink on each band, at least 6:1.
pub(super) const PULL_T: [u32; 8] = [0x67101b, 0x662600, 0x4c3700, 0x303f50, 0x103f08, 0x003e4c, 0x431575, 0x200550];

/// 个人实力's seven bands, a random battle's ground: the pull's without the green,
const GRADE_GROUND: [u32; 7] = [0xff9998, 0xffb465, 0xf6d549, 0xc9d2dd, 0x65d1e9, 0xce9cf9, 0xa887ff];
/// and the text on it.
const GRADE_T: [u32; 7] = [0x67101b, 0x662600, 0x4c3700, 0x303f50, 0x003e4c, 0x431575, 0x200550];

/// 海猴式's division badges, on colours none of which is on the pull scale, so a badge never reads as a pull.
const DIVC: [u32; 3] = [0xd6336c, 0x495057, 0x3b5bdb];
/// The user's own row: a pale green ground and a green line round it.
const ME: Color = Color::hex(0xeef5f1, 1.0);
/// The usual pale grey vanishes on a faded coloured block.
const SUNK_NAME: Color = Color::hex(0x495360, 1.0);
/// The block of a sunk player while the battle runs: a grey white text still reads on.
pub(super) const SUNK: Color = Color::hex(0x6b737b, 1.0);

const ROW: f32 = 46.0;
/// A player who is not key in the 简约 roster: one line.
const SHORT: f32 = 26.0;
/// 场次, 胜率, 场均 / 经验.
const GRID: [f32; 3] = [48.0, 54.0, 54.0];
const GAP: f32 = 3.0;
/// Reserve the same space before and during battle, even for rows beside a division stripe.
const NAME_BLOCK: f32 = 130.0;
const STRIPE: f32 = 4.0;
const DAMAGE: f32 = 62.0;
pub(super) const PULL_W: f32 = 44.0;
const BASE_ROW: f32 = STRIPE + PULL_W + 2.0 + NAME_BLOCK + 6.0 + DAMAGE + 6.0;
const MIN_SLOT: f32 = 38.0;
const ROOMY: f32 = BASE_ROW + 6.0 + 3.0 * MIN_SLOT + 2.0 * GAP;
const TIER_W: f32 = 30.0;
const SOFT: Color = Color::hex(0x3d4650, 1.0);
const LABEL: Color = Color::hex(0x6b747d, 1.0);
const DIVIDER: Color = Color::hex(0xe3e6ea, 1.0);
const SEPARATOR: Color = Color::hex(0xf0f2f4, 1.0);
const TIER: Color = Color::hex(0x8a929b, 1.0);
/// A good score; also the 转生 tag: not a beginner, not a star.
const GOOD: Color = Color::hex(0x2f8000, 1.0);
const BOSS: Color = Color::hex(0x793db6, 1.0);
const LEGEND: Color = Color::hex(PULL_COLORS[7], 1.0);
/// Below this many battles on the ship, its win rate and average damage stay ungraded (the ranked presentation has its own sample rule).
const SHIP_MIN_BATTLES: f64 = 20.0;

fn lt(l: Option<usize>) -> Color {
    l.map_or(SOFT, |l| Color::hex(LT[l], 1.0))
}

/// A score in the colour of its level, of the eight.
pub(super) fn score_color(score: f64) -> Color {
    lt(level(Some(score), &PR))
}

/// A division as the roster draws it: its members (indices into the team), its pull and kind, and its 核心.
struct Division {
    members: Vec<usize>,
    pull: Option<f64>,
    kind: Option<&'static str>,
    core: Option<usize>,
}

fn divisions(m: &Model, players: &[Player], enemy: bool) -> Vec<Division> {
    use radar_core::live::divisions::Kind;
    let Some(f) = &m.frame else { return Vec::new() };
    let seat = |a: i64| players.iter().position(|p| account(p) == Some(a));
    let mut out: Vec<Division> = f
        .divisions
        .iter()
        .filter(|d| d.ally != enemy)
        .map(|d| {
            let mut members: Vec<usize> = d.accounts.iter().filter_map(|&a| seat(a)).collect();
            members.sort_unstable();
            let kind = match d.kind {
                Kind::Boss => "大佬车",
                Kind::Plain => "普通车",
                Kind::Toy => "玩具车",
            };
            Division { members, pull: Some(d.points), kind: Some(kind), core: d.core.and_then(seat) }
        })
        .filter(|d| d.members.len() > 1)
        .collect();
    out.sort_by(|a, b| b.pull.unwrap_or(0.0).total_cmp(&a.pull.unwrap_or(0.0)));
    out
}
fn pull(m: &Model, p: &Player) -> Option<f64> {
    let account = account(p)?;
    m.frame.as_ref()?.pulls.iter().find(|x| x.account == account).map(|x| x.points)
}

/// 阵容: both teams, ours on the left (or stacked Allies above Enemies when `is_compact`). Returns the bottom.
pub(super) fn roster(pen: &mut Pen, m: &Model, b: &Battle, notes: Option<&Notes>, v: &View, top: f32) -> f32 {
    // Keep the centre figures together. Only the roster stacks when two short rows no
    // longer fit beside the sidebar. The rest of the window still uses is_compact.
    let available = pen.pane.1 - pen.pane.0;
    let allies_only = b.allies_only();
    let stacked = allies_only || is_compact(v.size) || available < 2.0 * BASE_ROW + 16.0;
    let budget = if stacked { available - 8.0 } else { (available - 16.0) / 2.0 };
    let roomy = budget >= ROOMY;
    let full = BASE_ROW + 6.0 + GRID.iter().sum::<f32>() + 2.0 * GAP;
    // Once the normal centre gap and the two 6-pixel margins fit, share all extra
    // width between the three stat columns. A stacked team keeps its compact layout.
    let extra = if allies_only && roomy { (budget - full).max(0.0) } else if stacked { 0.0 } else { ((available - 32.0) / 2.0 - full).max(0.0) };
    // Keep the usual 20px centre gap until the three stat columns reach their minimum.
    let fitted = if !roomy { BASE_ROW } else if stacked { budget.min(full) } else { ((available - 28.0) / 2.0).clamp(ROOMY, full) };
    let half = fitted + extra;
    let fraction = ((fitted - ROOMY) / (full - ROOMY)).max(0.0);
    let slots = GRID.map(|w| MIN_SLOT + (w - MIN_SLOT) * fraction + extra / 3.0);
    let gap = (available - 2.0 * half - 8.0).clamp(8.0, 20.0);
    let centre = (pen.pane.0 + pen.pane.1) / 2.0;
    let left = centre - if stacked { half / 2.0 } else { half + gap / 2.0 };
    let right = centre + gap / 2.0;
    // The first running frame can precede the damage records. Keep the six optional figures on their own schedule.
    let past_started = m.past.is_some_and(|(r, d)| r.is_some() || d.is_some()) || (m.past.is_some() && (!m.playing || m.playing_started));
    let live = m.ended || past_started || match &m.frame {
        Some(f) if f.sec.is_some() || f.stage == Some(0) => true,
        Some(f) if matches!(f.stage, Some(1 | 2)) => false,
        _ => !m.did.is_empty(),
    };
    let has_did = !m.did.is_empty();
    let figs = v.prefs.shown(has_did);
    let ranked = b.mode == "ranked";
    let card = pen.card(top);
    let mut y = top + 10.0;
    if stacked {
        let col_w = half;
        for (idx, (enemy, team)) in [(false, &b.allies), (true, &b.enemies)].into_iter().enumerate() {
            if enemy && allies_only {
                break;
            }
            if idx > 0 {
                y += 12.0;
                pen.fill(left, y, col_w, 1.0, 0.0, DIVIDER);
                y += 10.0;
            }
            let c = Column { x: left, w: col_w, enemy, mirror: false, roomy, slots, live, has_did, ranked };
            head(pen, team, c, figs, y);
            y += if roomy { 28.0 + 32.0 } else { 28.0 };
            pen.fill(left, y, col_w, 1.0, 0.0, Color::hex(0xd9dde1, 1.0));
            y += 1.0;
            y = column(pen, m, b, v, notes, &team.players, &divisions(m, &team.players, enemy), c, y);
        }
        let bottom = y + 10.0;
        pen.grow(card, bottom - top);
        return bottom;
    }
    for (enemy, team) in [(false, &b.allies), (true, &b.enemies)] {
        head(pen, team, Column { x: if enemy { right } else { left }, w: half, enemy, mirror: enemy, roomy, slots, live, has_did, ranked }, figs, y);
    }
    y += if roomy { 28.0 + 32.0 } else { 28.0 };
    for x in [left, right] {
        pen.fill(x, y, half, 1.0, 0.0, Color::hex(0xd9dde1, 1.0));
    }
    y += 1.0;
    let mut bottom = y;
    for (enemy, team) in [(false, &b.allies), (true, &b.enemies)] {
        let x = if enemy { right } else { left };
        let c = Column { x, w: half, enemy, mirror: enemy, roomy, slots, live, has_did, ranked };
        bottom = bottom.max(column(pen, m, b, v, notes, &team.players, &divisions(m, &team.players, enemy), c, y));
    }
    // the centre line between the teams, under the heads
    pen.fill(centre, y, 1.0, bottom - y, 0.0, LINE);
    bottom += 10.0;
    pen.grow(card, bottom - top);
    bottom
}

/// Where a team's half is, and how it is drawn.
#[derive(Clone, Copy)]
struct Column {
    x: f32,
    w: f32,
    enemy: bool,
    mirror: bool,
    roomy: bool,
    slots: [f32; 3],
    live: bool,
    has_did: bool,
    /// A ranked battle: the six figures are this ship's ranked-and-solo blend over the best league's (`fetch::ranked`).
    ranked: bool,
}
impl Column {
    /// The centre figure's width.
    fn middle(self) -> f32 {
        // the damage block's width: wider, and at 1060 a mark like 团队短板 has no room left after a cut name
        if self.live { DAMAGE } else { 50.0 }
    }
    /// From the half's outer edge (the ship's name) inwards.
    fn place(self, d: f32) -> f32 {
        if self.mirror { self.x + self.w - d } else { self.x + d }
    }
    fn outer(self) -> Align {
        if self.mirror { Align::Right } else { Align::Left }
    }
    /// The left edge of the six figures.
    fn grid(self) -> f32 {
        let w = self.grid_width();
        if self.mirror { self.x + 6.0 + self.middle() + 6.0 } else { self.x + self.w - 6.0 - self.middle() - 6.0 - w }
    }
    /// Where column `k`'s text ends. Mirrored too, so that the third column is next to the centre figure on both sides
    /// (issue 15); the text ends at the right on both, for the decimals to line up.
    fn ends(self, k: usize) -> f32 {
        let before = if self.mirror { &self.slots[k + 1..] } else { &self.slots[..k] };
        self.grid() + before.iter().map(|w| w + GAP).sum::<f32>() + self.text_room(k) - 5.0
    }
    // Centre each right-aligned column of numbers in the space it gains.
    fn text_room(self, k: usize) -> f32 {
        self.slots[k] - (self.slots[k] - GRID[k]).max(0.0) / 2.0
    }
    fn stat_growth(self) -> f32 {
        ((self.slots[0] - GRID[0]) / 24.0).clamp(0.0, 2.0)
    }
    fn grid_width(self) -> f32 {
        self.slots.iter().sum::<f32>() + 2.0 * GAP
    }
}

/// The team's name and averages, and the column heads over the figures.
fn head(pen: &mut Pen, team: &Team, c: Column, figs: [Option<Fig>; Fig::MOST], y: f32) {
    let Column { x, w, enemy, mirror, roomy, live, .. } = c;
    let line = y + base(28.0, 16.0);
    let (name, color) = if enemy { ("敌方", THEM) } else { ("我方", US) };
    let named = pen.width(name, (16.0, 600, color));
    pen.text(name, c.place(6.0), line, c.outer(), (16.0, 600, color));
    // the averages read left to right on both sides: put together first, then placed
    // text, ink, the gap after it
    let parts = [
        ("均分".to_string(), (13.0, 400, MUTE), 4.0),
        (int(team.avg_score), (14.0, 600, lt(level(team.avg_score, &PR))), 14.0),
        ("账号胜率".to_string(), (13.0, 400, MUTE), 4.0),
        (pct(team.avg_win_rate, 1), (14.0, 600, lt(level(team.avg_win_rate, &WIN))), 0.0),
    ];
    let span = |pen: &Pen, parts: &[(String, (f32, u16, Color), f32)]| parts.iter().map(|(t, ink, gap)| pen.width(t, *ink) + gap).sum::<f32>();
    // a narrow half drops the win rate, then the score too
    let room = w - 6.0 - named - 10.0 - 6.0;
    let fits = (0..=2).rev().map(|n| n * 2).find(|&n| span(pen, &parts[..n]) <= room).unwrap_or(0);
    let parts = &parts[..fits];
    let total = span(pen, parts) - parts.last().map_or(0.0, |p| p.2);
    let mut at = if mirror { c.place(6.0 + named + 10.0) - total } else { c.place(6.0 + named + 10.0) };
    for (t, ink, gap) in parts {
        pen.text(t, at, line, Align::Left, *ink);
        at += pen.width(t, *ink) + gap;
    }
    if !roomy {
        return;
    }
    let size = 12.0 + c.stat_growth() / 2.0;
    let (top, small) = (y + 28.0 + 2.0, |color| (size, 500, color));
    let (one, two) = (top + base(15.0, size), top + 15.0 + base(15.0, size));
    let mid = (one + two) / 2.0;
    pen.text("胜率", c.place(PULL_W / 2.0), one, Align::Center, small(MUTE));
    pen.text("贡献", c.place(PULL_W / 2.0), two, Align::Center, small(MUTE));
    let g = c.grid();
    let right = |k: usize| c.ends(k);
    if c.ranked {
        // 本船 over 联赛 beside the figures, then 场次 | 胜率 | 场均 over 裸经验
        let lab = if mirror { g + c.grid_width() + 6.0 } else { g - 6.0 };
        let lab_align = if mirror { Align::Left } else { Align::Right };
        pen.text("本船", lab, one, lab_align, (12.0, 600, INK));
        pen.text("联赛", lab, two, lab_align, small(LABEL));
        let w = pen.width("本船", (12.0, 600, INK)).max(pen.width("联赛", small(LABEL)));
        pen.tip(Rect::new(if mirror { lab } else { lab - w }, top, w, 30.0), "ranked_head");
        pen.text("场次", right(0), mid, Align::Right, small(MUTE));
        pen.text("胜率", right(1), mid, Align::Right, small(MUTE));
        pen.text("场均", right(2), one, Align::Right, small(MUTE));
        pen.text("裸经验", right(2), two, Align::Right, small(MUTE));
    } else {
        // the picked figures' names: three over line one, two over line two, a column with one name has it centred
        for k in 0..3 {
            match (figs[k], figs.get(k + 3).copied().flatten()) {
                (Some(a), Some(b)) => {
                    pen.text(a.name(), right(k), one, Align::Right, small(MUTE));
                    pen.text(b.name(), right(k), two, Align::Right, (size - 1.0, 500, LABEL));
                }
                (Some(a), None) => pen.text(a.name(), right(k), mid, Align::Right, small(MUTE)),
                (None, Some(b)) => pen.text(b.name(), right(k), two, Align::Right, (11.0, 500, LABEL)),
                (None, None) => {}
            }
        }
    }
    let centre = if mirror { x + 6.0 + c.middle() / 2.0 } else { x + w - 6.0 - c.middle() / 2.0 };
    pen.text(if live { "本局" } else { "评分" }, centre, mid, Align::Center, small(MUTE));
}

/// One team: its divisions first, together (user, 2026-12-16: "组队的放在一起，一起染色"), then the solo players
/// by class; or, apart, everyone by class. Returns the bottom.
#[allow(clippy::too_many_arguments)]
fn column(pen: &mut Pen, m: &Model, b: &Battle, v: &View, notes: Option<&Notes>, players: &[Player], divs: &[Division], c: Column, top: f32) -> f32 {
    let mut y = top;
    let opening = if c.enemy && m.random() { Opening::current(m, b) } else { None };
    // apart: divisions where their classes put them, each marked by a numbered chip (`Prefs::together`)
    let apart = !v.prefs.together();
    let row = |pen: &mut Pen, i: usize, x: f32, w: f32, y: f32, core: bool| {
        pen.section(ROWS[usize::from(c.enemy)][i.min(11)]);
        let at = Column { x, w, ..c };
        // apart: a division's members where their classes put them, a chip numbered as the division is listed
        let chip = divs.iter().enumerate().find(|(_, d)| apart && d.members.contains(&i)).map(|(k, d)| (k + 1, pull_color(d), d.kind));
        let row = opening.as_ref().and_then(|o| o.row(&players[i]));
        let mut y = seat(pen, m, v, note_of(notes, &players[i]), &players[i], i, at, core, chip, row.as_ref(), y);
        if v.open == Some((c.enemy, i)) {
            let start_y = y + 2.0;
            let t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.roster_open, anim::DRAWER_OPEN_D);
            let a = anim::ease_at(&anim::PAGE_FADE, v.fx.roster_open, anim::PAGE_FADE_D);
            if t >= 0.999 && a >= 0.999 {
                y = detail(pen, m, b, &players[i], row.as_ref(), v, notes, x, w, start_y) + 6.0;
            } else {
                let first_item = pen.items.len();
                let first_hit = pen.hits.len();
                let first_tip = pen.tips.len();
                let full_bottom = detail(pen, m, b, &players[i], row.as_ref(), v, notes, x, w, start_y);
                let clip_h = ((full_bottom - start_y) * t).max(0.0);
                let area = Rect::new(x, start_y, w, clip_h);
                for h in &mut pen.hits[first_hit..] {
                    h.0 = parts::within(h.0, area);
                }
                for t in &mut pen.tips[first_tip..] {
                    t.0 = parts::within(t.0, area);
                }
                let id = pen.id;
                pen.items.splice(first_item..first_item, [
                    Item { id, kind: Kind::PushClip { rect: area, radius: 0.0 } },
                    Item { id, kind: Kind::PushGroup { dx: 0.0, dy: 6.0 * (1.0 - t), scale: 1.0, origin: (0.0, 0.0), opacity: a } },
                ]);
                pen.item(Kind::PopGroup);
                pen.item(Kind::PopClip);
                pen.next();
                y = start_y + clip_h + 6.0;
            }
        }
        y
    };
    // no line naming the divisions either (user, 2026-12-17: "车队也不用，大家看得懂")
    if !apart {
        for d in divs {
            y = division(pen, d, c, y, |pen, i, x, w, y| row(pen, i, x, w, y, d.core == Some(i)));
        }
    }
    // still in class order, but no line naming each class (user, 2026-12-17: "战列巡洋的分界线不要")
    for i in (0..players.len()).filter(|i| apart || !divs.iter().any(|d| d.members.contains(i))) {
        if y > top {
            pen.fill(c.x, y, c.w, 1.0, 0.0, SEPARATOR);
        }
        // Align the outer cells with those beside the division stripe.
        let inset = if !apart && !divs.is_empty() { STRIPE } else { 0.0 };
        y = row(pen, i, if c.mirror { c.x } else { c.x + inset }, c.w - inset, y, apart && divs.iter().any(|d| d.core == Some(i)));
    }
    y
}

/// A division's colour: its pull per head, so that it reads on the players' scale (three plain players add up to a
/// purple whole otherwise).
fn pull_color(d: &Division) -> Color {
    let head = d.pull.map(|p| p / d.members.len() as f64);
    Color::hex(level(head, &PULL).map_or(PULL_COLORS[3], |l| PULL_COLORS[l]), 1.0)
}

/// A division: a line naming it, its members, and a bar down its outer side in the colour of its pull.
fn division(pen: &mut Pen, d: &Division, c: Column, top: f32, mut row: impl FnMut(&mut Pen, usize, f32, f32, f32) -> f32) -> f32 {
    let color = pull_color(d);
    let line = top + 2.0 + base(16.0, 12.0);
    let kind = format!("{}人{}", d.members.len(), d.kind.unwrap_or("车队"));
    let ink = (12.0, 700, color);
    pen.text(&kind, c.place(12.0), line, c.outer(), ink);
    if let Some(p) = d.pull {
        let figure = format!("分量 {p:+.1}");
        pen.text(&figure, c.place(12.0 + pen.width(&kind, ink) + 8.0), line, c.outer(), (12.0, 600, MUTE));
    }
    pen.tip(Rect::new(c.x, top, c.w, 18.0), "division");
    let mut y = top + 18.0;
    let (x, w) = (if c.mirror { c.x } else { c.x + STRIPE }, c.w - STRIPE);
    for (k, &i) in d.members.iter().enumerate() {
        if k > 0 {
            pen.fill(x, y, w, 1.0, 0.0, SEPARATOR);
        }
        y = row(pen, i, x, w, y);
    }
    pen.fill(if c.mirror { c.x + c.w - STRIPE } else { c.x }, top, STRIPE, y - top, 2.0, color);
    y + 4.0
}

/// How a figure is coloured: by its level of the eight, red and bold for too few battles on the ship, or plain.
enum Hue {
    Level(Option<usize>),
    Few,
    Plain,
    /// This battle's showing (`BANDS`).
    Band(Option<u8>),
    /// A pull's band (`PULL`).
    Pull(usize),
}

/// One picked figure of a player, as the opened player colours it (`tone`); None: a dash. The account's figures need
/// a public profile, the battle's (伤害, 局经验 …) a running battle.
fn figure(m: &Model, p: &Player, f: Fig) -> Option<(String, Hue)> {
    let (o, s) = (p.overall.as_ref(), p.ship_stats.as_ref());
    let ship = s.filter(|s| if m.random() && !p.is_bot() { opening::ship_games(p).is_some_and(|b| b > 0.) } else { s.battles > 0. });
    let history = |games, level| if !m.random() || opening::grade_history(p, games) { Hue::Level(level) } else { Hue::Plain };
    let d = did(m, p);
    let band = |d: &PlayerNow| Hue::Band(d.band);
    Some(match f {
        Fig::ShipBattles => {
            o?;
            let n = if m.random() && !p.is_bot() { opening::ship_games(p)? } else { s.map_or(0.0, |s| s.battles) };
            (int(Some(n)), if !m.random() && n < SHIP_MIN_BATTLES { Hue::Few } else { Hue::Plain })
        }
        Fig::ShipSameDiv => {
            // No frame means we don't yet know this battle's division. Never substitute a different group.
            let frame = m.frame.as_ref()?;
            if !random(m) || opening::account_games(p).is_none() || m.past.is_some() && frame.divisions.is_empty() {
                return None;
            }
            let id = account(p).filter(|id| *id > 0)?;
            let modes = p.ship_modes.as_ref()?;
            let c = match frame.divisions.iter().find(|d| d.accounts.contains(&id)).map(|d| d.accounts.len()) {
                None if frame.pulls.iter().any(|pull| pull.account == id) => &modes.solo,
                Some(2) => &modes.div2,
                Some(3) => &modes.div3,
                _ => return None,
            };
            let wr = c.win_rate()?;
            let hue = if opening::grade_history(p, Some(c.battles)) { Hue::Level(level(Some(wr), &WIN)) } else { Hue::Plain };
            (pct(Some(wr), 1), hue)
        }
        Fig::ShipWin => {
            let s = ship?;
            if m.random() { s.win_rate.filter(|w| (0.0..=100.0).contains(w))?; }
            let hue = if s.battles < SHIP_MIN_BATTLES { Hue::Plain } else { Hue::Level(level(s.win_rate, &WIN)) };
            (pct(s.win_rate, 1), hue)
        }
        Fig::ShipDamage => {
            let s = ship?;
            if m.random() { s.avg_damage.filter(|d| d.is_finite() && *d >= 0.0)?; }
            let hue = if s.battles < SHIP_MIN_BATTLES { Hue::Plain } else { Hue::Level(level(s.raw_ratio(), &DMG)) };
            (wan(s.avg_damage), hue)
        }
        Fig::Battles => (int(Some(o?.battles)), Hue::Plain),
        Fig::Win => (pct(Some(o?.win_rate), 1), history(opening::account_games(p), level(Some(o?.win_rate), &WIN))),
        Fig::Xp => (int(Some(o?.avg_xp?)), Hue::Plain),
        Fig::Pr => (int(Some(o?.pr?)), history(opening::account_games(p), level(o?.pr, &PR))),
        Fig::Solo => (pct(Some(o?.solo_win_rate?), 1), history(Some(o?.solo_battles), level(o?.solo_win_rate, &WIN))),
        Fig::SameDiv => {
            let o = o?;
            let (battles, wr) = match div_size(m, p) {
                2 => (o.div2_battles.unwrap_or(0.0), o.div2_win_rate),
                n if n >= 3 => (o.div3_battles.unwrap_or(0.0), o.div3_win_rate),
                _ => (o.solo_battles, o.solo_win_rate),
            };
            let wr = wr.filter(|_| battles > 0.0)?;
            let hue = if battles < SHIP_MIN_BATTLES { Hue::Plain } else { history(Some(battles), level(Some(wr), &WIN)) };
            (pct(Some(wr), 1), hue)
        }
        Fig::Karma => (p.karma?.to_string(), Hue::Plain),
        Fig::Score => {
            let score = p.score.filter(|_| o.is_some() && !p.flags.afk_bot)?;
            (int(Some(score)), history(opening::account_games(p), level(Some(score), &PR)))
        }
        Fig::Pull => {
            let x = pull(m, p)?;
            (format!("{x:+.1}"), Hue::Pull(level(Some(x), &PULL).unwrap_or(3)))
        }
        Fig::Dealt => {
            let d = d?;
            match m.dealt(p, d) {
                at @ (Dealt::Exact(_) | Dealt::Floor(_)) => (dealt(at), band(d)),
                at => (block_wan(at), Hue::Plain),
            }
        }
        Fig::LiveXp => (int(d?.xp), Hue::Plain),
        Fig::Spot => (wan(d?.spot), Hue::Plain),
        Fig::Ratio => (pct(Some(d?.ratio? * 100.0), 0), band(d?)),
        Fig::Hp => match weight(m, p)? {
            Some(w) if w.seen => (pct(Some(w.hp * 100.0), 0), Hue::Plain),
            Some(_) => ("未点亮".into(), Hue::Plain),
            None => ("已沉".into(), Hue::Plain),
        },
    })
}

/// The player's live weight: None while nobody has one, Some(None) when he lost his, which means sunk.
fn weight<'a>(m: &'a Model, p: &Player) -> Option<Option<&'a ShipWeight>> {
    let f = m.frame.as_ref().filter(|f| !m.ended && !f.ship_weights.is_empty())?;
    let account = account(p)?;
    Some(f.ship_weights.iter().find(|w| w.account == account))
}
pub(super) fn did<'a>(m: &'a Model, p: &Player) -> Option<&'a PlayerNow> {
    let account = account(p)?;
    m.did.iter().find(|x| x.account == account)
}
fn account(p: &Player) -> Option<i64> {
    p.account_id.as_ref()?.parse().ok()
}
/// A player's damage in figures: an estimate with ≈ before it, what was only seen with + after it (the client does not
/// see every hit), nothing known "—" (user, 2026-12-23: "实值优先，估计加 ≈，未知显示 —，确认的 0 正常显示").
fn dealt(at: Dealt) -> String {
    match at {
        Dealt::Exact(v) => wan(Some(v)),
        Dealt::Live(v) | Dealt::After(v) => format!("≈{}", wan(Some(v))),
        Dealt::Floor(v) => wan(Some(v)) + "+",
        Dealt::Unknown => "—".into(),
    }
}

/// The same on the roster's damage block: 9.9w+ in Chinese (user, 2026-12-17: "xx万显示成xxxw+"); non-Chinese uses 99k+.
pub(super) fn block_wan(at: Dealt) -> String {
    match crate::lang::now() {
        Lang::En | Lang::Ja => dealt(at),
        Lang::Zh | Lang::Tw => dealt(at).replace(['万', '萬'], "w"),
    }
}

/// The damage on the colour of its band (`BANDS`; 7 = the rainbow). `faint` = much of his side's damage cannot be
/// seen from here, so the colour is only a guess: a tint, with the number in the colour.
/// White text reads on it: the green and blue darkened, orange and yellow keep ink (impeccable, 2026-12-17).
pub(super) fn pill(pen: &mut Pen, text: &str, band: u8, faint: bool, at: Rect, line: f32) {
    let middle = at.x + at.w / 2.0;
    let Some(&hex) = BLOCK.get(band as usize) else {
        pen.item(Kind::PushClip { rect: at, radius: 4.0 });
        pen.item(Kind::Image { image: Picture::Rainbow, rect: at, opacity: if faint { 0.3 } else { 1.0 } });
        pen.item(Kind::PopClip);
        if !faint {
            pen.text(text, middle + 1.0, line + 1.0, Align::Center, (15.0, 600, Color { a: 0.7, ..INK })); // the kit has no outline
        }
        return pen.text(text, middle, line, Align::Center, (15.0, 600, if faint { INK } else { WHITE }));
    };
    let color = Color::hex(hex, 1.0);
    pen.fill(at.x, at.y, at.w, at.h, 4.0, if faint { Color { a: 0.16, ..color } } else { color });
    let ink = match band {
        _ if faint => color,
        1 | 2 => INK,
        _ => WHITE,
    };
    pen.text(text, middle, line, Align::Center, (15.0, 600, ink));
}

/// Whether the damage block of a `dead` player is `SUNK`: only while the battle runs, once it is over the block goes by
/// his showing again (user, 2026-12-23: "直接恢复颜色"). The history has the battle being played too: not over yet.
pub(super) fn greyed(m: &Model, dead: bool) -> bool {
    dead && !m.ended && (m.past.is_none() || m.playing)
}

/// The league's metal: gold, silver, bronze.
fn league_color(league: u8) -> Color {
    Color::hex(
        match league {
            1 => 0xb8860b,
            2 => 0x7d8a96,
            _ => 0xa0623a,
        },
        1.0,
    )
}

fn roman(tier: u8) -> &'static str {
    ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "★"].get(usize::from(tier)).copied().unwrap_or("")
}

/// Sails alone in this battle, as far as the frame's divisions tell; not known before the stream's roster.
fn alone(m: &Model, p: &Player) -> bool {
    let (Some(f), Some(_)) = (&m.frame, account(p)) else { return false };
    !(m.past.is_some() && f.divisions.is_empty()) && div_size(m, p) == 1
}

/// Division size in this battle (1, 2, or 3); defaults to 1 before the stream's roster arrives.
fn div_size(m: &Model, p: &Player) -> usize {
    let (Some(f), Some(a)) = (&m.frame, account(p)) else { return 1 };
    f.divisions.iter().find(|d| d.accounts.contains(&a)).map_or(1, |d| d.accounts.len())
}

fn rated_pull(m: &Model, p: &Player) -> Option<f64> {
    let f = &p.flags;
    // Hidden/unavailable/not-found players still get a small non-zero PlayerPull in `frame.pulls`,
    // so pull-based strength tags require a loaded profile, ready status, not afk_bot, and not self.
    let rated = p.overall.is_some() && p.status == "ready" && !f.afk_bot && !p.is_self;
    pull(m, p).filter(|_| rated).map(|v| (v * 10.0).round() / 10.0)
}

/// A random battle grades each player by 个人实力 (P20, P13 on older logs); the other modes, on which that was never
/// checked, stay by the pull.
pub(super) fn random(m: &Model) -> bool {
    m.random()
}

/// The front block's ground, ink and optional strength tooltip, always from the same card.
fn ground(m: &Model, p: &Player) -> Option<(u32, u32, Option<f64>)> {
    if random(m) {
        if !opening::grade_history(p, opening::account_games(p)) { return None; }
        let (band, display) = match p.p20 {
            Some(card) => (card.band, card.display as f64),
            None => opening::display_card(p).map(|card| (card.band, card.on_pr()))?,
        };
        let band = band.min(6);
        return Some((GRADE_GROUND[band], GRADE_T[band], Some(display)));
    }
    let l = level(Some(pull(m, p)?), &PULL).unwrap_or(3);
    Some((PULL_GROUND[l], PULL_T[l], None))
}

/// The strength mark of 个人实力; never on the user himself (2026-12-17, "不给自己标").
fn graded(p: &Player) -> Option<Tag> {
    opening::display_card(p).filter(|_| opening::ordinary_tags_allowed(p))?.tag
}

#[derive(Clone, Copy, PartialEq)]
enum Boss { Ordinary, Legend, Super }

fn boss(m: &Model, p: &Player) -> Option<Boss> {
    if p.status == "hidden" { return None; }
    if p.flags.super_boss { return Some(Boss::Super); }
    if !random(m) {
        let points = rated_pull(m, p)?;
        return if points >= PULL[6] { Some(Boss::Legend) } else { (points >= PULL[5]).then_some(Boss::Ordinary) };
    }
    // P13 stored 神佬 as a tag. Only old logs use it, when enough account history is available.
    if p.p20.is_none() && graded(p) == Some(Tag::Boss) { return Some(Boss::Legend); }
    if !opening::ordinary_tags_allowed(p) {
        return None;
    }
    match p.p20 {
        Some(c) if c.band == 6 => Some(Boss::Legend),
        Some(c) if c.band == 5 => Some(Boss::Ordinary),
        None if p.p13.is_some_and(|c| c.band == 5) => Some(Boss::Ordinary),
        _ => None,
    }
}

/// Whether `p` qualifies for 大佬 / 神佬 / 超级大佬, matching the roster's tags.
#[cfg(test)]
pub(super) fn is_boss(m: &Model, p: &Player) -> bool {
    boss(m, p).is_some()
}

/// Whether `p` is a 团队短板: in a random battle the red band. The core marks the orange one above it too, which goes
/// unsaid (user, 2026-12-24: "历史表现偏低不要显示了").
pub(super) fn is_weak(m: &Model, p: &Player) -> bool {
    if random(m) {
        return match p.p20 {
            Some(card) => opening::ordinary_tags_allowed(p) && card.band == 0,
            None => graded(p) == Some(Tag::LowHistory) && p.p13.is_some_and(|c| c.band == 0),
        };
    }
    !p.flags.novice && rated_pull(m, p).is_some_and(|x| x < PULL[0])
}

/// The marks after a ship's name (AGENTS.md 「标记」): text, colour, tip. `core` = his division's 核心; `alone` = he
/// is known to sail alone, the one time a 车队组件 is marked (user, 2026-12-17: "在单野出现时标记为车队组件").
fn tags(m: &Model, p: &Player, core: bool, alone: bool) -> Vec<(&'static str, Color, &'static str)> {
    if p.status == "hidden" { return Vec::new(); }
    let f = &p.flags;
    let random = random(m);
    let boss = boss(m, p);
    [
        (core, "核心", EVEN, "tag_core"),
        (boss == Some(Boss::Super), "超级大佬", BOSS, "tag_super_boss"),
        (boss == Some(Boss::Legend), "神佬", LEGEND, if random { "tag_p13_legend" } else { "tag_legend" }),
        (boss == Some(Boss::Ordinary), "大佬", BOSS, if random { "tag_p13_boss" } else { "tag_boss" }),
        (f.reroll, "转生", GOOD, "tag_reroll"),
        (random && opening::small_sample(p) && !p.is_self, "样本少", WARN, "tag_sample"),
        (f.novice && !(random && opening::small_sample(p)), "新手", WARN, "tag_novice"),
        (f.low_tier_monster, "低级炸鱼怪", WARN, "tag_monster"),
        (f.afk_bot, "脚本", WARN, "tag_script"),
        (is_weak(m, p), "团队短板", WARN, if random { "tag_p13_worst" } else { "tag_worse" }),
        (f.division_carried && alone, "车队组件", THEM, "tag_carried"),
    ]
    .into_iter()
    .filter(|t| t.0)
    .map(|(_, text, color, tip)| (text, color, tip))
    .collect()
}

#[cfg(test)]
pub(super) fn tags_in(m: &Model, p: &Player) -> Vec<&'static str> {
    tags(m, p, false, alone(m, p)).into_iter().map(|t| t.0).collect()
}

/// Who keeps both lines in the 自定义 roster: the user, anyone with a mark after his ship, anyone whose pull is ±4 and
/// more, anyone the user has noted (玩家备注).
fn key(m: &Model, p: &Player, core: bool, noted: bool) -> bool {
    p.is_self || noted || !tags(m, p, core, alone(m, p)).is_empty() || pull(m, p).is_some_and(|x| x.abs() >= PULL[1].abs())
}

/// One player on two lines: tier, ship and marks over his name; the picked figures; the centre figure. The enemy's half
/// is mirrored, the figures' columns too (`Column::ends`). In the 自定义 roster a player who is not `key` gets one line: tier, ship, name and
/// the centre figure. `chip`: divisions apart, his division's number, colour and kind. Returns the bottom.
#[allow(clippy::too_many_arguments)]
fn seat(pen: &mut Pen, m: &Model, v: &View, note: Option<(&Note, Option<&str>)>, p: &Player, i: usize, c: Column, core: bool, chip: Option<(usize, Color, Option<&'static str>)>, row: Option<&Row>, top: f32) -> f32 {
    let did = did(m, p);
    let dead = matches!(weight(m, p), Some(None)) || did.is_some_and(|d| d.sunk.is_some());
    let or_dead = |color| if dead { DEAD } else { color };
    let selected = row.and_then(Row::group);
    let mut labels = Vec::new();
    if let Some(group) = selected {
        labels.push(crate::lang::t(group).into_owned());
    }
    if let Some(reason) = row.and_then(Row::label) {
        labels.push(crate::lang::t(&reason).into_owned());
    }
    // Never restore a column the user removed. If only width hid it, keep the hint
    // on the nameplate. Move it to the average itself when the drawer opens.
    let damage_col = v.prefs.shown(c.has_did).iter().position(|&f| f == Some(Fig::ShipDamage));
    let hint = damage_col.and(row).and_then(Row::damage_hint);
    let short = selected.is_none() && hint.is_none() && !v.prefs.ape && !key(m, p, core, note.is_some());
    let hint = hint.filter(|_| v.open != Some((c.enemy, i)));
    if !c.roomy && let Some(text) = hint {
        labels.push(crate::lang::t(text).into_owned());
    }
    let reason = labels.join(" ");
    // Fit the reason below the name in the normal 46 px row. Overflow stays clear of the contribution.
    let ink_hint = (11.0, 600, or_dead(LABEL));
    let compact_reason = !reason.is_empty() && pen.wide(&reason, ink_hint) <= NAME_BLOCK - 10.;
    let reason_lines = if compact_reason || reason.is_empty() { Vec::new() } else {
        wrap(&reason, c.w - PULL_W - 16.0, &|l| pen.wide(l, ink_hint))
    };
    let extra = 16.0 * reason_lines.len() as f32;
    let h = if short { SHORT } else { ROW + extra };
    let cell = Rect::new(c.x, top, c.w, h);
    // Under the tier in a two-line row. A single-line row has no stats grid, so use the space after the name.
    let reach = 2.0 + NAME_BLOCK;
    let copy = Hit::CopyStats(c.enemy, i);
    let over_copy = v.hover == Some(copy);
    let copy_at = if short { (c.w - PULL_W - c.middle() - 24.0).min(reach + 16.0) } else { 6.0 + TIER_W / 2.0 };
    let (copy_y, copy_h) = if short { (3.0, 20.0) } else if compact_reason { (16.0, 15.0) } else { (23.0, 20.0) };
    let button = Rect::new(c.place(PULL_W + copy_at) - 13.0, top + copy_y, 26.0, copy_h);
    if over_copy || v.hover == Some(Hit::Player(c.enemy, i)) || v.open == Some((c.enemy, i)) {
        pen.fill(cell.x, cell.y, cell.w, cell.h, 5.0, HOVER);
    } else if p.is_self {
        pen.fill(cell.x, cell.y, cell.w, cell.h, 6.0, ME);
        pen.item(Kind::Border { rect: cell, radius: 6.0, color: Color { a: 0.45, ..US }, width: 1.5 });
    }
    // Hit testing takes the first match. A copy must never open the player drawer.
    pen.hit(button, copy);
    pen.hit(cell, Hit::Player(c.enemy, i));
    let account_first = !c.ranked && v.prefs.shown(c.has_did) == FIGS;
    pen.tip(cell, if account_first { "roster_account" } else { "roster" });
    // the one tracked in 胜率解读
    if v.pin.is_some() && account(p).is_some_and(|a| why::seat_of(m, a) == v.pin) {
        why::ring(pen, cell);
    }
    let y = top + if short { 3.0 } else { 5.0 };
    let (one, two) = (y + base(20.0, 15.0), y + 20.0 + base(17.0, 13.0));

    // Keep the whole row clickable, including the contribution outside the name block.
    let center = c.place(PULL_W / 2.0);
    let slot = Rect::new(center - 20.0, top + 3.0, 40.0, h - 6.0);
    let value = pull(m, p).filter(|x| x.is_finite() && p.status == "ready" && p.overall.is_some());
    let (text, ink) = if let Some(points) = value {
        let band = level(Some(points), &PULL).unwrap_or(3);
        let faded = greyed(m, dead);
        pen.fill(slot.x, slot.y, slot.w, slot.h, 4.0, if faded { SUNK } else { Color::hex(PULL_GROUND[band], 1.0) });
        (format!("{points:+.1}"), if faded { WHITE } else { Color::hex(PULL_T[band], 1.0) })
    } else {
        ("–".to_string(), LABEL)
    };
    pen.text(&text, center, top + base(h, 15.0), Align::Center, (15.0, 700, ink));
    pen.tip(slot, "roster_contribution");
    let c = Column { x: if c.mirror { c.x } else { c.x + PULL_W }, w: c.w - PULL_W, ..c };

    // tier, ship and name one block on the ground of his grade, the tier and the name in its dark (A 主次, user
    // 2026-12-17: "前面需要整体染色"; "色块不加框线"); a sunk player's fades
    let ground = ground(m, p);
    let dark = |ink: u32| if dead { SUNK_NAME } else { Color::hex(ink, 1.0) };
    let r = Rect::new(if c.mirror { c.place(reach) } else { c.place(2.0) }, top + 3.0, NAME_BLOCK, h - extra - 6.0);
    if let Some((color, _, display)) = ground {
        pen.fill(r.x, r.y, r.w, r.h, 6.0, Color::hex(color, if dead { 0.16 } else if v.prefs.dark { 0.75 } else { 0.4 }));
        // anywhere on the block but a mark, which has its own (user, 2026-12-22: "把指针移到名字染色那附近的时候显示实力分")
        if let Some(display) = display {
            let said = format!("实力分 {}，底色按它分档。刻度和 PR 一样，但不是 PR：看账号和这艘船的历史战绩，不看击杀。", int(Some(display)));
            pen.say(r, "p13", Words::Text(said), false, 0.0);
        }
    } else if random(m) && opening::small_sample(p) {
        let said = format!("账号随机战仅 {} 场，暂不评定实力。原始战绩仍可查看。", int(opening::account_games(p)));
        pen.say(r, "p13", Words::Text(said), false, 0.0);
    }
    let tier = roman(p.ship.tier);
    let tier_ink = ground.map_or((12.0, 600, or_dead(TIER)), |g| (13.0, 700, dark(g.1)));
    let tier_x = c.place(6.0 + TIER_W / 2.0 + if chip.is_some() { 5.0 } else { 0.0 });
    let tier_y = if compact_reason { top + if note.is_some() { 3.0 } else { 1.0 } } else { y };
    pen.text(tier, tier_x, tier_y + base(20.0, tier_ink.0), Align::Center, tier_ink);
    if ground.is_some() && !random(m) {
        pen.tip(Rect::new(if c.mirror { c.place(6.0 + TIER_W) } else { c.place(6.0) }, top, TIER_W, h), "pull");
    }

    // 海猴式: the division's number on a badge at the block's outer top corner, in a colour of its own, off the pull
    // scale (user, 2026-12-17: "船名旁边的染颜色的组队标识（带数字区分哪一队）"; "车队标记单独的底色画上去")
    if let Some((n, _, _)) = chip {
        let r = Rect::new(if c.mirror { c.x + c.w - 13.0 } else { c.x - 4.0 }, top - 1.0, 17.0, 17.0);
        pen.fill(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 6.0, WHITE);
        pen.fill(r.x, r.y, r.w, r.h, 4.0, Color::hex(DIVC[(n - 1) % DIVC.len()], if dead { 0.4 } else { 1.0 }));
        pen.text(&n.to_string(), r.x + r.w / 2.0, r.y + base(17.0, 11.0), Align::Center, (11.0, 700, WHITE));
        pen.tip(r, "division_chip");
    }
    // the ship and its marks, then the player
    // one line has the figures' room too: the ship, then his name after it
    let from = 6.0 + TIER_W + 6.0;
    let names = if short { reach.min(copy_at - 15.0) } else { reach } - from;
    let chip_w = |pen: &Pen, t: &str| pen.width(t, (11.0, 600, INK)) + 6.0;
    let ink = (15.0, if p.is_self { 700 } else { 400 }, if dead && ground.is_some() { SUNK_NAME } else { or_dead(INK) });
    // the ship keeps three characters; marks that do not fit beside it go after his name on line two, which is cut
    // for them down to 24 so a five-character mark fits (user, 2026-12-16: "放不下就写到id那里，省略部分id，展开位置大就能显示全了"); what still
    // does not fit is left to the opened player. A one-line row has no marks: a marked player is key.
    let keep = pen.width(p.ship_name(pen.zh), ink).min(45.0);
    let (mut marked, mut moved) = (0.0, 0.0);
    let (mut marks, mut later) = (Vec::new(), Vec::new());
    let mut all = tags(m, p, core, alone(m, p));
    if selected.is_some() {
        all.retain(|(label, ..)| !matches!(*label, "转生" | "新手" | "样本少"));
    }
    // 海猴式 has no line naming the division: its kind goes with the marks, but for a plain one
    if !short && let Some((_, color, Some(kind @ ("大佬车" | "玩具车")))) = chip {
        all.push((kind, color, "division"));
    }
    for mut m in all {
        let mut w = chip_w(pen, m.0) + 5.0;
        // "Super Unicum", 神佬 in English, has no room at 1060 on either line: "Super" does
        if m.0 == "神佬" && keep + marked + w > names && 24.0 + moved + w > names {
            m.0 = "顶尖";
            w = chip_w(pen, m.0) + 5.0;
        }
        if keep + marked + w <= names {
            marked += w;
            marks.push(m);
        } else if !short && 24.0 + moved + w <= names {
            moved += w;
            later.push(m);
        }
    }
    let room = if short { names * 0.55 } else { names - marked };
    let ship = ellipsis(pen.measure, p.ship_name(pen.zh), room, Style::face(Font::Ui), ink.0, ink.1);
    let (ship_y, name_y) = if compact_reason {
        (top + 1. + base(17., 15.), top + 16. + base(14., 13.))
    } else { (one, two) };
    pen.styled(&ship, c.place(from), ship_y, c.outer(), ink, TextStyle { strike: dead, ..Default::default() });
    // a mark `at` from the outer edge, its top at `ty`, solid in its colour with white text so it stands off the pale
    // block (user, 2026-12-17: "标签单独加色块"); returns where the next one goes
    let put = |pen: &mut Pen, at: f32, ty: f32, (text, color, tip): (&'static str, Color, &'static str)| {
        let w = chip_w(pen, text);
        let r = Rect::new(if c.mirror { c.place(at + w) } else { c.place(at) }, ty, w, 15.0);
        pen.fill(r.x, r.y, r.w, r.h, 3.0, if dead { Color::hex(0x52606d, 1.0) } else if text == "核心" { INK } else { color });
        pen.text(text, r.x + r.w / 2.0, r.y + base(15.0, 11.0), Align::Center, (11.0, 600, WHITE));
        pen.tip(r, tip);
        at + w + 5.0
    };
    let mut at = from + pen.width(&ship, ink) + 5.0;
    for m in marks {
        at = put(pen, at, if compact_reason { top + 1. } else { y + 2.5 }, m);
    }
    let name = p.shown_name();
    let name_ink = ground.map_or((13.0, 400, or_dead(MUTE)), |g| (13.0, 600, dark(g.1)));
    if short {
        let shipped = pen.width(&ship, ink) + 8.0;
        pen.cut(&name, c.place(from + shipped), one, names - shipped, c.outer(), name_ink);
    } else {
        let named = pen.cut(&name, c.place(from), name_y, names - moved, c.outer(), name_ink);
        let mut at = from + named + 5.0;
        for m in later {
            at = put(pen, at, if compact_reason { top + 16. } else { y + 21.0 }, m);
        }
    }

    // the six figures: the ship's over the account's
    if c.roomy && !short {
        let growth = c.stat_growth();
        let first_size = 14.0 + growth;
        let second_size = if c.ranked { 13.0 + growth / 2.0 } else { 12.0 + growth };
        let one = y + base(20.0, first_size);
        let two = y + 20.0 + base(17.0, second_size);
        let right = |k: usize| c.ends(k);
        let plain = |size: f32, color| (size, 500, or_dead(color));
        let colored = |size: f32, l: Option<usize>| (size, 600, or_dead(lt(l)));
        let dash = |pen: &mut Pen, k: usize, line: f32, size: f32| pen.text("–", right(k), line, Align::Right, plain(size, SOFT));
        // a ranked battle: the win rate and base experience put on the random scale (`fetch::ranked`), so the eight bands hold;
        // the damage stays raw (no curve for it)
        let ranked = p.ranked.as_ref().filter(|_| c.ranked);
        match (&p.overall, p.ship_stats.as_ref()) {
            (_, _) if ranked.is_some() => {
                let r = ranked.unwrap();
                let eq = r.eq.unwrap_or_default();
                let few = (first_size, 700, or_dead(Color::hex(LT[0], 1.0)));
                match r.ship {
                    Some(s) => {
                        pen.text(&int(Some(s.rank_battles)), right(0), one, Align::Right, if s.rank_battles < 20.0 { few } else { plain(first_size, INK) });
                        let wr = eq.ship_win_rate.or(Some(s.win_rate));
                        pen.ell(&pct(wr, 1), right(1), one, c.text_room(1), Align::Right, colored(first_size, level(wr, &WIN)));
                        pen.text(&wan(Some(s.damage)), right(2), one, Align::Right, plain(first_size, INK));
                    }
                    None => (0..3).for_each(|k| dash(pen, k, one, first_size)),
                }
                match r.league {
                    Some(l) => {
                        let grey = l.battles < 20.0;
                        let ink = if grey { plain(second_size, SOFT) } else { (second_size, 700, or_dead(league_color(l.league))) };
                        pen.text(&int(Some(l.battles)), right(0), two, Align::Right, ink);
                        pen.text(&pct(Some(l.wins * 100.0 / l.battles.max(1.0)), 1), right(1), two, Align::Right, if grey { plain(second_size, SOFT) } else { plain(second_size, LABEL) });
                    }
                    None => {
                        dash(pen, 0, two, second_size);
                        dash(pen, 1, two, second_size);
                    }
                }
                pen.text(&int(eq.xp.or(r.rank.avg(r.rank.xp))), right(2), two, Align::Right, plain(second_size, LABEL));
                pen.tip(Rect::new(c.grid() - 5.0, y, c.grid_width(), 40.0), "ranked_row");
            }
            // the heads say 本船 / 联赛: random numbers under them would read as ranked ones
            (_, _) if c.ranked => {
                for k in 0..3 {
                    dash(pen, k, one, first_size);
                    dash(pen, k, two, second_size);
                }
            }
            // the picked figures, three over three (A 主次, user 2026-12-17: "用A"): line one 14/600 in ink or its level,
            // line two 12 in grey, coloured only at the ends of the scale, so the eye reads line one first
            _ => {
                for (k, f) in v.prefs.shown(c.has_did).iter().enumerate().filter_map(|(k, f)| Some((k, (*f)?))) {
                    let first = k < 3;
                    let (line, size) = if hint.is_some() {
                        if first { (top + base(17., 14.), 14.) } else { (top + 17. + base(14., 12.), 12.) }
                    } else if first { (one, first_size) } else { (two, second_size) };
                    let Some((text, tone)) = figure(m, p, f) else {
                        dash(pen, k % 3, line, size);
                        continue;
                    };
                    let band = |b: Option<u8>| b.map(|b| Color::hex(*BT.get(usize::from(b)).unwrap_or(&BT[6]), 1.0));
                    let (color, end) = match tone {
                        Hue::Level(l) => (l.map(|l| Color::hex(LT[l], 1.0)), matches!(l, Some(0 | 7))),
                        Hue::Few => (Some(Color::hex(LT[0], 1.0)), true),
                        Hue::Plain => (None, false),
                        Hue::Band(b) => (band(b), matches!(b, Some(0) | Some(6..))),
                        Hue::Pull(l) => (Some(Color::hex(PULL_T[l], 1.0)), matches!(l, 0 | 7)),
                    };
                    let ink = match color {
                        Some(color) if first || end => (size, if matches!(tone, Hue::Few) { 700 } else { 600 }, or_dead(color)),
                        _ if first => (size, 600, or_dead(INK)),
                        _ => (size, 500, or_dead(LABEL)),
                    };
                    let room = c.text_room(k % 3);
                    let width = pen.width(&text, ink);
                    let ink = if width > room { ((size * (room - 0.5) / width).clamp(10.5, 12.0), ink.1, ink.2) } else { ink };
                    pen.ell(&text, right(k % 3), line, room, Align::Right, ink);
                }
            }
        }
    }

    // Switch the whole column together, even when one player has no damage record.
    let w = c.middle();
    let (mx, malign) = if c.mirror { (c.x + 6.0, Align::Left) } else { (c.x + c.w - 6.0, Align::Right) };
    if c.live {
        let ph = if short { 20.0 } else { 22.0 };
        let at = Rect::new(if c.mirror { mx } else { mx - w }, top + (h - extra - ph) / 2.0, w, ph);
        let line = at.y + base(ph, 15.0);
        let middle = at.x + w / 2.0;
        let grey = greyed(m, dead);
        let damage = did.map_or(Dealt::Unknown, |d| m.dealt(p, d));
        if did.is_some_and(|d| d.blame.is_some()) {
            pen.fill(at.x, at.y, w, ph, 4.0, if grey { SUNK } else { THEM });
            pen.text("战犯", middle, line, Align::Center, (15.0, 600, WHITE));
            pen.tip(at, "blame");
        } else if matches!(damage, Dealt::Live(_) | Dealt::After(_) | Dealt::Unknown) {
            let known = damage != Dealt::Unknown;
            pen.fill(at.x, at.y, w, ph, 4.0, if grey { SUNK } else { DIVIDER });
            pen.text(&block_wan(damage), middle, line, Align::Center, (15.0, 600, if grey { WHITE } else if known { INK } else { SOFT }));
            pen.tip(at, if known { "due_est" } else { "due" });
        } else {
            let text = block_wan(damage);
            // [our, their] players' damage is short by what their victims lost without a name on it
            let faint = did.is_some_and(|d| !d.exact) && m.named.get(usize::from(c.enemy)).copied().flatten().is_some_and(|n| n < FAINT);
            match did.and_then(|d| d.band).filter(|_| !grey) {
                Some(b) if (b as usize) <= BANDS.len() => pill(pen, &text, b, faint, at, line),
                // sunk, or no yardstick for him yet: grey
                _ => {
                    pen.fill(at.x, at.y, w, ph, 4.0, if grey { SUNK } else { DIVIDER });
                    pen.text(&text, middle, line, Align::Center, (15.0, 600, if grey { WHITE } else { SOFT }));
                }
            }
            pen.tip(at, "due");
        }
    } else {
        let big_size = if short { 16.0 } else { 19.0 };
        let alone = top + (h - extra - 22.0) / 2.0 + base(22.0, big_size);
        let quiet = |text: &str| Some((text.to_string(), (15.0, 400, MUTE)));
        let guess = p.estimate.filter(|_| p.status == "hidden");
        let score = match p.status.as_str() {
            "bot" => quiet("人机"),
            _ if p.waits("stats") => None, // a spinner
            // the estimated PR stands where a score would, in grey: it is no score looked up
            "hidden" => quiet(&guess.map_or("隐藏".into(), |g| g.short())),
            "not-found" => quiet("未找到"),
            "unavailable" => quiet("失败"),
            _ => p.score.map_or_else(|| quiet("–"), |s| Some((int(Some(s)), (big_size, 700, if m.random() && !opening::grade_history(p, opening::account_games(p)) { INK } else { lt(level(Some(s), &PR)) })))),
        };
        match score {
            Some((text, ink)) => {
                let ink = (ink.0, ink.1, or_dead(ink.2));
                // a score is never cut: it may lean past the column into the gap beside it
                if p.score.is_some() && p.status == "ready" || guess.is_some() {
                    pen.text(&text, mx, alone, malign, ink);
                } else {
                    pen.ell(&text, mx, alone, w, malign, ink);
                }
                if guess.is_some() {
                    pen.tip(Rect::new(if c.mirror { mx } else { mx - w }, top, w, h), "estimate");
                }
            }
            None => pen.spin(if c.mirror { mx } else { mx - 13.0 }, alone),
        }
    }
    if let Some((n, tag)) = note {
        // 小本本's sticker on the tier's outer top corner, moved inwards past a 海猴式 division chip
        let inward = if chip.is_some() { 14.0 } else { 0.0 };
        let slot = Rect::new(if c.mirror { c.place(6.0 + TIER_W) - inward } else { c.place(6.0) + inward }, y + 1.0, TIER_W, 18.0);
        sticker(pen, n, tag, slot, c.mirror);
    }
    if compact_reason {
        let color = ground.map_or(ink_hint.2, |g| dark(g.1));
        pen.put(&reason, c.place(8.), top + 30. + base(13., ink_hint.0), c.outer(), (ink_hint.0, ink_hint.1, color));
    }
    let mut footer = top + ROW - 2.0;
    for line in reason_lines {
        pen.put(&line, c.place(8.0), footer + base(16.0, 12.0), c.outer(), ink_hint);
        footer += 16.0;
    }
    if c.roomy && let (Some(text), Some(k)) = (hint, damage_col) {
        let half = (pen.width(text, ink_hint) / 2.).min(c.grid_width() / 2.);
        let right = c.grid() + c.grid_width();
        let at = (c.ends(k % 3) - c.text_room(k % 3) / 2.).clamp(c.grid() + half, right - half);
        pen.text(text, at, top + 31. + base(13., ink_hint.0), Align::Center, ink_hint);
    }
    let color = if over_copy { LINK } else { ground.map_or(MUTE, |g| dark(g.1)) };
    if over_copy {
        pen.fill(button.x, button.y, button.w, button.h, 5.0, WHITE);
    }
    let side = if compact_reason { 14.0 } else { 16.0 };
    let rect = Rect::new(button.x + (button.w - side) / 2.0, button.y + (button.h - side) / 2.0, side, side);
    pen.item(Kind::Icon { icon: Icon::Copy, rect, color, rotation: 0.0 });
    pen.next();
    pen.tip(button, "copy_stats");
    top + h
}

struct DetailCell {
    name: String,
    value: Option<String>,
    color: Color,
    tip: &'static str,
    inflated: bool,
}

struct DetailSection {
    title: &'static str,
    cells: Vec<DetailCell>,
}

fn mode_wr_cell(name: String, battles: f64, wr: Option<f64>, graded: bool, tip: &'static str) -> DetailCell {
    let (value, color) = match wr.filter(|_| battles > 0.0) {
        Some(w) => (
            format!("{:.0}% ({})", w, battles.round() as u64),
            if graded && battles >= SHIP_MIN_BATTLES { lt(level(Some(w), &WIN)) } else { LABEL },
        ),
        None => ("–".into(), MUTE),
    };
    DetailCell { name, value: Some(value), color, tip, inflated: false }
}

fn career_mode_cell(name: &'static str, battles: Option<f64>, wr: Option<f64>, graded: bool) -> DetailCell {
    let b = battles.unwrap_or(0.0);
    let (value, color) = match wr.filter(|_| b > 0.0) {
        Some(w) => (pct(Some(w), 1), if graded && b >= SHIP_MIN_BATTLES { lt(level(Some(w), &WIN)) } else { LABEL }),
        None => ("–".into(), MUTE),
    };
    DetailCell { name: name.into(), value: Some(value), color, tip: "detail_account", inflated: false }
}

fn recent_mode_row(
    cells: &mut Vec<DetailCell>,
    label: String,
    mode: &crate::battle::RecentMode,
    tip: &'static str,
    with_xp: bool,
    with_dmg: bool,
) {
    let color = if mode.battles < SHIP_MIN_BATTLES { LABEL } else { lt(level(Some(mode.win_rate), &WIN)) };
    cells.push(DetailCell {
        name: label.clone(),
        value: Some(format!("{} ({})", pct(Some(mode.win_rate), 1), int(Some(mode.battles)))),
        color,
        tip,
        inflated: false,
    });
    if with_xp && mode.avg_xp.is_some() {
        cells.push(DetailCell {
            name: format!("{label}经验"),
            value: Some(int(mode.avg_xp)),
            color: INK,
            tip,
            inflated: false,
        });
    }
    if with_dmg && mode.avg_damage.is_some() {
        cells.push(DetailCell {
            name: format!("{label}场均"),
            value: Some(wan(mode.avg_damage)),
            color: INK,
            tip,
            inflated: false,
        });
    }
}

fn tone(m: &Model, p: &Player, name: &str) -> Color {
    let (o, s) = (p.overall.as_ref(), p.ship_stats.as_ref());
    let enough = s.filter(|s| if m.random() { opening::grade_ship(p) } else { s.battles >= SHIP_MIN_BATTLES });
    match name {
        "本局伤害" | "表现" => did(m, p).and_then(|d| d.band).and_then(|b| BT.get(usize::from(b)).or(BT.last())).map_or(INK, |&h| Color::hex(h, 1.0)),
        "本船场次" if !m.random() && s.is_some_and(|s| s.battles < SHIP_MIN_BATTLES) => Color::hex(LT[0], 1.0),
        "本船胜率" if enough.is_some() => lt(level(enough.and_then(|s| s.win_rate), &WIN)),
        "本船场均" if enough.is_some() => lt(level(enough.and_then(|s| s.raw_ratio()), &DMG)),
        "总胜率" | "PR" | "单排胜率" if m.random() && !opening::grade_history(p, if name == "单排胜率" { o.map(|o| o.solo_battles) } else { opening::account_games(p) }) => INK,
        "总胜率" => lt(level(o.map(|o| o.win_rate), &WIN)),
        "单排胜率" => lt(level(o.and_then(|o| o.solo_win_rate), &WIN)),
        "PR" => lt(level(o.and_then(|o| o.pr), &PR)),
        "近7天胜率" => lt(level(p.recent.as_ref().map(|r| r.win_rate), &WIN)),
        "加权胜率" => lt(level(p.ranked.as_ref().and_then(|r| r.eq.and_then(|e| e.ship_win_rate).or(r.ship.map(|s| s.win_rate))), &WIN)),
        "折算胜率" => lt(level(p.ranked.as_ref().and_then(|r| r.eq?.win_rate), &WIN)),
        "折算PR" => lt(level(p.ranked.as_ref().and_then(|r| r.eq?.pr), &PR)),
        _ => INK,
    }
}

fn build_sections(m: &Model, b: &Battle, p: &Player, prefs: Prefs) -> Vec<DetailSection> {
    let mut sections = Vec::new();
    let plain = |name: &str, value: String, tip: &'static str| DetailCell {
        name: name.into(),
        value: Some(value),
        color: INK,
        tip,
        inflated: false,
    };

    let mut battle_cells = Vec::new();
    let entry = m.combat_entry(b, p);
    if entry.is_some() || (p.p13.is_some() && b.mode == "pvp" && b.allies.players.len() == 12
        && b.enemies.players.len() == 12 && m.past.is_none())
    {
        use radar_cli::combat::State;
        let points = |score: Option<f64>| score.map_or_else(|| "–".into(), |v| format!("{v:.2}"));
        let row = entry.map(|(row, _, _)| row);
        let current = match row.map(|r| &r.engagement) {
            None => "–".into(),
            Some(_) if m.ended => "已结束".into(),
            Some(_) if !entry.is_some_and(|(_, _, fresh)| fresh) => "–".into(),
            Some(e) => match e.state {
                State::Active => points(e.score),
                State::Idle => "未接战".into(),
                State::Paused | State::Ended => "已脱战".into(),
                State::Sunk => "已沉".into(),
                State::Gap => "–".into(),
            },
        };
        sections.push(DetailSection {
            title: "逐人评分",
            cells: vec![
                plain("整体实力", p.p13.map_or_else(|| "–".into(), |v| int(Some(v.on_pr()))), "strength_score"),
                plain("本局累计表现", points(row.and_then(|r| r.cumulative.score)), "cumulative_score"),
                plain("当前交火", current, "engagement_score"),
            ],
        });
        if let Some((_, Some(delta), _)) = entry {
            battle_cells.push(plain("开局替补差", format!("{delta:+.2} pp"), "opening_replacement"));
        }
    }

    if let Some(chance) = m.top_six(b, p) {
        battle_cells.push(plain("开局前六概率", pct(Some(100.0 * chance), 1), "opening_six"));
    }

    // 1. 本局 (when live/ended)
    if let Some(w) = weight(m, p) {
        let hp = |w: &ShipWeight| if w.seen { pct(Some(w.hp * 100.0), 0) } else { "未点亮".into() };
        battle_cells.push(plain("剩余血量", w.map_or("已沉".into(), hp), "detail_battle"));
    }
    if let Some(d) = did(m, p) {
        let band_color = d.band.and_then(|b| BT.get(usize::from(b)).or(BT.last())).map_or(INK, |&h| Color::hex(h, 1.0));
        let at = m.dealt(p, d);
        // beside an estimate, what was seen of him
        let seen = match at {
            Dealt::Live(_) | Dealt::After(_) if d.dealt() > 0.0 => Dealt::Floor(d.dealt()),
            Dealt::Live(_) | Dealt::After(_) => Dealt::Unknown,
            at => at,
        };
        battle_cells.push(DetailCell { name: "本局伤害".into(), value: Some(dealt(seen)), color: band_color, tip: "detail_battle", inflated: false });
        match at {
            Dealt::Live(_) => battle_cells.push(plain("实时估算", dealt(at), "due_est")),
            Dealt::After(_) => battle_cells.push(plain("战后估算", dealt(at), "due_est")),
            _ => {}
        }
        if d.due.is_some() {
            battle_cells.push(plain(if p.status == "hidden" { "按同船平均" } else { "按他平时" }, wan(d.due), "due"));
        }
        if d.xp.is_some() {
            battle_cells.push(plain("本局经验", int(d.xp), "detail_battle"));
        }
        if d.due_xp.is_some() {
            battle_cells.push(plain("应得经验", int(d.due_xp), "due"));
        }
        if d.spot.is_some() {
            battle_cells.push(plain("点亮伤害", wan(d.spot), "detail_battle"));
        }
        if let Some(r) = d.ratio {
            battle_cells.push(DetailCell { name: "表现".into(), value: Some(pct(Some(r * 100.0), 0)), color: band_color, tip: "due", inflated: false });
        }
        if let Some(sec) = d.sunk {
            battle_cells.push(plain("沉没时间", mmss(sec), "detail_battle"));
        }
        if let Some((sec, damage)) = d.blame {
            battle_cells.push(plain("同水平沉于", mmss(sec.round()), "detail_battle"));
            match d.usual_xp {
                Some(_) => battle_cells.push(plain("同期沉没经验", int(d.usual_xp), "detail_battle")),
                None => battle_cells.push(plain("同水平伤害", wan(Some(damage)), "detail_battle")),
            }
        }
    }
    if !battle_cells.is_empty() {
        sections.push(DetailSection { title: "本局", cells: battle_cells });
    }

    // 2. 本船 (shown when career overall or ranked ship stats are available)
    if p.overall.is_some() || (b.mode == "ranked" && p.ranked.as_ref().and_then(|r| r.ship).is_some()) {
        let mut ship_cells = Vec::new();
        if p.overall.is_some() {
            let games = if m.random() && !p.is_bot() { opening::ship_games(p) } else { Some(p.ship_stats.as_ref().map_or(0., |s| s.battles)) };
            let s = p.ship_stats.as_ref().filter(|_| !m.random() || games.is_some_and(|b| b > 0.));
            ship_cells.push(DetailCell {
                name: "本船场次".into(),
                value: Some(int(games)),
                color: tone(m, p, "本船场次"),
                tip: "detail_ship",
                inflated: false,
            });
            ship_cells.push(DetailCell {
                name: "本船胜率".into(),
                value: Some(pct(s.and_then(|s| s.win_rate).filter(|w| (0.0..=100.0).contains(w)), 1)),
                color: tone(m, p, "本船胜率"),
                tip: "detail_ship",
                inflated: false,
            });
            ship_cells.push(DetailCell {
                name: "本船场均".into(),
                value: Some(wan(s.and_then(|s| s.avg_damage).filter(|d| d.is_finite() && *d >= 0.0))),
                color: tone(m, p, "本船场均"),
                tip: "detail_ship",
                inflated: false,
            });
        }
        if b.mode == "ranked"
            && let Some(r) = &p.ranked
            && let Some(rs) = r.ship
        {
            ship_cells.push(plain("本船排位", int(Some(rs.rank_battles)), "ranked_row"));
            ship_cells.push(DetailCell { name: "加权胜率".into(), value: Some(pct(r.eq.and_then(|e| e.ship_win_rate).or(Some(rs.win_rate)), 1)), color: tone(m, p, "加权胜率"), tip: "ranked_row", inflated: false });
            ship_cells.push(plain("加权场均", wan(Some(rs.damage)), "ranked_row"));
        }
        if p.overall.is_some() {
            if let Some(sm) = &p.ship_modes {
                for (label, c) in [("本船单排", &sm.solo), ("本船双排", &sm.div2), ("本船三排", &sm.div3)] {
                    let graded = !m.random() || opening::grade_history(p, Some(c.battles));
                    ship_cells.push(mode_wr_cell(label.into(), c.battles, c.win_rate(), graded, "detail_ship"));
                }
            } else if p.waits("ship_modes") {
                for label in ["本船单排", "本船双排", "本船三排"] {
                    ship_cells.push(DetailCell { name: label.into(), value: None, color: INK, tip: "detail_ship", inflated: false });
                }
            } else {
                for label in ["本船单排", "本船双排", "本船三排"] {
                    ship_cells.push(DetailCell { name: label.into(), value: Some("–".into()), color: MUTE, tip: "detail_ship", inflated: false });
                }
            }
            if prefs.yuyuko
                && let Some((days, rs)) = p.recent.as_ref().and_then(|r| r.ships.get(&p.ship.id).map(|rs| (r.days, rs)))
            {
                let wr_color = if rs.battles < SHIP_MIN_BATTLES { LABEL } else { lt(level(Some(rs.win_rate), &WIN)) };
                ship_cells.push(plain(&format!("近{days}天本船场次"), int(Some(rs.battles)), "detail_ship"));
                ship_cells.push(DetailCell { name: format!("近{days}天本船胜率"), value: Some(pct(Some(rs.win_rate), 1)), color: wr_color, tip: "detail_ship", inflated: false });
                ship_cells.push(plain(&format!("近{days}天本船场均"), wan(Some(rs.avg_damage)), "detail_ship"));
            }
        }
        sections.push(DetailSection { title: "本船", cells: ship_cells });
    }

    // 3. 近期表现 (近 7 天 & 近 30 天并列，不足满天按实际跨度标「近N天」)
    if prefs.yuyuko && (p.overall.is_some() || p.ranked.is_some()) {
        let mut recent_cells = Vec::new();
        match &p.recent {
            None if m.past.is_some() => {}
            None => {
                recent_cells.push(DetailCell {
                    name: "近7天".into(),
                    value: (!p.waits("seven")).then(|| "无数据".to_string()),
                    color: MUTE,
                    tip: "detail_recent",
                    inflated: false,
                });
            }
            Some(r) => {
                let week_win = r.week.clone().or_else(|| {
                    (r.battles > 0.0 || r.solo.is_some() || r.rank.is_some()).then(|| crate::battle::RecentWindow {
                        days: r.days,
                        pvp: crate::battle::RecentMode { battles: r.battles, win_rate: r.win_rate, avg_damage: Some(r.avg_damage), avg_xp: None },
                        pr: r.pr,
                        solo: r.solo.clone(),
                        rank: r.rank.clone(),
                        ..Default::default()
                    })
                });
                let month_win = r.month.clone().filter(|mw| {
                    week_win.as_ref().is_none_or(|ww| {
                        ww.days != mw.days
                            || ww.pvp.battles != mw.pvp.battles
                            || ww.solo.as_ref().map(|s| s.battles) != mw.solo.as_ref().map(|s| s.battles)
                            || ww.rank.as_ref().map(|rk| rk.battles) != mw.rank.as_ref().map(|rk| rk.battles)
                            || ww.club.as_ref().map(|cl| cl.battles) != mw.club.as_ref().map(|cl| cl.battles)
                    })
                });
                let pick_solo = [month_win.as_ref(), week_win.as_ref()]
                    .into_iter()
                    .flatten()
                    .find_map(|w| w.solo.as_ref().filter(|s| s.battles > 0.0).map(|s| (w.days, s)));
                match b.mode.as_str() {
                    "ranked" => {
                        for w in [week_win.as_ref(), month_win.as_ref()].into_iter().flatten() {
                            if let Some(rk) = &w.rank {
                                recent_mode_row(&mut recent_cells, format!("近{}天排位", w.days), rk, "detail_recent", true, true);
                            }
                        }
                        if let Some((d, solo)) = pick_solo {
                            recent_mode_row(&mut recent_cells, format!("近{d}天单野"), solo, "detail_recent", false, true);
                        }
                    }
                    "clan" => {
                        if let Some((d, cl)) = [month_win.as_ref(), week_win.as_ref()]
                            .into_iter()
                            .flatten()
                            .find_map(|w| w.club.as_ref().filter(|c| c.battles > 0.0).map(|c| (w.days, c)))
                        {
                            recent_mode_row(&mut recent_cells, format!("近{d}天军团"), cl, "detail_recent", false, false);
                        }
                        if let Some((d, solo)) = pick_solo {
                            recent_mode_row(&mut recent_cells, format!("近{d}天单野"), solo, "detail_recent", false, true);
                        }
                    }
                    _ => {
                        for w in [week_win.as_ref(), month_win.as_ref()].into_iter().flatten() {
                            if w.pvp.battles > 0.0 {
                                let d = w.days;
                                let wr_color = if w.pvp.battles < SHIP_MIN_BATTLES { LABEL } else { lt(level(Some(w.pvp.win_rate), &WIN)) };
                                recent_cells.push(plain(&format!("近{d}天场次"), int(Some(w.pvp.battles)), "detail_recent"));
                                recent_cells.push(DetailCell { name: format!("近{d}天胜率"), value: Some(pct(Some(w.pvp.win_rate), 1)), color: wr_color, tip: "detail_recent", inflated: false });
                                recent_cells.push(plain(&format!("近{d}天场均"), wan(w.pvp.avg_damage), "detail_recent"));
                                if w.pr.is_some() {
                                    recent_cells.push(DetailCell { name: format!("近{d}天PR"), value: Some(int(w.pr)), color: lt(level(w.pr, &PR)), tip: "detail_recent", inflated: false });
                                }
                            }
                            if let Some(solo) = w.solo.as_ref().filter(|s| s.battles > 0.0) {
                                recent_mode_row(&mut recent_cells, format!("近{}天单排", w.days), solo, "detail_recent", false, true);
                            }
                        }
                    }
                }
                if recent_cells.is_empty() {
                    recent_cells.push(DetailCell { name: "近7天".into(), value: Some("无数据".into()), color: MUTE, tip: "detail_recent", inflated: false });
                }
            }
        }
        if !recent_cells.is_empty() {
            sections.push(DetailSection { title: "近期表现", cells: recent_cells });
        }
    }

    // 4. 账号生涯 (still shown for Ranked-only accounts even when p.overall is None)
    if p.overall.is_some() || p.ranked.is_some() {
        let mut acct_cells = Vec::new();
        if let Some(o) = &p.overall {
            acct_cells.push(plain("总场次", int(Some(o.battles)), "detail_account"));
            acct_cells.push(DetailCell { name: "总胜率".into(), value: Some(pct(Some(o.win_rate), 1)), color: tone(m, p, "总胜率"), tip: "detail_account", inflated: p.flags.low_tier_monster });
            acct_cells.push(plain("平均经验", int(o.avg_xp), "detail_account"));
            acct_cells.push(DetailCell { name: "PR".into(), value: Some(int(o.pr)), color: tone(m, p, "PR"), tip: "detail_account", inflated: p.flags.low_tier_monster });
            for (label, n, wr) in [("单排胜率", Some(o.solo_battles), o.solo_win_rate), ("双排胜率", o.div2_battles, o.div2_win_rate), ("三排胜率", o.div3_battles, o.div3_win_rate)] {
                acct_cells.push(career_mode_cell(label, n, wr, !m.random() || opening::grade_history(p, n)));
            }
            if prefs.karma {
                acct_cells.push(DetailCell {
                    name: "人品".into(),
                    value: p.karma.map(|k| k.to_string()).or_else(|| (!p.waits("extras")).then(|| "–".to_string())),
                    color: INK,
                    tip: "detail_karma",
                    inflated: false,
                });
            }
        }
        if let Some(r) = &p.ranked {
            let eq = r.eq.unwrap_or_default();
            if r.eq.is_some() {
                acct_cells.push(DetailCell { name: "折算胜率".into(), value: Some(pct(eq.win_rate, 1)), color: tone(m, p, "折算胜率"), tip: "ranked_row", inflated: false });
                acct_cells.push(DetailCell { name: "折算PR".into(), value: Some(int(eq.pr)), color: tone(m, p, "折算PR"), tip: "ranked_row", inflated: false });
                acct_cells.push(plain("折算裸经验", int(eq.xp), "ranked_row"));
            }
            if let Some(l) = r.league {
                acct_cells.push(plain("最高联赛", league_name(l.league).into(), "ranked_row"));
                acct_cells.push(plain("联赛场次", int(Some(l.battles)), "ranked_row"));
                acct_cells.push(plain("联赛胜率", pct(Some(l.wins * 100.0 / l.battles.max(1.0)), 1), "ranked_row"));
            }
            acct_cells.push(plain("排位场次", int(Some(r.rank.battles)), "ranked_row"));
            acct_cells.push(plain("排位胜率", pct(r.rank.win_rate(), 1), "ranked_row"));
            acct_cells.push(plain("排位场均", wan(r.rank.avg(r.rank.damage)), "ranked_row"));
            acct_cells.push(plain("排位裸经验", int(r.rank.avg(r.rank.xp)), "ranked_row"));
            acct_cells.push(plain("单野场次", int(Some(r.solo.battles)), "ranked_row"));
            acct_cells.push(plain("单野胜率", pct(r.solo.win_rate(), 1), "ranked_row"));
            acct_cells.push(plain("单野场均", wan(r.solo.avg(r.solo.damage)), "ranked_row"));
            acct_cells.push(plain("单野裸经验", int(r.solo.avg(r.solo.xp)), "ranked_row"));
        }
        sections.push(DetailSection { title: "账号生涯", cells: acct_cells });
    }
    sections
}

/// The opened player under his row, across his team's half, in 5 grouped blocks. Returns the bottom.
#[allow(clippy::too_many_arguments)]
fn detail(pen: &mut Pen, m: &Model, b: &Battle, p: &Player, row: Option<&Row>, v: &View, notes: Option<&Notes>, left: f32, width: f32, top: f32) -> f32 {
    let prefs = v.prefs;
    let mut sections = build_sections(m, b, p, prefs);
    if let Some(hint) = row.and_then(Row::damage_hint)
        && let Some(avg) = sections.iter_mut().flat_map(|s| &mut s.cells).find(|c| c.name == "本船场均")
    {
        avg.name = hint.into();
    }
    let per = if width >= 330.0 { 3 } else { 2 };
    let why: Option<String> = p.error.clone().or_else(|| match p.status.as_str() {
        _ if p.overall.is_some() || p.waits("stats") => None,
        "hidden" => Some(p.estimate.map_or("隐藏战绩".into(), |g| g.long())),
        "not-found" => Some("未找到玩家".into()),
        "bot" => Some("人机".into()),
        "unavailable" => Some("读取失败".into()),
        _ => None,
    });
    let seasons: Vec<String> = p.ranked.iter().flat_map(|r| &r.seasons).map(season_line).collect();
    let sec_h: f32 = sections.iter().enumerate().map(|(idx, s)| {
        (if idx > 0 { 6.0 } else { 0.0 }) + 18.0 + s.cells.len().div_ceil(per) as f32 * 44.0
    }).sum();
    let height = 16.0 + 28.0 + if why.is_some() { 26.0 } else { 0.0 } + sec_h + if seasons.is_empty() { 0.0 } else { 6.0 + 22.0 * (seasons.len() + 1) as f32 };
    // 5. 小本本 under all of it, for anyone with an account
    let noting = notes.zip(p.account_id.as_deref());
    let (figures, height) = (height, height + noting.map_or(0.0, |(n, a)| 12.0 + notebook::panel_height(pen, n, a, width - 24.0, v.note_all)));
    pen.fill(left, top, width, height, 5.0, HOVER);
    if let Some((notes, account)) = noting {
        let y = top + figures - 10.0 + 12.0;
        pen.fill(left + 12.0, y - 6.0, width - 24.0, 1.0, 0.0, DIVIDER);
        notebook::panel(pen, v, notes, account, left + 12.0, y, width - 24.0);
    }
    let (x, mut y) = (left + 12.0, top + 10.0);
    let marks: Vec<_> = tags(m, p, false, alone(m, p)).into_iter()
        .filter(|(name, ..)| row.and_then(Row::group).is_none() || !matches!(*name, "转生" | "新手" | "样本少"))
        .map(|(text, color, tip)| (text, (15.0, 600, color), tip)).collect();
    let room = marks.iter().map(|&(text, ink, _)| 8.0 + pen.width(text, ink)).sum::<f32>();
    let mut at = x + pen.cut(&p.shown_name(), x, y + base(24.0, 16.0), width - 24.0 - room, Align::Left, (16.0, 600, INK));
    for (text, ink, tip) in marks {
        at += 8.0;
        let w = pen.width(text, ink);
        pen.text(text, at, y + base(24.0, 16.0), Align::Left, ink);
        pen.tip(Rect::new(at, y, w, 24.0), tip);
        at += w;
    }
    y += 28.0;
    if let Some(why) = why {
        let w = pen.ell(&why, x, y + base(22.0, 15.0), width - 24.0, Align::Left, (15.0, 400, MUTE));
        if p.estimate.is_some() {
            pen.tip(Rect::new(x, y, w, 22.0), "estimate");
        }
        y += 26.0;
    }
    let col = (width - 12.0) / per as f32;
    for (idx, sec) in sections.iter().enumerate() {
        if idx > 0 {
            y += 3.0;
            pen.fill(x, y, width - 24.0, 1.0, 0.0, DIVIDER);
            y += 2.0;
        }
        pen.text(sec.title, x, y + base(18.0, 12.5), Align::Left, (12.5, 700, SOFT));
        y += 18.0;
        for (i, cell) in sec.cells.iter().enumerate() {
            let (cx, cy) = (x + col * (i % per) as f32, y + 44.0 * (i / per) as f32);
            let size = if matches!(cell.name.as_str(), "本船输出高" | "本船输出低") {
                (14. * (col - 8.) / pen.width(&cell.name, (14., 400, MUTE))).clamp(10., 14.)
            } else { 14. };
            pen.text(&cell.name, cx, cy + base(18.5, size), Align::Left, (size, 400, MUTE));
            let tip = match cell.name.as_str() {
                "剩余血量" | "本局伤害" | "本局经验" | "点亮伤害" | "沉没时间" | "同水平沉于" | "同水平伤害" | "同期沉没经验" => "detail_battle",
                "按他平时" | "按同船平均" | "应得经验" | "表现" => "due",
                "人品" => "detail_karma",
                _ => cell.tip,
            };
            pen.tip(Rect::new(cx - 6.0, cy - 2.0, col, 44.0), tip);
            match &cell.value {
                Some(value) => pen.text(value, cx, cy + 18.5 + base(23.5, 17.0), Align::Left, (17.0, 600, cell.color)),
                None => pen.spin(cx, cy + 18.5 + base(23.5, 17.0)),
            }
            if cell.inflated && let Some(value) = &cell.value {
                let (at, ink) = (cx + pen.width(value, (17.0, 600, INK)) + 3.0, (14.0, 400, WARN));
                let w = pen.width("(虚高)", ink);
                if at + w <= cx + col - 6.0 {
                    pen.text("(虚高)", at, cy + 18.5 + base(23.5, 14.0), Align::Left, ink);
                    pen.tip(Rect::new(at, cy + 18.5, w, 23.5), "inflated");
                }
            }
        }
        y += 44.0 * sec.cells.len().div_ceil(per) as f32;
    }
    // the seasons, newest first, one line each across the width
    if !seasons.is_empty() {
        y += 6.0;
        pen.text("历届排位", x, y + base(22.0, 14.0), Align::Left, (14.0, 400, MUTE));
        pen.tip(Rect::new(x, y, width - 24.0, 22.0 * (seasons.len() + 1) as f32), "ranked_seasons");
        for line in &seasons {
            y += 22.0;
            pen.ell(line, x, y + base(22.0, 15.0), width - 24.0, Align::Left, (15.0, 400, INK));
        }
    }
    top + height
}

/// What 小本本 has on him, and the tag his sticker says.
fn note_of<'a>(notes: Option<&'a Notes>, p: &Player) -> Option<(&'a Note, Option<&'a str>)> {
    let notes = notes?;
    let n = notes.get(p.account_id.as_deref()?)?;
    Some((n, notes.top_tag(n)))
}

/// 小本本's sticker: `tag`, the one of his offered first (and how many more), or 本本 n for lines alone, on the outer top
/// corner of the tier
/// slot, floating over the edge of the row and outside its layout (user, 2026-12-17: "默认挂在等级两侧上浮动，不需要遵循框架").
/// Its tip has his tags and newest three lines.
/// shortcut: the tip goes through `lang::t` as every tip does, so outside Chinese a note can lose a phrase to the
/// table; give `Words` a kind that is drawn as it is if that is seen.
fn sticker(pen: &mut Pen, n: &Note, tag: Option<&str>, slot: Rect, enemy: bool) {
    let mut text = tag.map_or_else(|| format!("{} {}", crate::lang::t("本本"), n.lines.len()), notebook::tag_text);
    if n.tags.len() > 1 {
        text += &format!("+{}", n.tags.len() - 1);
    }
    let ink = (10.0, 700, WHITE);
    let (w, h) = (pen.wide(&text, ink) + 8.0, 14.0);
    let r = Rect::new(if enemy { slot.right() + 3.0 - w } else { slot.x - 3.0 }, slot.y - 11.0, w, h);
    pen.fill(r.x, r.y, r.w, r.h, 3.0, NOTE);
    pen.put(&text, r.x + w / 2.0, r.y + base(h, 10.0), Align::Center, ink);
    let tags: Vec<String> = n.tags.iter().map(|t| notebook::tag_text(t)).collect();
    let lines = n.lines.iter().take(3).map(|l| format!("{} {}", &crate::recent::local_date(l.at)[5..], l.text));
    let said = [tags.join("、")].into_iter().chain(lines).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("；");
    pen.say(r, "note", Words::Text(said), false, 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_six_uses_early_and_locked_outputs_without_changing_scores() {
        let mut m = crate::view::tests::with_combat();
        let b = m.battle.clone().unwrap();
        let p = &b.allies.players[1];
        let cells = |m: &Model, p: &Player| build_sections(m, &b, p, Prefs::default())
            .into_iter().flat_map(|s| s.cells).find(|c| c.name == "开局前六概率").and_then(|c| c.value);
        let saved = build_sections(&m,&b,p, Prefs::default()).remove(0).cells.into_iter().map(|c| c.value).collect::<Vec<_>>();
        assert!(cells(&m, p).is_none());
        crate::view::tests::add_lineup(&mut m);
        assert_eq!(cells(&m,p).as_deref(), Some("31.0%"));
        assert!(cells(&m,&b.allies.players[0]).is_none());
        let j = m.joint.as_mut().unwrap();
        j.curve.clear();
        j.display_p = None;
        let l = j.lineup.as_mut().unwrap();
        l.locked = false;
        l.latest = None;
        for phase in [2, 1] {
            let frame = m.frame.as_mut().unwrap();
            (frame.stage, frame.sec) = (Some(phase), None);
            assert_eq!(cells(&m, p).as_deref(), Some("62.0%"));
        }
        // News::Frame is delivered before News::Joint. A prior countdown estimate
        // must disappear even when the new frame has the phase but no timer yet.
        for (stage, sec) in [
            (Some(0), None), (Some(0), Some(0.0)), (Some(1), Some(0.0)),
            (None, Some(30.0)), (None, None), (Some(3), None),
        ] {
            let frame = m.frame.as_mut().unwrap();
            (frame.stage, frame.sec) = (stage, sec);
            assert!(cells(&m,p).is_none(), "stale opening estimate at {stage:?}, {sec:?}");
        }
        m.joint.as_mut().unwrap().lineup.as_mut().unwrap().locked = true;
        assert!(cells(&m,p).is_none());
        let mut m = crate::view::tests::with_combat();
        crate::view::tests::add_lineup(&mut m);
        let now = build_sections(&m,&b,p,Prefs::default()).remove(0).cells.into_iter().map(|c| c.value).collect::<Vec<_>>();
        assert_eq!(saved,now);
        m.joint.as_mut().unwrap().viewer = Some(2);
        assert!(cells(&m,p).is_none());
        m.joint.as_mut().unwrap().viewer = Some(1);
        m.joint.as_mut().unwrap().lineup.as_mut().unwrap().latest.as_mut().unwrap().players[1].rank=1;
        assert!(cells(&m,p).is_none());
    }

    #[test]
    fn personal_strength_cumulative_and_current_exchange_are_independent() {
        let m = crate::view::tests::with_combat();
        let b = m.battle.as_ref().unwrap();
        let player = &b.allies.players[0];
        let values = |m: &Model, p: &Player| {
            build_sections(m, b, p, Prefs::default()).into_iter()
                .find(|s| s.title == "逐人评分").map(|s| s.cells.into_iter()
                .map(|c| (c.name, c.value.unwrap_or_default())).collect::<Vec<_>>())
        };
        let live = values(&m, player).expect("three separate ratings");
        let strength = int(Some(player.p13.unwrap().on_pr()));
        assert_eq!(live, vec![("整体实力".into(),strength.clone()),("本局累计表现".into(),"58.81".into()),("当前交火".into(),"47.06".into())]);
        let sections = build_sections(&m, b, player, Prefs::default());
        assert!(sections.iter().find(|s| s.title == "本局").unwrap().cells.iter()
            .any(|c| c.name == "开局替补差" && c.value.as_deref() == Some("+3.20 pp")));
        let mut m = m;
        let b = m.battle.clone().unwrap();
        let player = &b.allies.players[0];
        let row = &mut m.joint.as_mut().unwrap().combat.as_mut().unwrap().players[0];
        row.engagement.state = radar_cli::combat::State::Paused;
        row.engagement.score = None;
        let pause = build_sections(&m, &b, player, Prefs::default()).remove(0);
        assert_eq!(pause.cells[0].value.as_ref(),Some(&strength));
        assert_eq!(pause.cells[1].value.as_deref(),Some("58.81"));
        assert_eq!(pause.cells[2].value.as_deref(),Some("已脱战"));
        let hidden = Player { p13: None, ..player.clone() };
        let row = build_sections(&m, &b, &hidden, Prefs::default()).remove(0);
        assert_eq!(row.cells[0].value.as_deref(),Some("–"));
        assert_eq!(row.cells[1].value.as_deref(),Some("58.81"));
        m.ended = true;
        let done = build_sections(&m, &b, player, Prefs::default()).remove(0);
        assert_eq!(done.cells[1].value.as_deref(), Some("58.81"));
        assert_eq!(done.cells[2].value.as_deref(), Some("已结束"));
        for invalid in ["account","viewer","ship","battle","future","duplicate","stale","stalled"] {
            let mut m = crate::view::tests::with_combat();
            let j = m.joint.as_mut().unwrap();
            let c = j.combat.as_mut().unwrap();
            match invalid {
                "account" => c.players[0].account += 1000,
                "viewer" => j.viewer = None,
                "ship" => c.players[0].ship += 1,
                "battle" => j.battle = None,
                "future" => c.second += 1,
                "stale" => m.frame.as_mut().unwrap().sec = Some(36.),
                "stalled" => m.stalled = true,
                _ => c.players[1].account = c.players[0].account,
            }
            let b = m.battle.as_ref().unwrap();
            let section = build_sections(&m, b, &b.allies.players[0], Prefs::default()).remove(0);
            assert_eq!(section.cells[0].value.as_ref(), Some(&strength), "{invalid}");
            let delayed = matches!(invalid, "stale" | "stalled");
            assert_eq!(section.cells[1].value.as_deref(), Some(if delayed { "58.81" } else { "–" }), "{invalid}");
            assert_eq!(section.cells[2].value.as_deref(), Some("–"), "{invalid}");
            let shown = build_sections(&m, b, &b.allies.players[0], Prefs::default()).into_iter()
                .flat_map(|section| section.cells).any(|c| c.name == "开局替补差" && c.value.as_deref() == Some("+3.20 pp"));
            assert_eq!(shown, delayed, "{invalid}");
        }
    }

    #[test]
    fn roster_grade_blocks_keep_their_width_when_columns_disappear() {
        use crate::view::tests::{fixture, p13, play, Flat};
        use radar_core::live::divisions as div;
        let mut b = fixture();
        b.mode = "pvp".into();
        let accounts = b.allies.players.iter().take(2).map(|p| account(p).unwrap()).collect();
        // This test measures every grade block. Give even the hidden/bot fixtures a valid
        // public rating; low-sample and hidden rows are covered separately.
        let profile = b.allies.players[1].overall.clone();
        for p in b.allies.players.iter_mut().chain(&mut b.enemies.players) {
            p.status = "ready".into();
            p.flags = Flags::default();
            p.overall = profile.clone();
            p.p13 = p13(4);
        }
        let mut m = Model { battle: Some(b), ..Default::default() };
        play(&mut m);
        m.frame.as_mut().unwrap().divisions = vec![div::Division {
            ally: true, accounts, points: 5.0, record: None, kind: div::Kind::Plain, core: None,
        }];
        for live in [false, true] {
            m.did = if live { vec![PlayerNow::default()] } else { vec![] };
            for ape in [true, false] {
                for (width, height, stacked) in [(1880., 900., false), (1060., 900., false), (850., 900., false),
                    (720., 720., true), (660., 600., true), (480., 900., true)] {
                    let v = View { tab: Tab::Roster, size: (width, height), prefs: Prefs { ape, ..Default::default() }, ..View::default() };
                    let p = super::super::page(&m, &Lists::default(), &v, &Flat);
                    let cells: Vec<_> = p.hits.iter().filter_map(|(r, h)| matches!(h, Hit::Player(..)).then_some(r)).collect();
                    let blocks: Vec<_> = p.tips.iter().filter_map(|(r, k)| (*k == "p13").then_some(r)).collect();
                    assert!(!blocks.is_empty());
                    assert_eq!(blocks.len(), cells.len());
                    for r in blocks {
                        assert_eq!(r.w, 130.0, "window {width}, live={live}, ape={ape}");
                        assert!(r.x >= if width >= 640.0 { SIDE } else { 0.0 });
                        assert!(r.right() <= width);
                        // The bottom visible row can have a clipped hover area.
                        assert!(p.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, .. }
                            if rect.x == r.x && rect.w == r.w && rect.y <= r.y && rect.bottom() >= r.bottom())),
                            "window {width}, live={live}, ape={ape}, block={r:?}");
                    }
                    let team_y = |enemy| p.hits.iter().filter_map(|(r, h)| match h {
                        Hit::Player(e, _) if *e == enemy => Some(r.y), _ => None,
                    }).fold(f32::INFINITY, f32::min);
                    assert_eq!(team_y(true) > team_y(false) + ROW, stacked, "window {width}");
                }
            }
        }
    }

    #[test]
    fn the_dark_of_each_band_reads_on_its_ground() {
        let lum = |c: Color| {
            let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        for (&ground, &text) in PULL_GROUND.iter().zip(&PULL_T).chain(GRADE_GROUND.iter().zip(&GRADE_T)) {
            let (a, b) = (lum(Color::hex(ground, 1.0)), lum(Color::hex(text, 1.0)));
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(ratio >= 6.0, "{text:06x} on {ground:06x}: {ratio:.2}");
            assert!(1.05 / (a + 0.05) >= 1.44, "grade {ground:06x} blends into white");
            assert!((a + 0.05) / (lum(INK) + 0.05) >= 6.0, "ship on {ground:06x}");
            for base in [WHITE, HOVER, ME] {
                let faded = side::blend(base, Color::hex(ground, 1.0), 0.4);
                assert!((lum(faded) + 0.05) / (lum(SUNK_NAME) + 0.05) >= 4.5, "sunk on {ground:06x}");
            }
        }
    }

    struct LangReset(Lang);
    impl Drop for LangReset {
        fn drop(&mut self) {
            crate::lang::set(self.0);
        }
    }

    #[test]
    fn block_wan_says_how_well_it_is_known() {
        let _guard = LangReset(crate::lang::now());
        let all = [Dealt::Live(32_000.0), Dealt::After(300_000.0), Dealt::Floor(5_000.0), Dealt::Exact(0.0), Dealt::Unknown];
        for (lang, want) in [
            (Lang::Ja, ["≈32k", "≈300k", "5k+", "0k", "—"]),
            (Lang::En, ["≈32k", "≈300k", "5k+", "0k", "—"]),
            (Lang::Zh, ["≈3.2w", "≈30.0w", "0.5w+", "0.0w", "—"]),
            (Lang::Tw, ["≈3.2w", "≈30.0w", "0.5w+", "0.0w", "—"]),
        ] {
            crate::lang::set(lang);
            assert_eq!(all.map(block_wan), want, "{lang:?}");
        }
    }

    #[test]
    fn fig_dealt_d19_estimate_is_compact_and_fits_grid_column() {
        let _guard = LangReset(crate::lang::now());
        let mut b = super::super::tests::fixture();
        b.enemies.players[0].account_id = Some("200".into());
        let mut m = Model { battle: Some(b), ..Default::default() };
        super::super::tests::play(&mut m);
        m.did = vec![PlayerNow { account: 200, damage: 5_000.0, exact: false, ..Default::default() }];
        m.joint = Some(crate::battle::JointDisplay {
            rev: 1,
            active: true,
            lib_id: "test".into(),
            p: Some(0.55),
            display_p: Some(0.55),
            opening: Some(0.52),
            five: None,
            has_credit: true,
            curve: vec![],
            damage_est: vec![(200, 300_000)],
            d19_stop: None,
            ..Default::default()
        });
        let enemy = m.battle.as_ref().unwrap().enemies.players[0].clone();
        let figs = [Some(Fig::Dealt), Some(Fig::Dealt), Some(Fig::LiveXp), Some(Fig::Dealt), None, None];

        for (lang, want) in [(Lang::Zh, "≈30.0w"), (Lang::Tw, "≈30.0w"), (Lang::En, "≈300k"), (Lang::Ja, "≈300k")] {
            crate::lang::set(lang);
            let got = figure(&m, &enemy, Fig::Dealt).expect("Fig::Dealt");
            assert_eq!(got.0, want, "{lang:?} Fig::Dealt must be compact");
            assert!(matches!(got.1, Hue::Plain));

            let v = View {
                tab: Tab::Roster,
                size: (1060.0, 900.0),
                scale: 1.0,
                prefs: Prefs { lang, ape: true, figs, figs_live: Some(figs), ..Prefs::default() },
                ..View::default()
            };
            let p = super::super::page(&m, &Lists::default(), &v, &super::super::shots::Approx);
            let hits: Vec<(&str, f32, f32, f32)> = p
                .scene
                .items
                .iter()
                .filter(|i| i.id.0 == "e0")
                .filter_map(|i| match &i.kind {
                    Kind::Text { text, x, size, weight, align: Align::Right, .. } if text == want => {
                        let w = super::super::shots::Approx.width(text, Style::face(Font::Ui), *size, *weight);
                        Some((text.as_str(), *x, w, *size))
                    }
                    _ => None,
                })
                .collect();
            // Three Fig::Dealt slots: k=0 (GRID[0]=48), k=1 (GRID[1]=54), k=3 (GRID[0]=48, row 2).
            assert_eq!(hits.len(), 3, "{lang:?}: expected 3 un-truncated '{want}' cells in e0, got {hits:?}");
            for &(_, _, w, size) in &hits {
                assert!(w <= GRID[1], "{lang:?} size={size}: '{want}' width {w} exceeds max column");
            }
            // Slot 0 and slot 3 share column 0's right x, the outermost on their side, and must fit within GRID[0] = 48.0
            // without clipping.
            let max_x = hits.iter().map(|h| h.1).fold(f32::NEG_INFINITY, f32::max);
            let col0: Vec<_> = hits.iter().filter(|h| (h.1 - max_x).abs() < 0.5).collect();
            let col1: Vec<_> = hits.iter().filter(|h| (h.1 - max_x).abs() >= 0.5).collect();
            assert_eq!((col0.len(), col1.len()), (2, 1), "{lang:?}: {hits:?}");
            for h in &col0 {
                assert!(h.2 <= GRID[0], "{lang:?}: '{want}' width {} exceeds GRID[0]={}", h.2, GRID[0]);
            }
            assert!(col0.iter().all(|h| h.1 - h.2 >= col1[0].1 + GAP - 0.1), "{lang:?}: col0 overlaps col1: {hits:?}");
        }
    }

    #[test]
    fn localized_help_weak_link_threshold_matches_pull_constant() {
        let cut = (-PULL[0]).round() as i64;
        let files: [(&str, &str, [&str; 3]); 4] = [
            ("help.json", include_str!("../../assets/help.json"), ["团队短板", "大佬", "神佬"]),
            ("help-en.json", include_str!("../../assets/help-en.json"), ["Weak Link", "Unicum", "Super Unicum (strength)"]),
            ("help-ja.json", include_str!("../../assets/help-ja.json"), ["チームの穴", "ユニカム", "スパユニ"]),
            ("help-tw.json", include_str!("../../assets/help-tw.json"), ["團隊短板", "紫表", "頂尖紫表"]),
        ];
        for (name, raw, [label, boss, legend]) in files {
            let faq: Vec<super::super::help::Qa> = serde_json::from_str(raw).unwrap_or_else(|e| panic!("{name}: invalid JSON: {e}"));
            let row_prefix = format!("| {label} |");
            let line = faq[5]
                .a
                .lines()
                .find(|l| l.starts_with(&row_prefix))
                .unwrap_or_else(|| panic!("{name}: FAQ[5] missing '{row_prefix}' row"));
            // the three of a random battle go by the band and the account's battles, not by a pull
            for mark in [label, boss, legend] {
                assert!(faq[5].a.lines().any(|l| l.starts_with(&format!("| {mark} |")) && l.contains("300")), "{name}: {mark}");
            }
            let has_cut = line.contains(&format!("-{cut}")) || line.contains(&format!("−{cut}"));
            assert!(has_cut, "{name}: Weak Link row should reference -{cut}: {line}");
            assert!(!line.contains("-6") && !line.contains("−6"), "{name}: stale -6 threshold in Weak Link row: {line}");
        }
    }

    /// What is painted of the damage block in the row of `Hit::Player(enemy, i)`.
    fn block(p: &Page, enemy: bool, i: usize) -> Vec<Kind<Style>> {
        let row = p.hits.iter().find(|h| h.1 == Hit::Player(enemy, i)).unwrap().0;
        let at = p.tips.iter().find(|(r, k)| matches!(*k, "due" | "due_est" | "blame") && row.contains(r.x + 1.0, r.y + 1.0)).unwrap().0;
        let kinds = p.scene.items.iter().map(|i| &i.kind).filter(|k| match k {
            Kind::Fill { rect, .. } | Kind::Image { rect, .. } => *rect == at,
            Kind::Text { x, y, size, .. } => *size == 15.0 && at.contains(*x, *y + 8.0),
            _ => false,
        });
        kinds.cloned().collect()
    }

    /// User, 2026-12-23: "直接恢复颜色", of the battles that are over; while one runs a sunk player's block stays grey.
    #[test]
    fn a_sunk_players_block_gets_its_colour_back_once_the_battle_is_over() {
        use crate::view::tests::{fixture, play, Flat};
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        let b = m.battle.as_ref().unwrap();
        // a band, the picture of the top one, no band, 战犯; an enemy whose colour is only a guess
        let seats: Vec<(bool, usize, i64)> = [(false, 0), (false, 1), (false, 2), (false, 3), (true, 0)]
            .into_iter()
            .map(|(e, i)| (e, i, account(&if e { &b.enemies } else { &b.allies }.players[i]).unwrap()))
            .collect();
        let now = |n: usize, band, blame, exact| PlayerNow { account: seats[n].2, damage: 50_000.0, exact, band, blame, ..Default::default() };
        let alive = vec![
            now(0, Some(3), None, true),
            now(1, Some(7), None, true),
            now(2, None, None, true),
            now(3, Some(0), Some((500.0, 60_000.0)), true),
            now(4, Some(4), None, false),
        ];
        let sunk: Vec<_> = alive.iter().map(|d| PlayerNow { sunk: Some(200.0), ..d.clone() }).collect();
        m.named = vec![Some(1.0), Some(0.0)];
        let grey = |k: &[Kind<Style>]| k.iter().any(|k| matches!(k, Kind::Fill { color, .. } if *color == SUNK));
        let mut past = Model { battle: m.battle.clone(), past: Some((None, Some(600.0))), named: m.named.clone(), ..Default::default() };
        // 海猴式 and 自定义, whose lesser players have one line
        for ape in [true, false] {
            let v = View { tab: Tab::Roster, size: (1060.0, 1500.0), prefs: Prefs { ape, ..Default::default() }, ..Default::default() };
            let page = |m: &Model| super::super::page(m, &Lists::default(), &v, &Flat);
            (m.ended, m.did) = (false, sunk.clone());
            let p = page(&m);
            for &(e, i, _) in &seats {
                assert!(grey(&block(&p, e, i)), "running, ape {ape}, {e} {i}: {:?}", block(&p, e, i));
            }
            m.ended = true;
            for (state, m) in [("just ended", &mut m), ("history", &mut past)] {
                m.did.clone_from(&alive);
                let with = page(m);
                m.did.clone_from(&sunk);
                let p = page(m);
                for &(e, i, _) in &seats {
                    let got = block(&p, e, i);
                    assert!(got.len() >= 2 && !grey(&got), "{state}, ape {ape}, {e} {i}: {got:?}");
                    assert_eq!(got, block(&with, e, i), "{state}, ape {ape}, {e} {i}");
                }
                assert!(block(&p, false, 3).iter().any(|k| matches!(k, Kind::Fill { color, .. } if *color == THEM)), "{state}: 战犯 on red");
                // the row still says who sank
                let struck = p.scene.items.iter().filter(|i| matches!(i.kind, Kind::Styled { style, color, .. } if style.strike && (color == DEAD || color == SUNK_NAME))).count();
                assert_eq!(struck, seats.len(), "{state}, ape {ape}");
            }
        }
    }

    #[test]
    fn wide_roster_gives_the_extra_width_to_the_three_stat_columns() {
        use crate::view::tests::{fixture, Flat};
        for live in [false, true] {
            let m = Model {
                battle: Some(fixture()),
                did: if live { vec![PlayerNow::default()] } else { vec![] },
                ..Default::default()
            };
            let mut last = 0.0;
            for width in [1060.0, 1450.0, 1920.0] {
                let v = View { tab: Tab::Roster, size: (width, 900.0), ..View::default() };
                let p = super::super::page(&m, &Lists::default(), &v, &Flat);
                let centre = (width + SIDE) / 2.0;
                let mut spread = 0.0;
                for (enemy, row) in [(false, "a0"), (true, "e0")] {
                    let cell = p.hits.iter().find(|h| h.1 == Hit::Player(enemy, 0)).unwrap().0;
                    let edge = if enemy { width - cell.right() } else { cell.x - SIDE };
                    assert!(edge < 45.0, "{width}: unused outer space {edge}");
                    let inner = if enemy { cell.x } else { cell.right() };
                    assert!(((inner - centre).abs() - 10.0).abs() < 0.1);
                    let mut ends = Vec::new();
                    for label in ["船场次", "船胜率", "船场均"] {
                        let x = p.scene.items.iter().find_map(|i| match &i.kind {
                            Kind::Text { text, x, .. } if text == label && (*x > centre) == enemy => Some(*x),
                            _ => None,
                        }).unwrap();
                        assert!(p.scene.items.iter().any(|i| i.id.0 == row && matches!(
                            i.kind, Kind::Text { x: at, align: Align::Right, .. } if at == x
                        )));
                        ends.push(x);
                    }
                    let span = (ends[2] - ends[0]).abs();
                    assert!(span > last, "{width}: {ends:?} did not spread out");
                    spread = span;
                }
                last = spread;
            }
        }
    }

    #[test]
    fn full_ship_win_rate_keeps_the_percent_sign_at_default_width() {
        let m = Model { battle: Some(super::super::tests::fixture()), ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), ..View::default() };
        let page = super::super::page(&m, &Lists::default(), &v, &super::super::shots::Approx);
        assert!(page.scene.items.iter().any(|i| i.id.0 == "e0" && matches!(&i.kind, Kind::Text { text, .. } if text == "100.0%")));
    }

    #[test]
    fn outer_pull_shows_both_teams_own_signed_points_and_missing_values() {
        use crate::view::tests::{fixture, Flat};
        use radar_core::live::divisions::PlayerPull;
        let b = fixture();
        let mut m = Model { battle: Some(b.clone()), ..Default::default() };
        m.frame.get_or_insert_with(Default::default).pulls = vec![
            PlayerPull { account: account(&b.allies.players[0]).unwrap(), points: 12.5 },
            PlayerPull { account: account(&b.allies.players[1]).unwrap(), points: 6.7 },
            PlayerPull { account: account(&b.enemies.players[0]).unwrap(), points: -9.4 },
            PlayerPull { account: account(&b.allies.players[3]).unwrap(), points: 0.3 },
        ];
        for ape in [true, false] {
            for width in [1060.0, 840.0, 560.0] {
                let v = View { tab: Tab::Roster, size: (width, 1800.0), prefs: Prefs { ape, ..Default::default() }, ..Default::default() };
                let page = super::super::page(&m, &Lists::default(), &v, &Flat);
                for (enemy, i, value) in [(false, 0, "+12.5"), (false, 1, "+6.7"), (true, 0, "-9.4"), (false, 3, "–"), (true, 4, "–")] {
                    let row = page.hits.iter().find(|h| h.1 == Hit::Player(enemy, i)).unwrap().0;
                    let x = if enemy && !is_compact(v.size) { row.x + row.w - 22.0 } else { row.x + 22.0 };
                    assert!(page.scene.items.iter().any(|item| matches!(&item.kind,
                        Kind::Text { text, x: at, y, align: Align::Center, .. } if text == value && (*at - x).abs() < 3.0 && row.contains(*at, *y + 5.0)
                    )), "{width} ape={ape} missing {value}");
                }
            }
        }
    }

    #[test]
    fn contribution_cell_uses_the_original_eight_bands_at_their_lower_bounds() {
        use crate::view::tests::{fixture, Flat};
        use radar_core::live::divisions::PlayerPull;
        let b = fixture();
        let account = account(&b.allies.players[0]).unwrap();
        let mut m = Model { battle: Some(b), ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), ..View::default() };
        for (points, hex) in [(-9.0, 0xff9998), (-8.0, 0xffb465), (-4.0, 0xf6d549), (-1.5, 0xc9d2dd),
                              (1.5, 0x9bdb72), (4.0, 0x65d1e9), (8.0, 0xce9cf9), (12.0, 0xa887ff)] {
            m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points }];
            let page = super::super::page(&m, &Lists::default(), &v, &Flat);
            let row = page.hits.iter().find(|h| h.1 == Hit::Player(false, 0)).unwrap().0;
            assert!(page.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { rect, color, .. }
                if rect.contains(row.x + 22.0, row.y + 12.0) && color == Color::hex(hex, 1.0))), "{points}");
        }
    }

    /// Both teams' columns run alike outwards from the centre line, each figure under its head (issue 15).
    #[test]
    fn the_figures_are_mirrored_about_the_centre_line() {
        let mut b = super::super::tests::fixture();
        // the same man on both sides
        let line = RankLine { battles: 100.0, wins: 55.0, damage: 6e6, xp: 1.4e5 };
        b.allies.players[0].ranked = Some(Ranked {
            solo: line,
            rank: line,
            ship: Some(RankBlend { win_rate: 52.0, damage: 61_000.0, xp: 1500.0, rank_battles: 8.0, solo_battles: 20.0 }),
            league: Some(League { league: 1, battles: 120.0, wins: 65.0 }),
            seasons: vec![],
            eq: Some(RankEquiv { win_rate: Some(53.0), pr: Some(1450.0), score: Some(1500.0), ship_win_rate: Some(51.5), xp: Some(1100.0) }),
        });
        b.enemies.players[0] = Player { account_id: b.enemies.players[0].account_id.clone(), is_self: false, ..b.allies.players[0].clone() };
        let before = Model { battle: Some(b.clone()), ..Default::default() };
        let live = Model { battle: Some(b.clone()), did: vec![PlayerNow::default()], ..Default::default() };
        let ranked = Model { battle: Some(Battle { mode: "ranked".into(), ..b }), ..Default::default() };
        let random = ["船场次", "船胜率", "船场均"];
        for (m, heads, middle) in [(before, random, "评分"), (live, random, "本局"), (ranked, ["场次", "胜率", "场均"], "评分")] {
            // At 1148 each column has exactly its nominal GRID width.
            let v = View { tab: Tab::Roster, size: (1148.0, 900.0), scale: 1.0, ..View::default() };
            let p = super::super::page(&m, &super::super::Lists::default(), &v, &super::super::tests::Flat);
            // (text, x) of what ends at x, in the row `id` or anywhere
            let ends = |id: Option<&str>| -> Vec<(&str, f32)> {
                let of = |i: &&Item<Style>| id.is_none_or(|id| i.id.0 == id);
                p.scene.items.iter().filter(of).filter_map(|i| if let Kind::Text { text, x, align: Align::Right, .. } = &i.kind { Some((text.as_str(), *x)) } else { None }).collect()
            };
            // a head's x on our side and on theirs
            let pair = |mut xs: Vec<f32>, name: &str| -> [f32; 2] {
                xs.sort_by(f32::total_cmp);
                xs.try_into().unwrap_or_else(|xs| panic!("{name} on each side once: {xs:?}"))
            };
            let at = heads.map(|h| pair(ends(None).into_iter().filter(|t| t.0 == h).map(|t| t.1).collect(), h));
            let centres = p.scene.items.iter().filter_map(|i| if let Kind::Text { text, x, align: Align::Center, .. } = &i.kind { (text == middle).then_some(*x) } else { None });
            let twice: f32 = pair(centres.collect(), middle).iter().sum();
            for (k, [ours, theirs]) in at.into_iter().enumerate() {
                // text ends 5 short of its column's right edge
                let (left, right) = (theirs + 5.0 - GRID[k], ours + 5.0);
                assert!((left + right - twice).abs() < 0.1, "{middle}: {} is not mirrored: {at:?} about {}", heads[k], twice / 2.0);
            }
            let under = |id: &str, side: usize| at.map(|x| ends(Some(id)).into_iter().filter(|t| (t.1 - x[side]).abs() < 0.1).map(|t| t.0).collect::<Vec<_>>());
            let (ours, theirs) = (under("a0", 0), under("e0", 1));
            assert!(ours.iter().all(|c| c.len() == 2), "{middle}: two lines under each head: {ours:?}");
            assert_eq!(ours, theirs, "{middle}: the same man's figures under the same heads");
        }
    }

    /// 录像回放 dragged back into the battle is a running one again.
    #[test]
    fn a_replay_inside_the_battle_keeps_the_sunk_grey() {
        let mut p = crate::view::tests::replayed();
        let mut settled = p.frames.last().unwrap().clone();
        (settled.live.p, settled.live.sec) = (None, None);
        p.frames.push(settled);
        p.at = 400.0;
        assert!(greyed(&p.model(), true) && !greyed(&p.model(), false));
        p.at = p.end;
        assert!(!greyed(&p.model(), true));
    }

    #[test]
    fn p20_controls_tint_hover_and_tags_across_layouts_and_demotes_p13_boss() {
        use radar_core::live::divisions::PlayerPull;
        let sample_displays = [240u32, 650, 900, 1400, 1920, 2250, 2600];
        for (ape, size) in [(true, (1060.0, 1200.0)), (false, (1060.0, 1200.0)), (true, (560.0, 1600.0))] {
            for band in 0..7 {
                let mut b = crate::view::tests::fixture();
                b.mode = "pvp".into();
                // Even if p13 says Deep Purple Boss, p20 band & display must win completely.
                b.allies.players[4].p13 = Some(radar_core::p13::Card { value: 0.80, band: 6, tag: Some(Tag::Boss) });
                b.allies.players[4].p20 = Some(radar_core::p20::Card { band, display: sample_displays[band] });
                b.allies.players[4].overall.as_mut().unwrap().battles = 300.0;
                let account = b.allies.players[4].account_id.as_ref().unwrap().parse().unwrap();
                let rated = b.allies.players[4].name.clone();
                let mut m = Model { battle: Some(b), ..Default::default() };
                m.frame = Some(Live {
                    pulls: vec![PlayerPull { account, points: if band < 3 { 14.0 } else { -14.0 } }],
                    streamer: vec![(account, "Player_042".into())],
                    ..Default::default()
                });
                let p = super::super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size, prefs: Prefs { ape, ..Default::default() }, ..View::default() }, &crate::view::tests::Flat);
                let blocks: Vec<Color> = p.scene.items.iter().filter_map(|i| match i.kind {
                    Kind::Fill { radius: 6.0, color, .. } if color != ME && i.id.0.starts_with('a') => Some(color),
                    _ => None,
                }).collect();
                assert_eq!(blocks, [Color::hex(GRADE_GROUND[band], 0.4)], "ape={ape} size={size:?} band={band}");
                let (x, y) = p.scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match &i.kind {
                    Kind::Text { text, x, y, .. } if !text.is_empty() && rated.starts_with(text.trim_end_matches('…')) => Some((x + 2.0, y - 4.0)),
                    _ => None,
                }).unwrap();
                let over = super::super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size, prefs: Prefs { ape, ..Default::default() }, tip: Some((x, y)), ..View::default() }, &crate::view::tests::Flat);
                let said: String = over.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
                let want = format!("实力分 {}，", int(Some(sample_displays[band] as f64)));
                assert!(said.starts_with(&want), "want {want}, got {said}");
                // Streamer mode keeps the same P20 tint and hover score while renaming the player.
                let streamed = super::super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size, prefs: Prefs { ape, streamer: true, ..Default::default() }, ..View::default() }, &crate::view::tests::Flat);
                let streamed_blocks: Vec<Color> = streamed.scene.items.iter().filter_map(|i| match i.kind {
                    Kind::Fill { radius: 6.0, color, .. } if color != ME && i.id.0.starts_with('a') => Some(color),
                    _ => None,
                }).collect();
                assert_eq!(streamed_blocks, blocks);
                assert!(streamed.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text == "Player_042")));
            }
        }
    }

    #[test]
    fn p20_tags_and_legacy_p13_compatibility() {
        let mut b = crate::view::tests::fixture();
        b.mode = "pvp".into();
        let mut base = b.allies.players[1].clone();
        (base.flags, base.is_self, base.status) = (Flags::default(), false, "ready".into());
        base.overall.as_mut().unwrap().battles = 300.0;
        let m = Model { battle: Some(b), ..Default::default() };

        // P13 Deep Purple demoted to P20 Blue (2098) or Gray (1679): old 神佬 tag must disappear.
        for (band, display) in [(4, 2098), (3, 1679)] {
            let demoted = Player {
                p13: Some(radar_core::p13::Card { value: 0.72, band: 6, tag: Some(Tag::Boss) }),
                p20: Some(radar_core::p20::Card { band, display }),
                ..base.clone()
            };
            assert!(tags_in(&m, &demoted).is_empty());
            assert!(!is_boss(&m, &demoted) && !is_weak(&m, &demoted));
        }

        // 299 vs 300 battles eligibility and bands 0/5/6.
        for (band, display, want) in [(0, 400, "团队短板"), (5, 2250, "大佬"), (6, 2600, "神佬")] {
            let mut p = Player { p20: Some(radar_core::p20::Card { band, display }), ..base.clone() };
            assert_eq!(tags_in(&m, &p), [want]);
            p.overall.as_mut().unwrap().battles = 299.0;
            assert!(tags_in(&m, &p).is_empty());
            // Changing account PR alone never alters P20 tags or ground.
            let mut diff_pr = Player { p20: Some(radar_core::p20::Card { band, display }), ..base.clone() };
            diff_pr.overall.as_mut().unwrap().pr = Some(500.0);
            assert_eq!(tags_in(&m, &diff_pr), [want]);
            assert_eq!(ground(&m, &diff_pr).map(|(g, t, _)| (g, t)), Some((GRADE_GROUND[band], GRADE_T[band])));
        }

        // super_boss priority, novice, is_self, afk_bot, hidden deserialization stripping.
        let p6 = Player { p20: Some(radar_core::p20::Card { band: 6, display: 2600 }), ..base.clone() };
        assert_eq!(tags_in(&m, &Player { flags: Flags { super_boss: true, ..Flags::default() }, ..p6.clone() }), ["超级大佬"]);
        assert_eq!(tags_in(&m, &Player { flags: Flags { novice: true, ..Flags::default() }, ..p6.clone() }), ["新手"]);
        assert!(tags_in(&m, &Player { is_self: true, ..p6.clone() }).is_empty());
        assert_eq!(tags_in(&m, &Player { flags: Flags { afk_bot: true, ..Flags::default() }, ..p6 }), ["脚本"]);

        // Hidden JSON deserialization clears both p13 and p20.
        let mut raw_json: serde_json::Value = serde_json::from_str(include_str!("../../../../ui/fixtures/battle-with-win.json")).unwrap();
        raw_json["allies"]["players"][1]["p13"] = serde_json::json!({ "value": 0.8, "band": 6, "tag": "Boss" });
        raw_json["allies"]["players"][1]["p20"] = serde_json::json!({ "band": 6, "display": 2600 });
        raw_json["allies"]["players"][1]["status"] = serde_json::json!("hidden");
        let parsed: Battle = serde_json::from_value(raw_json).unwrap();
        assert!(parsed.allies.players[1].p13.is_none() && parsed.allies.players[1].p20.is_none());

        // Legacy battle with only p13 keeps p13 ground, hover score, and tags; neither p13 nor p20 -> unrated.
        let legacy_only = Player {
            p13: Some(radar_core::p13::Card { value: 0.8, band: 6, tag: Some(Tag::Boss) }),
            p20: None,
            ..base.clone()
        };
        assert_eq!(tags_in(&m, &legacy_only), ["神佬"]);
        assert_eq!(ground(&m, &legacy_only).map(|(g, t, _)| (g, t)), Some((GRADE_GROUND[6], GRADE_T[6])));
        let unrated = Player { p13: None, p20: None, ..base };
        assert!(tags_in(&m, &unrated).is_empty() && ground(&m, &unrated).is_none());

        // Non-random mode ignores p20 and uses PULL.
        let mut ranked_b = crate::view::tests::fixture();
        ranked_b.mode = "ranked".into();
        let ranked_m = Model { battle: Some(ranked_b), ..Default::default() };
        assert!(!random(&ranked_m));
        assert!(ground(&ranked_m, &legacy_only).is_none());
    }
}
