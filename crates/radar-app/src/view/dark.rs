//! D: graphite controls and roster, with a separate palette for the battle summary.
use super::DarkStyle;
use kit::scene::{Color, Item, Kind, Look};

// The two neutral surfaces share the original score, badge and text palettes.
struct Surfaces {
    canvas: u32,
    card: u32,
    hover: u32,
    expanded: u32,
    selected: u32,
    divider: u32,
    rule: u32,
    muted: u32,
    sunk: u32,
}

fn surfaces(style: DarkStyle) -> Option<&'static Surfaces> {
    match style {
        DarkStyle::Original => None,
        DarkStyle::Graphite => Some(&Surfaces {
            canvas: 0x161616, card: 0x232323, hover: 0x303030, expanded: 0x383838,
            selected: 0x424242, divider: 0x626262, rule: 0x3c3c3c, muted: 0xb3bec7, sunk: 0xaab2ba,
        }),
        DarkStyle::Fog => Some(&Surfaces {
            canvas: 0x252525, card: 0x323232, hover: 0x3d3d3d, expanded: 0x434343,
            selected: 0x4b4b4b, divider: 0x707070, rule: 0x4c4c4c, muted: 0xbbc3cb, sunk: 0xb4bdc5,
        }),
    }
}

pub(super) fn canvas(style: DarkStyle) -> Color {
    Color::hex(surfaces(style).map_or(0x101419, |s| s.canvas), 1.0)
}

// Distinguish states that share a fill in the original palette.
pub(super) const EXPANDED: Color = Color::hex(0xe9ebee, 1.0);
pub(super) const SELECTED: Color = Color::hex(0xd9dee5, 1.0);
pub(super) const ACTIVE_THUMB: Color = Color::hex(0xadb4bc, 1.0);

pub(super) const SIDE_TEXT: Color = Color::hex(0xe3f3ff, 1.0);

/// Background and accent of the left column or the compact top bar.
pub(super) fn battle(side: super::Side, style: DarkStyle) -> (Color, Color) {
    use super::Side;
    let vivid = style != DarkStyle::Original;
    let (bg, accent) = match side {
        Side::Ally if vivid => (0x0c492a, 0x58e7c0),
        Side::Even if vivid => (0x303030, 0xe3e6e9),
        Side::Enemy if vivid => (0x7a1b26, 0xff99ab),
        Side::Ally => (0x083938, 0x58e7c0),
        Side::Even => (0x102d49, 0xa2dfff),
        Side::Enemy => (0x482036, 0xff99ab),
    };
    (Color::hex(bg, 1.0), Color::hex(accent, 1.0))
}

// OKLCH bands for the roster, badges and other main-window controls.
// Columns: text (0.85), tint (0.34), solid badge (0.405), stroke (0.71).
const PALETTE: [[u32; 4]; 11] = [
    [0xfebab4, 0x542a27, 0x723331, 0xfa706c], // red
    [0xfebe95, 0x4e301b, 0x693c1d, 0xf07f1b], // orange
    [0xe8cc74, 0x423715, 0x574712, 0xbf9f00], // yellow
    [0xb6dd8e, 0x2e3e1e, 0x3b5122, 0x82b429], // lime
    [0x8ae5af, 0x1f402d, 0x215539, 0x2bbf6c], // green
    [0x00eed2, 0x004239, 0x00564a, 0x00bba4], // teal
    [0x80dff0, 0x0f3f47, 0x005360, 0x00b5cf], // cyan
    [0xa8d3fd, 0x1a3a58, 0x194c78, 0x4ca6ff], // blue
    [0xc5c8ff, 0x323162, 0x413d86, 0x9393ff], // indigo
    [0xe5bcf8, 0x462b52, 0x5e356f, 0xc97de9], // violet
    [0xffb4d7, 0x680042, 0x840056, 0xed6fb0], // pink
];

#[derive(Clone, Copy)]
enum Role {
    Ink,
    Surface,
    Stroke,
}

