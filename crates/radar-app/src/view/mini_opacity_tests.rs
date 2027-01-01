//! and the layout page's copy of them.
use super::side::{BACK_POWER, FRONT_DROP, OUTLINE, layers, mini, outline};
use super::tests::{Flat, fixture, play};
use super::*;
use radar_core::live::divisions as div;

const PAGE: &str = include_str!("../../../radar-cli/src/layout.html");
/// Every band, in two panels of at most `Band::MOST`.
const PANELS: [[Option<Band>; Band::MOST]; 2] = [
    [Some(Band::Target1), Some(Band::Target2), Some(Band::Goal), Some(Band::Alert), Some(Band::Mate1), Some(Band::Mate2), None],
    [Some(Band::Carry), Some(Band::Why), Some(Band::Goal), Some(Band::Sink), None, None, None],
];

/// A battle with something in every band: two mates (one on the rainbow picture, one sunk), a goal half done, an alert,
/// a swing.
fn battle() -> Model {
    let mut m = Model { battle: Some(fixture()), ..Default::default() };
    play(&mut m);
    let id = |p: &Player| -> i64 { p.account_id.as_ref().unwrap().parse().unwrap() };
    let b = m.battle.as_ref().unwrap();
    let me = id(b.allies.players.iter().find(|p| p.is_self).unwrap());
    let mates: Vec<i64> = b.allies.players.iter().filter(|p| !p.is_self).take(2).map(id).collect();
    let enemy = id(&b.enemies.players[0]);
    let f = m.frame.as_mut().unwrap();
    f.divisions = vec![div::Division { ally: true, accounts: vec![me, mates[0], mates[1]], points: 8.0, record: None, kind: div::Kind::Plain, core: None }];
    f.own = Some(Own { with: 0.6, without: 0.4, target: 1e5, dealt: 6e4, division: true, even: Some(1.5e5), sure: Some(1.6e5), credit: 0.0 });
    f.alerts = vec![Alert { account: enemy, ally: false, kind: "burst".into(), value: 52_000.0 }];
    m.swings = vec![Swing { to: 300.0, p0: 0.5, p1: 0.62, causes: vec![Cause { kind: "sink".into(), account: Some(enemy), ally: Some(false), zone: None, owner: None, hp: Some((0.4, 0.0)), seen: Some(true) }], score: vec![] }];
    let did = |account, band, sunk| PlayerNow { account, damage: 81_000.0, exact: true, band: Some(band), sunk, ..Default::default() };
    m.did = vec![did(mates[0], 7, None), did(mates[1], 3, Some(240.0))];
    m
}
/// The first minute: 分房 in the head, with the forecast on its pill.
fn opening() -> Model {
    let mut m = battle();
    let f = m.frame.as_mut().unwrap();
    (f.sec, f.p) = (Some(60.0), None);
    m.pre = Some(0.64);
    m
}
/// 局势易变 high, on its pill in the head, and a ship about to sink.
fn shaky() -> Model {
    let mut m = battle();
    m.ended = false;
    m.frame.as_mut().unwrap().sec = Some(600.0);
    let volatility = Some(Volatility { second: 600, probability: 0.62, level: 2, first_alert: false });
    let sink_rows = vec![crate::battle::SinkRow { account: m.frame.as_ref().unwrap().alerts[0].account, side: 1, probability: 0.8, alert: 1 }];
    m.joint = Some(crate::battle::JointDisplay { active: true, sink_status: "on".into(), sink_rows, display_p: Some(0.63), curve: vec![(600, 0, 0.63, 0.63)], volatility, ..Default::default() });
    m
}
fn ended() -> Model {
    Model { ended: true, ..battle() }
}
/// The panel in each of its states, with how many bands of each of `PANELS` have a ground there.
fn states() -> Vec<(&'static str, Model, View, [usize; 2])> {
    let mut done = battle();
    done.frame.as_mut().unwrap().own.as_mut().unwrap().dealt = 5e5;
    let v = View::default();
    vec![
        ("live", battle(), v, [6, 3]),
        ("new alert", battle(), View { fx: Fx { alert: 0.1, ..v.fx }, ..v }, [6, 3]),
        ("locked", battle(), View { locked: true, ..v }, [6, 3]),
        ("opening", opening(), v, [6, 3]),
        ("asking to be locked", opening(), View { fx: Fx { lock: 0.17, ..v.fx }, ..v }, [6, 3]),
        ("shaky", shaky(), View { fx: Fx { volatile: 0.1, ..v.fx }, ..v }, [6, 4]),
        ("ended", ended(), v, [3, 2]),
        ("goal reached", done, v, [5, 2]), // the gold is no ground
        ("update", Model::default(), View { update: Update::Found, ..v }, [1, 1]),
        ("nothing", Model::default(), v, [0, 0]),
    ]
}
fn draw(m: &Model, v: &View, bands: [Option<Band>; Band::MOST], opacity: u8) -> Page {
    mini(m, &View { size: mini_size(&bands), prefs: Prefs { mini: bands, mini_opacity: opacity, ..v.prefs }, ..*v }, &Flat)
}
/// Told by its looks, not by how `mini` marks it: as wide as the window or a band, and neither the gold nor an alert's red or amber.
fn is_ground(i: &Item<Style>) -> bool {
    matches!(i.kind, Kind::Fill { rect, color, .. } if [MINI.0, MINI.0 - 8.0].contains(&rect.w) && ![0xffc94d, 0xff7a70, 0xffc46b].map(|c| Color::hex(c, color.a)).contains(&color))
}
fn alpha(i: &Item<Style>) -> f32 {
    if let Kind::Fill { color, .. } = i.kind { color.a } else { panic!("a ground is a fill") }
}
/// A dark copy: `PANE`'s dark at the outline's strength, over ink that is full, 0.55 or 0.38 (the corner). No fill of the panel's own has these.
fn is_outline(i: &Item<Style>, opacity: u8) -> bool {
    let (Kind::Text { color, .. } | Kind::Fill { color, .. } | Kind::Border { color, .. } | Kind::Line { color, .. } | Kind::Icon { color, .. }) = i.kind else { return false };
    Color::hex(0x14171b, color.a) == color && [1.0, 0.55, 0.38].iter().any(|ink| (color.a - outline(opacity) * ink).abs() < 1e-6)
}

