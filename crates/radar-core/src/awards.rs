//! The podium of a finished battle: the MVP of each side, and the awards whose threshold somebody reached (user,
//! 2026-12-22: "锦旗没达到一定阈值就不发"; the thresholds are his "选 中档"). A log without a settlement
//! (`research::read`) has no podium. 幕后功臣 also needs the ship's expected damage. Lesta's has the experience, the sinkings and the fate of
//! everybody but the other figures of the recorder alone: the MVPs, and the awards of `LESTA` (user, 2026-12-25:
//! "莱服加mvp和那三种奖").
use crate::expected::ExpectedMap;
use crate::review::{Did, Frame};
use crate::support;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

mod ab02;
pub use ab02::Fact;

/// At most this many pennants a battle, one a player, the rarer award first (user, 2026-12-23: "放宽到 6 面").
const MOST: usize = 6;
/// The awards by how seldom each is given, the rarest first.
const RAREST: [&str; 18] = ["sail", "miss", "star", "burst", "underdog", "top_fail", "fires", "spotter", "flak", "steal", "sudden", "turn", "barely", "burnt", "secondary", "tank", "torpedoed", "best"];
/// Those of a Lesta battle: what they go by is in its log for everybody, as far as the client saw it.
const LESTA: [&str; 3] = ["burst", "barely", "best"];
/// Awards that do not divide by or compare against `hp_max_result`.
const NO_HP: [&str; 14] = ["sail", "tank", "sudden", "miss", "star", "underdog", "top_fail", "fires", "spotter", "flak", "turn", "secondary", "torpedoed", "best"];
/// Hits of one player on one ship within this many milliseconds are one blow.
const BLOW: i64 = 1500;

/// The player who gave his side the most: the most base experience, damage breaking a tie.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mvp {
    pub account: i64,
    pub ally: bool,
    /// None: nobody won.
    pub won: Option<bool>,
    pub xp: f64,
    /// This and `ratio` None: a Lesta battle in which the client did not see all he dealt.
    pub damage: Option<f64>,
    pub kills: f64,
    /// None: Lesta tells the recorder's alone.
    pub spotting: Option<f64>,
    /// Dealt over due.
    pub ratio: Option<f64>,
    /// Where his pull before the battle stood in his team, 1 = the most.
    pub pull: Option<usize>,
    /// The second of his team and his base experience.
    pub next: Option<(i64, f64)>,
    /// True when the MVP sailed a big bottom-tier ship (`+2`/`+3` room) and still dealt at least his due (`ratio >= 1.0`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underdog: bool,
}

/// One award and who got it. `figures` by kind, the first the one it goes by:
/// best [dealt over due, base experience, damage where all of it is known],
/// tank [potential damage, cumulative damage received, their ratio],
/// fires [fires, their damage], burnt [fire damage taken, of his health],
/// barely [lowest health, health left where it is known], torpedoed [hits taken, their damage],
/// burst [share of the target's health, damage, 1 = it sank],
/// steal [sunk, his mean share of their health], turn [the winners' lowest chance, dealt after it], flak [planes],
/// sail [distance km, base experience, team rank], sudden [seconds afloat, damage], miss [hit rate, shots, hits], secondary [damage, of all he dealt],
/// star [enemies who hit him, damage taken], spotter [spotting damage, damage],
/// underdog [dealt over due, base experience, damage], top_fail [dealt over due, damage, base experience],
/// behind [base experience, team rank, damage, ship expectation], ddspot and dd [sum of destroyer health shares, damage],
/// defend [capture points removed], cap [capture points].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Award {
    pub kind: &'static str,
    pub account: i64,
    pub ally: bool,
    pub figures: Vec<f64>,
    /// The runner-up and the figure the award goes by, where there is one.
    pub next: Option<(i64, f64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Awards {
    /// The winners' first; of a draw, the user's side first.
    pub mvp: Vec<Mvp>,
    pub given: Vec<Award>,
    /// How the battle went for the user: "crush", "narrow", "comeback", "crushed", "close", "thrown", "draw"; None for
    /// one that is none of these.
    pub mood: Option<&'static str>,
    /// The user's highest live chance.
    pub peak: Option<f64>,
    /// Only the awards of `LESTA` were in the running.
    pub partial: bool,
    /// The settlement may reach the open review before the recorder's /recent row.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub personal_support: bool,
    /// The user's own spotting damage; None where the settlement does not tell it, or is of somebody else's replay.
    pub spotting: Option<f64>,
    /// What the user did, for the line beside his verdict; empty where `spotting` is None for want of his own row.
    pub facts: Vec<Fact>,
}

/// A player's figures.
#[derive(Default)]
struct Man {
    account: i64,
    ally: bool,
    won: bool,
    carrier: bool,
    /// 0: not known.
    tier: u8,
    alive: bool,
    /// Never 0.
    hp: f64,
    left: Option<f64>,
    life: f64,
    xp: f64,
    damage: f64,
    /// `damage` is what the client saw of it, not all he dealt.
    unsure: bool,
    /// `ratio` was computed without exact damage (Lesta with `!did.exact`).
    ratio_unsure: bool,
    kills: f64,
    distance: f64,
    cap: f64,
    defend: f64,
    taken: f64,
    potential: f64,
    spotting: Option<f64>,
    fires: f64,
    shots: f64,
    hits: f64,
    planes: f64,
    fire: f64,
    secondary: f64,
    burnt: f64,
    torpedoes: f64,
    torpedoed: f64,
    /// Different enemies who hurt him.
    by: f64,
    /// True when he was a big bottom-tier underdog in this room.
    underdog: bool,
    /// Of the highest tier in a room that goes two or more below it.
    big_top: bool,
    /// Where his base experience stands in his team, 1 = the most.
    team_rank: usize,
    /// 战犯 in the settled frame.
    blamed: bool,
    /// His share of the health of each ship he sank.
    shares: Vec<f64>,
    ratio: Option<f64>,
    damage_ratio: Option<f64>,
    pull: Option<f64>,
    lowest: Option<f64>,
    /// His biggest blow: share of the target's health, damage, whether it sank of it.
    blow: Option<(f64, f64, bool)>,
    /// Dealt after the winners' lowest chance.
    after: f64,
}

/// Somebody in the running for an award: what he is ranked by, whether he reaches the threshold, his figures.
type Runner = (f64, bool, Vec<f64>);

/// `kind` given to the highest of the `runners` who reach its threshold.
fn award(kind: &'static str, men: &[Man], runner: impl Fn(&Man) -> Option<Runner>) -> Option<Award> {
    let mut all: Vec<(&Man, Runner)> = men.iter().filter_map(|m| Some((m, runner(m)?))).collect();
    all.sort_by(|(a, x), (b, y)| y.0.total_cmp(&x.0).then(a.account.cmp(&b.account)));
    let at = all.iter().position(|(_, r)| r.1)?;
    // a runner-up only where one figure ranks them: not the lowest of something, nor when a better one missed by another
    let next = all.get(at + 1).filter(|(_, r)| at == 0 && r.0 > 0.0 && r.2[0] > 0.0).map(|(m, r)| (m.account, r.2[0]));
    let (man, (_, _, figures)) = all.swap_remove(at);
    Some(Award { kind, account: man.account, ally: man.ally, figures, next })
}

/// The awards of `kinds`, the rarest first.
fn given(men: &[Man], low: Option<f64>, kinds: &[&str]) -> Vec<Award> {
    let guns = |m: &Man| !m.carrier;
    let mut all: Vec<Award> = [
        award("best", men, |m| m.ratio.map(|r| (r, r >= 2.0, [r, m.xp].into_iter().chain((!m.unsure).then_some(m.damage)).collect()))),
        award("fires", men, |m| Some((m.fires + m.fire * 1e-9, m.fires >= 12.0, vec![m.fires, m.fire]))),
        award("burnt", men, |m| Some((m.burnt, m.burnt >= 0.5 * m.hp, vec![m.burnt, m.burnt / m.hp]))),
        award("barely", men, |m| m.lowest.filter(|l| m.alive && *l < 0.05).map(|l| (-l, true, [l].into_iter().chain(m.left).collect()))),
        award("torpedoed", men, |m| Some((m.torpedoes + m.torpedoed * 1e-9, m.torpedoes >= 6.0, vec![m.torpedoes, m.torpedoed]))),
        award("burst", men, |m| m.blow.filter(|_| guns(m)).map(|(share, damage, sunk)| (share, share >= 0.7, vec![share, damage, f64::from(u8::from(sunk))]))),
        award("steal", men, |m| {
            let mean = m.shares.iter().sum::<f64>() / m.shares.len().max(1) as f64;
            (m.kills >= 2.0 && !m.shares.is_empty() && mean <= 0.15).then(|| (m.kills - mean, true, vec![m.kills, mean]))
        })
        .map(|a| Award { next: None, ..a }),
        low.filter(|l| *l < 0.3).and_then(|l| award("turn", men, |m| (m.won && m.after > 0.0).then(|| (m.after, true, vec![l, m.after])))).map(|a| Award { next: None, ..a }),
        award("flak", men, |m| guns(m).then(|| (m.planes, m.planes >= 25.0, vec![m.planes]))),
        award("secondary", men, |m| Some((m.secondary, m.secondary >= 2e4 && m.secondary >= 0.4 * m.damage, vec![m.secondary, m.secondary / m.damage.max(1.0)]))),
        award("star", men, |m| Some((m.by + m.taken * 1e-9, m.by >= 9.0, vec![m.by, m.taken]))),
        award("spotter", men, |m| m.spotting.map(|s| (s, s >= 1.5e5, vec![s, m.damage]))),
        // a low ship earns more experience for the same damage, so its damage has to be there too
        award("underdog", men, |m| m.damage_ratio.filter(|_| m.underdog && !m.unsure).map(|r| (r, m.team_rank <= 2 && r >= 1.2, vec![r, m.xp, m.damage]))),
        // and a high one less: low experience alone is nobody's fault. The MVP is not to blame (as in 战犯)
        award("top_fail", men, |m| {
            let r = m.damage_ratio.filter(|_| m.big_top && !m.unsure && m.team_rank > 1)?;
            let team = men.iter().filter(|x| x.ally == m.ally).count();
            let failed = m.blamed || (!m.alive && m.life < 300.0 && r < 0.6) || (r < 0.55 && m.team_rank >= team.saturating_sub(3));
            failed.then(|| (-r, true, vec![r, m.damage, m.xp]))
        })
        .map(|a| Award { next: None, ..a }),
    ]
    .into_iter()
    .flatten()
    .collect();
    all.retain(|a| kinds.contains(&a.kind));
    for kind in ["sail", "tank", "miss", "sudden"] {
        if kinds.contains(&kind) {
            all.extend(ab02::contenders(kind, men));
        }
    }
    all.sort_by_key(|a| RAREST.iter().position(|k| *k == a.kind));
    let mut podium = Vec::new();
    let mut had = HashSet::new();
    // Don't choose among exact ties by seat order when the shelf cannot hold the entire tie.
    for tied in all.chunk_by(|a, b| a.kind == b.kind) {
        let need = tied.iter().filter(|a| !had.contains(&a.account)).count();
        if podium.len() + need <= MOST {
            podium.extend(tied.iter().filter(|a| had.insert(a.account)).cloned());
        }
    }
    podium
}

/// Fill open slots only. Pick the outright winner before checking for another medal, never the runner-up.
fn add_support(given: &mut Vec<Award>, men: &[Man], contributions: &HashMap<i64, support::Support>, expected: &ExpectedMap) {
    for kind in ["behind", "ddspot", "defend", "cap", "dd"] {
        if given.len() == MOST {
            break;
        }
        let contenders = men.iter().filter_map(|m| {
            let s = contributions.get(&m.account)?;
            let figures = match kind {
                "behind" if m.team_rank <= 3 && s.notable() => {
                    let mean = expected.get(&s.ship.to_string())?.damage;
                    if !mean.is_finite() || mean <= m.damage {
                        return None;
                    }
                    vec![m.xp, m.team_rank as f64, m.damage, mean]
                }
                "ddspot" if s.ddspot >= support::DDSPOT => vec![s.ddspot, s.dd_spotting],
                "defend" if s.defend >= support::DEFEND => vec![s.defend],
                "cap" if s.cap >= support::CAP => vec![s.cap],
                "dd" if s.dd >= support::DD => vec![s.dd, s.dd_damage],
                _ => return None,
            };
            Some((m, s.order, figures))
        });
        let winner = contenders.max_by(|(a, i, x), (b, j, y)| {
            x[0].total_cmp(&y[0]).then(a.xp.total_cmp(&b.xp)).then(j.cmp(i))
        });
        if let Some((m, _, figures)) = winner {
            if !given.iter().any(|g| g.account == m.account) {
                given.push(Award { kind, account: m.account, ally: m.ally, figures, next: None });
            }
        }
    }
}

fn mvps(men: &[Man], drawn: bool) -> Vec<Mvp> {
    let side = |first: bool| {
        let mut team: Vec<&Man> = men.iter().filter(|m| if drawn { m.ally } else { m.won } == first).collect();
        team.sort_by(|a, b| b.xp.total_cmp(&a.xp).then(b.damage.total_cmp(&a.damage)).then(a.account.cmp(&b.account)));
        let m = team.first().filter(|m| m.xp > 0.0)?;
        let pull = m.pull.map(|p| 1 + team.iter().filter(|x| x.pull.is_some_and(|q| q > p)).count());
        let next = team.get(1).map(|n| (n.account, n.xp));
        Some(Mvp { account: m.account, ally: m.ally, won: (!drawn).then_some(m.won), xp: m.xp, damage: (!m.unsure).then_some(m.damage), kills: m.kills, spotting: m.spotting, ratio: m.ratio.filter(|_| !m.ratio_unsure), pull, next, underdog: m.underdog && !m.ratio_unsure && m.ratio.is_some_and(|r| r >= 1.0) })
    };
    [side(true), side(false)].into_iter().flatten().collect()
}

/// How it went for the user. `curve`: his live chance; `left`: ships afloat at the end, [ours, theirs].
fn mood(won: Option<bool>, curve: &[(f64, f64)], left: [usize; 2]) -> Option<&'static str> {
    let Some(won) = won else { return Some("draw") };
    let chance = |p: f64| if won { p } else { 1.0 - p };
    let ahead = if won { left[0] as i64 - left[1] as i64 } else { left[1] as i64 - left[0] as i64 };
    let end = curve.last().map_or(0.0, |c| c.0);
    let turned = curve.iter().any(|c| chance(c.1) < 0.3);
    let open = curve.iter().any(|c| c.0 >= end * 0.75 && (0.35..=0.65).contains(&c.1));
    Some(match (won, turned) {
        (true, true) => "comeback",
        (false, true) => "thrown",
        (true, _) if ahead >= 6 => "crush",
        (false, _) if ahead >= 6 => "crushed",
        (true, _) if open => "narrow",
        (false, _) if open => "close",
        _ => return None,
    })
}

