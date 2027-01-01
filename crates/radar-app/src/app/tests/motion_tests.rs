//! without a trace.
use super::*;
use crate::battle::Maps;
use kit::scene::Kind;

fn at(tab: Tab, size: (f32, f32)) -> Radar {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = size;
    r.go(tab);
    if tab == Tab::Settings {
        r.view.topic = Some(view::Topic::Display);
    }
    r.frame();
    r.settle();
    r
}
fn middle(r: &Radar, hit: Hit) -> (f32, f32) {
    let at = r.at(hit).unwrap_or_else(|| panic!("{hit:?} is not on the page"));
    (at.x + at.w / 2.0, at.y + at.h / 2.0)
}
/// The page as it is with nothing on its way, made by itself.
fn at_rest(r: &Radar) -> Vec<kit::scene::Item<Style>> {
    let book = (r.view.tab == Tab::Notebook).then(|| r.book_index_ref());
    let mut d = r.lists();
    d.book_index = book.as_deref();
    view::page(r.model(), &d, &View { fx: Fx::default(), ..r.view }, r.measure.as_ref()).scene.items
}
fn still(r: &Radar) {
    assert!(!r.animating());
    assert_eq!(r.scene().items, at_rest(r));
}
fn scales(r: &Radar) -> Vec<f32> {
    r.scene().items.iter().filter_map(|i| if let Kind::PushGroup { scale, .. } = i.kind { Some(scale) } else { None }).collect()
}

#[test]
fn a_press_shows_in_the_next_frame_and_the_click_waits_for_nothing() {
    let mut r = at(Tab::Settings, (1060.0, 720.0));
    still(&r);
    let (x, y) = middle(&r, Hit::Toggle(Toggle::Karma));
    let was = r.view.prefs.karma;
    r.pointer(Pointer::Move, x, y);
    r.settle();
    r.pointer(Pointer::Down, x, y);
    r.frame();
    assert!(scales(&r).iter().any(|s| *s < 1.0));
    r.settle();
    assert!(scales(&r).iter().any(|s| *s < 1.0), "held down it stays down, without frames");
    // off it lets go, on it again it gives again
    r.pointer(Pointer::Move, x, y + 300.0);
    r.settle();
    assert!(scales(&r).is_empty());
    r.pointer(Pointer::Move, x, y);
    r.settle();
    assert!(!scales(&r).is_empty());
    r.pointer(Pointer::Up, x, y);
    assert_ne!(r.view.prefs.karma, was, "with the button, not after a motion");
    r.frame();
    assert!(r.animating() && scales(&r).len() > 1, "the row springs back and its box pops");
    r.settle();
    still(&r);
}

#[test]
fn a_choice_clicked_again_half_way_turns_round_where_it_is_seen() {
    let mut r = at(Tab::Settings, (1060.0, 720.0));
    let maps = |r: &Radar| {
        let row = r.at(Hit::Maps(Maps::Asia)).unwrap();
        r.scene().items.iter().find_map(|i| match i.kind {
            Kind::Fill { rect, .. } if rect.h == 2.0 && rect.y > row.y && rect.y < row.bottom() => Some(rect),
            _ => None,
        }).unwrap()
    };
    let (first, last) = (Hit::Maps(Maps::Asia), Hit::Maps(Maps::English));
    r.press(first);
    let from = maps(&r);
    r.click(last);
    r.frame();
    let one = maps(&r);
    assert!(one.x > from.x + 1.0, "in the first frame: {one:?} from {from:?}");
    r.frame();
    let two = maps(&r);
    r.click(first);
    r.frame();
    let back = maps(&r);
    assert!(two.x > one.x && back.x < two.x && back.x > from.x, "{from:?} {one:?} {two:?} {back:?}");
    r.click(last);
    r.frame();
    let again = maps(&r);
    assert!(again.x > back.x && again.x < r.at(last).unwrap().x, "{back:?} {again:?}");
    r.click(first);
    r.settle();
    assert_eq!(maps(&r), from);
    still(&r);
}

/// Even one that lays the whole page out anew.
#[test]
fn a_language_and_a_scale_glide_as_well() {
    let mut r = at(Tab::Settings, (1060.0, 720.0));
    for hit in [Hit::Lang(crate::lang::Lang::En), Hit::UiScale(110), Hit::Lang(crate::lang::Lang::Zh)] {
        still(&r);
        r.click(hit);
        r.scene();
        assert!(r.motion.borrow().gliding(), "{hit:?} jumps");
        r.now += 1.0;
        r.scene();
    }
}