#[test]
fn pve_allies_only_keeps_mates_and_skips_enemy_alerts_and_win_bands() {
    let mut m = opening();
    m.battle.as_mut().unwrap().mode = "cooperative".into();
    assert!(pressing(&m).is_none());
    let v = View::default();
    let p = draw(&m, &v, PANELS[0], 100);
    assert_eq!(p.wanted, 52.0 + 3.0 * 28.0);
    assert_eq!(p.scene.height, p.wanted);
    assert_eq!(p.scene.items.iter().filter(|i| is_ground(i)).count(), 4); // window, head and two mates
    let p = draw(&m, &v, PANELS[1], 100);
    assert_eq!(p.wanted, 52.0 + 28.0); // only the sinking alert slot
    let ally = m.frame.as_ref().unwrap().divisions[0].accounts[1];
    m.frame.as_mut().unwrap().alerts.push(Alert { account: ally, ally: true, kind: "burst".into(), value: 50_000.0 });
    assert_eq!(pressing(&m).unwrap().account, ally);
}

#[test]
fn the_back_fades_first_and_the_front_keeps_most_of_itself() {
    for (opacity, back, front) in [(100, 1.0, 1.0), (75, 0.65, 0.98), (50, 0.354, 0.9125), (25, 0.125, 0.803), (0, 0.0, 0.65)] {
        let (b, f) = layers(opacity);
        assert!((b - back).abs() < 0.002 && (f - front).abs() < 0.002, "{opacity}: {b} {f}");
    }
    assert_eq!((layers(100), layers(0), layers(255)), ((1.0, 1.0), (0.0, 0.65), (1.0, 1.0)));
    for o in 0..100 {
        let ((b, f), (b1, f1)) = (layers(o), layers(o + 1));
        assert!(b < b1 && f < f1 && b < f && f >= 0.65, "{o}: {b} {f}");
        // the outline comes as the back goes
        assert!(outline(o) > outline(o + 1) && (outline(o) - OUTLINE * (1.0 - b)).abs() < 1e-6, "{o}");
    }
    assert_eq!((outline(100), outline(0)), (0.0, OUTLINE));
}

/// Every item of the panel is in one of the two layers, whatever it shows: the grounds alone, faded by the back's
/// curve; all else, unchanged and in its order, in one group at the front's, with nothing but the outlines added.
#[test]
fn every_item_of_the_mini_panel_is_back_or_front() {
    for (state, m, v, grounds) in states() {
        for (bands, grounds) in PANELS.into_iter().zip(grounds) {
            let full = draw(&m, &v, bands, 100);
            let (back, front): (Vec<_>, Vec<_>) = full.scene.items.iter().cloned().partition(is_ground);
            // the window's and the head's besides the bands'
            assert_eq!(back.len(), grounds + 2, "{state}");
            for opacity in [75, 50, 25, 0] {
                let p = draw(&m, &v, bands, opacity);
                let (b, f) = layers(opacity);
                let (behind, rest) = p.scene.items.split_at(back.len());
                for (now, was) in behind.iter().zip(&back) {
                    assert!(is_ground(now) && (alpha(now) - alpha(was) * b).abs() < 1e-6, "{state} at {opacity}");
                }
                let [first, group @ .., last] = rest else { panic!("{state}: no front") };
                assert!(matches!(first.kind, Kind::PushGroup { opacity, scale: 1.0, dx: 0.0, dy: 0.0, .. } if opacity == f), "{state} at {opacity}");
                assert!(group.iter().filter(|i| !is_outline(i, opacity)).eq(&front) && last.kind == Kind::PopGroup, "{state} at {opacity}");
                // what answers the pointer, and the size, do not depend on it: the ×, the lock and dragging go on at 0
                assert!(p.hits == full.hits && p.wanted == full.wanted, "{state} at {opacity}");
            }
        }
    }
}

