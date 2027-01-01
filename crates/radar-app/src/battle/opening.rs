//! Opening targets are borrowed from one snapshot. The original score, strength and flags
//! remain available to the model even when the roster withholds a grade.
use super::{Battle, Model, Player, pct, rated, rounded, threats_and_soft, wan};
use crate::recent::{DMG, WIN, level};
use radar_core::p13::Card;

pub(crate) fn account_games(p: &Player) -> Option<f64> {
    let n = p.overall.as_ref()?.battles;
    (p.status == "ready" && !p.is_bot() && n > 0. && n.fract() == 0.).then_some(n)
}

pub(crate) fn ship_games(p: &Player) -> Option<f64> {
    let b = p.ship_stats.as_ref()?.battles;
    ((0.0..=account_games(p)?).contains(&b) && b.fract() == 0.).then_some(b)
}

pub(crate) fn small_sample(p: &Player) -> bool {
    account_games(p).is_some_and(|n| n < 20.)
}

pub(crate) fn grade_history(p: &Player, games: Option<f64>) -> bool {
    account_games(p).is_some_and(|n| n >= 20.) && games.is_some_and(|d| d >= 20. && d.fract() == 0.)
}

pub(crate) fn grade_ship(p: &Player) -> bool {
    ship_games(p).is_some_and(|b| b >= 20.)
}

fn card(p: &Player) -> Option<Card> {
    p.p13.filter(|c| c.value.is_finite() && c.band <= 6)
}

pub(crate) fn display_card(p: &Player) -> Option<Card> {
    card(p).filter(|_| account_games(p).is_some_and(|n| n >= 20.))
}

/// Battles enough on the account to call him strong or weak.
pub(crate) fn enough_history(p: &Player) -> bool {
    !p.flags.novice && account_games(p).is_some_and(|n| n >= 300.)
}

fn minimum_score(n: f64) -> f64 {
    1300. - 3.75 * (n - 20.).max(0.)
}

const WATCH_CUT: f64 = if cfg!(test) { 0.5 } else { f64::NAN };
const STRONG_CUT: f64 = if cfg!(test) { 0.6 } else { f64::NAN };

fn strong(p: &Player) -> bool {
    card(p).is_some_and(|c| c.value >= STRONG_CUT)
}

fn possible_reroll(p: &Player, n: f64, score: f64) -> bool {
    (5.0..20.0).contains(&n) && score >= 1300. && strong(p)
}

fn reserve_score(p: &Player, n: f64) -> Option<u32> {
    p.p20.as_ref().filter(|c| n >= 20. && c.display >= 1600).map(|c| c.display)
}

fn contains(players: &[&Player], p: &Player) -> bool {
    players.iter().any(|q| std::ptr::eq(*q, p))
}

pub(crate) struct Opening<'a> {
    pub hard: Vec<&'a Player>,
    // Positions in the score order before the low-sample eligibility check and refill.
    hard_ranks: [usize; 3],
    pub watch: Vec<&'a Player>,
    pub soft: Vec<&'a Player>,
    // Only eligible snapshots have a row projection. Never join seats by name or ship.
    enemies: &'a [Player],
}

impl<'a> Opening<'a> {
    /// Use one complete snapshot on all three surfaces. During retries the battle-level
    /// flag can already be clear while an enemy is still waiting for stats.
    pub(crate) fn current(m: &Model, b: &'a Battle) -> Option<Self> {
        if b.imported || m.ended || m.past.is_some() || m.weighed().is_some() || b.waits("stats")
            || m.random() && b.enemies.players.iter().any(|p| p.waits("stats"))
        {
            return None;
        }
        let mut list = Self::new(b);
        if b.mode == "pvp" && !m.stalled {
            list.include_hidden(m, b);
        }
        Some(list)
    }