#[test]
fn past_its_end_the_page_gives_and_springs_back() {
    let mut r = at(Tab::Settings, (1060.0, 500.0));
    let y = |r: &Radar| r.at(Hit::Toggle(Toggle::Zh)).unwrap().y;
    let rest = y(&r);
    r.wheel(700.0, 300.0, 1.0);
    let mut most = 0.0f32;
    for _ in 0..8 {
        r.frame();
        most = most.max(y(&r) - rest);
    }
    assert!(most > 4.0 && most < 24.0, "{most}");
    r.settle();
    assert_eq!(y(&r), rest);
    still(&r);
    // the thumb dragged past the top: the page stays pulled with it, still, till it is let go
    let (x, top) = middle(&r, Hit::PaneBar);
    r.pointer(Pointer::Down, x, top);
    r.pointer(Pointer::Move, x, top - 60.0);
    r.settle();
    assert!((y(&r) - rest) > 15.0);
    r.pointer(Pointer::Up, x, top - 60.0);
    r.settle();
    still(&r);
    // a page that fits has no end to be pulled past
    let mut fits = at(Tab::Settings, (1060.0, 6000.0));
    fits.wheel(700.0, 300.0, 1.0);
    fits.frame();
    assert!(!fits.animating());
}

#[test]
fn a_dragged_tag_is_followed_and_the_others_make_way() {
    let mut r = at(Tab::Notebook, (1060.0, 900.0));
    r.press(Hit::BookTags(true));
    let place = |r: &Radar, name: &str| r.scene().items.iter().find_map(|i| match &i.kind {
        Kind::Text { text, y, x, .. } if text == name && *x < 700.0 => Some(*y),
        _ => None,
    });
    let names: Vec<String> = r.notes.offered().map(String::from).collect();
    let (one, two) = (names[1].clone(), names[2].clone());
    let (y1, y2) = (place(&r, &one).unwrap(), place(&r, &two).unwrap());
    let (x, y) = middle(&r, Hit::TagRow(1));
    r.pointer(Pointer::Down, x, y);
    r.frame();
    assert!(scales(&r).iter().any(|s| *s > 1.0), "it lifts");
    r.pointer(Pointer::Move, x, y + 30.0);
    r.frame();
    assert!((place(&r, &one).unwrap() - y1 - 30.0).abs() < 0.01, "with the pointer");
    let way = place(&r, &two).unwrap();
    assert!(way < y2 - 1.0 && way > y1 + 1.0, "the next one is on its way up: {way} between {y1} and {y2}");
    r.settle();
    assert!((place(&r, &two).unwrap() - y1).abs() < 0.01);
    r.pointer(Pointer::Up, x, y + 30.0);
    r.frame();
    let landing = place(&r, &one).unwrap();
    assert!(landing > y1 + 30.0 && landing < y2, "it settles from where it was let go: {landing}");
    assert!((place(&r, &two).unwrap() - y1).abs() < 0.01, "and the other stays");
    r.settle();
    assert!((place(&r, &one).unwrap() - y2).abs() < 0.01);
    still(&r);
}

#[test]
fn the_chance_counts_to_its_new_value_within_a_third_of_a_second() {
    let mut r = at(Tab::Focus, (1060.0, 720.0));
    r.live = Model { battle: Some(view::tests::fixture()), ..Default::default() };
    view::tests::play(&mut r.live);
    let play = |r: &mut Radar, p: f64| {
        r.live.frame.as_mut().unwrap().p = Some(p);
        r.bump_scene();
    };
    let shown = |r: &Radar| r.scene().items.iter().find_map(|i| match &i.kind {
        Kind::Styled { text, size, .. } if *size > 40.0 => text.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()),
        _ => None,
    });
    play(&mut r, 0.40);
    r.frame();
    r.settle();
    let before = shown(&r).expect("a figure");
    play(&mut r, 0.70);
    r.frame();
    let first = shown(&r).expect("readable on its way");
    assert!(first > before && first < 70.0, "{before} -> {first}");
    for _ in 0..18 {
        r.frame();
        assert!(shown(&r).is_some_and(|n| (before..=70.0).contains(&n)));
    }
    assert_eq!(shown(&r), Some(70.0));
}

