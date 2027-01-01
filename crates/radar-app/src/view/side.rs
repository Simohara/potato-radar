//! The left column and the mini panel: their colour says how the battle stands.
use super::*;

/// The first two minutes of a running battle, for the mini panel's opening MM pill.
fn opening(m: &Model) -> Option<&Own> {
    m.frame.as_ref().filter(|_| m.past.is_none() && !m.ended && !live_p(m))?.own.as_ref()
}
/// The pre-battle chance, in this column and on 数据 (user, 2026-12-15: "开局预判"; 2026-12-16: "开局预判胜率"). The
/// history's column is headed 开局预判 still: its widths are set to that head.
pub(super) const FORECAST: &str = "开局预判胜率";
/// Said while a battle has a ship no table has (`radar_core::battle::stand_ins`).
pub(super) const STAND_IN: &str = "当前为未识别舰船，已用相似船数据进行替换";
/// What the big figure is called during the opening (< 2:00, non-clan, once `own` is known).
const OPENING: &str = "分房优劣";
/// What the big figure is called from 2:00 on (user, 2026-12-17: "2 加").
const LIVE: &str = "实时胜率";
/// The even-odds goal and what stands under its name, to go and once reached: a line made at the start for the whole
/// battle, so reaching it says nothing of the battle now (user, 2026-12-23: "有时候说五五开还差xx万，但是局势大劣").
/// To go it says no more than its name (user, 2026-12-24: "开局估的文案删掉").
const EVEN_GOAL: [(&str, &str); 2] = [("五五开至少打", ""), ("开局的五五开线", "已达标")];
/// A goal's name and what stands under it, to go and once `made`.
fn goal_name(goal: Goal, made: bool) -> (&'static str, &'static str) {
    match goal {
        Goal::Base(_) => ("等效伤害", if made { "已达标" } else { "" }),
        Goal::Even(_) => EVEN_GOAL[usize::from(made)],
        Goal::Sure(_) => (if made { "稳赢已达标" } else { "稳赢至少打" }, ""),
        Goal::Done => ("稳赢(75%)", ""),
    }
}
/// How much of a goal is done, 1 = all of it: 100% only once it is, and no four digits.
pub(super) fn done_pct(share: f64) -> String {
    if !share.is_finite() {
        return "–".into();
    }
    let whole = (share.max(0.0) * 100.0).round();
    match share {
        s if s < 1.0 => pct(Some(whole.min(99.0)), 0),
        _ if whole > 999.0 => "999%+".into(),
        _ => pct(Some(whole), 0),
    }
}
/// Progress bar fill in 0..=1; non-finite shares stay empty instead of passing NaN or full width to Direct2D.
fn done_bar(share: f64) -> f32 {
    if share.is_finite() { share.clamp(0.0, 1.0) as f32 } else { 0.0 }
}
/// WG偏心率 under the big figure, the whole battle long (user, 2026-12-17: "红绿灰中等的数字显示分房优劣", "分房+32
/// 分房优势"): a score of ±100 without a % sign, so that it is not read as a win chance.
pub(super) fn lean_score(without: f64) -> (String, Side) {
    let v = ((without - 0.5) * 200.0).round();
    let text = if v == 0.0 { "0".into() } else { format!("{}{}", if v < 0.0 { "−" } else { "+" }, v.abs()) };
    (text, verdict(Some(without)).1)
}
/// The mini panel's short label for WG偏心率: the 11-tier verdict words with ±80+ mapped to 天胡 / 天崩 so it stays
/// two chars and fits opening MM instead of 优势在我 / 大势已去.
pub(super) fn lean_word(without: f64) -> &'static str {
    match verdict(Some(without)).0 {
        "优势在我" => "天胡",
        "大势已去" => "天崩",
        w => w,
    }
}
/// The left column's 11-tier label for WG偏心率.
fn lean_label(without: f64) -> &'static str {
    match lean_word(without) {
        "胶着" => "分房胶着",
        "微优" => "微优分房",
        "小优" => "小优分房",
        "顺风" => "顺风分房",
        "大优" => "大优分房",
        "天胡" => "天胡分房",
        "微劣" => "微劣分房",
        "小劣" => "小劣分房",
        "逆风" => "逆风分房",
        "大劣" => "大劣分房",
        _ => "天崩分房",
    }
}
/// The big figure is the live chance: past 2:00, including the last frame of a live battle that just ended.
fn live_p(m: &Model) -> bool {
    m.past.is_none() && m.frame.as_ref().is_some_and(|f| f.sec.unwrap_or(0.0) >= 120.0)
}
/// A running clan battle before the live chance says anything: there is no forecast, the accounts are borrowed (user,
fn unforecast(m: &Model) -> bool {
    m.battle.as_ref().is_some_and(|b| b.mode == "clan") && m.past.is_none() && !live_p(m)
}
/// Opening phase where 分房优劣 takes the big figure and 开局预判胜率 moves underneath:
/// running non-clan battle before 2:00 once `own` is known.
fn opening_lean(m: &Model) -> Option<&Own> {
    opening(m).filter(|_| !unforecast(m))
}
/// The big figure: 分房优劣 during the opening (< 2:00, non-clan, once `own` is known), win chance otherwise.
fn figure(m: &Model) -> String {
    if unforecast(m) {
        return "–".into();
    }
    if let Some(o) = opening_lean(m) {
        return lean_score(o.without).0;
    }
    pct(display_chance_now(m).map(|p| p * 100.0), 0)
}
fn result_title(m: &Model) -> (&'static str, Side) {
    m.review.as_ref().and_then(|r| r.result).map_or(("已结束", Side::Even), outcome)
}
/// How the battle stands, in words: by the big figure.
fn now(m: &Model) -> (&'static str, Side) {
    match &m.battle {
        None => ("等待对局", Side::Even),
        Some(b) if b.allies_only() => ("我方", Side::Even),
        // won or lost, once the results are in
        _ if m.ended => result_title(m),
        _ if unforecast(m) => ("不预判", Side::Even),
        _ => match opening_lean(m) {
            Some(o) => (lean_word(o.without), lean_score(o.without).1),
            None => verdict(display_chance_now(m)),
        },
    }
}
/// The chance on screen, for the headline, its words and the damage goal: the joint model's from its first live
pub(super) fn display_chance_now(m: &Model) -> Option<f64> {
    m.joint_p().or_else(|| if live_p(m) { None } else { m.opening_p().or_else(|| m.forecast()) }).or_else(|| m.p())
}
/// Which tip explains `display_chance_now`.
fn chance_tip(m: &Model) -> &'static str {
    if live_p(m) || m.joint_p().is_some() { "chance" } else { "forecast" }
}
/// Damage goal aligned with `display_chance_now`, carrying prior live-curve hysteresis so threshold jitter does not flicker.
fn goal_now(m: &Model, o: &Own) -> Option<Goal> {
    let (now, base) = (display_chance_now(m), usual_damage(m, o));
    if !live_p(m) {
        return o.goal(base, now);
    }
    // the curve on screen, as `now` is of the number on screen
    let curve = m.display_curve();
    let at_two = if m.joint_p().is_some() { curve.iter().rev().find(|c| c.0 < 120.0).map(|c| c.1) } else { m.forecast() };
    o.goal_with_history(base, at_two.into_iter().chain(curve.iter().filter(|c| c.0 >= 120.0).map(|c| c.1)), now)
}
/// The user and his division mates; None where the frame does not say who they are.
fn group<'a>(m: &Model, b: &'a Battle, o: &Own) -> Option<(&'a Player, Vec<&'a Player>)> {
    let mates = mates(m, b);
    (o.division != mates.is_empty()).then_some((b.allies.players.iter().find(|p| p.is_self)?, mates))
}
/// What their ships deal in an average battle, together; None where one of them has no expected damage.
fn usual_damage(m: &Model, o: &Own) -> Option<f64> {
    let b = m.battle.as_ref()?;
    let (me, mates) = group(m, b, o)?;
    std::iter::once(me).chain(mates).map(|p| b.usual_damage(&p.ship.id)).sum()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GoalSource {
    Live,
    Settled,
    LiveEstimate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GoalProgress {
    pub direct: f64,
    pub credit: f64,
    pub source: GoalSource,
}

impl GoalProgress {
    pub(super) fn total(self) -> f64 {
        self.direct + self.credit
    }
}

/// Unified source of goal progress for desktop left column, compact top bar, mini window, and hover tip.
/// Never mixes settled direct damage with stale live `Own.credit`: when settled without a reliable
/// `settled_credit`, falls back to the last complete live snapshot (`live_did` + `o.credit`) and marks
/// `GoalSource::LiveEstimate`. Personal and division modes both count own `settled_credit` at most once.
pub(super) fn goal_progress(m: &Model, o: &Own) -> GoalProgress {
    let direct_from = |players: &[PlayerNow], live_est_only: bool| -> Option<f64> {
        let (me, mates) = group(m, m.battle.as_ref()?, o)?;
        let find_row = |p: &Player| {
            let acc = p.account_id.as_deref()?.parse::<i64>().ok()?;
            players.iter().find(|d| d.account == acc)
        };
        let me_dealt = find_row(me)?.dealt();
        let mates_dealt: f64 = mates
            .into_iter()
            .map(|p| {
                find_row(p).map_or(0.0, |d| {
                    if live_est_only {
                        if d.exact {
                            d.dealt()
                        } else {
                            let acc = p.account_id.as_deref().and_then(|a| a.parse::<i64>().ok()).unwrap_or(0);
                            m.live_damage_est(acc).unwrap_or(0.0).max(d.dealt())
                        }
                    } else {
                        match m.dealt(p, d) {
                            Dealt::Exact(v) | Dealt::Live(v) | Dealt::After(v) | Dealt::Floor(v) => v,
                            Dealt::Unknown => 0.0,
                        }
                    }
                })
            })
            .sum();
        Some(me_dealt + mates_dealt)
    };
    if m.settled {
        if let Some(credit) = m.settled_credit
            && let Some(direct) = direct_from(&m.did, false)
        {
            return GoalProgress { direct, credit, source: GoalSource::Settled };
        }
        let direct = direct_from(&m.live_did, true).unwrap_or(o.dealt);
        return GoalProgress { direct, credit: o.credit, source: GoalSource::LiveEstimate };
    }
    let direct = direct_from(&m.did, false).unwrap_or(o.dealt);
    GoalProgress { direct, credit: o.credit, source: GoalSource::Live }
}

/// What counts towards the goal (user, 2026-12-24: "改成准确伤害"): the user's own damage as the server reports it, his
/// division's as the roster shows it, and the spotting and potential damage worth as much. `Own::done` counts only the
/// hits in sight; it stands in where the players or the division are not known.
#[cfg(test)]
pub(super) fn goal_done(m: &Model, o: &Own) -> f64 {
    goal_progress(m, o).total()
}
/// 我的胜率贡献 / 车队胜率贡献 (纸面分量, 全队要我扛 and 我得C before, a share of `with`): how many points of the pre-battle chance
/// the user or the division adds over average players in the same ships, by the general model; below 0 they pull the
/// team down. Points like the roster's 分量: the share ran away in a lost room (10% to 16% read 38%).
fn paper(o: &Own) -> String {
    let v = (o.with - o.without) * 100.0;
    format!("{}{:.1}", if v < 0.0 { "−" } else { "+" }, v.abs())
}
/// Tenths of a point, as the tips below add them up: +8.1 and 38.4%.
fn points(t: i64) -> String {
    format!("{}{}.{}", if t < 0 { "−" } else { "+" }, t.abs() / 10, t.abs() % 10)
}
fn share(t: i64) -> String {
    if t % 10 == 0 { format!("{}%", t / 10) } else { format!("{:.1}%", t as f64 / 10.0) }
}
/// A chance as the big figure rounds it.
fn whole(p: f64) -> i64 {
    format!("{:.0}", p * 100.0).parse().unwrap_or(0)
}
/// `p` in tenths of a point, on the side of .5 where it still rounds to the figure on show.
fn tenths(p: f64) -> i64 {
    let t = (p * 1000.0).round() as i64;
    [t, t - 1, t + 1].into_iter().find(|t| (*t as f64 / 10.0).round() as i64 == whole(p)).unwrap_or(t)
}
/// `paper` in tenths.
fn paper_tenths(o: &Own) -> i64 {
    (format!("{:.1}", (o.with - o.without) * 100.0).parse::<f64>().unwrap_or(0.0) * 10.0).round() as i64
}

/// How the figure under the pointer came out in this battle (user, 2026-12-22: "对胜率/分房优劣这些文案做成实时的如何算出来的").
/// What is on screen (the figure, `paper`) stands as it is; rounding goes into the first number. None: nothing to say.
fn why(m: &Model, key: &str) -> Option<recent::Tip> {
    let b = m.battle.as_ref()?;
    let live_own = m.frame.as_ref().and_then(|f| f.own.clone());
    let mut pairs: Vec<(&str, String)> = Vec::new();
    let mut note = None;
    let title = match key {
        "without" => {
            let o = live_own?;
            // twice a tenth is even, so the difference never sits on .5: it rounds to `lean_score`'s
            let ours = (o.without * 1000.0).round() as i64;
            let lead = 2 * ours - 1000;
            pairs.extend([("我方", share(ours)), ("敌方", share(1000 - ours))]);
            if lead % 10 != 0 {
                pairs.extend([("相差", points(lead)), ("取整", lean_score(o.without).0)]);
            } else {
                pairs.push(("相差", lean_score(o.without).0));
            }
            note = live_p(m).then_some("开局算的，打起来不变");
            if o.division { "把你们换成同船的普通车队算胜率" } else { "把你换成同船路人算胜率" }.to_string()
        }
        "forecast" | "chance_past" => {
            let p = display_chance_now(m)?;
            let past = m.past.is_some();
            // a battle from the history has them in its line in /recent
            let own = live_own.or_else(|| {
                let l = m.brief.as_ref().filter(|_| past)?;
                Some(Own { with: l.with?, without: l.wo?, target: 0.0, dealt: 0.0, division: l.div > 1, even: None, sure: None, credit: 0.0 })
            });
            // Refresh31_s's number is no sum of these
            if let Some(o) = own.as_ref().filter(|_| m.opening_p().is_none()) {
                let yours = paper_tenths(o);
                let total = tenths(p);
                let rest = ((p - o.with) * 1000.0).round() as i64;
                let (without, with) = if o.division { ("不算车队", "加上车队") } else { ("不算你", "加上你") };
                pairs.extend([(without, share(total - rest - yours)), (with, paper(o))]);
                if rest != 0 {
                    // the server moves a running battle's chance for hidden players too; a finished one's two numbers
                    // are of its first and its last frame before 2:00, and stats come in between
                    let hidden = b.everyone().any(|p| p.status == "hidden");
                    pairs.push((if past { "其他修正" } else if hidden { "个人和隐藏战绩修正" } else { "个人修正" }, points(rest)));
                }
                pairs.push(("合计", share(total)));
            } else {
                pairs.extend([("我方", format!("{}%", whole(p))), ("敌方", format!("{}%", 100 - whole(p)))]);
                note = m.opening_p().map(|_| "分房和胜率贡献按开局阵容基准算");
            }
            match (past, own.is_some() || m.opening_p().is_some()) {
                (true, _) => format!("开局预判 {}%，不是赛果", whole(p)),
                (_, true) => format!("开局预判 {}%", whole(p)),
                _ => "按两边的船和战绩估的".into(),
            }
        }
        "chance" => {
            let now = whole(display_chance_now(m)?);
            let f = m.frame.as_ref()?;
            // the ships afloat are those with a weight; one never spotted counts as unhurt, as the model has it
            let side = |ally: bool| {
                let hp: Vec<f64> = f.ship_weights.iter().filter(|w| w.ally == ally).map(|w| w.hp).collect();
                (hp.len(), if hp.is_empty() { 0.0 } else { hp.iter().sum::<f64>() / hp.len() as f64 })
            };
            if !f.ship_weights.is_empty() {
                let ((ours, our_hp), (theirs, their_hp)) = (side(true), side(false));
                pairs.extend([("剩船", format!("{ours} : {theirs}")), ("平均血量", format!("{}% : {}%", whole(our_hp), whole(their_hp)))]);
            }
            let my = f.my_team.unwrap_or(0);
            let score = |team: usize| f.score.get(team).copied().flatten();
            if let (Some(ours), Some(theirs)) = (score(my), score(1 - my.min(1))) {
                pairs.push(("点数", format!("{ours:.0} : {theirs:.0}")));
            }
            if !f.zone_weights.is_empty() {
                let held = |who: &str| f.zone_weights.iter().filter(|z| z.owner == who).count();
                pairs.push(("占点", format!("{} : {}", held("ally"), held("enemy"))));
            }
            note = (!pairs.is_empty()).then_some("左我方右敌方，胜率主要看这几样");
            match m.opening_p().or_else(|| m.forecast()).map(whole) {
                _ if m.ended => format!("打完了，最后算到 {}%", now),
                _ if b.mode == "clan" => format!("军团战不看战绩，现在 {}%", now),
                Some(was) if was == now => format!("开局预判 {}%，现在一样", was),
                Some(was) => format!("开局预判 {}%，现在 {}%（{}）", was, now, format_args!("{}{}", if now < was { "−" } else { "+" }, (now - was).abs())),
                None => format!("现在 {}%", now),
            }
        }
        "carry" => {
            let o = live_own?;
            let without = (o.without * 1000.0).round() as i64;
            pairs.extend([(if o.division { "换成普通车队" } else { "换成同船路人" }, share(without)), (if o.division { "车队来开" } else { "你来开" }, share(without + paper_tenths(&o))), ("相差", paper(&o))]);
            // a log from before 2026-12-16: the line is what the difference takes, and how much of it is done
            if o.even.is_none() && o.target.is_finite() && o.target > 0.0 {
                pairs.push(("补上要打", wan(Some(o.target))));
                if live_p(m) {
                    pairs.extend([("已打", wan(o.dealt.is_finite().then(|| o.dealt.max(0.0)))), ("完成", done_pct(o.dealt / o.target))]);
                }
            } else {
                note = Some("只看战绩，不看这局打得怎样");
            }
            if o.division { "胜率贡献：按战绩算，车队给胜率加几个点" } else { "胜率贡献：按战绩算，你给胜率加几个点" }.to_string()
        }
        "goal" => {
            let o = live_own?;
            let goal = goal_now(m, &o)?;
            let fought = m.frame.as_ref().is_some_and(|f| f.sec.unwrap_or(0.0) >= 120.0);
            let prog = goal_progress(m, &o);
            let total = prog.total();
            let line = match goal {
                Goal::Base(l) | Goal::Even(l) | Goal::Sure(l) => l,
                Goal::Done => return None,
            };
            pairs.push(("目标", wan(Some(line))));
            if fought {
                let share = total / line;
                pairs.extend([
                    ("直接伤害", wan(prog.direct.is_finite().then(|| prog.direct.max(0.0)))),
                    ("侦察/潜伤折算", wan(prog.credit.is_finite().then(|| prog.credit.max(0.0)))),
                    ("合计", wan(total.is_finite().then(|| total.max(0.0)))),
                    ("完成", done_pct(share)),
                ]);
                if share.is_finite() && share < 1.0 {
                    let need = (line - total.max(0.0)).max(0.0);
                    pairs.push(("还差", wan(need.is_finite().then_some(need))));
                }
            }
            note = Some(match prog.source {
                GoalSource::Settled => "已按最终结算直接伤害与重算折算更新",
                GoalSource::LiveEstimate => "结算未能重算最终折算，保留最后一次完整实况估算",
                GoalSource::Live => "2:00 起计直接伤害与侦察/潜伤折算，目标按开局整局估算",
            });
            if o.division { "车队目标伤害" } else { "个人目标伤害" }.to_string()
        }
        _ => return None,
    };
    Some(recent::Tip { title, pairs: pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect(), note })
}
/// The tip of `key` over `r`: how the figure came out, else the fixed words of `TIPS`.
fn explain(pen: &mut Pen, r: Rect, m: &Model, key: &'static str) {
    match why(m, key) {
        Some(tip) => pen.say(r, key, Words::Table(tip, false), false, 0.0),
        None => pen.tip(r, key),
    }
}
fn outcome(o: Outcome) -> (&'static str, Side) {
    match o {
        Outcome::Win => ("胜", Side::Ally),
        Outcome::Loss => ("负", Side::Enemy),
        Outcome::Draw => ("平", Side::Even),
    }
}
fn ground(side: Side) -> Color {
    match side {
        Side::Ally => US,
        Side::Enemy => THEM,
        Side::Even => EVEN,
    }
}

/// The mini panel's ground and the bands on it: a dark pane the game shows through, each line on a band of its own
/// so it reads over a bright sky as well (user, 2026-12-16: picked A3 of the prototype, "底色60% 色带50%").
const PANE: Color = Color::hex(0x14171b, 1.0);
/// WG偏心率's score in the left column, by its side: light enough to read on the dark pill over any ground.
fn pill(side: Side) -> Color {
    match side {
        Side::Ally => Color::hex(0x7fe3ab, 1.0),
        Side::Enemy => Color::hex(0xff9a92, 1.0),
        Side::Even => Color::hex(0xd3d9e0, 1.0),
    }
}
/// The alert's words, red on the dark band (user, 2026-12-16: "需要重点关注的加个红色字体").
pub(super) const ALERT: Color = Color::hex(0xff7a70, 1.0);
/// 沉没风险's words, amber beside the alert's red.
const SINKING: Color = Color::hex(0xffc46b, 1.0);
fn slipping_side(m: &Model, grade: &Volatility, stale: bool) -> Option<bool> {
    let f = m.important()?;
    if stale || !(1..=3).contains(&grade.level) || grade.second % 5 != 0 || grade.second / 5 != f.second / 5 {
        return None;
    }
    f.slipped
}

fn slipped(m: &Model, grade: &Volatility, stale: bool) -> Option<String> {
    Some(crate::lang::t(if slipping_side(m, grade, stale)? { "我方回落" } else { "敌方回落" }).into_owned())
}

fn race_times([us, them]: [u16; 2]) -> String {
    use crate::lang::fmt;
    match (us, them) {
        (0, s) => fmt("敌约{}秒", &[&s.to_string()]),
        (s, 0) => fmt("我约{}秒", &[&s.to_string()]),
        (a, b) => fmt("我约{}秒 · 敌约{}秒", &[&a.to_string(), &b.to_string()]),
    }
}

pub(super) fn race_text(eta @ [us, them]: [u16; 2]) -> String {
    let ahead = us > 0 && (them == 0 || us < them);
    let advice = if ahead { "我方抢家快一步，别让人断了！" } else { "敌方抢家快一步，快给他断个占！" };
    format!("{} · {}", race_times(eta), crate::lang::t(advice))
}

fn mini_race([us, them]: [u16; 2]) -> String {
    use crate::lang::fmt;
    let gap = us.abs_diff(them).to_string();
    let word = match (us, them) {
        (0, _) => "家要没了！{}秒",
        (_, 0) => "偷家还剩{}秒",
        (a, b) if a < b => "偷家快了{}秒",
        _ => "偷家慢了{}秒",
    };
    fmt(word, &[&gap])
}

struct MiniPill {
    grade: String,
    note: Option<String>,
    width: f32,
    below: bool,
}

fn volatility_pill(pen: &Pen, m: &Model, s: &Volatility, stale: bool, room: f32, full: f32) -> Option<MiniPill> {
    use crate::lang::t;
    let wide = |text: &str| pen.wide(text, (11.5, 700, WHITE));
    if let Some(ours) = slipping_side(m, s, stale) {
        let note = t(if ours { "别浪了" } else { "对面在犯病机会来了" });
        let compact = match s.level { 1 => "易变·中", 2 => "易变·高", _ => "易变·很高" };
        for (below, available) in [(false, room), (true, full)] {
            for grade in [s.said(), s.short(), compact] {
                let grade = t(grade);
                let width = wide(&grade) + wide(&note) + 18.;
                if width <= available {
                    return Some(MiniPill { grade: grade.into_owned(), note: Some(note.into_owned()), width, below });
                }
            }
        }
    }
    [s.said(), s.short()].into_iter().find_map(|grade| {
        let grade = t(grade);
        let width = wide(&grade) + 12.;
        (width <= room).then(|| MiniPill { grade: grade.into_owned(), note: None, width, below: false })
    })
}

/// Height of the head band; those under it are `Band::height`.
const HEAD_H: f32 = 44.0;
/// How long a new alert's band pulses, and how long each of its three pulses lasts.
pub const ALERT_PULSE: (f32, f32) = (1.5, 0.5);

/// How long into the battle the mini window's open padlock asks to be shut: red and hopping (user, 2026-12-31:
/// "战斗开始后,要是小窗没锁,那个锁就变成红色并且跳动", "持续一分钟").
pub const LOCK_ASKS: f32 = 60.0;
/// It hops twice, each so high and so long, once in so many seconds; at its highest it is still on its tile.
const LOCK_HOPS: [(f32, f32); 2] = [(4.0, 0.34), (2.0, 0.24)];
const LOCK_EVERY: f32 = 1.5;
/// The padlock and the tile under it while it asks: the head band can be red itself.
const LOCK_RED: Color = Color::hex(0xd92d27, 1.0);
const LOCK_TILE: Color = Color::hex(0xfff6f5, 1.0);
const LOCK_TILE_LIT: Color = Color::hex(0xffd6d3, 1.0);

/// The open padlock asks to be shut: from the end of the countdown, for the battle's first minute.
pub fn lock_asks(m: &Model, locked: bool) -> bool {
    let sec = m.frame.as_ref().and_then(|f| f.sec);
    !locked && !m.ended && m.past.is_none() && sec.is_some_and(|s| (0.0..f64::from(LOCK_ASKS)).contains(&s))
}
/// How high the padlock is, `t` seconds after it began to ask.
fn lock_hop(t: f32) -> f32 {
    let mut t = t % LOCK_EVERY;
    for (high, long) in LOCK_HOPS {
        if t < long {
            return 4.0 * high * (t / long) * (1.0 - t / long);
        }
        t -= long;
    }
    0.0
}
/// Milliseconds till its next picture: every frame while it hops, then none till the next hop.
pub fn lock_wait(t: f32) -> u32 {
    let t = t % LOCK_EVERY;
    if t < LOCK_HOPS.iter().map(|h| h.1).sum() { 16 } else { (((LOCK_EVERY - t) * 1000.0).ceil() as u32).max(16) }
}

/// What the mini panel's alert row or its 沉没风险 row says: whose ship, what of it, and of which kind, for the pulse of a new one.
pub struct Pressing<'a> {
    pub player: &'a Player,
    pub account: i64,
    pub ally: bool,
    pub kind: &'a str,
    pub said: String,
}
/// The mini panel's alert: the first whose player and kind are known.
pub fn pressing(m: &Model) -> Option<Pressing<'_>> {
    let (b, f) = (m.battle.as_ref()?, m.frame.as_ref()?);
    f.alerts.iter().filter(|a| a.ally || !b.allies_only()).find_map(|a| {
        let (player, (why, figure)) = (b.player(a.account)?, f.says(a)?);
        let (why, figure) = (crate::lang::t(why), crate::lang::t(&figure));
        // the English figure names the fires itself (user, 2026-12-24: "改成 3 fires")
        let said = if a.kind == "fire" && crate::lang::now() == crate::lang::Lang::En { figure.into_owned() } else { format!("{why} {figure}") };
        Some(Pressing { player, account: a.account, ally: a.ally, kind: &a.kind, said })
    })
}
/// From this chance on the mini panel names a ship of 沉没风险; the page lists them above 50% (user, 2026-12-24: "概率65%+再报").
const SINK_MINI: f64 = 0.65;
/// The one ship on the mini panel's 沉没风险 row: ours likeliest to sink, theirs only while none of ours is as likely as
/// that (user, 2026-12-24: "优先显示友方", "没有符合条件友方就报敌人").
pub fn sinker(m: &Model) -> Option<Pressing<'_>> {
    let (b, rows) = (m.battle.as_ref()?, m.sinking()?);
    let rows = m.dual_sink().map_or(rows, |d| d.mini.as_slice());
    let worst = |side: u8| {
        let likely = rows.iter().filter(|r| r.side == side && r.probability >= SINK_MINI);
        likely.filter_map(|r| Some((r, b.player(r.account)?))).max_by(|x, y| x.0.probability.total_cmp(&y.0.probability))
    };
    // user, 2026-12-22: "后面写56%沉"
    worst(0).or_else(|| if b.allies_only() { None } else { worst(1) }).map(|(r, player)| Pressing { player, account: r.account, ally: r.side == 0, kind: "sink", said: crate::lang::fmt("{}%沉", &[r.odds(m).trim_end_matches('%')]) })
}