/// Below 100 every text on a faded ground lies on four copies of itself, a pixel off; one on the gold, on a block, on
/// the forecast's pill or on what is dealt has none. So do the frames, the crosshairs and the lock.
#[test]
fn what_stands_on_a_faded_ground_is_outlined() {
    let mut most = battle(); // the goal's text wholly on what is dealt
    most.frame.as_mut().unwrap().own.as_mut().unwrap().dealt = 1.4e5;
    let mut all = states();
    all.push(("mostly dealt", most, View::default(), [6, 3]));
    for (state, m, v, _) in all {
        // the rainbow's number has a dark copy of its own
        let blocks = ["8.1w"; 3];
        let (bare, shapes): (Vec<&str>, usize) = match state {
            "opening" => ([&["胜率", "小优", "64%"][..], &blocks].concat(), 14),
            // the padlock's body and shackle have the tile for a ground
            "asking to be locked" => ([&["胜率", "小优", "64%"][..], &blocks].concat(), 12),
            "shaky" => ([&["局势易变 · 高"][..], &blocks].concat(), 14),
            "ended" => ([&["已打够 40%"][..], &blocks].concat(), 2),
            "goal reached" => ([&["开局五五开线已够", "333%"][..], &blocks].concat(), 14),
            "mostly dealt" => ([&["五五开至少 车队 15.0万 (93%)"][..], &blocks].concat(), 14),
            "update" | "nothing" => (vec![], 2),
            _ => (blocks.to_vec(), 14),
        };
        for opacity in [95, 50, 0] {
            let items = draw(&m, &v, PANELS[0], opacity).scene.items;
            let (mut without, mut under) = (Vec::new(), 0);
            for (k, i) in items.iter().enumerate().filter(|(_, i)| !is_outline(i, opacity)) {
                let Kind::Text { text, x, y, align, size, weight, color, .. } = &i.kind else { continue };
                let copies: Vec<_> = items[..k].iter().rev().take_while(|i| is_outline(i, opacity) && matches!(i.kind, Kind::Text { .. })).collect();
                if copies.is_empty() {
                    without.push(text.as_str());
                    continue;
                }
                under += copies.len();
                let mut off = Vec::new();
                for copy in copies {
                    let Kind::Text { text: t, x: cx, y: cy, align: al, size: s, weight: w, color: c, .. } = &copy.kind else { unreachable!() };
                    assert!((t, al, s, w) == (text, align, size, weight) && (c.a - outline(opacity) * color.a).abs() < 1e-6, "{state} at {opacity}: {text}");
                    off.push(((cx - x).round() as i32, (cy - y).round() as i32));
                }
                off.sort_unstable();
                assert_eq!(off, [(-1, 0), (0, -1), (0, 1), (1, 0)], "{state} at {opacity}: {text}");
            }
            assert_eq!(without, bare, "{state} at {opacity}");
            let dark: Vec<_> = items.iter().filter(|i| is_outline(i, opacity)).collect();
            let of_text = dark.iter().filter(|i| matches!(i.kind, Kind::Text { .. })).count();
            // unlocked, the corner to pull at is two strokes
            let shapes = shapes + if v.locked { 0 } else { 2 };
            assert_eq!((of_text, dark.len() - of_text), (under, shapes * 4), "{state} at {opacity}");
        }
    }
}

/// 100 is the panel as it was before there was a setting: no group, and its grounds at the prototype's alphas.
#[test]
fn at_100_the_mini_panel_is_as_it_always_was() {
    assert_eq!((Prefs::default().mini_opacity, Layout::default().mini_opacity), (100, 100));
    for (state, m, v, _) in states() {
        for bands in PANELS {
            let p = draw(&m, &v, bands, 100);
            assert!(!p.scene.items.iter().any(|i| matches!(i.kind, Kind::PushGroup { .. })), "{state}");
        }
    }
    let p = draw(&battle(), &View::default(), PANELS[0], 100);
    let grounds: Vec<f32> = p.scene.items.iter().filter(|i| is_ground(i)).map(alpha).collect();
    assert_eq!(grounds, [0.6, 0.88, 0.85, 0.85, 0.225, 0.5, 0.5, 0.5]);
}

