//! 战绩, drawn with the right pane's `Pen`; 历史 is in history.rs, what both share in parts.rs. Every size and colour
use super::parts::*;
use super::*;
use crate::recent::{Answer, Card, Group};
mod period;
mod trend;

/// The period the server returned controls this choice, including on sparse accounts.
pub(crate) const DAILY_LIMIT: u16 = 14;

pub(crate) const DAYS_PER_PAGE: usize = 7;


/// What /recent said last, and whether asking again failed since.
pub struct Got {
    pub answer: Answer,
    pub down: bool,
}

/// What the pages beside the battle are drawn from.
#[derive(Clone, Copy, Default)]
pub struct Lists<'a> {
    pub goals: &'a recent::goals::Goals,
    pub history: Option<&'a [Past]>,
    pub recent: Option<&'a Got>,
    /// The recording player's name, for the day list. With several accounts it has the switch between them instead.
    pub me: Option<&'a str>,
    /// The game installs found, for 设置, and which one the server follows.
    pub games: &'a [GameRow],
    pub game: Option<usize>,
    /// Why the folder picked by hand was not taken; empty when there is nothing to say.
    pub game_pick: &'a str,
    /// What 导出数据 and 导入数据 say on their right: that one is running, or how the last one went; empty before any.
    pub backup: [&'a str; 2],
    /// How the last 导出诊断日志 went; empty before any.
    pub log_note: &'a str,
    /// The newer release found, for 设置 and the window about it.
    pub release: Option<&'a crate::update::Release>,
    /// 录像回放 (实验): the replayed battle on show, and what its row in 设置 says (that one is being prepared, or why
    /// the last one failed; empty before any).
    pub playback: Option<&'a Playback>,
    pub replay: &'a str,
    /// How much of it is prepared, in percent: a bar beside the words.
    pub replay_at: Option<u8>,
    /// Why the battle on show could not be replayed from its own button; empty = it was not tried, or did open.
    pub battle_replay_err: &'a str,
    /// the last one went; empty before any.
    pub notes: Option<&'a radar_core::notes::Notes>,
    pub contacts: &'a str,
    pub watchlist: &'a str,
    /// The groups read from the game and not yet put on, to pick from; the folder the mod would go into, said in the
    /// window that asks.
    pub found: &'a [radar_core::notes::Group],
    pub found_targets: &'a [String],
    pub mod_at: &'a str,
    /// 主播模式's friends mod, for its row in 设置: none while the switch is off.
    pub friends: Option<radar_core::streamer::Link>,
    /// That mod in some build of the game, 主播模式's or 小本本's: 删除 mod beside 主播模式.
    pub mod_in: bool,
    /// 删除 mod failed (the game holding the folder, most likely): said in red in its row.
    pub drop_failed: bool,
    /// 小本本's open foldable sections (by key: `Some(tag)` or `None` for 未贴标签), opened person `(section, account)`,
    /// and the full tag pending deletion when `View::mod_ask == Some(Ask::DropTag)`.
    pub book_open: &'a [Option<String>],
    pub book: Option<&'a (BookSec, u64)>,
    pub drop_tag: Option<&'a str>,
    /// Whom the right-click menu over 阵容 is about, while it is open.
    pub quick: Option<&'a super::Quick>,
    /// Whether the release's first answering line is GitHub itself (line 0).
    pub from_github: bool,
    /// Overrides `crate::update::running()` for offscreen shots and tests.
    pub running: Option<&'a str>,
    /// 帮助和反馈: feedback card state when on the help tab.
    pub feedback: Option<FeedbackView<'a>>,
    /// Author replies cached locally (`feedback-replies.json`), newest first.
    pub replies: &'a [AuthorReplyView],
    /// Cached `history::hist_rows` so `history` and `mode_segments` don't clone/sort every frame.
    pub hist_days: Option<&'a [(String, Vec<history::Entry>)]>,
    /// Cached `notebook::BookIndex` so 小本本 avoids per-frame sorting, filtering and row-height scanning.
    pub(crate) book_index: Option<&'a notebook::BookIndex>,
}

/// Outcome of the last feedback send, shown in place inside the feedback card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FeedbackStatus {
    #[default]
    Idle,
    Sending,
    Sent(String),
    OverQuota,
    Failed(String),
}

/// Borrowed view state for the feedback card on the help page.
#[derive(Clone, Copy, Debug)]
pub struct FeedbackView<'a> {
    pub open: bool,
    pub draft: &'a str,
    pub remaining: usize,
    pub status: &'a FeedbackStatus,
}

/// One author reply as shown in the reply modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorReplyView {
    pub id: String,
    pub rev: u32,
    pub text: String,
    pub replied_at_utc: String,
    pub orig_text: Option<String>,
    pub unread: bool,
    /// Highlighted as newly read during the modal open session that cleared its unread alert.
    pub just_read: bool,
}

/// An install as 设置 lists it: its folder, and where it was found and when it was last played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameRow {
    pub path: String,
    pub note: String,
}

/// Segments shown in the mode switch on 战绩: modes with battles in the selected period.
pub(crate) fn stats_mode_segments(a: &Answer) -> Vec<(recent::BattleMode, usize)> {
    let mut segments: Vec<_> = recent::BattleMode::ALL
        .into_iter()
        .filter_map(|m| {
            let s = a.summary_for(m.key()).filter(|s| !s.days.is_empty())?;
            let n = s.window()?.total.battles as usize;
            (n > 0).then_some((m, n))
        })
        .collect();
    // Older random battles and career goals remain accessible in a ranked-only week.
    if !segments.is_empty() && !segments.iter().any(|(m, _)| *m == recent::BattleMode::Pvp)
        && a.personal(false).is_some()
    {
        segments.insert(0, (recent::BattleMode::Pvp, 0));
    }
    segments
}

/// The 战绩 page under the tab bar, its top at `y`. Returns its bottom.
pub(super) fn page(pen: &mut Pen, d: &Lists, v: &View, y: f32) -> f32 {
    let Some(got) = d.recent else { return y };
    let a = &got.answer;
    let segments = stats_mode_segments(a);
    let mode = super::history::active_mode(v.mode, &segments);
    let clan = mode == recent::BattleMode::Clan;
    let (y, card_gap) = if segments.len() >= 2 {
        (mode_switch(pen, &segments, mode, v, pen.pane.0, y + S3, pen.pane.1 - pen.pane.0), S2)
    } else {
        (y, S3)
    };
    let y = if mode == recent::BattleMode::Pvp || segments.is_empty() {
        super::personal::panel(pen, a, v, y)
    } else { y };
    let summary = a.summary_for(mode.key());
    let period = summary.and_then(recent::Summary::window);
    let (Some(summary), Some(period), false) = (summary, period, summary.is_none_or(|s| s.days.is_empty())) else {
        // The range picker must remain reachable when the current range is empty, as the way back from an account
        // without battles in it: there is no day list to have them.
        let (x, right) = pen.edges();
        let (label, c) = (recent::place(None, a.window_days()), y + S3 + LH / 2.0);
        period::trigger(pen, v, &label, x, c, 132.0, BODY);
        if let Some(who) = account_label(a) {
            account_switch(pen, v, &who, x + 144.0, c, right - x - 144.0);
        }
        let y = y + S3 + LH + S2;
        let y = y + period::picker(pen, v, a.window_days(), x, y, right - x);
        let y = notice(pen, got, y);
        let y = if (mode == recent::BattleMode::Pvp || segments.is_empty()) && let Some(p) = a.personal(v.stats.personal_local) {
            super::personal::performance(pen, &p, d.goals, &a.summary, v, y)
        } else { y };
        // the first read of old replays is not "no battles yet"
        return if a.syncing || a.import.is_some() { y } else { empty(pen, mode, y, a.window_days()) };
    };
    let mut y = day_list(pen, d, a, summary, period, mode, v, y + card_gap);
    if mode == recent::BattleMode::Ranked {
        let (left, right) = pen.edges();
        pen.ell("排位为未开发功能，可能不准", left, y + S2 + base(LH_NOTE, NOTE), right - left, Align::Left, (NOTE, 400, Color::hex(0x9a6b00, 1.0)));
        y += S2 + LH_NOTE;
    }
    y = notice(pen, got, y);
    let shown = v.stats.shown.and_then(|k| summary.days.get_key_value(k.as_str()));
    let (day, card) = shown.map_or((None, period), |(k, c)| (Some(k.as_str()), c));
    let logged = if day.is_some() { super::history::logged_map(d) } else { HashMap::new() };
    // the old day fades, then the new one comes in block by block
    let fx = v.fx;
    let out = if v.stats.shown != v.stats.day && fx.out < anim::DAY_OUT_D {
        1.0 - anim::ease_at(&anim::DAY_OUT, fx.out, anim::DAY_OUT_D)
    } else {
        1.0
    };
    let block = |pen: &mut Pen, i: usize, draw: &mut dyn FnMut(&mut Pen) -> f32| {
        let mut bottom = 0.0;
        let t = anim::ease_at(&anim::DATA_CARD, fx.enter - 0.03 * i as f32, anim::DATA_CARD_D);
        pen.with_group(0.0, 8.0 * (1.0 - t), 1.0, (0.0, 0.0), out * t, |pen| {
            bottom = draw(pen);
        });
        bottom
    };
    y = block(pen, 0, &mut |pen| summary_block(pen, a, card, day.is_some(), clan, v, y));
    y = block(pen, 1, &mut |pen| {
        if day.is_none() && mode == recent::BattleMode::Pvp
            && let Some(p) = a.personal(v.stats.personal_local)
        {
            // The personal presets cannot represent arbitrary server windows or monthly trends.
            let days = a.window_days();
            let same_daily = days <= DAILY_LIMIT && !v.stats.performance_pr
                && days == u16::from(v.stats.personal_days.unwrap_or(7));
            let y = if days != recent::DEFAULT_DAYS && !same_daily {
                chart(pen, a, summary, card, day, clan, &logged, v, y)
            } else { y };
            super::personal::performance(pen, &p, d.goals, summary, v, y)
        } else {
            chart(pen, a, summary, card, day, clan, &logged, v, y)
        }
    });
    if day.is_some() {
        y = block(pen, 2, &mut |pen| rows_table(pen, a, card, day, mode, &logged, v, y));
    }
    y = block(pen, 3, &mut |pen| division(pen, card, day, a.window_days(), clan, v, y));
    y = block(pen, 4, &mut |pen| ships_table(pen, a, card, day, clan, v, y));
    // what all the records say of the user: under the random battle total, not under one day or other modes
    if day.is_none() && mode == recent::BattleMode::Pvp { block(pen, 5, &mut |pen| super::review::portrait(pen, a, v, y)) } else { y }
}

