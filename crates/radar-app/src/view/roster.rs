//! 阵容: the two teams side by side, each player on two lines, their scores face to face on the centre line (user,
//! 2026-12-16: the 「中轴」 layout); a click opens that player under his row.
mod lane;
use super::*;
use lane::Cell;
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
/// The damage bands, dealt against due from far below to far above, as text on white, the same way.
const BT: [u32; 7] = [0xcf3030, 0xc25400, 0x8f6b00, 0x24804a, 0x2368b8, 0x7c42c4, 0x47208c];
/// The same as a ground (`pill`), dark enough for white text.
const BLOCK: [u32; 7] = [0xcf3030, 0xe7781b, 0xd9a800, 0x24804a, 0x226fc2, 0x8a4ed6, 0x47208c];
/// A pull (points a 50:50 battle moves): where its colours start. `grade` has the green from 1.5 to 4 with the grey.
const PULL: [f64; 7] = [-8.0, -4.0, -1.5, 1.5, 4.0, 8.0, 12.0];
/// The seven bands of 个人实力 and of a player's pull alike (user, 2026-12-30: "胜率贡献染色规则和玩家染色规则一致,不显示绿色"): the
/// ground, deeper and brighter since 2026-12-22 ("那个背景颜色再深+亮眼一些"). The grey of the middle one is never drawn
/// ("灰色部分一律无染色").
pub(super) const GRADE_GROUND: [u32; 7] = [0xff9998, 0xffb465, 0xf6d549, 0xc9d2dd, 0x65d1e9, 0xce9cf9, 0xa887ff];
/// Dark ink on each band, at least 6:1.
pub(super) const GRADE_T: [u32; 7] = [0x67101b, 0x662600, 0x4c3700, 0x303f50, 0x003e4c, 0x431575, 0x200550];
const PLAIN: usize = 3;
/// A bar or a stripe that stands for nothing.
const STEEL: Color = Color::hex(0x868d94, 1.0); // no hue: the dark theme would take it for a colour

/// 海猴式's division badges, on colours none of which is on the pull scale, so a badge never reads as a pull.
const DIVC: [u32; 4] = [0xd6336c, 0x495057, 0x3b5bdb, 0x8b5e34];
/// The user's own row: a pale green ground and a green line round it.
const ME: Color = Color::hex(0xeef5f1, 1.0);
/// The usual pale grey vanishes on a faded coloured block.
const SUNK_NAME: Color = Color::hex(0x495360, 1.0);
/// The block of a sunk player while the battle runs: a grey white text still reads on.
pub(super) const SUNK: Color = Color::hex(0x6b737b, 1.0);

const ROW: f32 = 46.0;
/// A player who is not key in the 简约 roster: one line.
const SHORT: f32 = 26.0;
/// The line that names a division, and the strip that names them all where they are not together.
const TITLE: f32 = 18.0;
/// The space under one.
const UNDER: f32 = 8.0;
const STRIP: f32 = 24.0;
/// Reserve the same space before and during battle, even for rows beside a division stripe.
const NAME_BLOCK: f32 = 130.0;
const STRIPE: f32 = 4.0;
const DAMAGE: f32 = 54.0;
pub(super) const PULL_W: f32 = 44.0;
const TIER_W: f32 = 30.0;
const SOFT: Color = Color::hex(0x3d4650, 1.0);
const LABEL: Color = Color::hex(0x6b747d, 1.0);
const DIVIDER: Color = Color::hex(0xe3e6ea, 1.0);
const SEPARATOR: Color = Color::hex(0xe5e8eb, 1.0);
/// The lines under the heads and between the teams.
const RULE: Color = Color::hex(0xd9dde1, 1.0);
const TIER: Color = Color::hex(0x8a929b, 1.0);
/// A good score; also the 转生 tag: not a beginner, not a star.
const GOOD: Color = Color::hex(0x2f8000, 1.0);
const BOSS: Color = Color::hex(0x793db6, 1.0);
const LEGEND: Color = Color::hex(0x582b80, 1.0);
/// Below this many battles on the ship, its win rate and average damage stay ungraded (the ranked presentation has its own sample rule).
const SHIP_MIN_BATTLES: f64 = 20.0;

/// Only the foregrounds used by graded figures. Identical RGBs on other
/// surfaces still go through the dark theme (notably the two wind colours).
pub(super) fn rating_ink(rgb: u32) -> bool {
    LT.contains(&rgb)
}

fn lt(l: Option<usize>) -> Color {
    l.map_or(SOFT, |l| Color::hex(LT[l], 1.0))
}

/// A score in the colour of its level, of the eight.
pub(super) fn score_color(score: f64) -> Color {
    lt(level(Some(score), &PR))
}

/// A pull's band of the seven.
fn grade(points: f64) -> usize {
    let l = level(Some(points), &PULL).unwrap_or(PLAIN);
    if l > PLAIN { l - 1 } else { l }
}

/// A division as the roster draws it: its members (indices into the team), its pull, its record and kind, and its 核心.
struct Division {
    members: Vec<usize>,
    pull: f64,
    record: Option<f64>,
    kind: &'static str,
    core: Option<usize>,
}
impl Division {
    /// 大佬车 purple, 玩具车 red, 普通车 in plain ink (user, 2026-12-30: "普通车和大佬车的区分度在哪里").
    fn ink(&self) -> Color {
        match self.kind {
            "大佬车" => BOSS,
            "玩具车" => Color::hex(LT[0], 1.0),
            _ => SOFT,
        }
    }
    fn name(&self) -> String {
        format!("{}人{}", self.members.len(), self.kind)
    }
    /// Its own two figures against the marks that sort the divisions.
    fn tip(&self, pen: &mut Pen, r: Rect) {
        let [boss, boss_wr, toy, toy_wr] = radar_core::live::divisions::cuts(self.members.len());
        let said = format!(
            "整车分量 {:+.1}，成员平均组队胜率 {}。{}人车：分量 {boss:+} 以上且组队胜率 {boss_wr}% 以上是大佬车；分量 {toy:+} 以下或组队胜率不到 {toy_wr}% 是玩具车；其余是普通车。",
            self.pull,
            pct(self.record, 1),
            self.members.len(),
        );
        pen.say(r, "division_kind", Words::Text(said), false, 0.0);
    }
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
            Division { members, pull: d.points, record: d.record, kind, core: d.core.and_then(seat) }
        })
        .filter(|d| d.members.len() > 1)
        .collect();
    out.sort_by(|a, b| b.pull.total_cmp(&a.pull));
    out
}
fn pull(m: &Model, p: &Player) -> Option<f64> {
    let account = account(p)?;
    m.frame.as_ref()?.pulls.iter().find(|x| x.account == account).map(|x| x.points)
}

/// The battle runs or has run: the centre has the damage, no longer 评分.
pub(super) fn begun(m: &Model) -> bool {
    // The first running frame can precede the damage records. Keep the six optional figures on their own schedule.
    let past_started = m.past.is_some_and(|(r, d)| r.is_some() || d.is_some()) || (m.past.is_some() && (!m.playing || m.playing_started));
    m.ended || past_started || match &m.frame {
        Some(f) if f.sec.is_some() || f.stage == Some(0) => true,
        Some(f) if matches!(f.stage, Some(1 | 2)) => false,
        _ => !m.did.is_empty(),
    }
}
/// The base experience is known, and it tells the players apart: one side of a clan battle all has the same.
pub(super) fn settled(m: &Model, b: &Battle) -> bool {
    b.mode != "clan" && m.did.iter().any(|d| d.xp.is_some())
}

/// 阵容: both teams, ours on the left (or stacked Allies above Enemies when `is_compact`). Returns the bottom.
pub(super) fn roster(pen: &mut Pen, m: &Model, b: &Battle, notes: Option<&Notes>, v: &View, top: f32) -> f32 {
    // Keep the centre figures together. Only the roster stacks when two short rows no
    // longer fit beside the sidebar. The rest of the window still uses is_compact.
    let available = pen.pane.1 - pen.pane.0;
    let allies_only = b.allies_only();
    let live = begun(m);
    let has_did = !m.did.is_empty();
    let ranked = b.mode == "ranked";
    let settled = settled(m, b);
    let slots = parts_now(&v.prefs, has_did, settled, ranked);
    let bare: Vec<Slot> = slots.iter().copied().filter(|s| !lane::yields(s)).collect();
    let stacked = allies_only || is_compact(v.size) || available < 2.0 * lane::least(&bare) + 16.0;
    let budget = if stacked { available - 8.0 } else { (available - 16.0) / 2.0 };
    let lane = lane::fit(slots, available, budget, stacked, allies_only, if live { DAMAGE } else { 50.0 });
    let (half, roomy) = (lane.half, lane.cells.iter().any(|c| lane::yields(&c.slot)));
    let lone = [false, true].map(|short| lone(pen, m, b, v, &lane, short));
    let pair = pair(pen, m, b, v, &lane);
    let gap = (available - 2.0 * half - 8.0).clamp(8.0, 20.0);
    let centre = (pen.pane.0 + pen.pane.1) / 2.0;
    let left = centre - if stacked { half / 2.0 } else { half + gap / 2.0 };
    let right = centre + gap / 2.0;
    let card = pen.card(top);
    let mut y = top + 10.0;
    // in the game's order again while the column it is sorted by is not there: no head would say why it is not
    let sort = v.prefs.sort.filter(|(by, _)| roomy && match by {
        SortBy::Fig(f) => lane.cells.iter().any(|c| matches!(c.slot, Slot::Figs([a, b]) if a == Some(*f) || b == Some(*f) && !v.prefs.one)),
        SortBy::Pull => lane.cells.iter().any(|c| c.slot == Slot::Pull),
        SortBy::Centre => lane.cells.iter().any(|c| c.slot == Slot::Middle),
    });
    let order = v.order.filter(|_| sort.is_some());
    // sorted, everyone goes by the figure alone (user, 2026-12-30: "排序时用拆分车队的显示方式")
    let together = v.prefs.together() && sort.is_none();
    let sides: Vec<Side> = [(false, &b.allies), (true, &b.enemies)]
        .into_iter()
        .filter(|(enemy, _)| !(*enemy && allies_only))
        .map(|(enemy, team)| {
            let most = team.players.iter().filter_map(|p| did(m, p)?.xp).fold(0.0, f64::max);
            let x = if enemy && !stacked { right } else { left };
            let c = Column { x, w: half, enemy, mirror: enemy && !stacked, roomy, cells: &lane.cells, extra: lane.extra, lone, pair, live, has_did, ranked, most: if settled { most } else { 0.0 }, sort, places: order.map(|o| o.places[usize::from(enemy)]) };
            let opening = if enemy && m.random() { Opening::current(m, b) } else { None };
            Side { team, divs: divisions(m, &team.players, enemy), opening, c }
        })
        .collect();
    let strip = if !together && sides.iter().any(|s| !s.divs.is_empty()) { STRIP } else { 0.0 };
    let heads = 28.0 + if roomy { 32.0 } else { 0.0 };
    if stacked {
        for (k, s) in sides.iter().enumerate() {
            if k > 0 {
                y += 12.0;
                pen.fill(left, y, half, 1.0, 0.0, DIVIDER);
                y += 10.0;
            }
            head(pen, m, v, s, y);
            y += heads;
            pen.fill(left, y, half, 1.0, 0.0, RULE);
            y += 1.0;
            let apart = if !s.divs.is_empty() { STRIP } else { 0.0 };
            if strip > 0.0 && apart > 0.0 {
                division_strip(pen, v, s, y);
                y += apart;
            }
            let first = y;
            for part in parts(m, s, &[], together) {
                y = rows(pen, m, b, v, notes, s, &part, y, y == first).0;
            }
            // the heads of the team below stay where they are too, sorted or not
            if k == 0 && v.prefs.together() {
                let titles = (TITLE + UNDER) * parts(m, s, &[], true).iter().filter(|p| p.line).count() as f32;
                y += titles.max(apart) - if together { titles } else { apart };
            }
        }
        let bottom = y + 10.0;
        pen.grow(card, bottom - top);
        return bottom;
    }
    for s in &sides {
        head(pen, m, v, s, y);
    }
    y += heads;
    for x in [left, right] {
        pen.fill(x, y, half, 1.0, 0.0, RULE);
    }
    y += 1.0;
    let rule = y;
    if strip > 0.0 {
        sides.iter().for_each(|s| division_strip(pen, v, s, y));
        y += strip;
    }
    // Each division starts level with the other team's (user, 2026-12-30: "把对面也添加填充行列,强行对齐"). What an opened
    // player takes moves his own side only.
    let mut opened = [0.0; 2];
    let mut at = y;
    let both = [parts(m, &sides[0], &sides[1].divs, together), parts(m, &sides[1], &sides[0].divs, together)];
    for k in 0..both[0].len().max(both[1].len()) {
        let mut next = at;
        for (n, s) in sides.iter().enumerate() {
            let Some(part) = both[n].get(k) else { continue };
            let (bottom, drawer) = rows(pen, m, b, v, notes, s, part, at + opened[n], k == 0);
            opened[n] += drawer;
            next = next.max(bottom - opened[n]);
        }
        at = next;
    }
    let mut bottom = at + opened[0].max(opened[1]);
    // the centre line between the teams, under the heads
    pen.fill(centre, rule, 1.0, bottom - rule, 0.0, RULE);
    bottom += 10.0;
    pen.grow(card, bottom - top);
    bottom
}

/// The parts of a row for this battle. A ranked one has three columns of its own where the picked ones start. Once a
/// battle is settled the battles played make room for the base experience he got, after the other figures (user,
/// 2026-12-30: "把获得的裸经验进行列出来,缩减掉场次列"), unless the user has a place for it or a row of his own for then
/// (`Prefs::row_settled`). layout.html `settle` does the same.
pub(super) fn parts_now(prefs: &Prefs, live: bool, settled: bool, ranked: bool) -> Vec<Slot> {
    let own = prefs.row_settled().filter(|_| settled);
    let as_is = own.is_some() && !ranked;
    let mut slots = own.unwrap_or_else(|| prefs.row(live));
    if as_is {
        return slots;
    }
    if ranked && let Some(at) = slots.iter().position(Slot::is_figs) {
        slots.retain(|s| !s.is_figs());
        slots.splice(at..at, [Slot::Figs([None; 2]); 3]); // `Seat::ranked`
    }
    let placed = slots.iter().any(|s| matches!(s, Slot::Figs(f) if f.contains(&Some(Fig::LiveXp))));
    if settled && !placed && let Some(last) = slots.iter().rposition(Slot::is_figs) {
        slots.insert(last + 1, Slot::Figs([Some(Fig::LiveXp), None]));
        if ranked {
            slots.remove(last - 2);
        } else {
            for s in &mut slots {
                if let Slot::Figs(f) = s {
                    *f = f.map(|f| f.filter(|f| !matches!(f, Fig::ShipBattles | Fig::Battles)));
                }
            }
            slots.retain(|s| *s != Slot::Figs([None; 2]));
        }
    }
    slots
}