/// Frames of the window side by side, `crop` of each, in rows of `across`.
struct Sheet {
    crop: Rect,
    zoom: f32,
    across: usize,
    items: Vec<kit::scene::Item<Style>>,
    n: usize,
}
impl Sheet {
    fn new(crop: Rect, zoom: f32, across: usize) -> Self {
        Self { crop, zoom, across, items: Vec::new(), n: 0 }
    }
    /// The window `ms` after `from`, by its own clock.
    fn frame(&mut self, r: &mut Radar, from: f64, ms: u32, what: &str) {
        let size = r.view.size;
        r.tick(from + f64::from(ms) / 1000.0, size, 1.0);
        let (w, h) = (self.crop.w * self.zoom, self.crop.h * self.zoom);
        let (x, y) = (8.0 + (w + 8.0) * (self.n % self.across) as f32, 8.0 + (h + 26.0) * (self.n / self.across) as f32);
        self.n += 1;
        let mut put = |kind| self.items.push(kit::scene::Item { id: ("sheet", 0), kind });
        put(Kind::Text { text: format!("{what} {ms}ms"), x, y: y + 8.0, align: kit::scene::Align::Left, font: view::Font::Ui, size: 12.0, weight: 600, line_height: 0.0, color: kit::scene::Color::hex(0xb02a2a, 1.0) });
        put(Kind::PushClip { rect: Rect::new(x, y + 18.0, w, h), radius: 0.0 });
        put(Kind::PushGroup { dx: x - self.crop.x * self.zoom, dy: y + 18.0 - self.crop.y * self.zoom, scale: self.zoom, origin: (0.0, 0.0), opacity: 1.0 });
        self.items.extend(r.scene().items);
        self.items.extend([Kind::PopGroup, Kind::PopClip].map(|kind| kit::scene::Item { id: ("sheet", 0), kind }));
    }
    fn save(self, name: &str) {
        let (w, h) = (self.crop.w * self.zoom, self.crop.h * self.zoom);
        let size = (8.0 + (w + 8.0) * self.across as f32, 8.0 + (h + 26.0) * self.n.div_ceil(self.across) as f32);
        let png = kit::offscreen::png(&Scene { height: size.1, items: self.items }, size.0, 1.5, false).unwrap();
        std::fs::write(view::shots::shots_dir().join(format!("motion-{name}.png")), png).unwrap();
    }
}
const FRAMES: [u32; 6] = [0, 30, 60, 100, 200, 450];