/// No battles yet: one card.
fn empty(pen: &mut Pen, mode: recent::BattleMode, y: f32, days: u16) -> f32 {
    let (left, right) = pen.pane;
    let (top, h) = (y + S3, S4 + LH + S4);
    pen.fill(left, top, right - left, h, RADIUS, WHITE);
    let msg = if days == recent::DEFAULT_DAYS { recent::empty_for(mode) } else { "所选时段没有对局，试试更长的时间。" };
    pen.ell(msg, left + INSET, top + S4 + base(LH, TEXT), right - left - 2.0 * INSET, Align::Left, (TEXT, 400, MUTE));
    top + h
}

/// One row per active day, the selected total on top; the day picked has a marker that slides.
fn day_list(pen: &mut Pen, d: &Lists, a: &Answer, summary: &recent::Summary, period: &Card, mode: recent::BattleMode, v: &View, top: f32) -> f32 {
    let narrow = narrowest(cq(v));
    let clan = mode == recent::BattleMode::Clan;
    let cols: &[f32] = match (clan, narrow) {
        (true, true) => &[92.0, 48.0, 0.0, 70.0, 72.0],
        (true, false) => &[94.0, 48.0, 0.0, 76.0, 78.0],
        (false, true) => &[84.0, 42.0, 0.0, 70.0, 70.0, 50.0],
        (false, false) => &[94.0, 48.0, 0.0, 76.0, 76.0, 54.0],
    };
    let (left, right) = pen.pane;
    let detailed = a.window_days() <= DAILY_LIMIT;
    let pages = if detailed { summary.days.len().div_ceil(DAYS_PER_PAGE) } else { 1 };
    let page = v.stats.day_page.min(pages.saturating_sub(1));
    let mut keys = vec![None];
    if detailed {
        keys.extend(summary.days.keys().rev().skip(page * DAYS_PER_PAGE).take(DAYS_PER_PAGE).map(Some));
    } else if let Some(day) = v.stats.day.or(v.stats.shown)
        && let Some((key, _)) = summary.days.get_key_value(day.as_str())
    {
        // History can open a specific day even when the overview is grouped.
        keys.push(Some(key));
    }
    let bg = pen.card(top);
    let extra = period::picker(pen, v, a.window_days(), left + INSET, top + 72.0, right - left - 2.0 * INSET);
    let footer = top + 32.0 + 40.0 * keys.len() as f32 + extra;
    let height = footer - top + if pages > 1 { 34.0 } else { 0.0 };
    let frame = Rect::new(left, top, right - left, height);
    pen.grow(bg, height);
    if pages > 1 { period::pager(pen, v, page, pages, footer); }
    let mut col = grid(left + INSET, right - INSET, cols, 0.0);
    if !detailed {
        // Leave the arrow visible beside a three-digit period and a four-digit count.
        let spare = (col[2].1 - col[2].0 - 72.0).clamp(0.0, 42.0);
        col[1].1 += spare;
        col[2].0 += spare;
    }
    let today = today(a);
    // the marker, under the rows
    let picked = keys.iter().position(|k| k.map(|k| Day::of(k)) == v.stats.day).unwrap_or(0) as f32;
    let at = v.fx.marker_from + (picked - v.fx.marker_from) * anim::ease_at(&anim::DAY_MARKER, v.fx.marker, anim::DAY_MARKER_D);
    let at = if v.stats.period_open { picked } else { at };
    // The picker occupies the space below the total; the marker tracks row units.
    let at = if at > 0.0 { at + extra / 40.0 } else { at };
    pen.item(Kind::PushClip { rect: frame, radius: RADIUS });
    pen.fill(left, top + 32.0 + 40.0 * at, frame.w, 40.0, 0.0, if v.prefs.neutral_dark() { dark::SELECTED } else { MARK });
    pen.fill(left, top + 32.0 + 40.0 * at, 3.0, 40.0, 0.0, INK);
    pen.item(Kind::PopClip);
    let head = (TEXT, 400, MUTE);
    let c = top + 16.0;
    let mode_name = crate::lang::t(mode.label());
    pen.tip(Rect::new(left, top, frame.w, 32.0), if detailed { "days" } else { "period_total" });
    let (x, room) = (col[0].0, col[2].1 - col[0].0);
    if let Some(who) = account_label(a) {
        account_switch(pen, v, &format!("{who} · {mode_name}"), x, c, room);
    } else {
        let me = d.me.map_or_else(|| mode_name.clone().into_owned(), |n| format!("{n} · {mode_name}"));
        pen.cut(&me, x, c - head.0 * 0.75 + base(head.0 * 1.5, head.0), room, Align::Left, head);
    }
    mid(pen, "胜率", col[3].1, c, Align::Right, head);
    mid(pen, "伤害", col[4].1, c, Align::Right, head);
    if !clan {
        mid(pen, "PR", col[5].1, c, Align::Right, head);
    }
    let (vis_top, vis_bot) = (pen.clip.y - 40.0, pen.clip.bottom() + 0.5);
    for (i, key) in keys.iter().enumerate() {
        let y = top + 32.0 + 40.0 * i as f32 + if i == 0 { 0.0 } else { extra };
        if y > vis_bot {
            break;
        }
        if y + 40.0 < vis_top {
            continue;
        }
        let hit = Hit::Day(key.map(|k| Day::of(k)));
        let on = hit == Hit::Day(v.stats.day);
        if v.hover == Some(hit) && !on {
            pen.fill(left, y, frame.w, 40.0, 0.0, if v.prefs.neutral_dark() { HOVER } else { SOFT });
        }
        pen.hairline(left, y, frame.w);
        let card = key.map_or(period, |k| &summary.days[k]);
        let r = recent::day_row(key.map(String::as_str), card, &today, narrow, a.window_days());
        let c = y + 20.0 + pen.hair / 2.0;
        let line = c - LH / 2.0 + base(LH, BODY);
        // the count is right-aligned and may be wider than its column ("26 games"): the name gives way
        let count_x = col[1].1 - pen.width(&r.count, head) - S2;
        let room = (count_x - col[0].0).max(1.0);
        if key.is_none() {
            period::trigger(pen, v, &r.name, col[0].0, c, room, BODY);
        } else {
            pen.ell(&r.name, col[0].0, line, (col[0].1 - col[0].0).min(room), Align::Left, (BODY, 600, INK));
        }
        pen.text(&r.count, col[1].1, line, Align::Right, head);
        let tag_rect = if !r.tag.is_empty() {
            let tx = col[2].0 + if narrow { S2 } else { S3 };
            Some(tag(pen, tx, c, &r.tag, r.tone, if narrow { 5.0 } else { 8.0 }, false, col[2].1 - tx))
        } else {
            None
        };
        let ink = (BODY, 400, if on && !v.prefs.neutral_dark() { MUTE } else { INK });
        pen.text(&r.win, col[3].1, line, Align::Right, ink);
        pen.text(&r.damage, col[4].1, line, Align::Right, ink);
        if !clan {
            pen.text(&r.pr, col[5].1, line, Align::Right, (BODY, 400, hex(r.pr_color)));
        }
        pen.hit(Rect::new(left, y, frame.w, 40.0), hit);
        if let Some(t) = tag_rect {
            pen.say(t, "day_tag", Words::Text(r.tip), false, 0.0);
        }
    }
    top + height
}

/// The numbers before the day changed, counted towards those of `g`.
fn counted(g: &Group, fx: Fx) -> [f32; 7] {
    let to = [recent::gap(g.pr.unwrap_or(0.0)) as f32, g.pr.unwrap_or(0.0) as f32, g.battles as f32, g.win as f32, g.damage as f32, g.kills as f32, g.xpw as f32];
    let t = anim::ease_at(&anim::DATA_COUNT, fx.enter, anim::DATA_COUNT_D);
    std::array::from_fn(|i| fx.from[i] + (to[i] - fx.from[i]) * t)
}
/// What the counters start from when the day changes: banner gap, PR, then the five tiles.
pub fn numbers(g: &Group) -> [f32; 7] {
    counted(g, Fx::default())
}

/// The coloured banner (omitted for clan battles), the five tiles and the period under them.
fn summary_block(pen: &mut Pen, a: &Answer, card: &Card, one_day: bool, clan: bool, v: &View, y: f32) -> f32 {
    let narrow = narrowest(cq(v));
    let (left, right) = pen.pane;
    let g = &card.total;
    let n = counted(g, v.fx);
    let mut top = y + S4;
    if !clan {
        let b = recent::banner(g.pr, narrow);
        let banner = pen.items.len();
        pen.fill(left, top, right - left, ROW, 6.0, hex(b.color));
        // the number is what the page is opened for; its word, the sentence and "PR:" stand on its baseline
        let line = top + S3 + base(LH, FIGURE);
        let (name, say, number) = ((TITLE, 600, WHITE), (TEXT, 400, WHITE), (FIGURE, 600, WHITE));
        let pr = if g.pr.is_some() { recent::sp(Some(f64::from(n[1]))) } else { b.pr.clone() };
        let pr_x = right - INSET - pen.width(&pr, number);
        pen.text(&b.name, left + INSET, line, Align::Left, name);
        let lead = b.gap.map_or(b.lead.clone(), |_| format!("{}{}", b.lead, n[0].round()));
        let x = left + INSET + pen.width(&b.name, name) + S2;
        pen.ell(&lead, x, line, (pr_x - pen.width("PR: ", say) - S2 - x).max(0.0), Align::Left, say);
        pen.text(&pr, right - INSET, line, Align::Right, number);
        pen.text("PR: ", pr_x, line, Align::Right, say);
        if g.pr.is_some() {
            pen.rating_from(banner);
        }
        pen.tip(Rect::new(left, top, right - left, ROW), "pr");
        top += ROW + S2;
    }

    let tiles = recent::tiles(g);
    let shown = [n[2].round().to_string(), recent::p2(Some(f64::from(n[3]))), recent::sp(Some(f64::from(n[4]))), recent::f2(Some(f64::from(n[5]))), recent::sp(Some(f64::from(n[6])))];
    let (label_size, label_h) = if narrow { (NOTE, LH_NOTE) } else { (TEXT, LH) };
    let h = S2 + label_h + LH + S2;
    let tw = (right - left - 4.0 * S2) / 5.0;
    // one size for the five of them, by the numbers they count to
    let size = if tiles.iter().all(|t| pen.width(&t.1, (TITLE, 600, INK)) <= tw - 2.0 * S1) { TITLE } else { HEAD };
    for (i, (label, _, color)) in tiles.iter().enumerate() {
        let x = left + (tw + S2) * i as f32;
        pen.fill(x, top, tw, h, RADIUS, WHITE);
        pen.text(label, x + tw / 2.0, top + S2 + base(label_h, label_size), Align::Center, (label_size, 400, MUTE));
        pen.tip(Rect::new(x, top + S2, tw, label_h), "tiles");
        let fg = match color {
            Some(c) if !(clan && matches!(i, 2 | 3)) => hex(*c),
            _ => INK,
        };
        pen.text(&shown[i], x + tw / 2.0, top + S2 + label_h + base(LH, TITLE), Align::Center, (size, 600, fg));
    }
    let top = top + h + S2;
    let span = recent::span(&card.from, &card.to, one_day) + if a.syncing { recent::STILL_READING } else { "" };
    pen.text(&span, left + INSET, top + base(LH, TEXT), Align::Left, (TEXT, 400, MUTE));
    top + LH
}