/// The size of the numbers that have a column to themselves, the centre's and the base experience among them (user,
/// 2026-12-31: "单列的数字大小保持一致吧，不要突出伤害了"), in one-line rows (`short`) or the others: the largest that every
/// one of them fits at, so that they are all alike. 100.0% shrinks alone (`fitting`): one battle on a ship is not
/// to make the others small. After a column of two it keeps 4 px more off them: 「62.1%15.7w」 read as one number.
fn lone(pen: &Pen, m: &Model, b: &Battle, v: &View, lane: &lane::Lane, short: bool) -> f32 {
    let large = if short { 14.0 } else { 18.0 } + (lane.extra / 24.0).clamp(0.0, 2.0);
    // the base experience goes by four digits, and keeps off the damage where that is on the left
    let xp = |k: usize| lane.cells[k].slot == Slot::Figs([Some(Fig::LiveXp), None]);
    let room = |k: usize| {
        let close = !short && k > 0 && matches!(lane.cells[k - 1].slot, Slot::Figs([Some(_), Some(_)]));
        lane.cells[k].w - lane.extra / 2.0 - if xp(k) { 3.0 } else if close { 4.0 } else { 0.0 }
    };
    lane.cells
        .iter()
        .enumerate()
        .filter_map(|(k, c)| match c.slot {
            Slot::Figs([Some(f), None]) => Some((k, f)),
            Slot::Figs([Some(f), _]) if short => Some((k, f)),
            Slot::Figs([None, Some(f)]) if !short => Some((k, f)),
            _ => None,
        })
        .flat_map(|(k, f)| b.everyone().filter_map(move |p| Some((k, figure(m, p, f, v.prefs.score)?.1))))
        .filter(|(_, text)| text != "100.0%")
        .map(|(k, text)| fitting(pen, if xp(k) { "0,000" } else { &text }, large, room(k)))
        .fold(large, f32::min)
}
/// The sizes of line one and two of the columns with a figure on each, by the same rule: every column of a line alike
/// (user, 2026-12-30: "整列是统一的").
fn pair(pen: &Pen, m: &Model, b: &Battle, v: &View, lane: &lane::Lane) -> [f32; 2] {
    let growth = (lane.extra / 24.0).clamp(0.0, 2.0);
    [(0, 13.0 + growth), (1, 11.5 + growth)].map(|(line, large)| {
        lane.cells
            .iter()
            .filter_map(|c| if let Slot::Figs([Some(a), Some(b)]) = c.slot { Some((c, [a, b][line])) } else { None })
            .flat_map(|(c, f)| b.everyone().filter_map(move |p| Some((c, figure(m, p, f, v.prefs.score)?.1))))
            .filter(|(_, text)| text != "100.0%")
            .map(|(c, text)| fitting(pen, &text, large, c.w - lane.extra / 2.0))
            .fold(large, f32::min)
    })
}
fn is_num_text(s: &str) -> bool {
    !s.chars().any(|c| c >= '\u{2e80}')
}
fn fitting(pen: &Pen, text: &str, size: f32, room: f32) -> f32 {
    let width = pen.width(text, (size, 700, INK));
    if width > room { (size * (room - 0.5) / width).max(10.5) } else { size }
}
fn fitting_num(pen: &Pen, text: &str, size: f32, room: f32) -> f32 {
    let width = pen.num_wide(text, (size, 700, INK));
    if width > room { (size * (room - 0.5) / width).max(10.5) } else { size }
}

/// A team as the roster draws it.
struct Side<'a> {
    team: &'a Team,
    divs: Vec<Division>,
    opening: Option<Opening<'a>>,
    c: Column<'a>,
}

/// Rows of a team that start level with the other team's: a division under the line naming it, or that line left empty
/// where this team has no such division; then single players beside the longer division of the other.
struct Part {
    title: Option<usize>,
    line: bool,
    /// How many of `rows` are of the division.
    members: usize,
    rows: Vec<usize>,
}

fn parts(m: &Model, s: &Side, others: &[Division], together: bool) -> Vec<Part> {
    let players = &s.team.players;
    // as the user sorted it; else in class order until the battle is settled, then by what each got
    let sorted = |mut rows: Vec<usize>| {
        if let Some(places) = s.c.places {
            rows.sort_by_key(|&i| places.get(i).copied().unwrap_or(u8::MAX));
        } else if s.c.most > 0.0 {
            let got = |i: &usize| did(m, &players[*i]).and_then(|d| d.xp).unwrap_or(-1.0);
            rows.sort_by(|a, b| got(b).total_cmp(&got(a)));
        }
        rows
    };
    let mut solo = std::collections::VecDeque::from(sorted((0..players.len()).filter(|i| !together || !s.divs.iter().any(|d| d.members.contains(i))).collect()));
    let mut out = Vec::new();
    for k in 0..if together { s.divs.len().max(others.len()) } else { 0 } {
        let mut rows = s.divs.get(k).map_or_else(Vec::new, |d| sorted(d.members.clone()));
        let members = rows.len();
        while rows.len() < others.get(k).map_or(0, |d| d.members.len()) {
            let Some(i) = solo.pop_front() else { break };
            rows.push(i);
        }
        out.push(Part { title: (members > 0).then_some(k), line: true, members, rows });
    }
    out.push(Part { title: None, line: false, members: 0, rows: solo.into() });
    out
}

/// Where a team's half is, and how it is drawn.
#[derive(Clone, Copy)]
struct Column<'a> {
    x: f32,
    w: f32,
    enemy: bool,
    mirror: bool,
    roomy: bool,
    cells: &'a [Cell],
    /// `Lane::extra`.
    extra: f32,
    /// `lone`, in rows of two lines and of one.
    lone: [f32; 2],
    pair: [f32; 2],
    live: bool,
    has_did: bool,
    /// A ranked battle: the six figures are this ship's ranked-and-solo blend over the best league's (`fetch::ranked`).
    ranked: bool,
    /// The most base experience anyone of the team got; 0 until the battle is settled.
    most: f64,
    /// The head it is sorted by, and where that puts each seat (`Order`).
    sort: Option<(SortBy, bool)>,
    places: Option<[u8; 12]>,
}
impl<'a> Column<'a> {
    /// From the half's outer edge (the ship's name) inwards.
    fn place(self, d: f32) -> f32 {
        if self.mirror { self.x + self.w - d } else { self.x + d }
    }
    fn outer(self) -> Align {
        if self.mirror { Align::Right } else { Align::Left }
    }
    fn figs(self) -> impl Iterator<Item = &'a Cell> {
        self.cells.iter().filter(|c| c.slot.is_figs())
    }
    /// Where the text of a column of figures ends: at the right on both sides, for the decimals to line up, though the
    /// columns are mirrored (issue 15).
    fn end(self, cell: &Cell) -> f32 {
        cell.left(self) + self.text_room(cell) - 5.0
    }
    // Centre each right-aligned column of numbers in the space it gains.
    fn text_room(self, cell: &Cell) -> f32 {
        cell.w - self.extra / 2.0
    }
    /// This is the column that the base experience of this battle has to itself.
    fn is_xp(self, cell: &Cell) -> bool {
        cell.slot == Slot::Figs([Some(Fig::LiveXp), None]) && self.most > 0.0
    }
    /// Where that one's text ends: over the 5 px the others leave free when the centre is next to it on the right, for its
    /// four digits.
    fn xp_end(self, cell: &Cell) -> f32 {
        let before = self.cells.iter().position(|c| c.slot == cell.slot).and_then(|k| self.cells.get(k + 1)).is_some_and(|c| c.slot == Slot::Middle);
        self.end(cell) + if before && !self.mirror { 5.0 } else { 0.0 }
    }
    fn stat_growth(self) -> f32 {
        (self.extra / 24.0).clamp(0.0, 2.0)
    }
    /// The left and the right edge of the figures.
    fn grid(self) -> (f32, f32) {
        self.figs().map(|c| c.left(self)).zip(self.figs().map(|c| c.w)).fold((f32::MAX, f32::MIN), |(a, b), (x, w)| (a.min(x), b.max(x + w)))
    }
}

/// A figure ending at `right`, smaller where its column is narrow. 100.0% goes without its decimal first: of all the
/// win rates it alone would still be cut.
fn fitted(pen: &mut Pen, mut text: String, right: f32, line: f32, room: f32, mut ink: Ink) {
    if text == "100.0%" && pen.width(&text, ink) > room {
        text = "100%".into();
    }
    let width = pen.width(&text, ink);
    if width > room {
        ink.0 = (ink.0 * (room - 0.5) / width).max(10.5);
    }
    pen.ell(&text, right, line, room, Align::Right, ink);
}
fn fitted_num(pen: &mut Pen, mut text: String, right: f32, line: f32, room: f32, mut ink: Ink) {
    if text == "100.0%" && pen.num_wide(&text, ink) > room {
        text = "100%".into();
    }
    let width = pen.num_wide(&text, ink);
    if width > room {
        ink.0 = (ink.0 * (room - 0.5) / width).max(10.5);
    }
    pen.num_ell(&text, right, line, room, Align::Right, ink);
}

/// The team's name and averages, and the column heads over the figures. A click on a head may change anything but where the
/// heads are: the next click is on the same spot.
fn head(pen: &mut Pen, m: &Model, v: &View, s: &Side, y: f32) {
    let (team, c) = (s.team, s.c);
    let Column { w, enemy, mirror, roomy, live, .. } = c;
    let line = y + base(28.0, 16.0);
    let (name, color) = if enemy { ("敌方", THEM) } else { ("我方", US) };
    let named = pen.width(name, (16.0, 600, color));
    pen.text(name, c.place(6.0), line, c.outer(), (16.0, 600, color));
    // the averages read left to right on both sides: put together first, then placed
    // text, ink, the gap after it
    let by = rated_by(m, v.prefs.score);
    // a record from before P20 has other bands: its mean stays plain
    let (mean, tone, called) = match by {
        Rating::Ship => (team.avg_score, Hue::Level(level(team.avg_score, &PR)), "均分"),
        Rating::Account | Rating::Strength => {
            let all: Vec<f64> = team.players.iter().filter_map(|p| rating(m, p, by).map(|r| r.0).or(guess(p))).collect();
            let mean = (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64);
            if by == Rating::Account { (mean, Hue::Level(level(mean, &PR)), "均分(账号表现)") } else { (mean, mean.filter(|_| team.players.iter().any(|p| p.p20.is_some())).map_or(Hue::Plain, |x| Hue::Grade(radar_core::p20::band_of(x))), "均分(综合实力)") }
        }
    };
    let parts = [
        (called.to_string(), (13.0, 400, MUTE), 4.0, false),
        (int(mean), (14.0, 600, tone.ink().unwrap_or(if mean.is_some() { INK } else { SOFT })), 14.0, true),
        ("账号胜率".to_string(), (13.0, 400, MUTE), 4.0, false),
        (pct(team.avg_win_rate, 1), (14.0, 600, lt(level(team.avg_win_rate, &WIN))), 0.0, true),
    ];
    let part_w = |pen: &Pen, t: &str, ink: (f32, u16, Color), is_num: bool| {
        if is_num { pen.num_wide(t, ink) } else { pen.width(t, ink) }
    };
    let span = |pen: &Pen, parts: &[(String, (f32, u16, Color), f32, bool)]| parts.iter().map(|(t, ink, gap, is_num)| part_w(pen, t, *ink, *is_num) + gap).sum::<f32>();
    // a narrow half drops the win rate, then the score too
    let room = w - 6.0 - named - 10.0 - 6.0;
    let fits = (0..=2).rev().map(|n| n * 2).find(|&n| span(pen, &parts[..n]) <= room).unwrap_or(0);
    let parts = &parts[..fits];
    let total = span(pen, parts) - parts.last().map_or(0.0, |p| p.2);
    let mut at = if mirror { c.place(6.0 + named + 10.0) - total } else { c.place(6.0 + named + 10.0) };
    for (t, ink, gap, is_num) in parts {
        if *is_num {
            pen.num_put(t, at, line, Align::Left, *ink);
        } else {
            pen.text(t, at, line, Align::Left, *ink);
        }
        at += part_w(pen, t, *ink, *is_num) + gap;
    }
    if !roomy {
        return;
    }
    let size = 12.0 + c.stat_growth() / 2.0;
    let (top, small) = (y + 28.0 + 2.0, |color| (size, 600, color));
    let (one, two) = (top + base(15.0, size), top + 15.0 + base(15.0, size));
    let mid = (one + two) / 2.0;
    // a head to click: darker under the pointer, dark and bold with an arrow while it is what they are sorted by. The arrow
    // has the 5 px that a column of figures leaves at its right (`Column::ends`), less the blank at the glyph's own left
    let on = |by: SortBy, (size, weight, color): Ink| {
        let picked = c.sort.is_some_and(|s| s.0 == by);
        (size, if picked { 700 } else { weight }, if picked || v.hover == Some(Hit::Order(by)) { INK } else { color })
    };
    let click = |pen: &mut Pen, what: SortBy, cell: Rect, arrow: f32, line: f32| {
        if let Some((_, desc)) = c.sort.filter(|s| s.0 == what) {
            pen.put(if desc { "▾" } else { "▴" }, arrow, line, Align::Left, (13.0, 700, INK));
        }
        pen.hit(cell, Hit::Order(what));
        pen.tip(cell, match (what, by) {
            (SortBy::Centre, _) if live => "sort_damage",
            (SortBy::Centre, Rating::Ship) => "sort_ship",
            (SortBy::Centre, Rating::Account) => "sort_account",
            (SortBy::Centre, Rating::Strength) => "sort_strength",
            _ => "sort",
        });
    };
    // 评分 goes by the name of what it is, which is longer than the other heads
    let rated = |f: Fig| if f == Fig::Score { by.name() } else { f.name() };
    let fits = |pen: &Pen, f: Fig, size: f32, cell: &Cell| if matches!(f, Fig::Score | Fig::Strength) { fitting(pen, rated(f), size, c.text_room(cell)) } else { size };
    // the space a head of a column of figures is clicked in
    let over = |cell: &Cell, y: f32, h: f32| Rect::new(c.end(cell) + 5.0 - c.text_room(cell), y, c.text_room(cell), h);
    let mut ranked = c.ranked;
    for cell in c.cells {
        let centre = cell.left(c) + cell.w / 2.0;
        match cell.slot {
            Slot::Name => {}
            Slot::Player | Slot::Tags => {
                let x = if mirror { cell.left(c) + cell.w } else { cell.left(c) };
                pen.text(if cell.slot == Slot::Tags { "标签" } else { "玩家" }, x, mid, c.outer(), small(MUTE));
            }
            Slot::Pull => {
                let ink = on(SortBy::Pull, small(MUTE));
                pen.text("胜率", centre, one, Align::Center, ink);
                pen.text("贡献", centre, two, Align::Center, ink);
                let reach = pen.width("贡献", ink) / 2.0 + 1.0;
                click(pen, SortBy::Pull, Rect::new(cell.left(c), top, cell.w, 30.0), centre + reach, two);
            }
            Slot::Figs(_) if std::mem::take(&mut ranked) => {
                // 本船 over 联赛 beside the figures, then 场次 | 胜率 | 场均 over 裸经验
                let (left, right) = c.grid();
                let lab = if mirror { right + 6.0 } else { left - 6.0 };
                let lab_align = if mirror { Align::Left } else { Align::Right };
                pen.text("本船", lab, one, lab_align, (12.0, 600, INK));
                pen.text("联赛", lab, two, lab_align, small(LABEL));
                let w = pen.width("本船", (12.0, 600, INK)).max(pen.width("联赛", small(LABEL)));
                pen.tip(Rect::new(if mirror { lab } else { lab - w }, top, w, 30.0), "ranked_head");
                let own: Vec<&Cell> = c.figs().filter(|cell| !c.is_xp(cell)).collect();
                let at = |k: usize| (k + own.len()).checked_sub(3).map(|k| c.end(own[k]));
                if let Some(cell) = c.figs().find(|cell| c.is_xp(cell)) {
                    pen.text("局经验", c.end(cell), mid, Align::Right, on(SortBy::Fig(Fig::LiveXp), small(MUTE)));
                    click(pen, SortBy::Fig(Fig::LiveXp), over(cell, top, 30.0), c.end(cell) - 3.0, mid);
                }
                if let Some(x) = at(0) {
                    pen.text("场次", x, mid, Align::Right, small(MUTE));
                }
                if let Some(x) = at(1) {
                    pen.text("胜率", x, mid, Align::Right, small(MUTE));
                }
                if let Some(x) = at(2) {
                    pen.text("场均", x, one, Align::Right, small(MUTE));
                    pen.text("裸经验", x, two, Align::Right, small(MUTE));
                }
            }
            Slot::Figs(_) if c.ranked => {}
            // the picked figures' names, one over the other; a column with one has it centred
            Slot::Figs(figs) => {
                let right = if c.is_xp(cell) { c.xp_end(cell) } else { c.end(cell) };
                // one line says the first figure only
                let figs = if v.prefs.one { [figs[0], None] } else { figs };
                match figs {
                    // "Base XP" is wider than the column
                    _ if c.is_xp(cell) => pen.text(if matches!(crate::lang::now(), Lang::En | Lang::Ja) { "局经验" } else { "裸经验" }, right, mid, Align::Right, on(SortBy::Fig(Fig::LiveXp), small(MUTE))),
                    [Some(a), Some(b)] => {
                        pen.text(rated(a), right, one, Align::Right, on(SortBy::Fig(a), (fits(pen, a, size, cell), 600, MUTE)));
                        pen.text(rated(b), right, two, Align::Right, on(SortBy::Fig(b), (fits(pen, b, size - 1.0, cell), 400, LABEL)));
                    }
                    [Some(f), None] | [None, Some(f)] => pen.text(rated(f), right, mid, Align::Right, on(SortBy::Fig(f), (fits(pen, f, size, cell), 600, MUTE))),
                    [None, None] => {}
                }
                for (f, line, cell) in match figs {
                    [Some(a), Some(b)] => [Some((a, one, over(cell, top, 15.0))), Some((b, two, over(cell, top + 15.0, 15.0)))],
                    [Some(f), None] | [None, Some(f)] => [Some((f, mid, over(cell, top, 30.0))), None],
                    [None, None] => [None, None],
                }.into_iter().flatten() {
                    click(pen, SortBy::Fig(f), cell, right - 3.0, line);
                }
            }
            Slot::Middle => {
                let says = if live { "本局伤害" } else { rated(Fig::Score) };
                let ink = on(SortBy::Centre, (fitting(pen, says, size, cell.w), 600, MUTE));
                // at the right on both sides, as every column of figures is: decimals and units line up
                let x = cell.left(c) + cell.w;
                pen.text(says, x, mid, Align::Right, ink);
                let arrow = x - pen.width(says, ink) - 9.0;
                click(pen, SortBy::Centre, Rect::new(cell.left(c), top, cell.w, 30.0), arrow, mid);
            }
        }
    }
}