    /// A hidden enemy's negative correction hurts us. Use the same even-odds
    /// basis as the original opening pull, without fabricating a public grade.
    fn include_hidden(&mut self, m: &Model, b: &'a Battle) {
        let id = |p: &Player| p.account_id.as_deref().and_then(|s| s.parse::<i64>().ok());
        let alive = |p: &Player| id(p).is_some_and(|a| !m.did.iter().any(|row| row.account == a && row.sunk.is_some()));
        let mut hidden: Vec<_> = b.enemies.players.iter().filter(|p| p.status == "hidden" && alive(p)
            && p.level_shift().is_some_and(|d| d < 0.)).collect();
        if hidden.is_empty() { return; }
        let strength = |p: &Player| {
            let account = id(p)?;
            let points = m.frame.as_ref().and_then(|f| f.pulls.iter().find(|x| x.account == account)).map(|x| x.points);
            p.support(points, true)
        };
        hidden.sort_by(|a, b| strength(b).unwrap_or_default().total_cmp(&strength(a).unwrap_or_default()));
        // Only compare with public targets when their original pull is known.
        // Otherwise keep their score ordering and put estimates in 留意.
        let mut reserve = Vec::new();
        for p in hidden {
            let at = self.hard.iter().position(|q| strength(q).is_some_and(|s| strength(p).is_some_and(|x| x > s)));
            if let Some(i) = at {
                self.hard.insert(i,p);
                self.hard_ranks[i..].rotate_right(1);
                self.hard_ranks[i] = 0;
                if self.hard.len() > 3 { reserve.push(self.hard.pop().unwrap()); }
            } else {
                reserve.push(p);
            }
        }
        reserve.append(&mut self.watch);
        self.watch = reserve;
    }

    pub(crate) fn new(b: &'a Battle) -> Self {
        if !matches!(b.mode.as_str(), "" | "pvp") {
            let (hard, soft) = threats_and_soft(b);
            return Self { hard, hard_ranks: [1, 2, 3], soft, watch: Vec::new(), enemies: &[] };
        }
        let order: Vec<_> = rated(&b.enemies)
            .into_iter()
            .filter_map(|p| {
                if p.is_self {
                    return None;
                }
                Some((p, account_games(p)?, p.score.filter(|s| s.is_finite())?))
            })
            .collect();
        // Fix both cuts before eligibility checks. Refill the top, but never refill the bottom.
        let cap = order.len().div_ceil(2).min(3);
        let mut hard = Vec::with_capacity(cap);
        let mut hard_ranks = [0; 3];
        let mut watch = Vec::new();
        for (i, &(p, n, score)) in order.iter().enumerate() {
            let eligible = n >= 100. || n >= 15. && (score >= minimum_score(n) || strong(p));
            if hard.len() < cap && eligible {
                hard_ranks[hard.len()] = i + 1;
                hard.push(p);
            } else if p.flags.reroll
                || eligible && reserve_score(p, n).is_some()
                || possible_reroll(p, n, score)
                || i < cap && (2.0..5.0).contains(&n) && card(p).is_some_and(|c| c.value >= WATCH_CUT)
            {
                watch.push(p);
            }
        }
        let soft = order[cap..].iter().rev().take(2).map(|t| t.0).filter(|p| !contains(&hard, p) && !contains(&watch, p)).collect();
        Self { hard, hard_ranks, watch, soft, enemies: &b.enemies.players }
    }

    /// Limit the panels only. The roster and the exclusion rules use the complete lists.
    pub(crate) fn visible(&self, limit: usize) -> (&[&'a Player], &[&'a Player]) {
        let hard = &self.hard[..self.hard.len().min(limit)];
        (hard, &self.watch[..self.watch.len().min(limit - hard.len())])
    }

    /// Only count watches without a visible name. Slots are positional even if the
    /// second comes first, or one has been disabled in the saved layout.
    pub(crate) fn additional_watch(&self, enabled: [bool; 2]) -> (usize, usize) {
        if !enabled.contains(&true) { return (0, 0); }
        let mut total = 0;
        let mut possible = 0;
        for (i, p) in self.watch.iter().enumerate() {
            if enabled.get(self.hard.len() + i) == Some(&true) { continue; }
            total += 1;
            possible += usize::from(self.row(p).is_some_and(|r| r.focus == Some(Reason::PossibleReroll)));
        }
        (total, possible)
    }

