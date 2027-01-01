//! What 领奖台 shows: the pennants and medals, why each is given, the remark under the MVPs and the one beside 战犯. In the two Chinese
//! interfaces only (user, 2026-12-22: "锦旗是中文/繁中特有的"), so none of it is in lang.json: `assets/flags.json` has the
//! texts and their Traditional forms.
use crate::battle::{mmss, wan};
use crate::lang::{self, Lang};
use crate::review::{Award, Awards, Review};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The medal of each award, 240 pixels a side.
pub const MEDALS: [(&str, &[u8]); 23] = [
    ("sail", include_bytes!("../assets/medals/sail.png")),
    ("best", include_bytes!("../assets/medals/best.png")),
    ("tank", include_bytes!("../assets/medals/tank.png")),
    ("fires", include_bytes!("../assets/medals/fires.png")),
    ("burnt", include_bytes!("../assets/medals/burnt.png")),
    ("barely", include_bytes!("../assets/medals/barely.png")),
    ("torpedoed", include_bytes!("../assets/medals/torpedoed.png")),
    ("burst", include_bytes!("../assets/medals/burst.png")),
    ("steal", include_bytes!("../assets/medals/steal.png")),
    ("turn", include_bytes!("../assets/medals/turn.png")),
    ("flak", include_bytes!("../assets/medals/flak.png")),
    ("sudden", include_bytes!("../assets/medals/sudden.png")),
    ("miss", include_bytes!("../assets/medals/miss.png")),
    ("secondary", include_bytes!("../assets/medals/secondary.png")),
    ("star", include_bytes!("../assets/medals/star.png")),
    ("spotter", include_bytes!("../assets/medals/spotter.png")),
    ("underdog", include_bytes!("../assets/medals/underdog.png")),
    ("top_fail", include_bytes!("../assets/medals/top_fail.png")),
    ("behind", include_bytes!("../assets/medals/behind.png")),
    ("ddspot", include_bytes!("../assets/medals/ddspot.png")),
    ("defend", include_bytes!("../assets/medals/defend.png")),
    ("cap", include_bytes!("../assets/medals/cap.png")),
    ("dd", include_bytes!("../assets/medals/dd.png")),
];

#[derive(Deserialize)]
pub struct Kind {
    pub name: String,
    /// Why it is given: the title of its tip.
    pub why: String,
    /// Under the pennant, filled with the first figure.
    pub figure: String,
    /// Label and form of each figure in the tip.
    pub pairs: Vec<(String, String)>,
    /// The two lines of a pennant, and whom it is from.
    lines: Vec<[String; 3]>,
    /// The remark under a medal, one plain phrase (user, 2026-12-23: "文案要原来这种风格的").
    says: Vec<String>,
}

#[derive(Deserialize)]
struct Flags {
    awards: HashMap<String, Kind>,
    moods: HashMap<String, Vec<String>>,
    /// By the key of the user's own verdict (radar-core's `recent::verdict::battle`); the user's pick, 2026-12-31.
    verdicts: HashMap<String, Vec<String>>,
    blame: Vec<String>,
    #[serde(default)]
    blame_top: Vec<String>,
    tw: HashMap<String, String>,
}

static FLAGS: LazyLock<Flags> = LazyLock::new(|| serde_json::from_str(include_str!("../assets/flags.json")).expect("assets/flags.json"));

/// Is this window's language one the pennants are written in?
pub fn shown() -> bool {
    matches!(lang::now(), Lang::Zh | Lang::Tw)
}

/// `s` in the script of this window.
pub fn say(s: &str) -> &str {
    FLAGS.tw.get(s).filter(|_| lang::now() == Lang::Tw).map_or(s, |t| t)
}

/// `form` in the script of this window, its hole filled.
pub fn fill(form: &str, with: &str) -> String {
    say(form).replace("{}", with)
}

/// None for an award this build does not know.
pub fn kind(a: &Award) -> Option<&'static Kind> {
    FLAGS.awards.get(&a.kind)
}

/// Which of `MEDALS` is that of `a`.
pub fn medal(a: &Award) -> Option<u8> {
    MEDALS.iter().position(|m| m.0 == a.kind).map(|i| i as u8)
}

/// One of `all` for this battle: the same one whenever it is opened.
fn pick<'a, T>(all: &[&'a T], battle: &str, what: &str) -> Option<&'a T> {
    let hash = battle.bytes().chain(what.bytes()).fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    all.get((hash >> 32) as usize % all.len().max(1)).copied()
}

