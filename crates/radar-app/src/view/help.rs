//! 帮助/赞赏: segmented switcher for FAQ (`assets/help.json`, then the statement `assets/statement-*.txt`) + feedback, and the
//! Sponsor page.
use super::parts::{NOLOG, RULE};
use super::*;
use crate::lang::{fmt, t};

#[derive(Deserialize)]
pub(super) struct Qa {
    #[serde(default)]
    pub cat: String,
    pub q: String,
    pub a: String,
    #[serde(default)]
    pub store: Vec<(String, String)>,
}
impl Qa {
    pub(super) fn said(&self, text: &str, store: bool) -> String {
        self.store.iter().filter(|_| store).fold(text.to_owned(), |s, (from, to)| s.replace(from, to))
    }
}
pub(super) static FAQ: LazyLock<Vec<Qa>> = LazyLock::new(|| read(include_str!("../../assets/help.json"), "软件声明"));
static FAQ_TW: LazyLock<Vec<Qa>> = LazyLock::new(|| read(include_str!("../../assets/help-tw.json"), "軟體聲明"));
static FAQ_EN: LazyLock<Vec<Qa>> = LazyLock::new(|| read(include_str!("../../assets/help-en.json"), "Statement"));
static FAQ_JA: LazyLock<Vec<Qa>> = LazyLock::new(|| read(include_str!("../../assets/help-ja.json"), "ソフトウェア声明"));

pub(crate) fn privacy_url(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "https://potatoradar.pages.dev/privacy",
        Lang::Tw => "https://potatoradar.pages.dev/zh-tw/privacy",
        Lang::En => "https://potatoradar.pages.dev/en/privacy",
        Lang::Ja => "https://potatoradar.pages.dev/ja/privacy",
    }
}
/// The website's home page per UI language, which the privacy page sits under.
pub(crate) fn site_url(lang: Lang) -> &'static str {
    privacy_url(lang).trim_end_matches("privacy")
}

/// The software's statement, in Chinese and in English whatever the window's language.
pub(super) const STATEMENT: [(&str, &str); 2] = [
    ("软件声明（中文）", include_str!("../../assets/statement-zh.txt")),
    ("Software Statement (English)", include_str!("../../assets/statement-en.txt")),
];

/// while aligning upload/tip wording and linking the Privacy Policy in the Store build.
fn statement_store(idx: usize) -> Vec<(String, String)> {
    match idx {
        0 => vec![
            (
                "- 玩家可以分别选择允许上传的对局模式。".into(),
                "- 微软商店版本仅提供本地统计与可选的服务器代查、匿名统计，不包含对局数据上传。".into(),
            ),
            (
                "本软件的对局上传功能不上传原始游戏录像文件，不收集游戏聊天正文、账号密码、支付信息或与软件功能无关的个人文件。".into(),
                "微软商店版本不上传对局数据、战绩与原始游戏录像文件，也不收集游戏聊天正文、账号密码、支付信息或与软件功能无关的个人文件。".into(),
            ),
            (
                "- 对上传的对局数据进行加密保护。".into(),
                "- 网络通信均采用 HTTPS/TLS 加密传输。".into(),
            ),
            (
                "玩家如对自身数据的使用存在疑问，可以联系开发者申请查询、更正或删除相关数据。".into(),
                "隐私政策详见 https://potatoradar.pages.dev/privacy ；玩家如对自身数据的使用存在疑问，可通过 GitHub Issues（https://github.com/Simohara/potato-radar/issues）联系开发者申请查询、更正或删除相关数据。".into(),
            ),
            (
                "\n自愿赞赏仅用于服务器等运行开支，不解锁任何功能。".into(),
                String::new(),
            ),
        ],
        _ => vec![
            (
                "- Players can choose separately which battle modes may be uploaded.".into(),
                "- The Microsoft Store edition offers only local analysis and optional server lookup / anonymous count, with no battle upload.".into(),
            ),
            (
                "The battle upload feature of this software does not upload original game replay files, and does not collect the text of in-game chat, account passwords, payment information or personal files unrelated to the software's functions.".into(),
                "The Microsoft Store edition does not upload battle data, player statistics, or original game replay files, and does not collect the text of in-game chat, account passwords, payment information or personal files unrelated to the software's functions.".into(),
            ),
            (
                "- Uploaded battle data is protected by encryption.".into(),
                "- Network communications are protected by HTTPS/TLS encryption.".into(),
            ),
            (
                "Players who have questions about how their own data is used may contact the developer to request access to, correction of or deletion of the related data.".into(),
                "Full Privacy Policy: https://potatoradar.pages.dev/en/privacy . Players who have questions about how their own data is used may contact the developer via GitHub Issues (https://github.com/Simohara/potato-radar/issues) to request access to, correction of or deletion of the related data.".into(),
            ),
            (
                "\nVoluntary tips go only toward running costs such as servers and do not unlock any feature.".into(),
                String::new(),
            ),
        ],
    }
}

/// One language's questions, then the statement under a category of its own, `cat`.
fn read(json: &str, cat: &str) -> Vec<Qa> {
    let mut faq: Vec<Qa> = serde_json::from_str(json).unwrap_or_default();
    faq.extend(
        STATEMENT
            .into_iter()
            .enumerate()
            .map(|(i, (q, a))| Qa { cat: cat.into(), q: q.into(), a: a.into(), store: statement_store(i) }),
    );
    faq
}

pub(super) struct HelpCategory {
    pub name: String,
    pub items: Vec<usize>,
}

fn build_cats(faq: &[Qa]) -> Vec<HelpCategory> {
    let mut cats: Vec<HelpCategory> = Vec::new();
    for (idx, qa) in faq.iter().enumerate() {
        let name = if qa.cat.trim().is_empty() { "其他" } else { qa.cat.trim() };
        if let Some(c) = cats.iter_mut().find(|c| c.name == name) {
            c.items.push(idx);
        } else {
            cats.push(HelpCategory { name: name.to_string(), items: vec![idx] });
        }
    }
    cats
}

pub(super) static CATS: LazyLock<Vec<HelpCategory>> = LazyLock::new(|| build_cats(&FAQ));
static CATS_TW: LazyLock<Vec<HelpCategory>> = LazyLock::new(|| build_cats(&FAQ_TW));
static CATS_EN: LazyLock<Vec<HelpCategory>> = LazyLock::new(|| build_cats(&FAQ_EN));
static CATS_JA: LazyLock<Vec<HelpCategory>> = LazyLock::new(|| build_cats(&FAQ_JA));

pub(super) fn faq_for(lang: Lang) -> &'static [Qa] {
    let pick = match lang {
        Lang::Zh => return &FAQ,
        Lang::Tw => &FAQ_TW,
        Lang::En => &FAQ_EN,
        Lang::Ja => &FAQ_JA,
    };
    if pick.len() == FAQ.len() { pick } else { &FAQ }
}

pub(super) fn cats_for(lang: Lang) -> &'static [HelpCategory] {
    let (faq, cats) = match lang {
        Lang::Zh => return &CATS,
        Lang::Tw => (&FAQ_TW, &CATS_TW),
        Lang::En => (&FAQ_EN, &CATS_EN),
        Lang::Ja => (&FAQ_JA, &CATS_JA),
    };
    if faq.len() == FAQ.len() && cats.len() == CATS.len() { cats } else { &CATS }
}

#[cfg(test)]
pub(super) fn cat_of(faq_idx: usize) -> usize {
    CATS.iter().position(|c| c.items.contains(&faq_idx)).unwrap_or(0)
}

const LINE_H: f32 = LH;
const ANSWER: Ink = (TEXT, 400, INK);
const STRONG: Ink = (TEXT, 600, INK);
const SUBHEADING_INK: Ink = (TEXT, 600, INK);
const SUBHEADING_H: f32 = LH;
const CALLOUT_INK: Ink = (TEXT, 400, INK);
const CALLOUT_H: f32 = LH;
const TABLE_LINE_H: f32 = LH_NOTE;
const TABLE_PAD_X: f32 = S3;
const TABLE_PAD_Y: f32 = S2;
/// Over and under an answer in its card.
const ANSWER_TOP: f32 = S2;
const ANSWER_END: f32 = S4;
/// Four lines, and one for how many characters they have.
const INPUT_H: f32 = S2 + 4.0 * LH + S6;
/// The answers of a card or window.
const BUTTON: f32 = 36.0;
const SEG_TRACK: Color = Color::hex(0xe2e5e8, 1.0);
const SEG_LABEL_OFF: Color = Color::hex(0x565c62, 1.0);
const SPONSOR_BADGE_BG: Color = Color::hex(0xe6f4ea, 1.0);
const AFDIAN_BG: Color = Color::hex(0x793db6, 1.0);
const AFDIAN_HOVER: Color = Color::hex(0x633099, 1.0);
const BMC_BG: Color = Color::hex(0xffdd00, 1.0);
const BMC_HOVER: Color = Color::hex(0xf2cf00, 1.0);
const SPONSOR_COPY: Ink = (TEXT, 400, EVEN);

/// 反馈 waits for the window about the author's server, which the Store version names otherwise.
fn consent(v: &View) -> &'static str {
    if v.store { "help_feedback_consent_store" } else { "help_feedback_consent" }
}

/// Heading row (`帮助 | 赞赏` segmented pill, or `"帮助"` alone in Store builds + clickable `"反馈 ›"`), then active sub-page.
pub(super) fn page(pen: &mut Pen, d: &Lists, v: &View, y: f32) -> f32 {
    pen.section("feedback");
    let (left, right) = (pen.pane.0, pen.pane.1);
    let top_row = y + S3;
    let switch_w = if v.store {
        let title_ink = (TITLE, 600, INK);
        pen.text("帮助", left + INSET, top_row + base(32.0, title_ink.0), Align::Left, title_ink);
        INSET + pen.width("帮助", title_ink)
    } else {
        let tabs = [(Hit::HelpTab(HelpTab::Help), "帮助"), (Hit::HelpTab(HelpTab::Sponsor), "赞赏")];
        switch(pen, v, left, top_row, tabs, usize::from(v.help_tab == HelpTab::Sponsor))
    };

    if !v.store && v.help_tab == HelpTab::Sponsor {
        let top = top_row + 32.0 + S3;
        let s = anim::ease_at(&anim::PAGE_SLIDE, v.fx.help_tab, anim::PAGE_SLIDE_D);
        let a = anim::ease_at(&anim::PAGE_FADE, v.fx.help_tab, anim::PAGE_FADE_D);
        let mut bottom = top;
        pen.with_group(12.0 * v.fx.help_tab_dir * (1.0 - s), 0.0, 1.0, (0.0, 0.0), a, |pen| {
            bottom = sponsor_card(pen, v, top);
        });
        return bottom;
    }

    // the words of the two links stand on the text edges, their boxes `S2` past them
    let (first, last) = (left + S2, right - S2);
    let avail = (last - first).max(0.0);
    let fb = d.feedback;
    let is_open = fb.is_some_and(|f| f.open);
    let entry_label = if is_open { "收起反馈" } else { "反馈 ›" };
    let entry_ink = (
        TEXT,
        600,
        if !v.prefs.share_asked {
            DEAD
        } else if v.hover == Some(Hit::Feedback) || is_open {
            INK
        } else {
            LINK
        },
    );
    let ew = pen.width(entry_label, entry_ink);
    let btn_w = (ew + 2.0 * S2).min(avail);
    let rep_info = (!d.replies.is_empty()).then(|| {
        let rep_label = "作者回信 ›";
        let rep_ink = (TEXT, 600, if v.hover == Some(Hit::FeedbackReplies) { INK } else { LINK });
        let rw = pen.width(rep_label, rep_ink);
        let dot_w = if v.replies_unread > 0 { 10.0 } else { 0.0 };
        let rep_w = (rw + dot_w + 2.0 * S2).min(avail);
        (rep_label, rep_ink, rw, dot_w, rep_w)
    });

    const ROW_GAP: f32 = S3;
    const BTN_GAP: f32 = S2;
    const BTN_H: f32 = 32.0;
    let actions_w = rep_info.map_or(btn_w, |(_, _, _, _, rep_w)| rep_w + BTN_GAP + btn_w);
    let (rep_rect, btn_rect, header_bottom) = if switch_w + ROW_GAP + actions_w <= last - left {
        let btn = Rect::new(last - btn_w, top_row, btn_w, BTN_H);
        let rep = rep_info.map(|(_, _, _, _, rep_w)| Rect::new(btn.x - BTN_GAP - rep_w, top_row, rep_w, BTN_H));
        (rep, btn, top_row + BTN_H)
    } else {
        let row2_y = top_row + 32.0 + S2;
        match rep_info {
            Some((_, _, _, _, rep_w)) if rep_w + BTN_GAP + btn_w <= avail => {
                let rep = Rect::new(first, row2_y, rep_w, BTN_H);
                let btn = Rect::new(rep.right() + BTN_GAP, row2_y, btn_w, BTN_H);
                (Some(rep), btn, row2_y + BTN_H)
            }
            Some((_, _, _, _, rep_w)) => {
                let rep = Rect::new(first, row2_y, rep_w, BTN_H);
                let row3_y = row2_y + BTN_H + S1;
                let btn = Rect::new(first, row3_y, btn_w, BTN_H);
                (Some(rep), btn, row3_y + BTN_H)
            }
            None => {
                let btn = Rect::new(first, row2_y, btn_w, BTN_H);
                (None, btn, row2_y + BTN_H)
            }
        }
    };

    let btn_line = btn_rect.y + base(BTN_H, TEXT);
    if v.prefs.share_asked && (v.hover == Some(Hit::Feedback) || is_open) {
        pen.fill(btn_rect.x, btn_rect.y, btn_rect.w, btn_rect.h, 6.0, HOVER);
    }
    if ew + 2.0 * S2 > avail {
        pen.ell(entry_label, btn_rect.x + S2, btn_line, (btn_rect.w - 2.0 * S2).max(0.0), Align::Left, entry_ink);
    } else {
        pen.text(entry_label, btn_rect.right() - S2, btn_line, Align::Right, entry_ink);
    }
    if v.prefs.share_asked {
        pen.hit(btn_rect, Hit::Feedback);
        pen.tip(btn_rect, "help_feedback");
    } else {
        pen.tip(btn_rect, consent(v));
    }
    if let (Some((rep_label, rep_ink, rw, dot_w, _)), Some(rep_rect)) = (rep_info, rep_rect) {
        let rep_line = rep_rect.y + base(BTN_H, TEXT);
        if v.hover == Some(Hit::FeedbackReplies) {
            pen.fill(rep_rect.x, rep_rect.y, rep_rect.w, rep_rect.h, 6.0, HOVER);
        }
        if v.replies_unread > 0 {
            pen.fill(rep_rect.x + S2, rep_rect.y + (BTN_H - 6.0) / 2.0, 6.0, 6.0, 3.0, Color::hex(0xf4be37, 1.0));
        }
        if rw + dot_w + 2.0 * S2 > avail {
            pen.ell(rep_label, rep_rect.x + S2 + dot_w, rep_line, (rep_rect.w - dot_w - 2.0 * S2).max(0.0), Align::Left, rep_ink);
        } else {
            pen.text(rep_label, rep_rect.right() - S2, rep_line, Align::Right, rep_ink);
        }
        pen.hit(rep_rect, Hit::FeedbackReplies);
        pen.tip(rep_rect, "help_feedback_replies");
    }

    let mut bottom = header_bottom + S3;
    let s_tab = anim::ease_at(&anim::PAGE_SLIDE, v.fx.help_tab, anim::PAGE_SLIDE_D);
    let a_tab = anim::ease_at(&anim::PAGE_FADE, v.fx.help_tab, anim::PAGE_FADE_D);
    pen.with_group(12.0 * v.fx.help_tab_dir * (1.0 - s_tab), 0.0, 1.0, (0.0, 0.0), a_tab, |pen| {
        let mut top = bottom;
        if let Some(f) = fb.filter(|f| f.open) {
            let t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.feedback_open, anim::DRAWER_OPEN_D);
            let a = anim::ease_at(&anim::PAGE_FADE, v.fx.feedback_open, anim::PAGE_FADE_D);
            if t >= 0.999 && a >= 0.999 {
                top = feedback_card(pen, f, v, top) + S4;
            } else {
                let first_item = pen.items.len();
                let first_hit = pen.hits.len();
                let first_tip = pen.tips.len();
                let full_bottom = feedback_card(pen, f, v, top);
                let clip_h = ((full_bottom - top) * t).max(0.0);
                let area = Rect::new(left, top, right - left, clip_h);
                for h in &mut pen.hits[first_hit..] {
                    h.0 = parts::within(h.0, area);
                }
                for tp in &mut pen.tips[first_tip..] {
                    tp.0 = parts::within(tp.0, area);
                }
                let id = pen.id;
                pen.items.splice(first_item..first_item, [
                    Item { id, kind: Kind::PushClip { rect: area, radius: 0.0 } },
                    Item { id, kind: Kind::PushGroup { dx: 0.0, dy: 6.0 * (1.0 - t), scale: 1.0, origin: (0.0, 0.0), opacity: a } },
                ]);
                pen.item(Kind::PopGroup);
                pen.item(Kind::PopClip);
                pen.next();
                top = top + clip_h + S4;
            }
        }

        pen.section("faq");
        let faq = faq_for(v.prefs.lang);
        let cats = cats_for(v.prefs.lang);
        let active_cat = if cats.is_empty() { 0 } else { v.help_cat.min(cats.len() - 1) };
        let top = category_bar(pen, v, cats, active_cat, left, right, top) + S3;
        let active_items: &[usize] = cats.get(active_cat).map_or(&[], |c| c.items.as_slice());
        let room = right - left - 2.0 * INSET;
        let opened = v.help.filter(|i| active_items.contains(i)).and_then(|i| faq.get(i).map(|qa| (i, cached_answer(pen, i, v.prefs.lang, v.store, qa, room))));
        let ans_t = anim::ease_at(&anim::DRAWER_OPEN, v.fx.help_open, anim::DRAWER_OPEN_D);
        let ans_a = anim::ease_at(&anim::PAGE_FADE, v.fx.help_open, anim::PAGE_FADE_D);
        let extra = opened.as_ref().map_or(0.0, |(_, layout)| (ANSWER_TOP + layout.height + ANSWER_END) * ans_t);
        let s_cat = anim::ease_at(&anim::PAGE_SLIDE, v.fx.help_cat, anim::PAGE_SLIDE_D);
        let a_cat = anim::ease_at(&anim::PAGE_FADE, v.fx.help_cat, anim::PAGE_FADE_D);
        pen.with_group(10.0 * v.fx.help_cat_dir * (1.0 - s_cat), 0.0, 1.0, (0.0, 0.0), a_cat, |pen| {
            let (vis_top, vis_bot) = (pen.clip.y, pen.clip.bottom());
            let has_vis = pen.clip.h > 0.0;
            let card_h = ROW * active_items.len() as f32 + extra;
            if has_vis && top + card_h >= vis_top && top <= vis_bot {
                pen.fill(left, top, right - left, card_h, RADIUS, WHITE);
            }
            let mut y = top;
            for (pos, &i) in active_items.iter().enumerate() {
                let Some(qa) = faq.get(i) else { continue };
                let (hit, open) = (Hit::Help(i), v.help == Some(i));
                if has_vis && y + ROW >= vis_top && y <= vis_bot {
                    if pos > 0 {
                        pen.hairline(left, y, right - left);
                    }
                    let r = Rect::new(left, y, right - left, ROW);
                    if v.hover == Some(hit) || open {
                        pen.fill(r.x, r.y, r.w, r.h, RADIUS, HOVER);
                    }
                    pen.hit(r, hit);
                    let line = y + base(ROW, BODY);
                    pen.text(if open { "−" } else { "+" }, right - INSET, line, Align::Right, (BODY, 400, MUTE));
                    pen.cut(&qa.said(&qa.q, v.store), left + INSET, line, room - S6, Align::Left, (BODY, 600, INK));
                }
                y += ROW;
                if let Some((_, layout)) = opened.as_ref().filter(|(at, _)| *at == i) {
                    let clip_h = ((ANSWER_TOP + layout.height + ANSWER_END) * ans_t).max(0.0);
                    if ans_t >= 0.999 && ans_a >= 0.999 {
                        y = draw_answer(pen, layout, left + INSET, y + ANSWER_TOP) + ANSWER_END;
                    } else {
                        if has_vis && clip_h > 0.0 && y + clip_h >= vis_top && y <= vis_bot {
                            let whole = pen.clip;
                            let area = Rect::new(left, y, right - left, clip_h);
                            pen.item(Kind::PushClip { rect: area, radius: 0.0 });
                            pen.clip = parts::within(area, whole);
                            pen.with_group(0.0, 6.0 * (1.0 - ans_t), 1.0, (0.0, 0.0), ans_a, |pen| {
                                draw_answer(pen, layout, left + INSET, y + ANSWER_TOP);
                            });
                            pen.item(Kind::PopClip);
                            pen.clip = whole;
                        }
                        y += clip_h;
                    }
                }
            }
            bottom = y + S2;
        });
    });
    bottom
}