    pub(crate) fn row(&self, p: &Player) -> Option<Row> {
        if p.is_self || !self.enemies.iter().any(|q| std::ptr::eq(q, p)) {
            return None;
        }
        let n = account_games(p)?;
        let score = p.score.filter(|s| s.is_finite())?;
        let watched = contains(&self.watch, p);
        let selected = contains(&self.hard, p) || watched;
        let reserve = if watched && !p.flags.reroll { reserve_score(p, n) } else { None };
        let b = ship_games(p);
        let focus = selected.then(|| {
            let new_ship = b.is_some_and(|v| v < 20.);
            if p.flags.reroll && (watched || (21.0..=300.0).contains(&n)) {
                if new_ship { Reason::RerollNewShip } else { Reason::Reroll }
            } else if possible_reroll(p, n, score) {
                Reason::PossibleReroll
            } else if n < 20. {
                Reason::FewHighRank
            } else if new_ship {
                if n >= 300. { Reason::VeteranNewShip } else { Reason::NewShip }
            } else if reserve.is_some() {
                Reason::Reserve
            } else if b.is_some() {
                Reason::ShipRecord
            } else {
                Reason::ScoreOnly
            }
        });
        let damage = match b {
            Some(k) if k >= 20. => Damage::Regular,
            Some(k) if n >= 20. && k >= 5. && !p.ship.lesta => early_damage(p, k, selected),
            _ => Damage::Plain,
        };
        let has_average = p.ship_stats.as_ref().and_then(|s| s.avg_damage).is_some_and(|d| d.is_finite() && d >= 0.);
        Some(Row { damage, has_average, focus, watched, reserve, n: n as u64, score: rounded(score) as i64 })
    }

    pub(crate) fn figure(&self, p: &Player, compact: bool) -> String {
        if p.status == "hidden" && let Some(points) = p.support(None, true) && (contains(&self.hard, p) || contains(&self.watch, p)) {
            let label = crate::lang::t("胜率贡献");
            return if compact { format!("≈{points:+.1}") } else { format!("{label} ≈{points:+.1}") };
        }
        let hard = self.hard.iter().position(|q| std::ptr::eq(*q, p));
        if hard.is_some() || contains(&self.watch, p) {
            let row = self.row(p);
            let early = row.as_ref().is_some_and(|r| r.damage == Damage::EarlyHigh);
            if let Some(highlight) = standout(p, early, compact) {
                return highlight;
            }
            if let Some(index) = hard {
                let Some(score) = p.score.filter(|s| s.is_finite()) else { return "–".into() };
                let points = rounded(score) as i64;
                if let Some(n) = account_games(p)
                    && !self.enemies.is_empty() && n < 100. && score < minimum_score(n) && strong(p)
                {
                    return if compact { format!("实力达标·单船{points}") } else { format!("历史实力达标 · 单船表现 {points}") };
                }
                return if compact {
                    format!("单船{points}")
                } else {
                    format!("单船表现 {points} · 敌方可评第 {}", self.hard_ranks[index])
                };
            }
            return row.map_or_else(|| "–".into(), |r| r.watch_reason(compact));
        }
        // Breakthrough targets retain their original class-specific stat.
        if self.enemies.is_empty() {
            return p.key_figure(compact);
        }
        let Some(s) = p.ship_stats.as_ref().filter(|_| grade_ship(p)) else { return "–".into() };
        let valid = match p.ship.kind.as_str() {
            "Destroyer" | "AirCarrier" => s.win_rate.is_some_and(|w| (0.0..=100.).contains(&w)),
            _ => s.avg_damage.is_some_and(|d| d.is_finite() && d >= 0.),
        };
        if valid { p.key_figure(compact) } else { "–".into() }
    }
}