/// The chart: each day's win rate for the selected period, a column of two tiles a battle for a day.
#[allow(clippy::too_many_arguments)]
fn chart(pen: &mut Pen, a: &Answer, summary: &recent::Summary, card: &Card, day: Option<&str>, clan: bool, logged: &HashMap<&str, &Past>, v: &View, y: f32) -> f32 {
    let place = recent::place(day, a.window_days());
    let Some(day) = day else {
        if a.window_days() > DAILY_LIMIT {
            return trend::draw(pen, summary, card, a.window_days(), clan, v, y);
        }
        let top = heading(pen, y, "每日胜率", if clan { "daily_clan" } else { "daily" }, &[(place, false)], None, 0.0);
        return daily(pen, summary, card, clan, v, top);
    };
    if clan {
        return y;
    }
    let title = recent::hand_title(day == today(a));
    if card.wo_n == 0 {
        let top = heading(pen, y, title, "hand", &[(place, false)], None, 0.0);
        let (left, right) = pen.pane;
        let room = right - left - 2.0 * INSET;
        let lines = wrap(&crate::lang::t(recent::NO_WO_DAY), room, &|t| pen.wide(t, (TEXT, 400, SAY))).len() as f32;
        let h = S4 + LH * lines + S4;
        pen.fill(left, top, right - left, h, RADIUS, WHITE);
        sentences(pen, &[(recent::NO_WO_DAY.into(), false)], left + INSET, top + S4 + base(LH, TEXT), room);
        return top + h;
    }
    let top = heading(pen, y, title, "hand", &recent::lean_line(&place, card.lean.as_ref()), None, 0.0);
    hand(pen, a, card, logged, v, top)
}

/// Swatches and words over a chart; returns the chart's top.
fn legend(pen: &mut Pen, x: f32, room: f32, top: f32, items: &[(Option<(Color, bool)>, &str)]) -> f32 {
    let ink = (TEXT, 400, MUTE);
    let line = top + base(LH, TEXT);
    pen.item(Kind::PushClip { rect: Rect::new(x, top, room, LH), radius: 0.0 });
    let mut at = x;
    for (swatch, text) in items {
        if let Some((color, round)) = swatch {
            pen.fill(at, line - 9.5, 10.0, 10.0, if *round { 5.0 } else { 2.0 }, *color);
            at += 15.0;
        }
        pen.text(text, at, line, Align::Left, ink);
        at += pen.width(text, ink) + S3;
    }
    pen.item(Kind::PopClip);
    top + LH + S1
}

/// Two rows of tiles, a column a battle, the oldest at the left: how the room leaned on top, the result under it.
/// A day too long for one line goes on in a second pair of rows.
fn hand(pen: &mut Pen, a: &Answer, card: &Card, logged: &HashMap<&str, &Past>, v: &View, top: f32) -> f32 {
    let (left, right) = pen.pane;
    let card_at = pen.card(top);
    let (ox, wd) = (left + INSET, right - left - 2.0 * INSET);
    let hue = |tail: bool| hex(if tail { recent::TAIL_WIND } else { recent::HEAD_WIND });
    let mut items = vec![(Some((hue(true), false)), recent::HAND_LEGEND[0]), (Some((hue(false), false)), recent::HAND_LEGEND[1])];
    if (card.wo_n as usize) < card.rows.len() {
        items.push((None, recent::HAND_LEGEND[2]));
    }
    let oy = legend(pen, ox, wd, top + S3, &items);
    let quiet = (TEXT, 400, MUTE);
    // the row names' column is as wide as its longer name ("マッチ" is wider than "分房")
    let l = recent::HAND_ROWS.iter().map(|t| pen.width(t, quiet) + 6.0).fold(36.0, f32::max);
    // a tile's height, the gap between tiles; a full line ends at the right edge, not a gap short of it
    let (th, gap) = (26.0, 2.0);
    let (per, slot) = recent::tile_lines(card.rows.len(), f64::from(wd - l + gap));
    // a narrow slot takes smaller figures; the two-character word under a column leaves 3 between it and its neighbour's
    let (slot, size, small) = (slot as f32, if slot >= 32.0 { TEXT } else { NOTE }, if slot >= 2.0 * f64::from(NOTE) + 3.0 { NOTE } else { MICRO });
    // a word wider than its column ("Clutch") stands a line lower beside another one, so neighbours do not meet
    let words: Vec<&str> = card.rows.iter().filter_map(recent::upset).collect();
    let staggered = words.iter().any(|w| pen.width(w, (small, 600, INK)) > slot - 3.0);
    let lowered: Vec<bool> = card.rows.chunks(per).flat_map(|line| {
        let mut before = None; // whether the word of the column before is lowered, if it has one
        line.iter().map(move |row| {
            before = recent::upset(row).map(|_| staggered && before == Some(false));
            before == Some(true)
        })
    }).collect();
    let word_h = if words.is_empty() { 0.0 } else if lowered.contains(&true) { 30.0 } else { 16.0 };
    let (plain, n) = (recent::Tone::Neutral.colors(), card.rows.len() as f32);
    let lines = card.rows.len().div_ceil(per);
    let mut y = oy + S1;
    for (k, line) in card.rows.chunks(per).enumerate() {
        let low = y + th + gap;
        mid(pen, recent::HAND_ROWS[0], ox, y + th / 2.0, Align::Left, quiet);
        mid(pen, recent::HAND_ROWS[1], ox, low + th / 2.0, Align::Left, quiet);
        for (i, row) in line.iter().enumerate() {
            let (x, w, id) = (ox + l + slot * i as f32, slot - gap, Id::of(&row.id));
            let first = pen.items.len();
            let wind = recent::wind(row.wo);
            let ground = wind.map_or(hex(plain.0), |(tail, far)| Color { a: recent::WIND_TINT[far - 1], ..hue(tail) });
            pen.fill(x, y, w, th, 3.0, ground);
            mid(pen, &recent::wind_text(row.wo), x + w / 2.0, y + th / 2.0, Align::Center, (size, 600, if wind.is_some() { INK } else { hex(plain.1) }));
            let result = hex(recent::result_color(row));
            pen.fill(x, low, w, th, 3.0, result);
            mid(pen, recent::result(row), x + w / 2.0, low + th / 2.0, Align::Center, (size, 600, WHITE));
            if let Some(word) = recent::upset(row) {
                let down = if lowered[k * per + i] { 14.0 } else { 0.0 };
                mid(pen, word, x + w / 2.0, low + th + 9.0 + down, Align::Center, (small, 600, result));
            }
            let column = Rect::new(x, y, w, 2.0 * th + gap);
            if v.stats.pick == Some(id) {
                pen.item(Kind::Border { rect: Rect::new(x - 1.0, y - 1.0, w + 2.0, column.h + 2.0), radius: 4.0, color: INK, width: 2.0 });
            } else if v.hover == Some(Hit::Pick(id)) {
                pen.fill(column.x, column.y, column.w, column.h, 3.0, Color { a: 0.14, ..INK });
            }
            // the columns come in one after the other, the oldest first
            let delay = 0.04 + 0.18 * (k * per + i) as f32 / n.max(1.0);
            let g = anim::ease_at(&anim::DATA_BAR, v.fx.grow - delay, anim::DATA_BAR_D);
            shade(&mut pen.items[first..], g.clamp(0.0, 1.0), 0.0, 4.0 * (1.0 - g));
            let area = Rect::new(x, y, slot, column.h + word_h);
            pen.hit(area, Hit::Pick(id));
            let ship = recent::ship_name(&row.ship, &a.ships, pen.zh);
            pen.say(area, "bar", Words::Text(recent::bar_tip(row, &ship)), true, NAV - 17.0);
        }
        // the time axis: this line's two ends; the right one keeps clear of the left one under a short line
        let (from, to) = recent::hand_ends(line, k == 0, k + 1 == lines);
        let at = low + th + word_h + base(LH, TEXT);
        pen.text(&from, ox + l, at, Align::Left, quiet);
        let end = (ox + l + slot * line.len() as f32 - gap).max(ox + l + pen.width(&from, quiet) + S4 + pen.width(&to, quiet));
        pen.text(&to, end, at, Align::Right, quiet);
        y = low + th + word_h + LH + if k + 1 < lines { S2 } else { 0.0 };
    }
    let say_top = y + S2;
    let mut lines = 0;
    for said in recent::say(card) {
        lines += sentences(pen, &said, ox, say_top + LH * lines as f32 + base(LH, TEXT), wd);
    }
    let mut bottom = say_top + LH * lines as f32 + S3;
    // the battle picked from the chart, as a row right under it
    if let Some(row) = v.stats.pick.and_then(|p| card.rows.iter().find(|r| Id::of(&r.id) == p)) {
        let y = bottom - S1;
        let cols = recent::picked_cols(f64::from(cq(v)));
        let past = logged.get(row.id.as_str());
        let k = anim::ease_at(&anim::DRAWER_OPEN, v.fx.pick, 0.20);
        pen.with_group(0.0, 6.0 * (1.0 - k), 1.0, (0.0, 0.0), k, |pen| {
            battle_row(pen, a, row, &cols, Rect::new(left, y, right - left, 36.0), INSET, Rows::Pick, v, past.map(|p| p.id.as_str()), false, past.is_some_and(|p| p.battle.imported));
        });
        bottom = y + 36.0 + S3;
    }
    if let Some(l) = card.lean {
        bottom = lean_tiles(pen, &l, ox, wd, bottom) + S3;
    }
    pen.grow(card_at, bottom - top);
    bottom
}