/// Contact sheets of the motions, light and dark: what a test of the last frame does not see.
#[test]
#[ignore = "writes contact sheets of the motions to RADAR_SHOTS"]
fn render_motion_sheets() {
    let open = |tab, size, dark| {
        let mut r = at(tab, size);
        r.measure = Box::new(view::shots::Approx);
        r.view.prefs.dark = dark;
        r.motion.get_mut().forget();
        r.bump_scene();
        r.settle();
        r
    };
    for (dark, look) in [(false, "light"), (true, "dark")] {
        // a row with its box, then a button
        let mut r = open(Tab::Settings, (1060.0, 720.0), dark);
        let hit = Hit::Toggle(Toggle::Karma);
        let row = r.at(hit).unwrap();
        let mut s = Sheet::new(Rect::new(row.x - 10.0, row.y - 10.0, row.w + 20.0, row.h + 20.0), 0.75, 2);
        let (x, y) = middle(&r, hit);
        r.pointer(Pointer::Move, x, y);
        let now = r.now + 0.1;
        s.frame(&mut r, now, 0, "rest");
        r.pointer(Pointer::Down, x, y);
        for ms in [16, 60, 120] {
            s.frame(&mut r, now, ms, "down");
        }
        r.pointer(Pointer::Up, x, y);
        let now = r.now;
        for ms in [16, 60, 100, 200, 300, 460] {
            s.frame(&mut r, now, ms, "up");
        }
        s.save(&format!("press-row-{look}"));

        // the underline of a choice, turned round half way
        let mut r = open(Tab::Settings, (1060.0, 720.0), dark);
        let row = r.at(Hit::Maps(Maps::Asia)).unwrap();
        let mut s = Sheet::new(Rect::new(row.x - 30.0, row.y, 270.0, 48.0), 1.0, 6);
        r.click(Hit::Maps(Maps::English));
        let now = r.now;
        for ms in FRAMES {
            s.frame(&mut r, now + 0.016, ms, "go");
        }
        r.click(Hit::Maps(Maps::Asia));
        let now = r.now;
        for ms in [16, 60] {
            s.frame(&mut r, now, ms, "back");
        }
        r.click(Hit::Maps(Maps::English));
        let now = r.now;
        for ms in [16, 60, 100, 200] {
            s.frame(&mut r, now, ms, "again");
        }
        s.save(&format!("choice-{look}"));

        // the pills of 帮助, and a chip pressed
        let mut r = open(Tab::Help, (1060.0, 720.0), dark);
        let first = r.at(Hit::HelpCat(0)).unwrap();
        let mut s = Sheet::new(Rect::new(first.x - 8.0, first.y - 60.0, 560.0, 104.0), 0.8, 3);
        let (x, y) = middle(&r, Hit::HelpCat(2));
        r.pointer(Pointer::Down, x, y);
        let now = r.now;
        for ms in [16, 60, 100] {
            s.frame(&mut r, now, ms, "down");
        }
        r.pointer(Pointer::Up, x, y);
        let now = r.now;
        for ms in [16, 30, 60, 100, 200, 460] {
            s.frame(&mut r, now, ms, "up");
        }
        s.save(&format!("pills-{look}"));

        // a tag dragged two down and let go
        let mut r = open(Tab::Notebook, (1060.0, 900.0), dark);
        r.press(Hit::BookTags(true));
        let row = r.at(Hit::TagRow(0)).unwrap();
        let mut s = Sheet::new(Rect::new(row.x - 10.0, row.y - 34.0, 420.0, 250.0), 0.8, 4);
        let (x, y) = (row.x + 60.0, row.y + 20.0);
        r.pointer(Pointer::Down, x, y);
        let now = r.now;
        s.frame(&mut r, now, 16, "grab");
        s.frame(&mut r, now, 120, "grab");
        r.pointer(Pointer::Move, x, y + 66.0);
        for ms in [136, 170, 220, 400] {
            s.frame(&mut r, now, ms, "drag");
        }
        r.pointer(Pointer::Up, x, y + 66.0);
        let now = r.now;
        for ms in [16, 60, 100, 200, 300, 480] {
            s.frame(&mut r, now, ms, "drop");
        }
        s.save(&format!("tags-{look}"));

        // past the end of a page; and a page coming in
        let mut r = open(Tab::Settings, (1060.0, 500.0), dark);
        let mut s = Sheet::new(Rect::new(0.0, 0.0, 1060.0, 300.0), 0.4, 4);
        let now = r.now;
        s.frame(&mut r, now, 0, "rest");
        for ms in [40, 80, 120] {
            r.wheel(700.0, 300.0, 1.0);
            s.frame(&mut r, now, ms, "wheel");
        }
        for ms in [160, 240, 320, 600] {
            s.frame(&mut r, now, ms, "back");
        }
        r.switch_tab(Tab::Focus);
        r.settle();
        r.switch_tab(Tab::Settings);
        r.view.topic = Some(view::Topic::Display);
        let now = r.now;
        for ms in [16, 30, 60, 100, 200, 280, 360, 450] {
            s.frame(&mut r, now, ms, "come");
        }
        s.save(&format!("pull-and-come-{look}"));

        // the chance and the tab's underline
        let mut r = open(Tab::Focus, (1060.0, 720.0), dark);
        r.live = Model { battle: Some(view::tests::fixture()), ..Default::default() };
        view::tests::play(&mut r.live);
        r.live.frame.as_mut().unwrap().p = Some(0.41);
        r.bump_scene();
        r.frame();
        r.settle();
        let mut s = Sheet::new(Rect::new(0.0, 0.0, 620.0, 130.0), 0.6, 4);
        r.live.frame.as_mut().unwrap().p = Some(0.78);
        r.bump_scene();
        r.click(Hit::Tab(Tab::Numbers));
        let now = r.now;
        for ms in [16, 30, 60, 100, 150, 200, 300, 450] {
            s.frame(&mut r, now, ms, "78%");
        }
        s.save(&format!("chance-{look}"));
    }
}