fn category_bar(pen: &mut Pen, v: &View, cats: &[HelpCategory], active_cat: usize, left: f32, right: f32, top: f32) -> f32 {
    if cats.is_empty() {
        return top;
    }
    let (pill_h, pad_x, gap_x, gap_y) = (S1 + LH_NOTE + S1, S3, S2, S2);
    let mut cx = left;
    let mut cy = top;
    let mut rects = Vec::with_capacity(cats.len());
    for (c, cat) in cats.iter().enumerate() {
        let on = c == active_cat;
        let hover = v.hover == Some(Hit::HelpCat(c));
        let ink = (NOTE, if on { 600 } else { 400 }, if on { WHITE } else if hover { INK } else { SEG_LABEL_OFF });
        let pill_w = (pen.wide(&cat.name, ink) + 2.0 * pad_x).min((right - left).max(16.0));
        if cx > left && cx + pill_w > right + 0.5 {
            cx = left;
            cy += pill_h + gap_y;
        }
        rects.push((Rect::new(cx, cy, pill_w, pill_h), ink, on, hover));
        cx += pill_w + gap_x;
    }
    let bar_bottom = cy + pill_h;
    if pen.clip.h <= 0.0 || bar_bottom < pen.clip.y || top > pen.clip.bottom() {
        return bar_bottom;
    }
    for (r, _, on, hover) in &rects {
        if !*on {
            pen.fill(r.x, r.y, r.w, r.h, 6.0, if *hover { HOVER } else { WHITE });
            pen.item(Kind::Border { rect: *r, radius: 6.0, color: RULE, width: 1.0 });
            pen.next();
        }
    }
    let to = rects[active_cat].0;
    pen.fill(to.x, to.y, to.w, to.h, 6.0, INK);
    for (c, ((r, ink, _, _), cat)) in rects.into_iter().zip(cats.iter()).enumerate() {
        pen.put(&cat.name, r.x + r.w / 2.0, r.y + base(pill_h, ink.0), Align::Center, ink);
        pen.hit(r, Hit::HelpCat(c));
    }
    cy + pill_h
}

#[derive(Clone)]
pub(super) struct AnswerLayout {
    pub(super) height: f32,
    room: f32,
    blocks: Vec<AnswerBlock>,
}

#[derive(Clone)]
enum AnswerBlock {
    Paragraph { lines: Vec<String> },
    /// A paragraph that is `**…**` as a whole.
    Strong { lines: Vec<String> },
    Subheading { lines: Vec<String> },
    Bullet { lines: Vec<String> },
    Callout { lines: Vec<String>, height: f32 },
    Table(TableLayout),
}

#[derive(Clone)]
struct TableLayout {
    width: f32,
    col_w: Vec<f32>,
    row_heights: Vec<f32>,
    cells: Vec<Vec<Vec<String>>>,
    /// True only when a cell has an unbreakable line wider than its column inner box.
    cell_overflows: Vec<Vec<bool>>,
    total_h: f32,
}

fn cached_answer(pen: &Pen, idx: usize, lang: Lang, store: bool, qa: &Qa, room: f32) -> std::rc::Rc<AnswerLayout> {
    use std::cell::RefCell;
    use std::rc::Rc;
    const SLOTS: usize = 4;
    type Entry = (usize, Lang, bool, u32, Rc<AnswerLayout>);
    thread_local! {
        static CACHE: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    }
    let bits = room.to_bits();
    if let Some(hit) = CACHE.with(|c| {
        let mut entries = c.borrow_mut();
        let pos = entries.iter().position(|(i, l, st, b, _)| *i == idx && *l == lang && *st == store && *b == bits)?;
        let entry = entries.remove(pos);
        let rc = Rc::clone(&entry.4);
        entries.push(entry);
        Some(rc)
    }) {
        return hit;
    }
    let built = Rc::new(layout_answer(pen, &qa.said(&qa.a, store), room));
    CACHE.with(|c| {
        let mut entries = c.borrow_mut();
        if entries.len() >= SLOTS {
            entries.remove(0);
        }
        entries.push((idx, lang, store, bits, Rc::clone(&built)));
    });
    built
}

pub(super) fn layout_answer(pen: &Pen, text: &str, room: f32) -> AnswerLayout {
    let room = room.max(0.0);
    let raw_lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let mut blocks = Vec::new();
    let mut idx = 0;

    while idx < raw_lines.len() {
        let line = raw_lines[idx];
        if line.trim().is_empty() {
            idx += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            blocks.push(AnswerBlock::Subheading { lines: wrap(rest, room.max(16.0), &|s| pen.wide(s, SUBHEADING_INK)) });
            idx += 1;
        } else if let Some(rest) = line.strip_prefix("- ") {
            blocks.push(AnswerBlock::Bullet { lines: wrap(rest, (room - S4).max(16.0), &|s| pen.wide(s, ANSWER)) });
            idx += 1;
        } else if line.starts_with("> ") {
            let wrap_w = (room - 2.0 * S3).max(16.0);
            let mut lines = Vec::new();
            while idx < raw_lines.len() {
                if let Some(rest) = raw_lines[idx].strip_prefix("> ") {
                    lines.extend(wrap(rest, wrap_w, &|s| pen.wide(s, CALLOUT_INK)));
                    idx += 1;
                } else {
                    break;
                }
            }
            let height = lines.len().max(1) as f32 * CALLOUT_H + 2.0 * S2;
            blocks.push(AnswerBlock::Callout { lines, height });
        } else if line.trim_start().starts_with('|') {
            let start = idx;
            while idx < raw_lines.len() && raw_lines[idx].trim_start().starts_with('|') {
                idx += 1;
            }
            let table_raw = &raw_lines[start..idx];
            if let Some(table) = layout_table(pen, table_raw, room) {
                blocks.push(AnswerBlock::Table(table));
            } else {
                for &raw in table_raw {
                    blocks.push(AnswerBlock::Paragraph { lines: wrap(raw, room.max(16.0), &|s| pen.wide(s, ANSWER)) });
                }
            }
        } else if let Some(bold) = line.strip_prefix("**").and_then(|l| l.strip_suffix("**")) {
            blocks.push(AnswerBlock::Strong { lines: wrap(bold, room.max(16.0), &|s| pen.wide(s, STRONG)) });
            idx += 1;
        } else {
            blocks.push(AnswerBlock::Paragraph { lines: wrap(line, room.max(16.0), &|s| pen.wide(s, ANSWER)) });
            idx += 1;
        }
    }

    let mut height = 0.0;
    for (i, block) in blocks.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| blocks.get(p));
        height += block_gap(prev, block) + block_height(block);
    }

    AnswerLayout { height, room, blocks }
}

pub(super) fn draw_answer(pen: &mut Pen, layout: &AnswerLayout, x: f32, y: f32) -> f32 {
    draw_answer_inner(pen, layout, x, y, true)
}

fn draw_answer_inner(pen: &mut Pen, layout: &AnswerLayout, x: f32, y: f32, cull: bool) -> f32 {
    let (vis_top, vis_bot) = if cull {
        if pen.clip.h <= 0.0 || y + layout.height < pen.clip.y || y > pen.clip.bottom() {
            return y + layout.height;
        }
        (pen.clip.y, pen.clip.bottom())
    } else {
        (f32::NEG_INFINITY, f32::INFINITY)
    };
    let mut cur_y = y;
    for (i, block) in layout.blocks.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| layout.blocks.get(p));
        cur_y += block_gap(prev, block);
        let bh = block_height(block);
        if cur_y + bh < vis_top || cur_y > vis_bot {
            cur_y += bh;
            continue;
        }
        match block {
            AnswerBlock::Paragraph { lines } | AnswerBlock::Strong { lines } => {
                let ink = if matches!(block, AnswerBlock::Strong { .. }) { STRONG } else { ANSWER };
                for l in lines {
                    if cur_y + LINE_H >= vis_top && cur_y <= vis_bot {
                        pen.put(l, x, cur_y + base(LINE_H, ink.0), Align::Left, ink);
                    }
                    cur_y += LINE_H;
                }
            }
            AnswerBlock::Subheading { lines } => {
                for l in lines {
                    if cur_y + SUBHEADING_H >= vis_top && cur_y <= vis_bot {
                        pen.put(l, x, cur_y + base(SUBHEADING_H, SUBHEADING_INK.0), Align::Left, SUBHEADING_INK);
                    }
                    cur_y += SUBHEADING_H;
                }
            }
            AnswerBlock::Bullet { lines } => {
                if cur_y + LINE_H >= vis_top && cur_y <= vis_bot {
                    pen.put("•", x, cur_y + base(LINE_H, ANSWER.0), Align::Left, ANSWER);
                }
                for l in lines {
                    if cur_y + LINE_H >= vis_top && cur_y <= vis_bot {
                        pen.put(l, x + S4, cur_y + base(LINE_H, ANSWER.0), Align::Left, ANSWER);
                    }
                    cur_y += LINE_H;
                }
            }
            AnswerBlock::Callout { lines, height } => {
                pen.fill(x, cur_y, layout.room, *height, 6.0, GROUND);
                pen.fill(x, cur_y, 3.0, *height, 1.5, EVEN);
                let mut ty = cur_y + S2;
                for l in lines {
                    if ty + CALLOUT_H >= vis_top && ty <= vis_bot {
                        pen.put(l, x + S3, ty + base(CALLOUT_H, CALLOUT_INK.0), Align::Left, CALLOUT_INK);
                    }
                    ty += CALLOUT_H;
                }
                cur_y += *height;
            }
            AnswerBlock::Table(t) => {
                draw_table_inner(pen, t, x, cur_y, cull);
                cur_y += t.total_h;
            }
        }
    }
    cur_y
}

fn block_gap(prev: Option<&AnswerBlock>, cur: &AnswerBlock) -> f32 {
    let Some(prev) = prev else { return 0.0 };
    let base_gap = match (prev, cur) {
        (AnswerBlock::Bullet { .. }, AnswerBlock::Bullet { .. }) => S1,
        (AnswerBlock::Subheading { .. }, _) => S1,
        _ => S2,
    };
    let sub_top = if matches!(cur, AnswerBlock::Subheading { .. }) { S2 } else { 0.0 };
    base_gap + sub_top
}

fn block_height(block: &AnswerBlock) -> f32 {
    match block {
        AnswerBlock::Paragraph { lines } | AnswerBlock::Strong { lines } | AnswerBlock::Bullet { lines } => lines.len().max(1) as f32 * LINE_H,
        AnswerBlock::Subheading { lines } => lines.len().max(1) as f32 * SUBHEADING_H,
        AnswerBlock::Callout { height, .. } => *height,
        AnswerBlock::Table(t) => t.total_h,
    }
}

fn table_cell_ink(row: usize, col: usize) -> Ink {
    if row == 0 || col == 0 {
        (NOTE, 600, INK)
    } else {
        (NOTE, 400, INK)
    }
}