fn accent(rgb: u32, c: Color) -> Option<usize> {
    // Two pairs of adjacent tiers originally differed mostly in lightness.
    match rgb {
        0x582b80 | 0x35105c | 0x47208c | 0xb78bee => return Some(8),
        0x1d5c00 => return Some(4),
        0xbd4312 => return Some(1),
        0x3b5bdb => return Some(7),
        _ => {}
    }
    let high = c.r.max(c.g).max(c.b);
    let span = high - c.r.min(c.g).min(c.b);
    if span < 0.09 {
        return None;
    }
    // Hue only selects a family. No per-frame colour-space conversions.
    let hue = if high == c.r {
        (c.g - c.b) / span
    } else if high == c.g {
        2.0 + (c.b - c.r) / span
    } else {
        4.0 + (c.r - c.g) / span
    };
    Some(match (hue * 60.0).rem_euclid(360.0) as u32 {
        15..=38 => 1,
        39..=69 => 2,
        70..=109 => 3,
        110..=157 => 4,
        158..=176 => 5,
        177..=201 => 6,
        202..=239 => 7,
        240..=258 => 8,
        259..=309 => 9,
        310..=344 => 10,
        _ => 0,
    })
}

fn paint(c: Color, role: Role, palette: Option<&Surfaces>) -> Color {
    let byte = |v: f32| (v * 255.0).round() as u32;
    let rgb = byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b);
    if let Some(s) = palette {
        let opaque = Color { a: 1.0, ..c };
        let tone = match (role, rgb) {
            (Role::Ink, _) if super::recent::LEVEL_COLORS.contains(&rgb) || super::roster::rating_ink(rgb) => return c,
            (Role::Ink, 0x6b747d) => Some(s.muted),
            (Role::Ink, 0x9aa2ab) => Some(s.sunk),
            (Role::Surface, 0x14171b | 0xf6f7f8) => Some(s.canvas),
            (Role::Surface, 0xffffff) if c.a >= 0.5 => Some(s.card),
            (Role::Surface, 0xf0f2f4 | 0xeceef0) => Some(s.hover),
            (Role::Surface, _) if opaque == EXPANDED => Some(s.expanded),
            (Role::Surface, _) if opaque == SELECTED => Some(s.selected),
            (Role::Stroke, 0xe3e6ea) => Some(s.divider),
            (Role::Stroke, 0xe8ebee | 0xf0f2f4) => Some(s.rule),
            (Role::Stroke, 0xc9ced4) => Some(0x898989),
            (Role::Stroke, _) if opaque == ACTIVE_THUMB => Some(0xbebebe),
            _ => None,
        };
        if let Some(value) = tone {
            return Color::hex(value, c.a);
        }
    }
    // The opaque contribution and translucent name share a light swatch. Give the name its own hue on graphite.
    let band = |impact, player| if c.a < 1.0 { player } else { impact };
    let out = match (role, rgb) {
        (Role::Surface, 0x154b73) => 0x9edcff, // 界面设置
        (Role::Surface, 0x1a6795) => 0xbce9ff,
        (Role::Ink, 0xfafdff) => 0x102b41,
        (Role::Surface, 0xff9998) => band(0x6c3037, 0x8c2b38),
        (Role::Ink, 0x67101b) => 0xffc5c6,
        (Role::Surface, 0xffb465) => band(0x663f22, 0x844318),
        (Role::Ink, 0x662600) => 0xffd3ab,
        (Role::Surface, 0xf6d549) => band(0x544716, 0x71590e),
        (Role::Ink, 0x4c3700) => 0xffe69a,
        (Role::Surface, 0xc9d2dd) => band(0x39485c, 0x454b54),
        (Role::Ink, 0x303f50) => 0xe3eaf5,
        (Role::Surface, 0x65d1e9) => band(0x0a5064, 0x006179),
        (Role::Ink, 0x003e4c) => 0x9fecff,
        (Role::Surface, 0xce9cf9) => band(0x603874, 0x783394),
        (Role::Ink, 0x431575) => 0xf3d2ff,
        (Role::Surface, 0xa887ff) => band(0x3e4090, 0x413eaa),
        (Role::Ink, 0x200550) => 0xe3deff,
        (Role::Ink, 0x495360) => 0xc2ccda,
        (Role::Surface, 0x52606d) => 0x394654, // neutral tag on a sunk ship
        (Role::Surface, 0xeef5f1) => 0x203443,
        (Role::Surface, 0x14171b | 0xf6f7f8) => 0x101419,
        (Role::Surface, 0xffffff) if c.a < 0.5 => 0xffffff,
        (Role::Surface, 0xffffff) => 0x1a2027,
        (Role::Surface, 0x14171a) if c.a < 0.6 => 0x05080e,
        (Role::Surface, 0x3d4650) => 0x394654,
        (Role::Ink, 0x9aa2ab) => 0x8594a3,
        (Role::Ink, 0x6b747d) => 0x98a7b5,
        (Role::Ink, 0x1f6feb) | (Role::Stroke, 0x14171a) => 0x91c9ea,
        (Role::Stroke, 0x11603f) if c.a == 0.45 => return Color::hex(0x79b1d1, 1.0),
        _ => match (role, accent(rgb, c)) {
            (Role::Ink, Some(i)) => PALETTE[i][0],
            (Role::Surface, Some(i)) => {
                let tint = c.r.max(c.g).max(c.b) > 0.85 && c.r.min(c.g).min(c.b) > 0.32;
                PALETTE[i][if tint { 1 } else { 2 }]
            }
            (Role::Stroke, Some(i)) if matches!(rgb, 0xcd3333 | 0xc25400 | 0xb08a00 | 0x2f8000 | 0x177a93 | 0x793db6 | 0x582b80) => PALETTE[i][0],
            (Role::Stroke, Some(i)) => PALETTE[i][3],
            (Role::Ink, None) if c.g < 0.32 || c.g > 0.85 => 0xe1e6eb,
            (Role::Ink, None) if c.g < 0.52 => 0xbdc7d1,
            (Role::Ink, None) => 0x98a7b5,
            (Role::Stroke, None) if c.g > 0.98 => 0xe1e6eb,
            (Role::Stroke, None) if c.g > 0.8 => 0x343d46,
            (Role::Stroke, None) => 0x98a7b5,
            (Role::Surface, None) if c.g > 0.86 => 0x232a32,
            (Role::Surface, None) => 0x394654,
        },
    };
    Color::hex(out, c.a)
}