/// The pennant of `a`: its two lines and whom it is from. One whose words are not true of the battle is not picked.
pub fn pennant(a: &Award, battle: &str) -> Option<&'static [String; 3]> {
    let third = a.figures.get(2).copied().unwrap_or(0.0);
    let holds = |i: usize| match (a.kind.as_str(), i) {
        // three fires at once: the log does not say
        ("burnt", 1) => false,
        // these say that the target sank
        ("burst", 0 | 1 | 2 | 4 | 5 | 6) => third > 0.0,
        // not one hit
        ("miss", 4) => third == 0.0,
        _ => true,
    };
    let all: Vec<_> = kind(a)?.lines.iter().enumerate().filter(|(i, _)| holds(*i)).map(|(_, l)| l).collect();
    pick(&all, battle, &a.kind)
}

/// The remark under the medal of `a`.
pub fn quip(a: &Award, battle: &str) -> Option<&'static str> {
    pick(&kind(a)?.says.iter().collect::<Vec<_>>(), battle, &a.kind).map(|s| say(s))
}

/// The line under the MVPs, by how the battle went; None when nothing much can be said of it.
pub fn remark(r: &Review, a: &Awards, battle: &str) -> Option<&'static str> {
    let mood = a.mood.as_deref()?;
    let holds = |i: usize| match (mood, i) {
        // ships that sank early, a chance that had reached 90 %
        ("crushed", 2) => r.stages.first().and_then(|s| s.lost).is_some_and(|l| l[0] >= 4),
        ("thrown", 2) => a.peak.is_some_and(|p| p >= 0.9),
        _ => true,
    };
    let all: Vec<_> = FLAGS.moods.get(mood)?.iter().enumerate().filter(|(i, _)| holds(*i)).map(|(_, l)| l).collect();
    pick(&all, battle, mood).map(|s| say(s))
}

/// The line beside the user's own verdict `key`, in Simplified: unlike the pennants every interface has it, so its other
/// languages are in lang.json (user, 2026-12-31: "英文日文也该").
pub fn verdict(key: &str, battle: &str) -> Option<&'static str> {
    pick(&FLAGS.verdicts.get(key)?.iter().collect::<Vec<_>>(), battle, key).map(String::as_str)
}

/// The line beside 战犯; `ally`: is one of ours among them? Prefers `blame_top` when a big top-tier ship (`has_top`) is on
/// the list.
pub fn blame_for(ally: bool, has_top: bool, battle: &str) -> &'static str {
    if has_top && !FLAGS.blame_top.is_empty() {
        let all: Vec<_> = FLAGS.blame_top.iter().collect();
        return pick(&all, battle, "blame_top").map_or("", |s| say(s));
    }
    // 对面的隐形头号功臣 is one of ours
    let all: Vec<_> = FLAGS.blame.iter().enumerate().filter(|(i, _)| ally || *i != 4).map(|(_, l)| l).collect();
    pick(&all, battle, "blame").map_or("", |s| say(s))
}

