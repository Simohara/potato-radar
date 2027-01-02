//! The window's content as a draw list: a `Model` in, a `Scene` out, no window needed. Every size and colour was ported
//! from the web UI (removed on 2026-12-15; it is in Git history); where CSS laid text out, the arithmetic is written out here.
#[cfg(test)]
mod dump;
#[cfg(test)]
pub(crate) mod shots;
#[cfg(test)]
pub(crate) mod tests;
mod after;
mod contribution;
pub use contribution::Pick as ContributionPick;
pub(crate) use contribution::accepts as accepts_contribution;
mod dark;
pub mod feel;
mod focus;
mod grid;
use grid::*;
mod help;
mod history;
mod history_filter;
pub use history_filter::ShipFilter;
mod letter;
mod notebook;
mod order;
mod parts;
mod pen;
mod playback;
mod review;
mod roster;
mod row;
mod settings;
mod side;
pub mod stats;
mod tags;
mod update;
mod why;
use crate::battle::*;
use crate::fonts::{FontFamily, FontSlot};
use crate::joint::{Dealt, Volatility};
pub use crate::lang::Lang;
use crate::recent::{self, By, Table};
pub use radar_core::plan_a::Mode;
use kit::scene::{Align, Color, Face, IconStyle, Item, Kind, Look, Rect, Scene, TextMeasure, TextStyle};
use kit::scroll::Scroll;
use kit::text::ellipsis;
use pen::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;
pub use focus::SINK_GLOW;
pub(crate) use help::{privacy_url, site_url};
pub use order::{next as next_order, Order, SortBy};
#[cfg(test)]
pub use parts::account_label;
/// How long 局势易变 stays lit, and unlit, while it is high.
pub const BLINK: f32 = 0.5;
pub use row::{Card, Cells, Dyes, Names, Row, Set, Slot};
pub use side::{ALERT_PULSE, LOCK_ASKS, lock_asks, lock_wait, mini, pressing, side_color, sinker};
pub use stats::{AuthorReplyView, FeedbackStatus, FeedbackView, GameRow, Got, Lists};
pub use tags::Quick;
pub use why::WhyTab;
#[cfg(test)]
pub use why::WHY_GLOW;
pub(crate) use why::{fade as why_fade, fades_in as why_fades_in, news as why_news, trackable};
pub(crate) use tags::{TAG as TAG_ROW, landing as tag_landing};

/// The mini window as it comes, and how far its edges and corners can be dragged: the width in DIPs, and the scale.
pub const MINI: (f32, f32) = (260.0, 202.0);
pub const MINI_MIN_W: f32 = 220.0;
pub const MINI_MAX_W: f32 = 560.0;
pub const MINI_MIN_SCALE: f32 = 0.7;
pub const MINI_MAX_SCALE: f32 = 2.0;
/// Width of the left column.
/// The left column; 220 since 2026-12-16 (user: "能不能加宽窗体+缩短左边的边栏来达到同样的效果", "220加这个").
const SIDE: f32 = 220.0;
/// Portrait / narrow-strip breakpoint: only below `NARROW_BP` width, or when taller than wide and narrower than
/// `PORTRAIT_BP`, does the left sidebar collapse into a compact top bar and the roster stack vertically.
pub const NARROW_BP: f32 = 640.0;
pub const PORTRAIT_BP: f32 = 720.0;

/// True only for narrow-strip or narrow-portrait windows (`w < 640` or `w < h && w < 720`).
pub fn is_compact(size: (f32, f32)) -> bool {
    size.0 < NARROW_BP || (size.0 < size.1 && size.0 < PORTRAIT_BP)
}
/// Room a scrollbar takes; the thumb has 2 left and right of it.
const BAR: f32 = 10.0;
/// Where the tab bar ends: it stays, what is under it scrolls.
const NAV: f32 = 53.0;
/// Fixed height of the main window on every tab (`12v12` 海猴式 阵容 fits without a scroll bar); taller pages scroll in `v.pane`.
pub const PAGE_H: f32 = 720.0;

const INK: Color = Color::hex(0x14171a, 1.0);
const MUTE: Color = Color::hex(0x59626b, 1.0);
const LINE: Color = Color::hex(0xe8ebee, 1.0);
const HOVER: Color = Color::hex(0xf0f2f4, 1.0);
const GROUND: Color = Color::hex(0xf6f7f8, 1.0);
const WHITE: Color = Color::hex(0xffffff, 1.0);
const US: Color = Color::hex(0x11603f, 1.0);
const THEM: Color = Color::hex(0xa3282a, 1.0);
const EVEN: Color = Color::hex(0x3d4650, 1.0);
const DEAD: Color = Color::hex(0x9aa2ab, 1.0);
/// A weak score, and the marks that say a player's numbers flatter him.
const WARN: Color = Color::hex(0xbd4312, 1.0);
/// The user's share is done.
const GOLD: Color = Color::hex(0xffc94d, 1.0);
/// 有新版 in the tab bar.
const LINK: Color = Color::hex(0x1f6feb, 1.0);
/// A side with less than this share of its known damage named is drawn faint: much of it cannot be seen from here.
const FAINT: f64 = 0.8;
/// Swings listed before the rest is summed up in one line.
const TOLD: usize = 6;

/// What the hover tips say: crates/radar-app/assets/tips.json, written by Gemini for the user.
static TIPS: LazyLock<HashMap<String, String>> = LazyLock::new(|| serde_json::from_str(include_str!("../assets/tips.json")).unwrap_or_default());

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    /// The top quarter of the spinner's ring.
    Spin,
    Tick,
    /// The shackle of a padlock: closed, and swung up out of one side. The body is a `Fill` under it.
    Locked,
    Unlocked,
    Chevron,
    Gear,
    Moon,
    Sun,
}
/// Concrete font face identity embedded in `Font::Custom` so `kit`'s item-equality diff redraws immediately on font changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FontSpec {
    pub family: &'static str,
    pub max_weight: u16,
    pub fallback: Option<&'static str>,
}