/// The legend at the top of the daily, weekly and monthly charts; returns the chart's top.
fn rate_legend(pen: &mut Pen, ox: f32, wd: f32, top: f32, clan: bool) -> f32 {
    // a line and a dashed line, each before its words, then the two parts' swatches
    pen.item(Kind::PushClip { rect: Rect::new(ox, top + S3, wd, LH), radius: 0.0 });
    let ink = (TEXT, 400, MUTE);
    let line = top + S3 + base(LH, TEXT);
    pen.fill(ox, line - 7.5, 18.0, 3.0, 0.0, SAY);
    pen.text(recent::DAILY_LEGEND[0], ox + 23.0, line, Align::Left, ink);
    if !clan {
        let x2 = ox + 23.0 + pen.width(recent::DAILY_LEGEND[0], ink) + S3;
        pen.item(Kind::Line { points: vec![(x2, line - 5.5), (x2 + 18.0, line - 5.5)], width: 2.0, color: DEAD, dash: None });
        pen.text(recent::DAILY_LEGEND[1], x2 + 23.0, line, Align::Left, ink);
        let mut x3 = x2 + 23.0 + pen.width(recent::DAILY_LEGEND[1], ink) + S3;
        for (color, text) in [(recent::HEAD_WIND, recent::DAILY_LEGEND[2]), (recent::TAIL_WIND, recent::DAILY_LEGEND[3])] {
            pen.fill(x3, line - 9.5, 10.0, 10.0, 2.0, hex(color));
            pen.text(text, x3 + 15.0, line, Align::Left, ink);
            x3 += 15.0 + pen.width(text, ink) + S3;
        }
    }
    pen.item(Kind::PopClip);
    top + S3 + LH + S1
}

/// One column of a chart, from its floor up to the spread: against (制裁) at the bottom, for (躺赢) on top.
fn room_column(pen: &mut Pen, l: &recent::Lean, x: f32, bar: f32, floor: f32, peak: f32) {
    if l.punish + l.carry > 0.0 {
        let split = floor - (floor - peak) * (l.punish / (l.punish + l.carry)) as f32;
        pen.fill(x - bar / 2.0, split, bar, floor - split, 0.0, hex(recent::HEAD_WIND));
        pen.fill(x - bar / 2.0, peak, bar, split - peak, 0.0, hex(recent::TAIL_WIND));
    }
}

/// Each day's win rate, and how far the day's rooms leaned (分房波动) in grey beside it, with its two parts — against
fn daily(pen: &mut Pen, summary: &recent::Summary, card: &Card, clan: bool, v: &View, top: f32) -> f32 {
    let (left, right) = pen.pane;
    let card_at = pen.card(top);
    let (ox, wd) = (left + INSET, right - left - 2.0 * INSET);
    let section = pen.id;
    if v.prefs.neutral_dark() {
        pen.section("daily-plot");
    }
    let dark = SAY;
    let oy = rate_legend(pen, ox, wd, top, clan);

    let days: Vec<(&String, &Card)> = summary.days.iter().collect();
    let n = days.len();
    let quiet = (TEXT, 400, MUTE);
    let rate = (TEXT, 400, INK);
    let rate_width = pen.width("100.00%", rate);
    let spread_width = pen.width("100%", quiet) + 10.0;
    let hh = recent::daily_height(n) as f32;
    let (l, r, t, b) = (44.0, 14.0, 30.0, 44.0);
    let count = days.iter().map(|(_, c)| c.total.battles).max().unwrap_or(0);
    let tick_width = pen.width("12-28", quiet).max(pen.width(&format!("{count} 场"), quiet));
    // Reserve room at the ends of the axis even when hundreds of days share a narrow pane.
    let margin = (tick_width.max(rate_width) * 0.5 - r + 2.0).max(0.0);
    let ins = if n > 1 { ((wd - l - r) / (2.0 * n as f32)).min(56.0).max(margin) } else { 0.0 };
    let x = |i: usize| ox + l + ins + (wd - l - r - 2.0 * ins) * if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
    let step = if n > 1 { x(1) - x(0) } else { wd - l - r };
    let (lo, hi) = recent::daily_axis(&days.iter().map(|(_, c)| (c.total.win, c.lean.map(|l| l.spread))).collect::<Vec<_>>());
    let y = |p: f64| oy + t + (hh - t - b) * (1.0 - ((p - lo) / (hi - lo)) as f32);
    for p in [lo, 0.5, hi] {
        let dash = (p == 0.5).then_some((4.0, 4.0));
        pen.item(Kind::Line { points: vec![(ox + l, y(p)), (ox + wd - r, y(p))], width: 1.0, color: if p == 0.5 { DEAD } else { LINE }, dash });
        pen.text(&format!("{}%", (p * 100.0).round()), ox + l - 8.0, y(p) + 5.0, Align::Right, quiet);
    }
    // the lines come in from the left
    let reveal = anim::ease_at(&anim::DATA_COUNT, v.fx.grow - 0.04, 0.36);
    pen.item(Kind::PushClip { rect: Rect::new(ox, oy, wd * reveal, hh), radius: 0.0 });
    // Thin labels, never the underlying curves. Always show the first and last dates.
    let stride = ((tick_width + 10.0) / step).ceil() as usize;
    let tick = |i: usize| i == 0 || i + 1 == n || (i.is_multiple_of(stride) && n - 1 - i >= stride);
    let bar = 12.0f32.min(step * 0.7);
    // the columns first, under the lines
    for (i, (_, c)) in days.iter().enumerate() {
        if let Some(l) = &c.lean {
            room_column(pen, l, x(i), bar, y(0.0), y(l.spread));
        }
    }
    let wo: Vec<(f32, f32)> = days.iter().enumerate().filter_map(|(i, (_, c))| c.lean.map(|l| (x(i), y(l.spread)))).collect();
    match wo.len() {
        0 => {}
        // solid: the dashed line across is the 50% of the win rate
        1 => pen.item(Kind::Line { points: vec![(wo[0].0 - 18.0, wo[0].1), (wo[0].0 + 18.0, wo[0].1)], width: 2.0, color: DEAD, dash: None }),
        _ => pen.item(Kind::Line { points: wo, width: 2.0, color: DEAD, dash: None }),
    }
    if n > 1 {
        pen.item(Kind::Line { points: days.iter().enumerate().map(|(i, (_, c))| (x(i), y(c.total.win / 100.0))).collect(), width: 2.5, color: dark, dash: None });
    }
    pen.item(Kind::PopClip);
    let dots = pen.items.len();
    for (i, (key, c)) in days.iter().enumerate() {
        let (cx, cy) = (x(i), y(c.total.win / 100.0));
        let hit = Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0);
        let mut rate_x = Some(cx);
        let mut spread_y = c.lean.map(|l| y(l.spread) + 5.0);
        let fits_spread = step >= spread_width + rate_width * 0.5 + 4.0 && cx + spread_width <= ox + wd;
        let spread_tip_width = step.min(12.0);
        // the higher of a day's two dots has its number above, the lower below: they never sit on each other
        // (the prototype always put the dashed one's below, which real data overlapped)
        let wo_up = c.lean.is_some_and(|l| l.spread > c.total.win / 100.0);
        let day = Hit::Day(Some(Day::of(key)));
        // Don't let the secondary tooltip cover the win-rate point.
        let spread_tip_width = if c.lean.is_some_and(|l| (y(l.spread) - cy).abs() < 14.0) {
            0.0
        } else {
            spread_tip_width
        };
        // Every day stays clickable, including those whose markers are omitted.
        let hit = if step < 28.0 {
            Rect::new(cx - step * 0.5, oy + t - 8.0, step, hh - t - b + 16.0)
        } else {
            hit
        };
        if pen.seen(hit).is_some() {
            pen.say(hit, "daily_win", Words::Text(recent::daily_win_tip(key, c)), false, 0.0);
        }
        if step < 18.0 && !tick(i) && v.hover != Some(day) {
            pen.hit(hit, day);
            continue;
        }
        if step < rate_width + 6.0 {
            rate_x = None;
        }
        if !fits_spread {
            spread_y = None;
        }
        if let Some(l) = c.lean {
            if v.prefs.neutral_dark() {
                // Keep the secondary value off both lines. Its tooltip is always available.
                spread_y = spread_y.filter(|_| fits_spread).and_then(|_| {
                    let end = days.get(i + 1).map_or(cy, |(_, next)| {
                        cy + (y(next.total.win / 100.0) - cy) * (spread_width / step)
                    });
                    let py = y(l.spread);
                    if py > cy.max(end) + 10.0 && py + 18.0 <= oy + hh - b {
                        Some(py + 18.0)
                    } else if py < cy.min(end) - 10.0 {
                        Some(py - 6.0)
                    } else {
                        None
                    }
                });
                // Move a lower value off its bar without crowding the next date.
                if wo_up && cy + 23.0 <= oy + hh - 38.0 && step >= rate_width + 4.0 {
                    let half = pen.width(&recent::p2(Some(c.total.win)), rate) * 0.5;
                    let gap = half + 9.0;
                    if gap + rate_width + 4.0 <= step && cx + gap + half <= ox + wd {
                        rate_x = rate_x.map(|x| x + gap);
                    }
                }
            }
            let (cx, cy) = (x(i), y(l.spread));
            pen.fill(cx - 5.0, cy - 5.0, 10.0, 10.0, 5.0, WHITE);
            pen.item(Kind::Border { rect: Rect::new(cx - 5.0, cy - 5.0, 10.0, 10.0), radius: 5.0, color: DEAD, width: 2.0 });
            if let Some(at) = spread_y {
                pen.text(&recent::spread_text(&l), cx + 10.0, at, Align::Left, quiet);
            }
            if spread_tip_width > 0.0 {
                let tip = Rect::new(cx - spread_tip_width * 0.5, cy - 6.0, spread_tip_width, 12.0);
                pen.say(tip, "daily_wo", Words::Text(recent::daily_lean_tip(key, &l)), false, 0.0);
            }
        }
        let color = if c.total.win >= 50.0 { recent::WIN_GREEN } else { recent::LOSS_RED };
        pen.fill(cx - 7.0, cy - 7.0, 14.0, 14.0, 7.0, hex(color));
        pen.item(Kind::Border { rect: Rect::new(cx - 7.75, cy - 7.75, 15.5, 15.5), radius: 7.75, color: WHITE, width: 1.5 });
        let below = wo_up && cy + 23.0 <= oy + hh - 38.0;
        if let Some(at) = rate_x {
            pen.text(&recent::p2(Some(c.total.win)), at, cy + if below { 23.0 } else { -12.0 }, Align::Center, rate);
        }
        pen.hit(hit, Hit::Day(Some(Day::of(key))));
    }
    shade(&mut pen.items[dots..], anim::ease_at(&anim::PAGE_FADE, v.fx.grow - 0.26, 0.20), 0.0, 0.0);
    if v.prefs.neutral_dark() {
        pen.id = section;
    }
    for (i, (key, c)) in days.iter().enumerate() {
        if !tick(i) { continue; }
        pen.text(key.get(5..).unwrap_or(key), x(i), oy + hh - 22.0, Align::Center, quiet);
        pen.text(&format!("{} 场", c.total.battles), x(i), oy + hh - 4.0, Align::Center, quiet);
    }
    let mut bottom = oy + hh + S3;
    if !clan {
        let missing: Vec<&str> = days.iter().filter(|(_, c)| c.lean.is_none()).map(|(k, _)| k.as_str()).collect();
        let note = if missing.len() > 7 {
            Some(format!("{} 天没有分房记录。", missing.len()))
        } else {
            recent::no_wo_days(&missing)
        };
        if let Some(text) = note {
            let lines = sentences(pen, &[(text, false)], ox, oy + hh + S2 + base(LH, TEXT), wd);
            bottom = oy + hh + S2 + LH * lines as f32 + S3;
        }
    }
    // the whole span's rooms
    if let Some(l) = card.lean {
        bottom = lean_tiles(pen, &l, ox, wd, bottom) + S3;
    }
    pen.grow(card_at, bottom - top);
    bottom
}