// The daily legend and its marks must agree even when a bar is thin enough to
// be classified as a stroke. The same oranges and cyans elsewhere are PR tiers.
fn daily<L: Look>(kind: &mut Kind<L>) -> bool {
    use super::{DEAD, recent};
    let is = |c: &Color, solid| Color { a: 1.0, ..*c } == solid;
    let (color, tone) = match kind {
        Kind::Line { color, dash: Some(_), .. } if is(color, DEAD) => (color, 0x787878),
        Kind::Line { color, .. } | Kind::Fill { color, .. } if is(color, super::parts::SAY) => (color, 0xeeeeee),
        Kind::Line { color, .. } | Kind::Border { color, .. } if is(color, DEAD) => (color, 0x9da6af),
        Kind::Fill { color, .. } if is(color, Color::hex(recent::HEAD_WIND, 1.0)) => (color, 0xd58a50),
        Kind::Fill { color, .. } if is(color, Color::hex(recent::TAIL_WIND, 1.0)) => (color, 0x42b5c7),
        _ => return false,
    };
    *color = Color::hex(tone, color.a);
    true
}

/// In the number of an item's id: it keeps its light colours (`Pen::rating_from`).
pub(super) const LIT: usize = 1 << 31;

pub(super) fn apply(items: &mut [Item<super::Style>], style: DarkStyle) {
    let palette = surfaces(style);
    for item in items {
        if item.id.1 & LIT != 0 {
            continue;
        }
        if palette.is_some() && item.id.0 == "daily-plot" && daily(&mut item.kind) {
            continue;
        }
        let (color, role) = match &mut item.kind {
            Kind::Text { color, .. } | Kind::Styled { color, .. } | Kind::Icon { color, .. } => (color, Role::Ink),
            Kind::Fill { color, rect, .. } => {
                (color, if rect.w.min(rect.h) <= 6.0 { Role::Stroke } else { Role::Surface })
            }
            Kind::Line { color, .. } | Kind::Border { color, .. } => (color, Role::Stroke),
            _ => continue,
        };
        *color = paint(*color, role, palette);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(c: Color, role: Role) -> Color {
        super::paint(c, role, None)
    }

    fn metrics(rgb: u32) -> (f64, f64) {
        let c = Color::hex(rgb, 1.0);
        let [r, g, b] = [c.r, c.g, c.b].map(|v| {
            let x = f64::from(v);
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        });
        let l = (0.41222147*r + 0.53633254*g + 0.05144599*b).cbrt();
        let m = (0.2119035*r + 0.68069955*g + 0.10739696*b).cbrt();
        let s = (0.08830246*r + 0.28171884*g + 0.6299787*b).cbrt();
        (0.21045426*l + 0.79361779*m - 0.00407205*s, 0.2126*r + 0.7152*g + 0.0722*b)
    }

    #[test]
    fn neutral_surfaces_keep_state_contrast_and_light_rating_inks() {
        let lum = |rgb| metrics(rgb).1 + 0.05;
        for style in [DarkStyle::Graphite, DarkStyle::Fog] {
            let s = surfaces(style).unwrap();
            assert!(s.canvas < s.card && s.card < s.hover && s.hover < s.expanded && s.expanded < s.selected);
            assert!(lum(s.divider) / lum(s.expanded) > 1.8);
            for rgb in [s.muted, s.sunk] {
                assert!(lum(rgb) / lum(s.selected) >= 4.5);
            }
            for code in super::super::recent::LEVEL_COLORS {
                let c = Color::hex(code, 1.0);
                assert_eq!(super::paint(c, Role::Ink, Some(s)), c);
                // Scope colour blocks to the draw site, since the same colours
                // also appear on buttons and on the daily wind chart.
                assert_eq!(super::paint(c, Role::Surface, Some(s)), paint(c, Role::Surface));
            }
        }
    }

    #[test]
    fn equal_lightness_and_legible_text() {
        for row in PALETTE {
            for (rgb, target) in row.into_iter().zip([0.85, 0.34, 0.405, 0.71]) {
                assert!((metrics(rgb).0 - target).abs() < 0.003);
            }
            for bg in [0x101419, 0x1a2027, row[1], row[2]] {
                assert!((metrics(row[0]).1 + 0.05) / (metrics(bg).1 + 0.05) >= 4.5);
            }
        }
    }

    #[test]
    fn graphite_panel_and_roster_match_the_d_palette() {
        let swatch = |hex, role| paint(Color::hex(hex, 1.0), role);
        assert_eq!(swatch(0xffffff, Role::Surface), Color::hex(0x1a2027, 1.0));
        assert_eq!(swatch(0xeef5f1, Role::Surface), Color::hex(0x203443, 1.0));
        assert_eq!(swatch(0x14171a, Role::Ink), Color::hex(0xe1e6eb, 1.0));
        let damage = [0x723331, 0x693c1d, 0x574712, 0x215539, 0x194c78, 0x5e356f, 0x413d86];
        for (rgb, want) in [0xcf3030, 0xe7781b, 0xd9a800, 0x2f9a56, 0x2a7bd6, 0x8a4ed6, 0x47208c].into_iter().zip(damage) {
            assert_eq!(swatch(rgb, Role::Surface), Color::hex(want, 1.0));
        }
    }

    #[test]
    fn roster_colours_stay_distinct() {
        let levels = [0xcd3333, 0xc25400, 0x8f6b00, 0x2f8000, 0x1d5c00, 0x177a93, 0x793db6, 0x582b80];
        let blocks = [0xcf3030, 0xe7781b, 0xd9a800, 0x24804a, 0x226fc2, 0x8a4ed6, 0x47208c];
        for (rgb, i) in levels.into_iter().zip([0, 1, 2, 3, 4, 6, 9, 8]) {
            assert_eq!(paint(Color::hex(rgb, 1.0), Role::Ink), Color::hex(PALETTE[i][0], 1.0));
        }
        for (rgb, i) in blocks.into_iter().zip([0, 1, 2, 4, 7, 9, 8]) {
            assert_eq!(paint(Color::hex(rgb, 1.0), Role::Surface), Color::hex(PALETTE[i][2], 1.0));
        }
    }

    #[test]
    fn tiers_keep_their_hue_and_opacity() {
        use super::super::roster::{GRADE_GROUND, GRADE_T};
        let lum = |c: Color| {
            let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.05 + 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        };
        assert_eq!(paint(Color::hex(0x52606d, 1.0), Role::Surface), Color::hex(0x394654, 1.0));
        let mut seen = Vec::new();
        let surface = paint(Color::hex(0xffffff, 1.0), Role::Surface);
        for (bg, fg) in GRADE_GROUND.into_iter().zip(GRADE_T) {
            let tint = paint(Color::hex(bg, 1.0), Role::Surface);
            let ink = paint(Color::hex(fg, 1.0), Role::Ink);
            assert!(!seen.contains(&tint));
            seen.push(tint);
            let name = paint(Color::hex(bg, 0.75), Role::Surface);
            assert_eq!(name.a, 0.75);
            assert_ne!(name, Color { a: 0.75, ..tint });
            assert!(lum(tint) / lum(surface) >= 1.55);
            assert!(lum(ink) / lum(tint) >= 6.0);
            assert!(lum(paint(Color::hex(0x14171a, 1.0), Role::Ink)) / lum(tint) >= 6.0);
        }
    }
}