fn parse_table_row(line: &str) -> Vec<String> {
    let s = line.trim();
    let s = s.strip_prefix('|').unwrap_or(s);
    let s = s.strip_suffix('|').unwrap_or(s);
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn is_table_divider(cells: &[String]) -> bool {
    !cells.is_empty() && cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')) && cells.iter().any(|c| c.contains('-'))
}

fn layout_table(pen: &Pen, raw_lines: &[&str], room: f32) -> Option<TableLayout> {
    let mut rows: Vec<Vec<String>> = raw_lines.iter().map(|l| parse_table_row(l)).filter(|cells| !is_table_divider(cells)).collect();
    let ncols = rows.first()?.len();
    if ncols < 2 {
        return None;
    }
    for row in &mut rows {
        row.resize(ncols, String::new());
    }

    let natural: Vec<f32> = (0..ncols)
        .map(|c| rows.iter().enumerate().map(|(r, row)| pen.wide(&row[c], table_cell_ink(r, c)) + 2.0 * TABLE_PAD_X).fold(0.0_f32, f32::max))
        .collect();

    let min_col = (room / ncols as f32).min(54.0);
    let total_natural: f32 = natural.iter().sum();
    let mut col_w = vec![0.0_f32; ncols];

    if total_natural <= room {
        let leftover = (room - total_natural).max(0.0);
        for (c, &nat) in natural.iter().enumerate() {
            let share = if total_natural > 0.0 { nat / total_natural } else { 1.0 / ncols as f32 };
            col_w[c] = nat + leftover * share;
        }
    } else {
        let compact: Vec<bool> = natural.iter().map(|&n| n <= min_col * 1.6).collect();
        let compact_sum: f32 = natural.iter().zip(&compact).filter(|&(_, &is_c)| is_c).map(|(&n, _)| n.max(min_col)).sum();
        let wide_count = compact.iter().filter(|&&is_c| !is_c).count();

        if wide_count > 0 && room - compact_sum >= wide_count as f32 * min_col {
            let rem = room - compact_sum;
            let excess_rem = (rem - wide_count as f32 * min_col).max(0.0);
            let wide_nat_excess: f32 = natural
                .iter()
                .zip(&compact)
                .filter(|&(_, &is_c)| !is_c)
                .map(|(&n, _)| (n - min_col).max(0.0))
                .sum();
            for c in 0..ncols {
                if compact[c] {
                    col_w[c] = natural[c].max(min_col);
                } else {
                    let share = if wide_nat_excess > 0.0 {
                        (natural[c] - min_col).max(0.0) / wide_nat_excess
                    } else {
                        1.0 / wide_count as f32
                    };
                    col_w[c] = min_col + excess_rem * share;
                }
            }
        } else {
            let excess_rem = (room - ncols as f32 * min_col).max(0.0);
            let nat_excess: f32 = natural.iter().map(|&n| (n - min_col).max(0.0)).sum();
            for c in 0..ncols {
                let share = if nat_excess > 0.0 {
                    (natural[c] - min_col).max(0.0) / nat_excess
                } else {
                    1.0 / ncols as f32
                };
                col_w[c] = min_col + excess_rem * share;
            }
        }
    }

    let sum_init: f32 = col_w[..ncols - 1].iter().sum();
    col_w[ncols - 1] = (room - sum_init).max(0.0);

    let mut cells = Vec::with_capacity(rows.len());
    let mut cell_overflows = Vec::with_capacity(rows.len());
    let mut row_heights = Vec::with_capacity(rows.len());
    for (r, row) in rows.iter().enumerate() {
        let mut wrapped_row = Vec::with_capacity(ncols);
        let mut overflow_row = Vec::with_capacity(ncols);
        let mut max_lines = 1_usize;
        for (c, cell) in row.iter().enumerate() {
            let ink = table_cell_ink(r, c);
            let wrap_w = (col_w[c] - 2.0 * TABLE_PAD_X).max(1.0);
            let wrapped = wrap(cell, wrap_w, &|s| pen.wide(s, ink));
            let max_draw_w = (col_w[c] - TABLE_PAD_X - 2.0).max(0.0);
            let overflows = wrapped.iter().any(|l| !l.is_empty() && pen.wide(l, ink) > max_draw_w + 0.01);
            max_lines = max_lines.max(wrapped.len());
            wrapped_row.push(wrapped);
            overflow_row.push(overflows);
        }
        row_heights.push(max_lines as f32 * TABLE_LINE_H + 2.0 * TABLE_PAD_Y);
        cells.push(wrapped_row);
        cell_overflows.push(overflow_row);
    }

    let total_h: f32 = row_heights.iter().sum();
    Some(TableLayout { width: room, col_w, row_heights, cells, cell_overflows, total_h })
}

#[cfg(test)]
fn draw_table(pen: &mut Pen, t: &TableLayout, x: f32, y: f32) {
    draw_table_inner(pen, t, x, y, true);
}

fn draw_table_inner(pen: &mut Pen, t: &TableLayout, x: f32, y: f32, cull: bool) {
    let (vis_top, vis_bot) = if cull {
        if pen.clip.h <= 0.0 || y + t.total_h <= pen.clip.y || y >= pen.clip.bottom() {
            return;
        }
        (pen.clip.y, pen.clip.bottom())
    } else {
        (f32::NEG_INFINITY, f32::INFINITY)
    };
    let table_rect = Rect::new(x, y, t.width, t.total_h);
    let table_clip = if cull { parts::within(table_rect, pen.clip) } else { table_rect };

    pen.fill(x, y, t.width, t.total_h, 6.0, WHITE);
    let hdr_h = t.row_heights[0];
    if y + hdr_h >= vis_top && y <= vis_bot {
        pen.fill(x, y, t.width, hdr_h, 6.0, GROUND);
        if t.row_heights.len() > 1 && hdr_h > 12.0 {
            pen.fill(x, y + 6.0, t.width, hdr_h - 6.0, 0.0, GROUND);
        }
    }

    // One table-level clip instead of per-cell clips; only overflowing cells emit a column clip.
    let pushed_table_clip = table_clip.w > 0.0 && table_clip.h > 0.0;
    if pushed_table_clip {
        pen.item(Kind::PushClip { rect: table_clip, radius: 0.0 });
    }
    let mut row_y = y;
    for (r, ((row, overflows_row), &rh)) in t.cells.iter().zip(&t.cell_overflows).zip(&t.row_heights).enumerate() {
        let row_bot = row_y + rh;
        if row_bot >= vis_top && row_y <= vis_bot {
            if r > 0 {
                pen.hairline(x, row_y, t.width);
            }
            let mut col_x = x;
            for (c, ((cell_lines, &overflows), &cw)) in row.iter().zip(overflows_row).zip(&t.col_w).enumerate() {
                let ink = table_cell_ink(r, c);
                if overflows {
                    pen.item(Kind::PushClip { rect: Rect::new(col_x + 2.0, row_y, (cw - 4.0).max(0.0), rh), radius: 0.0 });
                }
                for (li, line_str) in cell_lines.iter().enumerate() {
                    let line_top = row_y + TABLE_PAD_Y + li as f32 * TABLE_LINE_H;
                    if line_top + TABLE_LINE_H >= vis_top && line_top <= vis_bot {
                        let baseline = line_top + base(TABLE_LINE_H, ink.0);
                        pen.put(line_str, col_x + TABLE_PAD_X, baseline, Align::Left, ink);
                    }
                }
                if overflows {
                    pen.item(Kind::PopClip);
                }
                col_x += cw;
            }
        }
        row_y = row_bot;
    }
    if pushed_table_clip {
        pen.item(Kind::PopClip);
    }

    let mut col_x = x;
    for &cw in t.col_w.iter().take(t.col_w.len().saturating_sub(1)) {
        col_x += cw;
        pen.fill(col_x, y, pen.hair, t.total_h, 0.0, LINE);
    }
    pen.item(Kind::Border { rect: table_rect, radius: 6.0, color: RULE, width: 1.0 });
    pen.next();
}

fn feedback_card(pen: &mut Pen, f: FeedbackView<'_>, v: &View, top: f32) -> f32 {
    let (left, right) = (pen.pane.0, pen.pane.1);
    let card_at = pen.card(top);
    let inner_x = left + INSET;
    let inner_w = right - left - 2.0 * INSET;
    let mut cur = top + S4;

    // Multi-line input box
    let sending = matches!(f.status, FeedbackStatus::Sending);
    let box_rect = Rect::new(inner_x, cur, inner_w, INPUT_H);
    pen.fill(box_rect.x, box_rect.y, box_rect.w, box_rect.h, 6.0, GROUND);
    let border_col = if !sending && v.hover == Some(Hit::FeedbackInput) {
        MUTE
    } else {
        Color::hex(0xd4d8dd, 1.0)
    };
    pen.item(Kind::Border { rect: box_rect, radius: 6.0, color: border_col, width: 1.0 });
    pen.next();
    if !sending {
        pen.hit(box_rect, Hit::FeedbackInput);
    }

    let text_ink = (TEXT, 400, INK);
    let ph_ink = (TEXT, 400, MUTE);
    let text_w = inner_w - 2.0 * S3;
    let normalized = f.draft.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    let chars = trimmed.chars().count();
    let lines_count = trimmed.lines().count();

    pen.item(Kind::PushClip { rect: Rect::new(box_rect.x + S2, box_rect.y + S1, box_rect.w - 2.0 * S2, box_rect.h - S1 - S6), radius: 0.0 });
    if f.draft.is_empty() {
        let ph = t("输入建议、吐槽或遇到的问题（最多 500 字，Ctrl+Enter 发送）");
        let wrapped = wrap(&ph, text_w, &|s| pen.wide(s, ph_ink));
        for (i, line_str) in wrapped.iter().take(4).enumerate() {
            pen.put(line_str, box_rect.x + S3, box_rect.y + S2 + i as f32 * LH + base(LH, TEXT), Align::Left, ph_ink);
        }
    } else {
        let mut draw_y = box_rect.y + S2;
        for para in normalized.split('\n') {
            if para.is_empty() {
                draw_y += LH;
                continue;
            }
            for line_str in wrap(para, text_w, &|s| pen.wide(s, text_ink)) {
                if draw_y + LH <= box_rect.bottom() - S6 {
                    pen.put(&line_str, box_rect.x + S3, draw_y + base(LH, TEXT), Align::Left, text_ink);
                }
                draw_y += LH;
            }
        }
    }
    pen.item(Kind::PopClip);

    let count_col = if chars > 500 || lines_count > 30 { THEM } else { MUTE };
    pen.put(&format!("{chars}/500"), box_rect.right() - S3, box_rect.bottom() - S6 + base(LH_NOTE, NOTE), Align::Right, (NOTE, 400, count_col));
    cur += INPUT_H + S2;

    // Muted attachment + daily quota line
    let attach = t("会附上：程序日志、设置、版本和系统信息、游戏账号名和区服");
    let quota = fmt("今天还能发 {} 条", &[&f.remaining.to_string()]);
    let note_text = format!("{attach} · {quota}");
    let note_ink = (NOTE, 400, MUTE);
    for l in wrap(&note_text, inner_w, &|s| pen.wide(s, note_ink)) {
        pen.put(&l, inner_x, cur + base(LH_NOTE, NOTE), Align::Left, note_ink);
        cur += LH_NOTE;
    }

    // Status message in place (if any)
    let status_line: Option<(String, Color, bool)> = match f.status {
        FeedbackStatus::Idle => (f.remaining == 0).then(|| (t("今天已经发了 3 条，明天再来").into_owned(), WARN, false)),
        FeedbackStatus::Sending => Some((t("正在发送…").into_owned(), MUTE, true)),
        FeedbackStatus::Sent(id) => Some((fmt("已发送，编号 {}", &[id]), US, false)),
        FeedbackStatus::OverQuota => Some((t("今天已经发了 3 条，明天再来").into_owned(), WARN, false)),
        FeedbackStatus::Failed(reason) => Some((fmt("没发出去：{}，文字已保留，稍后再试", &[&t(reason)]), THEM, false)),
    };
    if let Some((msg, col, spin)) = status_line {
        cur += S2;
        let msg_ink = (TEXT, 400, col);
        let msg_x = inner_x + if spin { 20.0 } else { 0.0 };
        let lines = wrap(&msg, inner_w - if spin { 20.0 } else { 0.0 }, &|s| pen.wide(s, msg_ink));
        if spin {
            pen.spin(inner_x, cur + base(LH, TEXT));
        }
        for l in lines {
            pen.put(&l, msg_x, cur + base(LH, TEXT), Align::Left, msg_ink);
            cur += LH;
        }
    }

    // Action buttons at bottom right: 取消 and 发送
    cur += S3;
    let can_send = v.prefs.share_asked && !sending && f.remaining > 0 && !trimmed.is_empty() && chars <= 500 && lines_count <= 30;
    let send_ink = (TEXT, 600, if can_send { WHITE } else { MUTE });
    let send_w = (pen.width("发送", send_ink) + 2.0 * S4).max(76.0);
    let send_rect = Rect::new(right - INSET - send_w, cur, send_w, BUTTON);
    let send_bg = if !can_send {
        Color::hex(0xd4d8dd, 1.0)
    } else if v.hover == Some(Hit::FeedbackSend) {
        EVEN
    } else {
        INK
    };
    pen.item(Kind::Fill { rect: send_rect, radius: 6.0, color: send_bg });
    pen.next();
    pen.text("发送", send_rect.x + send_rect.w / 2.0, cur + base(BUTTON, TEXT), Align::Center, send_ink);
    if can_send {
        pen.hit(send_rect, Hit::FeedbackSend);
    } else if !v.prefs.share_asked {
        pen.tip(send_rect, consent(v));
    }

    let cancel_ink = choice(TEXT, false, v.hover == Some(Hit::FeedbackCancel));
    let cancel_w = pen.width("取消", cancel_ink) + 2.0 * S3;
    let cancel_rect = Rect::new(send_rect.x - S2 - cancel_w, cur, cancel_w, BUTTON);
    if v.hover == Some(Hit::FeedbackCancel) {
        pen.fill(cancel_rect.x, cancel_rect.y, cancel_rect.w, cancel_rect.h, 6.0, HOVER);
    }
    pen.text("取消", cancel_rect.x + cancel_rect.w / 2.0, cur + base(BUTTON, TEXT), Align::Center, cancel_ink);
    pen.hit(cancel_rect, Hit::FeedbackCancel);

    let bottom = cur + BUTTON + S4;
    pen.grow(card_at, bottom - top);
    bottom
}

const REPLY_MODAL_W: f32 = 600.0;
const REPLY_MODAL_PAD: f32 = S6;
/// All of the window but its list: the title over it, 关闭 under it.
const REPLY_CHROME: f32 = REPLY_MODAL_PAD + LH + S3 + S4 + BUTTON + REPLY_MODAL_PAD;
const GOLD_BADGE_BG: Color = Color::hex(0xfdf3d1, 1.0);
const GOLD_BADGE_FG: Color = Color::hex(0x8c5a00, 1.0);
const REV_BADGE_BG: Color = Color::hex(0xe8f0fb, 1.0);
const REV_BADGE_FG: Color = Color::hex(0x0a64c8, 1.0);

fn format_reply_time(raw: &str) -> String {
    if raw.len() >= 16 && raw.as_bytes().get(10) == Some(&b'T') && raw.bytes().all(|b| b.is_ascii_graphic()) {
        format!("{} {} UTC", &raw[..10], &raw[11..16])
    } else {
        raw.to_string()
    }
}

const REPLY_ID_INK: Ink = (BODY, 600, INK);
const REPLY_TIME_INK: Ink = (NOTE, 400, MUTE);
const REPLY_HDR_TIME_GAP: f32 = S3;
/// A badge's words, its height, and from one row of badges to the next.
const REPLY_BADGE: (f32, u16) = (NOTE, 600);
const REPLY_BADGE_H: f32 = LH_NOTE;
const REPLY_BADGE_STEP: f32 = LH_NOTE + S1;

struct ReplyBadge {
    label: &'static str,
    bg: Color,
    fg: Color,
    dx: f32,
    dy: f32,
    w: f32,
}

struct ReplyHeader {
    /// Total height including the gap before the quote box or reply body.
    height: f32,
    id_room: f32,
    id_fits: bool,
    badges: [Option<ReplyBadge>; 2],
    time_base: f32,
    time_right: bool,
    time_fits: bool,
}

struct LaidReply {
    id: String,
    at: String,
    header: ReplyHeader,
    orig: Option<(Vec<String>, f32)>,
    body: AnswerLayout,
}

fn layout_reply_header(pen: &Pen, it: &AuthorReplyView, at: &str, room: f32) -> ReplyHeader {
    let room = room.max(0.0);
    let id_w = pen.wide(&it.id, REPLY_ID_INK);
    let at_w = pen.wide(at, REPLY_TIME_INK);
    let is_new = it.unread || it.just_read;
    let revised = it.rev > 1;

    let mut raw: [Option<(&'static str, Color, Color, f32)>; 2] = [None, None];
    let mut n_badges = 0usize;
    if is_new {
        let w = (pen.width("新", (REPLY_BADGE.0, REPLY_BADGE.1, GOLD_BADGE_FG)) + S3).min(room);
        raw[n_badges] = Some(("新", GOLD_BADGE_BG, GOLD_BADGE_FG, w));
        n_badges += 1;
    }
    if revised {
        let w = (pen.width("已修订", (REPLY_BADGE.0, REPLY_BADGE.1, REV_BADGE_FG)) + S3).min(room);
        raw[n_badges] = Some(("已修订", REV_BADGE_BG, REV_BADGE_FG, w));
        n_badges += 1;
    }

    let badges_w: f32 = raw.iter().flatten().map(|b| b.3).sum::<f32>() + if n_badges > 1 { S1 } else { 0.0 };
    let left_w = if n_badges > 0 { id_w + S2 + badges_w } else { id_w };
    let id_fits = id_w <= room;

    if left_w <= room {
        let mut badges: [Option<ReplyBadge>; 2] = [None, None];
        let mut bx = id_w + S2;
        // its words on the line of the id
        let dy = base(LH, BODY) - base(REPLY_BADGE_H, REPLY_BADGE.0);
        for (slot, b) in badges.iter_mut().zip(raw.into_iter().flatten()) {
            *slot = Some(ReplyBadge { label: b.0, bg: b.1, fg: b.2, dx: bx, dy, w: b.3 });
            bx += b.3 + S1;
        }
        if left_w + REPLY_HDR_TIME_GAP + at_w <= room {
            return ReplyHeader {
                height: LH + S2,
                id_room: room,
                id_fits,
                badges,
                time_base: base(LH, BODY),
                time_right: true,
                time_fits: true,
            };
        }
        return ReplyHeader {
            height: LH + LH_NOTE + S2,
            id_room: room,
            id_fits,
            badges,
            time_base: LH + base(LH_NOTE, NOTE),
            time_right: false,
            time_fits: at_w <= room,
        };
    }

    let mut cur_y = LH + S1;
    let mut badges: [Option<ReplyBadge>; 2] = [None, None];
    let mut bx = 0.0_f32;
    for (slot, b) in badges.iter_mut().zip(raw.into_iter().flatten()) {
        if bx > 0.0 && bx + b.3 > room {
            bx = 0.0;
            cur_y += REPLY_BADGE_STEP;
        }
        *slot = Some(ReplyBadge { label: b.0, bg: b.1, fg: b.2, dx: bx, dy: cur_y, w: b.3 });
        bx += b.3 + S1;
    }
    let used_on_row = if bx > 0.0 { bx - S1 } else { 0.0 };
    if used_on_row > 0.0 && used_on_row + REPLY_HDR_TIME_GAP + at_w <= room {
        ReplyHeader {
            height: cur_y + LH_NOTE + S2,
            id_room: room,
            id_fits,
            badges,
            time_base: cur_y + base(LH_NOTE, NOTE),
            time_right: true,
            time_fits: true,
        }
    } else {
        if used_on_row > 0.0 {
            cur_y += REPLY_BADGE_STEP;
        }
        ReplyHeader {
            height: cur_y + LH_NOTE + S2,
            id_room: room,
            id_fits,
            badges,
            time_base: cur_y + base(LH_NOTE, NOTE),
            time_right: false,
            time_fits: at_w <= room,
        }
    }
}

fn draw_reply_header(pen: &mut Pen, item: &LaidReply, x: f32, y: f32, line_w: f32) {
    let hdr = &item.header;
    let id_line = y + base(LH, BODY);
    if hdr.id_fits {
        pen.put(&item.id, x, id_line, Align::Left, REPLY_ID_INK);
    } else {
        pen.cut(&item.id, x, id_line, hdr.id_room, Align::Left, REPLY_ID_INK);
    }
    for b in hdr.badges.iter().flatten() {
        let bx = x + b.dx;
        let by = y + b.dy;
        let badge_ink = (REPLY_BADGE.0, REPLY_BADGE.1, b.fg);
        pen.fill(bx, by, b.w, REPLY_BADGE_H, 4.0, b.bg);
        let text_room = (b.w - S3).max(0.0);
        let line = by + base(REPLY_BADGE_H, badge_ink.0);
        if pen.width(b.label, badge_ink) > text_room + 0.01 {
            pen.ell(b.label, bx + S3 / 2.0, line, text_room, Align::Left, badge_ink);
        } else {
            pen.text(b.label, bx + b.w / 2.0, line, Align::Center, badge_ink);
        }
    }
    let time_line = y + hdr.time_base;
    if hdr.time_right {
        pen.put(&item.at, x + line_w, time_line, Align::Right, REPLY_TIME_INK);
    } else if hdr.time_fits {
        pen.put(&item.at, x, time_line, Align::Left, REPLY_TIME_INK);
    } else {
        pen.cut(&item.at, x, time_line, line_w, Align::Left, REPLY_TIME_INK);
    }
}

/// 你的反馈 over what was written, then its lines.
const ORIG_BODY_TOP: f32 = S2 + LH_NOTE;
const ORIG_INK: Ink = (TEXT, 400, MUTE);
const ORIG_LINE_H: f32 = LH;
const ORIG_PAD_BOTTOM: f32 = S2;
/// From one reply to the next, the hairline between them halfway.
const REPLY_GAP: f32 = 2.0 * S3;

fn layout_replies(pen: &Pen, items: &[AuthorReplyView], room: f32) -> (Vec<LaidReply>, f32) {
    let mut laid = Vec::with_capacity(items.len());
    let mut total = 0.0;
    let orig_wrap_w = (room - 2.0 * S3).max(16.0);
    for (idx, it) in items.iter().enumerate() {
        if idx > 0 {
            total += REPLY_GAP;
        }
        let at = format_reply_time(&it.replied_at_utc);
        let header = layout_reply_header(pen, it, &at, room);
        let orig = it.orig_text.as_deref().filter(|s| !s.trim().is_empty()).map(|s| {
            let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
            let mut lines = Vec::new();
            for para in normalized.split('\n') {
                if para.is_empty() {
                    lines.push(String::new());
                } else {
                    lines.extend(wrap(para, orig_wrap_w, &|p| pen.wide(p, ORIG_INK)));
                }
            }
            let h = ORIG_BODY_TOP + lines.len().max(1) as f32 * ORIG_LINE_H + ORIG_PAD_BOTTOM;
            (lines, h)
        });
        let body = layout_answer(pen, &it.text, room);
        let h = header.height + orig.as_ref().map_or(0.0, |o| o.1 + S3) + body.height;
        total += h;
        laid.push(LaidReply { id: it.id.clone(), at, header, orig, body });
    }
    if items.is_empty() {
        total = ROW;
    }
    (laid, total)
}

/// Modal dialog listing author replies (`v.replies_open`), reusing `letter::window`'s style and `layout_answer`.
pub(super) fn replies_window(pen: &mut Pen, d: &Lists, v: &View) {
    if !v.replies_open {
        return;
    }
    pen.cover();
    pen.section("feedback-replies");
    let (w, h) = v.size;
    let (bg_a, card_s, card_a) = super::update::modal_fx(v);
    pen.fill(0.0, 0.0, w, h, 0.0, Color { a: 0.45 * bg_a, ..INK });
    let card_w = REPLY_MODAL_W.min((w - 16.0).max(320.0));
    let inner = card_w - 2.0 * REPLY_MODAL_PAD;
    let narrow = (inner - BAR - 6.0).max(16.0);
    let chrome = REPLY_CHROME;
    let room = (h - 16.0 - chrome).max(0.0);
    let (mut laid, mut content) = layout_replies(pen, d.replies, inner);
    if content - room >= 0.5 {
        let next = layout_replies(pen, d.replies, narrow);
        laid = next.0;
        content = next.1;
    }
    let shown = content.min(room);
    let card_h = chrome + shown;
    let (left, top) = ((w - card_w) / 2.0, ((h - card_h) / 2.0).max(8.0));
    let (x, right) = (left + REPLY_MODAL_PAD, left + card_w - REPLY_MODAL_PAD);
    pen.with_group(0.0, 10.0 * (1.0 - card_s), 0.96 + 0.04 * card_s, (left + card_w / 2.0, top + card_h / 2.0), card_a, |pen| {
        pen.fill(left, top, card_w, card_h, 12.0, WHITE);
        pen.text("作者回信", x, top + REPLY_MODAL_PAD + base(LH, TITLE), Align::Left, (TITLE, 600, INK));
        let area = Rect::new(x, top + REPLY_MODAL_PAD + LH + S3, inner, shown);
        let mut scroll = v.log;
        pen.log = Bar::new(area, content, &mut scroll);
        let line_w = if pen.log.is_some() { narrow } else { inner };
        let whole = pen.clip;
        pen.item(Kind::PushClip { rect: area, radius: 0.0 });
        pen.clip = parts::within(area, whole);
        let mut y = area.y - scroll.offset();
        if laid.is_empty() {
            pen.text("暂时还没有作者回信", x, y + base(ROW, TEXT), Align::Left, (TEXT, 400, MUTE));
        } else {
            for (idx, item) in laid.iter().enumerate() {
                if idx > 0 {
                    pen.hairline(x, y + REPLY_GAP / 2.0, line_w);
                    y += REPLY_GAP;
                }
                draw_reply_header(pen, item, x, y, line_w);
                y += item.header.height;
                if let Some((lines, oh)) = &item.orig {
                    pen.fill(x, y, line_w, *oh, 6.0, GROUND);
                    pen.fill(x, y, 3.0, *oh, 1.5, RULE);
                    pen.text("你的反馈", x + S3, y + S2 + base(LH_NOTE, NOTE), Align::Left, (NOTE, 400, MUTE));
                    let mut oy = y + ORIG_BODY_TOP;
                    for l in lines {
                        if !l.is_empty() {
                            pen.put(l, x + S3, oy + base(ORIG_LINE_H, ORIG_INK.0), Align::Left, ORIG_INK);
                        }
                        oy += ORIG_LINE_H;
                    }
                    y += *oh + S3;
                }
                // Author replies modal stays unculled so its outer scroll clip governs visibility without breaking full-card layout tests.
                draw_answer_inner(pen, &item.body, x, y, false);
                y += item.body.height;
            }
        }
        pen.item(Kind::PopClip);
        pen.clip = whole;
        if let Some(bar) = pen.log {
            pen.bar(&bar, &scroll, Hit::LogBar, parts::THUMB);
        }
        let (row, ink) = (area.bottom() + S4, (TEXT, 600, WHITE));
        let wide = pen.width("关闭", ink) + 2.0 * S4;
        let rect = Rect::new(right - wide, row, wide, BUTTON);
        pen.item(Kind::Fill { rect, radius: 6.0, color: if v.hover == Some(Hit::FeedbackRepliesClose) { EVEN } else { INK } });
        pen.next();
        pen.text("关闭", right - wide / 2.0, row + base(BUTTON, ink.0), Align::Center, ink);
        pen.hit(rect, Hit::FeedbackRepliesClose);
    });
}

/// Two pages under one tab, the one on show in the pill (`feel` glides it there); 32 high. Returns the track width.
pub(super) fn switch(pen: &mut Pen, v: &View, x: f32, top: f32, items: [(Hit, &str); 2], active_idx: usize) -> f32 {
    let (pad_x, track_pad, gap, seg_h, track_h) = (S3, 3.0, 2.0, 26.0, 32.0);
    let widths: Vec<f32> = items.iter().map(|(_, label)| 2.0 * pad_x + pen.width(label, (TEXT, 600, INK))).collect();
    let total = 2.0 * track_pad + widths.iter().sum::<f32>() + gap;
    pen.fill(x, top, total, track_h, RADIUS, SEG_TRACK);
    let mut rects = Vec::with_capacity(2);
    let mut sx = x + track_pad;
    for &seg_w in &widths {
        rects.push(Rect::new(sx, top + track_pad, seg_w, seg_h));
        sx += seg_w + gap;
    }
    let pill = rects[active_idx];
    pen.fill(pill.x, pill.y, pill.w, pill.h, 6.0, WHITE);
    pen.item(Kind::Border { rect: pill, radius: 6.0, color: RULE, width: 1.0 });
    for (i, ((hit, label), r)) in items.into_iter().zip(rects).enumerate() {
        let on = i == active_idx;
        let hover = v.hover == Some(hit);
        let ink = (TEXT, if on { 600 } else { 400 }, if on || hover { INK } else { SEG_LABEL_OFF });
        pen.text(label, r.x + r.w / 2.0, r.y + base(seg_h, ink.0), Align::Center, ink);
        pen.hit(r, hit);
    }
    total
}

fn sponsor_card(pen: &mut Pen, v: &View, top: f32) -> f32 {
    pen.section("sponsor");
    let (left, right) = (pen.pane.0, pen.pane.1);
    let card_at = pen.card(top);
    let wide = right - left >= 608.0;
    let zh = v.prefs.lang == Lang::Zh;
    let (inner_x, inner_w) = (left + INSET, right - left - 2.0 * INSET);
    let body_top = top + S4;

    let bottom = if !zh {
        let mut cur = draw_sponsor_heading(pen, inner_x, body_top, inner_w);
        cur = draw_sponsor_copy(pen, inner_x, cur, inner_w) + S4;
        pen.hairline(left, cur, right - left);
        cur += S4;
        if wide {
            let gap = S6;
            let col_w = (inner_w - gap * 2.0 - 1.0) / 2.0;
            let left_bottom = draw_afdian_section(pen, v, inner_x, cur, col_w);
            let col2_x = inner_x + col_w + gap + 1.0 + gap;
            let right_bottom = draw_bmc_section(pen, v, col2_x, cur, col_w);
            let row_h = (left_bottom - cur).max(right_bottom - cur);
            pen.fill(inner_x + col_w + gap, cur, 1.0, row_h, 0.0, LINE);
            cur + row_h + S4
        } else {
            cur = draw_afdian_section(pen, v, inner_x, cur, inner_w) + S4;
            pen.hairline(left, cur, right - left);
            draw_bmc_section(pen, v, inner_x, cur + S4, inner_w) + S4
        }
    } else if wide {
        let (qr_col_w, gap) = (216.0, S6);
        let left_w = inner_w - qr_col_w - gap * 2.0 - 1.0;

        let mut cur = draw_sponsor_heading(pen, inner_x, body_top, left_w);
        cur = draw_sponsor_copy(pen, inner_x, cur, left_w) + S4;
        // under the words only: the code beside them is a column of its own
        pen.hairline(inner_x, cur, left_w);
        cur += S4;
        let left_bottom = draw_afdian_section(pen, v, inner_x, cur, left_w);

        let qr_size = 172.0;
        let cap_ink = (NOTE, 400, MUTE);
        let cap_lines = wrap(&t("微信扫一扫，金额随意"), qr_col_w, &|s| pen.wide(s, cap_ink));
        let qr_block_h = qr_size + S2 + LH + cap_lines.len().max(1) as f32 * LH_NOTE;
        let content_h = (left_bottom - body_top).max(qr_block_h);

        pen.fill(inner_x + left_w + gap, body_top, 1.0, content_h, 0.0, LINE);

        let qr_col_x = inner_x + left_w + gap + 1.0 + gap;
        let qr_cx = qr_col_x + qr_col_w / 2.0;
        let mut qy = body_top + (content_h - qr_block_h) / 2.0;
        pen.item(Kind::Image { image: Picture::WechatTip, rect: Rect::new(qr_cx - qr_size / 2.0, qy, qr_size, qr_size), opacity: 1.0 });
        qy += qr_size + S2;

        let row_w = WECHAT_DOT + pen.width("微信赞赏", (BODY, 600, INK));
        draw_wechat_name(pen, qr_cx - row_w / 2.0, qy);
        qy += LH;

        for line_str in cap_lines {
            pen.put(&line_str, qr_cx, qy + base(LH_NOTE, cap_ink.0), Align::Center, cap_ink);
            qy += LH_NOTE;
        }
        body_top + content_h + S4
    } else {
        let mut cur = draw_sponsor_heading(pen, inner_x, body_top, inner_w);
        cur = draw_sponsor_copy(pen, inner_x, cur, inner_w) + S4;
        pen.hairline(left, cur, right - left);
        cur = draw_afdian_section(pen, v, inner_x, cur + S4, inner_w) + S4;
        pen.hairline(left, cur, right - left);
        cur += S4;

        let qr_size = 124.0;
        let cap_ink = (NOTE, 400, MUTE);
        if inner_w >= 260.0 {
            pen.item(Kind::Image { image: Picture::WechatTip, rect: Rect::new(inner_x, cur, qr_size, qr_size), opacity: 1.0 });
            let tx = inner_x + qr_size + S4;
            let tw = (inner_x + inner_w - tx).max(60.0);
            let cap_lines = wrap(&t("微信扫一扫，金额随意"), tw, &|s| pen.wide(s, cap_ink));
            let text_h = LH + cap_lines.len().max(1) as f32 * LH_NOTE;
            let mut ty = cur + (qr_size - text_h) / 2.0;
            draw_wechat_name(pen, tx, ty);
            ty += LH;
            for line_str in cap_lines {
                pen.put(&line_str, tx, ty + base(LH_NOTE, cap_ink.0), Align::Left, cap_ink);
                ty += LH_NOTE;
            }
            cur + qr_size + S4
        } else {
            let cx = inner_x + inner_w / 2.0;
            pen.item(Kind::Image { image: Picture::WechatTip, rect: Rect::new(cx - qr_size / 2.0, cur, qr_size, qr_size), opacity: 1.0 });
            cur += qr_size + S2;
            let row_w = WECHAT_DOT + pen.width("微信赞赏", (BODY, 600, INK));
            draw_wechat_name(pen, cx - row_w / 2.0, cur);
            cur += LH;
            for line_str in wrap(&t("微信扫一扫，金额随意"), inner_w, &|s| pen.wide(s, cap_ink)) {
                pen.put(&line_str, cx, cur + base(LH_NOTE, cap_ink.0), Align::Center, cap_ink);
                cur += LH_NOTE;
            }
            cur + S4
        }
    };

    pen.grow(card_at, bottom - top);
    bottom + S2
}

/// The green dot before 微信赞赏, with its gap.
const WECHAT_DOT: f32 = 6.0 + S2;
fn draw_wechat_name(pen: &mut Pen, x: f32, y: f32) {
    pen.fill(x, y + (LH - 6.0) / 2.0, 6.0, 6.0, 3.0, US);
    pen.text("微信赞赏", x + WECHAT_DOT, y + base(LH, BODY), Align::Left, (BODY, 600, INK));
}

fn draw_sponsor_heading(pen: &mut Pen, x: f32, y: f32, w: f32) -> f32 {
    let title_ink = (TITLE, 600, INK);
    let badge_ink = (NOTE, 600, US);
    let line = y + base(LH, TITLE);
    pen.text("支持海猴通鉴", x, line, Align::Left, title_ink);
    let title_w = pen.width("支持海猴通鉴", title_ink);
    let pill_w = (pen.width("免费 · 无广告 · 永无付费墙", badge_ink) + 2.0 * S2).min(w);
    // beside the title its words stand on the title's line
    let beside = title_w + S2 + pill_w <= w;
    let (px, py) = if beside { (x + title_w + S2, line - base(LH_NOTE, NOTE)) } else { (x, y + LH + S2) };
    pen.fill(px, py, pill_w, LH_NOTE, 4.0, SPONSOR_BADGE_BG);
    pen.ell("免费 · 无广告 · 永无付费墙", px + S2, py + base(LH_NOTE, NOTE), (pill_w - 2.0 * S2).max(0.0), Align::Left, badge_ink);
    if beside { y + LH + S3 } else { py + LH_NOTE + S3 }
}

fn draw_sponsor_copy(pen: &mut Pen, x: f32, mut y: f32, w: f32) -> f32 {
    let paras = [
        "海猴通鉴最初只是我业余时间写给自己打随机战用的小工具。它一直免费、无广告，以后也不会设任何付费门槛，所有功能大家放心使用。",
        "不过缓存服务器和 AI 订阅每月都有固定开销。如果它曾帮你避过坑、看过局，方便的话可以请我喝杯咖啡，顺便给服务器续口命。赞赏全凭自愿，玩得开心最重要，祝各位舰长把把顺风！",
    ];
    for (i, para) in paras.iter().enumerate() {
        for line_str in wrap(&t(para), w, &|s| pen.wide(s, SPONSOR_COPY)) {
            pen.put(&line_str, x, y + base(LH, SPONSOR_COPY.0), Align::Left, SPONSOR_COPY);
            y += LH;
        }
        if i == 0 {
            y += S2;
        }
    }
    y
}

fn draw_afdian_section(pen: &mut Pen, v: &View, x: f32, mut y: f32, w: f32) -> f32 {
    let title_ink = (BODY, 600, INK);
    let note_ink = (NOTE, 400, MUTE);
    pen.text("爱发电", x, y + base(LH, BODY), Align::Left, title_ink);
    let title_w = pen.width("爱发电", title_ink);
    let note_w = pen.width("支持微信 / 支付宝 · 单次或按月", note_ink);
    if title_w + S2 + note_w <= w {
        pen.text("支持微信 / 支付宝 · 单次或按月", x + title_w + S2, y + base(LH, BODY), Align::Left, note_ink);
        y += LH;
    } else {
        y += LH;
        for line_str in wrap(&t("支持微信 / 支付宝 · 单次或按月"), w, &|s| pen.wide(s, note_ink)) {
            pen.put(&line_str, x, y + base(LH_NOTE, note_ink.0), Align::Left, note_ink);
            y += LH_NOTE;
        }
    }
    y += S3;

    let btn_ink = (TEXT, 600, WHITE);
    let btn_w = (pen.width("前往爱发电 ›", btn_ink) + 2.0 * S4).max(128.0).min(w);
    let btn_rect = Rect::new(x, y, btn_w, BUTTON);
    let bg = if v.hover == Some(Hit::SponsorAfdian) { AFDIAN_HOVER } else { AFDIAN_BG };
    pen.item(Kind::Fill { rect: btn_rect, radius: 6.0, color: bg });
    pen.next();
    pen.text("前往爱发电 ›", btn_rect.x + btn_rect.w / 2.0, y + base(BUTTON, TEXT), Align::Center, btn_ink);
    pen.hit(btn_rect, Hit::SponsorAfdian);
    pen.tip(btn_rect, "sponsor_afdian");

    let url_ink = (NOTE, 400, NOLOG);
    let url_w = pen.wide("ifdian.net/a/Tsurumi2778", url_ink);
    if btn_w + S3 + url_w <= w {
        pen.put("ifdian.net/a/Tsurumi2778", x + btn_w + S3, y + base(BUTTON, TEXT), Align::Left, url_ink);
        y + BUTTON
    } else {
        y += BUTTON + S2;
        pen.put("ifdian.net/a/Tsurumi2778", x, y + base(LH_NOTE, url_ink.0), Align::Left, url_ink);
        y + LH_NOTE
    }
}

fn draw_bmc_section(pen: &mut Pen, v: &View, x: f32, mut y: f32, w: f32) -> f32 {
    let title_ink = (BODY, 600, INK);
    let note_ink = (NOTE, 400, MUTE);
    pen.put("Buy Me a Coffee", x, y + base(LH, BODY), Align::Left, title_ink);
    let title_w = pen.wide("Buy Me a Coffee", title_ink);
    let note_w = pen.width("支持国际卡 / Apple Pay / Google Pay", note_ink);
    if title_w + S2 + note_w <= w {
        pen.text("支持国际卡 / Apple Pay / Google Pay", x + title_w + S2, y + base(LH, BODY), Align::Left, note_ink);
        y += LH;
    } else {
        y += LH;
        for line_str in wrap(&t("支持国际卡 / Apple Pay / Google Pay"), w, &|s| pen.wide(s, note_ink)) {
            pen.put(&line_str, x, y + base(LH_NOTE, note_ink.0), Align::Left, note_ink);
            y += LH_NOTE;
        }
    }
    y += S3;

    let btn_ink = (TEXT, 600, INK);
    let btn_w = (pen.wide("Buy Me a Coffee ›", btn_ink) + 2.0 * S4).max(128.0).min(w);
    let btn_rect = Rect::new(x, y, btn_w, BUTTON);
    let bg = if v.hover == Some(Hit::SponsorBmc) { BMC_HOVER } else { BMC_BG };
    pen.item(Kind::Fill { rect: btn_rect, radius: 6.0, color: bg });
    pen.next();
    pen.put("Buy Me a Coffee ›", btn_rect.x + btn_rect.w / 2.0, y + base(BUTTON, TEXT), Align::Center, btn_ink);
    pen.hit(btn_rect, Hit::SponsorBmc);
    pen.tip(btn_rect, "sponsor_bmc");

    let url_ink = (NOTE, 400, NOLOG);
    let url_w = pen.wide("buymeacoffee.com/Simohara", url_ink);
    if btn_w + S3 + url_w <= w {
        pen.put("buymeacoffee.com/Simohara", x + btn_w + S3, y + base(BUTTON, TEXT), Align::Left, url_ink);
        y + BUTTON
    } else {
        y += BUTTON + S2;
        pen.put("buymeacoffee.com/Simohara", x, y + base(LH_NOTE, url_ink.0), Align::Left, url_ink);
        y + LH_NOTE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::Flat;

    fn test_pen() -> Pen<'static> {
        let v = View { size: (840.0, 720.0), scale: 1.0, ..Default::default() };
        Pen::new(&v, &Flat)
    }

    #[test]
    fn empty_and_whitespace_answers_do_not_panic() {
        let mut pen = test_pen();
        for text in ["", "   \n\n  \r\n "] {
            let layout = layout_answer(&pen, text, 400.0);
            assert_eq!(layout.height, 0.0);
            let end_y = draw_answer(&mut pen, &layout, 20.0, 50.0);
            assert_eq!(end_y, 50.0);
        }
    }

    #[test]
    fn blocks_layout_and_draw_advance_exact_height() {
        let mut pen = test_pen();
        let md = "\
Intro paragraph.

## Subheading
- First bullet
- Second bullet

> Callout line 1
> Callout line 2

| Col A | Col B |
| :---: | --- |
| Val 1 | Val 2 |";
        let layout = layout_answer(&pen, md, 480.0);
        // Intro (24) + gap(8+8=16) + Subheading(24) + gap(4) + Bullet1(24) + gap(4) + Bullet2(24)
        // + gap(8) + Callout(2*24+16=64) + gap(8) + Table(2*(20+16)=72) = 272
        assert_eq!(layout.height, 272.0);
        let end_y = draw_answer(&mut pen, &layout, 16.0, 100.0);
        assert_eq!(end_y, 372.0);
    }

    #[test]
    fn table_widths_sum_to_room_and_fallback_on_malformed() {
        let mut pen = test_pen();
        // Normal wide table exceeding room -> proportional clamping, sum == room
        let wide_md = "| ID | VeryLongColumnHeaderName | AnotherVeryLongColumnWithLotsOfText |\n| --- | --- | --- |\n| 1 | short | some longer body text that wraps across lines |";
        for room in [480.0, 220.0, 80.0] {
            let layout = layout_answer(&pen, wide_md, room);
            let Some(AnswerBlock::Table(t)) = layout.blocks.first() else { panic!("expected table") };
            let sum: f32 = t.col_w.iter().sum();
            assert!((sum - room).abs() < 1e-3, "sum {sum} != room {room}");
            let end_y = draw_answer(&mut pen, &layout, 0.0, 0.0);
            assert!((end_y - layout.height).abs() < 1e-3);
        }

        // Ragged rows padded/truncated to header ncols
        let ragged_md = "| A | B |\n| - | - |\n| only_one |\n| 1 | 2 | 3 |";
        let ragged = layout_answer(&pen, ragged_md, 300.0);
        let Some(AnswerBlock::Table(t)) = ragged.blocks.first() else { panic!("expected table") };
        assert_eq!(t.cells.len(), 3);
        assert!(t.cells.iter().all(|r| r.len() == 2));

        // Malformed (< 2 columns) -> falls back to Paragraph lines
        let single_col = "| only one |\n| --- |\n| row |";
        let fallback = layout_answer(&pen, single_col, 300.0);
        assert_eq!(fallback.blocks.len(), 3);
        assert!(fallback.blocks.iter().all(|b| matches!(b, AnswerBlock::Paragraph { .. })));
    }

    #[test]
    fn header_only_table_omits_square_bottom_cover_fill() {
        let mut pen = test_pen();
        let md = "| Col A | Col B |\n| --- | --- |";
        let layout = layout_answer(&pen, md, 300.0);
        let Some(AnswerBlock::Table(t)) = layout.blocks.first() else { panic!("expected table") };
        assert_eq!(t.row_heights.len(), 1);
        draw_answer(&mut pen, &layout, 10.0, 20.0);
        let square_ground_fills = pen
            .items
            .iter()
            .filter(|it| matches!(it.kind, Kind::Fill { radius, color, .. } if radius == 0.0 && color == GROUND))
            .count();
        assert_eq!(square_ground_fills, 0);
    }

    #[test]
    fn table_cells_emit_matching_clips_within_column_bounds() {
        let mut pen = test_pen();
        let md = "| Col A | Col B |\n| --- | --- |\n| UnbreakableLongTokenValue1234567890 | Short |";
        let layout = layout_answer(&pen, md, 160.0);
        let Some(AnswerBlock::Table(t)) = layout.blocks.first() else { panic!("expected table") };
        let origin_x = 12.0;
        let origin_y = 24.0;
        draw_table(&mut pen, t, origin_x, origin_y);

        assert!(!t.cell_overflows[0][0] && !t.cell_overflows[0][1] && !t.cell_overflows[1][1]);
        assert!(t.cell_overflows[1][0], "unbreakable token should be marked overflowing");

        let mut push_rects = Vec::new();
        let mut depth = 0_i32;
        for item in &pen.items {
            match item.kind {
                Kind::PushClip { rect, radius } => {
                    assert_eq!(radius, 0.0);
                    depth += 1;
                    assert!(depth <= 2);
                    push_rects.push(rect);
                }
                Kind::PopClip => {
                    depth -= 1;
                    assert!(depth >= 0);
                }
                _ => {}
            }
        }
        assert_eq!(depth, 0);
        // 1 table-level clip + 1 column clip for the single overflowing cell (none for the 3 normal cells).
        assert_eq!(push_rects.len(), 2);
        let table_clip = push_rects[0];
        assert!(table_clip.x >= origin_x - 1e-4 && table_clip.right() <= origin_x + t.width + 1e-4);
        assert!(table_clip.y >= origin_y - 1e-4 && table_clip.bottom() <= origin_y + t.total_h + 1e-4);

        let cell_clip = push_rects[1];
        let row1_y = origin_y + t.row_heights[0];
        assert!(cell_clip.x >= origin_x && cell_clip.right() <= origin_x + t.col_w[0] + 1e-4);
        assert!(cell_clip.y >= row1_y && cell_clip.bottom() <= row1_y + t.row_heights[1] + 1e-4);

        // Normal wrappable table emits only the single table-level clip, zero per-cell clips.
        let mut pen_normal = test_pen();
        let normal_md = "| Col A | Col B |\n| --- | --- |\n| Short A | Short B |";
        let normal_layout = layout_answer(&pen_normal, normal_md, 240.0);
        let Some(AnswerBlock::Table(tn)) = normal_layout.blocks.first() else { panic!("expected table") };
        assert!(tn.cell_overflows.iter().flatten().all(|&o| !o));
        draw_table(&mut pen_normal, tn, origin_x, origin_y);
        let normal_clips = pen_normal.items.iter().filter(|it| matches!(it.kind, Kind::PushClip { .. })).count();
        assert_eq!(normal_clips, 1);
    }

    #[test]
    fn format_reply_time_handles_valid_short_non_t_and_multibyte_utf8() {
        // Valid ISO UTC timestamps
        assert_eq!(format_reply_time("2026-12-26T02:34:56Z"), "2026-12-26 02:34 UTC");
        assert_eq!(format_reply_time("2026-12-26T02:34"), "2026-12-26 02:34 UTC");

        // Too short or byte 10 is not 'T' -> returned unchanged
        for raw in ["", "2026-12-26T02:3", "2026-12-26 02:34:56Z", "invalid"] {
            assert_eq!(format_reply_time(raw), raw);
        }

        // Multi-byte UTF-8 where byte 10 is 'T' and byte 16 splits a character (panicked before fix)
        for raw in ["2026-12-26T中文中文", "中文字aT中文中文"] {
            assert!(raw.len() >= 16);
            assert_eq!(raw.as_bytes().get(10), Some(&b'T'));
            assert!(!raw.is_char_boundary(16));
            assert_eq!(format_reply_time(raw), raw);
        }

        // Multi-byte UTF-8 prefix where byte 10 is 'T' even on char boundaries -> returned unchanged
        let utf8_prefix = "中文字aT12:34";
        assert_eq!(utf8_prefix.len(), 16);
        assert_eq!(utf8_prefix.as_bytes().get(10), Some(&b'T'));
        assert_eq!(format_reply_time(utf8_prefix), utf8_prefix);

        // ASCII control chars or whitespace -> returned unchanged (not sliced or suffixed with " UTC")
        for raw in [
            "2026-12-26T\x1b[31m",
            "2026-12-26T02:34\n",
            "2026-12-26T02:34\x7f",
            "          T     ",
            " 2026-12-6T02:34",
            "2026-12-26T02:34 ",
        ] {
            assert!(raw.is_ascii() && raw.len() >= 16 && raw.as_bytes().get(10) == Some(&b'T'));
            assert_eq!(format_reply_time(raw), raw);
        }
        assert_eq!(format_reply_time(" 2026-12-26T02:34"), " 2026-12-26T02:34");
    }

    /// Wider text metric approximating bold DirectWrite faces (Barlow 600 / Yu Gothic UI 600),
    /// where EN/JA labels exceed `Flat`'s 0.5em ASCII estimate.
    struct WideMeasure;
    impl TextMeasure for WideMeasure {
        fn width(&self, text: &str, _: Face, size: f32, _: u16) -> f32 {
            text.chars().map(|c| if c >= '\u{2e80}' { size * 1.05 } else if c.is_ascii_digit() { size * 0.65 } else { size * 0.62 }).sum()
        }
    }

    fn rects_overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() - 1e-3 && b.x < a.right() - 1e-3 && a.y < b.bottom() - 1e-3 && b.y < a.bottom() - 1e-3
    }

    fn rect_inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x - 1e-3
            && inner.right() <= outer.right() + 1e-3
            && inner.y >= outer.y - 1e-3
            && inner.bottom() <= outer.bottom() + 1e-3
    }

    fn label_matches(drawn: &str, want: &str) -> bool {
        drawn == want || drawn.strip_suffix('…').is_some_and(|prefix| !prefix.is_empty() && want.starts_with(prefix))
    }

    fn text_bounds<'a>(item: &'a Item<Style>, measure: &dyn TextMeasure) -> Option<(&'a str, Rect)> {
        let Kind::Text { text, x, y, align, font, size, weight, .. } = &item.kind else {
            return None;
        };
        let w = measure.width(text, Style::face(*font), *size, *weight);
        let left = match align {
            Align::Left => *x,
            Align::Center => *x - w / 2.0,
            Align::Right => *x - w,
        };
        Some((text.as_str(), Rect::new(left, *y - *size * 0.5, w, *size)))
    }

    fn modal_clip_slice(items: &[Item<Style>]) -> (Rect, &[Item<Style>]) {
        let start = items.iter().position(|it| matches!(it.kind, Kind::PushClip { .. })).expect("missing scroll clip");
        let Kind::PushClip { rect, .. } = &items[start].kind else { unreachable!() };
        let rect = *rect;
        let mut depth = 0usize;
        for (offset, it) in items[start..].iter().enumerate() {
            match it.kind {
                Kind::PushClip { .. } => depth += 1,
                Kind::PopClip => {
                    depth -= 1;
                    if depth == 0 {
                        return (rect, &items[start + 1..start + offset]);
                    }
                }
                _ => {}
            }
        }
        panic!("unclosed scroll clip");
    }

    fn sample_reply(id: &str) -> AuthorReplyView {
        AuthorReplyView {
            id: id.into(),
            rev: 2,
            text: "收到，下版本已修复。".into(),
            replied_at_utc: "2026-12-26T02:15:00Z".into(),
            orig_text: Some("开局闪退".into()),
            unread: true,
            just_read: false,
        }
    }

    /// Validates a single reply card's header, badges, optional quote box, and plain-paragraph body.
    /// Returns `(min_y, max_bottom)` across the card's drawn elements.
    fn assert_reply_card_layout(
        ctx: &str,
        reply: &AuthorReplyView,
        card_items: &[Item<Style>],
        measure: &dyn TextMeasure,
        content_left: f32,
        content_right: f32,
    ) -> (f32, f32) {
        let line_w = content_right - content_left;
        let want_new = reply.unread || reply.just_read;
        let want_rev = reply.rev > 1;
        let want_orig = reply.orig_text.as_deref().is_some_and(|s| !s.trim().is_empty());

        let mut id_rects = Vec::new();
        let mut time_rects = Vec::new();
        let mut orig_label_rects = Vec::new();
        let mut orig_text_rects = Vec::new();
        let mut body_rects = Vec::new();
        let mut new_badges = Vec::new();
        let mut rev_badges = Vec::new();
        let mut orig_boxes = Vec::new();

        let mut i = 0;
        while i < card_items.len() {
            match &card_items[i].kind {
                Kind::Fill { rect, color, .. } if *color == GOLD_BADGE_BG => {
                    let text_r = card_items
                        .get(i + 1)
                        .and_then(|it| text_bounds(it, measure))
                        .unwrap_or_else(|| panic!("{ctx}: missing new badge text"))
                        .1;
                    assert!(rect_inside(text_r, *rect), "{ctx}: new badge text {text_r:?} outside {rect:?}");
                    new_badges.push(*rect);
                    i += 2;
                    continue;
                }
                Kind::Fill { rect, color, .. } if *color == REV_BADGE_BG => {
                    let text_r = card_items
                        .get(i + 1)
                        .and_then(|it| text_bounds(it, measure))
                        .unwrap_or_else(|| panic!("{ctx}: missing revised badge text"))
                        .1;
                    assert!(rect_inside(text_r, *rect), "{ctx}: revised badge text {text_r:?} outside {rect:?}");
                    rev_badges.push(*rect);
                    i += 2;
                    continue;
                }
                Kind::Fill { rect, color, .. } if *color == GROUND => {
                    orig_boxes.push(*rect);
                }
                Kind::Text { text, size, weight, color, .. } => {
                    assert!(!text.contains('\n') && !text.contains('\r'), "{ctx}: drawn text contains newline: {text:?}");
                    let r = text_bounds(&card_items[i], measure).unwrap().1;
                    if (*size, *weight, *color) == REPLY_ID_INK {
                        id_rects.push(r);
                    } else if (*size, *weight, *color) == REPLY_TIME_INK {
                        // the label over the quote is written as the time is
                        if text.as_str() == t("你的反馈").as_ref() { orig_label_rects.push(r) } else { time_rects.push(r) }
                    } else if (*size, *weight, *color) == ORIG_INK {
                        orig_text_rects.push(r);
                    } else if (*size - 15.0).abs() < 1e-3 && *color == INK {
                        body_rects.push(r);
                    }
                }
                _ => {}
            }
            i += 1;
        }

        assert_eq!(id_rects.len(), 1, "{ctx}: expected 1 id text, got {}", id_rects.len());
        assert_eq!(time_rects.len(), 1, "{ctx}: expected 1 time text, got {}", time_rects.len());
        assert_eq!(new_badges.len(), usize::from(want_new), "{ctx}: unexpected new badge count");
        assert_eq!(rev_badges.len(), usize::from(want_rev), "{ctx}: unexpected revised badge count");
        assert_eq!(orig_boxes.len(), usize::from(want_orig), "{ctx}: unexpected orig quote box count");
        assert!(!body_rects.is_empty(), "{ctx}: missing reply body text");

        let mut header_parts: Vec<(&str, Rect)> = Vec::with_capacity(4);
        header_parts.push(("id", id_rects[0]));
        if let Some(&r) = new_badges.first() {
            header_parts.push(("new", r));
        }
        if let Some(&r) = rev_badges.first() {
            header_parts.push(("revised", r));
        }
        header_parts.push(("time", time_rects[0]));

        let body_min_y = body_rects.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
        let body_max_bottom = body_rects.iter().map(Rect::bottom).fold(f32::NEG_INFINITY, f32::max);
        let next_top = orig_boxes.first().map_or(body_min_y, |b| b.y);

        for &(name, r) in &header_parts {
            assert!(
                r.x >= content_left - 1e-3 && r.right() <= content_right + 1e-3,
                "{ctx}: header {name} {r:?} outside [{content_left}, {content_right}]"
            );
            assert!(
                r.bottom() <= next_top + 1e-3,
                "{ctx}: header {name} {r:?} runs into content below (top={next_top})"
            );
        }
        for a_idx in 0..header_parts.len() {
            for b_idx in (a_idx + 1)..header_parts.len() {
                let (na, a) = header_parts[a_idx];
                let (nb, b) = header_parts[b_idx];
                assert!(!rects_overlap(a, b), "{ctx}: {na} {a:?} overlaps {nb} {b:?}");
            }
        }

        if let Some(&orig_box) = orig_boxes.first() {
            assert!(
                (orig_box.x - content_left).abs() < 1e-3 && (orig_box.w - line_w).abs() < 1e-3,
                "{ctx}: quote box {orig_box:?} width mismatch (expected x={content_left}, w={line_w})"
            );
            assert_eq!(orig_label_rects.len(), 1, "{ctx}: expected 1 quote label");
            assert!(rect_inside(orig_label_rects[0], orig_box), "{ctx}: quote label {:?} outside {orig_box:?}", orig_label_rects[0]);
            assert!(!orig_text_rects.is_empty(), "{ctx}: missing quote text lines");
            for r in &orig_text_rects {
                assert!(rect_inside(*r, orig_box), "{ctx}: quote line {r:?} outside {orig_box:?}");
                assert!(
                    r.y >= orig_label_rects[0].bottom() - 1e-3,
                    "{ctx}: quote line {r:?} overlaps quote label {:?}",
                    orig_label_rects[0]
                );
            }
            assert!(
                orig_box.bottom() <= body_min_y + 1e-3,
                "{ctx}: quote box {orig_box:?} overlaps body (min_y={body_min_y})"
            );
        } else {
            assert!(orig_label_rects.is_empty() && orig_text_rects.is_empty(), "{ctx}: unexpected quote text without quote box");
        }

        for r in &body_rects {
            assert!(
                r.x >= content_left - 1e-3 && r.right() <= content_right + 1e-3,
                "{ctx}: body line {r:?} outside [{content_left}, {content_right}]"
            );
        }

        let min_y = header_parts.iter().map(|(_, r)| r.y).fold(f32::INFINITY, f32::min);
        let max_bottom = header_parts
            .iter()
            .map(|(_, r)| r.bottom())
            .chain(orig_boxes.iter().map(Rect::bottom))
            .chain(std::iter::once(body_max_bottom))
            .fold(f32::NEG_INFINITY, f32::max);
        (min_y, max_bottom)
    }

    #[test]
    fn help_top_row_wraps_without_overlap_at_narrow_pane_widths() {
        let reply = sample_reply("F20261226-0123abcd");
        let idle = FeedbackStatus::Idle;
        let measures: [(&dyn TextMeasure, &str); 2] = [(&Flat, "Flat"), (&WideMeasure, "WideMeasure")];
        let unread_dot_color = Color::hex(0xf4be37, 1.0);

        // 640px landscape (pane width 368px, and 358px with scrollbar) plus 320px portrait (pane width 268px).
        let narrow_cases = [(640.0, 500.0, false), (640.0, 500.0, true), (320.0, 500.0, false), (320.0, 500.0, true)];

        for (measure, mname) in measures {
            for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
                for &(w, h, with_bar) in &narrow_cases {
                    for open in [true, false] {
                        for unread in [1usize, 0usize] {
                            for has_replies in [true, false] {
                                for share_asked in [true, false] {
                                    let ctx = format!(
                                        "{mname} {lang:?} {w} bar={with_bar} open={open} unread={unread} replies={has_replies} share={share_asked}"
                                    );
                                    let v = View {
                                        size: (w, h),
                                        scale: 1.0,
                                        tab: Tab::Help,
                                        replies_unread: unread,
                                        prefs: Prefs { lang, share_asked, ..Prefs::default() },
                                        ..Default::default()
                                    };
                                    let replies_slice = if has_replies { std::slice::from_ref(&reply) } else { &[] };
                                    let d = Lists {
                                        feedback: Some(FeedbackView { open, draft: "", remaining: 3, status: &idle }),
                                        replies: replies_slice,
                                        ..Lists::default()
                                    };
                                    let mut pen = Pen::new(&v, measure);
                                    if with_bar {
                                        pen.pane.1 -= BAR;
                                    }
                                    let (pane_left, pane_right) = pen.pane;
                                    if (w - 640.0).abs() < 1e-3 && !with_bar {
                                        assert!(((pane_right - pane_left) - 368.0).abs() < 1e-3);
                                    }
                                    page(&mut pen, &d, &v, NAV);

                                    let hit_rect = |want: Hit| -> Rect {
                                        pen.hits
                                            .iter()
                                            .find(|(_, hit)| *hit == want)
                                            .map(|(r, _)| *r)
                                            .unwrap_or_else(|| panic!("{ctx}: missing {want:?}"))
                                    };
                                    let switch_track = pen
                                        .items
                                        .iter()
                                        .find_map(|it| match it.kind {
                                            Kind::Fill { rect, color, .. } if color == SEG_TRACK => Some(rect),
                                            _ => None,
                                        })
                                        .expect("missing segmented switch track");
                                    let help_tab = hit_rect(Hit::HelpTab(HelpTab::Help));
                                    let sponsor_tab = hit_rect(Hit::HelpTab(HelpTab::Sponsor));
                                    let below = hit_rect(if open { Hit::FeedbackInput } else { Hit::HelpCat(0) });

                                    // Switch tab labels stay inside their own Hit boxes.
                                    for (label_key, tab_rect) in [("帮助", help_tab), ("赞赏", sponsor_tab)] {
                                        let want = t(label_key);
                                        let tab_text = pen
                                            .items
                                            .iter()
                                            .filter_map(|it| match &it.kind {
                                                Kind::Text { size, .. } if *size == TEXT => text_bounds(it, measure),
                                                _ => None,
                                            })
                                            .find(|(txt, _)| *txt == want.as_ref())
                                            .map(|(_, r)| r)
                                            .unwrap_or_else(|| panic!("{ctx}: missing switch label {label_key}"));
                                        assert!(rect_inside(tab_text, tab_rect), "{ctx}: switch label {tab_text:?} outside {tab_rect:?}");
                                    }

                                    let fb_btn = if share_asked {
                                        hit_rect(Hit::Feedback)
                                    } else {
                                        assert!(!pen.hits.iter().any(|(_, hit)| *hit == Hit::Feedback), "{ctx}: disabled feedback should have no Hit");
                                        pen.tips
                                            .iter()
                                            .find(|(_, key)| *key == "help_feedback_consent")
                                            .map(|(r, _)| *r)
                                            .unwrap_or_else(|| panic!("{ctx}: missing help_feedback_consent tip"))
                                    };
                                    let entry_want = t(if open { "收起反馈" } else { "反馈 ›" });
                                    let (fb_text_rect, fb_text_color) = pen
                                        .items
                                        .iter()
                                        .find_map(|it| match &it.kind {
                                            Kind::Text { text, size, weight, color, .. }
                                                if (*size - 15.0).abs() < 1e-3 && *weight == 600 && label_matches(text, entry_want.as_ref()) =>
                                            {
                                                Some((text_bounds(it, measure).unwrap().1, *color))
                                            }
                                            _ => None,
                                        })
                                        .unwrap_or_else(|| panic!("{ctx}: missing feedback button label"));
                                    assert!(rect_inside(fb_text_rect, fb_btn), "{ctx}: feedback text {fb_text_rect:?} outside {fb_btn:?}");
                                    if !share_asked {
                                        assert_eq!(fb_text_color, DEAD, "{ctx}: disabled feedback text should use DEAD color");
                                    }

                                    let yellow_dots: Vec<Rect> = pen
                                        .items
                                        .iter()
                                        .filter_map(|it| match it.kind {
                                            Kind::Fill { rect, color, .. } if color == unread_dot_color => Some(rect),
                                            _ => None,
                                        })
                                        .collect();

                                    // Switch and feedback button stay inside the pane width, don't overlap each other or content below.
                                    for (name, r) in [("switch", switch_track), ("feedback", fb_btn)] {
                                        assert!(
                                            r.x >= pane_left - 1e-3 && r.right() <= pane_right + 1e-3,
                                            "{ctx}: {name} {r:?} outside [{pane_left}, {pane_right}]"
                                        );
                                    }
                                    for (na, a, nb, b) in [
                                        ("switch", switch_track, "feedback", fb_btn),
                                        ("help_tab", help_tab, "feedback", fb_btn),
                                        ("sponsor_tab", sponsor_tab, "feedback", fb_btn),
                                    ] {
                                        assert!(!rects_overlap(a, b), "{ctx}: {na} {a:?} overlaps {nb} {b:?}");
                                    }
                                    assert!(fb_btn.bottom() <= below.y + 1e-3, "{ctx}: feedback {fb_btn:?} overlaps content below {below:?}");

                                    if has_replies {
                                        let rep_btn = hit_rect(Hit::FeedbackReplies);
                                        let rep_want = t("作者回信 ›");
                                        let rep_text_rect = pen
                                            .items
                                            .iter()
                                            .find_map(|it| match &it.kind {
                                                Kind::Text { text, size, weight, .. }
                                                    if (*size - 15.0).abs() < 1e-3 && *weight == 600 && label_matches(text, rep_want.as_ref()) =>
                                                {
                                                    Some(text_bounds(it, measure).unwrap().1)
                                                }
                                                _ => None,
                                            })
                                            .unwrap_or_else(|| panic!("{ctx}: missing replies button label"));
                                        assert!(rect_inside(rep_text_rect, rep_btn), "{ctx}: replies text {rep_text_rect:?} outside {rep_btn:?}");

                                        if unread > 0 {
                                            assert_eq!(yellow_dots.len(), 1, "{ctx}: expected 1 unread dot");
                                            let dot = yellow_dots[0];
                                            assert!(rect_inside(dot, rep_btn), "{ctx}: unread dot {dot:?} outside {rep_btn:?}");
                                            assert!(!rects_overlap(dot, rep_text_rect), "{ctx}: unread dot {dot:?} overlaps text {rep_text_rect:?}");
                                            assert!(dot.right() <= rep_text_rect.x + 1e-3, "{ctx}: unread dot {dot:?} runs into text {rep_text_rect:?}");
                                        } else {
                                            assert!(yellow_dots.is_empty(), "{ctx}: unexpected unread dot when replies_unread == 0");
                                        }

                                        assert!(
                                            rep_btn.x >= pane_left - 1e-3 && rep_btn.right() <= pane_right + 1e-3,
                                            "{ctx}: replies {rep_btn:?} outside [{pane_left}, {pane_right}]"
                                        );
                                        for (na, a, nb, b) in [
                                            ("switch", switch_track, "replies", rep_btn),
                                            ("help_tab", help_tab, "replies", rep_btn),
                                            ("sponsor_tab", sponsor_tab, "replies", rep_btn),
                                            ("replies", rep_btn, "feedback", fb_btn),
                                        ] {
                                            assert!(!rects_overlap(a, b), "{ctx}: {na} {a:?} overlaps {nb} {b:?}");
                                        }
                                        assert!(rep_btn.bottom() <= below.y + 1e-3, "{ctx}: replies {rep_btn:?} overlaps content below {below:?}");
                                    } else {
                                        assert!(
                                            !pen.hits.iter().any(|(_, hit)| *hit == Hit::FeedbackReplies),
                                            "{ctx}: replies button should be absent when replies is empty"
                                        );
                                        assert!(yellow_dots.is_empty(), "{ctx}: unread dot should be absent when replies is empty");
                                    }
                                }
                            }
                        }
                    }
                }

                // Wide window (1060px default) preserves single-row top bar.
                let wide_v = View {
                    size: (1060.0, PAGE_H),
                    scale: 1.0,
                    tab: Tab::Help,
                    replies_unread: 1,
                    prefs: Prefs { lang, share_asked: true, ..Prefs::default() },
                    ..Default::default()
                };
                let d = Lists {
                    feedback: Some(FeedbackView { open: true, draft: "", remaining: 3, status: &idle }),
                    replies: std::slice::from_ref(&reply),
                    ..Lists::default()
                };
                let mut pen = Pen::new(&wide_v, measure);
                page(&mut pen, &d, &wide_v, NAV);
                let switch_track = pen
                    .items
                    .iter()
                    .find_map(|it| match it.kind {
                        Kind::Fill { rect, color, .. } if color == SEG_TRACK => Some(rect),
                        _ => None,
                    })
                    .unwrap();
                let rep_btn = pen.hits.iter().find(|(_, h)| *h == Hit::FeedbackReplies).unwrap().0;
                let fb_btn = pen.hits.iter().find(|(_, h)| *h == Hit::Feedback).unwrap().0;
                let dot = pen
                    .items
                    .iter()
                    .find_map(|it| match it.kind {
                        Kind::Fill { rect, color, .. } if color == unread_dot_color => Some(rect),
                        _ => None,
                    })
                    .expect("missing unread dot in wide window");
                let rep_want = t("作者回信 ›");
                let rep_text_rect = pen
                    .items
                    .iter()
                    .find_map(|it| match &it.kind {
                        Kind::Text { text, size, weight, .. } if (*size - 15.0).abs() < 1e-3 && *weight == 600 && label_matches(text, rep_want.as_ref()) => {
                            Some(text_bounds(it, measure).unwrap().1)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(rect_inside(dot, rep_btn) && !rects_overlap(dot, rep_text_rect));
                assert!(rect_inside(rep_text_rect, rep_btn));
                assert!(
                    rep_btn.y < switch_track.bottom()
                        && fb_btn.y < switch_track.bottom()
                        && switch_track.right() <= rep_btn.x
                        && rep_btn.right() <= fb_btn.x,
                    "{mname} {lang:?}: wide window should keep single-row top bar: switch={switch_track:?} rep={rep_btn:?} fb={fb_btn:?}"
                );
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn replies_modal_header_wraps_without_overlap_in_narrow_windows() {
        let single = [sample_reply("F20261226-0123abcd")];
        let no_badge = [AuthorReplyView { unread: false, just_read: false, rev: 1, ..sample_reply("F20261226-nobadge1") }];
        let no_badge_long_id = [AuthorReplyView {
            unread: false,
            just_read: false,
            rev: 1,
            ..sample_reply("F20261226-nobadge-very-long-feedback-identifier-9999")
        }];
        let only_new = [AuthorReplyView { unread: true, just_read: false, rev: 1, ..sample_reply("F20261226-onlynew1") }];
        let only_rev = [AuthorReplyView { unread: false, just_read: false, rev: 2, ..sample_reply("F20261226-onlyrev2") }];
        let many = [
            sample_reply("F20261226-0123abcd"),
            AuthorReplyView {
                unread: false,
                just_read: true,
                rev: 1,
                text: "第二条回信正文，只有新徽章。".into(),
                orig_text: Some("第二条反馈原文".into()),
                ..sample_reply("F20261226-second02")
            },
            AuthorReplyView {
                unread: false,
                just_read: false,
                rev: 3,
                text: "第三条回信正文，只有已修订徽章。".into(),
                orig_text: Some("第三条反馈原文".into()),
                ..sample_reply("F20261226-third003")
            },
            AuthorReplyView {
                unread: false,
                just_read: false,
                rev: 1,
                text: "第四条回信正文，无徽章且无原反馈引用。".into(),
                orig_text: None,
                ..sample_reply("F20261226-fourth04-very-long-feedback-identifier-8888")
            },
        ];
        let long_id = [sample_reply("F20261226-0123abcd-very-long-feedback-identifier-9999")];
        let measures: [(&dyn TextMeasure, &str); 2] = [(&Flat, "Flat"), (&WideMeasure, "WideMeasure")];

        for (measure, mname) in measures {
            for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
                for (label, replies, w, h) in [
                    ("single-320", &single[..], 320.0_f32, 560.0_f32),
                    ("single-480", &single[..], 480.0_f32, 560.0_f32),
                    ("no-badge-320", &no_badge[..], 320.0_f32, 560.0_f32),
                    ("no-badge-longid-320", &no_badge_long_id[..], 320.0_f32, 560.0_f32),
                    ("only-new-320", &only_new[..], 320.0_f32, 560.0_f32),
                    ("only-rev-320", &only_rev[..], 320.0_f32, 560.0_f32),
                    ("scroll-320", &many[..], 320.0_f32, 360.0_f32),
                    ("scroll-480", &many[..], 480.0_f32, 360.0_f32),
                    ("longid-320", &long_id[..], 320.0_f32, 560.0_f32),
                ] {
                    let ctx = format!("{mname} {lang:?} {label}");
                    let v = View {
                        size: (w, h),
                        scale: 1.0,
                        replies_open: true,
                        prefs: Prefs { lang, ..Prefs::default() },
                        ..Default::default()
                    };
                    let d = Lists { replies, ..Lists::default() };
                    let mut pen = Pen::new(&v, measure);
                    replies_window(&mut pen, &d, &v);

                    let card = pen
                        .items
                        .iter()
                        .find_map(|it| match it.kind {
                            Kind::Fill { rect, radius, color } if color == WHITE && (radius - 12.0).abs() < 1e-3 => Some(rect),
                            _ => None,
                        })
                        .expect("missing modal card");
                    assert!(card.x >= -1e-3 && card.right() <= w + 1e-3, "{ctx}: card {card:?} outside [0, {w}]");

                    let (clip, inside_clip) = modal_clip_slice(&pen.items);
                    let content_left = card.x + REPLY_MODAL_PAD;
                    let content_right = if pen.log.is_some() {
                        card.right() - REPLY_MODAL_PAD - BAR - 6.0
                    } else {
                        card.right() - REPLY_MODAL_PAD
                    };

                    let hairlines: Vec<Rect> = inside_clip
                        .iter()
                        .filter_map(|it| match it.kind {
                            Kind::Fill { rect, radius, color } if color == LINE && radius == 0.0 => Some(rect),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(hairlines.len(), replies.len().saturating_sub(1), "{ctx}: unexpected hairline count");

                    let card_slices: Vec<&[Item<Style>]> = inside_clip
                        .split(|it| matches!(it.kind, Kind::Fill { radius, color, .. } if color == LINE && radius == 0.0))
                        .collect();
                    assert_eq!(card_slices.len(), replies.len(), "{ctx}: unexpected card slice count");

                    let mut prev_bottom: Option<f32> = None;
                    let mut last_bottom = clip.y;
                    for (idx, (reply, slice)) in replies.iter().zip(card_slices).enumerate() {
                        let card_ctx = format!("{ctx} card#{idx}");
                        let (min_y, max_bottom) = assert_reply_card_layout(&card_ctx, reply, slice, measure, content_left, content_right);
                        if idx > 0 {
                            let sep = hairlines[idx - 1];
                            assert!(
                                (sep.x - content_left).abs() < 1e-3 && (sep.w - (content_right - content_left)).abs() < 1e-3,
                                "{card_ctx}: hairline {sep:?} outside [{content_left}, {content_right}]"
                            );
                            assert!(
                                prev_bottom.unwrap() <= sep.y + 1e-3,
                                "{card_ctx}: previous card bottom {} overlaps hairline {sep:?}",
                                prev_bottom.unwrap()
                            );
                            assert!(sep.bottom() <= min_y + 1e-3, "{card_ctx}: hairline {sep:?} overlaps card top {min_y}");
                        }
                        prev_bottom = Some(max_bottom);
                        last_bottom = max_bottom;
                    }

                    if replies.len() == 1 {
                        assert!(pen.log.is_none(), "{ctx}: single reply should fit without scroll");
                        assert!(last_bottom <= clip.bottom() + 1e-3, "{ctx}: card bottom {last_bottom} clipped past {clip:?}");
                    } else {
                        assert!(pen.log.is_some(), "{ctx}: multi-reply narrow view should enable scroll");
                    }
                }

                // Wide modal (1060px) preserves single-row header layout.
                let wide_v = View {
                    size: (1060.0, PAGE_H),
                    scale: 1.0,
                    replies_open: true,
                    prefs: Prefs { lang, ..Prefs::default() },
                    ..Default::default()
                };
                let d = Lists { replies: &single, ..Lists::default() };
                let mut pen = Pen::new(&wide_v, measure);
                replies_window(&mut pen, &d, &wide_v);
                let new_badge = pen
                    .items
                    .iter()
                    .find_map(|it| match it.kind {
                        Kind::Fill { rect, color, .. } if color == GOLD_BADGE_BG => Some(rect),
                        _ => None,
                    })
                    .unwrap();
                let rev_badge = pen
                    .items
                    .iter()
                    .find_map(|it| match it.kind {
                        Kind::Fill { rect, color, .. } if color == REV_BADGE_BG => Some(rect),
                        _ => None,
                    })
                    .unwrap();
                let time_rect = pen
                    .items
                    .iter()
                    .filter_map(|it| text_bounds(it, measure))
                    .find(|(txt, _)| *txt == "2026-12-26 02:15 UTC")
                    .unwrap()
                    .1;
                assert!(
                    time_rect.y < new_badge.bottom() && rev_badge.right() <= time_rect.x,
                    "{mname} {lang:?}: wide modal should keep single-row header: rev={rev_badge:?} time={time_rect:?}"
                );
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn reply_header_double_badges_wrap_to_separate_rows_when_very_narrow() {
        let reply = sample_reply("F20261226-0123abcd");
        let measures: [(&dyn TextMeasure, &str); 2] = [(&Flat, "Flat"), (&WideMeasure, "WideMeasure")];

        for (measure, mname) in measures {
            for lang in [Lang::Zh, Lang::Tw, Lang::En, Lang::Ja] {
                for room in [60.0_f32, 40.0_f32] {
                    let ctx = format!("{mname} {lang:?} room={room}");
                    let v = View { size: (320.0, 480.0), scale: 1.0, prefs: Prefs { lang, ..Prefs::default() }, ..Default::default() };
                    let mut pen = Pen::new(&v, measure);
                    let (laid, _) = layout_replies(&pen, std::slice::from_ref(&reply), room);
                    let item = &laid[0];
                    let b0 = item.header.badges[0].as_ref().expect("missing first badge");
                    let b1 = item.header.badges[1].as_ref().expect("missing second badge");
                    assert!(b1.dy > b0.dy, "{ctx}: expected second badge to wrap below first (b0.dy={}, b1.dy={})", b0.dy, b1.dy);
                    assert_eq!(b1.dx, 0.0, "{ctx}: wrapped badge should reset to x=0");

                    let (x0, y0) = (24.0_f32, 40.0_f32);
                    draw_reply_header(&mut pen, item, x0, y0, room);

                    let id_rect = pen
                        .items
                        .iter()
                        .find_map(|it| match &it.kind {
                            Kind::Text { size, weight, color, .. } if (*size, *weight, *color) == REPLY_ID_INK => {
                                Some(text_bounds(it, measure).unwrap().1)
                            }
                            _ => None,
                        })
                        .expect("missing id text");
                    let time_rect = pen
                        .items
                        .iter()
                        .find_map(|it| match &it.kind {
                            Kind::Text { size, weight, color, .. } if (*size, *weight, *color) == REPLY_TIME_INK => {
                                Some(text_bounds(it, measure).unwrap().1)
                            }
                            _ => None,
                        })
                        .expect("missing time text");

                    let new_idx = pen
                        .items
                        .iter()
                        .position(|it| matches!(it.kind, Kind::Fill { color, .. } if color == GOLD_BADGE_BG))
                        .expect("missing new badge");
                    let Kind::Fill { rect: new_badge, .. } = &pen.items[new_idx].kind else { unreachable!() };
                    let new_badge = *new_badge;
                    let (_, new_text) = text_bounds(&pen.items[new_idx + 1], measure).expect("missing new badge text");

                    let rev_idx = pen
                        .items
                        .iter()
                        .position(|it| matches!(it.kind, Kind::Fill { color, .. } if color == REV_BADGE_BG))
                        .expect("missing revised badge");
                    let Kind::Fill { rect: rev_badge, .. } = &pen.items[rev_idx].kind else { unreachable!() };
                    let rev_badge = *rev_badge;
                    let (rev_label, rev_text) = text_bounds(&pen.items[rev_idx + 1], measure).expect("missing revised badge text");

                    assert!(rect_inside(new_text, new_badge), "{ctx}: new badge text {new_text:?} outside {new_badge:?}");
                    assert!(rect_inside(rev_text, rev_badge), "{ctx}: revised badge text {rev_text:?} outside {rev_badge:?}");
                    if (room - 40.0).abs() < 1e-3 {
                        assert!(rev_label.ends_with('…'), "{ctx}: expected clamped revised badge label to ellipsize, got {rev_label:?}");
                    }
                    assert!(rev_badge.y >= new_badge.bottom() - 1e-3, "{ctx}: wrapped badge {rev_badge:?} overlaps first {new_badge:?}");

                    let parts = [("id", id_rect), ("new", new_badge), ("revised", rev_badge), ("time", time_rect)];
                    for (name, r) in parts {
                        assert!(r.x >= x0 - 1e-3 && r.right() <= x0 + room + 1e-3, "{ctx}: {name} {r:?} outside [{x0}, {}]", x0 + room);
                        assert!(r.bottom() <= y0 + item.header.height + 1e-3, "{ctx}: {name} {r:?} exceeds header height");
                    }
                    for i in 0..parts.len() {
                        for j in (i + 1)..parts.len() {
                            assert!(!rects_overlap(parts[i].1, parts[j].1), "{ctx}: {} overlaps {}", parts[i].0, parts[j].0);
                        }
                    }
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn replies_modal_multiline_orig_text_stays_inside_quote_box_and_total_height() {
        let replies = [
            AuthorReplyView {
                id: "F20261226-multi001".into(),
                rev: 2,
                text: "收到，第一条多行引用回复正文。\n\n第二段正文确认没有被引用盒遮挡。".into(),
                replied_at_utc: "2026-12-26T02:15:00Z".into(),
                orig_text: Some(
                    "第一行反馈内容\n\n第三行是一段很长的反馈说明文字，用来确保无论是三百二十像素四百八十像素还是默认宽窗六百像素弹窗，在自动折行后依然完整落在灰色引用盒子里面。\r\n第四行用CRLF换行\r第五行用CR换行"
                        .into(),
                ),
                unread: true,
                just_read: false,
            },
            AuthorReplyView {
                id: "F20261226-multi002".into(),
                rev: 1,
                text: "第二条回复的最终一行正文。".into(),
                replied_at_utc: "2026-12-26T03:45:00Z".into(),
                orig_text: Some("次条首行\n\n次条末行较长文本用于验证多条卡片累加高度与最后一行正文不被裁剪。".into()),
                unread: false,
                just_read: false,
            },
        ];
        let measures: [(&dyn TextMeasure, &str); 2] = [(&Flat, "Flat"), (&WideMeasure, "WideMeasure")];

        for (measure, mname) in measures {
            for w in [320.0_f32, 480.0_f32, 1060.0_f32] {
                for (h, expect_scroll) in [(2000.0_f32, false), (360.0_f32, true)] {
                    let ctx = format!("{mname} w={w} h={h}");
                    let v = View {
                        size: (w, h),
                        scale: 1.0,
                        replies_open: true,
                        prefs: Prefs { lang: Lang::Zh, ..Prefs::default() },
                        ..Default::default()
                    };
                    let d = Lists { replies: &replies, ..Lists::default() };
                    let mut pen = Pen::new(&v, measure);
                    replies_window(&mut pen, &d, &v);

                    assert_eq!(pen.log.is_some(), expect_scroll, "{ctx}: unexpected scrollbar state");
                    let card = pen
                        .items
                        .iter()
                        .find_map(|it| match it.kind {
                            Kind::Fill { rect, radius, color } if color == WHITE && (radius - 12.0).abs() < 1e-3 => Some(rect),
                            _ => None,
                        })
                        .expect("missing modal card");
                    let (clip, inside_clip) = modal_clip_slice(&pen.items);
                    let content_left = card.x + REPLY_MODAL_PAD;
                    let content_right = if pen.log.is_some() {
                        card.right() - REPLY_MODAL_PAD - BAR - 6.0
                    } else {
                        card.right() - REPLY_MODAL_PAD
                    };
                    let line_w = content_right - content_left;

                    let (laid, expected_content) = layout_replies(&pen, &replies, line_w);
                    let orig0 = &laid[0].orig.as_ref().expect("missing first orig layout").0;
                    let orig1 = &laid[1].orig.as_ref().expect("missing second orig layout").0;
                    assert!(orig0.len() > 5, "{ctx}: expected wrapped multi-line orig0, got {}", orig0.len());
                    assert!(orig0.iter().any(String::is_empty), "{ctx}: expected blank line preserved in orig0");
                    assert!(orig1.len() >= 3 && orig1.iter().any(String::is_empty), "{ctx}: expected blank line preserved in orig1");
                    assert!(
                        orig0.iter().chain(orig1.iter()).all(|l| !l.contains('\n') && !l.contains('\r')),
                        "{ctx}: laid orig lines must not contain raw newlines"
                    );

                    let hairlines: Vec<Rect> = inside_clip
                        .iter()
                        .filter_map(|it| match it.kind {
                            Kind::Fill { rect, radius, color } if color == LINE && radius == 0.0 => Some(rect),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(hairlines.len(), 1, "{ctx}: expected 1 hairline between 2 cards");

                    let card_slices: Vec<&[Item<Style>]> = inside_clip
                        .split(|it| matches!(it.kind, Kind::Fill { radius, color, .. } if color == LINE && radius == 0.0))
                        .collect();
                    assert_eq!(card_slices.len(), 2, "{ctx}: expected 2 card slices");

                    let mut prev_bottom: Option<f32> = None;
                    for (idx, ((reply, laid_reply), &slice)) in replies.iter().zip(&laid).zip(&card_slices).enumerate() {
                        let card_ctx = format!("{ctx} card#{idx}");
                        let (min_y, max_bottom) = assert_reply_card_layout(&card_ctx, reply, slice, measure, content_left, content_right);
                        if idx > 0 {
                            let sep = hairlines[idx - 1];
                            assert!(prev_bottom.unwrap() <= sep.y + 1e-3 && sep.bottom() <= min_y + 1e-3, "{card_ctx}: hairline overlap");
                        }
                        prev_bottom = Some(max_bottom);

                        let orig_box = slice
                            .iter()
                            .find_map(|it| match it.kind {
                                Kind::Fill { rect, color, .. } if color == GROUND => Some(rect),
                                _ => None,
                            })
                            .expect("missing quote box");
                        let orig_lines_drawn: Vec<(&str, f32, Rect)> = slice
                            .iter()
                            .filter_map(|it| match &it.kind {
                                Kind::Text { text, y, size, weight, color, .. }
                                    if (*size, *weight, *color) == ORIG_INK =>
                                {
                                    let line_top = *y + 0.3806 * *size - base(ORIG_LINE_H, *size);
                                    Some((text.as_str(), line_top, text_bounds(it, measure).unwrap().1))
                                }
                                _ => None,
                            })
                            .collect();
                        let expected_non_empty = laid_reply.orig.as_ref().unwrap().0.iter().filter(|l| !l.is_empty()).count();
                        assert_eq!(orig_lines_drawn.len(), expected_non_empty, "{card_ctx}: drawn quote line count mismatch");
                        for &(txt, line_top, r) in &orig_lines_drawn {
                            assert!(!txt.contains('\n') && !txt.contains('\r'), "{card_ctx}: newline in drawn quote line {txt:?}");
                            assert!(
                                line_top >= orig_box.y + ORIG_BODY_TOP - 1e-3
                                    && line_top + ORIG_LINE_H <= orig_box.bottom() - ORIG_PAD_BOTTOM + 1e-3,
                                "{card_ctx}: quote line box [{line_top}, {}] exceeds quote box {orig_box:?}",
                                line_top + ORIG_LINE_H
                            );
                            assert!(
                                r.x >= orig_box.x + 12.0 - 1e-3 && r.right() <= orig_box.right() - 12.0 + 1e-3,
                                "{card_ctx}: quote line {r:?} exceeds horizontal padding of {orig_box:?}"
                            );
                        }
                        // Line 0 -> blank line -> line 2: vertical step must be 2 * ORIG_LINE_H.
                        assert!(
                            ((orig_lines_drawn[1].1 - orig_lines_drawn[0].1) - 2.0 * ORIG_LINE_H).abs() < 1e-3,
                            "{card_ctx}: blank line vertical gap lost: {} -> {}",
                            orig_lines_drawn[0].1,
                            orig_lines_drawn[1].1
                        );
                    }

                    // Last card's final body line box bottom matches `clip.y + expected_content` to the pixel.
                    let last_body_bottom = card_slices[1]
                        .iter()
                        .filter_map(|it| match &it.kind {
                            Kind::Text { y, size, color, .. } if (*size - 15.0).abs() < 1e-3 && *color == INK => {
                                Some(*y + 0.3806 * *size - base(LINE_H, *size) + LINE_H)
                            }
                            _ => None,
                        })
                        .fold(f32::NEG_INFINITY, f32::max);
                    assert!(
                        ((last_body_bottom - clip.y) - expected_content).abs() < 1e-3,
                        "{ctx}: accumulated card height {} != expected_content {expected_content}",
                        last_body_bottom - clip.y
                    );
                    if let Some(bar) = pen.log {
                        assert!((bar.content - expected_content).abs() < 1e-3, "{ctx}: bar.content {} != {expected_content}", bar.content);
                    } else {
                        assert!((clip.h - expected_content).abs() < 1e-3, "{ctx}: clip.h {} != {expected_content}", clip.h);
                        assert!(last_body_bottom <= clip.bottom() + 1e-3, "{ctx}: final body line {last_body_bottom} clipped past {}", clip.bottom());
                    }
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn replies_modal_scrollbar_threshold_matches_bar_width() {
        let chrome = REPLY_CHROME;
        let measures: [(&dyn TextMeasure, &str); 2] = [(&Flat, "Flat"), (&WideMeasure, "WideMeasure")];

        for (measure, mname) in measures {
            for w in [320.0_f32, 480.0_f32, 620.0_f32] {
                let card_w = REPLY_MODAL_W.min((w - 16.0).max(320.0));
                let inner = card_w - 2.0 * REPLY_MODAL_PAD;
                let narrow = (inner - BAR - 6.0).max(16.0);

                let probe_v = View { size: (w, 600.0), scale: 1.0, prefs: Prefs { lang: Lang::Zh, ..Prefs::default() }, ..Default::default() };
                let probe = Pen::new(&probe_v, measure);
                // Pick an id whose width sits strictly between `narrow` and `inner`, so `id_fits` flips across the threshold.
                let mut boundary_id = String::from("F-");
                while probe.wide(&boundary_id, REPLY_ID_INK) <= narrow + 2.0 {
                    boundary_id.push('a');
                }
                assert!(
                    probe.wide(&boundary_id, REPLY_ID_INK) < inner - 1.0,
                    "{mname} w={w}: boundary id width {} not inside ({narrow}, {inner})",
                    probe.wide(&boundary_id, REPLY_ID_INK)
                );

                let reply = AuthorReplyView {
                    id: boundary_id,
                    rev: 2,
                    text: "普通回复段落。\n\n> 引用块底色宽度直接反映 body 的排版宽度。".into(),
                    replied_at_utc: "2026-12-26T02:15:00Z".into(),
                    orig_text: Some("用户反馈原文，用于核对引用盒宽度。".into()),
                    unread: true,
                    just_read: false,
                };
                let (_, content_inner) = layout_replies(&probe, std::slice::from_ref(&reply), inner);

                for (delta, expect_bar) in [(0.0_f32, false), (0.25_f32, false), (0.4375_f32, false), (0.5_f32, true), (1.0_f32, true)] {
                    let ctx = format!("{mname} w={w} delta={delta}");
                    let h = content_inner - delta + 16.0 + chrome;
                    let v = View {
                        size: (w, h),
                        scale: 1.0,
                        replies_open: true,
                        prefs: Prefs { lang: Lang::Zh, ..Prefs::default() },
                        ..Default::default()
                    };
                    let d = Lists { replies: std::slice::from_ref(&reply), ..Lists::default() };
                    let mut pen = Pen::new(&v, measure);
                    replies_window(&mut pen, &d, &v);

                    assert_eq!(pen.log.is_some(), expect_bar, "{ctx}: scrollbar presence mismatch");
                    let expect_w = if expect_bar { narrow } else { inner };
                    let card = pen
                        .items
                        .iter()
                        .find_map(|it| match it.kind {
                            Kind::Fill { rect, radius, color } if color == WHITE && (radius - 12.0).abs() < 1e-3 => Some(rect),
                            _ => None,
                        })
                        .expect("missing modal card");
                    let content_left = card.x + REPLY_MODAL_PAD;
                    let (_, inside_clip) = modal_clip_slice(&pen.items);

                    let ground_boxes: Vec<Rect> = inside_clip
                        .iter()
                        .filter_map(|it| match it.kind {
                            Kind::Fill { rect, color, .. } if color == GROUND => Some(rect),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(ground_boxes.len(), 2, "{ctx}: expected orig quote box + callout box");
                    assert!(
                        (ground_boxes[0].w - expect_w).abs() < 1e-3,
                        "{ctx}: orig box width {} != expected {expect_w}",
                        ground_boxes[0].w
                    );
                    assert!(
                        (ground_boxes[1].w - expect_w).abs() < 1e-3,
                        "{ctx}: body callout width {} != expected {expect_w}",
                        ground_boxes[1].w
                    );

                    let (drawn_id, id_rect) = inside_clip
                        .iter()
                        .find_map(|it| match &it.kind {
                            Kind::Text { size, weight, color, .. } if (*size, *weight, *color) == REPLY_ID_INK => {
                                text_bounds(it, measure)
                            }
                            _ => None,
                        })
                        .expect("missing drawn id");
                    if expect_bar {
                        assert!(drawn_id.ends_with('…'), "{ctx}: id should ellipsize when laid out at narrow width");
                    } else {
                        assert_eq!(drawn_id, reply.id.as_str(), "{ctx}: id should not ellipsize when laid out at inner width");
                    }
                    assert!(
                        id_rect.right() <= content_left + expect_w + 1e-3,
                        "{ctx}: id {id_rect:?} exceeds expected width {expect_w}"
                    );
                }
            }
        }
        crate::lang::set(Lang::Zh);
    }

    #[test]
    fn help_page_viewport_culling_preserves_height_and_skips_offscreen_primitives() {
        let targets = [
            "实时伤害和赛后伤害是怎么算、怎么估的？各服有什么区别？",
            "阵容里的评分颜色、底色和车队标签咋看？",
        ];
        let w = 1060.0_f32;
        let vis_h = 460.0_f32;
        let area = Rect::new(SIDE, NAV, w - SIDE, vis_h - NAV);

        for q in targets {
            let idx = FAQ.iter().position(|qa| qa.q == q).unwrap_or_else(|| panic!("missing FAQ: {q}"));
            let cat = cat_of(idx);
            let v_full = View { size: (w, 8000.0), scale: 1.0, tab: Tab::Help, help_cat: cat, help: Some(idx), ..Default::default() };
            let mut pen_full = Pen::new(&v_full, &Flat);
            pen_full.pane.1 -= BAR;
            pen_full.clip = Rect::new(SIDE, NAV, w - SIDE, 8000.0 - NAV);
            let full_h = page(&mut pen_full, &Lists::default(), &v_full, NAV) - NAV;
            assert!(full_h > area.h * 1.5, "{q}: expected scrollable height, got {full_h} <= {}", area.h * 1.5);

            let room = pen_full.pane.1 - pen_full.pane.0 - 32.0;
            let layout = cached_answer(&pen_full, idx, Lang::Zh, false, &FAQ[idx], room);
            let (table_count, total_cells) = layout.blocks.iter().fold((0usize, 0usize), |(tc, cc), b| match b {
                AnswerBlock::Table(t) => (tc + 1, cc + t.row_heights.len() * t.col_w.len()),
                _ => (tc, cc),
            });
            assert!(table_count >= 2 && total_cells >= 20, "{q}: unexpected table stats ({table_count}, {total_cells})");

            let full_texts = pen_full.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::Text { .. })).count();
            let full_push = pen_full.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::PushClip { .. })).count();
            let full_pop = pen_full.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::PopClip)).count();
            assert_eq!(full_push, full_pop, "{q}: mismatched clips in full draw");
            assert_eq!(full_push, table_count, "{q}: normal tables must emit only one table-level clip each (got {full_push} vs {total_cells} cells)");
            assert!(
                !pen_full.items.iter().any(|it| matches!(it.kind, Kind::PushGroup { .. })),
                "{q}: idle help page should not emit PushGroup"
            );

            let max_scroll = (full_h - area.h).max(0.0);
            let v_vis = View { size: (w, vis_h), scale: 1.0, tab: Tab::Help, help_cat: cat, help: Some(idx), ..Default::default() };
            for frac in [0.0_f32, 0.35, 0.7, 1.0] {
                let offset = max_scroll * frac;
                let start_y = NAV - offset;
                let mut pen = Pen::new(&v_vis, &Flat);
                pen.pane.1 -= BAR;
                pen.clip = area;
                let got_h = page(&mut pen, &Lists::default(), &v_vis, start_y) - start_y;
                assert!(
                    (got_h - full_h).abs() < 1e-3,
                    "{q} frac={frac}: culled height {got_h} != full height {full_h}"
                );

                let vis_texts = pen.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::Text { .. })).count();
                assert!(
                    vis_texts < full_texts * 3 / 4,
                    "{q} frac={frac}: expected culled texts ({vis_texts}) well below full ({full_texts})"
                );

                let push_c = pen.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::PushClip { .. })).count();
                let pop_c = pen.items.iter().filter(|it| it.id.0 == "faq" && matches!(it.kind, Kind::PopClip)).count();
                assert_eq!(push_c, pop_c, "{q} frac={frac}: mismatched PushClip/PopClip");
                assert!(
                    push_c <= table_count,
                    "{q} frac={frac}: expected <= {table_count} table clips, got {push_c}"
                );
                assert!(
                    !pen.items.iter().any(|it| matches!(it.kind, Kind::PushGroup { .. })),
                    "{q} frac={frac}: idle scroll should not emit PushGroup"
                );
            }
        }
    }

    #[test]
    fn cached_answer_hits_across_alternating_full_and_narrow_widths() {
        let q0 = "实时伤害和赛后伤害是怎么算、怎么估的？各服有什么区别？";
        let q1 = "阵容里的评分颜色、底色和车队标签咋看？";
        let idx0 = FAQ.iter().position(|qa| qa.q == q0).expect("missing damage FAQ");
        let idx1 = FAQ.iter().position(|qa| qa.q == q1).expect("missing rating FAQ");
        let pen = test_pen();
        let full_room = 760.0_f32;
        let narrow_room = full_room - BAR;

        let a0_full = cached_answer(&pen, idx0, Lang::Zh, false, &FAQ[idx0], full_room);
        let a0_narrow = cached_answer(&pen, idx0, Lang::Zh, false, &FAQ[idx0], narrow_room);
        let a1_full = cached_answer(&pen, idx1, Lang::Zh, false, &FAQ[idx1], full_room);
        let a1_narrow = cached_answer(&pen, idx1, Lang::Zh, false, &FAQ[idx1], narrow_room);

        assert!(!std::rc::Rc::ptr_eq(&a0_full, &a0_narrow));
        assert!(!std::rc::Rc::ptr_eq(&a1_full, &a1_narrow));

        // Alternating full/narrow hits all 4 cached slots without rebuilding.
        for _ in 0..3 {
            assert!(std::rc::Rc::ptr_eq(&a0_full, &cached_answer(&pen, idx0, Lang::Zh, false, &FAQ[idx0], full_room)));
            assert!(std::rc::Rc::ptr_eq(&a0_narrow, &cached_answer(&pen, idx0, Lang::Zh, false, &FAQ[idx0], narrow_room)));
            assert!(std::rc::Rc::ptr_eq(&a1_full, &cached_answer(&pen, idx1, Lang::Zh, false, &FAQ[idx1], full_room)));
            assert!(std::rc::Rc::ptr_eq(&a1_narrow, &cached_answer(&pen, idx1, Lang::Zh, false, &FAQ[idx1], narrow_room)));
        }
    }
}