pub(super) struct WinPoint<'a> {
    pub key: &'a str,
    pub win: f64,
    pub battles: u32,
    pub lean: Option<recent::Lean>,
    pub detail: Option<&'a Card>,
    pub overall: Option<f64>,
    pub index: u8,
}

pub(super) fn win_plot(pen: &mut Pen, days: &[WinPoint], rooms: Option<recent::Lean>, v: &View, top: f32, goals: &recent::goals::Goals) -> f32 {
    let goal = goals.win.map(|t| t.end);
    let (left, right) = pen.pane;

    let (ox, wd) = (left + 16.0, right - left - 32.0);
    let dark = SAY;
    let section = pen.id;
    if v.prefs.neutral_dark() {
        pen.section("daily-plot");
    }
    let oy = rate_legend(pen, ox, wd, top, false);
    let n = days.len();
    let hh = recent::daily_height(n) as f32;
    let (l, r, t, b) = (44.0, 14.0, 30.0, 44.0);
    let ins = if n > 1 { (56.0f32).min((wd - l - r) / (2.0 * n as f32)) } else { 0.0 };
    let x = |i: usize| ox + l + ins + (wd - l - r - 2.0 * ins) * if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
    let mut limits: Vec<_> = days.iter().map(|c| (c.win, c.lean.map(|l| l.spread))).collect();
    limits.extend(days.iter().filter_map(|c| c.overall).chain(goal).map(|v| (v, None)));
    let (lo, hi) = recent::daily_axis(&limits);
    let slot = (wd - l - r) / n as f32;
    let compact = slot < 61.;
    let stride = (43. / slot).ceil().max(1.) as usize;
    let y = |p: f64| oy + t + (hh - t - b) * (1.0 - ((p - lo) / (hi - lo)) as f32);
    let quiet = (15.0, 500, MUTE);
    for p in [lo, 0.5, hi] {
        let dash = (p == 0.5).then_some((4.0, 4.0));
        pen.item(Kind::Line { points: vec![(ox + l, y(p)), (ox + wd - r, y(p))], width: 1.0, color: if p == 0.5 { DEAD } else { LINE }, dash });
        pen.text(&format!("{}%", (p * 100.0).round()), ox + l - 8.0, y(p) + 5.0, Align::Right, quiet);
    }
    // the lines come in from the left
    let reveal = anim::ease_at(&anim::DATA_COUNT, v.fx.grow - 0.04, 0.36);
    pen.item(Kind::PushClip { rect: Rect::new(ox, oy, wd * reveal, hh), radius: 0.0 });
    // the columns first, under the lines: against at the bottom, for on top, as tall together as the spread
    for (i, c) in days.iter().enumerate() {
        if let Some(l) = c.lean {
            room_column(pen, &l, x(i), 12., y(0.), y(l.spread));
        }
    }
    let wo: Vec<(f32, f32)> = days.iter().enumerate().filter_map(|(i, c)| c.lean.map(|l| (x(i), y(l.spread)))).collect();
    match wo.len() {
        0 => {}
        // solid: the dashed line across is the 50% of the win rate
        1 => pen.item(Kind::Line { points: vec![(wo[0].0 - 18.0, wo[0].1), (wo[0].0 + 18.0, wo[0].1)], width: 2.0, color: DEAD, dash: None }),
        _ => pen.item(Kind::Line { points: wo, width: 2.0, color: DEAD, dash: None }),
    }
    if n > 1 {
        pen.item(Kind::Line { points: days.iter().enumerate().map(|(i, c)| (x(i), y(c.win / 100.0))).collect(), width: 2.5, color: dark, dash: None });
    }
    let mut prev = None;
    for (i, day) in days.iter().enumerate() {
        let Some(rate) = day.overall else { prev = None; continue };
        let pt = (x(i), y(rate / 100.));
        let color = hex(recent::color(recent::level(Some(rate), &recent::WIN)));
        if let Some(from) = prev {
            pen.item(Kind::Line { points: vec![from, pt], width: 2., color, dash: None });
        }
        pen.fill(pt.0 - 3., pt.1 - 3., 6., 6., 3., color);
        prev = Some(pt);
    }
    if let Some(target) = goal {
        let cy = y(target / 100.);
        pen.item(Kind::Line { points: vec![(ox + l, cy), (ox + wd - r, cy)], width: 1.5, color: INK, dash: Some((6., 4.)) });
    }
    pen.item(Kind::PopClip);
    let dots = pen.items.len();
    for (i, c) in days.iter().enumerate() {
        // the higher of a day's two dots has its number above, the lower below: they never sit on each other
        // (the prototype always put the dashed one's below, which real data overlapped)
        let show = slot >= 44. || v.hover == Some(Hit::PersonalDay(c.index))
            || (c.detail.is_some() && v.hover == Some(Hit::Day(Some(Day::of(c.key)))));
        let wo_up = c.lean.is_some_and(|l| l.spread > c.win / 100.0);
        let rate_y = y(c.win / 100.);
        let below = wo_up && rate_y + 23. <= oy + hh - 38.;
        let rate_label = rate_y + if below { 23. } else { -12. };
        let size = if compact { 11. } else { 15. };
        if let Some(l) = c.lean {
            let (cx, cy) = (x(i), y(l.spread));
            pen.fill(cx - 5.0, cy - 5.0, 10.0, 10.0, 5.0, WHITE);
            pen.item(Kind::Border { rect: Rect::new(cx - 5.0, cy - 5.0, 10.0, 10.0), radius: 5.0, color: DEAD, width: 2.0 });
            if show {
                let text = recent::spread_text(&l);
                let ink = (size, 500, MUTE);
                let width = pen.width(&text, ink);
                if slot >= 2. * (width + 11.) && (cy + 5. - rate_label).abs() > size {
                    pen.text(&text, cx + 10., cy + 5., Align::Left, ink);
                } else {
                    // A loss-only day leaves no room below its win dot. Stack both labels above it.
                    let at = if wo_up { (cy - 9.).min(rate_label - size - 2.) }
                        else if cy + 19. <= oy + hh - 35. { cy + 19. }
                        else { rate_label - size - 2. };
                    pen.text(&text, cx, at, Align::Center, ink);
                }
            }
            pen.say(Rect::new(cx - 6.0, cy - 6.0, 12.0, 12.0), "daily_wo", Words::Text(recent::daily_lean_tip(c.key, &l)), false, 0.0);
        }
        let (cx, cy) = (x(i), y(c.win / 100.0));
        let color = recent::color(recent::level(Some(c.win), &recent::WIN));
        pen.fill(cx - 7.0, cy - 7.0, 14.0, 14.0, 7.0, hex(color));
        pen.item(Kind::Border { rect: Rect::new(cx - 7.75, cy - 7.75, 15.5, 15.5), radius: 7.75, color: WHITE, width: 1.5 });
        if show {
            pen.text(&recent::p2(Some(c.win)), cx, rate_label, Align::Center, (size, 600, INK));
        }
        let hit = Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0);
        if let Some(detail) = c.detail {
            pen.hit(hit, Hit::Day(Some(Day::of(c.key))));
            pen.say(hit, "daily_win", Words::Text(recent::daily_win_tip(c.key, detail)), false, 0.0);
        }
        let from = if i == 0 { ox + l } else { (x(i-1) + cx) / 2. };
        let to = if i + 1 == n { ox + wd - r } else { (cx + x(i+1)) / 2. };
        pen.hit(Rect::new(from, oy, to - from, hh), Hit::PersonalDay(c.index));
    }
    shade(&mut pen.items[dots..], anim::ease_at(&anim::PAGE_FADE, v.fx.grow - 0.26, 0.20), 0.0, 0.0);
    pen.id = section;
    for (i, c) in days.iter().enumerate() {
        if i != n-1 && (i % stride != 0 || n-1-i < stride) { continue; }
        let quiet = if compact { (12., 500, MUTE) } else { quiet };
        pen.text(c.key.get(5..).unwrap_or(c.key), x(i), oy + hh - 22.0, Align::Center, quiet);
        pen.text(&format!("{} 场", c.battles), x(i), oy + hh - 4.0, Align::Center, quiet);
    }
    let mut bottom = oy + hh + 10.0;
    let missing: Vec<&str> = days.iter().filter(|c| c.lean.is_none()).map(|c| c.key).collect();
    if let Some(text) = recent::no_wo_days(&missing) {
        let lines = sentences(pen, &[(text, false)], ox, oy + hh + 8.0 + base(24.0, 15.0), wd);
        bottom = oy + hh + 8.0 + 24.0 * lines as f32 + 10.0;
    }
    // the whole span's rooms
    if let Some(l) = rooms {
        bottom = lean_tiles(pen, &l, ox, wd, bottom) + 12.0;
    }

    bottom
}