/// The interface's own face, the stepless variable face for digits, the same with its own narrower figures,
/// user-chosen custom faces, and the hand the pennants are written in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Ui,
    Num,
    Big,
    Custom(FontSpec),
    Pennant,
}
impl Font {
    /// Inter's figures are easier to tell apart small, but a fifth wider: the big ones, as the left column's 66, stay Barlow's.
    pub(crate) fn of(size: f32) -> Font {
        if size < 24.0 { Font::Ui } else { Font::Big }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Style;
impl Look for Style {
    /// Section and place in it: what is redrawn together.
    type Id = (&'static str, usize);
    type Font = Font;
    type Icon = Icon;
    type Image = Picture;
    fn font_files() -> &'static [&'static [u8]] {
        &[
            include_bytes!("../assets/barlow-500.ttf"),
            include_bytes!("../assets/barlow-600.ttf"),
            include_bytes!("../assets/barlow-700.ttf"),
            include_bytes!("../assets/inter-num-vf.ttf"),
            // Barlow as it is
            include_bytes!("../assets/barlow-big-600.ttf"),
            include_bytes!("../assets/barlow-big-700.ttf"),
            include_bytes!("../assets/pennant-zh.ttf"),
            include_bytes!("../assets/pennant-tw.ttf"),
        ]
    }
    /// Kanji in a Japanese window are drawn as Japan writes them, Traditional Chinese as Taiwan does.
    fn face(font: Font) -> Face {
        match font {
            Font::Pennant => {
                // the brush of the Simplified ones has no Traditional characters
                let family = if crate::lang::now() == Lang::Tw { "LXGW ZhenKai Slab GB" } else { "Ma Shan Zheng" };
                Face { family, max_weight: 400, fallback: None }
            }
            Font::Custom(spec) => Face {
                family: spec.family,
                max_weight: spec.max_weight,
                fallback: spec.fallback.map(|fb| ((|c: char| c >= '\u{2e80}') as fn(char) -> bool, fb)),
            },
            Font::Ui | Font::Num | Font::Big => {
                let cjk = default_cjk();
                let (family, max_weight) = match font {
                    Font::Num => ("Inter Num", 900),
                    Font::Big => ("Barlow Big", 700),
                    _ => ("Barlow", 700),
                };
                Face { family, max_weight, fallback: Some((|c| c >= '\u{2e80}', cjk)) }
            }
        }
    }
    fn icon(icon: Icon) -> &'static str {
        match icon {
            Icon::Spin => "M2.611 2.611A5.5 5.5 0 0 1 10.389 2.611",
            Icon::Tick => "M3.8 10.1L8.1 14.2L16 4.2",
            Icon::Locked => "M4.6 8V5A3.4 3.4 0 0 1 11.4 5V8",
            Icon::Unlocked => "M4.6 8V4.2A3.4 3.4 0 0 1 11.2 3.1",
            Icon::Chevron => "M6 4L10 8L6 12",
            Icon::Gear => concat!(
                "M10.5 2H13.5L14.1 4.5L15.8 5.2L18 3.8L20.2 6L18.8 8.2L19.5 9.9L22 10.5",
                "V13.5L19.5 14.1L18.8 15.8L20.2 18L18 20.2L15.8 18.8L14.1 19.5L13.5 22",
                "H10.5L9.9 19.5L8.2 18.8L6 20.2L3.8 18L5.2 15.8L4.5 14.1L2 13.5",
                "V10.5L4.5 9.9L5.2 8.2L3.8 6L6 3.8L8.2 5.2L9.9 4.5L10.5 2",
                "M12 8.5A3.5 3.5 0 0 1 12 15.5A3.5 3.5 0 0 1 12 8.5"
            ),
            Icon::Moon => "M20.8 14A9 9 0 1 1 10 3.2A8 8 0 0 0 20.8 14",
            Icon::Sun => "M12 7A5 5 0 0 1 12 17A5 5 0 0 1 12 7M12 1V4M12 20V23M1 12H4M20 12H23M4.2 4.2L6.4 6.4M17.6 17.6L19.8 19.8M4.2 19.8L6.4 17.6M17.6 6.4L19.8 4.2",
        }
    }
    fn icon_style(icon: Icon) -> IconStyle {
        let (side, stroke) = match icon {
            Icon::Spin => (13.0, 2.0),
            Icon::Tick => (20.0, 2.8),
            Icon::Gear | Icon::Moon | Icon::Sun => (24.0, 2.0),
            Icon::Locked | Icon::Unlocked | Icon::Chevron => (16.0, 1.8),
        };
        IconStyle { view_box: (side, side), stroke, filled: false, miter: true }
    }
    fn image(picture: Picture) -> &'static [u8] {
        match picture {
            Picture::Rainbow => include_bytes!("../assets/rainbow.png"),
            Picture::News(i) => crate::news::bytes(i),
            Picture::Pennant => include_bytes!("../assets/pennant.png"),
            Picture::Folds => include_bytes!("../assets/pennant-folds.png"),
            Picture::Curtain => include_bytes!("../assets/curtain.png"),
            Picture::Beam => include_bytes!("../assets/beam.png"),
            Picture::Medal(i) => crate::flags::MEDALS[usize::from(i)].1,
            Picture::WechatTip => include_bytes!("../assets/wechat-tip.png"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Picture {
    Rainbow,
    /// A picture of the release notes, as `news::picture` numbered it.
    News(u8),
    /// The cloth of a pennant of 领奖台, nothing written on it.
    Pennant,
    /// The shadows of its folds, over the writing.
    Folds,
    /// What the pennants hang before: a curtain, to be stretched to any size, and the light on each.
    Curtain,
    Beam,
    /// A medal of 领奖台, by its place in `flags::MEDALS`.
    Medal(u8),
    /// WeChat reward QR code shown on the 帮助/赞赏 Sponsor sub-page.
    WechatTip,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Focus,
    Roster,
    Numbers,
    /// 战绩
    Stats,
    History,
    Settings,
    Notebook,
    /// 帮助/赞赏: the questions players ask most, and the sponsor page (`help.rs`)
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HelpTab {
    #[default]
    Help,
    Sponsor,
}

/// A category of 全部设置 (`settings.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    Display,
    Replays,
    Game,
    Share,
    Model,
    Update,
    Keys,
    Lab,
}

/// Where a playback was asked for: from 设置, or from a battle, over just now or opened from the history.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReplayFrom {
    #[default]
    Settings,
    After,
    Detail,
}

/// A day (`2026-12-11`) or a battle (`20261211_025530`) as a key that can be copied.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Key<const N: usize>(pub [u8; N]);
impl<const N: usize> Default for Key<N> {
    fn default() -> Self {
        Key([0; N])
    }
}
pub type Day = Key<10>;
pub type Id = Key<15>;
impl<const N: usize> Key<N> {
    pub fn of(s: &str) -> Self {
        let mut k = [0; N];
        let mut end = s.len().min(N);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        k[..end].copy_from_slice(&s.as_bytes()[..end]);
        Key(k)
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("").trim_end_matches('\0')
    }
}

/// What the user has done to the 战绩 page; it outlives a look at a battle and a change of day.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stats {
    /// The day picked, None for the selected period; `shown` follows it once the old one has faded.
    pub day: Option<Day>,
    pub shown: Option<Day>,
    /// Pages of active days, newest first. The total stays on every page.
    pub day_page: usize,
    pub period_open: bool,
    pub invalid_days: bool,
    /// The per-battle table and the ship table unfolded.
    pub open: [bool; 2],
    pub sort: Option<(By, bool)>,
    /// The column picked in the day chart.
    pub pick: Option<Id>,
    pub rows: Scroll,
    pub ships: Scroll,
    /// The row a battle was opened from: it lights up on the way back.
    pub flash: Option<Id>,
}

/// (feedback), something takes its new state (state), something new comes in (entrance), what was held or thrown comes to
/// rest (settle). The table has no motion of a length of its own but the few that play a sequence.
pub(crate) mod anim {
    use kit::motion::{Ease, parse_ease};
    use std::sync::LazyLock;

    fn parsed(name: &str) -> Ease {
        parse_ease(name).expect("valid GSAP ease")
    }

    pub const FEEDBACK_D: f32 = 0.12;
    pub const STATE_D: f32 = 0.20;
    pub const ENTER_D: f32 = 0.28;
    pub const SETTLE_D: f32 = 0.45;

    /// Colours and opacity.
    pub static FADE: LazyLock<Ease> = LazyLock::new(|| parsed("power2.out"));
    /// Coming to a place without going past it.
    pub static COME: LazyLock<Ease> = LazyLock::new(|| parsed("power3.out"));
    /// Coming to a place a little past it and back.
    pub static LAND: LazyLock<Ease> = LazyLock::new(|| parsed("back.out(1.35)"));
    pub static GO: LazyLock<Ease> = LazyLock::new(|| parsed("power2.in"));

    // feedback
    pub use self::{GO as DAY_OUT, GO as PAGE_LEAVE, LAND as TIP_IN};
    pub const PAGE_LEAVE_D: f32 = 0.06;
    pub const DAY_OUT_D: f32 = 0.07;
    pub const TIP_D: f32 = FEEDBACK_D;

    // state
    pub use self::{COME as DRAWER_OPEN, LAND as DAY_MARKER};
    pub static DRAWER_CLOSE: LazyLock<Ease> = LazyLock::new(|| parsed("power2.inOut"));
    pub const DAY_MARKER_D: f32 = STATE_D;
    pub const DRAWER_OPEN_D: f32 = STATE_D;
    pub const DRAWER_CLOSE_D: f32 = STATE_D;
    pub const MODAL_BG_D: f32 = STATE_D;
    pub const PAGE_FADE_D: f32 = STATE_D;

    // entrance
    pub use self::{COME as DATA_CARD, FADE as DATA_COUNT, FADE as MODAL_BG, FADE as PAGE_FADE, FADE as SIDE_COLOR, LAND as DATA_BAR, LAND as MODAL_CARD};
    pub static PAGE_SLIDE: LazyLock<Ease> = LazyLock::new(|| parsed("back.out(1.15)"));
    pub const PAGE_SLIDE_D: f32 = ENTER_D;
    pub const MODAL_CARD_D: f32 = ENTER_D;
    pub const DATA_CARD_D: f32 = ENTER_D;
    pub const DATA_BAR_D: f32 = ENTER_D;
    pub const DATA_COUNT_D: f32 = ENTER_D;
    pub const SIDE_COLOR_D: f32 = ENTER_D;
    /// A page's lines come in one after the other, those from the eighth on together.
    pub const STAGGER: f32 = 0.012;
    pub const STAGGERED: f32 = 7.0;
    pub const ARRIVE_D: f32 = PAGE_SLIDE_D + STAGGERED * STAGGER;

    // settle
    pub static ALERT_PULSE: LazyLock<Ease> = LazyLock::new(|| parsed("power3.out"));
    /// 阵容 sorted anew (user, 2026-12-31: "动画用gasp"): `Flip.from(rows, { duration: .32, ease: 'power3.out', stagger: .012 })`.
    pub use self::COME as ROWS;
    pub const ROW_D: f32 = 0.32;
    pub const ROW_STAGGER: f32 = 0.012;
    /// Until the last of twelve is there.
    pub const ROWS_D: f32 = ROW_D + 11.0 * ROW_STAGGER;

    pub use self::{COME as PODIUM_WORDS, FADE as PODIUM_BEAM, GO as PODIUM_OUT};
    pub static PODIUM_HEIGHT: LazyLock<Ease> = LazyLock::new(|| parsed("power3.inOut"));
    pub static PODIUM_HALL: LazyLock<Ease> = LazyLock::new(|| parsed("power1.inOut"));
    pub static PODIUM_DROP: LazyLock<Ease> = LazyLock::new(|| parsed("back.out(1.5)"));
    pub static PODIUM_SPRING: LazyLock<Ease> = LazyLock::new(|| parsed("back.out(2)"));
    pub static PODIUM_FADE: LazyLock<Ease> = LazyLock::new(|| parsed("power1.out"));
    /// Until the words under the last of six pennants are in.
    pub const PODIUM_D: f32 = 1.25;

    /// place goes, then the new one comes, the lowest of them `WHY_STAGGER` after the first; the card's edge keeps up with them.
    pub const WHY_OUT_D: f32 = 0.08;
    pub const WHY_IN_D: f32 = 0.24;
    pub const WHY_STAGGER: f32 = 0.12;
    pub const WHY_CARD_D: f32 = 0.26;
    pub const WHY_D: f32 = WHY_STAGGER + WHY_OUT_D + WHY_IN_D;

    pub(crate) fn ease_at(curve: &LazyLock<Ease>, t: f32, d: f32) -> f32 {
        match t {
            t if t <= 0.0 => 0.0,
            t if t >= d => 1.0,
            t => curve.at(f64::from(t / d)) as f32,
        }
    }
}

/// Seconds since each motion started (infinite: done), and where it started from. Sampled by the app once a frame,
/// so that the page stays a pure function of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fx {
    /// The detail fades out; then the new one comes in block by block, its numbers counting from `from`.
    pub out: f32,
    pub enter: f32,
    /// The bars and the daily lines grow: on a new day, and on coming to the page.
    pub grow: f32,
    /// Banner gap, PR, then the five tiles, before the day changed.
    pub from: [f32; 7],
    /// The day marker: the row it slides from.
    pub marker: f32,
    pub marker_from: f32,
    /// Unfolding: since, and the height it starts from; per table.
    pub fold: [(f32, f32); 2],
    pub pick: f32,
    /// Leaving a page, then entering the next, and which way (1: deeper, −1: back).
    pub leave: f32,
    pub arrive: f32,
    pub dir: f32,
    /// What the pointer and a choice set moving.
    pub feel: feel::Feel,
    /// Help / Sponsor sub-page switch and FAQ category switch.
    pub help_tab: f32,
    pub help_tab_dir: f32,
    pub help_cat: f32,
    pub help_cat_dir: f32,
    /// Drawers: roster player detail, FAQ answer, feedback card, notebook tag fold, notebook person panel, release fold.
    pub roster_open: f32,
    pub section: (Option<usize>, f32),
    /// Since the rows of the roster were put in another order, where each was (infinite: not on show), and whether the
    /// divisions came together or apart with it.
    pub order: f32,
    pub order_from: [[f32; 12]; 2],
    pub regrouped: bool,
    pub help_open: f32,
    pub feedback_open: f32,
    pub book_fold: (Option<usize>, f32),
    pub book_open: f32,
    pub release_fold: (Option<usize>, f32),
    /// Modal dialog entrance.
    pub modal: f32,
    /// The left column's colour going from `side_from`.
    pub side: f32,
    pub side_from: u32,
    pub flash: f32,
    /// Since the tip showed.
    pub tip: f32,
    /// Since the mini panel's alert changed to a new one.
    pub alert: f32,
    /// The same of its 沉没风险 row.
    pub sinker: f32,
    /// The newest first warning of 沉没风险 (`SinkRow::alert`), and since when.
    pub sink: (u64, f32),
    /// The lines of 胜率解读 something new came up on (`story::Row::key`), and since when.
    pub why: [(u8, f32); 4],
    /// Since 详情 of 胜率解读 was opened, shut or turned to another page; what was on show before, and how high it stood.
    pub why_turn: f32,
    pub why_from: (Option<WhyTab>, f32),
    /// Since 局势易变 turned high; infinite while it is not.
    pub volatile: f32,
    /// Since the mini window's open padlock began to ask to be shut; infinite while it does not. Not part of `moving`:
    /// the big window has no part in it.
    pub lock: f32,
    /// Since 领奖台 was switched to the look it has now.
    pub podium: f32,
}
impl Default for Fx {
    fn default() -> Self {
        let done = f32::INFINITY;
        Fx {
            out: done,
            enter: done,
            grow: done,
            from: [0.0; 7],
            marker: done,
            marker_from: 0.0,
            fold: [(done, 0.0); 2],
            pick: done,
            leave: done,
            arrive: done,
            dir: 1.0,
            feel: feel::Feel::default(),
            help_tab: done,
            help_tab_dir: 1.0,
            help_cat: done,
            help_cat_dir: 1.0,
            roster_open: done,
            help_open: done,
            feedback_open: done,
            book_fold: (None, done),
            book_open: done,
            release_fold: (None, done),
            section: (None, done),
            order: done,
            order_from: [[done; 12]; 2],
            regrouped: false,
            modal: done,
            side: done,
            side_from: 0,
            flash: done,
            tip: done,
            alert: done,
            sinker: done,
            sink: (0, done),
            why: [(u8::MAX, done); 4],
            why_turn: done,
            why_from: (None, 0.0),
            volatile: done,
            lock: done,
            podium: done,
        }
    }
}
impl Fx {
    /// 局势易变 on yellow now: half a second on, half a second off. Not part of `moving`: two frames a second, over a game.
    pub fn blink(&self) -> bool {
        self.volatile % (2.0 * BLINK) < BLINK
    }
    /// How far the row of a player is still from its new place at `y`, the `nth` from the top.
    pub fn slide(&self, enemy: bool, i: usize, nth: u8, y: f32) -> f32 {
        let from = self.order_from[usize::from(enemy)][i.min(11)];
        if self.order >= anim::ROWS_D || !from.is_finite() {
            return 0.0;
        }
        (from - y) * (1.0 - anim::ease_at(&anim::ROWS, self.order - f32::from(nth.min(11)) * anim::ROW_STAGGER, anim::ROW_D))
    }
    /// How much there is of what names the divisions, which has another place now.
    pub(crate) fn regrouping(&self) -> f32 {
        if self.regrouped { anim::ease_at(&anim::PAGE_FADE, self.order, anim::ROW_D) } else { 1.0 }
    }
    /// Something is still on its way: the window needs frames.
    pub fn moving(&self) -> bool {
        self.out < anim::DAY_OUT_D
            || self.enter < 0.42
            || self.grow < 0.56
            || self.marker < anim::DAY_MARKER_D
            || self.fold.iter().any(|f| f.0 < anim::DRAWER_OPEN_D)
            || self.pick < 0.20
            || self.leave < anim::PAGE_LEAVE_D
            || self.arrive < anim::ARRIVE_D
            || self.feel.moving
            || self.help_tab < anim::PAGE_SLIDE_D
            || self.help_cat < anim::PAGE_SLIDE_D
            || self.roster_open < anim::DRAWER_OPEN_D
            || self.section.1 < anim::DRAWER_OPEN_D
            || self.order < anim::ROWS_D
            || self.help_open < anim::DRAWER_OPEN_D
            || self.feedback_open < anim::DRAWER_OPEN_D
            || self.book_fold.1 < anim::DRAWER_OPEN_D
            || self.book_open < anim::DRAWER_OPEN_D
            || self.release_fold.1 < 0.20
            || self.modal < anim::MODAL_CARD_D
            || self.side < anim::SIDE_COLOR_D
            || self.flash < 0.75
            || self.tip < anim::TIP_D
            || self.alert.min(self.sinker) < ALERT_PULSE.0
            || self.sink.1 < SINK_GLOW.0
            || self.why_turn < anim::WHY_D
            || self.podium < anim::PODIUM_D
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle {
    Dark,
    HardwareAcceleration,
    Zh,
    /// 船名使用游戏本地翻译: reads the player's own game mo files (mutually exclusive with `Zh`).
    LocalNames,
    Karma,
    Yuyuko,
    /// 主播模式: the names as the streamer mod shows them.
    Streamer,
    /// The full win model (Mode::Full) or the one without extra requests.
    Full,
    Personal,
    /// The joint model's from the battles of every account played here.
    PersonalOperator,
    /// 沉没风险, on 重点 itself.
    Sink,
    /// 胜率解读, on 重点 itself.
    Why,
    /// 领奖台 of a finished battle unfolded, and its look: medals or pennants. Both on its heading.
    Podium,
    Medals,
    /// Looks for a newer release at every start.
    Update,
    /// 匿名统计: each account counted once in the stats release's downloads.
    Stats,
    Relay,
    /// Whether the battles of one mode go up (`radar_core::upload::MODES`, the same order as `Prefs::uploads`).
    Upload(usize),
}

/// A figure the roster can show beside a player (user, 2026-12-17: "可以把所有的字段都加到可选项目里，反正就五个，让他们自己挑").
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fig {
    ShipBattles,
    ShipWin,
    ShipSameDiv,
    ShipDamage,
    ShipFrags,
    ShipSurvival,
    Battles,
    Win,
    Xp,
    Pr,
    Damage,
    Survival,
    Solo,
    SameDiv,
    Karma,
    Score,
    /// 综合实力, random battles only.
    Strength,
    Pull,
    /// Known once the battle runs; a dash before.
    Dealt,
    LiveXp,
    Spot,
    Ratio,
    Hp,
}
impl Fig {
    /// In the order the layout page lists them (user, 2026-12-17: "该玩家能拿到的全部信息都作为备选字段").
    pub const ALL: [Fig; 23] = [
        Fig::ShipBattles,
        Fig::ShipWin,
        Fig::ShipSameDiv,
        Fig::ShipDamage,
        Fig::ShipFrags,
        Fig::ShipSurvival,
        Fig::Battles,
        Fig::Win,
        Fig::Xp,
        Fig::Pr,
        Fig::Damage,
        Fig::Survival,
        Fig::Solo,
        Fig::SameDiv,
        Fig::Karma,
        Fig::Score,
        Fig::Strength,
        Fig::Pull,
        Fig::Dealt,
        Fig::LiveXp,
        Fig::Spot,
        Fig::Ratio,
        Fig::Hp,
    ];
    /// The most the roster shows (user, 2026-12-17: "最多五项", then "最多显示六项").
    pub const MOST: usize = 6;
    /// Its name over its column, and in the panel that picks them.
    pub fn name(self) -> &'static str {
        match self {
            Fig::ShipBattles => "船场次",
            Fig::ShipWin => "船胜率",
            Fig::ShipSameDiv => "船同排",
            Fig::ShipDamage => "船场均",
            Fig::ShipFrags => "船击沉",
            Fig::ShipSurvival => "船存活",
            Fig::Battles => "总场次",
            Fig::Win => "总胜率",
            Fig::Xp => "经验",
            Fig::Pr => "PR",
            Fig::Damage => "总场均",
            Fig::Survival => "总存活",
            Fig::Solo => "单排",
            Fig::SameDiv => "同排",
            Fig::Karma => "人品",
            Fig::Score => "评分",
            Fig::Strength => "综合实力",
            Fig::Pull => "分量",
            Fig::Dealt => "伤害",
            Fig::LiveXp => "局经验",
            Fig::Spot => "点亮",
            Fig::Ratio => "表现",
            Fig::Hp => "血量",
        }
    }
    /// What the panel says it is.
    pub fn long(self) -> &'static str {
        match self {
            Fig::ShipBattles => "单船场次",
            Fig::ShipWin => "本船综合胜率",
            Fig::ShipSameDiv => "本船同排胜率",
            Fig::ShipDamage => "单船场均",
            Fig::ShipFrags => "本船场均击沉",
            Fig::ShipSurvival => "本船存活率",
            Fig::Battles => "账号场次",
            Fig::Win => "账号胜率",
            Fig::Xp => "平均经验",
            Fig::Pr => "账号PR",
            Fig::Damage => "账号场均伤害",
            Fig::Survival => "账号存活率",
            Fig::Solo => "账号单排胜率",
            Fig::SameDiv => "账号同排胜率",
            Fig::Karma => "人品",
            Fig::Score => "评分",
            Fig::Strength => "综合实力",
            Fig::Pull => "分量",
            Fig::Dealt => "本局伤害",
            Fig::LiveXp => "本局经验",
            Fig::Spot => "点亮伤害",
            Fig::Ratio => "本局表现",
            Fig::Hp => "剩余血量",
        }
    }
}

/// A band of the mini panel under its head (user, 2026-12-17: "悬浮窗也做成可以自选显示拖动的"; "加个组队队友实时打出的
/// 伤害"; "结算之后也有修正"; "时间比分不需要，加上为什么跳的字段").
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Band {
    /// The enemy ship worth most to sink, and the next.
    Target1,
    Target2,
    /// 还得打: the damage line by the chance now, the band its progress.
    Goal,
    /// The most pressing alert, red (`pressing`).
    Alert,
    /// The user's division mates, each his damage on the colour of his showing.
    Mate1,
    Mate2,
    /// 我的胜率贡献 / 车队胜率贡献 (纸面分量 before).
    Carry,
    /// 为什么跳: the newest swing and what caused it.
    Why,
    /// 沉没风险: the ship of ours likeliest to sink, else theirs, amber (`sinker`).
    Sink,
}
impl Band {
    pub const ALL: [Band; 9] = [Band::Target1, Band::Target2, Band::Goal, Band::Alert, Band::Mate1, Band::Mate2, Band::Carry, Band::Why, Band::Sink];
    /// The most bands under the head.
    pub const MOST: usize = 7;
    /// A target's band is taller: its name is larger.
    pub fn height(self) -> f32 {
        if matches!(self, Band::Target1 | Band::Target2) { 31.0 } else { 26.0 }
    }
}
/// The mini panel's bands until others are picked: the four of old, and 沉没风险 (user, 2026-12-24: "从重点那里拆出来，变成一个单独的项").
pub const BANDS_MINI: [Option<Band>; Band::MOST] = [Some(Band::Target1), Some(Band::Target2), Some(Band::Goal), Some(Band::Alert), Some(Band::Sink), None, None];
/// The mini panel's size for its bands: the head (44), each band and the gap of 2 over it, 4 round the edge (202 for
/// `BANDS_MINI`).
pub fn mini_size(bands: &[Option<Band>; Band::MOST]) -> (f32, f32) {
    (MINI.0, 4.0 + 44.0 + bands.iter().flatten().map(|b| 2.0 + b.height()).sum::<f32>() + 4.0)
}

/// 评分来源: what the roster's 评分 is, on the centre line, in its column, in 均分 and when sorted by (user, 2026-12-30:
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    /// This ship's score, few battles on it leaning on the account's.
    #[default]
    Ship,
    /// The account's PR, as in the PR column.
    Account,
    /// 综合实力, random battles only: the others keep `Ship`.
    Strength,
}
impl Rating {
    /// As the user named them (2026-12-31: "单船表现,账号表现,综合实力").
    pub fn name(self) -> &'static str {
        match self {
            Self::Ship => "单船表现",
            Self::Account => "账号表现",
            Self::Strength => "综合实力",
        }
    }
}