/// The user's division mates, in the order of the roster; none when he plays alone.
fn mates<'a>(m: &Model, b: &'a Battle) -> Vec<&'a Player> {
    let id = |p: &Player| p.account_id.as_ref().and_then(|a| a.parse::<i64>().ok());
    let Some(me) = b.allies.players.iter().find(|p| p.is_self).and_then(id) else { return Vec::new() };
    let Some(d) = m.frame.as_ref().and_then(|f| f.divisions.iter().find(|d| d.ally && d.accounts.contains(&me))) else { return Vec::new() };
    b.allies.players.iter().filter(|p| id(p).is_some_and(|a| a != me && d.accounts.contains(&a))).collect()
}

/// 局势易变 in `r`: its grade in words, its percentage on the right edge with room kept for the widest, so that nothing
/// moves as it counts. `hug`: only as wide as they need, at the right end. White: it takes no side, and says neither up
/// nor down. High, it blinks yellow (`lit`: the half second it is on). Out of date, it fades. No room: nothing.
fn volatile(pen: &mut Pen, m: &Model, r: Rect, size: f32, big: f32, hug: bool, lit: bool) {
    let Some((v, stale)) = m.volatility() else { return };
    let ink = shaky_ink(&v, stale, lit);
    let bold = if v.high() { 600 } else { 400 };
    let rest = S2 + S3 + S2 + pen.wide("100%", (big, 600, ink));
    let words = [(v.said(), size), (v.said(), MICRO), (v.short(), size), (v.short(), MICRO)];
    let mut fits = words.into_iter().map(|(w, size)| (w, size, pen.width(w, (size, bold, ink)))).filter(|w| w.2 + rest <= r.w);
    let Some(widest) = fits.next() else { return };
    // whose lead it is about to loosen, after the grade
    let note = slipped(m, &v, stale).map(|s| { let w = pen.wide(&s, (MICRO, bold, ink)) + S2; (s, w) });
    let (word, size, long) = note.as_ref().and_then(|(_, w)| std::iter::once(widest).chain(fits).find(|f| f.2 + rest + w <= r.w)).unwrap_or(widest);
    let note = note.filter(|(_, w)| long + rest + w <= r.w);
    let full = long + rest + note.as_ref().map_or(0.0, |n| n.1);
    let r = if hug { Rect::new(r.right() - full, r.y, full, r.h) } else { r };
    pen.fill(r.x, r.y, r.w, r.h, 6.0, shaky_ground(&v, stale, lit));
    let line = r.y + base(r.h, big);
    pen.text(word, r.x + S2, line, Align::Left, (size, bold, ink));
    if let Some((text, _)) = note {
        pen.put(&text, r.x + 2.0 * S2 + long, line, Align::Left, (MICRO, bold, ink));
    }
    pen.put(&pct(Some(v.probability * 100.0), 0), r.right() - S2, line, Align::Right, (big, 600, ink));
    pen.tip(r, "volatile");
}
/// The words of 局势易变 and the ground under them: dark on yellow and yellow on dark by turns while it is high.
fn shaky_ink(v: &Volatility, stale: bool, lit: bool) -> Color {
    match (stale, v.high()) {
        (true, _) => Color { a: 0.4, ..WHITE },
        (_, true) => if lit { INK } else { GOLD },
        _ => Color { a: if v.level == 0 { 0.72 } else { 0.85 }, ..WHITE },
    }
}
fn shaky_ground(v: &Volatility, stale: bool, lit: bool) -> Color {
    if !stale && v.high() && lit { GOLD } else { Color { a: 0.40, ..PANE } }
}
/// 倒计时预览 on a small pill that ends at `right`, `room` wide at most; the narrow window's.
fn countdown(pen: &mut Pen, p: f64, right: f32, y: f32, room: f32) {
    let (text, ink) = (crate::lang::fmt("倒计时预览 {}", &[&pct(Some(p * 100.0), 0)]), (MICRO, 600, pill(Side::Even)));
    let w = pen.wide(&text, ink) + 12.0;
    if w > room {
        return;
    }
    let r = Rect::new(right - w, y, w, 20.0);
    pen.fill(r.x, r.y, r.w, r.h, 4.0, Color { a: 0.36, ..PANE });
    pen.put(&text, right - 6.0, r.y + base(r.h, MICRO), Align::Right, ink);
    pen.tip(r, "preview");
}

/// The crosshair before a target's name, 15 across about (`cx`, `cy`).
fn aim(pen: &mut Pen, cx: f32, cy: f32) {
    pen.item(Kind::Border { rect: Rect::new(cx - 4.7, cy - 4.7, 9.4, 9.4), radius: 4.7, color: WHITE, width: 1.7 });
    for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
        pen.item(Kind::Line { points: vec![(cx + dx * 7.5, cy + dy * 7.5), (cx + dx * 3.8, cy + dy * 3.8)], width: 1.7, color: WHITE, dash: None });
    }
    pen.next();
}