/// A card's four room figures in a row of tiles at `top`, each explained on hover; returns their bottom.
fn lean_tiles(pen: &mut Pen, l: &recent::Lean, ox: f32, wd: f32, top: f32) -> f32 {
    let h = S2 + LH_NOTE + LH + S2;
    let tw = (wd - 3.0 * S2) / 4.0;
    let ground = hex(recent::Tone::Neutral.colors().0);
    for (i, ((label, tip), figure)) in recent::LEAN_TILES.iter().zip(recent::lean_figures(l)).enumerate() {
        let x = ox + (tw + S2) * i as f32;
        pen.fill(x, top, tw, h, 6.0, ground);
        pen.text(label, x + tw / 2.0, top + S2 + base(LH_NOTE, NOTE), Align::Center, (NOTE, 400, MUTE));
        pen.text(&figure, x + tw / 2.0, top + S2 + LH_NOTE + base(LH, HEAD), Align::Center, (HEAD, 600, INK));
        pen.say(Rect::new(x, top, tw, h), "lean_tile", Words::Text((*tip).into()), false, 0.0);
    }
    top + h
}

/// A table of fixed height under its heads at `top`: `content` is what it holds, `draw` puts that at its top `y`
/// (already scrolled). Folded, it scrolls on its own and shows half of the next row; `open` it is as tall as all of
/// it with a 收起 row at the end. Returns its bottom.
#[allow(clippy::too_many_arguments)]
fn region(pen: &mut Pen, which: Table, top: f32, rows: usize, content: f32, v: &View, draw: &mut dyn FnMut(&mut Pen, f32)) -> f32 {
    let (left, right) = pen.pane;
    let i = if which == Table::Rows { 0 } else { 1 };
    let long = recent::long(which, rows, low(v));
    let open = v.stats.open[i] && long;
    let full = content + if open { 36.0 } else { 0.0 };
    let target = if long && !open { recent::folded(which, low(v)) as f32 } else { full };
    let (since, from) = v.fx.fold[i];
    let dur = if open { anim::DRAWER_OPEN_D } else { anim::DRAWER_CLOSE_D };
    let curve = if open { &anim::DRAWER_OPEN } else { &anim::DRAWER_CLOSE };
    let h = from + (target - from) * anim::ease_at(curve, since, dur);
    let h = if since >= dur { target } else { h };
    let area = Rect::new(left, top, right - left, h);
    pen.heights[i] = h;
    let mut at = if which == Table::Rows { v.stats.rows } else { v.stats.ships };
    let bar = if long && !open { Bar::new(area, content, &mut at) } else { None };
    let whole = pen.clip;
    pen.item(Kind::PushClip { rect: area, radius: 0.0 });
    // the scrollbar lies in the rows' right inset: what is under it answers as the bar
    pen.clip = within(Rect { w: area.w - if bar.is_some() { BAR } else { 0.0 }, ..area }, whole);
    draw(pen, top - if bar.is_some() { at.offset() } else { 0.0 });
    if open {
        let y = top + content;
        let row = Rect::new(left, y, right - left, 36.0);
        if v.hover == Some(Hit::Fold(which)) {
            pen.fill(row.x, row.y, row.w, row.h, 0.0, if v.prefs.neutral_dark() { HOVER } else { SOFT });
        }
        pen.hairline(row.x, row.y, row.w);
        mid(pen, "收起 ▴", row.x + row.w / 2.0, y + 18.0, Align::Center, (TEXT, 600, INK));
        pen.hit(row, Hit::Fold(which));
    }
    pen.item(Kind::PopClip);
    pen.clip = whole;
    if let Some(bar) = bar {
        pen.bar(&bar, &at, if which == Table::Rows { Hit::RowsBar } else { Hit::ShipsBar }, THUMB);
        if which == Table::Rows {
            pen.rows = Some(bar);
        } else {
            pen.ships = Some(bar);
        }
    }
    top + h
}

/// 每局: the day's battles, newest first, as tall as six and a half of them until unfolded.
#[allow(clippy::too_many_arguments)]
fn rows_table(pen: &mut Pen, a: &Answer, card: &Card, day: Option<&str>, mode: recent::BattleMode, logged: &HashMap<&str, &Past>, v: &View, y: f32) -> f32 {
    let w = cq(v);
    // Port notices appear in the day's list only. Keep averages and charts on complete results.
    let recovered: Vec<_> = logged.values()
        .filter(|p| p.recovery.is_some() && !a.battles.contains_key(p.recent_id()))
        .map(|p| {
            let mut row = super::history::log_brief(p);
            row.id = p.recent_id().to_owned();
            row
        })
        .filter(|b| Some(b.day.as_str()) == day && recent::BattleMode::from_key(&b.mode) == Some(mode))
        .collect();
    let mut rows = recent::newest_first(&card.rows);
    if !recovered.is_empty() {
        rows.extend(&recovered);
        rows.sort_by(|a, b| b.id.cmp(&a.id));
    }
    let long = recent::long(Table::Rows, rows.len(), low(v));
    let link = long.then(|| (recent::more(Table::Rows, rows.len(), v.stats.open[0]), Hit::Fold(Table::Rows)));
    let top = heading(pen, y, "每局", if mode == recent::BattleMode::Clan { "rows_clan" } else { "rows" }, &[(recent::place(day, a.window_days()), false)], link, 0.0);
    let card_at = pen.card(top);
    let cols = recent::battle_cols_for(f64::from(w), card.wo_n > 0, mode);
    battle_heads(pen, &cols, Rows::Day, top, v);
    let midnight = recent::midnight(&rows);
    let content = 36.0 * rows.len() as f32 + if midnight.is_some() { 24.0 } else { 0.0 };
    let (left, right) = pen.pane;
    let bottom = region(pen, Table::Rows, top + 32.0, rows.len(), content, v, &mut |pen, mut y| {
        if pen.clip.h <= 0.0 {
            return;
        }
        // 1-row margin above absorbs `fx.enter` downward shift; bottom stays tight so no text emits past `PAGE_H`.
        let (vis_top, vis_bot) = (pen.clip.y - 36.0, pen.clip.bottom() + 0.5);
        for (i, b) in rows.iter().enumerate() {
            if y > vis_bot {
                break;
            }
            if midnight == Some(i) {
                if y + 24.0 >= vis_top {
                    divider(pen, left, right, y, recent::MIDNIGHT);
                }
                y += 24.0;
                if y > vis_bot {
                    break;
                }
            }
            if y + 36.0 >= vis_top {
                let past = logged.get(b.id.as_str());
                battle_row(pen, a, b, &cols, Rect::new(left, y, right - left, 36.0), INSET, Rows::Day, v, past.map(|p| p.id.as_str()), false, past.is_some_and(|p| p.battle.imported));
            }
            y += 36.0;
        }
    });
    pen.grow(card_at, bottom - top);
    bottom
}

/// 总体数据: solo and divisions, with the colour scale at the title's right.
fn division(pen: &mut Pen, card: &Card, day: Option<&str>, days: u16, clan: bool, v: &View, y: f32) -> f32 {
    if clan || card.div.is_empty() {
        return y;
    }
    let w = cq(v);
    let narrow = narrowest(w);
    // 弱 ▪▪▪▪▪▪▪▪ 强, up to the right edge
    let quiet = (TEXT, 400, MUTE);
    let [weak, strong] = recent::SCALE_ENDS;
    let scale_w = pen.width(weak, quiet) + pen.width(strong, quiet) + 8.0 * 12.0 + 9.0 * 3.0;
    let top = heading(pen, y, "总体数据", "all", &[(recent::place(day, days), false)], None, scale_w + S2);
    let line = heading_line(y);
    let mut x = pen.edges().1 - scale_w;
    let start = x;
    pen.text(weak, x, line, Align::Left, quiet);
    x += pen.width(weak, quiet) + 3.0;
    let swatches = pen.items.len();
    for c in recent::LEVEL_COLORS {
        pen.fill(x, line - 11.25 - 0.5, 12.0, 12.0, 2.0, hex(c));
        x += 15.0;
    }
    pen.rating_from(swatches);
    pen.text(strong, x, line, Align::Left, quiet);
    pen.say(Rect::new(start, y + S4, scale_w, LH), "scale", Words::Table(recent::scale_tip(), true), true, NAV - 17.0);

    let (left, right) = pen.pane;
    let heads = ["类型", "场", "评分(PR)", "胜率", "伤害", "击杀", "经验"];
    let (cols, gap) = figure_cols(w);
    let spans = grid(left + INSET, right - INSET, &cols[..heads.len()], gap);
    let groups: Vec<(&String, &Group)> = card.div.iter().collect();
    let height = 32.0 + 34.0 * groups.len() as f32;
    pen.fill(left, top, right - left, height, RADIUS, WHITE);
    for (i, text) in heads.iter().enumerate() {
        let (x, align) = head_at(&spans, i, false);
        mid(pen, text, x, top + 16.0, align, quiet);
    }
    for (i, (k, g)) in groups.iter().enumerate() {
        let y = top + 32.0 + 34.0 * i as f32;
        pen.hairline(left, y, right - left);
        let line = y + 5.0 + base(LH, BODY) + pen.hair / 2.0;
        let name = recent::div_name(k);
        pen.text(name, spans[0].0, line, Align::Left, (BODY, 600, INK));
        figures(pen, g, &spans, 6, line, narrow, false);
        pen.say(Rect::new(left, y, right - left, 34.0), "group", Words::Table(recent::group_tip_for(name, g, false), false), true, NAV - 17.0);
    }
    top + height
}