/// The roster's layout, in `layout.json` beside ui.json: the layout page (`/layout` of the local server, a plain web
/// page, user 2026-12-17: "都不用写套壳了，就是一个网页") writes it, the window reads it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Layout {
    pub ape: bool,
    /// Slot k: line one for 0–2, line two for 3–5, left to right.
    #[serde(default = "ship_first", deserialize_with = "any_figs")]
    pub figs: [Option<Fig>; Fig::MOST],
    /// The six once the battle runs (`Prefs::shown`); none in a layout.json from before, which shows `figs` then too.
    #[serde(deserialize_with = "some_figs", skip_serializing_if = "Option::is_none")]
    pub figs_live: Option<[Option<Fig>; Fig::MOST]>,
    /// The mini panel's bands, top down; a layout.json from before has `BANDS_MINI`.
    #[serde(deserialize_with = "any_bands")]
    pub mini: [Option<Band>; Band::MOST],
    /// The mini panel's 不透明度, 0–100 (view/side.rs `layers`); 100, as it always was, in a layout.json from before.
    #[serde(deserialize_with = "any_opacity")]
    pub mini_opacity: u8,
    /// Divisions together on top (`Prefs::together`); none in a layout.json from before, unpicked defaults to true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<bool>,
    /// 单船表现 in a layout.json from before it, as that showed; `Radar::migrate_score` has the word on those never saved.
    #[serde(default, deserialize_with = "any_rating")]
    pub score: Rating,
    /// 全部单行: everyone on one line, whatever `ape` says.
    pub one: bool,
    /// The parts of a row, and those once the battle runs. None in a layout.json from before 2026-12-30: `figs` and
    /// `figs_live` (`Prefs::row`). The page goes on writing those, for an older version to read.
    #[serde(deserialize_with = "row::some_row", skip_serializing_if = "Option::is_none")]
    pub row: Option<Row>,
    #[serde(deserialize_with = "row::some_row", skip_serializing_if = "Option::is_none")]
    pub row_live: Option<Row>,
    /// The parts once the battle is settled (`Prefs::row_settled`).
    #[serde(deserialize_with = "row::some_row", skip_serializing_if = "Option::is_none")]
    pub row_after: Option<Row>,
    /// What has its colours off.
    pub plain: Set<Dyes>,
    pub card: Set<Card>,
    /// What an opened player is shown without.
    pub hide: Set<Cells>,
}
impl Default for Layout {
    fn default() -> Self {
        Prefs::default().layout()
    }
}
/// A source this version does not know is 单船表现.
fn any_rating<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rating, D::Error> {
    Ok(Rating::deserialize(serde_json::Value::deserialize(d)?).unwrap_or_default())
}
/// As `any_figs`; null (or anything not a list) is none picked.
fn some_figs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[Option<Fig>; Fig::MOST]>, D::Error> {
    let saved = serde_json::Value::deserialize(d)?;
    Ok(saved.as_array().map(|s| std::array::from_fn(|i| s.get(i).and_then(|v| Fig::deserialize(v).ok()))))
}
/// As `any_figs`, the bands picked closed up: a name this version does not know is left out.
fn any_bands<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Option<Band>; Band::MOST], D::Error> {
    let saved: Vec<Band> = Vec::<serde_json::Value>::deserialize(d)?.iter().filter_map(|v| Band::deserialize(v).ok()).collect();
    Ok(std::array::from_fn(|i| saved.get(i).copied()))
}
/// A whole number of 0–100, as the layout page reads it; anything else is the default.
fn any_opacity<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let saved = serde_json::Value::deserialize(d)?.as_f64();
    Ok(saved.filter(|n| n.fract() == 0.0 && (0.0..=100.0).contains(n)).map_or(100, |n| n as u8))
}
impl Layout {
    pub const FILE: &str = "layout";
    /// From `layout.json`; None when there is none yet (or it is no JSON at all).
    pub fn read() -> Option<Self> {
        kit::platform::read(&radar_core::data::dir(), Self::FILE, |text| serde_json::from_str(text).ok())
    }
    pub fn write(self) -> std::io::Result<()> {
        let text = serde_json::to_string(&self).map_err(std::io::Error::other)?;
        kit::platform::write_atomic(&radar_core::data::dir(), Self::FILE, &text)
    }
}