/// 小窗's 不透明度, one value on two curves (user, 2026-12-23: "前后层透明度曲线不一样，优先降低背景的，前景的最低值有限度
/// 而且降得慢"): the back goes as t^`BACK_POWER`, down to nothing, and the front gives up `FRONT_DROP` at the most.
/// The layout page's preview has the same two (layout.html `LAYERS`); a test holds them together.
pub(super) const BACK_POWER: f32 = 1.5;
pub(super) const FRONT_DROP: f32 = 0.35;
/// What the back and the front are multiplied by at 0–100.
pub(super) fn layers(opacity: u8) -> (f32, f32) {
    let t = f32::from(opacity.min(100)) / 100.0;
    (t.powf(BACK_POWER), 1.0 - FRONT_DROP * (1.0 - t).powi(2))
}
/// How dark each copy of the outline is at 0 (user, 2026-12-23: "加描边"): the ground the light letters keep over a white cloud.
pub(super) const OUTLINE: f32 = 0.8;
/// The same at 0–100: as much of it as the back has lost, so none at 100.
pub(super) fn outline(opacity: u8) -> f32 {
    OUTLINE * (1.0 - layers(opacity).0)
}
const AROUND: [(f32, f32); 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
/// The front with dark copies round all that stands on a faded ground, directly under it: the kit has no outline. What
/// lies wholly on a block, a picture or a fill of the front itself (the gold, the dealt part) keeps that as its ground;
/// one in its own colour, the flash under the alert, is none. A drawing in several pieces is outlined as one.
fn outlined(front: &[Item<Style>], measure: &dyn TextMeasure, dark: f32) -> Vec<Item<Style>> {
    let is_text = |i: &Item<Style>| matches!(i.kind, Kind::Text { .. });
    let opaque = |c: Color| Color { a: 1.0, ..c };
    let (mut out, mut own) = (Vec::new(), Vec::new());
    for run in front.chunk_by(|a, b| !is_text(a) && !is_text(b)) {
        for item in run {
            let (at, ink) = match &item.kind {
                Kind::Text { text, x, y, align, size, weight, color, .. } => {
                    let w = measure.width(text, Style::face(Font::of(*size)), *size, *weight);
                    let left = match align {
                        Align::Left => *x,
                        Align::Center => x - w / 2.0,
                        Align::Right => x - w,
                    };
                    (Rect::new(left, *y, w, 0.0), *color)
                }
                // white is drawn with (the padlock's body), any other fill is stood on
                Kind::Fill { rect, color, .. } if *color != WHITE => {
                    own.push((*rect, *color));
                    continue;
                }
                Kind::Image { rect, .. } => {
                    own.push((*rect, PANE));
                    continue;
                }
                Kind::Fill { rect, color, .. } | Kind::Border { rect, color, .. } | Kind::Icon { rect, color, .. } => (*rect, *color),
                Kind::Line { points, color, .. } => (Rect::new(points[0].0, points[0].1, 0.0, 0.0), *color),
                _ => continue,
            };
            if own.iter().any(|(r, c)| opaque(*c) != opaque(ink) && at.x >= r.x && at.right() <= r.right() && at.y >= r.y && at.bottom() <= r.bottom()) {
                continue;
            }
            for (dx, dy) in AROUND {
                let mut copy = [item.clone()];
                shade(&mut copy, 1.0, dx, dy);
                if let Kind::Text { color, .. } | Kind::Fill { color, .. } | Kind::Border { color, .. } | Kind::Icon { color, .. } | Kind::Line { color, .. } = &mut copy[0].kind {
                    *color = Color { a: dark * ink.a, ..PANE };
                }
                out.extend(copy);
            }
        }
        out.extend_from_slice(run);
    }
    out
}
/// Fades a finished panel: the grounds, whose places in the scene are in `back`, each by itself; everything else is
/// the front, one group over them, so a text keeps its contrast to the block it stands on. 100 changes nothing.
fn fade(pen: &mut Pen, back: &[usize], opacity: u8) {
    if opacity >= 100 {
        return;
    }
    let (behind, before) = layers(opacity);
    let mut front = Vec::new();
    for (k, mut item) in std::mem::take(&mut pen.items).into_iter().enumerate() {
        if !back.contains(&k) {
            front.push(item);
            continue;
        }
        if let Kind::Fill { color, .. } = &mut item.kind {
            color.a *= behind;
        }
        pen.items.push(item);
    }
    let front = outlined(&front, pen.measure, outline(opacity));
    pen.with_group(0.0, 0.0, 1.0, (0.0, 0.0), before, |pen| pen.items.extend(front));
}

struct MiniTarget {
    name: String,
    figure: String,
    label: &'static str,
    lines: Vec<String>,
}

impl MiniTarget {
    fn new(name: &str, figure: String, label: &'static str) -> Self {
        Self { name: name.into(), figure, label, lines: Vec::new() }
    }

    fn height(&self) -> f32 { 31.0 + 18.0 * self.lines.len() as f32 }
}

/// Respect the two configured target slots, including a disabled or reordered slot.
fn mini_rows(m: &Model, v: &View, pen: &Pen, room: f32) -> (Vec<(Band, Option<MiniTarget>)>, Option<String>) {
    let selected: Vec<_> = v.prefs.mini.iter().flatten().copied().collect();
    let target = |b: &Band| matches!(b, Band::Target1 | Band::Target2);
    let mut rows = Vec::new();
    if !selected.iter().any(target) {
        return (selected.into_iter().map(|b| (b, None)).collect(), None);
    }
    let mut summary = None;
    let mut primary = [None, None];
    let mut collapse = false;
    if let Some(b) = m.battle.as_ref().filter(|_| !m.ended && m.past.is_none()) {
        if let Some(f) = m.weighed() {
            for (slot, w) in primary.iter_mut().zip(m.priority(f, false)) {
                *slot = Some(MiniTarget::new(b.player(w.account).map_or("?", |p| p.ship_name(v.prefs.zh)), pp(w.dp, 1), ""));
            }
        } else if let Some(opening) = opening::Opening::current(m, b) {
            collapse = m.random();
            let enabled = [Band::Target1, Band::Target2].map(|slot| selected.contains(&slot));
            summary = match opening.additional_watch(enabled) {
                (0, _) => None,
                (n, 0) => Some(format!("另有留意 {} 人", n)),
                (n, k) => Some(format!("另有留意 {} 人（疑似转生 {} 人）", n, k)),
            };
            let make = |p: &Player, label| {
                let mut t = MiniTarget::new(p.ship_name(v.prefs.zh), opening.figure(p, true), label);
                if m.random() && pen.width(&t.figure, (18., 700, WHITE)) + pen.width(&t.name, (18., 700, WHITE))
                    + pen.width(label, (13., 600, WHITE)) + 16. > room
                {
                    t.lines = wrap(&crate::lang::t(&t.figure), room, &|l| pen.wide(l, (14., 600, WHITE)));
                }
                t
            };
            let (hard, watch) = opening.visible(primary.len());
            let targets = hard.iter().map(|p| make(p, if m.random() { "硬茬" } else { "" }))
                .chain(watch.iter().map(|p| make(p, "留意")));
            for (slot, target) in primary.iter_mut().zip(targets) {
                *slot = Some(target);
            }
        } else if !b.imported {
            let first = usize::from(!selected.contains(&Band::Target1));
            primary[first] = Some(MiniTarget::new("查水表中", String::new(), ""));
        }
    }
    for b in selected {
        if target(&b) {
            let t = primary[usize::from(b == Band::Target2)].take();
            if t.is_some() || !collapse { rows.push((b, t)); }
        } else {
            rows.push((b, None));
        }
    }
    (rows, summary)
}

/// The mini panel, for the small always-on-top window: our win chance, two enemy ships, what even odds still take and
/// the most pressing alert. Only the head band takes the battle's colour; the targets are framed and aimed at, the
/// alert is red and pulses when it comes (user, 2026-12-16: "实时胜率的染色只染胜率和评价", "突发情况些微闪烁一下",
/// "主要进攻目标感觉还能更明显些", picked A3).
pub fn mini(m: &Model, v: &View, measure: &dyn TextMeasure) -> Page {
    crate::battle::streamer(m, v.prefs.streamer);
    let allies = m.battle.as_ref().filter(|b| b.allies_only());
    let mut filtered;
    let v = if allies.is_some() {
        filtered = *v;
        for band in &mut filtered.prefs.mini {
            *band = band.filter(|b| matches!(b, Band::Mate1 | Band::Mate2 | Band::Alert | Band::Sink));
        }
        filtered.size.1 = mini_size(&filtered.prefs.mini).1;
        &filtered
    } else {
        v
    };
    let mut pen = Pen::new(v, measure);
    // Keep every chosen row for the final damage. An update goes in the title,
    // not in place of the last row. This also shows the verdict in allies-only battles.
    let finished = m.past.is_none() && m.ended;
    let title_only = v.mini_folded || (finished && (v.update == Update::Found || allies.is_some()));
    let (text, side) = match m.past {
        Some((Some(o), _)) => outcome(o),
        Some((None, _)) => ("已结束", Side::Even),
        None if finished => result_title(m),
        None => now(m),
    };
    let (pad, gap) = (4.0, 2.0);
    let (x, right, band_w) = (pad + 10.0, v.size.0 - pad - 10.0, v.size.0 - 2.0 * pad);
    let white = |size, weight| (size, weight, WHITE);
    let (rows, summary) = mini_rows(m, v, &pen, right - x - 21.);
    let main = m.battle.as_ref().filter(|b| !title_only && !b.allies_only()).map(|_| figure(m));
    let at = x + main.as_ref().map_or(0., |p| pen.width(p, white(32., 600)) + 8.);
    let lock = right - 16.;
    // open, the padlock can stand on a tile a little wider than itself
    let room = (lock - if v.locked { 0. } else { 5. } - 6. - at).max(0.);
    // Use the spare second line of the title. If it already shows the chance, or the
    // summary would be clipped, extend the same header below the controls.
    let note = white(11.5, 600);
    let inline = summary.as_ref().is_some_and(|s| pen.width(s, note) <= room
        && !(opening_lean(m).is_some() && display_chance_now(m).is_some())
        && m.volatility().is_none_or(|(s, _)| s.level == 0));
    let summary_h = if summary.is_some() && !inline { 16. } else { 0. };
    let badge = m.volatility().filter(|(s, _)| !title_only && s.level > 0 && allies.is_none() && opening_lean(m).is_none())
        .and_then(|(s, stale)| volatility_pill(&pen, m, &s, stale, room, right - x).map(|b| (s, stale, b)));
    let extra = summary_h + if badge.as_ref().is_some_and(|(_, _, b)| b.below) { 20. } else { 0. };
    let row_height = |(band, t): &(Band, Option<MiniTarget>)| t.as_ref().map_or_else(|| band.height(), MiniTarget::height);
    let wanted = 2.0 * pad + HEAD_H + extra + rows.iter().map(|row| row_height(row) + gap).sum::<f32>();
    // the grounds, by their places in the scene: the back layer (`fade`)
    let mut back = vec![pen.items.len()];
    pen.section("mini-ground");
    pen.fill(0.0, 0.0, v.size.0, wanted, 0.0, Color { a: 0.6, ..PANE });
    pen.section("mini");
    let head = HEAD_H;
    back.push(pen.items.len());
    pen.fill(pad, pad, band_w, head + extra, 4.0, Color { a: 0.88, ..ground(side) });
    let line = pad + base(head, 32.0);
    if let Some(p) = main {
        pen.text(&p, x, line, Align::Left, white(32.0, 600));
    }
    // the padlock keeps the corner, locked or not, and is all there is to click: the big window closes this one (user,
    // 2026-12-31: "小窗没有关闭按钮", "要从大窗关")
    let top = pad + (head - 16.0) / 2.0;
    let (tile, lit) = (Rect::new(lock - 5.0, top - 5.0, 26.0, 26.0), v.hover == Some(Hit::Lock));
    if !v.locked && v.fx.lock.is_finite() {
        pen.fill(tile.x, tile.y, tile.w, tile.h, 5.0, if lit { LOCK_TILE_LIT } else { LOCK_TILE });
        pen.padlock(lock, top, false, LOCK_RED, lock_hop(v.fx.lock));
    } else {
        if lit {
            pen.fill(tile.x, tile.y, tile.w, tile.h, 4.0, Color { a: 0.22, ..WHITE });
        }
        pen.padlock(lock, top, v.locked, WHITE, 0.0);
    }
    if title_only {
        if v.update == Update::Found {
            pen.ell(text, at, pad + 3. + base(17., 14.), room, Align::Left, white(14., 700));
            pen.ell("有新版，打开大窗更新", at, pad + 23. + base(17., note.0), room, Align::Left, note);
        } else {
            pen.ell(text, at, pad + base(head, 16.), room, Align::Left, white(16., 600));
        }
    } else if let Some(b) = allies {
        pen.ell(&map_name(&b.map, pen.maps), at, pad + base(head, 16.0), room, Align::Left, white(16.0, 600));
    } else {
        if let Some(s) = &summary {
            if inline {
                pen.text(s, at, pad + 23. + base(17., note.0), Align::Left, note);
            } else {
                let size = (note.0 * (right - x) / pen.width(s, note)).min(note.0);
                pen.text(s, x, pad + head + base(summary_h, size), Align::Left, white(size, 600));
            }
        }
        if inline {
            let label = opening_lean(m).map_or(text, |o| lean_label(o.without));
            pen.ell(label, at, pad + 3. + base(17., 14.), room, Align::Left, white(14., 700));
        } else if let Some(o) = opening_lean(m) {
            if let Some(fc) = display_chance_now(m) {
                pen.ell(lean_label(o.without), at, pad + 3.0 + base(17.0, 14.0), room, Align::Left, white(14.0, 700));
                let (fc_word, fc_side) = verdict(Some(fc));
                let fc_text = pct(Some(fc * 100.0), 0);
                let fc_pts = ((fc - 0.5) * 200.0).round().abs();
                let (pill_top, pill_h) = (pad + 23.0, 17.0);
                let key_ink = (11.0, 400, Color { a: 0.82, ..WHITE });
                let word_ink = (11.5, 700, pill(fc_side));
                let num_ink = (12.0, 700, pill(fc_side));
                let (w_key, w_word, w_num) = (pen.width("胜率", key_ink), pen.width(fc_word, word_ink), pen.width(&fc_text, num_ink));
                let w_full = 5.0 + w_key + 4.0 + w_word + 2.0 + w_num + 5.0;
                let show_word = w_full <= room;
                let pill_w = if show_word { w_full } else { 5.0 + w_key + 4.0 + w_num + 5.0 };
                let emph = fc_side != Side::Even && (fc_side != side || fc_pts >= 40.0);
                pen.fill(at, pill_top, pill_w, pill_h, 4.0, Color { a: if emph { 0.68 } else { 0.38 }, ..PANE });
                if emph {
                    pen.item(Kind::Border { rect: Rect::new(at, pill_top, pill_w, pill_h), radius: 4.0, color: Color { a: 0.78, ..pill(fc_side) }, width: 1.0 });
                    pen.next();
                }
                let p_line = pill_top + base(pill_h, 12.0);
                let mut px = at + 5.0;
                pen.text("胜率", px, p_line, Align::Left, key_ink);
                px += w_key + 4.0;
                if show_word {
                    pen.text(fc_word, px, p_line, Align::Left, word_ink);
                    px += w_word + 2.0;
                }
                pen.text(&fc_text, px, p_line, Align::Left, num_ink);
            } else {
                pen.ell(lean_label(o.without), at, line, room, Align::Left, white(16.0, 600));
            }
        } else if let Some((s, stale, badge)) = badge {
            let lit = v.fx.blink();
            // 局势易变 on a pill under the word, none while the battle is steady (user, 2026-12-24: "局势易变拿胶囊展示",
            // "高的时候黄色闪烁局势易变", "稳定就不显示")
            let (left, top) = if badge.below {
                pen.ell(text, at, line, room, Align::Left, white(16., 600));
                (x, pad + head + summary_h)
            } else {
                pen.ell(text, at, pad + 3. + base(17., 14.), room, Align::Left, white(14., 700));
                (at, pad + 23.)
            };
            let ink = (11.5, 700, shaky_ink(&s, stale, lit));
            let r = Rect::new(left, top, badge.width, 17.);
            pen.fill(r.x, r.y, r.w, r.h, 8.5, shaky_ground(&s, stale, lit));
            let y = r.y + base(r.h, ink.0);
            pen.put(&badge.grade, r.x + 6., y, Align::Left, ink);
            if let Some(note) = badge.note {
                pen.put(&note, r.x + 12. + pen.wide(&badge.grade, ink), y, Align::Left, ink);
            }
        } else {
            // on the figure's line, or in the middle when there is none
            let line = if m.battle.is_some() { line } else { pad + base(head, 16.0) };
            pen.ell(text, at, line, room, Align::Left, white(16.0, 600));
        }
    }
    let mut tops = Vec::new();
    let mut y = pad + head + extra + gap;
    for row in &rows {
        tops.push(y);
        y += row_height(row) + gap;
    }
    let mut ground = |pen: &mut Pen, top: f32, h: f32, w: f32, a: f32| {
        back.push(pen.items.len());
        pen.fill(pad, top, w, h, 4.0, Color { a, ..PANE });
    };
    let live = !m.ended && m.past.is_none();
    // the big window has the update: said in the last band while there is no battle running
    let notice = (!title_only && v.update == Update::Found && (m.battle.is_none() || !live)).then(|| tops.len().checked_sub(1)).flatten();
    if let Some(b) = m.battle.as_ref() {
        let mates = mates(m, b);
        let small = white(15.0, 600);
        for (k, ((band, target), &top)) in rows.iter().zip(&tops).enumerate() {
            let band = *band;
            if notice == Some(k) {
                ground(&mut pen, top, band.height(), band_w, 0.5);
                pen.text("有新版，打开大窗更新", x, top + base(band.height(), 15.0), Align::Left, white(15.0, 500));
                continue;
            }
            let h = band.height();
            let line = top + base(h, 15.0);
            match band {
                // the two ships to go for, framed and aimed at (user, 2026-12-16: "主要进攻目标感觉还能更明显些")
                Band::Target1 | Band::Target2 => {
                    let Some(t) = target else { continue };
                    let h = t.height();
                    let ink = white(18.0, 700);
                    ground(&mut pen, top, h, band_w, 0.85);
                    pen.item(Kind::Border { rect: Rect::new(pad, top, band_w, h), radius: 4.0, color: Color { a: 0.55, ..WHITE }, width: 1.0 });
                    aim(&mut pen, x + 7.5, top + 15.5);
                    let mut left = x + 21.0;
                    if !t.label.is_empty() {
                        let tag = white(13., 600);
                        pen.text(t.label, left, top + base(31., 13.), Align::Left, tag);
                        left += pen.width(t.label, tag) + 8.;
                    }
                    let line = top + base(31., 18.);
                    let end = if t.lines.is_empty() {
                        pen.text(&t.figure, right, line, Align::Right, ink);
                        right - pen.width(&t.figure, ink) - 8.
                    } else {
                        for (i, text) in t.lines.iter().enumerate() {
                            pen.put(text, right, top + 29. + 18. * i as f32 + base(18., 14.), Align::Right, white(14., 600));
                        }
                        right
                    };
                    pen.ell(&t.name, left, line, (end - left).max(0.), Align::Left, ink);
                }
                // the band is the progress itself: what is dealt is solid, the rest half see-through, all gold once done
                // (user, 2026-12-16: "伤害完成百分比就透明底"); towards even odds or three to one, by the chance now; once
                // the battle is over, how much of the last line was dealt
                Band::Goal => {
                    let Some((o, goal)) = m.frame.as_ref().and_then(|f| f.own.as_ref()).and_then(|o| Some((o, goal_now(m, o)?))) else { continue };
                    let (text, done, made) = match goal {
                        Goal::Base(l) | Goal::Even(l) | Goal::Sure(l) => {
                            let prog = goal_progress(m, o);
                            let (done, whole) = (prog.total() / l, wan(Some(l)));
                            let made = done.is_finite() && done >= 1.0;
                            let text = match (goal, o.division) {
                                _ if !live && prog.source == GoalSource::LiveEstimate => format!("已打够 {}（实况估算）", done_pct(done)),
                                _ if !live => format!("已打够 {}", done_pct(done)),
                                // made up, no "0.0万"
                                (Goal::Base(_), _) if made => "等效伤害已够".into(),
                                (Goal::Even(_), _) if made => "开局五五开线已够".into(),
                                _ if made => "稳赢伤害已够".into(),
                                // the whole of it, whose it is and how much is done (user, 2026-12-24: "五五开/稳赢 至少 车队
                                // xxx万（完成比例）/个人 xxx万（完成比例）")
                                (Goal::Base(_), true) => format!("等效伤害 车队 {whole}"),
                                (Goal::Base(_), false) => format!("等效伤害 个人 {whole}"),
                                (Goal::Even(_), true) => format!("五五开至少 车队 {whole}"),
                                (Goal::Even(_), false) => format!("五五开至少 个人 {whole}"),
                                (_, true) => format!("稳赢至少 车队 {whole}"),
                                (_, false) => format!("稳赢至少 个人 {whole}"),
                            };
                            (text, done, made)
                        }
                        Goal::Done => ("已稳".into(), 1.0, true),
                    };
                    let ink = if made {
                        pen.fill(pad, top, band_w, h, 4.0, GOLD);
                        (15.0, 600, INK)
                    } else {
                        ground(&mut pen, top, h, band_w, 0.225);
                        pen.fill(pad, top, band_w * done_bar(done), h, 4.0, Color { a: 0.5, ..PANE });
                        small
                    };
                    let share = done_pct(done);
                    if live && !made {
                        let said = format!("{} ({share})", crate::lang::t(&text));
                        let size = (15.0 * (right - x) / pen.wide(&said, ink)).clamp(11.0, 15.0);
                        pen.put(&said, x, top + base(h, size), Align::Left, (size, 600, WHITE));
                    } else {
                        pen.text(&text, x, line, Align::Left, ink);
                        if goal != Goal::Done && live {
                            pen.text(&share, right, line, Align::Right, ink);
                        }
                    }
                }
                // red, or amber for a ship about to sink, and it pulses when it comes (user, 2026-12-16: "突发情况些微闪烁一下")
                Band::Alert | Band::Sink if live => {
                    if band == Band::Alert && let Some(f) = m.important() {
                        let notice = if f.urgent && v.prefs.why {
                            Some(crate::lang::t("要互相开始送了").into_owned())
                        } else { f.home.map(mini_race) };
                        if let Some(text) = notice {
                            ground(&mut pen, top, h, band_w, 0.5);
                            pen.put(&text, x, line, Align::Left, (15., 600, ALERT));
                            continue;
                        }
                    }
                    let (p, color, since) = if band == Band::Sink { (sinker(m).filter(|_| v.prefs.sink), SINKING, v.fx.sinker) } else { (pressing(m), ALERT, v.fx.alert) };
                    let Some(p) = p else { continue };
                    let ink = (15.0, 600, color);
                    ground(&mut pen, top, h, band_w, 0.5);
                    if since < ALERT_PULSE.0 {
                        let fade = anim::ease_at(&anim::ALERT_PULSE, since % ALERT_PULSE.1, ALERT_PULSE.1);
                        pen.fill(pad, top, band_w, h, 4.0, Color { a: 0.55 * (1.0 - fade), ..color });
                    }
                    let left_text = crate::lang::fmt(if p.ally { "我方 {}" } else { "敌方 {}" }, &[p.player.ship_name(v.prefs.zh)]);
                    let room = (right - x - pen.wide(&p.said, ink) - 8.0).max(0.0);
                    pen.cut(&left_text, x, line, room, Align::Left, ink);
                    pen.put(&p.said, right, line, Align::Right, ink);
                }
                // a player's damage on the colour of his showing, the roster's block; settled, the replay's (user,
                // 2026-12-17: "加个组队队友实时打出的伤害"; "结算之后也有修正")
                Band::Mate1 | Band::Mate2 => {
                    let Some(p) = mates.get(usize::from(band == Band::Mate2)).copied() else { continue };
                    ground(&mut pen, top, h, band_w, 0.5);
                    let d = roster::did(m, p);
                    let dealt = d.map_or(Dealt::Unknown, |d| m.dealt(p, d));
                    let said = roster::block_wan(dealt);
                    let block = Rect::new(right + 6.0 - 62.0, top + 3.0, 62.0, h - 6.0);
                    let at = block.y + base(block.h, 15.0);
                    match (d, dealt) {
                        (Some(d), _) if roster::greyed(m, d.sunk.is_some()) => {
                            pen.fill(block.x, block.y, block.w, block.h, 4.0, roster::SUNK);
                            pen.figure(&said, block.x + block.w / 2.0, at, Align::Center, (15.0, 600, WHITE), Color { a: 0.6, ..WHITE });
                        }
                        (Some(PlayerNow { band: Some(band), .. }), Dealt::Exact(_) | Dealt::Floor(_)) => roster::pill(&mut pen, &said, *band, false, block, at),
                        _ => pen.figure(&said, right, line, Align::Right, small, Color { a: 0.6, ..small.2 }),
                    }
                    let room = block.x - 8.0 - x;
                    let ship = crate::lang::t(p.ship_name(v.prefs.zh));
                    let label = format!("{ship} {}", p.shown_name());
                    let dead = d.is_some_and(|d| d.sunk.is_some());
                    pen.cut(&label, x, line, room, Align::Left, (15.0, 600, if dead { Color { a: 0.55, ..WHITE } } else { WHITE }));
                }
                Band::Carry => {
                    let Some(o) = m.frame.as_ref().and_then(|f| f.own.as_ref()) else { continue };
                    ground(&mut pen, top, h, band_w, 0.5);
                    // the left column's words (user, 2026-12-24: "左栏用「胜率贡献」")
                    pen.text(if o.division { "车队胜率贡献" } else { "我的胜率贡献" }, x, line, Align::Left, small);
                    pen.text(&paper(o), right, line, Align::Right, small);
                }
                // 为什么跳: the newest swing, the largest of its causes, and by how much
                Band::Why if live => {
                    let Some(s) = m.swings.iter().rev().find(|s| s.causes.first().is_none_or(|c| c.kind != "start")) else { continue };
                    let (from, to) = ((s.p0 * 100.0).round(), (s.p1 * 100.0).round());
                    let moved = format!("{}{:.0}%", if to > from { "+" } else { "−" }, (to - from).abs());
                    let ink = (15.0, 700, Color::hex(if to > from { 0x6fd39a } else { 0xff7a70 }, 1.0));
                    ground(&mut pen, top, h, band_w, 0.5);
                    pen.text(&moved, right, line, Align::Right, ink);
                    let why = s.causes.first().map_or("原因不明".into(), |c| focus::cause(c, b, v.prefs.zh));
                    pen.ell(&why, x, line, right - x - pen.width(&moved, ink) - 8.0, Align::Left, small);
                }
                Band::Alert | Band::Why | Band::Sink => {}
            }
        }
    } else if let Some(k) = notice {
        let (top, h) = (tops[k], row_height(&rows[k]));
        ground(&mut pen, top, h, band_w, 0.5);
        pen.text("有新版，打开大窗更新", x, top + base(h, 15.0), Align::Left, white(15.0, 500));
    }
    // the corner that takes hold of the window's size
    if !v.locked {
        let grip = Color { a: 0.38, ..WHITE };
        let (rx, by) = (v.size.0 - 3.0, wanted - 3.0);
        for d in [4.5f32, 8.5] {
            pen.item(Kind::Line { points: vec![(rx - d, by), (rx, by - d)], width: 1.2, color: grip, dash: None });
            pen.next();
        }
    }
    fade(&mut pen, &back, v.prefs.mini_opacity);
    Page { scene: Scene { height: wanted, items: pen.items }, hits: pen.hits, tips: Vec::new(), spinning: false, wanted, pane: None, list: None, rows: None, ships: None, log: None, side: None, heights: [0.0; 3], has_bar: false, marks: Vec::new(), boxes: Vec::new(), gauges: [None; 2] }
}

fn compact_warns(m: &Model) -> (Vec<String>, bool) {
    let Some(b) = m.battle.as_ref() else {
        return (Vec::new(), false);
    };
    let stand_in = b.shown_players().any(|p| p.ship.stand_in.is_some());
    let mut warns = Vec::new();
    if stand_in {
        warns.push(crate::lang::t(STAND_IN).into_owned());
    }
    if b.mode == "ranked" {
        warns.push(crate::lang::t("排位为未开发功能，可能不准").into_owned());
    } else if b.mode == "clan" {
        warns.push(crate::lang::t("军团战只看实况").into_owned());
    }
    (warns, stand_in)
}

/// The same battle colours drive the full sidebar and its compact top-bar variant.
/// Interpolate the actual endpoints: mapping intermediate light RGB values to
/// discrete hues would flash unrelated colours during a lead change.
#[derive(Clone, Copy)]
struct SummaryColors {
    ground: Color,
    accent: Color,
    text: Color,
}

impl SummaryColors {
    fn new(side: Side, fx: Fx, prefs: &Prefs) -> Self {
        let t = anim::ease_at(&anim::SIDE_COLOR, fx.side, anim::SIDE_COLOR_D);
        let from = Color::hex(fx.side_from, 1.0);
        if !prefs.dark {
            return Self { ground: blend(from, ground(side), t), accent: WHITE, text: WHITE };
        }
        let (bg, accent) = dark::battle(side, prefs.dark_style);
        let previous = if from == US { Side::Ally } else if from == THEM { Side::Enemy } else { Side::Even };
        if t >= 1.0 || fx.side_from == 0 || previous == side {
            return Self { ground: bg, accent, text: dark::SIDE_TEXT };
        }
        let (old_bg, old_accent) = dark::battle(previous, prefs.dark_style);
        Self { ground: blend(old_bg, bg, t), accent: blend(old_accent, accent, t), text: dark::SIDE_TEXT }
    }

    fn value(self, color: Color) -> Color {
        if color == WHITE { self.text } else { color }
    }

    fn progress(self, color: Color) -> Color {
        if color == WHITE { self.accent } else { color }
    }
}

/// Height of the compact top summary bar when `is_compact` holds.
pub(super) fn compact_h(m: &Model) -> f32 {
    if m.battle.is_none() {
        48.0
    } else if m.battle.as_ref().is_some_and(Battle::allies_only) {
        if compact_warns(m).1 { 62.0 } else { 40.0 }
    } else if compact_warns(m).0.is_empty() {
        74.0
    } else {
        94.0
    }
}

/// Left and right of the compact bar's texts: `Pen::edges` of a pane that does not scroll, so that they stay when it does.
const COMPACT_X: f32 = 26.0 + INSET;

/// Compact top summary bar for narrow-portrait / narrow-strip windows: winrate, lean, paper share, and damage goal.
pub(super) fn compact_bar(pen: &mut Pen, m: &Model, w: f32, y: f32, v: &View) {
    let bar_h = compact_h(m);
    if let Some(b) = m.battle.as_ref().filter(|b| b.allies_only()) {
        allies_summary(pen, m, b, w, y, bar_h, v);
        return;
    }
    let all = m.battle.as_ref().map_or(0, |b| b.everyone().count());
    let left = m.battle.as_ref().map_or(0, |b| b.everyone().filter(|p| p.waits("stats")).count());
    let loading = left > 0 && m.p().is_none();
    let (text, side) = match m.past {
        Some((Some(o), _)) => outcome(o),
        _ if loading => ("查水表中", Side::Even),
        _ => now(m),
    };
    let colors = SummaryColors::new(side, v.fx, &v.prefs);
    let pill = |s| if v.prefs.dark { dark::battle(s, v.prefs.dark_style).1 } else { pill(s) };
    pen.section("side-ground");
    pen.fill(0.0, y, w, bar_h, 0.0, colors.ground);
    pen.section("side");
    // under the tabs and over the cards: on the edges of the page's texts
    let (pad_x, right) = (COMPACT_X, w - COMPACT_X);
    if m.battle.is_none() {
        pen.text(text, pad_x, y + base(bar_h, HEAD), Align::Left, (HEAD, 600, colors.accent));
        return;
    }
    // Row 1: winrate + verdict on the left, matchmaking lean pill on the right.
    let big = if loading { format!("{}/{all}", all - left) } else { feel::counted(pen, figure(m), &v.fx) };
    let big_ink = (24.0, 600, colors.accent);
    let word_ink = (TEXT, 600, colors.accent);
    let one = y + 6.0 + base(30.0, 24.0);
    pen.text(&big, pad_x, one, Align::Left, big_ink);
    let wx = pad_x + pen.width(&big, big_ink) + S2;
    pen.text(text, wx, one, Align::Left, word_ink);
    let left_end = wx + pen.width(text, word_ink);
    let opening_mm = (!loading).then(|| opening_lean(m)).flatten();
    if !loading && (opening_mm.is_some() || display_chance_now(m).is_some() || unforecast(m)) {
        let tip = if unforecast(m) {
            "clan"
        } else if m.past.is_some() {
            "chance_past"
        } else if opening_mm.is_some() {
            "without"
        } else {
            chance_tip(m)
        };
        explain(pen, Rect::new(pad_x, y + 4.0, (left_end - pad_x).max(40.0), 32.0), m, tip);
    }
    let right_pill: Option<(&str, String, Side, &str, bool, f64, &str)> = if opening_mm.is_some() {
        display_chance_now(m).map(|fc| {
            let (fc_word, fc_side) = verdict(Some(fc));
            ("胜率", pct(Some(fc * 100.0), 0), fc_side, fc_word, true, ((fc - 0.5) * 200.0).round().abs(), chance_tip(m))
        })
    } else if !loading && !unforecast(m) {
        m.frame.as_ref().and_then(|f| f.own.as_ref()).map(|o| {
            let (score, lside) = lean_score(o.without);
            ("分房", score, lside, lean_label(o.without), !live_p(m), ((o.without - 0.5) * 200.0).round().abs(), "without")
        })
    } else {
        None
    };
    let mut chip_left = right + 8.0;
    if let Some((key_label, score, p_side, word, show_word, pts, tip)) = right_pill {
        let (key, num) = ((MICRO, 400, Color { a: 0.85, ..colors.text }), (TEXT, 600, pill(p_side)));
        let kw = pen.width(key_label, key);
        let sw = pen.width(&score, num);
        let avail = (right - left_end - 8.0).max(0.0);
        let emph = show_word && p_side != Side::Even && (p_side != side || pts >= 40.0);
        let w_ink = if emph { (MICRO, 600, pill(p_side)) } else { (MICRO, 400, colors.text) };
        let ww = if show_word { pen.width(word, w_ink) } else { 0.0 };
        let pad_l = if emph { 10.0 } else { 8.0 };
        let full_w = pad_l + kw + 4.0 + sw + 8.0 + ww + 8.0;
        let compact_w = 7.0 + kw + 4.0 + sw + 7.0;
        let (with_word, pw) = if show_word && full_w <= avail {
            (true, full_w)
        } else {
            (false, compact_w)
        };
        if pw <= avail {
            let px = right - pw;
            chip_left = px;
            let py = y + 9.0;
            pen.fill(px, py, pw, 24.0, 5.0, Color { a: if emph { 0.54 } else { 0.40 }, ..PANE });
            if emph {
                let bar_color = match p_side {
                    Side::Enemy => Color::hex(0xff6b63, 1.0),
                    Side::Ally => Color::hex(0x5be39b, 1.0),
                    Side::Even => pill(Side::Even),
                };
                pen.fill(px, py, 3.0, 24.0, 2.0, bar_color);
            }
            let kx = px + if emph { 10.0 } else { 7.0 };
            let line = py + base(24.0, TEXT);
            pen.text(key_label, kx, line, Align::Left, key);
            pen.text(&score, kx + kw + 4.0, line, Align::Left, num);
            if with_word {
                pen.text(word, right - 8.0, line, Align::Right, w_ink);
            }
            explain(pen, Rect::new(px, py, pw, 24.0), m, tip);
        }
    }
    // Subtle divider between Row 1 and Row 2.
    pen.fill(pad_x, y + 38.0, right - pad_x, 1.0, 0.0, Color { a: 0.14, ..WHITE });
    // Row 2: paper share on the left, required damage / progress % + bar on the right.
    let own = m.frame.as_ref().and_then(|f| f.own.as_ref()).filter(|_| !loading);
    let goal_info = own.and_then(|o| goal_now(m, o).map(|g| (o, g))).map(|(o, goal)| {
        let fought = m.frame.as_ref().is_some_and(|f| f.sec.unwrap_or(0.0) >= 120.0);
        match goal {
            Goal::Done => (crate::lang::t("已稳").into_owned(), GOLD, Some(1.0)),
            Goal::Base(l) | Goal::Even(l) | Goal::Sure(l) => {
                let prog = goal_progress(m, o);
                let done = fought.then(|| prog.total() / l);
                let made = done.is_some_and(|d| d.is_finite() && d >= 1.0);
                let (name, aside) = goal_name(goal, made);
                let gap = if crate::lang::now() == Lang::En && !aside.is_empty() { " " } else { "" };
                let prefix_t = format!("{}{gap}{}", crate::lang::t(name), crate::lang::t(aside));
                let est_tag = if prog.source == GoalSource::LiveEstimate { format!(" · {}", crate::lang::t("实况估算")) } else { String::new() };
                let label = match done {
                    Some(d) if made => format!("{prefix_t} {}{est_tag}", done_pct(d)),
                    Some(d) => format!("{prefix_t} {} ({}){est_tag}", wan(Some(l)), done_pct(d)),
                    None => format!("{prefix_t} {}", wan(Some(l))),
                };
                (label, if made { GOLD } else { WHITE }, done.map(done_bar))
            }
        }
    });
    // beside the chance: 局势易变 of a running battle, or the countdown's chance before it
    let free = Rect::new(left_end + 10.0, y + 9.0, (chip_left - 18.0 - left_end).max(0.0), 24.0);
    if let Some(p) = m.preview().filter(|_| !loading) {
        countdown(pen, p, free.right(), y + 11.0, free.w);
    }
    volatile(pen, m, free, NOTE, TEXT, true, v.fx.blink());
    let mut share_end = pad_x;
    if let Some(o) = own {
        let share_label = crate::lang::t(if o.division { "车队胜率贡献" } else { "我的胜率贡献" });
        let share_val = paper(o);
        let label_ink = (NOTE, 400, Color { a: 0.85, ..colors.text });
        let val_ink = (TEXT, 600, colors.text);
        let total_w = right - pad_x;
        let max_share_w = if goal_info.is_some() { total_w * 0.52 } else { total_w };
        let val_w = pen.width(&share_val, val_ink);
        let label_room = (max_share_w - val_w - 6.0).max(0.0);
        let line_y = y + 42.0 + base(24.0, TEXT);
        let drawn_lw = pen.ell(&share_label, pad_x, line_y, label_room, Align::Left, label_ink);
        let vx = pad_x + drawn_lw + if drawn_lw > 0.0 { 6.0 } else { 0.0 };
        pen.text(&share_val, vx, line_y, Align::Left, val_ink);
        share_end = vx + val_w;
        explain(pen, Rect::new(pad_x, y + 40.0, (share_end - pad_x).max(40.0), 28.0), m, "carry");
    }
    if let Some((gtext, gcolor, frac)) = &goal_info {
        let room = (right - share_end - 8.0).max(0.0);
        if room > 40.0 {
            let ink = (NOTE, 600, colors.value(*gcolor));
            // on the line of the share, its bar under it
            let gw = pen.ell(gtext, right, y + 42.0 + base(24.0, TEXT), room, Align::Right, ink);
            let mut bar_left = right - gw;
            if let Some(f) = *frac {
                let bar_w = gw.max(64.0).min(room);
                let bx = right - bar_w;
                let by = y + 66.0;
                pen.fill(bx, by, bar_w, 4.0, 2.0, Color { a: 0.28, ..WHITE });
                if f > 0.0 {
                    pen.fill(bx, by, (bar_w * f).max(4.0), 4.0, 2.0, colors.progress(*gcolor));
                }
                bar_left = bar_left.min(bx);
            }
            explain(pen, Rect::new(bar_left, y + 40.0, right - bar_left, 28.0), m, "goal");
        }
    }
    let (warns, stand_in) = compact_warns(m);
    if !warns.is_empty() {
        let joined = warns.join(" · ");
        let color = if stand_in { ALERT } else { colors.text };
        pen.ell(&joined, pad_x, y + 72.0 + base(LH_NOTE, NOTE), right - pad_x, Align::Left, (NOTE, 400, color));
    }
}

/// The left column's colour for `m`, where its change of colour starts from.
pub fn side_color(m: &Model) -> u32 {
    let side = match m.past {
        Some((Some(o), _)) => outcome(o).1,
        _ => now(m).1,
    };
    match side {
        Side::Ally => 0x11603f,
        Side::Enemy => 0xa3282a,
        Side::Even => 0x3d4650,
    }
}

/// `to` from `from`, `t` of the way.
pub(super) fn blend(from: Color, to: Color, t: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Color { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: 1.0 }
}

/// Operations and Co-op keep the map, elapsed time and unknown-ship notice.
fn allies_summary(pen: &mut Pen, m: &Model, b: &Battle, w: f32, y: f32, h: f32, v: &View) {
    let compact = is_compact(v.size);
    let bg = if v.prefs.neutral_dark() { dark::battle(Side::Even, v.prefs.dark_style).0 } else { ground(Side::Even) };
    pen.section("side-ground");
    pen.fill(0.0, y, w, h, 0.0, bg);
    pen.section("side");
    let (x, top) = if compact { (COMPACT_X, y) } else { (20.0, y + 18.0) };
    let clock = m.frame.as_ref().and_then(|f| f.sec).map(mmss).unwrap_or_default();
    let ink = (HEAD, 600, WHITE);
    let room = w - 2.0 * x;
    let line = top + base(40.0, HEAD);
    let map_room = if compact { room - pen.width(&clock, ink) - 10.0 } else { room };
    pen.ell(&map_name(&b.map, pen.maps), x, line, map_room, Align::Left, ink);
    if compact {
        pen.text(&clock, w - x, line, Align::Right, ink);
    } else {
        pen.text(&clock, x, line + 36.0, Align::Left, ink);
    }
    if compact_warns(m).1 {
        pen.ell(STAND_IN, x, line + if compact { 24.0 } else { 72.0 }, room, Align::Left, (TEXT, 400, ALERT));
    }
}

/// The left column: its colour alone says how the battle stands. `bottom` = the window's.
pub(super) fn standing(pen: &mut Pen, m: &Model, d: &Lists, bottom: f32, v: &View, fx: Fx) -> Option<Bar> {
    let (x, right) = (20.0, SIDE - 20.0);
    if let Some(b) = m.battle.as_ref().filter(|b| b.allies_only()) {
        allies_summary(pen, m, b, SIDE, 0.0, bottom, v);
        letter::foot(pen, v, right, bottom - 20.0);
        return None;
    }
    // the forecast needs every player's stats: until then count them in
    let all = m.battle.as_ref().map_or(0, |b| b.everyone().count());
    let left = m.battle.as_ref().map_or(0, |b| b.everyone().filter(|p| p.waits("stats")).count());
    let loading = left > 0 && m.p().is_none();
    // a battle from the history is named by how it ended; the number stays the pre-battle forecast
    let (text, side) = match m.past {
        Some((Some(o), _)) => outcome(o),
        _ if loading => ("查水表中", Side::Even),
        _ => now(m),
    };
    let colors = SummaryColors::new(side, fx, &v.prefs);
    let headline = |size| (size, 600, colors.accent);
    let plain = |size| (size, 400, colors.text);
    let pill = |s| if v.prefs.dark { dark::battle(s, v.prefs.dark_style).1 } else { pill(s) };
    pen.section("side-ground");
    pen.fill(0.0, 0.0, SIDE, bottom, 0.0, colors.ground);
    pen.section("side");
    // a long judge ("Waiting for match") gets smaller to fit the column, down to 18
    let Some(b) = &m.battle else {
        let size = (27.0 * (right - x) / pen.width(text, headline(27.0))).clamp(18.0, 27.0);
        pen.text(text, x, 24.0 + base(36.0, 30.0), Align::Left, headline(size));
        letter::foot(pen, v, right, bottom - if bottom <= 500.0 { 12.0 } else { 20.0 });
        return None;
    };
    let opening_mm = (!loading).then(|| opening_lean(m)).flatten();
    // Dark strip underneath: forecast win chance during opening (< 2:00), WG偏心率 otherwise (e.g. past battle with `own`)
    let strip: Option<(&str, String, Side, &str, f64, &str)> = if opening_mm.is_some() {
        display_chance_now(m).map(|fc| {
            let (fc_word, fc_side) = verdict(Some(fc));
            let fc_text = pct(Some(fc * 100.0), 0);
            let fc_pts = ((fc - 0.5) * 200.0).round().abs();
            ("胜率", fc_text, fc_side, fc_word, fc_pts, chance_tip(m))
        })
    } else if !loading && !unforecast(m) && !live_p(m) {
        m.frame.as_ref().and_then(|f| f.own.as_ref()).map(|o| {
            let (score, lean_side) = lean_score(o.without);
            ("分房", score, lean_side, lean_label(o.without), ((o.without - 0.5) * 200.0).round().abs(), "without")
        })
    } else {
        None
    };
    // what stands under the curve comes first, so that the curve can take the room that is left
    let own = m.frame.as_ref().and_then(|f| f.own.as_ref()).filter(|_| !loading);
    // label, small print under it, figure, small print under that, how much of the bar between them is full, tip
    let mut lines: Vec<(String, String, (String, Color), String, Option<f32>, &str)> = Vec::new();
    if let Some(o) = own {
        // stays after the end: how much of it they did
        let fought = m.frame.as_ref().is_some_and(|f| f.sec.unwrap_or(0.0) >= 120.0);
        // what the user or the division adds to the forecast, by the stats (user, 2026-12-24: "左栏用「胜率贡献」")
        let share = if o.division { "车队胜率贡献" } else { "我的胜率贡献" }.to_string();
        match goal_now(m, o) {
            // a log from before 2026-12-16 has no even-odds line: what the difference takes, as it was
            None => {
                let valid_target = o.target.is_finite() && o.target > 0.0;
                let done = (fought && valid_target).then(|| o.dealt / o.target).filter(|d| d.is_finite());
                // what it takes goes in the small print: the label leaves no room beside it
                let need = valid_target.then(|| format!("要打 {}", wan(Some(o.target))));
                let (figure, small) = match done {
                    Some(d) if d >= 1.0 => ((done_pct(d), GOLD), String::new()),
                    _ => ((paper(o), WHITE), need.into_iter().chain(done.map(|d| format!("已打够 {}", done_pct(d)))).collect::<Vec<_>>().join(" · ")),
                };
                lines.push((share, String::new(), figure, small, done.map(done_bar), "carry"));
            }
            // then the goal on a line of its own, its bar what counts towards it so far
            Some(goal) => {
                lines.push((share, String::new(), (paper(o), WHITE), String::new(), None, "carry"));
                match goal {
                    Goal::Done => lines.push((goal_name(goal, true).0.into(), String::new(), ("已稳".into(), GOLD), String::new(), Some(1.0), "goal")),
                    Goal::Base(l) | Goal::Even(l) | Goal::Sure(l) => {
                        let prog = goal_progress(m, o);
                        let dealt = prog.total();
                        let done = fought.then(|| dealt / l);
                        let made = done.filter(|d| d.is_finite() && *d >= 1.0);
                        let figure = made.map_or_else(|| (wan(Some(l)), WHITE), |d| (done_pct(d), GOLD));
                        // the bar's small print is what is done, no 胜率75% (user, 2026-12-17: "胜率进度条不显示胜率xxx");
                        // three to one made up is said so, the line under it (user, 2026-12-17: "稳赢已达标 112%", "目标8.5万")
                        let (label, aside) = goal_name(goal, made.is_some());
                        let est = prog.source == GoalSource::LiveEstimate;
                        let small = match made {
                            Some(_) if est => format!("目标{} · 实况估算", wan(Some(l))),
                            Some(_) => format!("目标{}", wan(Some(l))),
                            _ if done.is_none() => String::new(),
                            _ => {
                                let need = wan(done.filter(|d| d.is_finite()).and_then(|_| Some(l - dealt.max(0.0)).filter(|r| r.is_finite() && *r >= 0.0)));
                                match (o.division, est) {
                                    (true, true) => format!("车队还要打 {need} · 实况估算"),
                                    (false, true) => format!("个人还要打 {need} · 实况估算"),
                                    (true, false) => format!("车队还要打 {need}"),
                                    (false, false) => format!("个人还要打 {need}"),
                                }
                            }
                        };
                        lines.push((label.into(), aside.into(), figure, small, done.map(done_bar), "goal"));
                    }
                }
            }
        }
    }
    // 局势易变 takes the strip's place once the opening is over, 倒计时预览 before the battle
    let shaky = strip.is_none() && !loading && m.volatility().is_some();
    let ahead = m.preview().filter(|_| strip.is_none() && !loading);
    let header_h = if strip.is_some() || shaky || ahead.is_some() { 150.0 } else { 116.0 };
    // 录像回放 of a finished battle: a button, and in a window that is not low why it failed under it
    let replay = can_replay(m, d, v);
    let replay_h = |short: bool| match (replay, short) {
        (false, _) => 0.0,
        (true, true) => 44.0,
        (true, false) if d.replay_at.is_some() || d.battle_replay_err.is_empty() => 52.0,
        (true, false) => 68.0,
    };
    let notices_h = (usize::from(b.mode == "ranked")
        + usize::from(b.allies.players.iter().chain(&b.enemies.players).any(|p| p.ship.stand_in.is_some()))
        + usize::from(b.mode == "clan")) as f32
        * 30.5;
    let height = |short: bool, small: &str, bar: Option<f32>| match (small.is_empty(), bar.is_some()) {
        (true, false) => {
            if short { 38.0 } else { 46.6 }
        }
        (false, false) | (true, true) => {
            if short { 58.0 } else { 69.1 }
        }
        (false, true) => {
            if short { 76.0 } else { 89.5 }
        }
    };
    // Where the deficit comes from, under the goal below 30%. Its room is that of the longest there is to say in this
    // language, kept as long as the goal is there, so that nothing above moves with what is said. In a low window the
    // teammates go first, the reasons after them.
    let why = crate::deficit::told(m, own.and_then(|o| goal_now(m, o)), display_chance_now(m), !loading && v.prefs.why);
    let reasons = why.as_ref().map_or(0, |_| wrap_parts(pen, &crate::deficit::Deficit::longest().said(), false, right - x).0.len());
    let room = |rows: usize| WHY_LINE * rows as f32;
    let clock = match &m.frame {
        Some(Live { sec: Some(sec), my_team, score, .. }) if *sec > 0.0 => {
            let my = my_team.unwrap_or(0);
            let of = |team: usize| score.get(team).copied().flatten().map_or("–".into(), |s| s.to_string());
            format!("{}　{} : {}", mmss(*sec), of(my), of(1 - my.min(1)))
        }
        // the title on top says what the figure is (a clan battle has none: no forecast)
        _ => String::new(),
    };
    let map = map_name(&b.map, pen.maps);
    // The foot: the map over the clock. While there is no clock the links stand there, the map at their left, or over
    // them where its name is too long for that (most of the English ones).
    let links = clock.is_empty().then(|| letter::foot_size(pen));
    let aside = links.filter(|b| pen.width(&map, plain(HEAD)) + 12.0 + b.0 <= right - x);
    let foot_h = match (aside, links) {
        (Some((_, h)), _) => h,
        (None, Some((_, h))) => 27.0 + h,
        (None, None) => 54.0,
    };
    // What the lowest curve leaves for it, the clock below the map there: it comes and goes. The sums are the gaps and
    // heights of below: foot, map and clock, over the foot, over the curve, the curve, under all.
    let spare = |short: bool| bottom - header_h - replay_h(short) - notices_h - lines.iter().map(|l| height(short, &l.3, l.4)).sum::<f32>()
        - if short { 12.0 + foot_h + 6.0 + 14.0 + 44.0 + 6.0 } else { 20.0 + foot_h + 12.0 + 28.0 + 70.0 + 12.0 } - WHY_PAD;
    let why_rows = [reasons + 1, reasons].into_iter().find(|rows| reasons > 0 && spare(true) >= room(*rows)).unwrap_or(0);
    // a window a little higher than a low one is laid out like one where that is what it takes to say all of it
    let short = bottom <= 500.0 || why_rows > 0 && spare(false) < room(reasons + 1);
    let scroll_all = bottom <= 440.0;
    let line_height = |small: &str, bar: Option<f32>| height(short, small, bar);
    let low = bottom - if short { 12.0 } else { 20.0 };
    // in a low window the clock stands beside the map, unless the map's name is too long for that (the English ones)
    let beside = short && links.is_none() && pen.width(&map, plain(HEAD)) + pen.width(&clock, plain(HEAD)) + 12.0 <= right - x;
    let foot = low - if beside { 27.0 } else { foot_h };
    // while the clock runs the links stand over the map, where a row is left with all there is to say and the lowest curve
    let links_row = if links.is_none() && !short && spare(false) >= room(why_rows) + letter::ROW { letter::ROW } else { 0.0 };
    let scroll_top = if scroll_all { 0.0 } else { header_h };
    let display_curve = m.display_curve();
    let curve = thin(&display_curve);
    let stop = curve.last().map_or(0.0, |c| c.0);
    let end = m.past.and_then(|p| p.1).unwrap_or(0.0).max(stop).max(1.0);
    let broke_off = curve.len() > 1 && end - stop > 15.0;
    let under = lines.iter().map(|l| line_height(&l.3, l.4)).sum::<f32>()
        + if broke_off { 30.5 } else { 0.0 }
        + if why_rows > 0 { room(why_rows) } else { 0.0 };
    let avail_h = (foot - links_row - if short { 6.0 } else { 12.0 } - scroll_top).max(0.0);
    let curve_h = if curve.len() > 1 {
        let gap = if short { 14.0 } else { 28.0 };
        (avail_h - (if scroll_all { header_h } else { 0.0 }) - replay_h(short) - notices_h - gap - under - if short { 6.0 } else { 12.0 } - if why_rows > 0 { WHY_PAD } else { 0.0 }).clamp(if short { 44.0 } else { 70.0 }, 130.0)
    } else {
        0.0
    };
    let body_h = replay_h(short)
        + notices_h
        + if curve.len() > 1 {
            (if short { 14.0 } else { 28.0 }) + curve_h
        } else {
            0.0
        }
        + under
        + 8.0;
    let content_h = if scroll_all { header_h + body_h } else { body_h };
    let area = Rect::new(0.0, scroll_top, SIDE, avail_h);
    let mut at = v.side;
    let bar = Bar::new(area, content_h, &mut at);
    let prev_clip = pen.clip;
    if scroll_all {
        pen.clip = area;
        pen.item(Kind::PushClip { rect: area, radius: 0.0 });
    }
    let dy = if scroll_all { -at.offset() } else { 0.0 };
    // the user's layout (2026-12-17): what the figure is, small, on top; the figure with its word beside it; WG偏心率
    // under them. A battle from the history keeps the forecast and is named by how it ended.
    let title = if loading {
        None
    } else if unforecast(m) {
        Some("军团战")
    } else if live_p(m) || (opening_mm.is_none() && m.joint_p().is_some()) {
        Some(LIVE)
    } else if opening_mm.is_some() {
        Some(OPENING)
    } else {
        display_chance_now(m).map(|_| FORECAST)
    };
    let live_anchor = m.frame.as_ref().and_then(|f| f.own.as_ref()).filter(|_| !loading && !unforecast(m) && live_p(m) && !m.ended && m.past.is_none()).map(|o| lean_score(o.without));
    let mut title_room = right - x;
    let mut live_anchor_rect = None;
    if let Some((score, lean_side)) = &live_anchor {
        let anchor_text = crate::lang::fmt("开局分房 {}", &[score]);
        let anchor_ink = (MICRO, 600, pill(*lean_side));
        let aw = pen.wide(&anchor_text, anchor_ink) + 12.0;
        let pill_rect = Rect::new(right - aw, 18.0 + dy, aw, 20.0);
        pen.fill(pill_rect.x, pill_rect.y, pill_rect.w, pill_rect.h, 4.0, Color { a: 0.36, ..PANE });
        pen.put(&anchor_text, right - 6.0, pill_rect.y + base(pill_rect.h, MICRO), Align::Right, anchor_ink);
        live_anchor_rect = Some(pill_rect);
        title_room = (pill_rect.x - 6.0 - x).max(0.0);
    }
    if let Some(title) = title {
        pen.ell(title, x, S4 + dy + base(LH, BODY), title_room, Align::Left, plain(BODY));
    }
    let big = if loading { format!("{}/{all}", all - left) } else { feel::counted(pen, figure(m), &fx) };
    // the word takes what the figure leaves, down to 18 (优势在我), then the figure gets smaller
    let (gap, line) = (14.0, 40.0 + dy + base(74.0, 66.0));
    let wide = pen.width(&big, headline(66.0));
    let word = (27.0 * (right - x - gap - wide) / pen.width(text, headline(27.0))).clamp(18.0, 27.0);
    let room = right - x - gap - pen.width(text, headline(word));
    let size = (66.0 * room / wide).min(66.0);
    pen.styled(&big, x, line, Align::Left, headline(size), TextStyle { spacing: -size / 100.0, ..Default::default() });
    pen.text(text, right, line, Align::Right, headline(word));
    if !loading && (opening_mm.is_some() || display_chance_now(m).is_some() || unforecast(m)) {
        let tip = if unforecast(m) {
            "clan"
        } else if m.past.is_some() {
            "chance_past"
        } else if opening_mm.is_some() {
            "without"
        } else {
            chance_tip(m)
        };
        explain(pen, Rect::new(0.0, 16.0 + dy, SIDE, 98.0), m, tip);
    }
    if let Some(r) = live_anchor_rect {
        explain(pen, r, m, "without");
    }
    // Dark strip underneath: forecast win chance during opening (< 2:00), WG偏心率 otherwise (e.g. past battle with `own`)
    if let Some((key_label, score, strip_side, word, pts, tip)) = &strip {
        let (top, h) = (118.0 + dy, 30.0);
        let opposes = *strip_side != Side::Even && *strip_side != side;
        let emph = *strip_side != Side::Even && (opposes || *pts >= 40.0);
        pen.fill(x, top, right - x, h, 6.0, Color { a: if emph { 0.54 } else { 0.40 }, ..PANE });
        if emph {
            let bar_color = match strip_side {
                Side::Enemy => Color::hex(0xff6b63, 1.0),
                Side::Ally => Color::hex(0x5be39b, 1.0),
                Side::Even => pill(Side::Even),
            };
            pen.fill(x, top, 3.5, h, 2.0, bar_color);
        }
        let (key, num) = ((NOTE, 400, Color { a: 0.85, ..colors.text }), (TITLE, 600, pill(*strip_side)));
        let (kx, line) = (x + S2, top + base(h, TITLE));
        let kw = pen.width(key_label, key);
        let nw = pen.width(score, num);
        pen.text(key_label, kx, line, Align::Left, key);
        pen.text(score, kx + kw + S1, line, Align::Left, num);
        let word_ink = if emph { (TEXT, 600, pill(*strip_side)) } else { (TEXT, 400, colors.text) };
        let word_room = (right - S2 - (kx + kw + S1 + nw + S2)).max(0.0);
        pen.ell(word, right - S2, line, word_room, Align::Right, word_ink);
        explain(pen, Rect::new(x, top, right - x, h), m, tip);
    }
    if let Some(p) = ahead {
        let (r, line) = (Rect::new(x, 118.0 + dy, right - x, 30.0), 118.0 + dy + base(30.0, TITLE));
        pen.fill(r.x, r.y, r.w, r.h, 6.0, Color { a: 0.40, ..PANE });
        pen.text("倒计时预览", x + S2, line, Align::Left, plain(TEXT));
        pen.put(&pct(Some(p * 100.0), 0), right - S2, line, Align::Right, (TITLE, 600, colors.text));
        pen.tip(r, "preview");
    }
    if shaky {
        volatile(pen, m, Rect::new(x, 118.0 + dy, right - x, 30.0), TEXT, TITLE, false, fx.blink());
    }
    if !scroll_all {
        pen.clip = area;
        pen.item(Kind::PushClip { rect: area, radius: 0.0 });
    }
    let mut y = if scroll_all { header_h + dy } else { scroll_top - at.offset() };
    if replay {
        replay_button(pen, d, colors, Rect::new(x, y, right - x, replay_h(short)), short, v);
        y += replay_h(short);
    }
    // the models know random battles only (user, 2026-12-14: "排位可以记录，但是提示排位为未开发功能，可能不准")
    if b.mode == "ranked" {
        pen.text("排位为未开发功能，可能不准", x, y + 8.0 + base(22.5, TEXT), Align::Left, plain(TEXT));
        y += 30.5;
    }
    // a test ship (user, 2026-12-17: "实况检测到这类船时，提醒「当前为未识别舰船，已用相似船数据进行替换」")
    if b.allies.players.iter().chain(&b.enemies.players).any(|p| p.ship.stand_in.is_some()) {
        pen.ell(STAND_IN, x, y + 8.0 + base(22.5, TEXT), right - x, Align::Left, (TEXT, 400, ALERT));
        y += 30.5;
    }
    // a clan battle: what the figure goes by, the whole battle long
    if b.mode == "clan" {
        pen.text("军团战只看实况", x, y + 8.0 + base(22.5, TEXT), Align::Left, plain(TEXT));
        pen.tip(Rect::new(x, y + 4.0, right - x, 26.5), "clan");
        y += 30.5;
    }
    // a past battle is drawn over its whole length, so a recording that started late or broke off leaves that part empty
    if curve.len() > 1 {
        y += if short { 14.0 } else { 28.0 };
        pen.section("curve");
        draw_curve(pen, &curve, end, Rect::new(x, y, right - x, curve_h), &told(&m.swings, usize::MAX).0, colors);
        pen.tip(Rect::new(x, y, right - x, curve_h), "curve");
        pen.section("side-low");
        y += curve_h;
        if broke_off {
            pen.text(&format!("止于 {}", mmss(stop)), x, y + 8.0 + base(22.5, TEXT), Align::Left, plain(TEXT));
            y += 30.5;
        }
    }
    for (label, aside, (figure, color), small, full, tip) in &lines {
        let gap_top = if short { 8.0 } else { 14.0 };
        let line = y + gap_top + base(31.2, 26.0);
        // a name too long to stand beside its figure is written smaller, then clipped if still over
        let room = (right - x - pen.width(figure, (TITLE, 600, *color)) - 8.0).max(0.0);
        let full_w = pen.width(label, plain(HEAD));
        let mut size = HEAD;
        if full_w > room {
            size = (HEAD * room / full_w).clamp(11.0, HEAD);
            while size > 11.0 {
                let w = pen.width(label, plain(size));
                if w <= room {
                    break;
                }
                size = (size * room / w).min(size - 0.1).max(11.0);
            }
        }
        if aside.is_empty() {
            pen.ell(label, x, line, room, Align::Left, plain(size));
        } else {
            let up = if short { 2.0 } else { 0.0 };
            pen.ell(label, x, line - 8.0 - up, room, Align::Left, plain(size));
            pen.ell(aside, x, line + 5.0 - up, room, Align::Left, plain(MICRO));
        }
        pen.text(figure, right, line, Align::Right, (TITLE, 600, colors.value(*color)));
        if let Some(full) = full {
            let (full, room) = (&pen.gauge(feel::GOAL, *full, &fx), right - x);
            let bar_y = y + if short { 42.0 } else { 52.0 };
            pen.fill(x, bar_y, room, 6.0, 3.0, Color { a: 0.28, ..WHITE });
            if *full > 0.0 {
                pen.fill(x, bar_y, (room * full).max(6.0), 6.0, 3.0, colors.progress(*color));
            }
            if !small.is_empty() {
                let sub_y = y + if short { 53.0 } else { 64.0 };
                pen.text(small, right, sub_y + base(22.5, TEXT), Align::Right, plain(TEXT));
            }
        } else if !small.is_empty() {
            let sub_y = y + if short { 36.0 } else { 46.6 };
            pen.text(small, right, sub_y + base(22.5, TEXT), Align::Right, plain(TEXT));
        }
        let next = y + line_height(small, *full);
        let tip_top = (y + 6.0).max(area.y);
        let tip_bot = next.min(area.bottom());
        if tip_bot - tip_top >= 4.0 {
            explain(pen, Rect::new(x, tip_top, right - x, tip_bot - tip_top), m, tip);
        }
        y = next;
    }
    if let Some(mut why) = why.filter(|_| why_rows > 0) {
        if why_rows == reasons {
            why.mates = None;
        }
        let (said, size) = wrap_parts(pen, &why.said(), why.mates_apart(), right - x);
        for (n, line) in said.iter().take(why_rows).enumerate() {
            // Drop the separator before it would displace a number or point to a hidden row.
            let ink = (size, 400, colors.text);
            let line = if why.at.is_some() && (n + 1 == why_rows || pen.wide(line, ink) > right - x) { line.trim_end_matches(" ·") } else { line };
            pen.cut(line, x, y + WHY_LINE * n as f32 + base(WHY_LINE, size), right - x + 1.0, Align::Left, ink);
        }
        if !said.is_empty() {
            let key = if why.at.is_some() { "deficit_stand" } else { "deficit" };
            pen.tip(Rect::new(x, y, right - x, WHY_LINE * said.len().min(why_rows) as f32), key);
        }
    }
    pen.item(Kind::PopClip);
    pen.clip = prev_clip;
    if let Some(sb) = &bar {
        pen.bar(sb, &at, Hit::SideBar, Color { a: 0.45, ..WHITE });
    }
    let (cx, cy, align) = if beside { (right, foot, Align::Right) } else { (x, foot + 27.0, Align::Left) };
    pen.ell(&map, x, foot + base(27.0, HEAD), right - x, Align::Left, plain(HEAD));
    pen.text(&clock, cx, cy + base(27.0, HEAD), align, plain(HEAD));
    if links.is_some() {
        letter::foot(pen, v, right, low);
    } else if links_row > 0.0 {
        letter::row(pen, v, x, foot - links_row);
    }
    if m.p().is_some() {
        // the links are not the map: no tip of the map's over them
        let wide = right - x - aside.map_or(0.0, |b| b.0 + 12.0);
        let high = if links.is_some() { 27.0 } else { cy + 27.0 - foot };
        pen.tip(Rect::new(x, foot, wide, high), "clock");
    }
    bar
}

/// 录像回放 of the finished battle on show, in `area`: how far it is prepared, or the button, and under it (not in a
/// `short` column, where the button itself says so) why the last try failed.
fn replay_button(pen: &mut Pen, d: &Lists, colors: SummaryColors, area: Rect, short: bool, v: &View) {
    let (gap, h) = if short { (6.0, 34.0) } else { (10.0, 38.0) };
    let (r, mid) = (Rect::new(area.x, area.y + gap, area.w, h), area.x + area.w / 2.0);
    let err = crate::lang::t(d.battle_replay_err);
    // written smaller to fit `room`, down to `least`
    let fit = |pen: &Pen, text: &str, ink: Ink, room: f32, least: f32| (ink.0 * room / pen.wide(text, ink).max(1.0)).clamp(least, ink.0);
    if let Some(done) = d.replay_at {
        pen.fill(r.x, r.y, r.w, r.h, 7.0, Color { a: 0.25, ..PANE });
        pen.fill(r.x, r.y, r.w * f32::from(done.min(100)) / 100.0, r.h, 7.0, Color { a: 0.30, ..colors.accent });
        pen.item(Kind::Border { rect: r, radius: 7.0, color: Color { a: 0.50, ..colors.accent }, width: 1.0 });
        pen.put(&crate::lang::fmt("补算中 {}%", &[&done.to_string()]), mid, r.y + base(h, TEXT), Align::Center, (TEXT, 600, colors.text));
    } else {
        let hover = v.hover == Some(Hit::ReplayBattle);
        pen.fill(r.x, r.y, r.w, r.h, 7.0, if hover { blend(colors.accent, colors.ground, 0.1) } else { colors.accent });
        if short && !err.is_empty() {
            let ink = (MICRO, 600, if v.prefs.dark { colors.ground } else { THEM });
            let size = fit(pen, &err, ink, r.w - 10.0, 10.0);
            pen.cut(&err, mid, r.y + base(h, size), r.w - 10.0, Align::Center, (size, ink.1, ink.2));
        } else {
            let (text, ink) = (crate::lang::t("▶ 逐秒复盘本局"), (TEXT, 600, colors.ground));
            let size = fit(pen, &text, ink, r.w - 14.0, 11.5);
            pen.cut(&text, mid, r.y + base(h, size), r.w - 14.0, Align::Center, (size, ink.1, ink.2));
        }
        pen.hit(r, Hit::ReplayBattle);
        if !short && !err.is_empty() {
            let ink = (MICRO, 600, GOLD);
            let size = fit(pen, &err, ink, r.w, 10.5);
            pen.cut(&err, mid, r.bottom() + S1 + base(16.0, MICRO), r.w, Align::Center, (size, ink.1, ink.2));
        }
    }
    replay_tip(pen, Rect::new(r.x, r.y, r.w, area.bottom() - r.y), d);
}

/// Height of a line of where the deficit comes from, and what the curve leaves free with them so that they bring no
/// scroll bar.
const WHY_LINE: f32 = 18.0;
const WHY_PAD: f32 = 4.0;
/// `parts` with " · " between them in lines of at most `room`, a part never split, and the size they are set in: 13,
/// smaller, down to 11, where the longest part asks for it. A line that goes on in the next ends in " ·"; with `apart`
/// the last part is on a line of its own that nothing leads on to.
fn wrap_parts(pen: &Pen, parts: &[String], apart: bool, room: f32) -> (Vec<String>, f32) {
    let wide = |s: &str, size| pen.wide(&format!("{s} ·"), (size, 400, WHITE));
    let widest = parts.iter().map(|p| wide(p, NOTE)).fold(room, f32::max);
    let size = (NOTE * room / widest).max(11.0);
    let mut lines: Vec<String> = Vec::new();
    for (n, part) in parts.iter().enumerate() {
        match lines.last_mut().filter(|_| !(apart && n + 1 == parts.len())) {
            Some(line) if wide(&format!("{line} · {part}"), size) <= room => *line += &format!(" · {part}"),
            Some(line) => {
                *line += " ·";
                lines.push(part.clone());
            }
            None => lines.push(part.clone()),
        }
    }
    (lines, size)
}

/// Linearly interpolates `curve`'s probability at `sec`, or `None` outside its drawn span.
fn curve_at(curve: &[(f64, f64)], sec: f64) -> Option<f64> {
    let w = curve.windows(2).find(|w| w[0].0 <= sec && sec <= w[1].0)?;
    if w[1].0 <= w[0].0 {
        return Some(w[1].1);
    }
    let t = (sec - w[0].0) / (w[1].0 - w[0].0);
    Some(w[0].1 + (w[1].1 - w[0].1) * t)
}

/// `<svg viewBox="0 -2 300 104" preserveAspectRatio="none">` in `r`, `end` seconds wide: the dashed 50% line, then the curve.
/// A dot where the chance swung: full when it rose, hollow when it fell.
fn draw_curve(pen: &mut Pen, curve: &[(f64, f64)], end: f64, r: Rect, swings: &[&Swing], colors: SummaryColors) {
    let at_y = |p: f64| r.y + ((1.0 - p.clamp(0.0, 1.0)) * 100.0 + 2.0) as f32 / 104.0 * r.h;
    let even = vec![(r.x, at_y(0.5)), (r.right(), at_y(0.5))];
    pen.item(Kind::Line { points: even, width: 1.0, color: Color { a: 0.35, ..colors.accent }, dash: Some((4.0, 4.0)) });
    let points = curve.iter().map(|(sec, p)| (r.x + (sec / end) as f32 * r.w, at_y(*p))).collect();
    pen.item(Kind::Line { points, width: 2.5, color: colors.accent, dash: None });
    for s in swings {
        if !(0.0..=end).contains(&s.to) {
            continue;
        }
        // on the line drawn, and none where it has not got to
        let Some(p) = curve_at(curve, s.to).filter(|p| p.is_finite()) else { continue };
        let rect = Rect::new(r.x + (s.to / end) as f32 * r.w - 3.5, at_y(p) - 3.5, 7.0, 7.0);
        pen.item(Kind::Fill { rect, radius: 3.5, color: if s.p1 > s.p0 { colors.accent } else { colors.ground } });
        pen.item(Kind::Border { rect, radius: 3.5, color: colors.accent, width: 1.8 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::{Flat, fixture, play};

    #[test]
    fn graphite_and_fog_match_on_wide_and_compact_battle_summaries() {
        let mut loading = fixture();
        loading.win.margin = None;
        loading.allies.players[0].pending.push("stats".into());
        let waiting = Model::default();
        let loading = Model { battle: Some(loading), ..Default::default() };
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
            for width in [480.0, 1060.0] {
                let prefs = Prefs { dark: true, dark_style, ..Default::default() };
                let v = View { tab: Tab::Roster, size: (width, PAGE_H), prefs, ..Default::default() };
                let check = |model: &Model, expected| {
                    let page = super::super::page(model, &Lists::default(), &v, &Flat);
                    assert!(page.scene.items.iter().any(|i| i.id.0 == "side-ground" &&
                        matches!(i.kind, Kind::Fill { color, .. } if color == Color::hex(expected, 1.0))),
                        "{dark_style:?} at {width}, expected {expected:#x}");
                };
                check(&waiting, 0x303030);
                check(&loading, 0x303030);
                for (mode, chance, bg) in [
                    ("pvp", 0.63, 0x0c492a), ("pvp", 0.37, 0x7a1b26), ("pvp", 0.50, 0x303030),
                    ("pve", 0.63, 0x303030), ("cooperative", 0.37, 0x303030),
                ] {
                    let battle = m.battle.as_mut().unwrap();
                    battle.mode = mode.into();
                    battle.win.margin = Some(chance);
                    check(&m, bg);
                }
            }
        }
    }

    #[test]
    fn vivid_summary_blends_selected_endpoints_without_recolouring_the_mini() {
        let m = Model { battle: Some(fixture()), ..Default::default() };
        let mut v = View { size: MINI, ..Default::default() };
        let original = mini(&m, &v, &Flat);
        for style in [DarkStyle::Graphite, DarkStyle::Fog] {
            v.prefs.dark_style = style;
            v.prefs.dark = false;
            assert_eq!(SummaryColors::new(Side::Enemy, Fx::default(), &v.prefs).ground, THEM);
            v.prefs.dark = true;
            assert_eq!(original.scene, mini(&m, &v, &Flat).scene);
            let at = |side| SummaryColors::new(Side::Enemy, Fx { side, side_from: 0x11603f, ..Default::default() }, &v.prefs);
            let (start, end) = (at(0.0), at(anim::SIDE_COLOR_D));
            assert_eq!((start.ground, start.accent), dark::battle(Side::Ally, style));
            assert_eq!((end.ground, end.accent), dark::battle(Side::Enemy, style));
            let half = anim::SIDE_COLOR_D * 0.5;
            let t = anim::ease_at(&anim::SIDE_COLOR, half, anim::SIDE_COLOR_D);
            assert_eq!(at(half).ground, blend(start.ground, end.ground, t));
            assert_eq!(at(half).accent, blend(start.accent, end.accent, t));
        }
    }

    fn swing(to: f64, p0: f64, p1: f64) -> Swing {
        Swing { to, p0, p1, causes: vec![Cause { kind: "zone".into(), account: None, ally: None, zone: Some(0), owner: None, hp: None, seen: None }], score: vec![] }
    }

    #[test]
    fn wr_m1_curve_swing_dots_snap_to_j04_curve_and_stay_in_bounds() {
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        m.curve = vec![(0.0, 0.50), (180.0, 0.25), (240.0, 0.20), (360.0, 0.35)];
        m.swings = vec![
            swing(180.0, 0.50, 0.25), // exact J04 sample: base 0.25 vs J04 0.80
            swing(240.0, 0.25, 0.20), // midpoint between 180s (0.80) and 300s (0.60) -> 0.70
            swing(350.0, 0.20, 0.35), // beyond J04 curve end (300s) -> must be skipped
            swing(-10.0, 0.50, 0.40), // negative sec -> must be skipped
        ];
        m.joint = Some(JointDisplay {
            rev: 1,
            active: true,
            p: Some(0.60),
            display_p: Some(0.60),
            opening: Some(0.50),
            // raw p is far off on purpose: the curve is drawn from display_p
            curve: vec![(0, 0, 0.10, 0.50), (180, 100, 0.10, 0.80), (300, 200, 0.10, 0.60)],
            ..Default::default()
        });
        let v = View { tab: Tab::Focus, size: (1060.0, PAGE_H), ..Default::default() };
        let p = super::super::page(&m, &Lists::default(), &v, &Flat);
        let r = p.tips.iter().find_map(|(rect, key)| (*key == "curve").then_some(*rect)).expect("curve rect");
        let at_y = |prob: f64| r.y + ((1.0 - prob) * 100.0 + 2.0) as f32 / 104.0 * r.h;
        let dots: Vec<(f32, f32)> = p
            .scene
            .items
            .iter()
            .filter_map(|i| match i.kind {
                Kind::Border { rect, .. } if i.id.0 == "curve" => Some((rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)),
                _ => None,
            })
            .collect();
        assert_eq!(dots.len(), 2, "out-of-bounds swings must be skipped: {dots:?}");
        for &(cx, cy) in &dots {
            assert!(cx >= r.x - 0.5 && cx <= r.right() + 0.5 && cy >= r.y - 0.5 && cy <= r.bottom() + 0.5, "dot ({cx}, {cy}) outside curve rect {r:?}");
        }
        assert!((dots[0].1 - at_y(0.80)).abs() < 0.5, "dot 0 must snap to J04 0.80 ({}), got {}", at_y(0.80), dots[0].1);
        assert!((dots[1].1 - at_y(0.70)).abs() < 0.5, "dot 1 must interpolate J04 0.70 ({}), got {}", at_y(0.70), dots[1].1);

        // J04 curve starting late at 120s must not plot an earlier swing at 60s
        m.joint.as_mut().unwrap().curve = vec![(120, 0, 0.60, 0.60), (240, 100, 0.80, 0.80)];
        m.swings = vec![swing(60.0, 0.50, 0.40), swing(180.0, 0.40, 0.55)];
        let p_late = super::super::page(&m, &Lists::default(), &v, &Flat);
        let late_dots: Vec<_> = p_late.scene.items.iter().filter(|i| i.id.0 == "curve" && matches!(i.kind, Kind::Border { .. })).collect();
        assert_eq!(late_dots.len(), 1, "swing before J04 curve start must be skipped");

        // the original model's curve: the same, a dot is on the line whatever chance its swing says
        m.joint = None;
        m.curve = vec![(0.0, 0.50), (200.0, 0.60)];
        m.swings = vec![swing(-5.0, 0.50, 0.45), swing(150.0, 0.50, 0.75), swing(260.0, 0.75, 0.85)];
        let p_base = super::super::page(&m, &Lists::default(), &v, &Flat);
        let r_base = p_base.tips.iter().find_map(|(rect, key)| (*key == "curve").then_some(*rect)).expect("base curve rect");
        let base_at_y = |prob: f64| r_base.y + ((1.0 - prob) * 100.0 + 2.0) as f32 / 104.0 * r_base.h;
        let base_dots: Vec<(f32, f32)> = p_base
            .scene
            .items
            .iter()
            .filter_map(|i| match i.kind {
                Kind::Border { rect, .. } if i.id.0 == "curve" => Some((rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)),
                _ => None,
            })
            .collect();
        assert_eq!(base_dots.len(), 1, "non-J04 out-of-bounds swings must be skipped: {base_dots:?}");
        assert!((base_dots[0].1 - base_at_y(0.575)).abs() < 0.5, "off the line: {base_dots:?}");
    }

    fn page_texts(p: &Page) -> Vec<&str> {
        p.scene
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                Kind::Text { text, .. } | Kind::Styled { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn wr_l1_ended_before_two_minutes_keeps_forecast_title_lean_and_figure_consistent() {
        let texts = page_texts;
        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        let f = m.frame.as_mut().unwrap();
        (f.sec, f.p, f.own) = (
            Some(60.0),
            Some(0.42),
            Some(Own { with: 0.58, without: 0.38, target: 1e5, dealt: 0.0, division: false, even: Some(1.5e5), sure: None, credit: 0.0 }),
        );
        m.pre = Some(0.58);
        m.ended = true;
        m.joint = Some(JointDisplay { rev: 1, active: true, opening: Some(0.64), p: Some(0.79), display_p: Some(0.81), ..Default::default() });

        let wide = View { tab: Tab::Focus, size: (1060.0, PAGE_H), ..Default::default() };
        let narrow = View { tab: Tab::Focus, size: (840.0, PAGE_H), ..Default::default() };
        let small_v = View { size: MINI, ..Default::default() };

        let p = super::super::page(&m, &Lists::default(), &wide, &Flat);
        let t = texts(&p);
        assert!(["开局预判胜率", "58%", "已结束", "分房", "−24"].iter().all(|w| t.contains(w)), "{t:?}");
        assert!(!t.contains(&"81%") && !t.contains(&"实时胜率"), "must not mix J04 live p into forecast header: {t:?}");
        assert!(p.tips.iter().any(|(_, k)| *k == "forecast") && !p.tips.iter().any(|(_, k)| *k == "chance"), "{:?}", p.tips);
        let pc = super::super::page(&m, &Lists::default(), &narrow, &Flat);
        let tc = texts(&pc);
        assert!(["58%", "已结束", "分房", "−24"].iter().all(|w| tc.contains(w)) && !tc.contains(&"81%"), "{tc:?}");
        let pm = mini(&m, &small_v, &Flat);
        let tm = texts(&pm);
        assert!(tm.contains(&"58%") && tm.contains(&"已结束") && !tm.contains(&"81%"), "{tm:?}");

        // J04 inactive, ended before 2:00: headline stays on base forecast (58%), not frame.p (42%)
        m.joint = None;
        let p_base = super::super::page(&m, &Lists::default(), &wide, &Flat);
        let tb = texts(&p_base);
        assert!(["开局预判胜率", "58%", "已结束", "分房", "−24"].iter().all(|w| tb.contains(w)) && !tb.contains(&"42%"), "{tb:?}");
        assert!(p_base.tips.iter().any(|(_, k)| *k == "forecast"), "{:?}", p_base.tips);
        let pbc = super::super::page(&m, &Lists::default(), &narrow, &Flat);
        let tbc = texts(&pbc);
        assert!(["58%", "已结束", "分房", "−24"].iter().all(|w| tbc.contains(w)) && !tbc.contains(&"42%"), "{tbc:?}");

        let parts = crate::battle::OpeningParts { p: 0.18, joint: true, ..Default::default() };
        m.joint = Some(JointDisplay { parts: Some(parts), ..Default::default() });
        let tip = why(&m, "forecast").unwrap();
        assert!(tip.title.contains("18%") && !format!("{:?}", tip.pairs).contains("修正"), "{:?}", tip.pairs);
        assert_eq!(tip.note, Some("分房和胜率贡献按开局阵容基准算")); // user's plan, 2026-12-25: nobody adds up two models
        assert!(why(&m, "chance").unwrap().title.contains("18%"));

        // Ended at >= 2:00 with J04 active: headline, title, lean, tooltip switch together to live (81%)
        m.frame.as_mut().unwrap().sec = Some(180.0);
        m.joint = Some(JointDisplay { rev: 1, active: true, opening: Some(0.64), p: Some(0.79), display_p: Some(0.81), curve: vec![(180, 0, 0.79, 0.81)], ..Default::default() });
        let p_live = super::super::page(&m, &Lists::default(), &wide, &Flat);
        let tl = texts(&p_live);
        assert!(["实时胜率", "81%", "已结束"].iter().all(|w| tl.contains(w)), "{tl:?}");
        assert!(!tl.contains(&"79%"), "the readout shows display_p, never the raw p: {tl:?}");
        assert!(!tl.contains(&"开局预判胜率") && !tl.contains(&"64%") && !tl.contains(&"分房"), "{tl:?}");
        assert!(p_live.tips.iter().any(|(_, k)| *k == "chance") && !p_live.tips.iter().any(|(_, k)| *k == "forecast"), "{:?}", p_live.tips);
    }

    #[test]
    fn wr_l2_mini_mates_show_d19_estimate_when_not_exact() {
        use crate::view::tests::written;
        use radar_core::live::divisions as div;
        let has = |t: &[String], what: &str| t.iter().any(|t| t == what);

        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        let id = |p: &Player| -> i64 { p.account_id.as_ref().unwrap().parse().unwrap() };
        let allies = &m.battle.as_ref().unwrap().allies.players;
        let me_id = id(allies.iter().find(|p| p.is_self).unwrap());
        let mut others = allies.iter().filter(|p| !p.is_self);
        let (mate1_id, mate2_id) = (id(others.next().unwrap()), id(others.next().unwrap()));
        m.frame.as_mut().unwrap().divisions =
            vec![div::Division { ally: true, accounts: vec![me_id, mate1_id, mate2_id], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
        m.did = vec![
            PlayerNow { account: mate1_id, damage: 5_000.0, exact: false, band: Some(0), ..Default::default() },
            PlayerNow { account: mate2_id, damage: 81_000.0, exact: true, band: Some(5), ..Default::default() },
        ];
        m.joint = Some(JointDisplay {
            rev: 1,
            active: true,
            p: Some(0.60),
            opening: Some(0.55),
            damage_est: vec![(mate1_id, 42_000), (mate2_id, 99_000)],
            ..Default::default()
        });
        let bands = [Some(Band::Mate1), Some(Band::Mate2), None, None, None, None, None];
        let view_for = |lang| View { size: mini_size(&bands), prefs: Prefs { lang, mini: bands, ..Default::default() }, ..Default::default() };

        // Zh: !exact mate uses D19 ≈4.2w without red observed-damage pill; exact mate keeps 8.1w
        let p_zh = mini(&m, &view_for(Lang::Zh), &Flat);
        let t_zh = written(&p_zh);
        assert!(has(&t_zh, "≈4.2w") && !has(&t_zh, "≈0.5w"), "non-exact mate must show D19 estimate: {t_zh:?}");
        assert!(has(&t_zh, "8.1w") && !has(&t_zh, "≈9.9w"), "exact mate must stay unchanged: {t_zh:?}");
        let red_pill = p_zh.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, rect, .. } if color == Color::hex(0xcf3030, 1.0) && rect.w == 62.0));
        assert!(!red_pill, "D19 estimate must not wear observed-damage band pill");

        // En and Ja: use ≈42k (no Chinese w), exact mate keeps 81k
        for lang in [Lang::En, Lang::Ja] {
            let p_l = mini(&m, &view_for(lang), &Flat);
            let t_l = written(&p_l);
            assert!(has(&t_l, "≈42k") && !has(&t_l, "≈4.2w") && !has(&t_l, "≈5k"), "{lang:?}: {t_l:?}");
            assert!(has(&t_l, "81k") && !has(&t_l, "≈99k"), "{lang:?}: {t_l:?}");
        }

        // Sunk !exact mate keeps SUNK pill with D19 estimate text
        m.did[0].sunk = Some(240.0);
        let p_sunk = mini(&m, &view_for(Lang::Zh), &Flat);
        let t_sunk = written(&p_sunk);
        assert!(has(&t_sunk, "≈4.2w") && !has(&t_sunk, "≈0.5w"), "sunk !exact mate must show D19 estimate: {t_sunk:?}");
        assert!(p_sunk.scene.items.iter().any(|i| matches!(i.kind, Kind::Fill { color, rect, .. } if color == roster::SUNK && rect.w == 62.0)));

        // Stopping D19 falls back immediately to observed damage
        m.did[0].sunk = None;
        m.joint.as_mut().unwrap().d19_stop = Some("boundary".into());
        let p_stop = mini(&m, &view_for(Lang::Zh), &Flat);
        let t_stop = written(&p_stop);
        assert!(has(&t_stop, "≈0.5w") && !has(&t_stop, "≈4.2w"), "stopped D19 must fall back to observed damage: {t_stop:?}");

        crate::lang::set(Lang::Zh);
    }

    /// User, 2026-12-23: "直接恢复颜色", of the battles that are over; while one runs a sunk mate's block stays grey.
    #[test]
    fn a_sunk_mates_block_gets_its_colour_back_once_the_battle_is_over() {
        use radar_core::live::divisions as div;

        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        let id = |p: &Player| -> i64 { p.account_id.as_ref().unwrap().parse().unwrap() };
        let allies = &m.battle.as_ref().unwrap().allies.players;
        let me = id(allies.iter().find(|p| p.is_self).unwrap());
        let mates: Vec<i64> = allies.iter().filter(|p| !p.is_self).take(2).map(id).collect();
        let accounts = vec![me, mates[0], mates[1]];
        m.frame.as_mut().unwrap().divisions = vec![div::Division { ally: true, accounts, points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
        let bands = [Some(Band::Mate1), Some(Band::Mate2), None, None, None, None, None];
        let v = View { size: mini_size(&bands), prefs: Prefs { mini: bands, ..Default::default() }, ..Default::default() };
        // all but the names, which stay faded: the grounds and the figures
        let blocks = |m: &Model| -> Vec<Kind<Style>> {
            let p = mini(m, &v, &Flat);
            let kinds = p.scene.items.into_iter().map(|i| i.kind);
            kinds.filter(|k| matches!(k, Kind::Fill { rect, .. } | Kind::Image { rect, .. } if rect.w == 62.0) || matches!(k, Kind::Text { text, .. } if text.ends_with('w'))).collect()
        };
        let greys = |k: &[Kind<Style>]| k.iter().filter(|k| matches!(k, Kind::Fill { color, .. } if *color == roster::SUNK)).count();
        let faded = |m: &Model| mini(m, &v, &Flat).scene.items.iter().filter(|i| matches!(i.kind, Kind::Text { color, size: 15.0, .. } if color == Color { a: 0.55, ..WHITE })).count();
        // a band, the picture of the top one, no band, 战犯 (the mini panel has no word for it: his band)
        let blame = Some((500.0, 60_000.0));
        for (one, two) in [((Some(3), None), (Some(7), None)), ((None, None), (Some(0), blame))] {
            let now = |account, (band, blame), sunk| PlayerNow { account, damage: 81_000.0, exact: true, band, blame, sunk, ..Default::default() };
            let did = |sunk| vec![now(mates[0], one, sunk), now(mates[1], two, sunk)];
            (m.ended, m.past, m.did) = (false, None, did(Some(240.0)));
            assert_eq!(greys(&blocks(&m)), 2, "running");
            for (ended, past) in [(true, None), (false, Some((None, Some(600.0))))] {
                (m.ended, m.past, m.did) = (ended, past, did(None));
                let alive = blocks(&m);
                m.did = did(Some(240.0));
                assert_eq!((blocks(&m), greys(&alive), faded(&m)), (alive, 0, 2), "ended {ended}, past {past:?}");
            }
        }
    }

    #[test]
    fn standing_wr_impact_and_goal_labels_never_collide_with_figure() {
        struct LangReset;
        impl Drop for LangReset {
            fn drop(&mut self) {
                crate::lang::set(Lang::Zh);
            }
        }
        let _reset = LangReset;

        fn side_texts(p: &Page) -> Vec<(&str, f32, f32, Align, f32, u16)> {
            p.scene
                .items
                .iter()
                .filter(|i| i.id.0 == "side" || i.id.0 == "side-low")
                .filter_map(|i| match &i.kind {
                    Kind::Text { text, x, y, align, size, weight, .. } => Some((text.as_str(), *x, *y + 0.3806 * *size, *align, *size, *weight)),
                    _ => None,
                })
                .collect()
        }
        fn measure_w(tm: &dyn TextMeasure, s: &str, size: f32, weight: u16) -> f32 {
            tm.width(s, Style::face(Font::Ui), size, weight)
        }

        let mut m = Model { battle: Some(fixture()), ..Default::default() };
        play(&mut m);
        m.joint = None;
        m.did.clear();
        m.curve.clear();

        // 1. All 4 languages at 840x720: My/Div WR Impact with +10.0 and −20.0 keep >= 8 DIP gap and never ellipsize.
        for (lang, solo_lbl, div_lbl) in [
            (Lang::Zh, "我的胜率贡献", "车队胜率贡献"),
            (Lang::Tw, "我的勝率貢獻", "車隊勝率貢獻"),
            (Lang::En, "My WR Impact", "Div WR Impact"),
            (Lang::Ja, "自分の勝率貢献", "分隊の勝率貢献"),
        ] {
            let v = View { tab: Tab::Focus, size: (840.0, 720.0), prefs: Prefs { lang, ..Default::default() }, ..Default::default() };
            for division in [false, true] {
                let want_lbl = if division { div_lbl } else { solo_lbl };
                for (with, without, want_fig) in [(0.60, 0.50, "+10.0"), (0.30, 0.50, "−20.0")] {
                    let f = m.frame.as_mut().unwrap();
                    (f.sec, f.p, f.own) = (
                        Some(180.0),
                        Some(0.50),
                        Some(Own { with, without, target: 1e5, dealt: 0.0, division, even: Some(1.5e5), sure: Some(2.6e5), credit: 0.0 }),
                    );
                    let p = super::super::page(&m, &Lists::default(), &v, &Flat);
                    let items = side_texts(&p);
                    let fig = items
                        .iter()
                        .copied()
                        .find(|&(t, x, _, a, _, _)| a == Align::Right && (x - (SIDE - 20.0)).abs() < 0.5 && t == want_fig)
                        .unwrap_or_else(|| panic!("{lang:?} div={division} {want_fig}: figure missing in {items:?}"));
                    let lbl = items
                        .iter()
                        .copied()
                        .find(|&(_, x, base, a, _, _)| a == Align::Left && (x - 20.0).abs() < 0.5 && (base - fig.2).abs() < 0.5)
                        .unwrap_or_else(|| panic!("{lang:?} div={division} {want_fig}: label missing in {items:?}"));
                    let lbl_right = lbl.1 + measure_w(&Flat, lbl.0, lbl.4, lbl.5);
                    let fig_left = fig.1 - measure_w(&Flat, fig.0, fig.4, fig.5);
                    assert!(
                        lbl_right + 8.0 <= fig_left + 1e-3,
                        "{lang:?} div={division} {want_fig}: label {:?} right {lbl_right} + 8 > figure left {fig_left}",
                        lbl.0
                    );
                    assert_eq!(lbl.0, want_lbl, "{lang:?} div={division} {want_fig}: unexpected truncation");
                    assert!(!lbl.0.contains('…'), "{lang:?} div={division} {want_fig}: must not ellipsize {:?}", lbl.0);
                }
            }
        }

        // 2. Non-linear glyph metrics (like DirectWrite hinting/kerning): iterative shrink keeps full En labels without colliding.
        struct NonLinear;
        impl TextMeasure for NonLinear {
            fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
                if text.is_empty() { 0.0 } else { Flat.width(text, face, size, weight) * 1.12 + 3.0 }
            }
        }
        let v_en = View { tab: Tab::Focus, size: (840.0, 720.0), prefs: Prefs { lang: Lang::En, ..Default::default() }, ..Default::default() };
        for (division, want_lbl) in [(false, "My WR Impact"), (true, "Div WR Impact")] {
            for (with, without, want_fig) in [(0.60, 0.50, "+10.0"), (0.30, 0.50, "−20.0")] {
                let f = m.frame.as_mut().unwrap();
                (f.sec, f.p, f.own) = (
                    Some(180.0),
                    Some(0.50),
                    Some(Own { with, without, target: 1e5, dealt: 0.0, division, even: Some(1.5e5), sure: Some(2.6e5), credit: 0.0 }),
                );
                let p = super::super::page(&m, &Lists::default(), &v_en, &NonLinear);
                let items = side_texts(&p);
                let fig = items
                    .iter()
                    .copied()
                    .find(|&(t, x, _, a, _, _)| a == Align::Right && (x - (SIDE - 20.0)).abs() < 0.5 && t == want_fig)
                    .expect("non-linear figure");
                let lbl = items
                    .iter()
                    .copied()
                    .find(|&(_, x, base, a, _, _)| a == Align::Left && (x - 20.0).abs() < 0.5 && (base - fig.2).abs() < 0.5)
                    .expect("non-linear label");
                let lbl_right = lbl.1 + measure_w(&NonLinear, lbl.0, lbl.4, lbl.5);
                let fig_left = fig.1 - measure_w(&NonLinear, fig.0, fig.4, fig.5);
                assert!(lbl_right + 8.0 <= fig_left + 1e-3, "NonLinear {want_lbl} {want_fig}: {lbl_right} + 8 > {fig_left}");
                assert_eq!(lbl.0, want_lbl, "NonLinear {want_lbl} {want_fig}: should shrink cleanly without ellipsis");
            }
        }

        // 3. Extremely cramped room (beyond 11px floor): pen.ell clips both plain and aside-bearing labels without colliding.
        struct Cramped;
        impl TextMeasure for Cramped {
            fn width(&self, text: &str, face: Face, size: f32, weight: u16) -> f32 {
                if weight >= 600 && size >= 20.0 { 110.0 } else { Flat.width(text, face, size, weight) }
            }
        }
        m.pre = Some(0.25);
        let f = m.frame.as_mut().unwrap();
        (f.sec, f.p, f.own) = (
            Some(180.0),
            Some(0.25),
            Some(Own { with: 0.45, without: 0.35, target: 1e5, dealt: 2e5, division: true, even: Some(1.5e5), sure: None, credit: 0.0 }),
        );
        for lang in [Lang::En, Lang::Ja] {
            let v = View { tab: Tab::Focus, size: (840.0, 720.0), prefs: Prefs { lang, ..Default::default() }, ..Default::default() };
            let p = super::super::page(&m, &Lists::default(), &v, &Cramped);
            let items = side_texts(&p);
            // Plain line (Div WR Impact vs +10.0)
            let fig = items
                .iter()
                .copied()
                .find(|&(t, x, _, a, _, _)| a == Align::Right && (x - (SIDE - 20.0)).abs() < 0.5 && t == "+10.0")
                .unwrap_or_else(|| panic!("Cramped {lang:?}: +10.0 missing in {items:?}"));
            let lbl = items
                .iter()
                .copied()
                .find(|&(_, x, base, a, _, _)| a == Align::Left && (x - 20.0).abs() < 0.5 && (base - fig.2).abs() < 0.5)
                .unwrap_or_else(|| panic!("Cramped {lang:?}: share label missing in {items:?}"));
            let lbl_right = lbl.1 + measure_w(&Cramped, lbl.0, lbl.4, lbl.5);
            let fig_left = fig.1 - measure_w(&Cramped, fig.0, fig.4, fig.5);
            assert!(lbl.0.ends_with('…') && (lbl.4 - 11.0).abs() < 1e-3, "Cramped {lang:?}: expected 11px ellipsis, got {lbl:?}");
            assert!(lbl_right + 8.0 <= fig_left + 1e-3, "Cramped {lang:?}: share {lbl_right} + 8 > {fig_left}");

            // Aside-bearing goal line (Opening 50/50 + goal met vs 133%)
            let gfig = items
                .iter()
                .copied()
                .find(|&(t, x, _, a, _, _)| a == Align::Right && (x - (SIDE - 20.0)).abs() < 0.5 && t == "133%")
                .unwrap_or_else(|| panic!("Cramped {lang:?}: 133% missing in {items:?}"));
            let glbl = items
                .iter()
                .copied()
                .find(|&(_, x, base, a, _, _)| a == Align::Left && (x - 20.0).abs() < 0.5 && (gfig.2 - 11.0..=gfig.2 - 7.0).contains(&base))
                .unwrap_or_else(|| panic!("Cramped {lang:?}: goal label missing in {items:?}"));
            let gaside = items
                .iter()
                .copied()
                .find(|&(_, x, base, a, _, _)| a == Align::Left && (x - 20.0).abs() < 0.5 && (gfig.2 + 2.0..=gfig.2 + 6.0).contains(&base))
                .unwrap_or_else(|| panic!("Cramped {lang:?}: goal aside missing in {items:?}"));
            let gfig_left = gfig.1 - measure_w(&Cramped, gfig.0, gfig.4, gfig.5);
            let glbl_right = glbl.1 + measure_w(&Cramped, glbl.0, glbl.4, glbl.5);
            let gaside_right = gaside.1 + measure_w(&Cramped, gaside.0, gaside.4, gaside.5);
            assert!(glbl.0.ends_with('…') && (glbl.4 - 11.0).abs() < 1e-3, "Cramped {lang:?}: expected clipped goal label, got {glbl:?}");
            assert!(glbl_right + 8.0 <= gfig_left + 1e-3, "Cramped {lang:?}: goal label {glbl_right} + 8 > {gfig_left}");
            assert!(gaside_right + 8.0 <= gfig_left + 1e-3, "Cramped {lang:?}: goal aside {gaside_right} + 8 > {gfig_left}");
        }
    }
}
