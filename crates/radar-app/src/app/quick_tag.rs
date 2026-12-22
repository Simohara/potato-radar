//! kit's Pointer has no right button. Forward only client right-clicks on our
//! own window; hit testing, drawing and actions stay in the normal app loop.
use super::*;
use view::QUICK_TAGS as TAGS;
use windows::Win32::{
    Foundation::*,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};
use windows::core::w;

pub(super) fn toggle(notes: &mut Notes, id: &str, name: &str, tag: &str, now: u64) {
    let has = |t: &str| notes.get(id).is_some_and(|n| n.tags.iter().any(|s| s == t));
    let other = if tag == TAGS[0] { TAGS[1] } else { TAGS[0] };
    let switch = TAGS.contains(&tag) && !has(tag) && has(other);
    notes.toggle(id, name, tag, now);
    if switch {
        notes.toggle(id, name, other, now);
    }
}

thread_local! { static POST: RefCell<Option<(Sender<News>, Waker)>> = const { RefCell::new(None) }; }

pub(super) fn install(post: &(Sender<News>, Waker)) {
    if POST.with_borrow(Option::is_some) {
        return;
    }
    // SetWindowSubclass cannot cross threads. Skip other running instances.
    let mut after = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, after, w!("PotatoRadar"), None) } {
        if unsafe { SetWindowSubclass(hwnd, Some(proc), 1, 0) }.as_bool() {
            POST.set(Some(post.clone()));
            break;
        }
        after = Some(hwnd);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, key: usize, _: usize) -> LRESULT {
    if msg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(proc), key);
        }
        POST.set(None);
    } else if msg == WM_RBUTTONUP {
        if let Some((send, wake)) = POST.with_borrow(Clone::clone)
            && send.send(News::RightClick(lp.0 as i16, (lp.0 >> 16) as i16)).is_ok()
        {
            wake.wake();
        }
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

impl Radar {
    pub(super) fn close_quick(&mut self) -> Option<(String, String)> {
        self.view.quick_menu = None;
        let target = self.quick_player.take()?;
        self.bump_scene();
        Some(target)
    }

    pub(super) fn right_click(&mut self, x: i16, y: i16) {
        if self.close_quick().is_some() || self.view.tab != Tab::Roster {
            return;
        }
        let (x, y) = (x as f32 / self.view.scale, y as f32 / self.view.scale);
        let Some(Hit::Player(enemy, row)) = self.hit(x, y) else { return };
        let Some(b) = self.model().battle.as_ref() else { return };
        let team = if enemy { &b.enemies } else { &b.allies };
        let Some(p) = team.players.get(row) else { return };
        let Some(id) = &p.account_id else { return };
        let checked = TAGS.map(|tag| self.notes.get(id).is_some_and(|n| n.tags.iter().any(|s| s == tag)));
        self.quick_player = Some((id.clone(), p.name.clone()));
        self.view.quick_menu = Some((x, y, checked));
        self.rest = None;
        self.pressed = None;
        self.bump_scene();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn roster() -> Radar {
        let (_, news) = channel();
        let mut r = Radar::bare(0, Box::new(crate::view::tests::Flat), news, None, Saved::default());
        let mut b = crate::view::tests::fixture();
        b.enemies.players[0].account_id = Some("123".into());
        b.allies.players[0].account_id = Some("456".into());
        r.live.battle = Some(b);
        r.view.tab = Tab::Roster;
        r.view.size = (1060.0, 750.0);
        r.view.scale = 1.5;
        r.hits.replace(vec![(Rect::new(1000.0, 700.0, 60.0, 50.0), Hit::Player(true, 0))]);
        r.right_click(1575, 1110);
        r.scene();
        r
    }

    #[test]
    fn quick_tag_menu_fits_and_targets_original_player() {
        let mut r = roster();
        assert_eq!(r.view.quick_menu, Some((1050.0, 740.0, [false, false])));
        assert_eq!(r.hit(10.0, 10.0), Some(Hit::NavDismiss));
        assert!(r.tips.borrow().is_empty());
        for tag in TAGS {
            let rect = r.hits.borrow().iter().find(|(_, h)| *h == Hit::QuickTag(tag)).unwrap().0;
            assert!(rect.right() <= 1060.0 && rect.bottom() <= 750.0);
            assert_eq!(r.hit(rect.x + 2.0, rect.y + 2.0), Some(Hit::QuickTag(tag)));
        }
        r.live.battle.as_mut().unwrap().enemies.players.swap(0, 1);
        r.click(Hit::QuickTag(TAGS[1]));
        assert_eq!(r.notes.get("123").unwrap().tags, ["坑"]);
        assert!(r.notes.get("456").is_none() && r.view.open.is_none() && r.view.quick_menu.is_none());
    }

    #[test]
    fn quick_tag_cancel() {
        for i in 0..4 {
            let mut r = roster();
            match i {
                0 => assert!(r.key_down(27, 0)),
                1 => r.click(Hit::NavDismiss),
                2 => r.focus_lost(),
                _ => r.wheel(10.0, 10.0, 1.0),
            }
            assert!(r.quick_player.is_none() && r.view.quick_menu.is_none() && r.notes.get("123").is_none());
        }
    }

    #[test]
    fn quick_tag_switch_and_remove() {
        let mut n = Notes::default();
        n.make("1", "A", "好友", 1);
        n.add("1", "A", "备注", &Place::default(), 2);
        for [a, b] in [TAGS, [TAGS[1], TAGS[0]]] {
            toggle(&mut n, "1", "A", a, 3);
            assert_eq!(n.get("1").unwrap().tags, ["好友", a]);
            toggle(&mut n, "1", "A", b, 4);
            assert_eq!(n.get("1").unwrap().tags, ["好友", b]);
            toggle(&mut n, "1", "A", b, 5);
            assert_eq!(n.get("1").unwrap().tags, ["好友"]);
            assert_eq!(n.get("1").unwrap().lines[0].text, "备注");
        }
    }
}