/// Turning dark mode off keeps this choice for the next time it is turned on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DarkStyle {
    Graphite,
    Fog,
    #[default]
    #[serde(other)]
    Original,
}

/// The settings: Chinese ship names, and what an opened player shows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Prefs {
    pub dark: bool,
    pub hardware_acceleration: bool,
    pub dark_style: DarkStyle,
    pub zh: bool,
    /// 船名使用游戏本地翻译: ship names come from the player's game files (preference alone; the runtime also needs
    /// local translation detection to succeed). Off by default, as before this feature existed.
    #[serde(default)]
    pub local_ship_names: bool,
    pub karma: bool,
    pub yuyuko: bool,
    /// Which name a map goes by.
    pub maps: Maps,
    pub model: Mode,
    pub personal: bool,
    /// 共享个人修正: for who plays several accounts. Off, each account by itself.
    pub personal_operator: bool,
    pub sink: bool,
    pub why: bool,
    /// "默认是徽章的样式即可", "默认显示吧"); a ui.json from before them shows it, with medals.
    pub podium: bool,
    pub medals: bool,
    /// 战绩 and 历史 were left on 全部账号; off, they open on the account last played.
    pub all_accounts: bool,
    pub update: bool,
    pub stats: bool,
    /// The shared stats cache: asked first, fed what this computer fetched, a check now and then between battles
    pub relay: bool,
    pub lang: Lang,
    /// The window about what goes to the author's server has been answered; till then neither 收集对局信息帮助进行改进
    /// nor 匿名统计 sends anything (user, 2026-12-17: "下次更新后直接弹框告诉用户有这回事"). Off in a ui.json from before it.
    pub share_asked: bool,
    /// The modes whose battles go up, in the order of `radar_core::upload::MODES` (random, ranked, clan, operations);
    /// with 收集对局信息帮助进行改进 only (user, 2026-12-17: "上传按各个模式区分，让玩家分别打勾选择"). All on in a
    /// ui.json from before them.
    pub uploads: [bool; 4],
    /// 全部双行, 海猴式 until 2026-12-30. Off, 关键人双行 (自定义 until then): the key players on two lines and the rest on
    /// one (user, 2026-12-17: "就是简约那个开关，切换会海猴式还是自定义的自适应式面板").
    /// Kept in `layout.json` (`Layout`); a ui.json from before it still has it, read once for the first layout.json.
    #[serde(skip_serializing)]
    pub ape: bool,
    /// The roster's figures beside each player, three on line one and three on line two; in `layout.json` as `ape`.
    #[serde(default = "ship_first", deserialize_with = "any_figs", skip_serializing)]
    pub figs: [Option<Fig>; Fig::MOST],
    /// The mini panel's bands (`Layout::mini`), never in ui.json.
    #[serde(skip)]
    pub mini: [Option<Band>; Band::MOST],
    /// `Layout::mini_opacity`, never in ui.json.
    #[serde(skip)]
    pub mini_opacity: u8,
    /// `Layout::group`, never in ui.json.
    #[serde(skip)]
    pub group: Option<bool>,
    /// `Layout::figs_live`, never in ui.json.
    #[serde(skip)]
    pub figs_live: Option<[Option<Fig>; Fig::MOST]>,
    /// `Layout::score`, never in ui.json.
    #[serde(skip)]
    pub score: Rating,
    /// `Layout::one`, `row`, `row_live`, `plain`, `card` and `hide`, never in ui.json.
    #[serde(skip)]
    pub one: bool,
    #[serde(skip)]
    pub row: Option<Row>,
    #[serde(skip)]
    pub row_live: Option<Row>,
    #[serde(skip)]
    pub row_after: Option<Row>,
    #[serde(skip)]
    pub plain: Set<Dyes>,
    #[serde(skip)]
    pub card: Set<Card>,
    #[serde(skip)]
    pub hide: Set<Cells>,
    /// The head the roster is sorted by, from high to low or not; None: as in the game. Here and not in `layout.json`:
    /// each click would tell a layout page left open that another one had saved.
    #[serde(deserialize_with = "order::any_sort")]
    pub sort: Option<(SortBy, bool)>,
    /// 主播模式: every name the streamer mod hides drawn as it shows it, `Player_007` (user, 2026-12-17: "对齐那个mod即可";
    pub streamer: bool,
    /// Separate custom font family, stepless weight, and size percentage for UI text and numeric figures.
    /// `font_weight` / `font_size` keep their legacy names for numeric weight (400..=800; default 700) and numeric size (85..=125; default 100).
    #[serde(default, skip_serializing_if = "FontFamily::is_none_ref")]
    pub ui_font: FontFamily,
    #[serde(default = "default_ui_font_weight")]
    pub ui_font_weight: u16,
    #[serde(default = "default_font_size")]
    pub ui_font_size: u8,
    #[serde(default, skip_serializing_if = "FontFamily::is_none_ref")]
    pub num_font: FontFamily,
    #[serde(default = "default_font_weight")]
    pub font_weight: u16,
    #[serde(default = "default_font_size")]
    pub font_size: u8,
}

pub const UI_FONT_WEIGHT_MIN: u16 = 300;
pub const UI_FONT_WEIGHT_MAX: u16 = 800;
pub const UI_FONT_WEIGHT_DEFAULT: u16 = 400;
pub const FONT_WEIGHT_MIN: u16 = 400;
pub const FONT_WEIGHT_MAX: u16 = 800;
pub const FONT_WEIGHT_DEFAULT: u16 = 700;
pub const FONT_SIZE_MIN: u8 = 85;
pub const FONT_SIZE_MAX: u8 = 125;
pub const FONT_SIZE_DEFAULT: u8 = 100;

fn default_ui_font_weight() -> u16 {
    UI_FONT_WEIGHT_DEFAULT
}
fn default_font_weight() -> u16 {
    FONT_WEIGHT_DEFAULT
}
fn default_font_size() -> u8 {
    FONT_SIZE_DEFAULT
}

pub fn clamp_ui_font_weight(w: u16) -> u16 {
    w.clamp(UI_FONT_WEIGHT_MIN, UI_FONT_WEIGHT_MAX)
}

pub fn clamp_font_weight(w: u16) -> u16 {
    w.clamp(FONT_WEIGHT_MIN, FONT_WEIGHT_MAX)
}

pub fn clamp_font_size(pct: u8) -> u8 {
    pct.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX)
}

pub(crate) fn default_cjk() -> &'static str {
    crate::misans::family().unwrap_or(match crate::lang::now() {
        Lang::Ja => "Yu Gothic UI",
        Lang::Tw => "Microsoft JhengHei UI",
        _ => "Microsoft YaHei UI",
    })
}
impl Prefs {
    pub fn fonts_customized(&self) -> bool {
        self.ui_font.is_some()
            || clamp_ui_font_weight(self.ui_font_weight) != UI_FONT_WEIGHT_DEFAULT
            || clamp_font_size(self.ui_font_size) != FONT_SIZE_DEFAULT
            || self.num_font.is_some()
            || clamp_font_weight(self.font_weight) != FONT_WEIGHT_DEFAULT
            || clamp_font_size(self.font_size) != FONT_SIZE_DEFAULT
    }

    pub fn font_family(&self, slot: FontSlot) -> Option<&'static str> {
        match slot {
            FontSlot::Ui => self.ui_font.as_str(),
            FontSlot::Num => self.num_font.as_str(),
        }
    }

    pub fn set_font_family(&mut self, slot: FontSlot, family: Option<&'static str>) {
        match slot {
            FontSlot::Ui => self.ui_font = FontFamily(family),
            FontSlot::Num => self.num_font = FontFamily(family),
        }
    }

    /// What of these is kept in `layout.json`, and taken from it: the only two places that go through its fields, so that
    /// no way of writing the file drops one.
    pub fn layout(&self) -> Layout {
        let Prefs { ape, figs, figs_live, mini, mini_opacity, group, score, one, row, row_live, row_after, plain, card, hide, .. } = *self;
        Layout { ape, figs, figs_live, mini, mini_opacity, group, score, one, row, row_live, row_after, plain, card, hide }
    }
    pub fn set_layout(&mut self, l: Layout) {
        let Layout { ape, figs, figs_live, mini, mini_opacity, group, score, one, row, row_live, row_after, plain, card, hide } = l;
        *self = Prefs { ape, figs, figs_live, mini, mini_opacity, group, score, one, row, row_live, row_after, plain, card, hide, ..*self };
    }
    fn neutral_dark(&self) -> bool {
        self.dark && self.dark_style != DarkStyle::Original
    }

    /// The six beside each player: once the battle runs, those picked for it (user, 2026-12-17: "不能开打前和开打后显示
    /// 不同的信息吗"), or those for before it when none were.
    pub fn shown(&self, live: bool) -> [Option<Fig>; Fig::MOST] {
        if live { self.figs_live.unwrap_or(self.figs) } else { self.figs }
    }
    /// Divisions together on top with a bar in their colour, or where their classes put them with a numbered chip
    /// (user, 2026-12-17: "自选界面里还可以选择是否把组队的放在一起显示"); unpicked defaults to grouped (`true`) in
    /// every kind of row (user, 2026-12-21: "海猴式默认车队还是放在一起显示的").
    pub fn together(&self) -> bool {
        self.group.unwrap_or(true)
    }
}
/// The figures as saved, however many there were (a ui.json from when five was the most has five): cut or padded to
/// `MOST`; a name this version does not know (from a newer one) is an empty slot.
fn any_figs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Option<Fig>; Fig::MOST], D::Error> {
    let saved = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(std::array::from_fn(|i| saved.get(i).and_then(|v| Fig::deserialize(v).ok())))
}
impl Default for Prefs {
    fn default() -> Self {
        // user, 2026-12-12: "默认是请求军团的完整版,带勾选,去掉勾之后才不勾选"; 2026-12-16: "下版本发版默认把个人修正勾上吧"
        Self {
            dark: false,
            hardware_acceleration: true,
            dark_style: DarkStyle::Original,
            zh: true,
            local_ship_names: false,
            karma: true,
            yuyuko: true,
            maps: Maps::Asia,
            model: Mode::Full,
            personal: true,
            personal_operator: false,
            sink: true,
            why: true,
            podium: true,
            medals: true,
            all_accounts: false,
            update: true,
            stats: true,
            relay: true,
            lang: Lang::Zh,
            share_asked: false,
            uploads: [true; 4],
            ape: true,
            figs: FIGS,
            mini: BANDS_MINI,
            mini_opacity: 100,
            group: None,
            figs_live: None,
            score: Rating::Strength,
            one: false,
            row: None,
            row_live: None,
            row_after: None,
            plain: Set::default(),
            card: Set::of(&row::CARD),
            hide: Set::default(),
            sort: None,
            streamer: false,
            ui_font: FontFamily(None),
            ui_font_weight: UI_FONT_WEIGHT_DEFAULT,
            ui_font_size: FONT_SIZE_DEFAULT,
            num_font: FontFamily(None),
            font_weight: FONT_WEIGHT_DEFAULT,
            font_size: FONT_SIZE_DEFAULT,
        }
    }
}
/// New installs and the layout page's reset use 账号优先. Existing files without a pick keep 单船优先.
pub const FIGS: [Option<Fig>; Fig::MOST] =
    [Some(Fig::Battles), Some(Fig::Win), Some(Fig::Pr), Some(Fig::ShipBattles), Some(Fig::ShipWin), Some(Fig::ShipDamage)];