/// One stretch of a team (`Part`): its divisions come first, together (user, 2026-12-16: "组队的放在一起，一起染色"), then the
/// solo players by class; or, apart, everyone by class. Returns the bottom, and how much of it an opened player takes.
#[allow(clippy::too_many_arguments)]
fn rows(pen: &mut Pen, m: &Model, b: &Battle, v: &View, notes: Option<&Notes>, s: &Side, part: &Part, top: f32, first: bool) -> (f32, f32) {
    let (c, players) = (s.c, &s.team.players);
    let apart = !v.prefs.together() || c.sort.is_some();
    // once the battle is settled, what each of them did has a page of its own
    let settled = contribution::current(m);
    let (mut y, mut drawers) = (top, 0.0);
    if let Some(k) = part.title {
        regrouped(pen, v, Rect::new(c.x, y, c.w, TITLE), |pen| title(pen, m, s, k, y));
    }
    if part.line {
        y += TITLE;
    }
    for (n, &i) in part.rows.iter().enumerate() {
        let member = n < part.members;
        // Align the outer cells with those beside the division stripe.
        let inset = if !apart && !s.divs.is_empty() { STRIPE } else { 0.0 };
        let (x, w) = (if c.mirror { c.x } else { c.x + inset }, c.w - inset);
        // no line naming each class (user, 2026-12-17: "战列巡洋的分界线不要")
        let line = |pen: &mut Pen| if n > 0 || !part.line && !first {
            pen.fill(if member { x } else { c.x }, y, if member { w } else { c.w }, 1.0, 0.0, SEPARATOR);
        };
        // sorted anew: from where the row was, over the others
        let far = v.fx.slide(c.enemy, i, c.places.map_or(i as u8, |p| p[i.min(11)]), y);
        if far == 0.0 {
            line(pen);
        }
        pen.section(ROWS[usize::from(c.enemy)][i.min(11)]);
        // apart: a division's members where their classes put them, a chip numbered as the division is listed
        let team = s.divs.iter().position(|d| d.members.contains(&i));
        let core = team.is_some_and(|k| s.divs[k].core == Some(i));
        let row = s.opening.as_ref().and_then(|o| o.row(&players[i]));
        if far != 0.0 {
            pen.item(Kind::PushGroup { dx: 0.0, dy: far, scale: 1.0, origin: (0.0, 0.0), opacity: 1.0 });
            pen.next();
            pen.fill(x, y, w, ROW, 0.0, WHITE);
            line(pen);
        }
        let pick = settled.and_then(|panel| contribution::link(panel, account(&players[i])?));
        y = seat(pen, m, v, pick, note_of(notes, &players[i]), &players[i], i, Column { x, w, ..c }, core, team.map(|k| (k, &s.divs[k], apart)), row.as_ref(), y);
        if v.open == Some((c.enemy, i)) {
            let closed = y;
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
            drawers += y - closed;
        }
        if far != 0.0 {
            pen.item(Kind::PopGroup);
            pen.next();
        }
        if n + 1 == part.members && let Some(k) = part.title {
            // a stripe down the outer side holds the division together
            let ink = if matches!(s.divs[k].kind, "大佬车" | "玩具车") { s.divs[k].ink() } else { STEEL };
            let ink = Color { a: ink.a * v.fx.regrouping(), ..ink };
            pen.fill(if c.mirror { c.x + c.w - STRIPE } else { c.x }, top, STRIPE, y - top, 2.0, ink);
        }
    }
    (if part.line { y + UNDER } else { y }, drawers)
}

/// The line that names a division: its kind and pull, and once the battle is settled its share of the team's base
/// experience.
fn title(pen: &mut Pen, m: &Model, s: &Side, k: usize, top: f32) {
    let (d, c) = (&s.divs[k], s.c);
    let line = top + 2.0 + base(16.0, 12.0);
    let kind = d.name();
    let mut at = 12.0;
    pen.text(&kind, c.place(at), line, c.outer(), (12.0, 700, d.ink()));
    at += pen.width(&kind, (12.0, 700, INK)) + 8.0;
    let mut put = |pen: &mut Pen, text: String| {
        pen.text(&text, c.place(at), line, c.outer(), (12.0, 600, MUTE));
        at += pen.width(&text, (12.0, 600, MUTE)) + 8.0;
    };
    put(pen, format!("分量 {:+.1}", d.pull));
    if c.most > 0.0 {
        let got = |i: usize| did(m, &s.team.players[i]).and_then(|d| d.xp).unwrap_or(0.0);
        let all: f64 = (0..s.team.players.len()).map(got).sum();
        put(pen, format!("经验占 {:.0}%", d.members.iter().map(|&i| got(i)).sum::<f64>() * 100.0 / all.max(1.0)));
    }
    d.tip(pen, Rect::new(c.x, top, c.w, TITLE));
}

/// Divisions apart: all of them in one line over the rows, each under the number its members wear (user, 2026-12-30:
/// "车队的权重放在顶栏"), the strongest at the outer edge. Too many for the line say less. Under the heads, which a sort
/// would push away from the pointer otherwise.
fn division_strip(pen: &mut Pen, v: &View, s: &Side, y: f32) {
    regrouped(pen, v, Rect::new(s.c.x, y, s.c.w, STRIP), |pen| division_chips(pen, &s.divs, s.c, y));
}
/// What names the divisions fades in where a sort has just put it. Text in a layer shows on an opaque ground alone, hence the
/// card's under it.
fn regrouped(pen: &mut Pen, v: &View, r: Rect, draw: impl FnOnce(&mut Pen)) {
    let shown = v.fx.regrouping();
    pen.with_group(0.0, 0.0, 1.0, (0.0, 0.0), shown, |pen| {
        if shown < 0.999 {
            pen.fill(r.x, r.y, r.w, r.h, 0.0, WHITE);
        }
        draw(pen);
    });
}
fn division_chips(pen: &mut Pen, divs: &[Division], c: Column, y: f32) {
    let line = y + base(20.0, 12.0);
    let says = |d: &Division, level: usize| match level {
        0 => d.name(),
        1 => d.kind.to_string(),
        _ => String::new(),
    };
    let figure = |d: &Division| format!("{:+.1}", d.pull);
    let (kind_ink, ink) = ((12.0, 700, INK), (13.0, 700, INK));
    let width = |pen: &Pen, d: &Division, level: usize| {
        let kind = says(d, level);
        17.0 + 5.0 + if kind.is_empty() { 0.0 } else { pen.width(&kind, kind_ink) + 5.0 } + pen.width(&figure(d), ink)
    };
    let level = (0..2).find(|&l| divs.iter().map(|d| width(pen, d, l) + 12.0).sum::<f32>() - 12.0 <= c.w - 12.0).unwrap_or(2);
    let mut from = 6.0;
    for (k, d) in divs.iter().enumerate() {
        let w = width(pen, d, level);
        // read left to right on both sides
        let x = if c.mirror { c.place(from + w) } else { c.place(from) };
        chip(pen, k, Rect::new(x, y + 1.0, 17.0, 17.0), false);
        let mut at = x + 22.0;
        let kind = says(d, level);
        if !kind.is_empty() {
            pen.text(&kind, at, line, Align::Left, (12.0, 700, d.ink()));
            at += pen.width(&kind, kind_ink) + 5.0;
        }
        pen.text(&figure(d), at, line, Align::Left, ink);
        d.tip(pen, Rect::new(x, y, w, 20.0));
        from += w + 12.0;
    }
}

/// A division's number on its own colour.
fn chip(pen: &mut Pen, k: usize, r: Rect, dead: bool) {
    pen.fill(r.x, r.y, r.w, r.h, 4.0, Color::hex(DIVC[k % DIVC.len()], if dead { 0.4 } else { 1.0 }));
    pen.text(&(k + 1).to_string(), r.x + r.w / 2.0, r.y + base(17.0, 11.0), Align::Center, (11.0, 700, WHITE));
}

/// How a figure is coloured: by its level of the eight, red and bold for too few battles on the ship, or plain.
enum Hue {
    Level(Option<usize>),
    Few,
    Plain,
    /// This battle's showing (`BT`).
    Band(Option<u8>),
    /// A pull's band (`grade`).
    Pull(usize),
    /// 综合实力's band of the seven, as the name's ground has it.
    Grade(usize),
}
impl Hue {
    fn ink(&self) -> Option<Color> {
        let hex = match *self {
            Hue::Level(l) => LT[l?],
            Hue::Few => LT[0],
            Hue::Plain | Hue::Grade(PLAIN) => return None,
            Hue::Band(b) => *BT.get(usize::from(b?)).unwrap_or(&BT[6]),
            Hue::Pull(l) => GRADE_T[l],
            // the eight without one of their greens
            Hue::Grade(b) => LT[if b > PLAIN { b + 1 } else { b }],
        };
        Some(Color::hex(hex, 1.0))
    }
    /// At an end of its scale: coloured on line two as well.
    fn end(&self) -> bool {
        match *self {
            Hue::Level(l) => matches!(l, Some(0 | 7)),
            Hue::Few => true,
            Hue::Plain => false,
            Hue::Band(b) => matches!(b, Some(0) | Some(6..)),
            Hue::Pull(l) | Hue::Grade(l) => matches!(l, 0 | 6),
        }
    }
}

/// 评分依据 in this battle: there is no 综合实力 outside random ones.
fn rated_by(m: &Model, by: Rating) -> Rating {
    if by == Rating::Strength && !random(m) { Rating::Ship } else { by }
}
/// 评分 of a player with a public record, by its source (`rated_by`), and its colour. None: a dash, never another
/// source's number.
fn rating(m: &Model, p: &Player, by: Rating) -> Option<(f64, Hue)> {
    let eight = |x: f64| (x, if random(m) && !opening::grade_history(p, opening::account_games(p)) { Hue::Plain } else { Hue::Level(level(Some(x), &PR)) });
    match by {
        Rating::Ship => p.score.map(eight),
        // a ranked battle has the account's own on the scale of random ones: 折算PR
        Rating::Account => p.ranked.as_ref().and_then(|r| r.eq?.pr).or(p.overall.as_ref()?.pr).map(eight),
        Rating::Strength => ground(m, p).and_then(|(band, x)| Some((x?, Hue::Grade(band)))),
    }
}
/// What is estimated of a hidden one stands for his 评分, whatever its source.
fn guess(p: &Player) -> Option<f64> {
    p.estimate.filter(|_| p.status == "hidden").map(|g| g.pr)
}
/// The band a hidden one's name is coloured by (user, 2026-12-30: "隐藏玩家按照估计正常染色"): of the PR estimated of him,
/// else of his 胜率贡献.
fn guessed(m: &Model, p: &Player) -> Option<usize> {
    if p.status != "hidden" { return None; }
    guess(p).map(radar_core::p20::band_of).or_else(|| contribution(m, p).map(|c| grade(c.0)))
}
/// 胜率贡献 as his row has it, and whether it is an estimate: with the server's adjustment of his seat before and during a
/// random battle (`Player::support`), else, of a hidden one, what the model has for one it knows nothing of.
fn contribution(m: &Model, p: &Player) -> Option<(f64, bool)> {
    let raw = pull(m, p).filter(|x| x.is_finite());
    let now = m.battle.as_ref().filter(|b| m.past.is_none() && b.mode == "pvp" && !b.imported && p.level_shift().is_some());
    if let Some(b) = now
        && let Some(x) = p.support(raw, b.enemies.players.iter().any(|q| q.account_id == p.account_id))
    {
        return Some((x, true));
    }
    let hidden = p.status == "hidden";
    raw.filter(|_| hidden || p.status == "ready" && p.overall.is_some()).map(|x| (x, hidden))
}

/// What a player is sorted by, and whether it says too little of him to rank among the others, as an uncoloured win rate
/// of three battles does. None: he has no such figure.
pub(super) fn worth(m: &Model, p: &Player, score: Rating, by: SortBy) -> Option<(f64, bool)> {
    let sure = |x: Option<f64>| Some((x?, false));
    match by {
        SortBy::Pull => sure(contribution(m, p).map(|c| c.0)),
        SortBy::Centre if begun(m) => sure(did(m, p).and_then(|d| amount(m.dealt(p, d)))),
        SortBy::Centre => match rating(m, p, rated_by(m, score)) {
            Some((x, hue)) if p.status == "ready" => Some((x, matches!(hue, Hue::Plain))),
            _ => sure(guess(p)),
        },
        SortBy::Fig(f) => {
            let (x, _, hue) = figure(m, p, f, score)?;
            let graded = matches!(f, Fig::ShipWin | Fig::ShipSameDiv | Fig::ShipDamage | Fig::Win | Fig::Pr | Fig::Solo | Fig::SameDiv | Fig::Score);
            Some((x?, graded && matches!(hue, Hue::Plain)))
        }
    }
}

/// One picked figure of a player: its number, how it reads and is coloured (`tone`); None: a dash. The account's figures
/// need a public profile, the battle's (伤害, 局经验 …) a running battle.
fn figure(m: &Model, p: &Player, f: Fig, score: Rating) -> Option<(Option<f64>, String, Hue)> {
    let (o, s) = (p.overall.as_ref(), p.ship_stats.as_ref());
    let ship = s.filter(|s| if m.random() && !p.is_bot() { opening::ship_games(p).is_some_and(|b| b > 0.) } else { s.battles > 0. });
    let history = |games, level| if !m.random() || opening::grade_history(p, games) { Hue::Level(level) } else { Hue::Plain };
    let d = did(m, p);
    let band = |d: &PlayerNow| Hue::Band(d.band);
    Some(match f {
        Fig::ShipBattles => {
            o?;
            let n = if m.random() && !p.is_bot() { opening::ship_games(p)? } else { s.map_or(0.0, |s| s.battles) };
            (Some(n), int(Some(n)), if !m.random() && n < SHIP_MIN_BATTLES { Hue::Few } else { Hue::Plain })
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
            (Some(wr), pct(Some(wr), 1), hue)
        }
        Fig::ShipWin => {
            let s = ship?;
            if m.random() { s.win_rate.filter(|w| (0.0..=100.0).contains(w))?; }
            let hue = if s.battles < SHIP_MIN_BATTLES { Hue::Plain } else { Hue::Level(level(s.win_rate, &WIN)) };
            (s.win_rate, pct(s.win_rate, 1), hue)
        }
        Fig::ShipDamage => {
            let s = ship?;
            if m.random() { s.avg_damage.filter(|d| d.is_finite() && *d >= 0.0)?; }
            let hue = if s.battles < SHIP_MIN_BATTLES { Hue::Plain } else { Hue::Level(level(s.raw_ratio(), &DMG)) };
            (s.avg_damage, in_w(wan(s.avg_damage)), hue)
        }
        Fig::ShipFrags => (ship?.avg_frags, format!("{:.2}", ship?.avg_frags?), Hue::Plain),
        Fig::ShipSurvival => (ship?.survival, pct(Some(ship?.survival?), 1), Hue::Plain),
        Fig::Damage => (o?.avg_damage, in_w(wan(Some(o?.avg_damage?))), Hue::Plain),
        Fig::Survival => (o?.survival, pct(Some(o?.survival?), 1), Hue::Plain),
        Fig::Strength => {
            let (band, x) = ground(m, p)?;
            (Some(x?), int(Some(x?)), Hue::Grade(band))
        }
        Fig::Battles => (Some(o?.battles), int(Some(o?.battles)), Hue::Plain),
        Fig::Win => (Some(o?.win_rate), pct(Some(o?.win_rate), 1), history(opening::account_games(p), level(Some(o?.win_rate), &WIN))),
        Fig::Xp => (o?.avg_xp, int(Some(o?.avg_xp?)), Hue::Plain),
        Fig::Pr => (o?.pr, int(Some(o?.pr?)), history(opening::account_games(p), level(o?.pr, &PR))),
        Fig::Solo => (o?.solo_win_rate, pct(Some(o?.solo_win_rate?), 1), history(Some(o?.solo_battles), level(o?.solo_win_rate, &WIN))),
        Fig::SameDiv => {
            let o = o?;
            let (battles, wr) = match div_size(m, p) {
                2 => (o.div2_battles.unwrap_or(0.0), o.div2_win_rate),
                n if n >= 3 => (o.div3_battles.unwrap_or(0.0), o.div3_win_rate),
                _ => (o.solo_battles, o.solo_win_rate),
            };
            let wr = wr.filter(|_| battles > 0.0)?;
            let hue = if battles < SHIP_MIN_BATTLES { Hue::Plain } else { history(Some(battles), level(Some(wr), &WIN)) };
            (Some(wr), pct(Some(wr), 1), hue)
        }
        Fig::Karma => (Some(p.karma? as f64), p.karma?.to_string(), Hue::Plain),
        Fig::Score => {
            let (x, hue) = rating(m, p, rated_by(m, score)).filter(|_| o.is_some() && !p.flags.afk_bot)?;
            (Some(x), int(Some(x)), hue)
        }
        Fig::Pull => {
            let (x, _) = contribution(m, p)?;
            (Some(x), pull_text(m, p)?, Hue::Pull(grade(x)))
        }
        Fig::Dealt => {
            let d = d?;
            match m.dealt(p, d) {
                at @ (Dealt::Exact(_) | Dealt::Floor(_)) => (amount(at), block_wan(at), band(d)),
                at => (amount(at), block_wan(at), Hue::Plain),
            }
        }
        Fig::LiveXp => (d?.xp, int(d?.xp), Hue::Band(earned(m, d?))),
        Fig::Spot => (d?.spot, in_w(wan(d?.spot)), Hue::Plain),
        Fig::Ratio => (d?.ratio, pct(Some(d?.ratio? * 100.0), 0), band(d?)),
        Fig::Hp => match weight(m, p)? {
            Some(w) if w.seen => (Some(w.hp), pct(Some(w.hp * 100.0), 0), Hue::Plain),
            Some(_) => (None, "未点亮".into(), Hue::Plain),
            None => (Some(0.0), "已沉".into(), Hue::Plain),
        },
    })
}