/// Figure `i` of an award as it is shown.
pub fn figure(kind: &str, i: usize, v: f64) -> String {
    let form = match kind {
        "best" | "underdog" => "xnw",
        "top_fail" => "xwn",
        "tank" => "wwx",
        "sail" => "xnn",
        "fires" | "torpedoed" | "star" => "nw",
        "burnt" | "secondary" => "wp",
        "barely" => "dn",
        "burst" => "pws",
        "steal" => "np",
        "turn" => "pw",
        "sudden" => "tw",
        "miss" => "dnn",
        "spotter" => "ww",
        "ddspot" | "dd" => "cn",
        _ => "n",
    };
    match form.as_bytes().get(i) {
        Some(b'x') => format!("{v:.1}"),
        Some(b'w') => wan(Some(v)),
        // a repaired ship can lose more than it has
        Some(b'p') => format!("{:.0}%", v.min(1.0) * 100.0),
        // Contributions against several destroyers can exceed a full health bar.
        Some(b'c') => format!("{:.0}%", v * 100.0),
        Some(b'd') => format!("{:.1}%", v * 100.0),
        Some(b't') => mmss(v),
        Some(b's') => say(if v > 0.0 { "沉了" } else { "没沉" }).into(),
        _ => format!("{v:.0}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn award(kind: &str, figures: &[f64]) -> Award {
        Award { kind: kind.into(), account: 1, figures: figures.to_vec(), next: None }
    }

    #[test]
    fn every_award_of_the_core_has_its_words_and_a_form_for_each_figure() {
        // as many figures as radar-core's `Award` lists for each
        let kinds = [("sail", 3), ("best", 3), ("tank", 3), ("fires", 2), ("burnt", 2), ("barely", 2), ("torpedoed", 2), ("burst", 3), ("steal", 2), ("turn", 2), ("flak", 1), ("sudden", 2), ("miss", 3), ("secondary", 2), ("star", 2), ("spotter", 2), ("underdog", 3), ("top_fail", 3), ("behind", 4), ("ddspot", 2), ("defend", 1), ("cap", 1), ("dd", 2)];
        assert_eq!(FLAGS.awards.len(), kinds.len());
        for (k, n) in kinds {
            let kind = &FLAGS.awards[k];
            assert!(medal(&award(k, &[])).is_some(), "{k} has no medal");
            assert_eq!((kind.pairs.len(), kind.lines.len()), (n, 8), "{k}");
            // eight remarks for its medal, each short enough for a third of the narrowest window
            assert!(kind.says.len() == 8 && kind.says.iter().all(|s| (4..=8).contains(&s.chars().count())), "{k}");
            // two lines of four on each pennant
            assert!(kind.lines.iter().all(|l| l[0].chars().count() == 4 && l[1].chars().count() == 4 && !l[2].is_empty()), "{k}");
        }
        assert!(["crush", "narrow", "comeback", "crushed", "close", "thrown", "draw"].iter().all(|m| FLAGS.moods[*m].len() == 4));
    }

    #[test]
    fn a_pennant_says_only_what_is_true_and_stays_the_same() {
        let of = |a: &Award| (0..400).map(|i| pennant(a, &format!("2026{i}")).unwrap()[1].as_str()).collect::<std::collections::BTreeSet<_>>();
        assert!(!of(&award("burnt", &[6e4, 0.7])).contains("三火齐开") && of(&award("burnt", &[6e4, 0.7])).len() == 7);
        // it did not sink: nothing about being sent home
        assert_eq!(of(&award("burst", &[0.8, 5e4, 0.0])).into_iter().collect::<Vec<_>>(), ["瞬间扣血", "速去报税"]);
        assert_eq!(of(&award("burst", &[0.8, 5e4, 1.0])).len(), 8);
        assert!(!of(&award("miss", &[0.05, 100.0, 5.0])).contains("炸鱼满仓") && of(&award("miss", &[0.0, 100.0, 0.0])).contains("炸鱼满仓"));
        assert_eq!(pennant(&award("star", &[9.0]), "a"), pennant(&award("star", &[9.0]), "a"));
        // every remark of a medal gets its turn
        assert_eq!((0..400).filter_map(|i| quip(&award("best", &[1.9]), &format!("2026{i}"))).collect::<std::collections::BTreeSet<_>>().len(), 8);
        let mut a = Awards { mood: Some("thrown".into()), peak: Some(0.8), ..Default::default() };
        let said = |a: &Awards| (0..200).any(|i| remark(&Review::default(), a, &i.to_string()).unwrap().contains("九成"));
        assert!(!said(&a));
        a.peak = Some(0.93);
        assert!(said(&a));
        assert!((0..200).all(|i| !blame_for(false, false, &i.to_string()).contains("对面")));
        assert!(!FLAGS.blame_top.is_empty());
        assert!((0..100).any(|i| blame_for(true, true, &i.to_string()).contains("班长")));
    }

    #[test]
    fn the_low_ship_that_beat_the_big_ones_and_the_big_one_that_did_nothing() {
        // figures as radar-core gives them: dealt over due and experience before damage, and damage before experience
        let (low, top) = (award("underdog", &[1.44, 1987.0, 98_400.0]), award("top_fail", &[0.38, 21_300.0, 312.0]));
        let shown = |a: &Award| a.figures.iter().enumerate().map(|(i, v)| figure(&a.kind, i, *v)).collect::<Vec<_>>();
        assert_eq!((shown(&low), shown(&top)), (vec!["1.4".to_string(), "1987".into(), wan(Some(98_400.0))], vec!["0.4".to_string(), wan(Some(21_300.0)), "312".into()]));
        for (a, name, labels) in [(&low, "以下克上", ["发挥", "裸经验", "伤害"]), (&top, "白当班长", ["发挥", "伤害", "裸经验"])] {
            let k = kind(a).unwrap();
            assert_eq!((k.name.as_str(), k.pairs.iter().map(|p| p.0.as_str()).collect::<Vec<_>>()), (name, labels.to_vec()));
            // each of the eight gets its turn, as a pennant and as a remark
            let seen = |of: &dyn Fn(&str) -> String| (0..400).map(|i| of(&format!("2026{i}"))).collect::<std::collections::BTreeSet<_>>().len();
            assert_eq!((seen(&|b| pennant(a, b).unwrap()[0].clone()), seen(&|b| quip(a, b).unwrap().into())), (8, 8), "{name}");
        }
        lang::set(Lang::Tw);
        assert_eq!([say("白当班长"), say("壮丁掀桌"), say("这船虚报等级了吧")], ["白當班長", "壯丁掀桌", "這船虛報等級了吧"]);
        lang::set(Lang::Zh);
    }

    #[test]
    fn support_medals_distinguish_scouting_from_fire_and_allow_more_than_one_destroyer() {
        let title = |key, value| fill(&kind(&award(key, &[])).unwrap().figure, &figure(key, 0, value));
        lang::set(Lang::Zh);
        assert_eq!(title("ddspot", 0.5), "侦察 50%");
        assert_eq!(title("dd", 1.34), "伤害 134%");
        assert_eq!(title("cap", 120.0), "占点 120");
        assert_eq!(title("defend", 80.0), "断占 80");
        assert_eq!(title("behind", 1129.0), "裸经验 1129");
        assert_eq!(figure("behind", 1, 2.0), "2");
        assert_eq!(figure("behind", 2, 31_828.0), "31828");
        assert_eq!(figure("ddspot", 1, 18_234.0), "18234");
        lang::set(Lang::Tw);
        assert_eq!(title("ddspot", 1.21), "偵察 121%");
        assert_eq!(say("驱逐质检员"), "驅逐質檢員");
        lang::set(Lang::Zh);
    }

    /// A word with a character that the table changes in another word has a form of its own there.
    #[test]
    fn no_word_of_tier_or_support_awards_is_left_in_simplified() {
        let changed: std::collections::HashSet<char> = FLAGS.tw.iter().filter(|(k, v)| k.chars().count() == v.chars().count()).flat_map(|(k, v)| k.chars().zip(v.chars())).filter(|(a, b)| a != b).map(|(a, _)| a).collect();
        for k in ["underdog", "top_fail", "behind", "ddspot", "defend", "cap", "dd", "sail"].map(|k| &FLAGS.awards[k]) {
            let words = [&k.name, &k.why, &k.figure].into_iter().chain(k.pairs.iter().flat_map(|p| [&p.0, &p.1])).chain(k.lines.iter().flatten()).chain(&k.says);
            for w in words {
                // 克 is 剋 in 剋星 alone; 战绩 has this one unchanged too (lang.rs)
                assert!(FLAGS.tw.contains_key(w) || w == "以下克上" || !w.chars().any(|c| changed.contains(&c)), "{w}");
            }
        }
    }

    #[test]
    fn every_line_beside_a_verdict_gets_its_turn_and_is_in_all_four_languages() {
        for (k, lines) in &FLAGS.verdicts {
            let seen: std::collections::BTreeSet<_> = (0..200).filter_map(|i| verdict(k, &format!("2026{i}"))).collect();
            assert_eq!(seen.len(), lines.len(), "{k}");
            for l in lines {
                // a row of lang.json has the three other languages or none
                lang::set(Lang::En);
                assert!(lang::t(l).is_ascii(), "{l}");
                lang::set(Lang::Zh);
            }
        }
        assert_eq!(verdict("a key of a later build", "a"), None);
    }

    #[test]
    fn a_traditional_window_gets_traditional_words() {
        lang::set(Lang::Tw);
        assert_eq!((say("摸奖仙人"), fill("中雷 {} 颗", "7")), ("摸獎仙人", "中雷 7 顆".to_string()));
        assert_eq!((say("消防队立案了"), say("炮弹收藏家")), ("消防隊立案了", "炮彈收藏家"));
        assert_eq!(say("拿着班长船演队友"), "拿著班長船演隊友");
        lang::set(Lang::En);
        assert!(!shown());
        lang::set(Lang::Zh);
        assert!(shown() && say("摸奖仙人") == "摸奖仙人");
    }
}