pub(crate) fn ship_first() -> [Option<Fig>; Fig::MOST] {
    [Fig::ShipBattles, Fig::ShipWin, Fig::ShipDamage, Fig::Battles, Fig::Win, Fig::Xp].map(Some)
}

/// A global hotkey binding (Win32 `MOD_*` flags + virtual key code).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct HotkeyBind {
    pub modifiers: u32,
    pub vk: u32,
}
impl HotkeyBind {
    /// Whether it may be a global hotkey, which takes the key from every program: not a modifier alone or an IME's
    /// synthetic key, and a key one types with (letters, digits, signs, Space, Enter, Tab, Backspace) only with Ctrl,
    /// Alt or Win. F keys, Insert, the number pad and the like do on their own.
    pub fn is_valid(self) -> bool {
        match self.vk {
            0 | 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C | 0xE5 | 0xE7 => false,
            0x08 | 0x09 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 => self.modifiers & 0x000B != 0,
            _ => true,
        }
    }

    pub fn format(self) -> String {
        let mut parts = Vec::new();
        if self.modifiers & 0x0002 != 0 {
            parts.push("Ctrl");
        }
        if self.modifiers & 0x0001 != 0 {
            parts.push("Alt");
        }
        if self.modifiers & 0x0004 != 0 {
            parts.push("Shift");
        }
        if self.modifiers & 0x0008 != 0 {
            parts.push("Win");
        }
        let key = match self.vk {
            0x08 => "Backspace".into(),
            0x09 => "Tab".into(),
            0x0D => "Enter".into(),
            0x1B => "Esc".into(),
            0x20 => "Space".into(),
            0x21 => "PgUp".into(),
            0x22 => "PgDn".into(),
            0x23 => "End".into(),
            0x24 => "Home".into(),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2D => "Ins".into(),
            0x2E => "Del".into(),
            0x70..=0x87 => format!("F{}", self.vk - 0x6F),
            0x30..=0x39 | 0x41..=0x5A => String::from(self.vk as u8 as char),
            0x60..=0x69 => format!("Num{}", self.vk - 0x60),
            0xC0 => "`".into(),
            0xBD => "-".into(),
            0xBB => "=".into(),
            0xDB => "[".into(),
            0xDD => "]".into(),
            0xDC => "\\".into(),
            0xBA => ";".into(),
            0xDE => "'".into(),
            0xBC => ",".into(),
            0xBE => ".".into(),
            0xBF => "/".into(),
            _ => format!("VK_{:02X}", self.vk),
        };
        parts.push(&key);
        parts.join("+")
    }
}

/// What can be pointed at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Tab(Tab),
    /// Overflow `···` menu in the nav bar, and its full-window dismiss backdrop.
    NavMore,
    NavDismiss,
    NavTheme,
    /// A player: enemy or not, and the row.
    Player(bool, usize),
    /// A section's title in the opened player, to unfold it or fold it again (`roster::SECTIONS`).
    Section(usize),
    /// The menu of a right click on one (`tags::menu`): the tag offered in this place, put on him or taken off.
    QuickTag(usize),
    Retry,
    /// A battle of 战绩 or 历史, to open; and the way back from it.
    Open(Id),
    Back,
    /// A row of the day list: a day, or the period total.
    Day(Option<Day>),
    PeriodToggle,
    PeriodDays(u16),
    PeriodCustom,
    DayPage(usize),
    /// A day's heading in the history: to that day's stats.
    DayLink(Day),
    /// A column of the day chart.
    Pick(Id),
    Fold(Table),
    /// A ship table header: sort by it, or back to the default order.
    Sort(Option<By>),
    /// A head of the roster: sort both teams by it (`next_order`).
    Order(SortBy),
    /// Jump from a statistics row to the complete history of that ship.
    ShipHistory(Id),
    ShipDivision(Option<u8>),
    ClearShip,
    /// Switches the active battle mode (随机 / 排位 / 军团战) on 战绩 and 历史.
    Mode(recent::BattleMode),
    /// Switches the active account on 战绩 and 历史 when rows from more than one account exist.
    Account,
    /// Asks /recent again after it failed.
    Reload,
    Toggle(Toggle),
    /// 详情 of 胜率解读 and its pages; a ship or a zone (`story::Row::key`) to track, or to leave again.
    Why,
    WhyTab(WhyTab),
    Contribution(Option<ContributionPick>),
    Pin(u8),
    /// 界面设置 by the roster's tabs: the layout page in the browser.
    Figs,
    /// 设置: a category of 全部设置, or 快捷设置.
    Topic(Option<Topic>),
    /// One of the three names a map goes by, in 设置.
    Maps(Maps),
    DarkStyle(DarkStyle),
    /// One of the three languages, in 设置.
    Lang(Lang),
    /// 设置 → 显示: 强制更新解析 of 船名使用游戏本地翻译, and its info icon (click to unfold the explanation).
    LocalNamesRefresh,
    LocalNamesInfo,
    /// The project's website, and its Privacy Policy page (Store edition), in 设置.
    Site,
    Privacy,
    /// Opens the staged manual friends-mod folder in Explorer (Store edition).
    OpenModFolder,
    /// The newest exe over a mirror, offered in 设置 and in the window when an update could not be done.
    Manual,
    /// Starts importing the last 30 days' replays, in 设置.
    Import,
    ImportDays(u8),
    Export,
    ImportData,
    ExportLog,
    /// 检查更新 in 设置: looks for a newer release, or opens the window about the one found.
    Check,
    /// The two answers of that window; the second also closes it after a failure.
    UpdateNow,
    UpdateLater,
    /// Closes the one-time window that says 个人修正 is now on.
    Told,
    /// 确定 of the one-time window about what goes to the author's server.
    Shared,
    /// 小窗 in the tab bar.
    Mini,
    /// The mini window told to close from outside the program: it has no button for it.
    MiniClose,
    /// One of the game installs in 设置, and the row under them that picks a folder by hand.
    Game(usize),
    GameDir,
    /// Pins the mini window, so that the mouse goes through it, and frees it again.
    Lock,
    /// 录像回放 (实验): the row in 设置 that picks a replay; the button on a finished battle; the curve of the strip, to
    /// drag along; one of its swings.
    Replay,
    ReplayBattle,
    /// Battle id and the displayed second of a post-battle swing.
    ReplayTurn(Id, u32),
    Scrub,
    Node(usize),
    /// the user's own, ＋记一条, one of his lines to say anew or take away (newest first), and 展开全部 / 收起.
    NoteTag(usize),
    NoteMake,
    NoteAdd,
    NoteEdit(usize),
    NoteDel(usize),
    NoteAll,
    /// 小本本's page: someone in section `0` (最近) or `1 + i` (foldable section `i`), opened under his row or closed;
    /// 导入好友分组; foldable section header; delete a tag group; delete a person from his opened panel.
    Book(usize, u64),
    BookFold(usize),
    BookDropTag(usize),
    BookDropPerson,
    /// 小本本's two pages, 标签 or not; there, the tag offered in this place, to drag or delete; and ＋新标签.
    BookTags(bool),
    TagRow(usize),
    TagDrop(usize),
    TagNew,
    Contacts,
    WatchList,
    /// A question of 帮助, opened under its row or closed, and its top-level category pill.
    Help(usize),
    HelpCat(usize),
    /// 帮助/赞赏: switch between 帮助 and 赞赏 sub-pages, and open the Afdian or Buy Me a Coffee page.
    HelpTab(HelpTab),
    SponsorAfdian,
    SponsorBmc,
    /// 帮助和反馈: the 反馈 entry, multi-line input box, send and cancel buttons, and author replies modal.
    Feedback,
    FeedbackInput,
    FeedbackSend,
    FeedbackCancel,
    FeedbackReplies,
    FeedbackRepliesClose,
    /// 导入好友分组's groups read from the game, one to tick (`View::pick`; `Pick` above is 阵容's), and 导入选中的; the window that asks
    /// before the mod goes into the game: 装 and 不装.
    Group(usize),
    MapTag(usize),
    PickTarget(usize, usize),
    PickTargetCustom(usize),
    Take,
    ModYes,
    ModNo,
    /// 设置's 删除 mod beside 主播模式: the friends mod out of every build, 主播模式 off.
    DropMod,
    /// The scrollbar thumbs of the right pane, the history in it, the two tables of 战绩, the release log, and the left sidebar.
    PaneBar,
    ListBar,
    RowsBar,
    ShipsBar,
    LogBar,
    SideBar,
    /// Global UI scale percentage (80, 90, 100, 110) in 设置.
    UiScale(u8),
    /// Font pickers, stepless UI/numeric weight and size sliders, and reset button in 设置 → 显示.
    FontPick(FontSlot),
    FontChoose(Option<usize>),
    FontPickClose,
    UiFontWeight,
    UiFontSize,
    FontWeight,
    FontSize,
    FontReset,
    /// Global hotkey recorder and clear buttons in 设置 (0 = the big window up or away, 1 = switch Focus/Roster).
    HotkeyRecord(usize),
    HotkeyClear(usize),
    /// Release log dialogs: toggle row `i`, toggle all, open GitHub releases, close after-update dialog.
    Release(usize),
    FoldAll,
    Releases,
    Seen,
    /// 更新日志 and 致舰长 at the foot of the left column (`letter.rs`), and 关闭 of the window either opens.
    Foot(Foot),
    FootClose,
}
/// What the links at the foot of the left column open: every release's notes, and the author's letter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Foot {
    Log,
    Letter,
}
impl Hit {
    pub fn is_bar(self) -> bool {
        matches!(self, Hit::PaneBar | Hit::ListBar | Hit::RowsBar | Hit::ShipsBar | Hit::LogBar | Hit::SideBar)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    Latest,
    /// The check failed: why.
    Failed(&'static str),
    /// A newer release is known and its window is not open: a battle is on, or the user said later.
    Found,
    /// The window is open: the notes and the two answers; then the download, in bytes so far; then why it failed.
    Asking,
    Loading(u64),
    Broken(&'static str),
    /// The new exe is in place, waiting for the current battle to end before restarting; `true` while its notice is open.
    Waiting(bool),
}

/// What the user has done to the page, how far round the spinners are (0..1), and the window's client area: its size
/// in DIPs, and pixels per DIP.
#[derive(Clone, Copy, Default)]
pub struct View {
    pub tab: Tab,
    pub open: Option<(bool, usize)>,
    /// A bit for each section of the opened player that is unfolded; the same for the next player opened, until the program ends.
    pub sections: u8,
    /// The roster's order while `prefs.sort` says one.
    pub order: Option<Order>,
    /// 胜率解读: the page of its details that is open, and what is tracked. Both are of one battle.
    pub why: Option<WhyTab>,
    pub contribution: Option<ContributionPick>,
    pub contribution_from: Scroll,
    pub estimate: contribution::Calculation,
    pub pin: Option<u8>,
    /// 小本本's page: whether the opened player's lines are all on show (opened person and open sections live in `Radar` / `Lists`).
    pub note_all: bool,
    /// 小本本 shows 标签; and the tag dragged there: its place, and how far down it is from it.
    pub book_tags: bool,
    pub tag_drag: Option<(usize, f32)>,
    /// 帮助: the question opened, the active category, and the active sub-page (帮助 / 赞赏).
    pub help: Option<usize>,
    pub help_cat: usize,
    pub help_tab: HelpTab,
    /// 设置: the category of 全部设置 on show; none: 快捷设置.
    pub topic: Option<Topic>,
    /// 设置 → 显示: the info paragraph of 船名使用游戏本地翻译 is unfolded.
    pub local_names_info: bool,
    /// 导入好友分组: the groups ticked, a bit each by their place in `Lists::found`; the window asking whether the
    /// mod may go into the game is open, and for which of the two that use it.
    pub pick: u32,
    /// WatchList import: which row currently has its target-tag selector expanded.
    pub map_open: Option<usize>,
    pub import_days: Option<u8>,
    pub mod_ask: Option<Ask>,
    pub hover: Option<Hit>,
    /// Where the pointer has rested long enough for a tip.
    pub tip: Option<(f32, f32)>,
    pub turn: f32,
    /// Where 有新版 is in its breath, 0 to 1.
    pub breath: f32,
    /// Where the unread author-reply envelope is in its bounce cycle, 0 to 1.
    pub envelope: f32,
    /// 界面设置 has not been clicked since the update that brought its presets, and glints on the envelope's clock (user,
    /// 2026-12-31: "更新后界面设置闪光，点击过后不闪").
    pub figs_new: bool,
    /// Number of unread author replies shown as the bouncing golden envelope in the nav bar.
    pub replies_unread: usize,
    /// Whether the author replies modal is open (scrolls by `log`).
    pub replies_open: bool,
    /// Of the right pane, and of the history in it, and of the left sidebar.
    pub pane: Scroll,
    pub list: Scroll,
    pub side: Scroll,
    pub nav_menu: bool,
    pub ui_scale: f32,
    /// System font picker modal currently open for UI or numeric text (scrolls by `log`).
    pub font_pick: Option<FontSlot>,
    pub capturing_hotkey: Option<usize>,
    pub hotkeys: [Option<HotkeyBind>; 2],
    pub hotkey_conflict: [bool; 2],
    /// Leave the previous numbers labelled with their actual window while loading.
    pub pending_days: Option<u16>,
    pub stats: Stats,
    pub ship_filter: Option<ShipFilter>,
    /// Active battle mode shared by 战绩 and 历史; session-only.
    pub mode: recent::BattleMode,
    pub fx: Fx,
    /// The page a battle was opened from: the back link names it.
    pub from: Tab,
    /// The same of a playback.
    pub replay_from: ReplayFrom,
    pub prefs: Prefs,
    /// The mini window is open, so the tab bar has 隐藏小窗.
    pub mini_open: bool,
    /// The mini window is pinned: only its padlock answers.
    pub locked: bool,
    pub update: Update,
    /// The Microsoft Store version (`radar_core::data::store`): no updates of its own, and the author's server is only asked.
    pub store: bool,
    /// The one-time window that says 个人修正 is now on is open (`update::told`).
    pub told: bool,
    /// The same window, saying in red that the lagging friends mod is mended and 主播模式 off (`Radar::purge_mods`).
    pub purged: bool,
    /// The one-time window about what goes to the author's server is open (`update::share`).
    pub share_ask: bool,
    /// The window opened at the foot of the left column (`update::past`, `letter::window`); it scrolls by `log`.
    pub foot: Option<Foot>,
    /// Release log dialog state: bit `i` = release row `i` open (row 0 newest), list scroll, after-update previous version.
    pub fold: u64,
    pub log: Scroll,
    pub news: Option<&'static str>,
    pub size: (f32, f32),
    pub scale: f32,
    /// Previous frame's scrollbar presence: lets `page()` lay out at the narrowed width in one pass.
    pub bar_hint: bool,
}

/// Which section of 小本本 a row belongs to, by stable key rather than its current index.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BookSec {
    Recent,
    Tag(String),
    Untagged,
}
impl BookSec {
    pub(crate) fn from_section(key: Option<String>) -> Self {
        match key {
            Some(tag) => Self::Tag(tag),
            None => Self::Untagged,
        }
    }
    pub(crate) fn matches(&self, key: &Option<String>) -> bool {
        match (self, key) {
            (Self::Tag(a), Some(b)) => a == b,
            (Self::Untagged, None) => true,
            _ => false,
        }
    }
}

/// Who opens the shared confirm window (`notebook::ask_mod`, `View::mod_ask`):
/// putting the friends mod in for 小本本 or 主播模式, confirming a delete in 小本本, or saying (one button) that a
/// change of 小本本 could not be saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Notes,
    Streamer,
    DropTag,
    DropPerson(u64),
    NotSaved,
}

pub(crate) use history::{active_mode, hist_rows, mode_segments, Entry};
pub(crate) use stats::stats_mode_segments;
pub(crate) use notebook::BookIndex;
#[cfg(test)]
pub(crate) use notebook::section_keys as notebook_sections;
pub(crate) use notebook::target_choices as watchlist_target_choices;
pub(crate) use update::{OWN_LOG, before_entries, news_entries};

/// Something that scrolls: where it is seen, and how high all of it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub area: Rect,
    pub content: f32,
}
impl Bar {
    /// None when `area` shows all of `content`. `at` is made to fit.
    fn new(area: Rect, content: f32, at: &mut Scroll) -> Option<Bar> {
        let bar = Some(Bar { area, content }).filter(|b| b.content - b.area.h >= 0.5);
        Bar::fit(bar, at);
        bar
    }
    pub fn fit(bar: Option<Bar>, at: &mut Scroll) {
        let (view, content) = bar.map_or((0.0, 0.0), |b| (b.area.h, b.content));
        at.fit(view, content);
    }
    pub fn track(&self) -> Rect {
        Rect::new(self.area.right() - BAR, self.area.y, BAR, self.area.h)
    }
}