/// The podium of the battle `log` is of; None when the log has no settlement, and of a clan battle, whose whole side
/// gets the same experience.
pub fn of(log: &[u8]) -> Option<Awards> {
    with_expected(log, &ExpectedMap::new())
}

/// A missing expectation skips only this ship's candidacy for 幕后功臣.
pub fn with_expected(log: &[u8], expected: &ExpectedMap) -> Option<Awards> {
    let mut lines = log.split(|b| *b == b'\n');
    let head: Value = serde_json::from_slice(lines.next()?).ok()?;
    if head["battle"]["mode"] == "clan" {
        return None;
    }
    let r = crate::research::read(log)?;
    if !crate::research::verify_settlement(&head, &r) {
        return None;
    }
    let layout_str = r["quality"]["schema_layout"].as_str()?;
    let (lesta, major, _, _) = crate::research::parse_schema_layout(layout_str)?;
    // 14.x WG results have no potential damage: not enough to judge by
    if !lesta && major < 15 {
        return None;
    }
    let mut kinds: &[&str] = if lesta { &LESTA } else { &RAREST };
    // Lesta's are the recorder's alone, and nothing `LESTA` goes by
    let none = Vec::new();
    let edges = if lesta { &none } else { r["interactions"].as_array()? };
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let sum = |v: &Value| v.as_array().map_or(0.0, |a| a.iter().map(num).sum());
    let winner = r["results"]["winner_team"].as_i64()?;
    // (ours, a carrier, tier) by account; non-positive IDs are bot seats
    let mut cast = HashMap::new();
    let (mut self_id, mut self_bad) = (None, false);
    let (mut top_tier, mut min_tier) = (0u8, u8::MAX);
    let mut enemy_tiers = [Vec::new(), Vec::new()]; // [0] = enemies of ally, [1] = allies (enemies of enemy)
    for (side, ally) in [("allies", true), ("enemies", false)] {
        for p in head["battle"][side]["players"].as_array()? {
            let id = p["account_id"].as_str().and_then(|a| a.parse::<i64>().ok()).or_else(|| p["account_id"].as_i64()).filter(|&id| id > 0);
            if p["is_self"] == true {
                if !ally || self_id.is_some() || id.is_none() {
                    self_bad = true;
                } else {
                    self_id = id;
                }
            }
            if let Some(id) = id {
                let tier = p["ship"]["tier"].as_u64().filter(|t| (1..=11).contains(t)).unwrap_or(0) as u8;
                top_tier = top_tier.max(tier);
                if tier > 0 {
                    min_tier = min_tier.min(tier);
                    enemy_tiers[usize::from(ally)].push(tier);
                }
                cast.insert(id, (ally, p["ship"]["kind"] == "AirCarrier", tier));
            }
        }
    }
    let perspective = {
        let v = &r["battle_meta"]["perspective_account_id"];
        v.as_i64().or_else(|| v.as_str()?.parse().ok()).filter(|&id| id > 0)
    };
    let recorder = perspective.or_else(|| (!self_bad).then_some(self_id).flatten());
    let settled: Value = log.rsplit(|b| *b == b'\n').find(|l| !l.is_empty()).and_then(|l| serde_json::from_slice(l).ok())?;
    let did: HashMap<i64, Did> = settled["live"]["players"].as_array()?.iter().filter_map(|p| Did::deserialize(p).ok()).filter_map(|d| Some((d.account?, d))).collect();
    let pull: HashMap<i64, f64> = settled["live"]["pulls"].as_array().into_iter().flatten().filter_map(|p| Some((p["account"].as_i64()?, p["points"].as_f64()?))).collect();

    let mut seen_accounts = HashSet::new();
    let mut seats = HashMap::new();
    let mut men = Vec::new();
    let players = r["results"]["players"].as_array()?;
    for p in players {
        let account = p["account_id"].as_i64()?;
        if account <= 0 || !seen_accounts.insert(account) {
            continue;
        }
        let Some(&(ally, carrier, tier)) = cast.get(&account) else { continue };
        let hp = p["hp_max_result"].as_f64().filter(|hp| hp.is_finite() && *hp >= 1.0);
        if hp.is_none() {
            // missing or invalid health column: drop every award that divides by or compares against ship HP
            kinds = if lesta { &["best"] } else { &NO_HP };
        }
        let higher = enemy_tiers[usize::from(!ally)].iter().filter(|&&t| t > tier).count();
        let underdog = tier > 0 && top_tier >= tier.saturating_add(2) && (top_tier >= tier.saturating_add(3) || higher >= 3);
        if let Some(seat) = p["seat_id"].as_i64() {
            seats.insert(seat, men.len());
        }
        let did = did.get(&account);
        let live_exact = did.is_some_and(|d| d.exact && d.dealt().is_some());
        let own_damage = (lesta && recorder == Some(account)).then(|| p["damage"].as_f64().filter(|d| d.is_finite() && *d >= 0.0)).flatten();
        men.push(Man {
            account,
            ally,
            carrier,
            tier,
            underdog,
            blamed: did.is_some_and(|d| !d.blame.is_null()),
            won: p["team_id"].as_i64()? == winner,
            alive: p["alive"] == true,
            hp: hp.unwrap_or(1.0),
            left: p["hp_left"].as_f64(),
            life: num(&p["life_sec"]),
            xp: num(&p["raw_exp"]),
            damage: if lesta { own_damage.or_else(|| did.and_then(Did::dealt)).unwrap_or(0.0) } else { num(&p["damage"]) },
            unsure: lesta && own_damage.is_none() && !live_exact,
            ratio_unsure: lesta && !live_exact,
            kills: num(&p["kills"]),
            distance: num(&p["distance"]),
            cap: num(&p["cp_capture_points"]),
            defend: num(&p["cp_dropped_points"]),
            taken: num(&p["received_damage"]),
            potential: crate::research::wg_potential_from_label(Some(layout_str), p).complete().unwrap_or(0.0),
            spotting: (!lesta || recorder == Some(account)).then(|| p["spotting"].as_f64().filter(|s| s.is_finite() && *s >= 0.0)).flatten(),
            fires: num(&p["fires"]),
            shots: sum(&p["shots_main"]),
            hits: sum(&p["hits_main"]),
            planes: sum(&p["planes_killed"]),
            ratio: did.and_then(|d| d.ratio),
            // Only the tier awards exclude the XP adjustment from the settled ratio.
            damage_ratio: p["damage"].as_f64().zip(did.and_then(|d| d.due).filter(|due| *due > 0.0)).map(|(damage, due)| damage / due),
            pull: pull.get(&account).copied(),
            ..Default::default()
        });
    }
    for i in 0..men.len() {
        let Man { ally, xp, tier, .. } = men[i];
        men[i].team_rank = 1 + men.iter().filter(|m| m.ally == ally && m.xp > xp).count();
        men[i].big_top = tier > 0 && tier == top_tier && top_tier >= min_tier.saturating_add(2);
    }
    let of: HashMap<i64, usize> = men.iter().enumerate().map(|(i, m)| (m.account, i)).collect();
    for e in edges {
        let at = |k: &str| e[k].as_i64().and_then(|a| of.get(&a)).copied();
        let (Some(a), Some(v)) = (at("source_account"), at("target_account")) else { continue };
        let dealt = num(&e["damage_total"]);
        men[a].fire += num(&e["fire"]);
        men[a].secondary += num(&e["secondary"]);
        if e["killed"] == true {
            let share = dealt / men[v].hp;
            men[a].shares.push(share);
        }
        men[v].burnt += num(&e["fire"]);
        men[v].torpedoed += num(&e["torpedo"]);
        men[v].torpedoes += num(&e["hits_by_weapon"][9]);
        men[v].by += f64::from(u8::from(dealt > 0.0 && a != v));
    }
    // the course of the battle, as far as the client saw it: rows of [second, clock ms, order, seat, ...]
    let rows = |section: &str, name: &str| r[section][name].as_array().cloned().unwrap_or_default();
    let seat = |v: &Value| v.as_i64().and_then(|s| seats.get(&s)).copied();
    for h in rows("ship_state", "health") {
        if let (Some(i), Some(hp)) = (seat(&h[3]), h[4].as_f64().filter(|hp| hp.is_finite() && *hp > 0.0)) {
            let share = hp / men[i].hp;
            men[i].lowest = Some(men[i].lowest.map_or(share, |l| l.min(share)));
        }
    }
    let died: HashMap<usize, i64> = rows("combat_events", "deaths").iter().filter_map(|d| Some((seat(&d[4])?, d[1].as_i64()?))).collect();
    let mut hits: HashMap<(usize, usize), Vec<(i64, f64)>> = HashMap::new();
    for d in rows("combat_events", "damage") {
        if let (Some(a), Some(v), Some(at), Some(damage)) = (seat(&d[3]), seat(&d[4]), d[1].as_i64(), d[5].as_f64().filter(|dmg| dmg.is_finite() && *dmg > 0.0)) {
            hits.entry((a, v)).or_default().push((at, damage));
        }
    }
    let mut hits: Vec<_> = hits.into_iter().collect();
    hits.sort_by_key(|&((a, v), _)| (a, men[v].account));
    for ((a, v), mut list) in hits {
        list.sort_by_key(|&(t, _)| t);
        // two-stack sliding window: O(n) without subtraction, avoiding Inf stickiness and cancellation
        let (mut front, mut back): (Vec<(i64, f64)>, Vec<(i64, f64)>) = (Vec::new(), Vec::new());
        let mut back_sum = 0.0;
        for (at, damage) in list {
            back.push((at, damage));
            back_sum += damage;
            loop {
                if front.is_empty() {
                    let mut acc = 0.0;
                    while let Some((t, d)) = back.pop() {
                        acc += d;
                        front.push((t, acc));
                    }
                    back_sum = 0.0;
                }
                match front.last() {
                    Some(&(t, _)) if at.saturating_sub(t) > BLOW => {
                        front.pop();
                    }
                    _ => break,
                }
            }
            let Some(&(first, front_sum)) = front.last() else { continue };
            let sum = front_sum + back_sum;
            let share = sum / men[v].hp;
            if share.is_finite() {
                let sank = died.get(&v).is_some_and(|d| (0..=3000).contains(&d.saturating_sub(first)));
                let better = men[a].blow.is_none_or(|b| share.total_cmp(&b.0).then(sum.total_cmp(&b.1)).then(sank.cmp(&b.2)).is_gt());
                if better {
                    men[a].blow = Some((share, sum, sank));
                }
            }
        }
    }

    let frames: Vec<Frame> = lines.filter_map(|l| serde_json::from_value(serde_json::from_slice::<Value>(l).ok()?.get_mut("live")?.take()).ok()).collect();
    let curve: Vec<(f64, f64)> = frames.iter().filter_map(|f| f.sec.zip(f.p)).collect();
    let won = men.iter().find(|m| m.ally).filter(|_| winner >= 0).map(|m| m.won);
    let mut low = None;
    if let Some(won) = won {
        let chance = |p: f64| if won { p } else { 1.0 - p };
        if let Some(&(sec, p)) = curve.iter().min_by(|a, b| chance(a.1).total_cmp(&chance(b.1))) {
            low = Some(chance(p));
            // what everybody had dealt by then, as far as the client had seen it
            if let Some(f) = frames.iter().rev().find(|f| f.sec.is_some_and(|s| s <= sec) && !f.players.is_empty()) {
                let had: HashMap<i64, f64> = f.players.iter().filter_map(|p| Some((p.account?, p.dealt()))).collect();
                for m in &mut men {
                    m.after = m.damage - had.get(&m.account).copied().unwrap_or(0.0);
                }
            }
        }
    }
    let complete = men.len() == players.len() && men.len() == cast.len()
        && ["allies", "enemies"].iter().map(|side| head["battle"][side]["players"].as_array().map_or(0, Vec::len)).sum::<usize>() == men.len()
        && men.iter().all(|m| m.won == (Some(m.ally) == won) || winner < 0);
    let kills_checked = r["quality"]["interaction_check"]["kills"] == true;
    let eligible: Vec<_> = kinds.iter().copied().filter(|k| !matches!(*k, "sail" | "tank" | "miss" | "sudden")
        || (complete && ab02::complete(k, players, kills_checked))).collect();
    let mut given = given(&men, low, &eligible);
    let me = recorder.filter(|id| !self_bad && self_id.is_none_or(|own| own == *id)).and_then(|id| men.iter().find(|m| m.account == id && m.ally));
    let spotting = me.and_then(|m| m.spotting);
    let facts = me.and_then(|m| {
        let mut mine = players.iter().filter(|p| p["account_id"].as_i64() == Some(m.account));
        let p = mine.next().filter(|_| mine.next().is_none())?;
        let rank = (complete && players.iter().all(|x| x["raw_exp"].as_f64().is_some_and(|v| v >= 0.0))).then_some(m.team_rank);
        Some(ab02::facts(p, rank, r["quality"]["interaction_check"]["kills"] != false))
    }).unwrap_or_default();
    let contributions = support::contributions(&head, &r);
    let personal_support = crate::history::battle_owner(&head["battle"]).0.and_then(|id| contributions.get(&id)).is_some_and(support::Support::notable);
    if !contributions.is_empty() {
        add_support(&mut given, &men, &contributions, expected);
    }
    let afloat = |ally: bool| men.iter().filter(|m| m.ally == ally && m.alive).count();
    Some(Awards {
        mvp: mvps(&men, winner < 0),
        given,
        mood: if winner < 0 { Some("draw") } else { won.and_then(|w| mood(Some(w), &curve, [afloat(true), afloat(false)])) },
        peak: curve.iter().map(|c| c.1).max_by(f64::total_cmp),
        partial: lesta,
        personal_support,
        spotting,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Twelve a side, 1–12 ours, who won; nobody did anything worth an award.
    fn men() -> Vec<Man> {
        (1..=24).map(|n| Man { account: n, ally: n <= 12, won: n <= 12, alive: true, hp: 50_000.0, left: Some(20_000.0), life: 900.0, xp: 500.0 + n as f64, damage: 50_000.0, taken: 30_000.0, shots: 100.0, hits: 30.0, ..Default::default() }).collect()
    }
    fn kinds(men: &[Man], low: Option<f64>) -> Vec<(&'static str, i64)> {
        given(men, low, &RAREST).iter().map(|a| (a.kind, a.account)).collect()
    }

    #[test]
    fn an_award_is_given_only_from_its_threshold_on() {
        assert_eq!(kinds(&men(), Some(0.3)), []);
        type Case = (&'static str, fn(&mut Man), fn(&mut Man));
        // just short of it, then just there
        let cases: [Case; 16] = [
            ("best", |m| m.ratio = Some(1.99), |m| m.ratio = Some(2.0)),
            ("tank", |m| m.potential = 1_499_999.0, |m| (m.potential, m.taken) = (1_500_000.0, 37_500.0)),
            ("fires", |m| m.fires = 11.0, |m| m.fires = 12.0),
            ("burnt", |m| m.burnt = 24_999.0, |m| m.burnt = 25_000.0),
            ("barely", |m| m.lowest = Some(0.05), |m| m.lowest = Some(0.049)),
            ("torpedoed", |m| m.torpedoes = 5.0, |m| m.torpedoes = 6.0),
            ("burst", |m| m.blow = Some((0.69, 1.0, true)), |m| m.blow = Some((0.7, 1.0, false))),
            ("steal", |m| (m.kills, m.shares) = (2.0, vec![0.1, 0.22]), |m| (m.kills, m.shares) = (2.0, vec![0.1, 0.19])),
            ("flak", |m| m.planes = 24.0, |m| m.planes = 25.0),
            ("sudden", |m| (m.alive, m.life, m.damage, m.team_rank, m.spotting) = (false, 300.0, 10_000.0, 10, Some(0.0)), |m| m.damage = 9_999.0),
            ("miss", |m| (m.shots, m.hits) = (199.0, 1.0), |m| m.shots = 200.0),
            ("secondary", |m| m.secondary = 19_999.0, |m| m.secondary = 20_000.0),
            ("star", |m| m.by = 8.0, |m| m.by = 9.0),
            ("spotter", |m| m.spotting = Some(149_999.0), |m| m.spotting = Some(150_000.0)),
            ("underdog", |m| (m.underdog, m.team_rank, m.damage_ratio) = (true, 2, Some(1.19)), |m| m.damage_ratio = Some(1.2)),
            ("top_fail", |m| (m.big_top, m.team_rank, m.damage_ratio) = (true, 9, Some(0.55)), |m| m.damage_ratio = Some(0.54)),
        ];
        for (kind, short, there) in cases {
            let mut m = men();
            short(&mut m[4]);
            assert_eq!(kinds(&m, None), [], "{kind}");
            there(&mut m[4]);
            assert_eq!(kinds(&m, None), [(kind, 5)]);
        }
        let mut m = men();
        (m[2].after, m[20].after) = (9_000.0, 90_000.0);
        // the winners had been under 30 %; the losers' 21 did not turn anything
        assert_eq!((kinds(&m, Some(0.3)), kinds(&m, Some(0.29))), (vec![], vec![("turn", 3)]));
        // a carrier shoots down planes, and deals its blows, for a living
        (m[4].carrier, m[4].planes, m[4].blow) = (true, 60.0, Some((1.0, 1.0, true)));
        assert_eq!(kinds(&m, None), []);
    }

    /// The bonus a low ship gets on its experience wins nothing, the cut a high one takes condemns nobody.
    #[test]
    fn the_two_tier_awards_go_by_damage_not_by_experience_alone() {
        let one = |f: fn(&mut Man)| {
            let mut m = men();
            f(&mut m[4]);
            kinds(&m, None)
        };
        let low = |f: fn(&mut Man)| {
            let mut m = men();
            (m[4].underdog, m[4].team_rank, m[4].damage_ratio) = (true, 1, Some(1.5));
            f(&mut m[4]);
            kinds(&m, None)
        };
        assert_eq!(low(|_| ()), [("underdog", 5)]);
        for f in [(|m| m.underdog = false) as fn(&mut Man), |m| m.team_rank = 3, |m| m.damage_ratio = None, |m| m.unsure = true] {
            assert_eq!(low(f), []);
        }
        let top = |f: fn(&mut Man)| {
            let mut m = men();
            (m[4].big_top, m[4].team_rank, m[4].damage_ratio) = (true, 12, Some(0.9));
            f(&mut m[4]);
            kinds(&m, None)
        };
        let given_to = [("top_fail", 5)];
        // last of his team by experience, but he dealt nearly his due
        assert_eq!(top(|_| ()), []);
        assert_eq!(top(|m| m.blamed = true), given_to);
        assert_eq!((top(|m| (m.alive, m.life, m.damage_ratio) = (false, 299.0, Some(0.59))), top(|m| (m.alive, m.life, m.damage_ratio) = (false, 300.0, Some(0.59)))), (given_to.to_vec(), vec![]));
        assert_eq!((top(|m| (m.team_rank, m.damage_ratio) = (9, Some(0.5))), top(|m| (m.team_rank, m.damage_ratio) = (8, Some(0.5)))), (given_to.to_vec(), vec![]));
        for f in [(|m| (m.blamed, m.big_top) = (true, false)) as fn(&mut Man), |m| (m.blamed, m.team_rank) = (true, 1), |m| (m.blamed, m.unsure) = (true, true), |m| (m.blamed, m.damage_ratio) = (true, None)] {
            assert_eq!(top(f), []);
        }
        assert_eq!(one(|m| (m.blamed, m.damage_ratio) = (true, Some(0.1))), []);
        // the figures in the order the app reads them; the worst of two, and nobody after him
        let mut m = men();
        (m[4].big_top, m[4].blamed, m[4].team_rank, m[4].damage_ratio) = (true, true, 10, Some(0.4));
        (m[16].big_top, m[16].blamed, m[16].team_rank, m[16].damage_ratio) = (true, true, 11, Some(0.3));
        (m[6].underdog, m[6].team_rank, m[6].damage_ratio, m[7].underdog, m[7].team_rank, m[7].damage_ratio) = (true, 2, Some(1.3), true, 1, Some(1.25));
        let g = given(&m, None, &RAREST);
        assert_eq!(g.iter().map(|a| (a.kind, a.account, a.figures.clone(), a.next)).collect::<Vec<_>>(), [("underdog", 7, vec![1.3, 507.0, 50_000.0], Some((8, 1.25))), ("top_fail", 17, vec![0.3, 50_000.0, 517.0], None)]);
    }

    #[test]
    fn ab02_ties_do_not_depend_on_roster_order_and_protected_players_do_not_yield_their_title() {
        let mut m = men();
        for p in &mut m[..2] { (p.shots, p.hits) = (200.0, 10.0); }
        assert_eq!(kinds(&m, None), [("miss", 1), ("miss", 2)]);
        (m[1].shots, m[1].hits) = (400.0, 20.0);
        assert_eq!(kinds(&m, None), [("miss", 2)]);
        m[0].potential = 1_500_000.0;
        m[0].taken = 37_500.0;
        m[2].potential = 2_000_000.0;
        m[2].taken = 50_000.0;
        assert_eq!(kinds(&m, None), [("miss", 2), ("tank", 3)]);
        (m[3].distance, m[3].team_rank, m[4].distance, m[4].team_rank) = (76.0, 3, 70.0, 4);
        assert!(!kinds(&m, None).iter().any(|(k, _)| *k == "sail"));
        for p in &mut m[5..7] {
            (p.alive, p.life, p.damage, p.team_rank, p.spotting) = (false, 300.0, 9_999.0, 10, Some(9_999.0));
        }
        m[6].damage = 8_000.0;
        let sudden = |m: &[Man]| kinds(m, None).into_iter().find(|(k, _)| *k == "sudden").map(|(_, id)| id);
        assert_eq!(sudden(&m), Some(7));
        m[5].team_rank = 9;
        let exempt: [fn(&mut Man); 8] = [
            |p| p.spotting = Some(10_000.0), |p| p.cap = 1.0, |p| p.defend = 1.0, |p| p.kills = 1.0,
            |p| p.team_rank = 9, |p| p.life = 0.0, |p| p.life = 301.0, |p| p.damage = 10_000.0,
        ];
        for protect in exempt {
            let mut p = Man { alive: false, life: 300.0, damage: 9_999.0, team_rank: 10, spotting: Some(0.0), ..Default::default() };
            protect(&mut p);
            assert_eq!(sudden(&[p]), None);
        }
    }

    #[test]
    fn six_pennants_at_most_one_a_player_the_rarer_first() {
        let mut m = men();
        (m[0].ratio, m[0].fires, m[1].fires, m[2].torpedoes, m[3].by, m[4].burnt) = (Some(3.0), 20.0, 13.0, 9.0, 10.0, 40_000.0);
        (m[5].planes, m[6].spotting, m[8].secondary) = (30.0, Some(200_000.0), 30_000.0);
        // 1 has the fires, so 超常发挥 goes to nobody; 吃雷仙人, the most common of the rest, finds no room
        assert_eq!(kinds(&m, None), [("star", 4), ("fires", 1), ("spotter", 7), ("flak", 6), ("burnt", 5), ("secondary", 9)]);
        let g = given(&m, None, &RAREST);
        assert_eq!((g[1].figures.clone(), g[1].next), (vec![20.0, 0.0], Some((2, 13.0))));
        assert_eq!(g[0].next, None);
    }

    #[test]
    fn the_mvp_is_who_earned_the_most_experience_of_each_side() {
        let mut m = men();
        (m[3].xp, m[7].xp, m[7].damage, m[7].pull, m[2].pull, m[7].ratio) = (2000.0, 2000.0, 90_000.0, Some(3.0), Some(8.0), Some(1.4));
        let told = |v: Vec<Mvp>| v.iter().map(|m| (m.account, m.won, m.pull, m.next)).collect::<Vec<_>>();
        assert_eq!(told(mvps(&m, false)), [(8, Some(true), Some(2), Some((4, 2000.0))), (24, Some(false), None, Some((23, 523.0)))]);
        m.iter_mut().for_each(|m| m.won = false);
        assert_eq!(told(mvps(&m, true)), [(8, None, Some(2), Some((4, 2000.0))), (24, None, None, Some((23, 523.0)))]);
    }

    #[test]
    fn underdog_mvp_requires_big_bottom_and_par_damage() {
        let mut m = men();
        m[0].xp = 2500.0;
        m[0].underdog = true;
        m[0].ratio = Some(1.05);
        m[12].xp = 2500.0;
        m[12].underdog = true;
        m[12].ratio = Some(0.95); // inflated by tier XP bonus, damage below par -> not underdog MVP
        let v = mvps(&m, false);
        assert_eq!((v[0].account, v[0].underdog, v[1].account, v[1].underdog), (1, true, 13, false));
    }

    #[test]
    fn the_mood_goes_by_the_chance_and_the_ships_left() {
        let line = |p: [f64; 4]| p.into_iter().enumerate().map(|(i, p)| (i as f64 * 300.0, p)).collect::<Vec<_>>();
        for (won, p, left, is) in [
            (Some(true), [0.5, 0.2, 0.6, 0.9], [8, 1], Some("comeback")),
            (Some(false), [0.5, 0.8, 0.6, 0.1], [2, 3], Some("thrown")),
            (Some(true), [0.5, 0.7, 0.9, 0.99], [9, 3], Some("crush")),
            (Some(false), [0.5, 0.3, 0.1, 0.01], [1, 8], Some("crushed")),
            (Some(true), [0.5, 0.6, 0.5, 0.6], [4, 3], Some("narrow")),
            (Some(false), [0.5, 0.4, 0.5, 0.4], [3, 4], Some("close")),
            (Some(true), [0.5, 0.7, 0.8, 0.95], [6, 3], None),
            (None, [0.5; 4], [3, 3], Some("draw")),
        ] {
            assert_eq!(mood(won, &line(p), left), is);
        }
    }

    /// A log of a settled battle won by 1 and 2 over 3 and 4. 1 is the recorder; 2 ended with a sliver of health after he
    /// took most of 3's at once, and 4 did well over his due. `layout`: whose results; Lesta's have the damage of the
    /// recorder alone, and the client saw all that 3 dealt.
    fn log(layout: &str, mode: &str) -> Vec<u8> {
        let lesta = layout.starts_with("lesta-");
        let seat = |n: i64| json!({ "account_id": n.to_string(), "ship": { "id": "1", "kind": "Cruiser" } });
        let player = |(n, xp, kills): (i64, f64, i64)| {
            let mut p = json!({ "account_id": n, "seat_id": n * 10, "team_id": i64::from(n > 2), "alive": n < 3, "life_sec": 700.0, "kills": kills, "raw_exp": xp, "hp_max_result": 50_000 });
            if !lesta || n == 1 {
                let all = json!({ "damage": 60_000, "spotting": 160_000, "shots_main": [200, 0, 0], "hits_main": [if n == 1 { 10 } else { 40 }, 0, 0] });
                p.as_object_mut().unwrap().extend(all.as_object().unwrap().clone());
            }
            if !lesta {
                p["agro_art"] = json!(2e6);
            }
            p
        };
        let players = [(1, 900.0, 1), (2, 1500.0, 1), (3, 800.0, 0), (4, 700.0, 0)].map(player);
        let results = json!({ "result_source": "commonList", "winner_team": 0, "players": players });
        let labels = json!({ "battle_meta": {}, "schema_layout": layout, "interaction_check": null, "label_issue": null, "results": results, "interactions": if lesta { Value::Null } else { json!([]) } });
        let seen = json!({ "ship_state": { "health": [[5, 5000, 1, 20, 50_000], [600, 600_000, 2, 20, 1_000]] },
            "combat_events": { "deaths": [], "damage": [[300, 300_000, 1, 20, 30, 30_000], [300, 300_900, 2, 20, 30, 10_000], [400, 400_000, 3, 20, 30, 10_000]] } });
        let head = json!({ "battle": { "mode": mode, "allies": { "players": [seat(1), seat(2)] }, "enemies": { "players": [seat(3), seat(4)] } },
            "research": { "battle_meta": { "schema_version": 1 }, "quality": {}, "observations": seen.to_string() } });
        let live = |n: i64, damage: f64, exact: bool, ratio: f64| json!({ "account": n, "damage": damage, "credit": 5_000.0, "exact": exact, "ratio": ratio });
        let end = json!({ "clock": 700.0, "live": { "settled": true, "players": [live(1, 60_000.0, true, 1.0), live(2, 50_000.0, !lesta, 1.4), live(3, 40_000.0, true, 1.0), live(4, 90_000.0, !lesta, 2.1)] },
            "research_labels": labels.to_string() });
        [head, json!({ "clock": 60.0, "live": { "sec": 60, "p": 0.6, "players": [] } }), end].map(|l| l.to_string()).join("\n").into_bytes()
    }

    /// The losing side has all five achievements. 6 precedes 5 in the roster but not the settlement.
    fn support_head() -> Value {
        let seat = |n: i64| json!({ "account_id": n.to_string(), "ship": {
            "id": n.to_string(), "kind": if n == 7 || n == 8 { "Destroyer" } else { "Cruiser" }, "tier": 10 } });
        let allies = [1, 2, 3, 4, 6, 5].map(seat);
        let enemies = [7, 8, 9, 10, 11, 12].map(seat);
        let players: Vec<_> = (1..=12).map(|n| json!({
            "account_id": n, "ship_id": n, "team_id": i64::from(n > 6), "alive": true, "life_sec": 700,
            "hp_max_result": if n == 7 { 20_000 } else { 25_000 }, "agro_art": 0,
            "damage": match n { 1 => 22_500, 2 => 10_000, _ => 0 }, "spotting": if n == 3 { 10_000 } else { 0 },
            "raw_exp": match n { 1 => 1_500, 2 => 1_000, 3 => 1_200, _ => 900 },
            "cp_capture_points": match n { 2 => 60, 5 | 6 => 120, _ => 0 },
            "cp_dropped_points": match n { 2 => 40, 4 => 80, _ => 0 }
        })).collect();
        json!({
            "battle": { "mode": "pvp", "allies": { "players": allies }, "enemies": { "players": enemies } },
            "research": { "battle_meta": { "schema_version": 1 }, "quality": {}, "labels": {
                "battle_meta": {}, "schema_layout": "wg-15.11-550",
                "results": { "result_source": "commonList", "winner_team": 1, "players": players },
                "interaction_check": { "attacker": true, "victim": true, "kills": true },
                "interactions": [
                    { "source_account": 1, "target_account": 7, "damage_total": 10_000, "spotting": 0 },
                    { "source_account": 1, "target_account": 8, "damage_total": 12_500, "spotting": 0 },
                    { "source_account": 2, "target_account": 9, "damage_total": 10_000, "spotting": 0 },
                    { "source_account": 3, "target_account": 7, "damage_total": 0, "spotting": 10_000 }
                ] } }
        })
    }

    fn support_log(head: &Value) -> Vec<u8> {
        let last = json!({ "live": { "settled": true, "players": [] } });
        format!("{head}\n{last}").into_bytes()
    }

    #[test]
    fn ab02_awards_compare_the_whole_field_before_applying_protection() {
        let podium = |h: &Value| of(&support_log(h)).unwrap().given.into_iter()
            .filter(|a| ["tank", "miss", "sail", "sudden"].contains(&a.kind))
            .map(|a| (a.kind, a.account)).collect::<Vec<_>>();
        let mut h = support_head();
        fn rows(h: &mut Value) -> &mut Value { h.pointer_mut("/research/labels/results/players").unwrap() }
        for p in rows(&mut h).as_array_mut().unwrap() {
            p["distance"] = json!(40);
            p["shots_main"] = json!([0, 0, 0]);
            p["hits_main"] = json!([0, 0, 0]);
            p["received_damage"] = json!(10000);
            for key in ["kills", "agro_air", "agro_dbomb", "agro_tpd"] {
                p[key] = json!(0);
            }
        }
        let ps = rows(&mut h);
        ps[6]["alive"] = json!(false);
        ps[6]["agro_art"] = json!(1_500_000);
        ps[6]["received_damage"] = json!(37_500);
        ps[7]["shots_main"] = json!([200, 0, 0]);
        ps[7]["hits_main"] = json!([19, 0, 0]);
        ps[8]["distance"] = json!(70.0);
        ps[8]["raw_exp"] = json!(699);
        assert_eq!(podium(&h), [("sail", 9), ("miss", 8), ("tank", 7)]);
        let ps = rows(&mut h);
        ps[7]["hits_main"] = json!([20, 0, 0]);
        ps[6]["received_damage"] = json!(0);
        ps[9]["distance"] = json!(71);
        ps[9]["raw_exp"] = json!(700);
        assert!(podium(&h).is_empty());
        rows(&mut h)[9]["distance"] = Value::Null;
        assert!(podium(&h).is_empty());
    }

    #[test]
    fn spotting_is_the_recorders_own_and_never_a_guess() {
        let mut h = support_head();
        h["battle"]["allies"]["players"][1]["is_self"] = true.into();
        let spotting = |h: &Value| of(&support_log(h)).unwrap().spotting;
        let me = h["battle"]["allies"]["players"][1]["account_id"].clone();
        let me = me.as_i64().or_else(|| me.as_str()?.parse().ok()).unwrap();
        for (told, want) in [(json!(82_000), Some(82_000.0)), (json!(0), Some(0.0)), (Value::Null, None)] {
            for p in h.pointer_mut("/research/labels/results/players").unwrap().as_array_mut().unwrap() {
                p["spotting"] = if p["account_id"].as_i64() == Some(me) { told.clone() } else { json!(5) };
            }
            assert_eq!(spotting(&h), want);
        }
        let facts = |h: &Value| of(&support_log(h)).unwrap().facts;
        assert_eq!(facts(&h), [Fact::Rank(3), Fact::Cap(60.0), Fact::Defend(40.0)]);
        // two seats marked as the user's: nobody's figure is taken for his
        h["battle"]["allies"]["players"][0]["is_self"] = true.into();
        assert_eq!((spotting(&h), facts(&h)), (None, vec![]));
    }

    #[test]
    fn support_medals_use_the_medium_thresholds_even_on_a_loss() {
        let log = support_log(&support_head());
        let table = |damage| HashMap::from([("2".to_string(), crate::expected::Expected { damage, frags: 1.0, win_rate: 50.0 })]);
        let given = with_expected(&log, &table(10_001.0)).unwrap().given;
        assert_eq!(given.iter().map(|g| (g.kind, g.account, g.figures.clone())).collect::<Vec<_>>(), [
            ("behind", 2, vec![1_000.0, 3.0, 10_000.0, 10_001.0]),
            ("ddspot", 3, vec![0.5, 10_000.0]),
            ("defend", 4, vec![80.0]),
            ("cap", 6, vec![120.0]),
            ("dd", 1, vec![1.0, 22_500.0]),
        ]);
        assert!(given.iter().all(|g| g.next.is_none()));
        assert_eq!(of(&log).unwrap().given, &given[1..]);
        assert_eq!(with_expected(&log, &table(10_000.0)).unwrap().given, &given[1..]);
    }

    #[test]
    fn support_medals_require_verified_random_battle_results_and_do_not_round_up() {
        let awards = |head: &Value| of(&support_log(head)).unwrap().given;
        let mut head = support_head();
        head["battle"]["mode"] = json!("ranked");
        assert!(awards(&head).is_empty());
        head["battle"]["mode"] = json!("pvp");
        head["research"]["labels"]["interaction_check"]["victim"] = json!(false);
        assert!(awards(&head).is_empty());
        let mut head = support_head();
        let labels = &mut head["research"]["labels"];
        labels["interactions"][0]["damage_total"] = json!(9_999);
        labels["interactions"][3]["spotting"] = json!(9_999);
        let players = &mut labels["results"]["players"];
        players[0]["damage"] = json!(22_499);
        players[2]["spotting"] = json!(9_999);
        players[3]["cp_dropped_points"] = json!(79);
        players[4]["cp_capture_points"] = json!(119);
        players[5]["cp_capture_points"] = json!(119);
        assert!(awards(&head).is_empty());
    }

    #[test]
    fn support_medals_compare_cumulative_shares_without_order_noise() {
        let mut head = support_head();
        head["battle"]["enemies"]["players"][2]["ship"]["kind"] = json!("Destroyer");
        let labels = &mut head["research"]["labels"];
        labels["results"]["players"][0]["damage"] = json!(20_000);
        labels["results"]["players"][7]["hp_max_result"] = json!(20_000);
        labels["results"]["players"][8]["hp_max_result"] = json!(20_000);
        labels["interactions"][0]["damage_total"] = json!(4_000);
        labels["interactions"][1]["damage_total"] = json!(14_000);
        labels["interactions"].as_array_mut().unwrap().push(json!({"source_account":1, "target_account":9, "damage_total":2000, "spotting":0}));
        let hunter = |h: &Value| of(&support_log(h)).unwrap().given.into_iter().find(|a| a.kind == "dd").map(|a| a.figures);
        assert_eq!(hunter(&head), Some(vec![1.0, 20_000.0]));
        head["research"]["labels"]["interactions"].as_array_mut().unwrap().reverse();
        assert_eq!(hunter(&head), Some(vec![1.0, 20_000.0]));
    }

    #[test]
    fn support_medals_break_ties_by_xp_but_never_displace_or_fall_through() {
        let medals = |head: &Value| of(&support_log(head)).unwrap().given.into_iter().map(|a| (a.kind, a.account)).collect::<Vec<_>>();
        let mut head = support_head();
        head["research"]["labels"]["results"]["players"][4]["raw_exp"] = json!(901);
        assert_eq!(medals(&head), [("ddspot", 3), ("defend", 4), ("cap", 5), ("dd", 1)]);
        head["research"]["labels"]["results"]["players"][4]["fires"] = json!(12);
        // 5 already got a medal, so the capture medal must not fall to 6.
        assert_eq!(medals(&head), [("fires", 5), ("ddspot", 3), ("defend", 4), ("dd", 1)]);
        head["battle"]["allies"]["players"][1]["is_self"] = json!(true);
        let players = &mut head["research"]["labels"]["results"]["players"];
        players[6]["planes_killed"] = json!([25]);
        for p in players.as_array_mut().unwrap() {
            p["shots_main"] = json!([0, 0, 0]);
            p["hits_main"] = json!([0, 0, 0]);
            p["received_damage"] = json!(25_000);
            for key in ["agro_tpd", "agro_air", "agro_dbomb"] { p[key] = json!(0); }
        }
        players[7]["shots_main"] = json!([200, 0, 0]);
        players[7]["hits_main"] = json!([10, 0, 0]);
        players[8]["agro_art"] = json!(1_500_000);
        players[9]["alive"] = json!(false);
        players[9]["life_sec"] = json!(100);
        assert!(of(&support_log(&head)).unwrap().personal_support);
        // A six-player side cannot have anyone outside its top nine.
        assert_eq!(medals(&head), [("miss", 8), ("fires", 5), ("flak", 7), ("tank", 9), ("ddspot", 3), ("defend", 4)]);
    }

    #[test]
    fn a_ranked_battle_has_a_podium_as_a_random_one_has() {
        let of = |mode| of(&log("wg-15.11-550", mode));
        let a = of("ranked").unwrap();
        assert_eq!((&a, a.partial), (&of("pvp").unwrap(), false));
        assert_eq!(a.mvp.iter().map(|m| (m.account, m.damage, m.spotting)).collect::<Vec<_>>(), [(2, Some(60_000.0), Some(160_000.0)), (3, Some(60_000.0), Some(160_000.0))]);
        assert!(["miss", "tank", "burst"].iter().any(|k| a.given.iter().any(|g| g.kind == *k)), "{:?}", a.given);
        // a whole side gets the same experience
        assert_eq!(of("clan"), None);
    }

    #[test]
    fn who_sailed_low_or_high_is_read_from_the_log() {
        let with_due = |tiers: [u8; 4], blamed: i64, due: Option<u32>| {
            // without the blow of 2, a rarer award than these
            let mut text = String::from_utf8(log("wg-15.11-550", "pvp")).unwrap().replace("30000]", "3000]");
            if let Some(due) = due {
                text = text.replace(r#""ratio":"#, &format!(r#""due":{due},"ratio":"#));
            }
            for (n, tier) in (1..).zip(tiers) {
                text = text.replace(&format!(r#""account_id":"{n}","ship":{{"#), &format!(r#""account_id":"{n}","ship":{{"tier":{tier},"#));
            }
            text = text.replace(&format!(r#"{{"account":{blamed},"#), &format!(r#"{{"account":{blamed},"blame":[600.0,30000.0],"#));
            let awards = of(text.as_bytes()).unwrap();
            assert_eq!(awards.mvp.iter().find(|m| m.account == 2).unwrap().ratio, Some(1.4));
            awards.given.into_iter().filter(|g| ["underdog", "top_fail"].contains(&g.kind)).map(|g| (g.kind, g.account, g.figures)).collect::<Vec<_>>()
        };
        // The settled ratios (1.4 and 2.1) include XP. Both dealt 60k according to the results.
        let tiers = [9, 7, 10, 10];
        assert_eq!(with_due(tiers, 0, Some(120_000)), [("top_fail", 4, vec![0.5, 60_000.0, 700.0])]);
        for missing in [None, Some(0)] {
            assert!(with_due(tiers, 4, missing).is_empty());
        }
        let given = |tiers, blamed| with_due(tiers, blamed, Some(50_000));
        let low = ("underdog", 2, vec![1.2, 1500.0, 60_000.0]);
        // 2 three tiers under the top, two under it with too few above him, and all alike
        assert_eq!(given([10, 7, 10, 10], 0), std::slice::from_ref(&low));
        assert_eq!((given([10, 8, 10, 10], 0), given([10; 4], 4)), (vec![], vec![]));
        // 4 is 战犯 in a ship of the top tier; 3 would be too, but has the most experience of his side
        assert_eq!(given([10, 7, 10, 10], 4), [low.clone(), ("top_fail", 4, vec![1.2, 60_000.0, 700.0])]);
        assert_eq!((given([10, 7, 10, 10], 3), given([10, 7, 10, 9], 4)), (vec![low.clone()], vec![low]));
    }

    /// User, 2026-12-25: "莱服加mvp和那三种奖".
    #[test]
    fn a_lesta_battle_has_its_mvps_and_the_three_awards_its_log_can_tell() {
        for mode in ["pvp", "ranked"] {
            let a = of(&log("lesta-26.12-124", mode)).unwrap();
            // what 2 dealt was not all seen, so nothing is said of it; 3 was in sight; nobody's spotting but the recorder's
            assert_eq!(a.mvp.iter().map(|m| (m.account, m.xp, m.kills, m.damage, m.ratio, m.spotting)).collect::<Vec<_>>(), [(2, 1500.0, 1.0, None, None, None), (3, 800.0, 0.0, Some(40_000.0), Some(1.0), None)]);
            // the recorder missed enough for an award and spotted enough for another, but nobody knows the others' figures
            assert_eq!(a.given.iter().map(|g| (g.kind, g.account, g.figures.clone())).collect::<Vec<_>>(), [("burst", 2, vec![0.8, 40_000.0, 0.0]), ("best", 4, vec![2.1, 700.0])]);
            assert!(a.partial);
        }
        // the health he had left is not in the results either
        let calm = String::from_utf8(log("lesta-26.12-124", "pvp")).unwrap().replace("30000]", "3000]");
        let a = of(calm.as_bytes()).unwrap();
        assert_eq!(a.given.iter().map(|g| (g.kind, g.figures.clone())).collect::<Vec<_>>(), [("barely", vec![0.02]), ("best", vec![2.1, 700.0])]);
        // a build whose health column nobody checked keeps what does not go by health
        let b = of(String::from_utf8(log("lesta-26.12-124", "pvp")).unwrap().replace("hp_max_result", "x").as_bytes()).unwrap();
        assert_eq!((b.mvp, b.given.iter().map(|g| g.kind).collect::<Vec<_>>()), (a.mvp, vec!["best"]));
    }

    /// Rebuilds `log(layout, mode)` after letting `edit` mutate `(head, seen, end, labels)`.
    fn edit_log(layout: &str, mode: &str, edit: impl FnOnce(&mut Value, &mut Value, &mut Value, &mut Value)) -> Vec<u8> {
        let raw = String::from_utf8(log(layout, mode)).unwrap();
        let mut lines: Vec<Value> = raw.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let mut seen: Value = serde_json::from_str(lines[0]["research"]["observations"].as_str().unwrap()).unwrap();
        let mut labels: Value = serde_json::from_str(lines[2]["research_labels"].as_str().unwrap()).unwrap();
        let [head, mid, end] = &mut lines[..] else { unreachable!() };
        edit(head, &mut seen, end, &mut labels);
        head["research"]["observations"] = json!(seen.to_string());
        end["research_labels"] = json!(labels.to_string());
        [head, mid, end].map(|l| l.to_string()).join("\n").into_bytes()
    }

    #[test]
    fn lesta_invalid_hp_max_result_drops_health_awards() {
        for bad in [json!(0), json!(-10), json!(0.5), json!("bad"), json!(false), Value::Null] {
            // even a 1-damage hit on a target with bad hp_max_result must not trigger burst via max(1.0)
            let bytes = edit_log("lesta-26.12-124", "pvp", |_, seen, _, labels| {
                labels["results"]["players"][2]["hp_max_result"] = bad.clone();
                seen["combat_events"]["damage"] = json!([[300, 300_000, 1, 20, 30, 1]]);
            });
            let a = of(&bytes).unwrap();
            assert!(a.partial, "bad={bad}");
            assert_eq!(a.mvp.len(), 2, "bad={bad}");
            assert_eq!(a.given.iter().map(|g| g.kind).collect::<Vec<_>>(), ["best"], "bad={bad}");

            // WG also drops the HP-dependent awards instead of silently clamping hp to 1.0.
            let wg = edit_log("wg-15.11-550", "pvp", |_, seen, _, labels| {
                labels["results"]["players"][2]["hp_max_result"] = bad.clone();
                seen["combat_events"]["damage"] = json!([[300, 300_000, 1, 20, 30, 1]]);
            });
            let w = of(&wg).unwrap();
            assert_eq!(w.mvp.len(), 2, "wg bad={bad}");
            assert!(!w.given.iter().any(|g| ["burnt", "barely", "burst", "steal"].contains(&g.kind)), "wg bad={bad}: {:?}", w.given);
            assert!(w.given.iter().any(|g| g.kind == "miss"), "wg bad={bad}: {:?}", w.given);
        }
        // an unmapped player (not in cast) with bad hp_max_result does not degrade Lesta health awards
        let unmapped = edit_log("lesta-26.12-124", "pvp", |_, _, _, labels| {
            labels["results"]["players"].as_array_mut().unwrap().push(json!({ "account_id": 999, "seat_id": 99, "team_id": 0, "alive": true, "life_sec": 700.0, "kills": 0, "raw_exp": 100.0, "hp_max_result": 0 }));
        });
        assert!(of(&unmapped).unwrap().given.iter().any(|g| g.kind == "burst"));
    }

    #[test]
    fn burst_window_sorts_out_of_order_hits_filters_invalid_and_avoids_overflow() {
        // out-of-order hits 100 s apart must not coalesce into a burst
        let disjoint = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["damage"] = json!([[400, 400_000, 1, 20, 30, 20_000], [300, 300_000, 2, 20, 30, 20_000]]);
        });
        assert!(!of(&disjoint).unwrap().given.iter().any(|g| g.kind == "burst"));

        // out-of-order hits within BLOW combine, negative/zero/non-numeric hits do not cancel or distort them, and exact BLOW/sank edges hold
        let grouped = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["deaths"] = json!([[303, 303_000, 1, 20, 30]]);
            seen["combat_events"]["damage"] = json!([
                [301, 301_500, 1, 20, 30, 20_000],
                [300, 300_000, 2, 20, 30, 20_000],
                [300, 300_500, 3, 20, 30, -50_000],
                [300, 300_600, 4, 20, 30, "bad"],
                [300, 300_700, 5, 20, 30, 0]
            ]);
        });
        let burst = of(&grouped).unwrap().given.into_iter().find(|g| g.kind == "burst").unwrap();
        assert_eq!((burst.account, burst.figures), (2, vec![0.8, 40_000.0, 1.0]));

        // 1501 ms apart is outside BLOW; death 3001 ms after blow start or before blow start does not mark sank
        let just_outside = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["damage"] = json!([[301, 301_501, 1, 20, 30, 20_000], [300, 300_000, 2, 20, 30, 20_000]]);
        });
        assert!(!of(&just_outside).unwrap().given.iter().any(|g| g.kind == "burst"));
        for death_ms in [299_999_i64, 303_001] {
            let not_sank = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
                seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
                seen["combat_events"]["deaths"] = json!([[300, death_ms, 1, 20, 30]]);
                seen["combat_events"]["damage"] = json!([[300, 300_000, 1, 20, 30, 40_000]]);
            });
            let b = of(&not_sank).unwrap().given.into_iter().find(|g| g.kind == "burst").unwrap();
            assert_eq!(b.figures[2], 0.0, "death_ms={death_ms}");
        }

        // extreme i64 timestamps must neither overflow subtraction nor merge across the i64 range
        let far = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["deaths"] = json!([[0, i64::MIN, 1, 20, 30]]);
            seen["combat_events"]["damage"] = json!([[0, i64::MAX, 1, 20, 30, 20_000], [0, i64::MIN, 2, 20, 30, 20_000]]);
        });
        assert!(!of(&far).unwrap().given.iter().any(|g| g.kind == "burst"));

        let edges = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["deaths"] = json!([[0, i64::MAX, 1, 20, 30]]);
            seen["combat_events"]["damage"] = json!([
                [0, i64::MAX, 1, 20, 30, 25_000],
                [0, i64::MIN, 2, 20, 30, 20_000],
                [0, i64::MAX - 500, 3, 20, 30, 25_000],
                [0, i64::MIN + 1_000, 4, 20, 30, 20_000]
            ]);
        });
        let burst = of(&edges).unwrap().given.into_iter().find(|g| g.kind == "burst").unwrap();
        assert_eq!((burst.account, burst.figures), (2, vec![1.0, 50_000.0, 1.0]));

        // an intermediate Inf window must not poison the overlapping finite window that follows ([1000, 2000] = 1.6e308 > 1.0e308)
        let inf_recover = edit_log("lesta-26.12-124", "pvp", |_, seen, _, _| {
            seen["ship_state"]["health"] = json!([[5, 5000, 1, 20, 50_000]]);
            seen["combat_events"]["damage"] = json!([[0, 0, 1, 20, 30, 1.0e308], [1, 1000, 2, 20, 30, 1.0e308], [2, 2000, 3, 20, 30, 0.6e308]]);
        });
        let b = of(&inf_recover).unwrap().given.into_iter().find(|g| g.kind == "burst").unwrap();
        assert_eq!(b.figures[1], 1.6e308);
    }

    #[test]
    fn bot_seats_and_duplicate_accounts_are_excluded_from_mvp_and_awards() {
        let bytes = edit_log("lesta-26.12-124", "pvp", |head, seen, end, labels| {
            let bot_seat = |id: Value| json!({ "account_id": id, "ship": { "id": "1", "kind": "Cruiser" } });
            head["battle"]["allies"]["players"].as_array_mut().unwrap().push(bot_seat(json!("-1")));
            head["battle"]["allies"]["players"].as_array_mut().unwrap().push(bot_seat(json!(0)));
            head["battle"]["enemies"]["players"].as_array_mut().unwrap().push(bot_seat(json!(-2)));
            let ps = labels["results"]["players"].as_array_mut().unwrap();
            ps.push(json!({ "account_id": -1, "seat_id": 91, "team_id": 0, "alive": true, "life_sec": 700.0, "kills": 5, "raw_exp": 9999.0, "hp_max_result": 0 }));
            ps.push(json!({ "account_id": 0, "seat_id": 92, "team_id": 0, "alive": true, "life_sec": 700.0, "kills": 5, "raw_exp": 9999.0, "hp_max_result": 0 }));
            ps.push(json!({ "account_id": -2, "seat_id": 93, "team_id": 1, "alive": true, "life_sec": 700.0, "kills": 5, "raw_exp": 9999.0, "hp_max_result": 0 }));
            // duplicate human player row must not let account 2 become its own runner-up
            let dup = ps[1].clone();
            ps.push(dup);
            let live = end["live"]["players"].as_array_mut().unwrap();
            live.push(json!({ "account": -1, "damage": 200_000.0, "exact": true, "ratio": 5.0 }));
            live.push(json!({ "account": -2, "damage": 200_000.0, "exact": true, "ratio": 5.0 }));
            end["live"]["pulls"] = json!([{ "account": -1, "points": 99.0 }, { "account": 2, "points": 5.0 }]);
            seen["combat_events"]["damage"].as_array_mut().unwrap().push(json!([300, 300_000, 9, 91, 30, 50_000]));
        });
        let a = of(&bytes).unwrap();
        assert_eq!(a.mvp.iter().map(|m| (m.account, m.pull, m.next)).collect::<Vec<_>>(), [(2, Some(1), Some((1, 900.0))), (3, None, Some((4, 700.0)))]);
        assert_eq!(a.given.iter().map(|g| (g.kind, g.account)).collect::<Vec<_>>(), [("burst", 2), ("best", 4)]);
        assert!(a.given.iter().all(|g| g.next.is_none_or(|(id, _)| id > 0)));
    }

    #[test]
    fn lesta_recorder_keeps_settled_damage_when_live_missing_or_not_exact() {
        // missing from settled live.players (identified via is_self)
        let missing = edit_log("lesta-26.12-124", "pvp", |head, _, end, labels| {
            head["battle"]["allies"]["players"][0]["is_self"] = json!(true);
            labels["results"]["players"][0]["raw_exp"] = json!(2000.0);
            end["live"]["players"].as_array_mut().unwrap().retain(|p| p["account"] != 1);
        });
        let a = of(&missing).unwrap();
        assert_eq!((a.mvp[0].account, a.mvp[0].damage, a.mvp[0].ratio, a.mvp[0].spotting), (1, Some(60_000.0), None, Some(160_000.0)));

        // present with exact=false (e.g. reconnect): settled damage is kept, stale live ratio is NOT leaked
        let reconnect = edit_log("lesta-26.12-124", "pvp", |head, _, end, labels| {
            head["battle"]["allies"]["players"][0]["is_self"] = json!(true);
            labels["results"]["players"][0]["raw_exp"] = json!(2000.0);
            end["live"]["players"][0] = json!({ "account": 1, "damage": 20_000.0, "credit": 5_000.0, "exact": false, "ratio": 1.2 });
        });
        let b = of(&reconnect).unwrap();
        assert_eq!((b.mvp[0].account, b.mvp[0].damage, b.mvp[0].ratio), (1, Some(60_000.0), None));

        // identified via battle_meta.perspective_account_id when is_self is absent
        let by_meta = edit_log("lesta-26.12-124", "pvp", |_, _, end, labels| {
            labels["battle_meta"]["perspective_account_id"] = json!("1");
            labels["results"]["players"][0]["raw_exp"] = json!(2000.0);
            end["live"]["players"].as_array_mut().unwrap().retain(|p| p["account"] != 1);
        });
        let m = of(&by_meta).unwrap();
        assert_eq!((m.mvp[0].account, m.mvp[0].damage, m.mvp[0].ratio), (1, Some(60_000.0), None));

        // fail closed when recorder is unknown, ambiguous (duplicate/enemy is_self), non-self, negative damage, or exact without dealt
        let unknown = edit_log("lesta-26.12-124", "pvp", |_, _, _, labels| {
            labels["results"]["players"][1]["damage"] = json!(77_000);
        });
        assert_eq!((of(&unknown).unwrap().mvp[0].account, of(&unknown).unwrap().mvp[0].damage), (2, None));

        let dup_self = edit_log("lesta-26.12-124", "pvp", |head, _, end, labels| {
            head["battle"]["allies"]["players"][0]["is_self"] = json!(true);
            head["battle"]["allies"]["players"][1]["is_self"] = json!(true);
            labels["results"]["players"][0]["raw_exp"] = json!(2000.0);
            end["live"]["players"].as_array_mut().unwrap().retain(|p| p["account"] != 1);
        });
        assert_eq!((of(&dup_self).unwrap().mvp[0].account, of(&dup_self).unwrap().mvp[0].damage), (1, None));

        let neg_damage = edit_log("lesta-26.12-124", "pvp", |head, _, end, labels| {
            head["battle"]["allies"]["players"][0]["is_self"] = json!(true);
            labels["results"]["players"][0]["raw_exp"] = json!(2000.0);
            labels["results"]["players"][0]["damage"] = json!(-100);
            end["live"]["players"].as_array_mut().unwrap().retain(|p| p["account"] != 1);
        });
        assert_eq!((of(&neg_damage).unwrap().mvp[0].account, of(&neg_damage).unwrap().mvp[0].damage), (1, None));

        let exact_no_dealt = edit_log("lesta-26.12-124", "pvp", |_, _, end, _| {
            end["live"]["players"][1] = json!({ "account": 2, "exact": true, "ratio": 1.4 });
        });
        assert_eq!((of(&exact_no_dealt).unwrap().mvp[0].account, of(&exact_no_dealt).unwrap().mvp[0].damage), (2, None));
    }

    #[test]
    fn empty_draw_and_truncated_logs_are_handled_safely() {
        // 0-player non-draw battle: empty podium and mood is None (not falsely "draw")
        let empty = edit_log("lesta-26.12-124", "pvp", |head, _, end, labels| {
            head["battle"]["allies"]["players"] = json!([]);
            head["battle"]["enemies"]["players"] = json!([]);
            labels["results"]["players"] = json!([]);
            end["live"]["players"] = json!([]);
        });
        let a = of(&empty).unwrap();
        assert!(a.mvp.is_empty() && a.given.is_empty() && a.mood.is_none());

        // draw: winner_team = -1 -> allies MVP first, enemies second, both won = None, mood = "draw"
        let draw = edit_log("wg-15.11-550", "pvp", |_, _, _, labels| {
            labels["results"]["winner_team"] = json!(-1);
        });
        let d = of(&draw).unwrap();
        assert_eq!(d.mood, Some("draw"));
        assert_eq!(d.mvp.iter().map(|m| (m.account, m.ally, m.won)).collect::<Vec<_>>(), [(2, true, None), (3, false, None)]);

        // truncated / malformed logs
        assert_eq!(of(&[]), None);
        let full = log("lesta-26.12-124", "pvp");
        let first_nl = full.iter().position(|&b| b == b'\n').unwrap();
        assert_eq!(of(&full[..first_nl]), None);
        assert_eq!(of(&full[..full.len() - 10]), None);
        let missing_live_players = edit_log("lesta-26.12-124", "pvp", |_, _, end, _| {
            end["live"]["players"] = Value::Null;
        });
        assert_eq!(of(&missing_live_players), None);
    }

    /// RADAR_AWARDS="<folder of opened logs>" cargo test --workspace -- --ignored awards_of_logs --nocapture
    #[test]
    #[ignore = "reads logs opened by hand"]
    fn awards_of_logs() {
        let Ok(dir) = std::env::var("RADAR_AWARDS") else { return };
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            let a = of(&std::fs::read(f.path()).unwrap());
            println!("AWARDS {}", serde_json::json!({ "f": f.file_name().to_string_lossy(), "a": a }));
        }
    }

    #[test]
    fn postmatch_potential_control_matches_wg_1746177_and_1695600_and_isolates_missing_field() {
        // 1) Controlled WG settlement preserving recorder's 4 agro values => 1746177 & 1695600 on tank award.
        for expected in [1_746_177_i64, 1_695_600_i64] {
            let bytes = edit_log("wg-15.11-550", "pvp", |_, _, _, labels| {
                labels["interactions"] = json!([]);
                let ps = labels["results"]["players"].as_array_mut().unwrap();
                for p in ps {
                    for k in ["kills", "fires", "spotting", "damage", "cp_capture_points", "cp_dropped_points"] {
                        p[k] = json!(0);
                    }
                    p["planes_killed"] = json!([0, 0]);
                    p["shots_main"] = json!([0, 0, 0]);
                    p["hits_main"] = json!([0, 0, 0]);
                    p["life_sec"] = json!(600);
                    if p["account_id"] == 1 {
                        p["alive"] = json!(true);
                        p["received_damage"] = json!(10_000);
                        p["agro_art"] = json!(expected - 166_527);
                        p["agro_tpd"] = json!(141_573);
                        p["agro_air"] = json!(24_954);
                        p["agro_dbomb"] = json!(0);
                    } else {
                        p["received_damage"] = json!(10_000);
                        for k in ["agro_art", "agro_tpd", "agro_air", "agro_dbomb"] {
                            p[k] = json!(0);
                        }
                    }
                }
            });
            let a = of(&bytes).unwrap();
            let tank = a.given.iter().find(|g| g.kind == "tank").expect("tank award must be granted");
            assert_eq!((tank.account, tank.figures[0].round() as i64), (1, expected));
        }

        // 2) Missing 1 of 4 agro_* fields: blocks `tank` award without dropping MVP or independent awards (`spotter`, `fires`).
        let partial = edit_log("wg-15.11-550", "pvp", |_, _, _, labels| {
            let ps = labels["results"]["players"].as_array_mut().unwrap();
            for p in ps.iter_mut() {
                p["received_damage"] = json!(10_000);
                p["agro_art"] = json!(0);
                p["agro_tpd"] = json!(0);
                p["agro_air"] = json!(0);
                p["agro_dbomb"] = json!(0);
            }
            ps[0]["agro_art"] = json!(3_456_789);
            ps[0]["agro_dbomb"] = Value::Null;
            ps[2]["spotting"] = json!(180_000);
        });
        let a_partial = of(&partial).expect("missing potential on 1 field must NOT discard entire podium");
        assert!(!a_partial.mvp.is_empty());
        assert!(a_partial.given.iter().any(|g| g.kind == "spotter"));
        assert!(!a_partial.given.iter().any(|g| g.kind == "tank"), "partial potential must not win tank: {:?}", a_partial.given);

        // 3) Invalid agro value also blocks `tank` without dropping podium.
        let invalid = edit_log("wg-15.11-550", "pvp", |_, _, _, labels| {
            let ps = labels["results"]["players"].as_array_mut().unwrap();
            for p in ps.iter_mut() {
                p["received_damage"] = json!(10_000);
                p["agro_art"] = json!(0);
                p["agro_tpd"] = json!(0);
                p["agro_air"] = json!(0);
                p["agro_dbomb"] = json!(0);
            }
            ps[0]["agro_art"] = json!(-100);
        });
        let a_inv = of(&invalid).expect("invalid agro must not discard entire podium");
        assert!(!a_inv.given.iter().any(|g| g.kind == "tank"));

        // 4) Unsupported version (`wg-14.5-485`, `wg-15.12-550`) rejected.
        assert_eq!(of(&log("wg-14.5-485", "pvp")), None);
        assert_eq!(of(&log("wg-15.12-550", "pvp")), None);
    }
}