/// 单船数据: click a head to sort, or a ship row for its history in the current mode.
fn ships_table(pen: &mut Pen, a: &Answer, card: &Card, day: Option<&str>, clan: bool, v: &View, y: f32) -> f32 {
    let w = cq(v);
    let narrow = narrowest(w);
    let n = card.ships.len();
    let sort = if clan && matches!(v.stats.sort, Some((By::Pr, _))) { None } else { v.stats.sort };
    let long = recent::long(Table::Ships, n, low(v));
    let note = vec![(recent::ships_note(&recent::place(day, a.window_days()), sort), false)];
    let link = long.then(|| (recent::more(Table::Ships, n, v.stats.open[1]), Hit::Fold(Table::Ships)));
    let top = if sort.is_some() {
        // 恢复默认 follows the note, stopping left of 展开全部 so the note gives way instead of overlapping it
        let ink = (TEXT, 600, INK);
        let rw = pen.width(recent::RESET, ink);
        let lw = link.as_ref().map_or(0.0, |(t, _)| pen.width(t, ink) + S2);
        let top = heading(pen, y, "单船数据", "ships", &note, None, lw + rw + S2);
        let line = heading_line(y);
        let (start, end) = pen.edges();
        if let Some((text, hit)) = link {
            let w = pen.width(&text, ink);
            pen.text(&text, end, line, Align::Right, ink);
            pen.hit(Rect::new(end - w, y + S4, w, LH), hit);
        }
        let at = start + pen.width("单船数据", (HEAD, 600, INK)) + S2;
        let x = (at + pen.width(&note[0].0, (TEXT, 400, MUTE)) + S2).min(end - lw - rw);
        pen.text(recent::RESET, x, line, Align::Left, ink);
        pen.hit(Rect::new(x, y + S4, rw, LH), Hit::Sort(None));
        top
    } else {
        heading(pen, y, "单船数据", "ships", &note, link, 0.0)
    };
    let (left, right) = pen.pane;
    let k = recent::ship_cols(f64::from(w));
    let (cols, gap) = figure_cols(w);
    let (cols, head_indices): (Vec<f32>, Vec<usize>) = (0..k)
        .filter(|&i| !(clan && i == 2))
        .map(|i| (cols[i], i))
        .unzip();
    let spans = grid(left + INSET, right - INSET, &cols, gap);
    let card_at = pen.card(top);
    let quiet = (TEXT, 400, MUTE);
    for (i, &hi) in head_indices.iter().enumerate() {
        let (by, text, _, tip) = recent::SHIP_HEADS[hi];
        let (x0, x1) = spans[i];
        let on = by.is_some() && by == sort.map(|s| s.0);
        let ink = if on { (TEXT, 600, INK) } else { quiet };
        let label = if on && !narrow { format!("{text}{}", recent::sort_arrow(sort.is_some_and(|s| s.1))) } else { text.to_string() };
        let (x, align) = head_at(&spans, i, clan);
        mid(pen, &label, x, top + 16.0, align, if v.hover == Some(Hit::Sort(by)) { (ink.0, ink.1, INK) } else { ink });
        if on {
            pen.fill(x0, top + 30.0, x1 - x0, 2.0, 0.0, INK);
        }
        let cell = Rect::new(x0, top, x1 - x0, 32.0);
        pen.hit(cell, Hit::Sort(by));
        pen.say(cell, "head", Words::Text(tip.into()), false, 0.0);
    }
    let (list, few_at) = recent::sort_ships(&card.ships, sort);
    let content = 34.0 * n as f32 + if few_at.is_some() { 24.0 } else { 0.0 };
    let bottom = region(pen, Table::Ships, top + 32.0, n, content, v, &mut |pen, mut y| {
        if pen.clip.h <= 0.0 {
            return;
        }
        let (vis_top, vis_bot) = (pen.clip.y - 34.0, pen.clip.bottom() + 0.5);
        for (i, s) in list.iter().enumerate() {
            if y > vis_bot {
                break;
            }
            if few_at == Some(i) {
                if y + 24.0 >= vis_top {
                    divider(pen, left, right, y, recent::FEW_DIVIDER);
                }
                y += 24.0;
                if y > vis_bot {
                    break;
                }
            }
            if y + 34.0 >= vis_top {
                let few = few_at.is_some_and(|f| i >= f);
                let row = Rect::new(left, y, right - left, 34.0);
                let line = y + 5.0 + base(LH, BODY) + pen.hair / 2.0;
                // Use the full ship key (including the Lesta suffix); never link a truncated id.
                let ship = Id::of(&s.ship);
                let hit = (!s.ship.trim().is_empty() && ship.as_str() == s.ship).then_some(Hit::ShipHistory(ship));
                let hover = hit.is_some() && v.hover == hit;
                if let Some(hit) = hit {
                    if hover {
                        pen.fill(row.x, row.y, row.w, row.h, 0.0, HOVER);
                    }
                    pen.hit(row, hit);
                }
                pen.hairline(row.x, row.y, row.w);
                let info = a.ships.get(&s.ship);
                let tier = info.map_or("", |i| recent::tier(i.tier));
                let name = recent::ship_name(&s.ship, &a.ships, pen.zh);
                let mut x = spans[0].0;
                if !narrow {
                    pen.text(tier, x, line, Align::Left, quiet);
                    x += pen.width(tier, quiet).max(24.0) + S1;
                }
                // the way to its history stands after the name: the last column ends at the scrollbar
                let way = if hit.is_some() { S1 + pen.width("›", quiet) } else { 0.0 };
                let named = pen.ell(&name, x, line, spans[0].1 - x - way, Align::Left, (BODY, 600, if few { MUTE } else { INK }));
                if hit.is_some() {
                    pen.text("›", x + named + S1, line, Align::Left, (TEXT, 400, if hover { LINK } else { MUTE }));
                }
                figures(pen, &s.g, &spans, head_indices.len() - 1, line, narrow, clan);
                let title = recent::ship_title(info.map_or(0, |i| i.tier), &name);
                pen.say(row, "group", Words::Table(recent::group_tip_for(&title, &s.g, clan), false), true, NAV - 17.0);
            }
            y += 34.0;
        }
    });
    pen.grow(card_at, bottom - top);
    bottom
}

/// The columns of 总体数据 and 单船数据 and the gap between them, one set for both so that a measure is as wide in one as in
/// the other: the name, 场, 评分, 胜率, 伤害, 击杀, 经验, and what 单船数据 has beside them where there is room.
fn figure_cols(w: f32) -> (&'static [f32], f32) {
    match w {
        _ if narrowest(w) => (&[0.0, 26.0, 76.0, 68.0, 64.0, 42.0, 50.0], S1),
        w if w >= 800.0 => (&[0.0, 34.0, 132.0, 72.0, 72.0, 46.0, 56.0, 72.0, 66.0], 6.0),
        w if w >= 720.0 => (&[0.0, 30.0, 128.0, 72.0, 68.0, 42.0, 54.0, 68.0], 6.0),
        w if wide(w) => (&[0.0, 26.0, 124.0, 72.0, 68.0, 42.0, 54.0], 6.0),
        _ => (&[0.0, 26.0, 110.0, 72.0, 68.0, 40.0, 54.0], 6.0),
    }
}

/// Where a head of 总体数据 and 单船数据 goes: the first at the left, 评分 centred (when shown), the figures at the right.
fn head_at(spans: &[(f32, f32)], i: usize, clan: bool) -> (f32, Align) {
    match i {
        0 => (spans[0].0, Align::Left),
        2 if !clan => ((spans[2].0 + spans[2].1) / 2.0, Align::Center),
        _ => (spans[i].1, Align::Right),
    }
}

/// The first `n` figures of a row of 总体数据 or 单船数据 in the columns after the name, on the baseline `line`.
fn figures(pen: &mut Pen, g: &Group, spans: &[(f32, f32)], n: usize, line: f32, narrow: bool, clan: bool) {
    let all = recent::cells(g, !narrow);
    for (j, (text, color)) in all.iter().enumerate().filter(|&(j, _)| !(clan && j == 1)).map(|(_, cell)| cell).take(n).enumerate() {
        let is_pr = !clan && j == 1;
        let fg = match color {
            Some(c) if !(clan && matches!(j, 2 | 3)) => hex(*c),
            _ => INK,
        };
        let ink = (if is_pr { TEXT } else { BODY }, 400, fg);
        let (x, align) = head_at(spans, j + 1, clan);
        // a rating whose bracket does not fit (`Super Unicum (+553)`) goes without it
        let bare;
        let text = if is_pr && pen.width(text, ink) > spans[2].1 - spans[2].0 {
            bare = recent::rating_cell(g.pr, false).0;
            &bare
        } else {
            text
        };
        if is_pr {
            // still too wide without it ("Super Unicum" in the narrowest table): smaller, then cut
            let room = spans[2].1 - spans[2].0;
            let size = [TEXT, NOTE].into_iter().find(|s| pen.width(text, (*s, 400, fg)) <= room).unwrap_or(MICRO);
            pen.ell(text, x, line, room, Align::Center, (size, 400, fg));
            continue;
        }
        pen.text(text, x, line, align, ink);
    }
}

#[cfg(test)]
mod perf_tests {
    use super::super::tests::{Flat, lists, long_day};
    use super::*;

