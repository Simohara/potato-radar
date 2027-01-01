use super::*;

/// The least a column of figures takes, one with 场次, which has five digits, and one with the base experience alone,
/// which is set larger. 海猴式 once settled is to need the 1,060 of a new window and no more: two of 场次 and this.
const LEAST: [f32; 3] = [38.0, 42.0, 42.0];
const GAP: f32 = 3.0;
/// Between the centre and the part next to it.
const MARGIN: f32 = 6.0;

/// The width of 玩家名 and of 标签 in a column of their own.
const PLAYER: f32 = 92.0;
const TAGS: f32 = 62.0;

/// The space before a part, after `before`.
fn gap(before: Option<Slot>, slot: Slot) -> f32 {
    match (before, slot) {
        (None | Some(Slot::Pull), Slot::Name) => 2.0,
        (None, _) => 0.0,
        (Some(Slot::Figs(_)), Slot::Figs(_)) => GAP,
        (Some(Slot::Name), Slot::Figs(_)) => 8.0,
        _ => 6.0,
    }
}
/// It goes when there is no room for it, the outermost first; the opened player says the same.
pub(super) fn yields(slot: &Slot) -> bool {
    matches!(slot, Slot::Figs(_) | Slot::Player | Slot::Tags)
}

/// A column with an average damage is this much wider: 「10.2万」 in Inter's figures (user, 2026-12-31: "场均列加宽约 5").
const AVERAGE: f32 = 5.0;
fn more(k: usize, slot: Slot) -> f32 {
    let average = match slot {
        // a ranked battle's own three: 场次, 胜率, 场均
        Slot::Figs([None, None]) => k == 2,
        Slot::Figs(f) => f.iter().any(|f| matches!(f, Some(Fig::ShipDamage | Fig::Damage))),
        _ => false,
    };
    if average { AVERAGE } else { 0.0 }
}

/// The usual width of the `k`th column of figures: 场次 comes first and is narrower.
pub(super) fn usual(k: usize, slot: Slot) -> f32 {
    (if k == 0 { 48.0 } else { 54.0 }) + more(k, slot)
}

fn narrowest(slot: Slot) -> f32 {
    LEAST[match slot {
        Slot::Figs([Some(Fig::LiveXp), None]) => 2,
        Slot::Figs(f) if f.iter().any(|f| matches!(f, Some(Fig::Battles | Fig::ShipBattles))) => 1,
        _ => 0,
    }]
}

/// How wide a team's half is with these parts, the `k`th column of figures as wide as `figs` says.
fn total(slots: &[Slot], figs: fn(usize, Slot) -> f32) -> f32 {
    let (mut sum, mut k, mut before) = (STRIPE + MARGIN, 0, None);
    for &slot in slots {
        sum += gap(before, slot) + match slot {
            Slot::Pull => PULL_W,
            Slot::Name => NAME_BLOCK,
            Slot::Middle => DAMAGE,
            Slot::Player => PLAYER,
            Slot::Tags => TAGS,
            Slot::Figs(_) => {
                k += 1;
                figs(k - 1, slot)
            }
        };
        before = Some(slot);
    }
    sum
}
/// The narrowest half that has all of them.
pub(super) fn least(slots: &[Slot]) -> f32 {
    total(slots, |_, slot| narrowest(slot))
}

/// A part in its place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub slot: Slot,
    pub w: f32,
    /// How far in: from the outer edge as far as the name, from the centre after it (`inner`). What a row has to spare is
    /// between the two, so the figures of all rows stay in line.
    at: f32,
    inner: bool,
}
impl Cell {
    /// Its left edge in `c`.
    pub fn left(&self, c: Column) -> f32 {
        if self.inner == c.mirror { c.x + self.at } else { c.x + c.w - self.at - self.w }
    }
    /// Its outer edge as `Column::place` counts.
    pub fn outer(&self) -> f32 {
        self.at
    }
}

/// A row as wide as the window lets it be.
pub(super) struct Lane {
    pub cells: Vec<Cell>,
    pub half: f32,
    /// What each column of figures has over its usual width.
    pub extra: f32,
}

/// Puts the parts in a pane `available` wide of which a team has `budget`.
/// `middle`: how wide the centre figure is for now; 62 is kept for it all along.
pub(super) fn fit(mut slots: Vec<Slot>, available: f32, budget: f32, stacked: bool, allies_only: bool, middle: f32) -> Lane {
    while budget < least(&slots)
        && let Some(i) = slots.iter().position(yields)
    {
        slots.remove(i);
    }
    let n = slots.iter().filter(|s| s.is_figs()).count();
    let (least, full, wider) = (least(&slots), total(&slots, usual), slots.iter().filter(|s| s.is_figs()).enumerate().map(|(k, &s)| more(k, s)).sum::<f32>());
    // Once the normal centre gap and the two 6-pixel margins fit, share all extra
    // width between the stat columns. A stacked team keeps its compact layout.
    let extra = if n == 0 {
        0.0
    } else if allies_only {
        (budget - full).max(0.0)
    } else if stacked {
        0.0
    } else {
        ((available - 32.0) / 2.0 - full).max(0.0)
    };
    // Keep the usual 20px centre gap until the stat columns reach their minimum; the averages' extra comes out of the gap.
    let fitted = if n == 0 { full } else if stacked { budget.min(full) } else { ((available - 28.0) / 2.0 + wider).clamp(least, full).min(budget) };
    let given = if wider > 0.0 { ((fitted - least) / wider).clamp(0.0, 1.0) } else { 0.0 };
    let fraction = if n == 0 { 0.0 } else { ((fitted - least - wider) / (full - least - wider)).max(0.0) };
    let extra_each = extra / n.max(1) as f32;
    let (mut k, mut before) = (0, None);
    let mut cells: Vec<Cell> = Vec::with_capacity(slots.len());
    for &slot in &slots {
        let w = match slot {
            Slot::Pull => PULL_W,
            Slot::Name => NAME_BLOCK,
            Slot::Middle => middle,
            Slot::Player => PLAYER,
            Slot::Tags => TAGS,
            Slot::Figs(_) => {
                k += 1;
                narrowest(slot) + (usual(k - 1, slot) - more(k - 1, slot) - narrowest(slot)) * fraction + more(k - 1, slot) * given + extra_each
            }
        };
        let at = cells.last().map_or(0.0, |c| c.at + c.w) + gap(before, slot);
        cells.push(Cell { slot, w, at, inner: false });
        before = Some(slot);
    }
    // those after the name again, from the centre
    let mut at = MARGIN;
    for i in (0..cells.len()).rev().take_while(|&i| slots[i] != Slot::Name) {
        (cells[i].at, cells[i].inner) = (at, true);
        at += cells[i].w + gap(i.checked_sub(1).map(|b| slots[b]), slots[i]);
    }
    Lane { cells, half: fitted + extra, extra: extra_each }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout page says what a window has no room for: it counts with the same widths.
    #[test]
    fn the_page_counts_with_the_same_widths() {
        let widths = format!("const WIDE = {{ Pull: {PULL_W}, Name: {NAME_BLOCK}, Middle: {DAMAGE}, Player: {PLAYER}, Tags: {TAGS} }}, LEAST = {LEAST:?}, GAP = {GAP}, AVERAGE = {AVERAGE};");
        assert!(include_str!("../../../../radar-cli/src/layout.html").contains(&widths), "layout.html must have: {widths}");
    }
}