/// The band of the base experience he got, over what was due to him; none where one side all has the same.
fn earned(m: &Model, d: &PlayerNow) -> Option<u8> {
    let due = d.due_xp.filter(|&due| due > 0.0 && m.battle.as_ref().is_none_or(|b| b.mode != "clan"))?;
    Some(radar_core::live::due::band(d.xp? / due, d.blame.is_some()))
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
/// A player's damage in figures: ≈ before all that is not exact, an estimate or only what was seen (the client does not
/// see every hit; + after it until the user, 2026-12-30: "+统一改成≈"), nothing known "—" (user, 2026-12-23: "实值优先，估计加 ≈，
/// 未知显示 —，确认的 0 正常显示"). `Pen::figure` draws it.
fn dealt(at: Dealt) -> String {
    match at {
        Dealt::Exact(v) => wan(Some(v)),
        Dealt::Live(v) | Dealt::After(v) | Dealt::Floor(v) => format!("≈{}", wan(Some(v))),
        Dealt::Unknown => "—".into(),
    }
}

/// The number alone.
fn amount(at: Dealt) -> Option<f64> {
    match at {
        Dealt::Exact(v) | Dealt::Live(v) | Dealt::After(v) | Dealt::Floor(v) => Some(v),
        Dealt::Unknown => None,
    }
}

/// The same in the roster's centre: ≈9.9w in Chinese (user, 2026-12-17: "xx万显示成xxxw+"); non-Chinese uses ≈99k.
pub(super) fn block_wan(at: Dealt) -> String {
    in_w(dealt(at))
}
/// A row's one unit for damage.
fn in_w(text: String) -> String {
    text.replace(['万', '萬'], "w")
}

/// The damage on the colour of its band (`BLOCK`; 7 = the rainbow), outside 阵容. `faint` = much of his side's damage cannot be
/// seen from here, so the colour is only a guess: a tint, with the number in the colour.
/// White text reads on it: the green and blue darkened, orange and yellow keep ink (impeccable, 2026-12-17).
pub(super) fn pill(pen: &mut Pen, text: &str, band: u8, faint: bool, at: Rect, line: f32) {
    let middle = at.x + at.w / 2.0;
    let Some(&hex) = BLOCK.get(band as usize) else {
        pen.item(Kind::PushClip { rect: at, radius: 4.0 });
        pen.item(Kind::Image { image: Picture::Rainbow, rect: at, opacity: if faint { 0.3 } else { 1.0 } });
        pen.item(Kind::PopClip);
        if !faint {
            pen.figure(text, middle + 1.0, line + 1.0, Align::Center, (15.0, 600, Color { a: 0.7, ..INK }), Color { a: 0.4, ..INK }); // the kit has no outline
        }
        let ink = if faint { INK } else { WHITE };
        return pen.figure(text, middle, line, Align::Center, (15.0, 600, ink), Color { a: 0.6, ..ink });
    };
    let color = Color::hex(hex, 1.0);
    let block = pen.items.len();
    pen.fill(at.x, at.y, at.w, at.h, 4.0, if faint { Color { a: 0.16, ..color } } else { color });
    let ink = match band {
        _ if faint => color,
        1 | 2 => INK,
        _ => WHITE,
    };
    pen.figure(text, middle, line, Align::Center, (15.0, 600, ink), Color { a: 0.6, ..ink });
    if !faint {
        pen.rating_from(block);
    }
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
    // so pull-based strength tags require a loaded profile, ready status, and not afk_bot.
    let rated = p.overall.is_some() && p.status == "ready" && !f.afk_bot;
    pull(m, p).filter(|_| rated).map(|v| (v * 10.0).round() / 10.0)
}

/// A random battle grades each player by 个人实力 (P20, P13 on older logs); the other modes, on which that was never
/// checked, stay by the pull.
pub(super) fn random(m: &Model) -> bool {
    m.random()
}

/// The band of the front block and its strength for the tooltip, always from the same card. A hidden player has none.
fn ground(m: &Model, p: &Player) -> Option<(usize, Option<f64>)> {
    if p.status == "hidden" { return None; }
    if random(m) {
        if !opening::grade_history(p, opening::account_games(p)) { return None; }
        let (band, display) = match p.p20 {
            Some(card) => (card.band, card.display as f64),
            None => opening::display_card(p).map(|card| (card.band, card.on_pr()))?,
        };
        return Some((band.min(6), Some(display)));
    }
    Some((grade(pull(m, p)?), None))
}

/// The strength mark of 个人实力.
fn graded(p: &Player) -> Option<Tag> {
    opening::display_card(p).filter(|_| opening::enough_history(p))?.tag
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
    if !opening::enough_history(p) {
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
/// unsaid (user, 2026-12-24: "历史表现偏低不要显示了"). The one mark the user himself does not get (2026-12-30: "本人除了团队短板不
/// 显示其他都显示").
pub(super) fn is_weak(m: &Model, p: &Player) -> bool {
    if p.is_self { return false; }
    if random(m) {
        return match p.p20 {
            Some(card) => opening::enough_history(p) && card.band == 0,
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
        (random && opening::small_sample(p), "样本少", WARN, "tag_sample"),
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

/// Who keeps both lines with 关键人双行: the user, anyone with a mark after his ship, anyone whose pull is ±4 and
/// more, anyone the user has noted (玩家备注).
fn key(m: &Model, p: &Player, core: bool, noted: bool) -> bool {
    p.is_self || noted || !tags(m, p, core, alone(m, p)).is_empty() || pull(m, p).is_some_and(|x| x.abs() >= PULL[1].abs())
}

/// One player, his parts in the order of `Column::cells`; the enemy's half is mirrored. With 关键人双行 a player who is not
/// `key` gets one line, with 全部单行 everyone does: the ship without its marks, the first figure of each column. `div`: his
/// division, its place in the strip, and whether they are apart, so that he wears its number. `row`: why he is among 硬茬 /
/// 留意, which the opened player says (user, 2026-12-30: "小字可以不显示,放到个人面板里面显示"). Returns the bottom.
#[allow(clippy::too_many_arguments)]
fn seat(pen: &mut Pen, m: &Model, v: &View, pick: Option<ContributionPick>, note: Option<(&Note, Option<&str>)>, p: &Player, i: usize, c: Column, core: bool, div: Option<(usize, &Division, bool)>, row: Option<&opening::Row>, top: f32) -> f32 {
    let did = did(m, p);
    let dead = matches!(weight(m, p), Some(None)) || did.is_some_and(|d| d.sunk.is_some());
    let short = v.prefs.one || row.and_then(opening::Row::group).is_none() && !v.prefs.ape && !key(m, p, core, note.is_some());
    let h = if short { SHORT } else { ROW };
    let cell = Rect::new(c.x, top, c.w, h);
    let open = v.open == Some((c.enemy, i));
    let hovered = v.hover == Some(Hit::Player(c.enemy, i)) || pick.is_some() && v.hover == Some(Hit::Contribution(pick));
    // The self marker remains visible even when its detail panel is open.
    if (hovered || open) && !(p.is_self && v.prefs.neutral_dark()) {
        let fill = if open && v.prefs.neutral_dark() { dark::SELECTED } else { HOVER };
        pen.fill(cell.x, cell.y, cell.w, cell.h, 5.0, fill);
    } else if p.is_self {
        pen.fill(cell.x, cell.y, cell.w, cell.h, 6.0, ME);
        pen.item(Kind::Border { rect: cell, radius: 6.0, color: Color { a: 0.45, ..US }, width: 1.5 });
    }
    // the two presets say what their lines are; the heads say it of any other
    let picked = v.prefs.row_settled().filter(|_| c.most > 0.0).unwrap_or_else(|| v.prefs.row(c.has_did));
    let is = |six| picked == Prefs { figs: six, ..Prefs::default() }.row(false);
    pen.tip(cell, if c.ranked || is(ship_first()) { "roster" } else if is(FIGS) { "roster_account" } else { "roster_own" });
    // the one tracked in 胜率解读
    if v.pin.is_some() && account(p).is_some_and(|a| why::seat_of(m, a) == v.pin) {
        why::ring(pen, cell);
    }
    let chip = div.filter(|d| d.2).map(|d| d.0);
    let under = if hovered || open { HOVER } else if p.is_self { ME } else { WHITE };
    let s = Seat { m, v, p, did, pick, c, dead, short, core, under, chip, div: div.map(|d| d.1), top, h, y: top + if short { 3.0 } else { 5.0 } };
    let mut ranked = c.ranked && !short;
    for cell in c.cells {
        match cell.slot {
            Slot::Pull => s.pull(pen, cell),
            Slot::Name => s.name(pen, cell),
            Slot::Figs(_) if c.is_xp(cell) => s.gained(pen, cell),
            Slot::Figs(_) if std::mem::take(&mut ranked) => s.ranked(pen),
            Slot::Figs(_) if c.ranked => {}
            Slot::Figs([Some(f), None]) => s.lone(pen, cell, f),
            Slot::Figs([Some(f), _]) if short => s.lone(pen, cell, f),
            Slot::Figs(_) if short => {}
            Slot::Figs([None, Some(f)]) => s.lone(pen, cell, f),
            Slot::Figs(figs) => s.figs(pen, cell, figs),
            Slot::Player => {
                let x = if c.mirror { cell.left(c) + cell.w } else { cell.left(c) };
                pen.cut(&p.shown_name(), x, top + (h - 20.0) / 2.0 + base(20.0, 13.0), cell.w, c.outer(), (13.0, 400, s.or_dead(MUTE)));
            }
            Slot::Tags => s.tags(pen, cell),
            Slot::Middle => s.middle(pen, cell),
        }
    }
    if let Some((n, tag)) = note
        && let Some(name) = c.cells.iter().find(|x| x.slot == Slot::Name)
    {
        // 小本本's sticker on the tier's outer top corner, moved inwards past a 海猴式 division chip
        let inward = if chip.is_some() { 14.0 } else { 0.0 };
        let slot = Rect::new(if c.mirror { c.place(name.outer() + 4.0 + TIER_W) - inward } else { c.place(name.outer() + 4.0) + inward }, s.y + 1.0, TIER_W, 18.0);
        sticker(pen, n, tag, slot, c.mirror);
    }
    // the whole row, not the name alone; under the figures that open their own page, as the first hit counts
    pen.hit(cell, Hit::Player(c.enemy, i));
    top + h
}

/// A player's row, for its parts to draw themselves.
struct Seat<'a> {
    m: &'a Model,
    v: &'a View,
    p: &'a Player,
    did: Option<&'a PlayerNow>,
    /// The page of what he did in this battle, once it is settled.
    pick: Option<ContributionPick>,
    c: Column<'a>,
    dead: bool,
    /// One line in place of two.
    short: bool,
    core: bool,
    /// What the row lies on, in the light colours.
    under: Color,
    /// His division's number, worn where they are apart.
    chip: Option<usize>,
    div: Option<&'a Division>,
    top: f32,
    h: f32,
    /// Where its first line starts.
    y: f32,
}
impl Seat<'_> {
    fn or_dead(&self, color: Color) -> Color {
        if self.dead { DEAD } else { color }
    }
    /// Its colours are on (`Dyes`).
    fn dyed(&self, name: &str) -> bool {
        !self.v.prefs.plain.has(name)
    }
    fn plain(&self, size: f32, color: Color) -> Ink {
        (size, 500, self.or_dead(color))
    }
    /// The ground of a band behind dark ink, `gone` with a sunk player. The two neutral dark styles have it as it is on the
    /// light page, whose ink it keeps (`Pen::rating_from`): over charcoal a translucent one is much darker.
    fn wash(&self, pen: &Pen, band: usize, gone: bool) -> Color {
        let color = Color::hex(GRADE_GROUND[band], 1.0);
        match gone {
            true => Color { a: 0.16, ..color },
            false if pen.light_ratings => side::blend(self.under, color, 0.4),
            false => Color { a: if self.v.prefs.dark { 0.75 } else { 0.4 }, ..color },
        }
    }
    /// The size of a figure that has its column to itself, in this row.
    fn alone(&self) -> f32 {
        self.c.lone[usize::from(self.short)]
    }
    /// The sizes of the figures of line one and two, and their base lines.
    fn sizes(&self) -> [(f32, f32); 2] {
        let growth = self.c.stat_growth();
        let [first, second] = if self.c.ranked { [13.0 + growth, 12.0 + growth / 2.0] } else { self.c.pair };
        [(first, self.y + base(20.0, first)), (second, self.y + 20.0 + base(17.0, second))]
    }
    /// `r`, a figure of this battle, opens the page of what he did.
    fn link(&self, pen: &mut Pen, r: Rect) {
        if self.pick.is_some() {
            pen.hit(r, Hit::Contribution(self.pick));
        }
    }
    fn dash(&self, pen: &mut Pen, cell: &Cell, (size, line): (f32, f32)) {
        pen.num_put("–", self.c.end(cell), line, Align::Right, self.plain(size, SOFT));
    }

    /// 胜率贡献.
    fn pull(&self, pen: &mut Pen, cell: &Cell) {
        let Self { m, p, c, dead, top, h, .. } = *self;
        let center = cell.left(c) + cell.w / 2.0;
        let slot = Rect::new(center - 20.0, top + 3.0, 40.0, h - 6.0);
        let value = contribution(m, p);
        let estimated = value.is_some_and(|c| c.1);
        let faded = greyed(m, dead);
        let band = value.map(|c| grade(c.0)).filter(|_| self.dyed("Pull"));
        let ground = band.filter(|&at| at != PLAIN);
        let plate = pen.items.len();
        if let Some(at) = ground {
            // it is of before the battle: as pale as the name's ground once that runs, and fading with it when he sinks
            let color = if c.live || faded { self.wash(pen, at, faded) } else { Color::hex(GRADE_GROUND[at], 1.0) };
            pen.fill(slot.x, slot.y, slot.w, slot.h, 4.0, color);
        }
        let text = pull_text(m, p).unwrap_or_else(|| "–".into());
        let ink = match band {
            _ if faded => if ground.is_some() { SUNK_NAME } else { DEAD },
            Some(at) => Color::hex(GRADE_T[at], 1.0),
            None if value.is_some() => INK,
            None => LABEL,
        };
        let size = if c.live { 13.0 } else { 15.0 };
        pen.num_put(&text, center, top + base(h, size), Align::Center, (size, 700, ink));
        if ground.is_some() && !faded {
            pen.rating_from(plate);
        }
        pen.tip(slot, match estimated {
            true if p.level_shift().is_some() && m.past.is_none() => "estimated_support",
            true => "contribution_hidden",
            false => "roster_contribution",
        });
    }

    /// Tier, ship and name one block on the ground of his grade, the tier and the name in its dark (A 主次, user
    /// 2026-12-17: "前面需要整体染色"; "色块不加框线"); a sunk player's fades.
    fn name(&self, pen: &mut Pen, cell: &Cell) {
        let Self { m, v, p, c, dead, short, top, h, .. } = *self;
        let mut plate = pen.items.len();
        let card = |part| v.prefs.card.has(part);
        // from the block's outer edge inwards
        let place = |d: f32| c.place(cell.outer() + d);
        let ground = ground(m, p).filter(|_| self.dyed("Name"));
        let guessed = guessed(m, p).filter(|_| self.dyed("Name"));
        let known = ground.map(|g| g.0).or(guessed);
        let dark = |band: usize| if dead { SUNK_NAME } else { Color::hex(GRADE_T[band], 1.0) };
        let r = Rect::new(cell.left(c), top + 3.0, cell.w, h - 6.0);
        let lit = known.is_some_and(|at| at != PLAIN) && !dead;
        if let Some(at) = known.filter(|&at| at != PLAIN) {
            let color = self.wash(pen, at, dead);
            pen.fill(r.x, r.y, r.w, r.h, 6.0, color);
        }
        // anywhere on the block but a mark, which has its own (user, 2026-12-22: "把指针移到名字染色那附近的时候显示实力分")
        if let Some((_, display)) = ground {
            if let Some(display) = display {
                let said = format!("综合实力 {}，底色按它分档。刻度和 PR 一样，但不是 PR：看账号和这艘船的历史战绩，不看击杀。", int(Some(display)));
                pen.say(r, "p13", Words::Text(said), false, 0.0);
            }
        } else if self.dyed("Name") && random(m) && opening::small_sample(p) {
            let said = format!("账号随机战仅 {} 场，暂不评定实力。原始战绩仍可查看。", int(opening::account_games(p)));
            pen.say(r, "p13", Words::Text(said), false, 0.0);
        } else if guessed.is_some() {
            pen.tip(r, "name_hidden");
        }
        let tier = roman(p.ship.tier);
        let tier_ink = known.map_or((12.0, 600, self.or_dead(TIER)), |at| (13.0, 700, dark(at)));
        if card("Tier") {
            pen.text(tier, place(4.0 + TIER_W / 2.0), top + (h - 20.0) / 2.0 + base(20.0, tier_ink.0), Align::Center, tier_ink);
        }
        if ground.is_some() && !random(m) {
            pen.tip(Rect::new(if c.mirror { place(4.0 + TIER_W) } else { place(4.0) }, top, TIER_W, h), "pull");
        }

        // 海猴式: the division's number on a badge at the block's outer top corner, in a colour of its own, off the pull
        // scale (user, 2026-12-17: "船名旁边的染颜色的组队标识（带数字区分哪一队）"; "车队标记单独的底色画上去")
        if let Some(k) = self.chip {
            // it is no part of the block: in the dark its rim is the card's
            if lit {
                pen.rating_from(plate);
            }
            let r = Rect::new(if c.mirror { place(11.0) } else { place(-6.0) }, top - 1.0, 17.0, 17.0);
            pen.fill(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 6.0, WHITE);
            chip(pen, k, r, dead);
            pen.tip(r, "division_chip");
            plate = pen.items.len();
        }
        // the ship and its marks, then the player, then his 分量 and his division's; one line has the ship alone
        let from = if card("Tier") { 4.0 + TIER_W + 6.0 } else { 8.0 };
        let names = cell.w - from;
        let own = pull_text(m, p).filter(|_| card("Pull"));
        let team = self.div.filter(|_| card("Div")).map(|d| format!("{} {:+.1}", crate::lang::t("车队"), d.pull));
        let last = [own, team].into_iter().flatten().collect::<Vec<_>>().join("  ");
        let three = !short && !last.is_empty();
        // three lines are set smaller
        let (ship_size, name_size, mark) = if three { (14.0, 12.0, (10.0, 12.0)) } else { (15.0, 13.0, (11.0, 15.0)) };
        let ink = (ship_size, if p.is_self { 700 } else { 400 }, if dead && known.is_some() { SUNK_NAME } else { self.or_dead(INK) });
        // the ship keeps three characters; marks that do not fit beside it go after his name on line two, which is cut
        // for them down to 24 so a five-character mark fits (user, 2026-12-16: "放不下就写到id那里，省略部分id，展开位置大就能显示全了"); what still
        // does not fit is left to the opened player
        let named = if card("Player") { 24.0 } else { 0.0 };
        let keep = pen.width(p.ship_name(pen.zh), ink).min(45.0);
        let (mut marked, mut moved) = (0.0, 0.0);
        let (mut marks, mut later) = (Vec::new(), Vec::new());
        for mut t in if short || !card("Tags") { Vec::new() } else { tags(m, p, self.core, alone(m, p)) } {
            let mut w = mark_w(pen, t.0, mark.0) + 3.0;
            // "Super Unicum", 神佬 in English, has no room at 1060 on either line: "Super" does
            if t.0 == "神佬" && keep + marked + w > names && named + moved + w > names {
                t.0 = "顶尖";
                w = mark_w(pen, t.0, mark.0) + 3.0;
            }
            if keep + marked + w <= names {
                marked += w;
                marks.push(t);
            } else if named + moved + w <= names {
                moved += w;
                later.push(t);
            }
        }
        // the top and the height of each line there is
        let b = top + 3.0;
        let second = !short && (card("Player") || !later.is_empty());
        let [one, two, third] = match (three, second) {
            (true, true) => [(b, 16.0), (b + 16.0, 13.0), (b + 29.0, 11.0)],
            (true, false) => [(b + 3.0, 18.0), (0.0, 0.0), (b + 23.0, 14.0)],
            (false, true) => [(b + 2.0, 20.0), (b + 22.0, 17.0), (0.0, 0.0)],
            (false, false) => [(top + (h - 20.0) / 2.0, 20.0), (0.0, 0.0), (0.0, 0.0)],
        };
        let line = |(at, lh): (f32, f32), size: f32| at + base(lh, size);
        let ship = pen.ellipsis_raw(p.ship_name(pen.zh), names - marked, ink);
        pen.styled(&ship, place(from), line(one, ink.0), c.outer(), ink, TextStyle { strike: dead, ..Default::default() });
        // the marks after what is on their line, each `at` from the block's outer edge
        let put = |pen: &mut Pen, mut at: f32, (y, lh): (f32, f32), marks: Vec<Mark>| {
            for t in marks {
                let w = mark_w(pen, t.0, mark.0);
                self.mark(pen, Rect::new(if c.mirror { place(at + w) } else { place(at) }, y + (lh - mark.1) / 2.0, w, mark.1), t, mark.0);
                at += w + 3.0;
            }
        };
        let wide = pen.width(&ship, ink);
        put(pen, from + wide + 3.0, one, marks);
        let name_ink = known.map_or((name_size, 400, self.or_dead(MUTE)), |at| (name_size, 600, dark(at)));
        if second {
            let wide = if card("Player") { pen.cut(&p.shown_name(), place(from), line(two, name_size), names - moved, c.outer(), name_ink) + 3.0 } else { 0.0 };
            put(pen, from + wide, two, later);
        }
        if three {
            pen.cut(&last, place(from), line(third, 11.0), names, c.outer(), (11.0, 600, name_ink.2));
        }
        if lit {
            pen.rating_from(plate);
        }
    }

    /// A mark on `r`, solid in its colour with white text so it stands off the pale block (user, 2026-12-17: "标签单独加色块").
    fn mark(&self, pen: &mut Pen, r: Rect, (text, color, tip): Mark, size: f32) {
        pen.fill(r.x, r.y, r.w, r.h, 3.0, if self.dead { Color::hex(0x52606d, 1.0) } else if text == "核心" { INK } else { color });
        pen.text(text, r.x + r.w / 2.0, r.y + base(r.h, size), Align::Center, (size, 600, WHITE));
        pen.tip(r, tip);
    }

    /// 标签 in a column of their own, two on two lines, one on one; a long one is set smaller.
    fn tags(&self, pen: &mut Pen, cell: &Cell) {
        let Self { m, p, c, top, h, .. } = *self;
        let mut all = tags(m, p, self.core, alone(m, p));
        all.truncate(if self.short { 1 } else { 2 });
        let step = 18.0;
        let mut y = top + (h - step * all.len() as f32) / 2.0 + 1.5;
        for t in all {
            let size = (11.0 * (cell.w - 6.0) / pen.width(t.0, (11.0, 600, INK))).clamp(8.0, 11.0);
            let w = mark_w(pen, t.0, size).min(cell.w);
            self.mark(pen, Rect::new(if c.mirror { cell.left(c) + cell.w - w } else { cell.left(c) }, y, w, 15.0), t, size);
            y += step;
        }
    }

    /// A ranked battle's own figures, the ship's over the account's: the win rate and base experience put on the random
    /// scale (`fetch::ranked`), so the eight bands hold; the damage stays raw (no curve for it).
    fn ranked(&self, pen: &mut Pen) {
        let (p, c) = (self.p, self.c);
        let [first @ (first_size, one), second @ (second_size, two)] = self.sizes();
        // 场次 made room for the base experience once the battle is settled
        let cols: Vec<&Cell> = c.figs().filter(|cell| !c.is_xp(cell)).collect();
        // the outermost of the three go first where there is no room
        let at = |k: usize| (k + cols.len()).checked_sub(3).map(|k| cols[k]);
        let Some(r) = &p.ranked else {
            // the heads say 本船 / 联赛: random numbers under them would read as ranked ones
            for cell in cols {
                self.dash(pen, cell, first);
                self.dash(pen, cell, second);
            }
            return;
        };
        let eq = r.eq.unwrap_or_default();
        match r.ship {
            Some(s) => {
                if let Some(cell) = at(0) {
                    let few = (first_size, 700, self.or_dead(Color::hex(LT[0], 1.0)));
                    pen.num_put(&int(Some(s.rank_battles)), c.end(cell), one, Align::Right, if s.rank_battles < 20.0 { few } else { self.plain(first_size, INK) });
                }
                if let Some(cell) = at(1) {
                    let wr = eq.ship_win_rate.or(Some(s.win_rate));
                    fitted_num(pen, pct(wr, 1), c.end(cell), one, c.text_room(cell), (first_size, 500, self.or_dead(lt(level(wr, &WIN)))));
                }
                if let Some(cell) = at(2) {
                    pen.num_put(&wan(Some(s.damage)), c.end(cell), one, Align::Right, self.plain(first_size, INK));
                }
            }
            None => cols.iter().for_each(|cell| self.dash(pen, cell, first)),
        }
        match r.league {
            Some(l) => {
                let grey = l.battles < 20.0;
                let ink = if grey { self.plain(second_size, SOFT) } else { (second_size, 700, self.or_dead(league_color(l.league))) };
                if let Some(cell) = at(0) {
                    pen.num_put(&int(Some(l.battles)), c.end(cell), two, Align::Right, ink);
                }
                if let Some(cell) = at(1) {
                    fitted_num(pen, pct(Some(l.wins * 100.0 / l.battles.max(1.0)), 1), c.end(cell), two, c.text_room(cell), self.plain(second_size, if grey { SOFT } else { LABEL }));
                }
            }
            None => [at(0), at(1)].into_iter().flatten().for_each(|cell| self.dash(pen, cell, second)),
        }
        if let Some(cell) = at(2) {
            pen.num_put(&int(eq.xp.or(r.rank.avg(r.rank.xp))), c.end(cell), two, Align::Right, self.plain(second_size, LABEL));
        }
        let (left, right) = c.grid();
        pen.tip(Rect::new(left - 5.0, self.y, right - left, 40.0), "ranked_row");
    }

    /// A column of the picked figures (A 主次, user 2026-12-17: "用A"): line one 13/500 in ink or its level, line two 11.5 in
    /// grey, coloured only at the ends of the scale, so the eye reads line one first.
    fn figs(&self, pen: &mut Pen, cell: &Cell, figs: [Option<Fig>; 2]) {
        for (first, f, at) in [(true, figs[0], self.sizes()[0]), (false, figs[1], self.sizes()[1])] {
            let Some(f) = f else { continue };
            let ((size, line), weight) = (at, if first { 700 } else { 400 });
            if matches!(f, Fig::Dealt | Fig::LiveXp) {
                self.link(pen, Rect::new(cell.left(self.c), if first { self.y } else { self.y + 20.0 }, cell.w, if first { 20.0 } else { 17.0 }));
            }
            let Some((_, text, tone)) = figure(self.m, self.p, f, self.v.prefs.score) else {
                self.dash(pen, cell, at);
                continue;
            };
            let ink = match tone.ink().filter(|_| self.dyed(f.key())) {
                Some(color) if first || tone.end() => (size, if matches!(tone, Hue::Few) { 700 } else { weight }, self.or_dead(color)),
                _ if first => (size, weight, self.or_dead(INK)),
                _ => (size, weight, self.or_dead(LABEL)),
            };
            if text.starts_with('≈') {
                pen.num_figure(&text, self.c.end(cell), line, Align::Right, ink, DEAD);
            } else if is_num_text(&text) {
                // 100.0% alone needs it: the size is one that the others fit at
                fitted_num(pen, text, self.c.end(cell), line, self.c.text_room(cell), ink);
            } else {
                fitted(pen, text, self.c.end(cell), line, self.c.text_room(cell), ink);
            }
        }
    }

    /// A figure that has its column to itself, or its line one in a one-line row: large, in the middle.
    fn lone(&self, pen: &mut Pen, cell: &Cell, f: Fig) {
        let (c, size) = (self.c, self.alone());
        if matches!(f, Fig::Dealt | Fig::LiveXp) {
            self.link(pen, Rect::new(cell.left(c), self.top, cell.w, self.h));
        }
        let line = |size: f32| self.top + (self.h - 22.0) / 2.0 + base(22.0, size);
        let Some((_, text, tone)) = figure(self.m, self.p, f, self.v.prefs.score) else {
            return self.dash(pen, cell, (size, line(size)));
        };
        let room = c.text_room(cell);
        let numeric = is_num_text(&text);
        let size = if numeric { fitting_num(pen, &text, size, room) } else { fitting(pen, &text, size, room) };
        let ink = (size, 700, self.or_dead(tone.ink().filter(|_| self.dyed(f.key())).unwrap_or(INK)));
        if text.starts_with('≈') {
            pen.num_figure(&text, c.end(cell), line(size), Align::Right, ink, DEAD);
        } else if numeric {
            pen.num_ell(&text, c.end(cell), line(size), room, Align::Right, ink);
        } else {
            pen.ell(&text, c.end(cell), line(size), room, Align::Right, ink);
        }
    }

    /// What he got, once the battle is settled, in the colour of what that is over what was due to him.
    fn gained(&self, pen: &mut Pen, cell: &Cell) {
        let Self { c, top, h, .. } = *self;
        let (x, size) = (c.xp_end(cell), self.alone());
        self.link(pen, Rect::new(cell.left(c), top, cell.w, h));
        let Some((d, got)) = self.did.and_then(|d| Some((d, d.xp?))) else {
            return self.dash(pen, cell, (size, top + base(h, size)));
        };
        let ratio = d.due_xp.filter(|&due| due > 0.0).map(|due| got / due);
        let color = Hue::Band(earned(self.m, d)).ink().filter(|_| self.dyed(Fig::LiveXp.key())).unwrap_or(INK);
        let text = int(Some(got));
        pen.num_put(&text, x, top + base(h, size), Align::Right, (size, 700, color));
        let said = match ratio {
            Some(r) => format!("裸经验 {}，是他平时水平的 {r:.2} 倍，颜色按这个倍数分档。本队最高 {}。", int(Some(got)), int(Some(c.most))),
            None => format!("裸经验 {}。本队最高 {}。", int(Some(got)), int(Some(c.most))),
        };
        let said = if self.pick.is_some() { said + "点开看明细" } else { said };
        pen.say(Rect::new(cell.left(c), top, cell.w, h), "xp_due", Words::Text(said), false, 0.0);
    }

    /// The centre figure. The whole column switches together, even when one player has no damage record.
    fn middle(&self, pen: &mut Pen, cell: &Cell) {
        let Self { m, v, p, did, c, dead, top, h, .. } = *self;
        let (x, w) = (cell.left(c), cell.w);
        let mx = x + w;
        let alone = self.alone();
        if c.live {
            let at = Rect::new(x, top + (h - 22.0) / 2.0, w, 22.0);
            let grey = greyed(m, dead);
            let damage = did.map_or(Dealt::Unknown, |d| m.dealt(p, d));
            let blamed = did.is_some_and(|d| d.blame.is_some());
            if did.is_some() && !blamed {
                self.link(pen, at);
            }
            // [our, their] players' damage is short by what their victims lost without a name on it
            let faint = did.is_some_and(|d| !d.exact) && m.named.get(usize::from(c.enemy)).copied().flatten().is_some_and(|n| n < FAINT);
            // the figure alone, no ground (user, 2026-12-30: "我是说染色字体，不做背景")
            let color = match did.and_then(|d| d.band).filter(|_| self.dyed("Middle")) {
                _ if grey => DEAD,
                _ if blamed => THEM,
                _ if damage == Dealt::Unknown => SOFT,
                Some(b) if matches!(damage, Dealt::Exact(_) | Dealt::Floor(_)) => Color::hex(BT[usize::from(b).min(6)], if faint { 0.65 } else { 1.0 }),
                // an estimate, or no yardstick for him yet
                _ => INK,
            };
            let text = if blamed { crate::lang::t("战犯").into_owned() } else { block_wan(damage) };
            // it may stand 5 px out of the column, which those beside it leave free, so that all are of one size
            if blamed {
                let size = fitting(pen, &text, alone, w + 5.0);
                pen.text(&text, mx, top + base(h, size), Align::Right, (size, 700, color));
            } else {
                let size = fitting_num(pen, text.trim_start_matches('≈'), alone, w + 5.0);
                pen.num_figure(&text, mx, top + base(h, size), Align::Right, (size, 700, color), DEAD);
            }
            pen.tip(at, if blamed { "blame" } else if matches!(damage, Dealt::Live(_) | Dealt::After(_)) { "due_est" } else { "due" });
            return;
        }
        let line = top + (h - 22.0) / 2.0 + base(22.0, alone);
        let quiet = |text: &str| Some((text.to_string(), (alone.min(15.0), 400, MUTE)));
        let guess = p.estimate.filter(|_| p.status == "hidden");
        let rated = rating(m, p, rated_by(m, v.prefs.score));
        let score = match p.status.as_str() {
            "bot" => quiet("人机"),
            _ if p.waits("stats") => None, // a spinner
            // the estimated PR stands where a score would, in the colour of one but thinner: it is no score looked up
            "hidden" => guess.map_or_else(|| quiet("隐藏"), |g| Some((g.short(), (fitting(pen, &g.short(), alone, w + 5.0), 400, if self.dyed("Middle") { score_color(g.pr) } else { MUTE })))),
            "not-found" => quiet("未找到"),
            "unavailable" => quiet("失败"),
            _ => rated.as_ref().map_or_else(|| quiet("–"), |(x, hue)| Some((int(Some(*x)), (alone, 700, hue.ink().filter(|_| self.dyed("Middle")).unwrap_or(INK))))),
        };
        let Some((text, ink)) = score else {
            return pen.spin(mx - 13.0, line);
        };
        let ink = (ink.0, ink.1, self.or_dead(ink.2));
        // a score is never cut: it may lean past the column into the gap beside it
        if rated.is_some() && p.status == "ready" {
            pen.num_put(&text, mx, line, Align::Right, ink);
        } else if guess.is_some() {
            pen.text(&text, mx, line, Align::Right, ink);
        } else {
            pen.ell(&text, mx, line, w, Align::Right, ink);
        }
        if guess.is_some() {
            pen.tip(Rect::new(x, top, w, h), "estimate");
        }
    }
}

/// A mark's text, colour and tip.
type Mark = (&'static str, Color, &'static str);
fn mark_w(pen: &Pen, text: &str, size: f32) -> f32 {
    pen.width(text, (size, 600, INK)) + 4.0
}

/// 胜率贡献 as it is written.
fn pull_text(m: &Model, p: &Player) -> Option<String> {
    contribution(m, p).map(|(points, _)| format!("{points:+.1}"))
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
    if b.mode == "pvp" && !b.imported && !m.ended && !m.stalled && m.past.is_none() {
        let weight = weight(m, p);
        let alive = !matches!(weight, Some(None)) && !did(m, p).is_some_and(|x| x.sunk.is_some());
        if alive && let Some(d) = p.level_shift() && let Some(now) = super::side::display_chance_now(m).filter(|v| *v > 0. && *v < 1.) {
            let delta = now - radar_core::live::away::moved(now, -d);
            battle_cells.push(plain("水平补正", pp(delta, 1), "level_bias"));
        }
        if alive && let (Some(f), Some(Some(w))) = (m.weighed(), weight) {
            battle_cells.push(plain("沉没影响", pp(m.sinking_change(f, w), 1), "ship_impact"));
        }
    }
    let entry = m.combat_entry(b, p);
    if entry.is_some() || (p.p13.is_some() && b.mode == "pvp" && b.allies.players.len() == 12
        && b.enemies.players.len() == 12 && m.past.is_none())
    {
        let points = |score: Option<f64>| score.map_or_else(|| "–".into(), |v| format!("{v:.2}"));
        sections.push(DetailSection {
            title: "逐人评分",
            cells: vec![
                plain("综合实力", ground(m, p).and_then(|g| g.1).map_or_else(|| "–".into(), |v| int(Some(v))), "strength_score"),
                plain("本局累计表现", points(entry.and_then(|r| r.cumulative.score)), "cumulative_score"),
            ],
        });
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
            // looked up when the row is opened, however old the battle
            let tip = if m.past.is_some() { "detail_ship_now" } else { "detail_ship" };
            if let Some(sm) = &p.ship_modes {
                for (label, c) in [("本船单排", &sm.solo), ("本船双排", &sm.div2), ("本船三排", &sm.div3)] {
                    let graded = !m.random() || opening::grade_history(p, Some(c.battles));
                    ship_cells.push(mode_wr_cell(label.into(), c.battles, c.win_rate(), graded, tip));
                }
            } else if p.waits("ship_modes") {
                for label in ["本船单排", "本船双排", "本船三排"] {
                    ship_cells.push(DetailCell { name: label.into(), value: None, color: INK, tip, inflated: false });
                }
            } else {
                for label in ["本船单排", "本船双排", "本船三排"] {
                    ship_cells.push(DetailCell { name: label.into(), value: Some("–".into()), color: MUTE, tip, inflated: false });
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
    // without what the settings page has unticked; a section with nothing left goes too
    let hide = prefs.hide;
    for s in &mut sections {
        s.cells.retain(|c| match c.name.strip_prefix('近').and_then(|n| n.split_once('天')) {
            // 「近7天」 alone says there is nothing, or nothing yet, for all of 近期表现
            Some((_, "")) => Cells::ALL.iter().any(|n| n.starts_with("近{}天") && !n.contains("本船") && !hide.has(n)),
            Some((_, rest)) => shown(hide, &format!("近{{}}天{rest}")),
            None => shown(hide, &c.name),
        });
    }
    sections.retain(|s| !s.cells.is_empty());
    sections
}
fn shown(hide: Set<Cells>, name: &str) -> bool {
    debug_assert!(Cells::ALL.contains(&name), "{name} cannot be unticked: add it to `Cells` and to layout.html");
    !hide.has(name)
}

/// The sections of an opened player, `View::sections` by their places here.
pub(super) const SECTIONS: [&str; 6] = ["逐人评分", "本局", "本船", "近期表现", "账号生涯", "历届排位"];
const SECTION_HEAD: f32 = 24.0;

/// The opened player under his row, across his team's half: sections folded to their titles until one is clicked (user,
/// 2026-12-30: "展开玩家详情后各个整合的段默认折叠，点击展开"), then 小本本. Returns the bottom.
#[allow(clippy::too_many_arguments)]
fn detail(pen: &mut Pen, m: &Model, b: &Battle, p: &Player, row: Option<&Row>, v: &View, notes: Option<&Notes>, left: f32, width: f32, top: f32) -> f32 {
    let prefs = v.prefs;
    let pick = contribution::current(m).and_then(|panel| contribution::link(panel, account(p)?));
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
    let picked = row.and_then(|r| Some(format!("{} · {}", crate::lang::t(r.group()?), crate::lang::t(&r.label()?))));
    let seasons: Vec<String> = p.ranked.iter().filter(|_| shown(prefs.hide, "历届排位")).flat_map(|r| &r.seasons).map(season_line).collect();
    // each section: its place in `SECTIONS`, how high it is unfolded, and how much of that shows
    let blocks: Vec<(usize, f32, f32)> = sections.iter().map(|s| (s.title, 44.0 * s.cells.len().div_ceil(per) as f32))
        .chain((!seasons.is_empty()).then_some(("历届排位", 22.0 * seasons.len() as f32 + 4.0)))
        .map(|(title, full)| {
            let i = SECTIONS.iter().position(|s| *s == title).unwrap();
            let t = match v.fx.section {
                _ if v.sections >> i & 1 == 0 => 0.0,
                (Some(k), since) if k == i => anim::ease_at(&anim::DRAWER_OPEN, since, anim::DRAWER_OPEN_D),
                _ => 1.0,
            };
            (i, full, t)
        }).collect();
    let sec_h = blocks.iter().map(|(_, full, t)| 6.0 + SECTION_HEAD + full * t).sum::<f32>() - if blocks.is_empty() { 0.0 } else { 6.0 };
    let height = 16.0 + 28.0 + if picked.is_some() { 22.0 } else { 0.0 } + if why.is_some() { 26.0 } else { 0.0 } + sec_h;
    // 5. 小本本 under all of it, for anyone with an account
    let noting = notes.zip(p.account_id.as_deref());
    let (figures, height) = (height, height + noting.map_or(0.0, |(n, a)| 12.0 + notebook::panel_height(pen, n, a, width - 24.0, v.note_all)));
    pen.fill(left, top, width, height, 5.0, if v.prefs.neutral_dark() { dark::EXPANDED } else { HOVER });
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
    if let Some(picked) = picked {
        pen.cut(&picked, x, y + base(18.0, 14.0), width - 24.0, Align::Left, (14.0, 600, SOFT));
        y += 22.0;
    }
    if let Some(why) = why {
        let w = pen.ell(&why, x, y + base(22.0, 15.0), width - 24.0, Align::Left, (15.0, 400, MUTE));
        if p.estimate.is_some() {
            pen.tip(Rect::new(x, y, w, 22.0), "estimate");
        }
        y += 26.0;
    }
    for (k, &(i, full, t)) in blocks.iter().enumerate() {
        if k > 0 {
            y += 3.0;
            pen.fill(x, y, width - 24.0, 1.0, 0.0, DIVIDER);
            y += 3.0;
        }
        let head = Rect::new(x - 6.0, y, width - 12.0, SECTION_HEAD);
        let ink = (14.0, 600, if v.hover == Some(Hit::Section(i)) { INK } else { SOFT });
        let line = y + base(SECTION_HEAD, 14.0);
        pen.text(SECTIONS[i], x, line, Align::Left, ink);
        pen.put(if v.sections >> i & 1 == 1 { "▾" } else { "▸" }, x + pen.width(SECTIONS[i], ink) + 5.0, line, Align::Left, ink);
        pen.hit(head, Hit::Section(i));
        y += SECTION_HEAD;
        let body = |pen: &mut Pen| match sections.get(k) {
            Some(s) => cells(pen, &s.cells, pick, per, x, y, (width - 12.0) / per as f32),
            // the seasons, newest first, one line each across the width
            None => {
                pen.tip(Rect::new(x, y, width - 24.0, full), "ranked_seasons");
                for (n, line) in seasons.iter().enumerate() {
                    pen.ell(line, x, y + 22.0 * n as f32 + base(22.0, 15.0), width - 24.0, Align::Left, (15.0, 400, INK));
                }
            }
        };
        if t >= 0.999 {
            body(pen);
        } else if t > 0.0 {
            let (whole, shown) = (pen.clip, Rect::new(left, y, width, full * t));
            pen.item(Kind::PushClip { rect: shown, radius: 0.0 });
            pen.clip = parts::within(shown, whole);
            pen.with_group(0.0, 0.0, 1.0, (0.0, 0.0), t, body);
            pen.item(Kind::PopClip);
            pen.clip = whole;
        }
        y += full * t;
    }
    top + height
}

/// A section's cells, `per` to a line, each `col` wide.
fn cells(pen: &mut Pen, cells: &[DetailCell], pick: Option<ContributionPick>, per: usize, x: f32, y: f32, col: f32) {
    for (i, cell) in cells.iter().enumerate() {
        let (cx, cy) = (x + col * (i % per) as f32, y + 44.0 * (i / per) as f32);
        let size = if matches!(cell.name.as_str(), "本船输出高" | "本船输出低") {
            (14. * (col - 8.) / pen.width(&cell.name, (14., 400, MUTE))).clamp(10., 14.)
        } else { 14. };
        pen.text(&cell.name, cx, cy + base(18.5, size), Align::Left, (size, 400, MUTE));
        let tip = match cell.name.as_str() {
            "剩余血量" | "本局伤害" | "本局经验" | "点亮伤害" | "沉没时间" | "同水平沉于" | "同水平伤害" | "同期沉没经验" => "detail_battle",
            "按他平时" | "按同船平均" | "表现" => "due",
            "人品" => "detail_karma",
            _ => cell.tip,
        };
        let area = Rect::new(cx - 6.0, cy - 2.0, col, 44.0);
        pen.tip(area, tip);
        if pick.is_some() && matches!(cell.name.as_str(), "本局伤害" | "本局经验") {
            pen.hit(area, Hit::Contribution(pick));
        }
        match &cell.value {
            Some(value) => pen.figure(value, cx, cy + 18.5 + base(23.5, 17.0), Align::Left, (17.0, 600, cell.color), DEAD),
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
    // The tooltip below still shows the full names of imported groups.
    let (text, tw) = notebook::fit_tag(pen, text, 100.0, ink);
    let (w, h) = (tw + 8.0, 14.0);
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
    fn personal_strength_and_cumulative_exchange_are_independent() {
        // with a public record: the name block rates nobody without one
        let rated_combat = || {
            let mut m = crate::view::tests::with_combat();
            let team = &mut m.battle.as_mut().unwrap().allies.players;
            let overall = team[1].overall.clone();
            (team[0].status, team[0].flags, team[0].overall) = ("ready".into(), Default::default(), overall);
            team[0].overall.as_mut().unwrap().battles = 300.0;
            m
        };
        let m = rated_combat();
        let b = m.battle.as_ref().unwrap();
        let player = &b.allies.players[0];
        let values = |m: &Model, p: &Player| {
            build_sections(m, b, p, Prefs::default()).into_iter()
                .find(|s| s.title == "逐人评分").map(|s| s.cells.into_iter()
                .map(|c| (c.name, c.value.unwrap_or_default())).collect::<Vec<_>>())
        };
        let live = values(&m, player).expect("two separate ratings");
        let strength = int(Some(player.p13.unwrap().on_pr()));
        assert_eq!(live, vec![("综合实力".into(),strength.clone()),("本局累计表现".into(),"58.81".into())]);
        let mut m = m;
        let b = m.battle.clone().unwrap();
        let player = &b.allies.players[0];
        let row = &mut m.joint.as_mut().unwrap().combat.as_mut().unwrap().players[0];
        row.engagement.state = radar_cli::combat::State::Paused;
        row.engagement.score = None;
        let pause = build_sections(&m, &b, player, Prefs::default()).remove(0);
        assert_eq!(pause.cells[0].value.as_ref(),Some(&strength));
        assert_eq!(pause.cells[1].value.as_deref(),Some("58.81"));
        let hidden = Player { p13: None, ..player.clone() };
        let row = build_sections(&m, &b, &hidden, Prefs::default()).remove(0);
        assert_eq!(row.cells[0].value.as_deref(),Some("–"));
        assert_eq!(row.cells[1].value.as_deref(),Some("58.81"));
        // the same card as the name block's (user, 2026-12-30: "整体实力也换成新版 P20，和名牌一致")
        let rated = Player { p20: Some(radar_core::p20::Card { band: 4, display: 2098 }), ..player.clone() };
        let row = build_sections(&m, &b, &rated, Prefs::default()).remove(0);
        assert_eq!(row.cells[0].value.as_deref(),Some("2,098"));
        m.ended = true;
        let done = build_sections(&m, &b, player, Prefs::default()).remove(0);
        assert_eq!(done.cells[1].value.as_deref(), Some("58.81"));
        for invalid in ["account","viewer","ship","battle","future","duplicate","stale","stalled"] {
            let mut m = rated_combat();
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
        for (&ground, &text) in GRADE_GROUND.iter().zip(&GRADE_T) {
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
            (Lang::Ja, ["≈32k", "≈300k", "≈5k", "0k", "—"]),
            (Lang::En, ["≈32k", "≈300k", "≈5k", "0k", "—"]),
            (Lang::Zh, ["≈3.2w", "≈30.0w", "≈0.5w", "0.0w", "—"]),
            (Lang::Tw, ["≈3.2w", "≈30.0w", "≈0.5w", "0.0w", "—"]),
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
            let got = figure(&m, &enemy, Fig::Dealt, Rating::Ship).expect("Fig::Dealt");
            assert_eq!(got.1, want, "{lang:?} Fig::Dealt must be compact");
            assert!(matches!(got.2, Hue::Plain));

            let v = View {
                tab: Tab::Roster,
                size: (1060.0, 900.0),
                scale: 1.0,
                prefs: Prefs { lang, ape: true, figs, figs_live: Some(figs), ..Prefs::default() },
                ..View::default()
            };
            let p = super::super::page(&m, &Lists::default(), &v, &super::super::shots::Approx);
            let mut hits: Vec<(&str, f32, f32, f32)> = p
                .scene
                .items
                .iter()
                .filter(|i| i.id.0 == "e0")
                .filter_map(|i| match &i.kind {
                    // with a ≈ as large as the digits: the drawn one is smaller
                    Kind::Text { text, x, size, weight: weight @ ..=700, align: Align::Right, .. } if text == want.trim_start_matches('≈') => {
                        let w = super::super::shots::Approx.width(want, Style::face(Font::Ui), *size, *weight);
                        Some((text.as_str(), *x, w, *size))
                    }
                    _ => None,
                })
                .collect();
            // the centre, nearest the line between the teams, has it too, as large as the one with a column to itself
            hits.sort_by(|a, b| a.1.total_cmp(&b.1));
            let centre = hits.remove(0);
            assert_eq!(centre.3, hits[0].3, "{lang:?}: {centre:?} {hits:?}");
            // Three Fig::Dealt slots: k=0 (48), k=1 (54), k=3 (48, row 2).
            assert_eq!(hits.len(), 3, "{lang:?}: expected 3 un-truncated '{want}' cells in e0, got {hits:?}");
            for &(_, _, w, size) in &hits {
                assert!(w <= lane::usual(1, Slot::Figs([Some(Fig::Dealt); 2])), "{lang:?} size={size}: '{want}' width {w} exceeds max column");
            }
            // Slot 0 and slot 3 share column 0's right x, the outermost on their side, and must fit within its 48
            // without clipping.
            let max_x = hits.iter().map(|h| h.1).fold(f32::NEG_INFINITY, f32::max);
            let col0: Vec<_> = hits.iter().filter(|h| (h.1 - max_x).abs() < 0.5).collect();
            let col1: Vec<_> = hits.iter().filter(|h| (h.1 - max_x).abs() >= 0.5).collect();
            assert_eq!((col0.len(), col1.len()), (2, 1), "{lang:?}: {hits:?}");
            for h in &col0 {
                assert!(h.2 <= lane::usual(0, Slot::Figs([Some(Fig::Dealt); 2])), "{lang:?}: '{want}' width {} exceeds its column", h.2);
            }
            assert!(col0.iter().all(|h| h.1 - h.2 >= col1[0].1 + 3.0 - 0.1), "{lang:?}: col0 overlaps col1: {hits:?}");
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
            // at the edge by the centre line
            Kind::Text { x, y, weight, .. } => *weight == 700 && (*x == at.x || *x == at.right()) && at.contains(at.x, *y - 5.0),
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
        // no ground, and the text in the grey of the sunk
        let grey = |k: &[Kind<Style>]| k.iter().all(|k| matches!(k, Kind::Text { color, .. } if *color == DEAD));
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
                    assert!(got.len() == 1 && !grey(&got), "{state}, ape {ape}, {e} {i}: {got:?}");
                    assert_eq!(got, block(&with, e, i), "{state}, ape {ape}, {e} {i}");
                }
                assert!(block(&p, false, 3).iter().any(|k| matches!(k, Kind::Text { text, color, .. } if text == "战犯" && *color == THEM)), "{state}: 战犯 in red");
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
                    // half the gap: at 1060 场均's extra width is out of it
                    let half_gap = if width > 1100.0 { 10.0 } else { 5.0 };
                    assert!(((inner - centre).abs() - half_gap).abs() < 0.1);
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
        // without its decimal: with Inter's figures 100.0% is wider than the column even at 10.5
        assert!(page.scene.items.iter().any(|i| i.id.0 == "e0" && matches!(&i.kind, Kind::Text { text, .. } if text == "100%")));
    }

    /// 场均 is given its extra width at the default window too, out of the gap between the teams; under a scrollbar the
    /// three columns stay, and 「10.2w」 is hardly smaller.
    #[test]
    fn the_third_column_is_wider_and_holds_a_damage_of_six_digits() {
        let mut b = super::super::tests::fixture();
        b.allies.players[0].ship_stats.as_mut().unwrap().avg_damage = Some(102_360.0);
        let m = Model { battle: Some(b), ..Default::default() };
        // the columns at their least with a part of the extra, with all of it, and at their usual width
        for (width, part) in [(1050.0, 0.4), (1060.0, 1.0), (1148.0, 1.0)] {
            let v = View { tab: Tab::Roster, size: (width, 900.0), scale: 1.0, ..View::default() };
            let page = super::super::page(&m, &Lists::default(), &v, &super::super::shots::Approx);
            let end = |name: &str| {
                let mut xs: Vec<f32> = page.scene.items.iter().filter_map(|i| match &i.kind {
                    Kind::Text { text, x, align: Align::Right, .. } if text == name => Some(*x),
                    _ => None,
                }).collect();
                xs.sort_by(f32::total_cmp);
                xs[0] // ours: the enemy's columns are mirrored
            };
            let (one, two, three) = (end("船场次"), end("船胜率"), end("船场均"));
            let [first, second] = [Fig::ShipWin, Fig::ShipDamage].map(|f| lane::usual(1, Slot::Figs([Some(f), None])));
            assert_eq!(second - first, 5.0);
            assert!(three - two >= two - one + 5.0 * part - 0.1 || width < 1100.0, "{width}: {one} {two} {three}");
            assert!(three - two >= 38.0 + 3.0 + 5.0 * part - 0.1, "{width}: {one} {two} {three}");
            let size = page.scene.items.iter().find_map(|i| match &i.kind {
                Kind::Text { text, size, .. } if i.id.0 == "a0" && text.starts_with("10.2") => Some(*size),
                _ => None,
            });
            // as large as line two ever is without room to spare (`pair`)
            assert!(size.is_some_and(|s| s >= 11.5), "{width}: {size:?}");
        }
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
                for (enemy, i, value) in [(false, 0, "+12.5"), (false, 1, "+6.7"), (true, 0, "-9.4"), (false, 3, "+0.3"), (true, 4, "–")] {
                    let row = page.hits.iter().find(|h| h.1 == Hit::Player(enemy, i)).unwrap().0;
                    let x = if enemy && !is_compact(v.size) { row.x + row.w - 22.0 } else { row.x + 22.0 };
                    assert!(page.scene.items.iter().any(|item| matches!(&item.kind,
                        Kind::Text { text, x: at, y, align: Align::Center, .. } if text == value && (*at - x).abs() < 4.0 && row.contains(*at, *y + 5.0)
                    )), "{width} ape={ape} missing {value}");
                }
            }
        }
    }

    #[test]
    fn contribution_cell_uses_the_players_bands_without_green_or_grey() {
        use crate::view::tests::{fixture, Flat};
        use radar_core::live::divisions::PlayerPull;
        let b = fixture();
        let account = account(&b.allies.players[0]).unwrap();
        let mut m = Model { battle: Some(b), ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), ..View::default() };
        for (points, hex) in [(-9.0, Some(0xff9998)), (-8.0, Some(0xffb465)), (-4.0, Some(0xf6d549)), (-1.5, None), (1.5, None), (3.9, None),
                              (4.0, Some(0x65d1e9)), (8.0, Some(0xce9cf9)), (12.0, Some(0xa887ff))] {
            m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points }];
            let page = super::super::page(&m, &Lists::default(), &v, &Flat);
            let row = page.hits.iter().find(|h| h.1 == Hit::Player(false, 0)).unwrap().0;
            let fills: Vec<Color> = page.scene.items.iter().filter_map(|i| match i.kind {
                Kind::Fill { rect, color, .. } if rect.w == 40.0 && rect.contains(row.x + 22.0, row.y + 12.0) => Some(color),
                _ => None,
            }).collect();
            assert_eq!(fills, hex.map(|h| Color::hex(h, 1.0)).into_iter().collect::<Vec<_>>(), "{points}");
        }
    }

    /// User, 2026-12-30: "隐藏玩家按照估计正常染色". Their grounds go by what is estimated of them, in the bands of everyone
    /// else: 胜率贡献 by its own figure, the name by the PR estimated of him, or by that figure where there is none.
    #[test]
    fn a_hidden_player_is_coloured_by_what_is_estimated_of_him() {
        if radar_core::p20::is_stub() { return; }
        use radar_core::live::divisions::PlayerPull;
        use crate::view::tests::{fixture, written, Flat};
        let mut b = fixture();
        let p = &mut b.allies.players[1];
        (p.status, p.is_self) = ("hidden".into(), false);
        let account = account(p).unwrap();
        let mut m = Model { battle: Some(b), ..Default::default() };
        let mut look = |points, pr: Option<f64>, plain: &str| {
            m.battle.as_mut().unwrap().allies.players[1].estimate = pr.map(|pr| crate::battle::Guess { pr, band: None, games: 3 });
            m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points }];
            let mut prefs = Prefs::default();
            prefs.set_layout(serde_json::from_str(plain).unwrap());
            let v = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs, ..View::default() };
            let page = super::super::page(&m, &Lists::default(), &v, &Flat);
            let ground = |w: f32| page.scene.items.iter().filter(|i| i.id.0 == "a1").find_map(|i| match i.kind { Kind::Fill { rect, color, .. } if rect.w == w => Some(color), _ => None });
            let ink = page.scene.items.iter().filter(|i| i.id.0 == "a1").find_map(|i| match &i.kind { Kind::Text { text, color, .. } if text.starts_with('约') => Some(*color), _ => None });
            assert!(written(&page).contains(&format!("{points:+.1}")) && !written(&page).contains(&format!("≈{points:+.1}")));
            (ground(40.0), ground(NAME_BLOCK), ink)
        };
        let tint = |band: usize, a| Some(Color::hex(GRADE_GROUND[band], a));
        // nothing but the model's figure: both by that, and no ground in the middle band
        assert_eq!(look(-1.6, None, "{}"), (tint(2, 1.0), tint(2, 0.4), None));
        assert_eq!(look(-1.0, None, "{}"), (None, None, None));
        // met before: the name and 约N by the PR
        assert_eq!(look(-1.6, Some(1900.0), "{}"), (tint(2, 1.0), tint(4, 0.4), Some(score_color(1900.0))));
        assert_eq!(look(-1.0, Some(600.0), "{}"), (None, tint(1, 0.4), Some(score_color(600.0))));
        // the switches hold for him too
        assert_eq!(look(-1.6, Some(1900.0), r#"{"plain":["Name","Pull","Middle"]}"#), (None, None, Some(MUTE)));
    }

    /// User, 2026-12-30: "胜率贡献染色规则和玩家染色规则一致". A sunk player's 胜率贡献 keeps a faded ground as his name does.
    #[test]
    fn the_contribution_of_a_sunk_player_fades_with_his_name() {
        use radar_core::live::divisions::PlayerPull;
        use crate::view::tests::{fixture, Flat};
        let b = fixture();
        let account = account(&b.enemies.players[1]).unwrap();
        let mut m = Model { battle: Some(b), ..Default::default() };
        m.did = vec![PlayerNow { account, damage: 9_000.0, exact: true, band: Some(1), sunk: Some(300.0), ..Default::default() }];
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), ..View::default() };
        for (points, want) in [(-9.0, Some(0)), (5.0, Some(4)), (2.0, None)] {
            m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points }];
            let page = super::super::page(&m, &Lists::default(), &v, &Flat);
            let row = || page.scene.items.iter().filter(|i| i.id.0 == "e1");
            let ground = row().find_map(|i| match i.kind { Kind::Fill { rect, color, .. } if rect.w == 40.0 => Some(color), _ => None });
            let ink = row().find_map(|i| match &i.kind { Kind::Text { text, color, .. } if *text == format!("{points:+.1}") => Some(*color), _ => None });
            assert_eq!(ground, want.map(|band: usize| Color::hex(GRADE_GROUND[band], 0.16)), "{points}");
            assert_eq!(ink, Some(if want.is_some() { SUNK_NAME } else { DEAD }), "{points}");
        }
    }

    /// The ≈ of damage that is not exact: smaller than the digits, in one grey, clear of them, which stand where the exact
    /// ones do (user, 2026-12-30: "+统一改成≈", "并且小点不占用视觉").
    #[test]
    fn the_mark_of_an_estimate_is_small_and_moves_no_digit() {
        use crate::view::tests::{fixture, Flat};
        let b = fixture();
        let seats = [&b.allies.players[1], &b.enemies.players[1]].map(|p| account(p).unwrap());
        let mut m = Model { battle: Some(b), ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1060.0, 900.0), ..View::default() };
        let mut drawn = |exact| {
            m.did = seats.map(|account| PlayerNow { account, damage: 54_000.0, exact, band: Some(3), ..Default::default() }).into();
            let p = super::super::page(&m, &Lists::default(), &v, &Flat);
            ["a1", "e1"].map(|row| {
                let find = |want: &str| p.scene.items.iter().filter(|i| i.id.0 == row).find_map(|i| match &i.kind {
                    Kind::Text { text, x, align, size, color, .. } if text == want => Some((*x, *align, *size, *color)),
                    _ => None,
                });
                (find("5.4w").unwrap(), find("≈"))
            })
        };
        let (seen, exact) = (drawn(false), drawn(true));
        for ((digits, mark), (settled, none)) in seen.into_iter().zip(exact) {
            assert_eq!((digits, none), (settled, None));
            let (mark, wide) = (mark.unwrap(), 4.0 * digits.2 / 2.0);
            let left = if digits.1 == Align::Right { digits.0 - wide } else { digits.0 };
            assert!(mark.2 <= 0.6 * digits.2 && mark.3 == DEAD && mark.0 + mark.2 / 2.0 <= left, "{mark:?} {digits:?}");
        }
    }

    /// 石墨黑 and 雾黑 keep the plates light with their dark ink. That ink must stay on them: in the column 分量, straight
    /// on the dark card, it could not be read (2026-12-31).
    #[test]
    fn a_pull_reads_in_every_dark_style_on_a_plate_or_in_its_column() {
        if radar_core::p20::is_stub() { return; }
        use crate::view::tests::{fixture, p13, Flat};
        use radar_core::live::divisions::PlayerPull;
        let lum = |c: Color| {
            let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.05 + 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        };
        // each text of a page that `pick` takes, with its contrast to what lies under it
        let contrasts = |page: &Page, pick: &dyn Fn(&str, f32, Align) -> bool| {
            let mut under: Vec<(Rect, Color)> = Vec::new();
            let mut found = Vec::new();
            for i in &page.scene.items {
                match &i.kind {
                    Kind::Fill { rect, color, .. } => under.push((*rect, *color)),
                    Kind::Text { text, x, y, align, size, line_height, color, .. } if pick(text, *size, *align) => {
                        let at = match align { Align::Left => x + 2.0, Align::Center => *x, Align::Right => x - 2.0 };
                        let bg = under.iter().filter(|(r, _)| r.contains(at, y + line_height / 2.0)).fold(Color::hex(0, 1.0), |bg, (_, c)| Color {
                            r: c.r * c.a + bg.r * (1.0 - c.a), g: c.g * c.a + bg.g * (1.0 - c.a), b: c.b * c.a + bg.b * (1.0 - c.a), a: 1.0,
                        });
                        let (a, b) = (lum(*color), lum(bg));
                        found.push((text.clone(), a.max(b) / a.min(b)));
                    }
                    _ => {}
                }
            }
            found
        };
        let mut pulled = Model { battle: Some(fixture()), ..Default::default() };
        let account = account(&pulled.battle.as_ref().unwrap().enemies.players[0]).unwrap();
        // everyone picked for a look: their reasons are written on the plates
        let mut watched = Model { battle: Some(fixture()), ..Default::default() };
        let b = watched.battle.as_mut().unwrap();
        b.mode = "pvp".into();
        let mut one = b.enemies.players[0].clone();
        one.flags = Default::default();
        one.p13 = p13(3);
        one.overall.as_mut().unwrap().battles = 600.0;
        b.enemies.players = (0..12).map(|i| Player { account_id: Some((980 + i).to_string()), p20: Some(radar_core::p20::Card { band: 3, display: 1611 - i }), ..one.clone() }).collect();
        for dark_style in [DarkStyle::Original, DarkStyle::Graphite, DarkStyle::Fog] {
            let mut figs = FIGS;
            (figs[0], figs[3]) = (Some(Fig::Pull), Some(Fig::Pull));
            let prefs = Prefs { dark: true, dark_style, figs, ape: true, ..Prefs::default() };
            let v = View { tab: Tab::Roster, size: (1060.0, 900.0), prefs, ..View::default() };
            for points in [-9.0, -5.0, -2.0, 0.3, 2.0, 5.0, 9.0, 13.0] {
                pulled.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points }];
                let said = format!("{points:+.1}");
                let got = contrasts(&super::super::page(&pulled, &Lists::default(), &v, &Flat), &|text, _, _| text == said);
                assert_eq!(got.len(), 3, "the plate and two lines of the column: {got:?}");
                assert!(got.iter().all(|(_, c)| *c >= 4.5), "{dark_style:?}: {got:?}");
            }
            // The placeholder pull of a hidden enemy must not replace the estimate.
            let mut estimated = Model { battle: pulled.battle.clone(), frame: pulled.frame.clone(), ..Default::default() };
            let battle = estimated.battle.as_mut().unwrap();
            battle.mode = "pvp".into();
            let enemy = &mut battle.enemies.players[0];
            enemy.status = "hidden".into();
            enemy.is_self = false;
            enemy.overall = None;
            enemy.level_bias = Some(-0.20);
            let page = super::super::page(&estimated, &Lists::default(), &v, &Flat);
            assert_eq!(page.scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { text, .. } if text == "≈")).count(), 0);
            let got = contrasts(&page, &|text, _, _| text == "+5.0");
            assert_eq!(got.len(), 3, "{dark_style:?}: {got:?}");
            assert!(got.iter().all(|(_, c)| *c >= 4.5), "{dark_style:?}: {got:?}");
            let got = contrasts(&super::super::page(&watched, &Lists::default(), &v, &Flat), &|_, size, align| size == 11.0 && align != Align::Center);
            assert!(!got.is_empty() && got.iter().all(|(_, c)| *c >= 4.5), "{dark_style:?}: {got:?}");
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
        for (m, heads, middle) in [(before, random, "单船表现"), (live, random, "本局伤害"), (ranked, ["场次", "胜率", "场均"], "单船表现")] {
            // At 1146 each column has exactly its usual width.
            let v = View { tab: Tab::Roster, size: (1146.0, 900.0), scale: 1.0, prefs: Prefs { score: Rating::Ship, ..Default::default() }, ..View::default() };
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
            // the centre's own head, at the right of its column on both sides too
            let own = pair(ends(None).into_iter().filter(|t| t.0 == middle).map(|t| t.1).collect(), middle);
            let twice = own[0] + own[1] - if middle == "本局伤害" { DAMAGE } else { 50.0 };
            for (k, [ours, theirs]) in at.into_iter().enumerate() {
                // text ends 5 short of its column's right edge
                let slot = Slot::Figs([Some(if k == 2 { Fig::ShipDamage } else { Fig::ShipWin }), None]);
                let (left, right) = (theirs + 5.0 - lane::usual(k, slot), ours + 5.0);
                assert!((left + right - twice).abs() < 0.1, "{middle}: {} is not mirrored: {at:?} about {}", heads[k], twice / 2.0);
            }
            let under = |id: &str, side: usize| at.map(|x| ends(Some(id)).into_iter().filter(|t| (t.1 - x[side]).abs() < 0.1).map(|t| t.0).collect::<Vec<_>>());
            let (ours, theirs) = (under("a0", 0), under("e0", 1));
            assert!(ours.iter().all(|c| c.len() == 2), "{middle}: two lines under each head: {ours:?}");
            assert_eq!(ours, theirs, "{middle}: the same man's figures under the same heads");
        }
    }

    /// 1060 wide, as the window opens, with a scroll bar: no column is left out before, during or after a battle.
    #[test]
    fn the_usual_window_has_room_for_every_column() {
        use crate::view::tests::{fixture, Flat};
        let b = fixture();
        let seats = [&b.allies.players[1], &b.enemies.players[1]].map(|p| account(p).unwrap());
        let mut m = Model { battle: Some(b), ..Default::default() };
        let v = View { tab: Tab::Roster, size: (1060.0, 300.0), scale: 1.0, prefs: Prefs { ape: true, ..Default::default() }, ..Default::default() };
        let on = |xp| seats.map(|account| PlayerNow { account, damage: 5e4, xp, ..Default::default() }).to_vec();
        for (did, heads) in [(vec![], ["总场次", "总胜率", "船场均"]), (on(None), ["总场次", "总胜率", "船场均"]), (on(Some(1335.0)), ["总胜率", "船场均", "裸经验"])] {
            m.did = did;
            let p = super::super::page(&m, &Lists::default(), &v, &Flat);
            assert!(p.pane.is_some(), "no scroll bar");
            // 100.0% gets smaller or goes without its decimal, and is not cut
            assert!(!p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text.starts_with("100") && text.ends_with('…'))));
            for head in heads {
                assert_eq!(p.scene.items.iter().filter(|i| matches!(&i.kind, Kind::Text { text, .. } if text == head)).count(), 2, "{head}");
            }
        }
    }

    /// Each division starts level with the other team's, whoever has more or larger ones; an opened player moves only his side.
    #[test]
    fn divisions_of_both_teams_start_level() {
        use crate::view::tests::{fixture, play, Flat};
        use radar_core::live::divisions as div;
        let mut b = fixture();
        for (n, p) in b.allies.players.iter_mut().chain(&mut b.enemies.players).enumerate() {
            p.account_id = Some((100 + n).to_string());
        }
        let mut m = Model { battle: Some(b), ..Default::default() };
        play(&mut m);
        let of = |ally, accounts: &[i64], points| div::Division { ally, accounts: accounts.to_vec(), points, record: Some(50.0), kind: div::Kind::Plain, core: None };
        // ours: three and two; theirs: one of two
        m.frame.as_mut().unwrap().divisions = vec![of(true, &[101, 102, 103], 20.0), of(true, &[104, 105], 5.0), of(false, &[110, 111], 9.0)];
        let v = View { tab: Tab::Roster, size: (1060.0, 1600.0), prefs: Prefs { ape: true, ..Default::default() }, ..Default::default() };
        let ys = |v: &View| {
            let p = super::super::page(&m, &Lists::default(), v, &Flat);
            [false, true].map(|enemy| {
                let mut y: Vec<(f32, usize)> = p.hits.iter().filter_map(|(r, h)| match h { Hit::Player(e, i) if *e == enemy => Some((r.y, *i)), _ => None }).collect();
                y.sort_by(|a, b| a.0.total_cmp(&b.0));
                y
            })
        };
        let [ours, theirs] = ys(&v);
        assert_eq!(ours.iter().map(|r| r.0).collect::<Vec<_>>(), theirs.iter().map(|r| r.0).collect::<Vec<_>>());
        assert_eq!(ours.iter().map(|r| r.1).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 0]);
        // a single player stands beside the third of our three
        assert_eq!(theirs.iter().map(|r| r.1).collect::<Vec<_>>(), [4, 5, 0, 1, 2, 3]);
        let [open, other] = ys(&View { open: Some((false, 1)), ..v });
        assert!(open[1].0 > ours[1].0 + 50.0 && other == theirs);
    }

    /// Once the battle is settled the battles played make room for the base experience, and the best of each lot is on top.
    #[test]
    fn a_settled_battle_shows_the_base_experience_instead_of_the_battles() {
        use crate::view::tests::{fixture, Flat};
        let b = fixture();
        let did: Vec<_> = b.allies.players.iter().enumerate().filter_map(|(i, p)| Some(PlayerNow { account: account(p)?, exact: true, xp: Some(1000.0 + 111.0 * i as f64), due_xp: Some(1000.0), ..Default::default() })).collect();
        let last = did.len() - 1;
        let v = View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { ape: true, ..Default::default() }, ..Default::default() };
        let texts = |m: &Model, v: &View| super::super::page(m, &Lists::default(), v, &Flat).scene.items.into_iter().filter_map(|i| if let Kind::Text { text, .. } = i.kind { Some(text) } else { None }).collect::<Vec<_>>();
        let mut m = Model { battle: Some(b), did, ended: true, ..Default::default() };
        let t = texts(&m, &v);
        assert!(t.iter().any(|t| t == "裸经验") && t.iter().any(|t| *t == int(Some(1000.0 + 111.0 * last as f64))) && !t.iter().any(|t| t == "总场次" || t == "船场次"), "{t:?}");
        let p = super::super::page(&m, &Lists::default(), &v, &Flat);
        let top = p.hits.iter().filter(|h| matches!(h.1, Hit::Player(false, _))).min_by(|a, b| a.0.y.total_cmp(&b.0.y)).unwrap();
        assert_eq!(top.1, Hit::Player(false, last));
        // with no battles picked the outermost goes at 1060, and all four fit a wider window
        let picked = Prefs { figs: [Some(Fig::Win), Some(Fig::ShipWin), Some(Fig::ShipDamage), None, None, None], ..v.prefs };
        for (w, all) in [(1060.0, false), (1300.0, true)] {
            let t = texts(&m, &View { size: (w, 1200.0), prefs: picked, ..v });
            assert!(t.iter().any(|t| t == "裸经验") && t.iter().any(|t| t == "总胜率") == all, "{w}: {t:?}");
        }
        // one side of a clan battle all has the same
        m.battle.as_mut().unwrap().mode = "clan".into();
        assert!(!texts(&m, &v).iter().any(|t| t == "裸经验"));
    }

    /// The centre is written as any other figure with a column to itself (user, 2026-12-31: "单列的数字大小保持一致吧，不要突出
    /// 伤害了"), as is the base experience beside it. What is of before the battle turns pale in it.
    #[test]
    fn the_centre_figure_is_as_the_others_in_a_column_of_their_own() {
        use crate::view::tests::{fixture, Flat};
        use radar_core::live::divisions::PlayerPull;
        let mut b = fixture();
        b.allies.players[4].score = Some(1234.0);
        let account = account(&b.allies.players[4]).unwrap();
        let mut m = Model { battle: Some(b), ..Default::default() };
        m.frame.get_or_insert_with(Default::default).pulls = vec![PlayerPull { account, points: 9.0 }];
        // two lines, and one figure to a column
        for one in [false, true] {
            let v = View { tab: Tab::Roster, size: (1060.0, 1200.0), prefs: Prefs { ape: true, one, score: Rating::Ship, ..Default::default() }, ..Default::default() };
            let row = |m: &Model| {
                let p = super::super::page(m, &Lists::default(), &v, &Flat);
                let text = |want: &str| p.scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match &i.kind { Kind::Text { text, size, weight, .. } if text == want => Some((*size, *weight)), _ => None });
                let figures = p.scene.items.iter().filter(|i| i.id.0 == "a4").filter_map(|i| match &i.kind { Kind::Text { text, size, align: Align::Right, .. } if text != "1,234" && text != "10.0w" && text != "1,500" => Some(*size), _ => None }).fold(0.0, f32::max);
                let ground = p.scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match i.kind { Kind::Fill { rect, color, .. } if rect.w == 40.0 => Some(color.a), _ => None });
                (text("1,234"), text("10.0w"), text("1,500"), figures, ground)
            };
            m.did = vec![];
            let (score, _, _, figures, ground) = row(&m);
            assert!(score.is_some_and(|s| s.1 == 700 && if one { s.0 == figures } else { s.0 <= 18.0 }), "one {one}: {score:?}, {figures}");
            assert_eq!(ground, Some(1.0));
            m.did = vec![PlayerNow { account, damage: 100_000.0, exact: true, band: Some(3), ..Default::default() }];
            let (_, damage, _, _, ground) = row(&m);
            assert_eq!(damage, score, "one {one}");
            assert_eq!(ground, Some(0.4));
            m.did[0].xp = Some(1500.0);
            let (_, damage, xp, ..) = row(&m);
            assert!(damage.is_some() && damage == xp, "one {one}: {damage:?} {xp:?}");
            // coloured by what was due, in its own column as beside another figure, unless its colours are off
            m.did[0].due_xp = Some(1000.0);
            let ink = |layout: &str| {
                let mut v = View { prefs: Prefs { ape: true, one, ..Default::default() }, ..v };
                let mut picked = serde_json::to_value(v.prefs.layout()).unwrap();
                serde_json::from_str::<serde_json::Map<_, _>>(layout).unwrap().into_iter().for_each(|(k, x)| picked[k] = x);
                v.prefs.set_layout(serde_json::from_value(picked).unwrap());
                super::super::page(&m, &Lists::default(), &v, &Flat).scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match &i.kind { Kind::Text { text, color, .. } if text == "1,500" => Some(*color), _ => None })
            };
            // 1.5 times, where the purple starts
            let purple = Some(Color::hex(BT[5], 1.0));
            assert_eq!([ink("{}"), ink(r#"{"row":["Name",["LiveXp","Win"],"Middle"]}"#)], [purple; 2]);
            assert_eq!(ink(r#"{"plain":["LiveXp"]}"#), Some(INK));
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
                    Kind::Fill { radius: 6.0, color, .. } if color != ME && color != Color::hex(GRADE_GROUND[PLAIN], 0.4) && i.id.0.starts_with('a') => Some(color),
                    _ => None,
                }).collect();
                let want: Vec<Color> = (band != PLAIN).then(|| Color::hex(GRADE_GROUND[band], 0.4)).into_iter().collect();
                assert_eq!(blocks, want, "ape={ape} size={size:?} band={band}");
                let (x, y) = p.scene.items.iter().filter(|i| i.id.0 == "a4").find_map(|i| match &i.kind {
                    Kind::Text { text, x, y, .. } if !text.is_empty() && rated.starts_with(text.trim_end_matches('…')) => Some((x + 2.0, y - 4.0)),
                    _ => None,
                }).unwrap();
                let over = super::super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size, prefs: Prefs { ape, ..Default::default() }, tip: Some((x, y)), ..View::default() }, &crate::view::tests::Flat);
                let said: String = over.scene.items.iter().filter(|i| i.id.0 == "tip").filter_map(|i| if let Kind::Text { text, .. } = &i.kind { Some(text.as_str()) } else { None }).collect();
                let want = format!("综合实力 {}，", int(Some(sample_displays[band] as f64)));
                assert!(said.starts_with(&want), "want {want}, got {said}");
                // Streamer mode keeps the same P20 tint and hover score while renaming the player.
                let streamed = super::super::page(&m, &Lists::default(), &View { tab: Tab::Roster, size, prefs: Prefs { ape, streamer: true, ..Default::default() }, ..View::default() }, &crate::view::tests::Flat);
                let streamed_blocks: Vec<Color> = streamed.scene.items.iter().filter_map(|i| match i.kind {
                    Kind::Fill { radius: 6.0, color, .. } if color != ME && color != Color::hex(GRADE_GROUND[PLAIN], 0.4) && i.id.0.starts_with('a') => Some(color),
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
            assert_eq!(ground(&m, &diff_pr), Some((band, Some(display as f64))));
        }

        // super_boss priority, novice, is_self, afk_bot, hidden deserialization stripping.
        let p6 = Player { p20: Some(radar_core::p20::Card { band: 6, display: 2600 }), ..base.clone() };
        assert_eq!(tags_in(&m, &Player { flags: Flags { super_boss: true, ..Flags::default() }, ..p6.clone() }), ["超级大佬"]);
        assert_eq!(tags_in(&m, &Player { flags: Flags { novice: true, ..Flags::default() }, ..p6.clone() }), ["新手"]);
        // the user himself has every mark but 团队短板 (2026-12-30)
        assert_eq!(tags_in(&m, &Player { is_self: true, ..p6.clone() }), ["神佬"]);
        let weak = Player { p20: Some(radar_core::p20::Card { band: 0, display: 400 }), ..base.clone() };
        assert!(!tags_in(&m, &weak).is_empty() && tags_in(&m, &Player { is_self: true, ..weak }).is_empty());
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
        assert_eq!(ground(&m, &legacy_only).map(|g| g.0), Some(6));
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