/// Compare unrounded ship performance on the roster scale. Never promote a shrunk estimate
/// to an observed damage ratio, or a sub-20-game win rate to a highlight.
fn standout(p: &Player, early: bool, compact: bool) -> Option<String> {
    const BLUE: usize = 5;
    let games = ship_games(p)?;
    let s = p.ship_stats.as_ref()?;
    let wr = s.win_rate.filter(|w| games >= 20. && (0.0..=100.).contains(w));
    let damage = s.avg_damage.filter(|d| (games >= 20. || early) && d.is_finite() && *d > 0.);
    let ratio = damage.and(s.damage_ratio).filter(|v| v.is_finite());
    let win_band = level(wr, &WIN).unwrap_or_default();
    let damage_band = level(ratio, &DMG).unwrap_or_default();
    if win_band.max(damage_band) < BLUE {
        return None;
    }
    let stat = if damage_band >= win_band {
        format!("场均 {}", wan(damage))
    } else {
        format!("胜率 {}", pct(wr, 1))
    };
    Some(if compact { stat } else { format!("本船 {} 场 · {stat}", games as u64) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Damage {
    Plain,
    EarlyHigh,
    EarlyLow,
    Regular,
}

fn early_damage(p: &Player, b: f64, selected: bool) -> Damage {
    // Require the raw and adjusted ratios on the same card. raw_ratio() can fall back to adjusted.
    let Some((d, z)) = p.ship_stats.as_ref().and_then(|s| s.damage_ratio.zip(s.damage_ratio_adj)) else { return Damage::Plain };
    if !d.is_finite() || !z.is_finite() || d < 0. || z < 0. {
        return Damage::Plain;
    }
    // Keep the direction even after adding a zero-damage or twice-expected battle.
    if z >= 1.2 && b * d >= 1.2 * (b + 1.) {
        Damage::EarlyHigh
    } else if z < 0.8 && b * d + 2. < 0.8 * (b + 1.) && !selected && !p.flags.reroll && card(p).is_some_and(|c| c.value < STRONG_CUT) {
        Damage::EarlyLow
    } else {
        Damage::Plain
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    RerollNewShip,
    Reroll,
    PossibleReroll,
    FewHighRank,
    VeteranNewShip,
    NewShip,
    ScoreOnly,
    Reserve,
    ShipRecord,
}

pub(crate) struct Row {
    pub damage: Damage,
    has_average: bool,
    pub focus: Option<Reason>,
    watched: bool,
    reserve: Option<u32>,
    n: u64,
    score: i64,
}

pub(super) fn missing_record(score: i64, compact: bool) -> String {
    if compact { format!("单船{score}") } else { format!("本船暂无记录 · 单船表现 {score}") }
}

impl Row {
    pub(crate) fn group(&self) -> Option<&'static str> {
        self.focus.map(|_| if self.watched { "留意" } else { "硬茬" })
    }

    pub(crate) fn damage_hint(&self) -> Option<&'static str> {
        if !self.has_average { return None; }
        match self.damage {
            Damage::EarlyHigh => Some("本船输出高"),
            Damage::EarlyLow => Some("本船输出低"),
            _ => None,
        }
    }

    /// The nameplate keeps the identity hint; the two target panels explain the selection.
    pub(crate) fn label(&self) -> Option<String> {
        use Reason::*;
        let short = match self.focus? {
            VeteranNewShip => "老手新船",
            RerollNewShip => "转生新船",
            Reroll => "转生",
            PossibleReroll => "疑似转生",
            FewHighRank => "少场靠前",
            NewShip => "新船",
            Reserve => "高分候补",
            ScoreOnly | ShipRecord => return Some(format!("单船{}", self.score)),
        };
        Some(match self.reserve {
            Some(display) => format!("{short}·实力{display}"),
            None => format!("{short}·单船{}", self.score),
        })
    }

    fn watch_reason(&self, compact: bool) -> String {
        if let Some(display) = self.reserve {
            return if compact { format!("实力{display}") } else { format!("综合实力 {display}") };
        }
        match self.focus {
            Some(Reason::Reroll | Reason::RerollNewShip) => {
                if compact { "转生".into() } else { "转生 · Ⅴ级以上表现强".into() }
            }
            Some(Reason::PossibleReroll) if !compact => format!("疑似转生 · 单船与综合双高 · 单船{}", self.score),
            Some(Reason::FewHighRank) if !compact => format!("少场靠前 · 账号{}场 · 单船{}", self.n, self.score),
            _ => self.label().unwrap_or_else(|| "–".into()),
        }
    }
}

#[cfg(test)]
mod tests;