    #[test]
    fn only_short_windows_offer_a_daily_list_and_clickable_points() {
        for n in [1u16, 7, 14, 15, 30, 90, 91, 365] {
            let mut a = recent::Answer { stats_days: Some(n), ..Default::default() };
            for i in 0..n {
                let date = recent::local_date(1_735_689_600 + u64::from(i) * 86_400);
                let total = Group { battles: 8, wins: 3, win: 37.5, ..Default::default() };
                a.summary.days.insert(date, Card { total, ..Default::default() });
            }
            let total = Group { battles: u32::from(n) * 8, wins: u32::from(n) * 3, win: 37.5, ..Default::default() };
            a.summary.periods.insert("selected".into(), Some(Card { total, ..Default::default() }));
            let got = Got { answer: a, down: false };
            let d = lists(&got, &[]);
            for (width, height) in [(480., 720.), (1060., 720.), (1366., 768.), (2560., 1440.)] {
                for (lang, _) in Lang::ALL {
                    let prefs = Prefs { lang, ..Default::default() };
                    let v = View { tab: Tab::Stats, size: (width, height), prefs, ..Default::default() };
                    let p = super::super::page(&Model::default(), &d, &v, &Flat);
                    assert!(p.hits.iter().any(|h| h.1 == Hit::PeriodToggle));
                    let has_days = p.hits.iter().any(|h| matches!(h.1, Hit::Day(Some(_))));
                    assert_eq!(has_days, n <= 14);
                    assert_eq!(p.hits.iter().any(|h| matches!(h.1, Hit::DayPage(_))), n == 14);
                    if n > 14 {
                        assert!(!p.tips.iter().any(|t| matches!(t.1, "daily_win" | "daily_wo")));
                        let points = p.tips.iter().filter(|t| t.1 == "period_point").count();
                        let expected = match n { 15 => 3, 30 => 5, 90 => 14, 91 => 4, 365 => 12, _ => unreachable!() };
                        assert_eq!(points, expected, "{n} days at {width} in {lang:?}");
                        let title = crate::lang::t(if n <= 90 { "每周胜率" } else { "每月胜率" });
                        assert!(p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text == &*title)));
                        assert!(p.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text.ends_with('▾'))),
                            "period arrow: {n} days at {width} in {lang:?}");
                    }
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn dense_daily_chart_keeps_all_dates_actionable_and_both_end_labels_visible() {
        for n in [1, 7, 30, 90, 365] {
            let mut summary = recent::Summary::default();
            for i in 0..n {
                let date = recent::local_date(1_735_689_600 + i as u64 * 86_400);
                let total = Group { battles: 100, win: if i % 2 == 0 { 100.0 } else { 0.0 }, ..Default::default() };
                let lean = recent::Lean { spread: 0.5, punish: 1.0, carry: 1.0, ..Default::default() };
                summary.days.insert(date, Card { total, lean: Some(lean), ..Default::default() });
            }
            for w in [480., 640., 1060., 2048.] {
                for (lang, _) in Lang::ALL {
                    let v = View { size: (w, 480.), prefs: Prefs { lang, ..Default::default() }, ..Default::default() };
                    let mut pen = Pen::new(&v, &Flat);
                    daily(&mut pen, &summary, &Card::default(), false, &v, 0.0);
                    assert_eq!(pen.hits.len(), n);
                    assert_eq!(pen.tips.iter().filter(|(_, k)| *k == "daily_win").count(), n);
                    for ((r, hit), day) in pen.hits.iter().zip(summary.days.keys()) {
                        assert_eq!(*hit, Hit::Day(Some(Day::of(day))));
                        assert!(r.w > 0.0);
                    }
                    assert!(pen.hits.windows(2).all(|p| p[0].0.right() <= p[1].0.x + 0.01));
                    if n > 1 {
                        assert!(pen.items.iter().any(|it| matches!(&it.kind, Kind::Line { points, width, .. } if *width == 2.5 && points.len() == n)));
                    }
                    let ticks: Vec<_> = pen.items.iter().filter_map(|it| match &it.kind {
                        Kind::Text { text, x, .. } if text.len() == 5 && text.as_bytes()[2] == b'-' => Some((text.as_str(), *x)),
                        _ => None,
                    }).collect();
                    assert_eq!(ticks.first().unwrap().0, &summary.days.keys().next().unwrap()[5..]);
                    assert_eq!(ticks.last().unwrap().0, &summary.days.keys().next_back().unwrap()[5..]);
                    let width = pen.width("100 场", (15.0, 500, MUTE));
                    assert!(ticks.windows(2).all(|p| p[1].1 - p[0].1 >= width), "{n}, {w}, {lang:?}");
                    assert!(ticks.last().unwrap().1 + width * 0.5 <= pen.pane.1);
                    if n <= 7 && w >= 1060.0 { assert_eq!(ticks.len(), n); }
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn daily_chart_does_not_list_a_year_of_missing_matchmaking_data() {
        let mut summary = recent::Summary::default();
        for i in 0..365 {
            summary.days.insert(recent::local_date(1_735_689_600 + i * 86_400), Card::default());
        }
        let v = View { size: (480., 400.), ..Default::default() };
        let mut pen = Pen::new(&v, &Flat);
        let bottom = daily(&mut pen, &summary, &Card::default(), false, &v, 0.0);
        assert!(bottom < 265.0);
        assert!(pen.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, .. } if text.contains("365"))));
    }

    fn scrolled(at: f32) -> Scroll {
        let mut s = Scroll::default();
        s.fit(100.0, 1e5);
        s.jump(at);
        s
    }

    #[test]
    fn ship_history_uses_the_whole_visible_row_after_sorting() {
        let mut card = Card::default();
        for (ship, win) in [("3340711376", 40.), ("3340711376L", 60.), ("", 20.), ("123456789012345L", 10.)] {
            card.ships.push(recent::ShipRow { ship: ship.into(), g: Group { battles: 5, win, ..Default::default() } });
        }
        for width in [480., 1060.] {
            for clan in [false, true] {
                let stats = Stats { sort: Some((By::Win, true)), ..Default::default() };
                let v = View { size: (width, 720.), tab: Tab::Stats, stats, ..Default::default() };
                let mut pen = Pen::new(&v, &Flat);
                ships_table(&mut pen, &Answer::default(), &card, None, clan, &v, 0.);
                let links: Vec<_> = pen.hits.iter().filter_map(|(r, hit)| match hit {
                    Hit::ShipHistory(id) => Some((*r, id.as_str())),
                    _ => None,
                }).collect();
                assert_eq!(links.len(), 2);
                assert_eq!((links[0].1, links[1].1), ("3340711376L", "3340711376"));
                assert_eq!(links[0].0.bottom(), links[1].0.y);
                let head = pen.hits.iter().find(|(_, hit)| *hit == Hit::Sort(Some(By::Win))).unwrap().0;
                assert_eq!(head.bottom(), links[0].0.y);
                for (r, _) in links {
                    let bar = if pen.ships.is_some() { BAR } else { 0. };
                    assert_eq!((r.x, r.right(), r.h), (pen.pane.0, pen.pane.1 - bar, 34.));
                }
            }
        }
    }

    #[test]
    fn viewport_culling_keeps_height_and_skips_offscreen_rows() {
        let mut got = long_day(36);
        let (day_key, newest_id, oldest_id) = {
            let (k, card) = got.answer.summary.days.iter_mut().next_back().unwrap();
            if let Some(base) = card.ships.first().cloned() {
                card.ships = (0..30).map(|i| recent::ShipRow { ship: format!("perf_ship_{i}"), ..base.clone() }).collect();
            }
            let newest = card.rows.last().unwrap().id.clone();
            let oldest = card.rows.first().unwrap().id.clone();
            (k.clone(), newest, oldest)
        };
        let day = Some(Day::of(&day_key));
        let d = lists(&got, &[]);
        let open_hits = |p: &Page| p.hits.iter().filter(|(_, h)| matches!(h, Hit::Open(_))).count();

        let top_v = View { tab: Tab::Stats, size: (840.0, 3000.0), scale: 1.0, stats: Stats { day, shown: day, ..Default::default() }, ..Default::default() };
        let top_p = super::super::page(&Model::default(), &d, &top_v, &Flat);
        let bot_v = View { stats: Stats { rows: scrolled(1e5), ships: scrolled(1e5), ..top_v.stats }, ..top_v };
        let bot_p = super::super::page(&Model::default(), &d, &bot_v, &Flat);

        // Heights and scrollbar metrics are identical regardless of scroll offset.
        assert_eq!(top_p.heights, bot_p.heights);
        assert_eq!(top_p.rows, bot_p.rows);
        assert_eq!(top_p.ships, bot_p.ships);
        assert_eq!(top_p.rows.unwrap().content, 36.0 * 36.0);
        // Culled folded tables emit only visible rows (plus 1-row top margin), never all 36 battles.
        assert!(open_hits(&top_p) < 16, "expected culled rows at top, got {}", open_hits(&top_p));
        assert!(open_hits(&bot_p) < 16, "expected culled rows at bottom, got {}", open_hits(&bot_p));
        assert!(top_p.hits.iter().any(|(_, h)| *h == Hit::Open(Id::of(&newest_id))));
        assert!(!top_p.hits.iter().any(|(_, h)| *h == Hit::Open(Id::of(&oldest_id))));
        assert!(!bot_p.hits.iter().any(|(_, h)| *h == Hit::Open(Id::of(&newest_id))));
        assert!(bot_p.hits.iter().any(|(_, h)| *h == Hit::Open(Id::of(&oldest_id))));

        // Unfolded inside PAGE_H: pane content height matches unclipped layout while offscreen rows are skipped.
        let tall_v = View { tab: Tab::Stats, size: (840.0, 4000.0), scale: 1.0, stats: Stats { day, shown: day, open: [true; 2], ..Default::default() }, ..Default::default() };
        let tall_p = super::super::page(&Model::default(), &d, &tall_v, &Flat);
        let clip_top = super::super::page(&Model::default(), &d, &View { size: (840.0, PAGE_H), ..tall_v }, &Flat);
        let clip_bot = super::super::page(&Model::default(), &d, &View { size: (840.0, PAGE_H), pane: scrolled(1e5), ..tall_v }, &Flat);
        assert_eq!(clip_top.heights, tall_p.heights);
        assert_eq!(clip_top.pane.unwrap().content, clip_bot.pane.unwrap().content);
        assert!(clip_top.scene.items.len() < tall_p.scene.items.len());
        assert!(clip_bot.scene.items.len() < tall_p.scene.items.len());
    }

    #[test]
    fn neutral_dark_daily_legend_matches_bars_and_lines() {
        for n in [2, 7] {
            let mut summary = recent::Summary::default();
            for i in 0..n {
                let date = recent::local_date(1_735_689_600 + i * 86_400);
                let total = Group { battles: 100, win: 52.0, ..Default::default() };
                let lean = recent::Lean { spread: 0.5, punish: 1.0, carry: 1.0, ..Default::default() };
                summary.days.insert(date, Card { total, lean: Some(lean), ..Default::default() });
            }
            for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
                let prefs = Prefs { dark: true, dark_style, ..Default::default() };
                let v = View { size: (1450., 720.), prefs, ..Default::default() };
                let mut pen = Pen::new(&v, &Flat);
                daily(&mut pen, &summary, &Card::default(), false, &v, 0.0);
                dark::apply(&mut pen.items, dark_style);
                // One swatch plus one coloured segment per day.
                for rgb in [0xd58a50, 0x42b5c7] {
                    assert_eq!(pen.items.iter().filter(|i| matches!(i.kind, Kind::Fill { color, .. }
                        if color == hex(rgb))).count(), n as usize + 1);
                }
                for rgb in [0xeeeeee, 0x9da6af, 0x787878] {
                    assert!(pen.items.iter().any(|i| matches!(&i.kind, Kind::Line { color, points, .. }
                        if *color == hex(rgb) && points.len() == if rgb == 0x787878 { 2 } else { n as usize })));
                }
                assert_eq!(pen.tips.iter().filter(|(_, key)| *key == "daily_win").count(), n as usize);
            }
        }
    }

    #[test]
    fn dark_daily_labels_do_not_converge_on_the_last_two_days() {
        let mut summary = recent::Summary::default();
        for i in 0..7 {
            let date = recent::local_date(1_735_689_600 + i * 86_400);
            let total = Group { battles: 8, win: 37.5, ..Default::default() };
            let lean = recent::Lean { spread: 0.5, punish: 1.0, carry: 1.0, ..Default::default() };
            summary.days.insert(date, Card { total, lean: Some(lean), ..Default::default() });
        }
        for dark_style in [DarkStyle::Graphite, DarkStyle::Fog] {
            let prefs = Prefs { dark: true, dark_style, ..Default::default() };
            for width in [1000., 1060., 1450.] {
                let v = View { size: (width, 720.), prefs, ..Default::default() };
                let mut pen = Pen::new(&v, &Flat);
                daily(&mut pen, &summary, &Card::default(), false, &v, 0.);
                let xs: Vec<_> = pen.items.iter().filter_map(|i| match &i.kind {
                    Kind::Text { text, x, .. } if text == "37.50%" => Some(*x),
                    _ => None,
                }).collect();
                let w = pen.width("37.50%", (15., 600, INK));
                assert_eq!(xs.len(), 7);
                assert!(xs.windows(2).all(|pair| pair[1] - pair[0] >= w));
                assert!(xs[6] + w * 0.5 <= pen.pane.1);
            }
        }
    }
}