pub struct Page {
    pub scene: Scene<Style>,
    pub hits: Vec<(Rect, Hit)>,
    /// What has a tip, by its key in `TIPS`; the last one that holds the pointer counts.
    pub tips: Vec<(Rect, &'static str)>,
    pub spinning: bool,
    /// The height the content asks of the window.
    #[cfg_attr(not(test), allow(dead_code))]
    pub wanted: f32,
    pub pane: Option<Bar>,
    /// Whether the right pane committed to a vertical scrollbar (feed back into `View::bar_hint`).
    pub has_bar: bool,
    pub list: Option<Bar>,
    /// The two tables of 战绩 that scroll on their own while folded.
    pub rows: Option<Bar>,
    pub ships: Option<Bar>,
    /// The release list in the update / after-update dialog.
    pub log: Option<Bar>,
    /// The left sidebar scrollbar when content exceeds short window height.
    pub side: Option<Bar>,
    /// How tall the two tables of 战绩 are drawn, and 胜率解读 under its heading: an unfolding starts from there.
    pub heights: [f32; 3],
    /// What `feel` goes by from one page to the next: the marks of its rows of choices as drawn, its tick boxes, and
    /// the numbers that move, where they are going.
    pub marks: Vec<feel::Seen>,
    pub boxes: Vec<(Hit, bool)>,
    pub gauges: [Option<f32>; 2],
}

pub fn page(m: &Model, d: &Lists, v: &View, measure: &dyn TextMeasure) -> Page {
    crate::battle::streamer(m, v.prefs.streamer);
    // Keep the user's preferred PvP tab when this match ends.
    let roster;
    let v = if matches!(v.tab, Tab::Focus | Tab::Numbers) && m.battle.as_ref().is_some_and(Battle::allies_only) {
        roster = View { tab: Tab::Roster, ..*v };
        &roster
    } else {
        v
    };
    // a replayed battle has its strip under all of it
    let strip = d.playback.map_or(0.0, |_| playback::STRIP);
    let (w, h) = (v.size.0, v.size.1 - strip);
    let compact = is_compact(v.size);
    let pane_left = if compact { 0.0 } else { SIDE };
    let content_top = NAV + if compact { side::compact_h(m) } else { 0.0 };
    let area = Rect::new(pane_left, content_top, w - pane_left, (h - content_top).max(0.0));
    let draw_body = |offset: f32, narrow: bool| {
        let mut pen = Pen::new(v, measure);
        pen.clip = area;
        let content = if narrow {
            pen.pane.1 -= BAR;
            pen.section("pane");
            pen.item(Kind::PushClip { rect: area, radius: 0.0 });
            let start = content_top - offset;
            let content = body(&mut pen, m, d, v, start) - start + 22.0;
            pen.item(Kind::PopClip);
            content
        } else {
            body(&mut pen, m, d, v, content_top) - content_top + 22.0
        };
        (pen, content)
    };
    // Measure once when `bar_hint` matches reality; only re-run when scrollbar presence or clamped offset changes.
    let (mut pen, pane, at) = if v.bar_hint {
        let tried = v.pane.offset();
        let (narrow, content) = draw_body(tried, true);
        let mut at = v.pane;
        let pane = Bar::new(area, content, &mut at);
        if pane.is_some() {
            let offset = at.offset();
            let pen = if offset == tried { narrow } else { draw_body(offset, true).0 };
            (pen, pane, at)
        } else {
            // Re-check at full width so non-scrolling frames keep full width, and rare
            // full-overflow / narrow-fit cases match the 2-pass layout by committing to narrow.
            let (full, full_content) = draw_body(0.0, false);
            let mut full_at = v.pane;
            if Bar::new(area, full_content, &mut full_at).is_some() {
                let pen = if tried == 0.0 { narrow } else { draw_body(0.0, true).0 };
                (pen, None, at)
            } else {
                (full, None, full_at)
            }
        }
    } else {
        let (full, content) = draw_body(0.0, false);
        let mut at = v.pane;
        let mut pane = Bar::new(area, content, &mut at);
        if pane.is_some() {
            // Commit to narrowed width even if narrowing makes it fit (e.g. Roster crossing ROOMY).
            let tried = at.offset();
            let (narrow, content) = draw_body(tried, true);
            at = v.pane;
            pane = Bar::new(area, content, &mut at);
            let offset = if pane.is_some() { at.offset() } else { 0.0 };
            let pen = if offset == tried { narrow } else { draw_body(offset, true).0 };
            (pen, pane, at)
        } else {
            (full, pane, at)
        }
    };
    pen.clip = Rect::new(0.0, 0.0, w, h);
    if let Some(bar) = &pane {
        pen.section("pane-bar");
        pen.bar(bar, &at, Hit::PaneBar, Color::hex(0xc3c7cd, 1.0));
    }
    // the tab bar stays where it is
    let (_, overflow, more_rect) = nav(&mut pen, m, d, v);
    // underneath: the ground and the left column (or compact top summary bar)
    let mut items = std::mem::take(&mut pen.items);
    pen.section("ground");
    pen.fill(pane_left, 0.0, w - pane_left, h, 0.0, if v.prefs.dark { dark::canvas(v.prefs.dark_style) } else { GROUND });
    let side_bar = if compact {
        side::compact_bar(&mut pen, m, w, NAV, v);
        None
    } else {
        side::standing(&mut pen, m, d, h, v, v.fx)
    };
    // The summary already interpolates in its own palette. Recolour only the rest.
    let content_start = pen.items.len();
    pen.items.append(&mut items);
    if v.nav_menu && !overflow.is_empty() && let Some(anchor) = more_rect {
        nav_menu(&mut pen, anchor, &overflow, v);
    }
    if let Some(p) = d.playback {
        pen.clip = Rect::new(0.0, 0.0, w, v.size.1);
        playback::strip(&mut pen, p, v, h);
    }
    if let (Some(q), Some(notes)) = (d.quick, d.notes) {
        pen.clip = Rect::new(0.0, 0.0, w, v.size.1);
        tags::menu(&mut pen, m, v, notes, q);
    }
    letter::window(&mut pen, v);
    help::replies_window(&mut pen, d, v);
    update::past(&mut pen, v);
    update::window(&mut pen, d, v);
    update::news(&mut pen, d, v);
    update::told(&mut pen, v);
    update::share(&mut pen, v);
    notebook::ask_mod(&mut pen, d, v);
    settings::font_picker(&mut pen, d, v);
    pen.bubble(v);
    let scrolled = [&pane, &pen.list, &pen.rows, &pen.ships, &pen.log, &side_bar].map(|b| b.as_ref().map(|b| b.area));
    for (area, dy) in scrolled.into_iter().zip(v.fx.feel.pull).filter(|p| p.1 != 0.0) {
        area.into_iter().for_each(|area| feel::pull(&mut pen, area, dy));
    }
    let (marks, boxes) = (feel::glides(&mut pen, v), feel::boxes(&pen.items, &pen.hits));
    if v.prefs.dark {
        dark::apply(&mut pen.items[content_start..], v.prefs.dark_style);
    }
    let (body, top) = pen.body.clone();
    feel::arrive(&mut pen.items[content_start..][body], top, &v.fx);
    feel::touched(&mut pen, v);
    let wanted = PAGE_H + strip;
    let has_bar = pane.is_some();
    Page { scene: Scene { height: v.size.1, items: pen.items }, hits: pen.hits, tips: pen.tips, spinning: pen.spinning, wanted, pane, has_bar, list: pen.list, rows: pen.rows, ships: pen.ships, log: pen.log, side: side_bar, heights: pen.heights, marks, boxes, gauges: pen.gauges }
}

/// Seconds of context before a turn selected on the post-battle page.
pub(super) const TURN_LEAD: u32 = 15;

/// Whether the page is of a finished battle that 录像回放 can be asked for.
pub(super) fn can_replay(m: &Model, d: &Lists, v: &View) -> bool {
    d.playback.is_none()
        && matches!(v.tab, Tab::Focus | Tab::Roster | Tab::Numbers)
        && (if m.past.is_some() { !m.playing } else { m.ended })
        && m.battle.as_ref().is_some_and(|b| !b.allies_only() && b.id().is_some())
}

/// The tip of the replay button: why the last try failed, in full, else what it does.
fn replay_tip(pen: &mut Pen, r: Rect, d: &Lists) {
    if d.battle_replay_err.is_empty() || d.replay_at.is_some() {
        pen.tip(r, "replay_battle");
    } else {
        pen.say(r, "replay_battle", Words::Text(d.battle_replay_err.into()), false, 0.0);
    }
}

/// The tab bar over the right pane. A battle opened from 战绩 or 历史 has the way back at the left, and that page is
/// not repeated at the right. Returns `(figs_here, overflow_links, more_button_rect)`.
fn nav(pen: &mut Pen, m: &Model, d: &Lists, v: &View) -> (bool, Vec<(Hit, String)>, Option<Rect>) {
    pen.section("nav");
    let compact = is_compact(v.size);
    let narrow = compact || recent::narrow(f64::from(v.size.0 - SIDE - 26.0));
    let top = 16.0;
    let (gap, right_gap) = if narrow { (S3, S2) } else { (S6, S4) };
    let (start_x, right_edge) = pen.edges();
    // the pane narrows for its scrollbar, the tab bar over it does not
    let right_edge = right_edge.max(v.size.0 - 26.0 - INSET);
    let avail = (right_edge - start_x).max(0.0);
    // where the way back leads: a playback asked for from a battle goes back to it, and hides no page's link
    let (back, from) = match (d.playback.is_some(), v.replay_from) {
        (true, ReplayFrom::After) => (Some("← 赛后"), None),
        (true, ReplayFrom::Detail) => (Some("← 返回详情"), None),
        (false, _) if m.past.is_none() => (None, None),
        _ => (Some(match v.from {
            Tab::Stats => "← 战绩",
            Tab::Settings => "← 设置",
            _ => "← 历史",
        }), Some(Hit::Tab(v.from))),
    };
    let back = if v.contribution.is_some_and(|s| contribution::accepts(m, s)) {
        Some((Hit::Contribution(None), if v.tab == Tab::Roster { "← 阵容" } else { "← 重点" }))
    } else { back.map(|text| (Hit::Back, text)) };
    let tabs = [(Hit::Tab(Tab::Focus), "重点"), (Hit::Tab(Tab::Roster), "阵容"), (Hit::Tab(Tab::Numbers), "数据")];
    let allies_only = m.battle.as_ref().is_some_and(Battle::allies_only);
    let left_items: Vec<_> = back.into_iter().chain(tabs.into_iter().filter(|(hit, _)| !allies_only || *hit == Hit::Tab(Tab::Roster))).collect();
    let all_links = [
        (Hit::Mini, if v.mini_open { "隐藏小窗" } else { "小窗" }),
        (Hit::Tab(Tab::Settings), "设置"),
        (Hit::Tab(Tab::History), "历史"),
        (Hit::Tab(Tab::Stats), "战绩"),
        (Hit::Tab(Tab::Notebook), "小本本"),
        (Hit::Tab(Tab::Help), if v.store { "帮助" } else { "帮助/赞赏" }),
    ];
    let mut shown_links: Vec<(Hit, &str)> = all_links.into_iter().filter(|(hit, _)| Some(*hit) != from).collect();
    let found = matches!(v.update, Update::Found | Update::Asking);
    let has_unread_reply = v.replies_unread > 0;
    let collapse_order = [
        Hit::Tab(Tab::Help),
        Hit::Tab(Tab::Notebook),
        Hit::Tab(Tab::Settings),
        Hit::Tab(Tab::History),
        Hit::Tab(Tab::Stats),
        Hit::Mini,
    ];
    let tabs_width = |tab_sz: f32| -> f32 {
        let sum: f32 = left_items.iter().map(|(_, t)| pen.width(t, choice(tab_sz, true, false)) + gap).sum();
        (sum - gap).max(0.0)
    };
    // Reserve one slot for either the theme icon or the menu, never both.
    const THEME_W: f32 = 24.0;
    let right_width = |links: &[(Hit, &str)], has_more: bool, link_sz: f32| -> f32 {
        let mut w = if has_more { pen.width("···", (link_sz, 600, INK)) + 8.0 } else { THEME_W };
        if has_unread_reply {
            w += right_gap + 25.0;
        }
        if found {
            w += right_gap + pen.width("有新版", (link_sz, 600, LINK));
        }
        for (_, t) in links {
            w += right_gap + pen.width(t, choice(link_sz, true, false));
        }
        w
    };
    let figs = if v.tab == Tab::Roster { figs_width(pen) } else { 0.0 };
    let min_gap = S3;
    // Tabs and links, a step down at a time as the width goes: the links first, as they matter less.
    const STEPS: [(f32, f32); 4] = [(HEAD, TEXT), (HEAD, NOTE), (TEXT, NOTE), (NOTE, MICRO)];
    let smallest = STEPS[STEPS.len() - 1];
    // The replay button stands in the left column. A window without one has it here, in the longest words there is room
    // for once every link is in the menu.
    const PLAY: (f32, u16, Color) = (NOTE, 600, WARN);
    let play = (compact && can_replay(m, d, v)).then(|| {
        let words = match d.replay_at {
            Some(done) => [crate::lang::fmt("补算中 {}%", &[&done.to_string()]), format!("{done}%")],
            None => [crate::lang::t(if d.battle_replay_err.is_empty() { "▶ 复盘" } else { "没打开" }).into_owned(), "▶".into()],
        };
        let [long, short] = words.map(|t| (pen.wide(&t, PLAY) + 18.0, t));
        if tabs_width(smallest.0) + S3 + long.0 + min_gap + right_width(&[], true, smallest.1) <= avail { long } else { short }
    });
    let left_width = |tab_sz: f32| tabs_width(tab_sz) + play.as_ref().map_or(0.0, |p| S3 + p.0);
    // The largest step with room for every link; only at the smallest do links move into the menu. 界面设置 does not count:
    // the bar would change size from tab to tab.
    let (tab_sz, link_sz) = STEPS.into_iter().find(|s| left_width(s.0) + min_gap + right_width(&shown_links, false, s.1) <= avail).unwrap_or(smallest);
    // one baseline for both
    let line = top + 24.0;
    let mut overflow: Vec<(Hit, String)> = Vec::new();
    for drop_hit in collapse_order {
        if left_width(tab_sz) + min_gap + right_width(&shown_links, !overflow.is_empty(), link_sz) <= avail {
            break;
        }
        if let Some(pos) = shown_links.iter().position(|(h, _)| *h == drop_hit) {
            let (h, t) = shown_links.remove(pos);
            overflow.push((h, t.to_string()));
        }
    }
    let taken = right_width(&shown_links, !overflow.is_empty(), link_sz);
    let theme = if v.prefs.dark { "浅色模式" } else { "深色模式" };
    if overflow.is_empty() {
        // Links run right to left, starting with Mini.
        shown_links.insert(1, (Hit::NavTheme, theme));
    } else {
        overflow.insert(0, (Hit::NavTheme, theme.to_string()));
    }
    let mut x = start_x;
    for (hit, text) in &left_items {
        let on = *hit == Hit::Tab(v.tab);
        let ink = choice(tab_sz, on, v.hover == Some(*hit));
        let w = pen.width(text, ink);
        pen.text(text, x, line, Align::Left, ink);
        if on {
            pen.fill(x, top + 35.0, w, 2.0, 0.0, INK);
        }
        pen.hit(Rect::new(x, top, w, 37.0), *hit);
        x += w + gap;
    }
    let mut left_end = x - gap;
    if let Some((w, words)) = &play {
        let r = Rect::new(left_end + S3, top + 7.0, *w, 24.0);
        let hover = v.hover == Some(Hit::ReplayBattle);
        let color = if let Some(done) = d.replay_at {
            pen.fill(r.x, r.y, r.w, r.h, 6.0, Color::hex(0xdce8fa, 1.0));
            pen.fill(r.x, r.y, r.w * f32::from(done.min(100)) / 100.0, r.h, 6.0, Color::hex(0x154b73, 0.22));
            pen.item(Kind::Border { rect: r, radius: 6.0, color: Color::hex(0x9bc0f7, 1.0), width: 1.0 });
            INK
        } else if d.battle_replay_err.is_empty() {
            // the colours of 界面设置 beside it
            pen.fill(r.x, r.y, r.w, r.h, 6.0, Color::hex(if hover { 0x1a6795 } else { 0x154b73 }, 1.0));
            FIGS_INK.2
        } else {
            pen.fill(r.x, r.y, r.w, r.h, 6.0, if hover { HOVER } else { WHITE });
            pen.item(Kind::Border { rect: r, radius: 6.0, color: WARN, width: 1.0 });
            WARN
        };
        pen.put(words, r.x + r.w / 2.0, r.y + base(r.h, PLAY.0), Align::Center, (PLAY.0, PLAY.1, color));
        if d.replay_at.is_none() {
            pen.hit(r, Hit::ReplayBattle);
        }
        replay_tip(pen, r, d);
        left_end = r.right();
    }
    let figs_here = figs > 0.0 && left_end + S3 + figs + min_gap + taken <= right_edge;
    if v.tab == Tab::Roster && figs_here {
        figs_button(pen, left_end + S3, top + 4.0, v);
    }
    let mut rx = right_edge;
    let mut more_rect = None;
    if !overflow.is_empty() {
        let ink = (link_sz, 600, if v.nav_menu || v.hover == Some(Hit::NavMore) { INK } else { MUTE });
        let w = pen.width("···", ink) + 8.0;
        let rect = Rect::new(rx - w, top + 7.25, w, 22.5);
        if v.nav_menu || v.hover == Some(Hit::NavMore) {
            pen.fill(rect.x, rect.y, rect.w, rect.h, 5.0, HOVER);
        }
        pen.text("···", rect.x + rect.w / 2.0, line, Align::Center, ink);
        pen.hit(rect, Hit::NavMore);
        more_rect = Some(rect);
        rx -= w + right_gap;
    }
    for (hit, text) in &shown_links {
        let on = *hit == Hit::Tab(v.tab);
        let ink = choice(link_sz, on, v.hover == Some(*hit));
        let w = if *hit == Hit::NavTheme { THEME_W } else { pen.width(text, ink) };
        let rect = Rect::new(rx - w, top + 7.25, w, 22.5);
        if *hit == Hit::NavTheme {
            if v.hover == Some(*hit) {
                pen.fill(rect.x, rect.y, w, rect.h, 5.0, HOVER);
            }
            theme_icon(pen, v, rx - w / 2.0, rect.y + rect.h / 2.0);
            pen.tip(rect, "set_dark");
        } else {
            pen.text(text, rx, line, Align::Right, ink);
            if on && v.prefs.neutral_dark() {
                pen.fill(rect.x, top + 35.0, rect.w, 2.0, 0.0, INK);
            }
        }
        pen.hit(rect, *hit);
        rx -= w + right_gap;
    }
    if found {
        let lit = if v.hover == Some(Hit::Check) { 1.0 } else { 0.675 + 0.325 * (v.breath * std::f32::consts::TAU).cos() };
        let ink = (link_sz, 600, Color { a: lit, ..LINK });
        pen.spinning = true;
        let w = pen.width("有新版", ink);
        pen.text("有新版", rx, line, Align::Right, ink);
        let rect = Rect::new(rx - w, top + 7.25, w, 22.5);
        pen.hit(rect, Hit::Check);
        pen.tip(rect, "nav_update");
        rx -= w + right_gap;
    }
    if has_unread_reply {
        draw_envelope(pen, rx, top + 7.25, v);
    }
    (figs_here, overflow, more_rect)
}

fn theme_icon(pen: &mut Pen, v: &View, cx: f32, cy: f32) {
    let icon = if v.prefs.dark { Icon::Sun } else { Icon::Moon };
    let color = if v.hover == Some(Hit::NavTheme) { INK } else { MUTE };
    pen.item(Kind::Icon { icon, rect: Rect::new(cx - 9.0, cy - 9.0, 18.0, 18.0), color, rotation: 0.0 });
}

pub fn envelope_dy(phase: f32, hovering: bool) -> f32 {
    if hovering {
        return 0.0;
    }
    let p = phase.rem_euclid(1.0);
    if p < 0.14 {
        -6.0 * (p / 0.14 * std::f32::consts::PI).sin()
    } else if (0.16..0.28).contains(&p) {
        -3.5 * ((p - 0.16) / 0.12 * std::f32::consts::PI).sin()
    } else {
        0.0
    }
}

fn draw_envelope(pen: &mut Pen, rx: f32, row_y: f32, v: &View) {
    let w = 20.0;
    let h = 14.0;
    // Reserve 3 DIP at the right for the unread dot and hit box so everything stays within [rx - 25, rx].
    let x = rx - w - 3.0;
    let y = row_y + (22.5 - h) / 2.0;
    let hovering = v.hover == Some(Hit::FeedbackReplies);
    let dy = envelope_dy(v.envelope, hovering);
    let gold = if hovering { Color::hex(0xffd24d, 1.0) } else { Color::hex(0xf4be37, 1.0) };
    let edge = Color::hex(0xa36f06, 1.0);
    let flap = Color::hex(0x8c5a00, 1.0);
    let dot = Color::hex(0xd93025, 1.0);
    pen.with_group(0.0, dy, 1.0, (0.0, 0.0), 1.0, |pen| {
        pen.fill(x, y, w, h, 2.5, gold);
        pen.item(Kind::Border { rect: Rect::new(x, y, w, h), radius: 2.5, color: edge, width: 1.2 });
        pen.item(Kind::Line { points: vec![(x + 1.5, y + 2.0), (x + w / 2.0, y + 8.5), (x + w - 1.5, y + 2.0)], color: flap, width: 1.3, dash: None });
        pen.fill(x + w - 4.0, y - 3.0, 7.0, 7.0, 3.5, WHITE);
        pen.fill(x + w - 3.0, y - 2.0, 5.0, 5.0, 2.5, dot);
        pen.next();
    });
    // Keep the hit target fixed through hover, including the dot's white rim at the highest bounce.
    let hit_rect = Rect::new(x - 2.0, row_y - 5.0, w + 5.0, 28.5);
    pen.hit(hit_rect, Hit::FeedbackReplies);
    pen.tip(hit_rect, "nav_feedback_reply");
}

fn nav_menu(pen: &mut Pen, anchor: Rect, items: &[(Hit, String)], v: &View) {
    pen.section("nav-menu");
    let before_hits = std::mem::take(&mut pen.hits);
    let item_h = 36.0;
    let w = items
        .iter()
        .map(|(hit, t)| pen.width(t, (TEXT, 600, INK)) + if *hit == Hit::NavTheme { 26.0 } else { 0.0 })
        .fold(96.0f32, f32::max)
        + 2.0 * S4;
    let h = items.len() as f32 * item_h + 8.0;
    let x = (anchor.right() - w).max(8.0);
    let y = anchor.bottom() + 6.0;
    pen.fill(x, y, w, h, 8.0, WHITE);
    pen.item(Kind::Border { rect: Rect::new(x, y, w, h), radius: 8.0, color: Color::hex(0xd0d5dc, 1.0), width: 1.0 });
    for (i, (hit, text)) in items.iter().enumerate() {
        let ry = y + 4.0 + i as f32 * item_h;
        let r = Rect::new(x + 4.0, ry, w - 8.0, item_h);
        let on = *hit == Hit::Tab(v.tab);
        if v.hover == Some(*hit) || on {
            pen.fill(r.x, r.y, r.w, r.h, 5.0, if on && v.prefs.neutral_dark() { dark::SELECTED } else { HOVER });
        }
        if *hit == Hit::NavTheme {
            theme_icon(pen, v, x + w - S4 - 9.0, ry + item_h / 2.0);
        }
        pen.text(text, x + S4, ry + base(item_h, TEXT), Align::Left, choice(TEXT, on, v.hover == Some(*hit)));
        pen.hit(r, *hit);
    }
    // Backdrop hit after menu items (so menu items win first), and both prepended ahead of underlying page hits.
    pen.hits.push((Rect::new(0.0, 0.0, v.size.0, v.size.1), Hit::NavDismiss));
    pen.hits.extend(before_hits);
}

const FIGS_INK: (f32, u16, Color) = (NOTE, 600, Color::hex(0xfafdff, 1.0));
const FIGS_H: f32 = 30.0;

fn figs_width(pen: &Pen) -> f32 {
    pen.width("界面设置", FIGS_INK) + 2.0 * 10.0 + 18.0 + 6.0
}

impl View {
    /// 界面设置 is to be noticed: drawn, not clicked yet, and the pointer not on it already.
    pub fn glints(&self) -> bool {
        self.figs_new && self.tab == Tab::Roster && self.hover != Some(Hit::Figs)
    }
}

/// How bright the ring around 界面设置 is: two flashes, then a rest.
pub fn figs_glint(v: &View) -> f32 {
    let p = v.envelope.rem_euclid(1.0);
    if v.glints() && p < 0.28 { (p / 0.14 * std::f32::consts::PI).sin().abs() } else { 0.0 }
}

fn figs_button(pen: &mut Pen, x: f32, y: f32, v: &View) {
    let r = Rect::new(x, y, figs_width(pen), FIGS_H);
    let glint = figs_glint(v);
    if glint > 0.0 {
        for (out, a) in [(4.0, 0.35), (2.0, 1.0)] {
            let rect = Rect::new(x - out, y - out, r.w + 2.0 * out, r.h + 2.0 * out);
            pen.item(Kind::Border { rect, radius: 6.0 + out, color: Color::hex(0xf4be37, a * glint), width: 2.0 });
        }
    }
    let bg = if v.hover == Some(Hit::Figs) { 0x1a6795 } else { 0x154b73 };
    pen.fill(x, y, r.w, r.h, 6.0, Color::hex(bg, 1.0));
    pen.item(Kind::Icon { icon: Icon::Gear, rect: Rect::new(x + 10.0, y + 6.0, 18.0, 18.0), color: FIGS_INK.2, rotation: 0.0 });
    pen.text("界面设置", x + 34.0, y + base(r.h, FIGS_INK.0), Align::Left, FIGS_INK);
    pen.hit(r, Hit::Figs);
    pen.tip(r, "figs");
}

/// What is under the tab bar, its top at `y`. Returns its bottom.
fn body(pen: &mut Pen, m: &Model, d: &Lists, v: &View, mut y: f32) -> f32 {
    pen.section("page");
    let figs_here = v.tab != Tab::Roster || nav(&mut Pen::new(v, pen.measure), m, d, v).0;
    // going from page to page: the old one slides away and fades, the new one comes in from the other side
    let (fx, top) = (v.fx, y);
    let t = if fx.leave < anim::PAGE_LEAVE_D { anim::ease_at(&anim::PAGE_LEAVE, fx.leave, anim::PAGE_LEAVE_D) } else { 0.0 };
    let (alpha, dx) = (1.0 - t, -10.0 * fx.dir * t);
    let (mut bottom, first) = (y, pen.items.len());
    pen.with_group(dx, 0.0, 1.0, (0.0, 0.0), alpha, |pen| {
        if v.contribution.is_some() && matches!(v.tab, Tab::Focus | Tab::Roster)
            && let Some(b) = m.battle.as_ref()
            && let Some(end) = contribution::draw(pen, m, b, v, y)
        {
            bottom = end;
            return;
        }
        // 界面设置 with no room in the tab bar: on a row of its own, at the right
        if v.tab == Tab::Roster && !figs_here {
            let w = figs_width(pen);
            figs_button(pen, pen.pane.1 - w, y + 8.0, v);
            y += FIGS_H + 8.0;
        }
        bottom = match v.tab {
            Tab::History if d.history.is_none() && d.recent.is_none() => note(pen, y, "读取历史", true),
            Tab::History => history::history(pen, d, v, y),
            Tab::Stats if d.recent.is_none() => note(pen, y, "读取战绩", true),
            Tab::Stats => stats::page(pen, d, v, y),
            Tab::Settings => settings::settings(pen, d, v, y),
            Tab::Notebook => notebook::page(pen, d, v, y),
            Tab::Help => help::page(pen, d, v, y),
            _ => match &m.battle {
                Some(b) => focus::battle(pen, m, b, d, v, y),
                None => note(pen, y, "进入对局后自动显示", false),
            },
        };
    });
    pen.body = (first..pen.items.len(), top);
    bottom
}

/// A line in place of a page that has nothing to show yet.
fn note(pen: &mut Pen, y: f32, text: &str, spin: bool) -> f32 {
    let (x, line) = (pen.edges().0, y + S2 + S6 + base(LH, BODY));
    if spin {
        pen.spin(x, line);
    }
    pen.text(text, x + if spin { 21.0 } else { 0.0 }, line, Align::Left, (BODY, 400, MUTE));
    y + S2 + 3.0 * LH
}
#[cfg(test)] mod mini_opacity_tests;

#[cfg(test)]
mod perf_tests {
    use super::tests::{Flat, lists, long_day};
    use super::*;