#[test]
fn only_the_mini_panel_fades() {
    let m = battle();
    for tab in [Tab::Focus, Tab::Roster] {
        let at = |mini_opacity| page(&m, &Lists::default(), &View { tab, size: (1060.0, 720.0), prefs: Prefs { mini_opacity, ..Default::default() }, ..Default::default() }, &Flat).scene;
        assert!(at(0) == at(100));
    }
}

/// The value comes over the local interface and from a file edited by hand: a whole number of 0–100, or the default,
/// and the rest of the file is read all the same.
#[test]
fn a_bad_opacity_costs_nothing_but_itself() {
    let parse = |text: &str| serde_json::from_str::<Layout>(text).unwrap();
    let read = |value: &str| {
        let l = parse(&format!(r#"{{"ape": false, "mini_opacity": {value}, "mini": ["Why"]}}"#));
        assert_eq!((l.ape, l.mini), (false, [Some(Band::Why), None, None, None, None, None, None]), "{value}");
        l.mini_opacity
    };
    for (value, is) in [("0", 0), ("5", 5), ("37", 37), ("50.0", 50), ("100", 100)] {
        assert_eq!(read(value), is, "{value}");
    }
    for bad in ["-1", "-0.5", "101", "256", "50.5", "1e300", "99999999999999999999999999", "\"50\"", "\"\"", "null", "true", "[50]", "{\"a\": 5}"] {
        assert_eq!(read(bad), 100, "{bad}");
    }
    // a file from before
    assert_eq!(parse(r#"{"ape": true}"#).mini_opacity, 100);
    // written and read back; a key this version does not know is passed over, as an older one does with this one
    for mini_opacity in [0, 35, 100] {
        let l = Layout { mini_opacity, ..Default::default() };
        assert_eq!(parse(&serde_json::to_string(&l).unwrap()), l);
    }
    assert_eq!(parse(r#"{"ape": true, "from_a_newer_one": 5}"#), parse(r#"{"ape": true}"#));
    // in layout.json only
    let prefs = serde_json::to_string(&Prefs { mini_opacity: 20, ..Default::default() }).unwrap();
    assert!(!prefs.contains("opacity"));
    assert_eq!(serde_json::from_str::<Prefs>(&prefs).unwrap().mini_opacity, 100);
}

/// layout.html draws the panel itself: the same constants in the same formulas, on the same grounds.
#[test]
fn the_layout_page_fades_its_copy_the_same_way() {
    let constants = format!("const LAYERS = {{ BACK_POWER: {BACK_POWER}, FRONT_DROP: {FRONT_DROP}, OUTLINE: {OUTLINE} }};");
    assert!(PAGE.contains(&constants), "layout.html must have: {constants}");
    assert!(PAGE.contains("const t = opacity / 100, back = t ** LAYERS.BACK_POWER; return [back, 1 - LAYERS.FRONT_DROP * (1 - t) ** 2, LAYERS.OUTLINE * (1 - back)];"));
    let mut wanted: Vec<f32> = draw(&battle(), &View::default(), PANELS[0], 100).scene.items.iter().filter(|i| is_ground(i)).map(alpha).collect();
    let mut css: Vec<f32> = PAGE.split("calc(").skip(1).filter_map(|c| c.split_once("*var(--back))")).filter_map(|(a, _)| a.parse().ok()).collect();
    for list in [&mut wanted, &mut css] {
        list.sort_by(f32::total_cmp);
        list.dedup();
    }
    assert_eq!(css, wanted);
    assert!(PAGE.contains(r#"<input type="range" id="opacity" min="0" max="100" step="5">"#));
}

/// Not a check: the panel at 100 to 0, running, over and in its first minute, on nothing: to lay over a bright scene and
/// a dark one. RADAR_SHOTS=<folder> cargo test --workspace -- --ignored render_the_mini_opacity
#[test]
#[ignore = "writes PNG; run by hand to see 不透明度"]
fn render_the_mini_opacity() {
    let dir = super::shots::shots_dir();
    for (name, m, locked) in [("live", battle(), false), ("ended", ended(), false), ("opening", opening(), true)] {
        for opacity in [100, 75, 50, 25, 0] {
            let prefs = Prefs { mini: PANELS[0], mini_opacity: opacity, lang: super::shots::lang(), ..Default::default() };
            let v = View { size: mini_size(&PANELS[0]), locked, prefs, ..Default::default() };
            let p = mini(&m, &v, &super::shots::Approx);
            std::fs::write(dir.join(format!("mini-opacity-{name}-{opacity}.png")), kit::offscreen::png(&p.scene, v.size.0, 1.5, false).unwrap()).unwrap();
        }
    }
}