    fn assert_same_page(a: &Page, b: &Page) {
        assert_eq!(a.has_bar, b.has_bar);
        assert_eq!(a.pane, b.pane);
        assert_eq!(a.wanted, b.wanted);
        assert_eq!(a.heights, b.heights);
        assert_eq!(a.hits, b.hits);
        assert_eq!(a.tips, b.tips);
        assert_eq!(a.scene.items, b.scene.items);
    }

    #[test]
    fn bar_hint_single_pass_matches_two_pass() {
        let got = long_day(36);
        let day = Some(Day::of(got.answer.summary.days.keys().last().unwrap()));
        let d = lists(&got, &[]);
        let mut mid_scroll = Scroll::default();
        mid_scroll.fit(PAGE_H - NAV, 5000.0);
        mid_scroll.jump(300.0);
        let mut end_scroll = Scroll::default();
        end_scroll.fit(PAGE_H - NAV, 1e6);
        end_scroll.jump(1e6);

        for pane in [Scroll::default(), mid_scroll, end_scroll] {
            let base = View {
                tab: Tab::Stats,
                size: (840.0, PAGE_H),
                scale: 1.0,
                pane,
                bar_hint: false,
                stats: Stats { day, shown: day, open: [true; 2], ..Default::default() },
                ..Default::default()
            };
            let two = page(&Model::default(), &d, &base, &Flat);
            let one = page(&Model::default(), &d, &View { bar_hint: true, ..base }, &Flat);
            assert!(two.has_bar && two.pane.is_some());
            assert_same_page(&one, &two);
        }

        // Non-scrolling page: both bar_hint=false and bar_hint=true transition cleanly to has_bar=false.
        let idle = View { tab: Tab::Focus, size: (840.0, PAGE_H), scale: 1.0, bar_hint: false, ..Default::default() };
        let two = page(&Model::default(), &Lists::default(), &idle, &Flat);
        let one = page(&Model::default(), &Lists::default(), &View { bar_hint: true, ..idle }, &Flat);
        assert!(!two.has_bar && two.pane.is_none());
        assert_same_page(&one, &two);
    }
}
