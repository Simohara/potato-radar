//! The mini window: a small one of its own, always on top, that never takes the keyboard from the game. It shares the
//! its left and right edges change its width, the other edges and the corners its scale; locked, the mouse goes through
//! all of it but the padlock. First written by Murasame1151 (public PR 11).
use super::client::News;
use crate::view::{Hit, MINI, MINI_MAX_SCALE, MINI_MAX_W, MINI_MIN_SCALE, MINI_MIN_W, Style};
use kit::renderer::Renderer;
use kit::scene::{Rect, Scene};
use kit::window::{Waker, through_style};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Once;
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow, PtInRect, ScreenToClient,
    ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// OBS's 自动 takes a window whose class has "Chrome" in it by Windows Graphics Capture; any other by BitBlt, which gets
/// only black from a window without a redirection bitmap. It then finds the window again by its title alone: keep that fixed.
const CLASS: PCWSTR = w!("PotatoRadarMiniChromeless");
/// The padlock's invisible hit window, a separate top-level window so it is never click-through.
const LOCK_CLASS: PCWSTR = w!("PotatoRadarMiniLock");
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_THROUGH: usize = 1;
const TIMER_TOP: usize = 2;
const TIMER_ANIM: usize = 3;
const TIMER_TRIM: usize = 4;
const TIMER_RETRY: usize = 5;
/// No `WS_EX_TOOLWINDOW`: OBS leaves such windows out of its list. `WS_EX_NOACTIVATE` alone keeps it off the taskbar and Alt+Tab.
const BASE_EX: u32 = WS_EX_NOREDIRECTIONBITMAP.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0;
/// How far in from an edge the mouse takes hold of it, in DIPs.
const RESIZE_BORDER_DIP: f32 = 6.0;
const STAY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MiniEvent {
    Click(Hit),
    Hover(Option<Hit>),
    Sizing { width: f32, scale: f32 },
    /// Let go after a drag, with its top left corner here.
    Settled((i32, i32)),
    /// The next picture of the alert's flash, of the blinking 局势易变 or of the hopping padlock.
    Tick,
    /// Once a second.
    Poll,
}

pub(super) fn clamp_mini_width(w: f32) -> f32 {
    if w.is_finite() { w.clamp(MINI_MIN_W, MINI_MAX_W) } else { MINI.0 }
}

pub(super) fn clamp_mini_scale(s: f32) -> f32 {
    if s.is_finite() { s.clamp(MINI_MIN_SCALE, MINI_MAX_SCALE) } else { 1.0 }
}

/// Computes the physical pixel size `(w, h)` for a mini window with logical `(width, content_h)` and effective scale `eff_scale`.
pub(super) fn mini_pixel_size(width: f32, content_h: f32, eff_scale: f32) -> (i32, i32) {
    let eff = eff_scale.max(0.25);
    ((width * eff).round().max(1.0) as i32, (content_h * eff).round().max(1.0) as i32)
}

/// Clamps a mini window's top-left position into `work` so it always stays fully inside a visible monitor.
pub(super) fn clamp_mini_pos(pos: Option<(i32, i32)>, size: (i32, i32), work: (i32, i32, i32, i32)) -> (i32, i32) {
    let (wl, wt, wr, wb) = work;
    let (x, y) = pos.unwrap_or((wl + 40, wt + 40));
    let max_x = (wr - size.0).max(wl);
    let max_y = (wb - size.1).max(wt);
    (x.clamp(wl, max_x), y.clamp(wt, max_y))
}

/// Pure sizing rule for `WM_SIZING`:
/// - `WMSZ_LEFT` / `WMSZ_RIGHT`: adjusts logical `width` only (keeps `scale` and pixel height fixed).
/// - Top/bottom edges and all four corners: adjusts proportional `scale` only (keeps logical `width` fixed) and anchors the opposite edge/corner.
pub(super) fn compute_mini_sizing(
    edge: u32,
    rect: RECT,
    cur_width: f32,
    cur_scale: f32,
    content_h: f32,
    base_scale: f32,
) -> (f32, f32, RECT) {
    let base = base_scale.max(0.25);
    let cur_w = clamp_mini_width(cur_width);
    let cur_s = clamp_mini_scale(cur_scale);
    let content_h = content_h.max(40.0);

    if edge == WMSZ_LEFT || edge == WMSZ_RIGHT {
        let eff = base * cur_s;
        let desired_w = (rect.right - rect.left).max(1) as f32;
        let new_w = clamp_mini_width(desired_w / eff);
        let (px_w, px_h) = mini_pixel_size(new_w, content_h, eff);
        let mut out = rect;
        if edge == WMSZ_LEFT {
            out.left = out.right - px_w;
        } else {
            out.right = out.left + px_w;
        }
        out.bottom = out.top + px_h;
        return (new_w, cur_s, out);
    }

    let desired_w = (rect.right - rect.left).max(1) as f32;
    let desired_h = (rect.bottom - rect.top).max(1) as f32;
    let raw_scale = match edge {
        WMSZ_TOP | WMSZ_BOTTOM => desired_h / (content_h * base),
        // the nearest the window's own proportions come to the mouse: by its place alone, never by the size before
        _ => (desired_w * cur_w + desired_h * content_h) / ((cur_w * cur_w + content_h * content_h) * base),
    };
    let new_s = clamp_mini_scale(raw_scale);
    let (px_w, px_h) = mini_pixel_size(cur_w, content_h, base * new_s);
    let mut out = rect;
    match edge {
        WMSZ_TOP => {
            out.top = out.bottom - px_h;
            out.right = out.left + px_w;
        }
        WMSZ_BOTTOM => {
            out.bottom = out.top + px_h;
            out.right = out.left + px_w;
        }
        WMSZ_TOPLEFT => {
            out.left = out.right - px_w;
            out.top = out.bottom - px_h;
        }
        WMSZ_TOPRIGHT => {
            out.right = out.left + px_w;
            out.top = out.bottom - px_h;
        }
        WMSZ_BOTTOMLEFT => {
            out.left = out.right - px_w;
            out.bottom = out.top + px_h;
        }
        _ => {
            // WMSZ_BOTTOMRIGHT and any fallback
            out.right = out.left + px_w;
            out.bottom = out.top + px_h;
        }
    }
    (cur_w, new_s, out)
}

/// Pure hit-test helper for non-client border/corner detection when unlocked.
pub(super) fn border_hit(cx: i32, cy: i32, w: i32, h: i32, border: i32) -> Option<u32> {
    if w <= 0 || h <= 0 || border <= 0 {
        return None;
    }
    let left = cx < border;
    let right = cx >= w - border;
    let top = cy < border;
    let bottom = cy >= h - border;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(HTTOPLEFT),
        (_, true, true, _) => Some(HTTOPRIGHT),
        (true, _, _, true) => Some(HTBOTTOMLEFT),
        (_, true, _, true) => Some(HTBOTTOMRIGHT),
        (true, _, _, _) => Some(HTLEFT),
        (_, true, _, _) => Some(HTRIGHT),
        (_, _, true, _) => Some(HTTOP),
        (_, _, _, true) => Some(HTBOTTOM),
        _ => None,
    }
}

/// The non-client hit code as the `WMSZ_*` edge [`compute_mini_sizing`] uses, if it is a resize handle.
fn sizing_edge(hit: u32) -> Option<u32> {
    match hit {
        HTLEFT => Some(WMSZ_LEFT),
        HTRIGHT => Some(WMSZ_RIGHT),
        HTTOP => Some(WMSZ_TOP),
        HTTOPLEFT => Some(WMSZ_TOPLEFT),
        HTTOPRIGHT => Some(WMSZ_TOPRIGHT),
        HTBOTTOM => Some(WMSZ_BOTTOM),
        HTBOTTOMLEFT => Some(WMSZ_BOTTOMLEFT),
        HTBOTTOMRIGHT => Some(WMSZ_BOTTOMRIGHT),
        _ => None,
    }
}

/// The cursor shown while a resize handle is held.
fn sizing_cursor(hit: u32) -> PCWSTR {
    match hit {
        HTLEFT | HTRIGHT => IDC_SIZEWE,
        HTTOP | HTBOTTOM => IDC_SIZENS,
        HTTOPLEFT | HTBOTTOMRIGHT => IDC_SIZENWSE,
        HTTOPRIGHT | HTBOTTOMLEFT => IDC_SIZENESW,
        _ => IDC_ARROW,
    }
}

/// A move or resize the window is following itself, with the mouse captured, instead of the system's non-client loop.
#[derive(Clone, Copy)]
enum Gesture {
    Move { start: POINT, origin: (i32, i32) },
    Resize { edge: u32, last: POINT, rect: RECT },
}

struct MiniState {
    renderer: Renderer<Style>,
    post: Sender<News>,
    waker: Waker,
    scene: Option<Scene<Style>>,
    shown: Option<Scene<Style>>,
    hits: Vec<(Rect, Hit)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    width: f32,
    scale: f32,
    global_ui_scale: f32,
    content_h: f32,
    locked: bool,
    /// The pointer has been off the padlock since the window was locked.
    left_lock: bool,
    tracking: bool,
    refresh_text: bool,
    /// Milliseconds between two pictures of what moves on it; 0 = nothing does.
    every: u32,
    /// The invisible padlock-sized window that takes the padlock's clicks while locked.
    lock: Option<HWND>,
    /// Whether the window has said its frames go through `UpdateLayeredWindow`. Until the first frame is known,
    /// and whenever it does, non-client drags are followed here so Wine never activates the window on a caption
    /// click and then makes it managed below a full-screen game.
    own_gestures: bool,
    /// The drag or resize that has the mouse captured.
    gesture: Option<Gesture>,
}

impl MiniState {
    fn emit(&self, ev: MiniEvent) {
        if self.post.send(News::Mini(ev)).is_ok() {
            self.waker.wake();
        }
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().find(|(r, _)| r.contains(x, y)).map(|h| h.1)
    }

    fn is_lock_hit(&self, x: f32, y: f32) -> bool {
        self.hits.iter().any(|(r, h)| *h == Hit::Lock && r.contains(x, y))
    }

    /// Takes a proposed window rectangle from a drag of `edge` (a `WMSZ_*` code) and returns the rectangle the window
    /// should take.
    fn resize_to(&mut self, hwnd: HWND, edge: u32, rect: RECT) -> RECT {
        // SAFETY: a DPI query on our window.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
        let base = dpi * self.global_ui_scale;
        let (next_w, next_s, adjusted) = compute_mini_sizing(edge, rect, self.width, self.scale, self.content_h, base);
        let w_changed = (next_w - self.width).abs() > 0.25;
        let s_changed = (next_s - self.scale).abs() > 0.001;
        self.width = next_w;
        self.scale = next_s;
        if s_changed {
            self.renderer.set_ui_scale(self.global_ui_scale * next_s);
            self.shown = None;
        }
        if w_changed || s_changed {
            self.emit(MiniEvent::Sizing { width: next_w, scale: next_s });
        }
        adjusted
    }

    fn render_current(&mut self, hwnd: HWND) {
        let Some(scene) = self.scene.clone() else { return };
        let Ok(ready) = self.renderer.prepare(hwnd, self.refresh_text) else {
            return;
        };
        if !ready {
            self.shown = None;
            // SAFETY: one-shot retry after device loss on our own window.
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_RETRY, 32, None);
            }
            return;
        }
        self.own_gestures = self.renderer.layered();
        if self.refresh_text {
            self.refresh_text = false;
            self.shown = None;
        }
        if self.shown.as_ref() == Some(&scene) {
            return;
        }
        self.renderer.wait_frame();
        match self.renderer.render(&scene) {
            Ok(true) => {
                self.shown = Some(scene);
                // SAFETY: resets idle trim timer on our own window.
                unsafe {
                    let _ = SetTimer(Some(hwnd), TIMER_TRIM, 15_000, None);
                }
            }
            Ok(false) => {
                self.shown = None;
                // SAFETY: one-shot retry after device loss on our own window.
                unsafe {
                    let _ = SetTimer(Some(hwnd), TIMER_RETRY, 32, None);
                }
            }
            Err(_) => {}
        }
    }
}

pub(super) struct MiniWin {
    hwnd: HWND,
    lock: Option<HWND>,
    state: Rc<RefCell<MiniState>>,
}

impl MiniWin {
    /// Made where it was left, moved onto the nearest screen if that is gone; not shown yet. `size`: the width and height
    /// before `scale` and the program's own scale.
    pub(super) fn open(pos: Option<(i32, i32)>, size: (f32, f32), scale: f32, global_ui_scale: f32, post: Sender<News>, waker: Waker) -> Option<Self> {
        let (width, content_h) = size;
        let hwnd = create()?;
        let place = |dpi: u32| {
            let size = mini_pixel_size(width, content_h, dpi as f32 / 96.0 * global_ui_scale * scale);
            let (x, y) = clamp_mini_pos(pos, size, room(pos, size));
            // SAFETY: moves our own window, not shown yet.
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, size.0, size.1, SWP_NOACTIVATE);
                GetDpiForWindow(hwnd).max(96)
            }
        };
        // once to land on its screen, and again by that screen's scale
        place(place(96));

        let Ok(mut renderer) = Renderer::plain(hwnd) else {
            // SAFETY: destroys window we just created on renderer init failure.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return None;
        };
        renderer.set_translucent(true);
        renderer.set_ui_scale(global_ui_scale * scale);
        let lock = create_lock();

        let state = Rc::new(RefCell::new(MiniState {
            renderer,
            post,
            waker,
            scene: None,
            shown: None,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            width,
            scale,
            global_ui_scale,
            content_h,
            locked: false,
            left_lock: false,
            tracking: false,
            refresh_text: true,
            every: 0,
            lock,
            own_gestures: true,
            gesture: None,
        }));
        let raw = Rc::as_ptr(&state) as isize;
        // SAFETY: `MiniWin` keeps `state` alive and clears `GWLP_USERDATA` before drop/destroy.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw);
            if let Some(lock) = lock {
                SetWindowLongPtrW(lock, GWLP_USERDATA, raw);
            }
            let _ = SetTimer(Some(hwnd), TIMER_TOP, 1000, None);
        }
        Some(Self { hwnd, lock, state })
    }

    pub(super) fn show(&self, locked: bool) {
        // SAFETY: shows our own window, the game keeping the keyboard.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.on_top();
        self.set_locked(locked);
    }

    /// Above whatever else has been put on top.
    pub(super) fn on_top(&self) {
        // SAFETY: moves our own window.
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
        }
    }

    pub(super) fn set_locked(&self, locked: bool) {
        {
            let mut s = self.state.borrow_mut();
            s.locked = locked;
            if locked {
                s.pressed = None;
                s.left_lock = false;
            }
        }
        // SAFETY: updates click-through timer and extended style on our own window.
        unsafe {
            if locked {
                let _ = SetTimer(Some(self.hwnd), TIMER_THROUGH, 50, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_THROUGH);
            }
        }
        apply_through(self.hwnd, locked);
    }

    pub(super) fn set_global_scale(&self, global_ui_scale: f32) {
        let (width, scale, content_h) = {
            let mut s = self.state.borrow_mut();
            s.global_ui_scale = global_ui_scale;
            let eff_ui = global_ui_scale * s.scale;
            s.renderer.set_ui_scale(eff_ui);
            s.shown = None;
            (s.width, s.scale, s.content_h)
        };
        resize_keeping_origin(self.hwnd, width, content_h, global_ui_scale * scale);
    }

    pub(super) fn set_content_height(&self, content_h: f32) {
        let content_h = content_h.max(40.0);
        let (width, eff_ui) = {
            let mut s = self.state.borrow_mut();
            if (s.content_h - content_h).abs() < 0.25 {
                return;
            }
            s.content_h = content_h;
            s.shown = None;
            (s.width, s.global_ui_scale * s.scale)
        };
        resize_keeping_origin(self.hwnd, width, content_h, eff_ui);
    }

    pub(super) fn update(&self, scene: Scene<Style>, hits: Vec<(Rect, Hit)>, every: u32) {
        let prev = {
            let mut s = self.state.borrow_mut();
            let prev = s.every;
            s.scene = Some(scene);
            s.hits = hits;
            s.every = every;
            s.render_current(self.hwnd);
            prev
        };
        if every != prev {
            // SAFETY: starts/stops our window's own timer: 60 fps while the alert pulses or the padlock hops, a few ticks a second for a blink.
            unsafe {
                if every > 0 {
                    let _ = SetTimer(Some(self.hwnd), TIMER_ANIM, every, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
                }
            }
        }
    }

    pub(super) fn scale_now(&self) -> f32 {
        self.state.borrow().renderer.scale()
    }
}

impl Drop for MiniWin {
    fn drop(&mut self) {
        // SAFETY: detaches state pointer before destroying our own window so no late callback can touch freed memory.
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = KillTimer(Some(self.hwnd), TIMER_THROUGH);
                let _ = KillTimer(Some(self.hwnd), TIMER_TOP);
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
                let _ = KillTimer(Some(self.hwnd), TIMER_TRIM);
                let _ = KillTimer(Some(self.hwnd), TIMER_RETRY);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                if let Some(lock) = self.lock
                    && IsWindow(Some(lock)).as_bool()
                {
                    SetWindowLongPtrW(lock, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(lock);
                }
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// An unshown window of the class, at no place yet.
fn create() -> Option<HWND> {
    static REGISTER: Once = Once::new();
    // SAFETY: the class and the window are made from static strings, with the procedure below.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        REGISTER.call_once(|| {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(mini_wndproc), hInstance: instance, lpszClassName: CLASS, ..Default::default() });
        });
        // no WS_THICKFRAME: with it Windows 11 rounds the corners, adds a shadow, and snaps it to the screen's edges.
        // no WS_SYSMENU either: Wine's X11 driver then keeps the popup override-redirect (unmanaged), which KWin
        // puts in its overlay layer above an active fullscreen game. With WS_SYSMENU the popup becomes managed
        // and WS_EX_TOPMOST only reaches `_NET_WM_STATE_ABOVE`, which is below that fullscreen window.
        CreateWindowExW(WINDOW_EX_STYLE(BASE_EX), CLASS, w!("海猴通鉴 小窗"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).ok()
    }
}

/// An unshown, nearly invisible window exactly over the padlock. Not `WS_EX_TRANSPARENT`: while the mini window
/// itself is click-through, a click on the padlock still lands here, even when the game or another application
/// has the focus.
fn create_lock() -> Option<HWND> {
    static REGISTER: Once = Once::new();
    // SAFETY: the class and the window are made from static strings, with the procedure below.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        REGISTER.call_once(|| {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(lock_wndproc), hInstance: instance, lpszClassName: LOCK_CLASS, ..Default::default() });
        });
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0),
            LOCK_CLASS,
            w!("海猴通鉴 小窗锁"),
            // Unmanaged like the mini window, so KWin keeps it above an active fullscreen game too.
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
        .ok()?;
        // 1/255 opacity: invisible, but a layered window lets clicks through only where alpha is zero.
        if SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA).is_err() {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        Some(hwnd)
    }
}

extern "system" fn lock_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: standard Win32 message handling on our own tiny hit window.
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => return LRESULT(HTCLIENT as i32 as isize),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                with_state(hwnd, |s| {
                    if s.hover != Some(Hit::Lock) {
                        s.hover = Some(Hit::Lock);
                        s.emit(MiniEvent::Hover(Some(Hit::Lock)));
                    }
                });
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                with_state(hwnd, |s| {
                    if s.locked {
                        s.emit(MiniEvent::Click(Hit::Lock));
                    }
                });
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Keeps the padlock's hit window over the padlock while the mini window is locked, and hidden otherwise.
fn sync_lock_overlay(hwnd: HWND, s: &MiniState) {
    let Some(lock) = s.lock else { return };
    // SAFETY: queries the cursor and places our own overlay window; both windows outlive the state.
    unsafe {
        let visible = IsWindowVisible(lock).as_bool();
        let target = s
            .locked
            .then(|| s.hits.iter().find(|(_, h)| *h == Hit::Lock).map(|(r, _)| *r))
            .flatten()
            .map(|rect| {
                let scale = s.renderer.scale().max(0.25);
                let mut origin = POINT::default();
                let _ = ClientToScreen(hwnd, &mut origin);
                (
                    origin.x + (rect.x * scale).round() as i32,
                    origin.y + (rect.y * scale).round() as i32,
                    ((rect.w * scale).round() as i32).max(1),
                    ((rect.h * scale).round() as i32).max(1),
                )
            });
        let Some((x, y, w, h)) = target else {
            if visible {
                let _ = ShowWindow(lock, SW_HIDE);
            }
            return;
        };
        let mut cur = RECT::default();
        let _ = GetWindowRect(lock, &mut cur);
        if visible && (cur.left, cur.top, cur.right - cur.left, cur.bottom - cur.top) == (x, y, w, h) {
            return;
        }
        let flags = if visible { SWP_NOACTIVATE } else { SWP_NOACTIVATE | SWP_SHOWWINDOW };
        let _ = SetWindowPos(lock, Some(HWND_TOPMOST), x, y, w, h, flags);
    }
}

/// Where the window may be: all of the screen `pos` is nearest to, the taskbar's strip too, as a game without borders
/// covers it; with no place yet, the work area of the screen the big window is on.
fn room(pos: Option<(i32, i32)>, size: (i32, i32)) -> (i32, i32, i32, i32) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: questions about screens, with local structs.
    unsafe {
        let mon = match pos {
            Some((x, y)) => {
                let r = RECT { left: x, top: y, right: x + size.0.max(1), bottom: y + size.1.max(1) };
                MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST)
            }
            None => MonitorFromWindow(super::summon::window().unwrap_or_default(), MONITOR_DEFAULTTONEAREST),
        };
        let _ = GetMonitorInfoW(mon, &mut info);
    }
    let r = if pos.is_some() { info.rcMonitor } else { info.rcWork };
    (r.left, r.top, r.right, r.bottom)
}

fn resize_keeping_origin(hwnd: HWND, width: f32, content_h: f32, eff_ui_scale: f32) {
    // SAFETY: repositions/resizes our own window within its monitor without activating.
    unsafe {
        let mut cur = RECT::default();
        if GetWindowRect(hwnd, &mut cur).is_err() {
            return;
        }
        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let size = mini_pixel_size(width, content_h, dpi * eff_ui_scale);
        let pos = Some((cur.left, cur.top));
        let (x, y) = clamp_mini_pos(pos, size, room(pos, size));
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, size.0, size.1, SWP_NOACTIVATE);
    }
}

fn with_state<R>(hwnd: HWND, f: impl FnOnce(&mut MiniState) -> R) -> Option<R> {
    // SAFETY: pointer stored in GWLP_USERDATA is owned by `MiniWin` and cleared before drop.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<MiniState> };
    let cell = unsafe { ptr.as_ref() }?;
    let mut guard = cell.try_borrow_mut().ok()?;
    Some(f(&mut guard))
}

fn cursor_position() -> Option<POINT> {
    // SAFETY: reads the pointer position into a local.
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        Some(p)
    }
}

/// Starts following a non-client press of `hit` that the window handles itself.
fn begin_gesture(hwnd: HWND, hit: u32) -> Option<Gesture> {
    let start = cursor_position()?;
    // SAFETY: our window's rectangle into a local.
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    if hit == HTCAPTION {
        Some(Gesture::Move { start, origin: (rect.left, rect.top) })
    } else if sizing_edge(hit).is_some() {
        Some(Gesture::Resize { edge: hit, last: start, rect })
    } else {
        None
    }
}

/// Follows the captured gesture to the current pointer position.
fn drag_gesture(hwnd: HWND) {
    let Some(cur) = cursor_position() else { return };
    enum Change {
        Move(i32, i32),
        Resize(RECT),
    }
    let change = with_state(hwnd, |s| {
        let gesture = s.gesture?;
        match gesture {
            Gesture::Move { start, origin } => Some(Change::Move(origin.0 + cur.x - start.x, origin.1 + cur.y - start.y)),
            Gesture::Resize { edge, last, rect } => {
                let (dx, dy) = (cur.x - last.x, cur.y - last.y);
                if dx == 0 && dy == 0 {
                    return None;
                }
                let mut proposed = rect;
                match edge {
                    HTLEFT => proposed.left += dx,
                    HTRIGHT => proposed.right += dx,
                    HTTOP => proposed.top += dy,
                    HTBOTTOM => proposed.bottom += dy,
                    HTTOPLEFT => {
                        proposed.left += dx;
                        proposed.top += dy;
                    }
                    HTTOPRIGHT => {
                        proposed.right += dx;
                        proposed.top += dy;
                    }
                    HTBOTTOMLEFT => {
                        proposed.left += dx;
                        proposed.bottom += dy;
                    }
                    HTBOTTOMRIGHT => {
                        proposed.right += dx;
                        proposed.bottom += dy;
                    }
                    _ => return None,
                }
                let edge_wmsz = sizing_edge(edge)?;
                let adjusted = s.resize_to(hwnd, edge_wmsz, proposed);
                s.gesture = Some(Gesture::Resize { edge, last: cur, rect: adjusted });
                Some(Change::Resize(adjusted))
            }
        }
    })
    .flatten();
    if let Some(change) = change {
        // SAFETY: moves or resizes our own window without activating it.
        unsafe {
            match change {
                Change::Move(x, y) => {
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                }
                Change::Resize(r) => {
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
                }
            }
        }
    }
}

/// Finishes a drag or resize: redraws and remembers where the window ended.
fn settle_window(hwnd: HWND) {
    let mut r = RECT::default();
    // SAFETY: our window's rectangle into a local.
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
        with_state(hwnd, |s| {
            s.shown = None;
            s.render_current(hwnd);
            s.emit(MiniEvent::Settled((r.left, r.top)));
        });
    }
}

/// Interprets the `flags` field returned by `GetCursorInfo`: `Some(0)` means the cursor is hidden;
/// `None` (query failed) fails open as visible so the padlock never deadlocks.
fn cursor_hidden_from_flags(flags: Option<u32>) -> bool {
    flags == Some(0)
}

/// Whether the game hides the pointer, as it does while the view turns. One that cannot be asked about counts as shown,
/// so that the padlock always opens.
fn pointer_hidden() -> bool {
    let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: a question about the pointer, with a local struct.
    let flags = unsafe { GetCursorInfo(&mut c).ok().map(|()| c.flags.0) };
    cursor_hidden_from_flags(flags)
}

/// Whether a locked window's padlock accepts mouse input right now (without advancing `left_lock`).
fn locked_padlock_accepts(on_lock: bool, hidden: bool, left_lock: bool) -> bool {
    on_lock && left_lock && !hidden
}

/// Whether the padlock of a locked window takes the mouse. Not from a hidden pointer: that one goes on moving, and a shot
/// fired with it over the padlock unlocked the window (a player, 2026-12-25). Nor where the click that locked it left the
/// pointer, till it has been off the padlock once: the next shot would unlock it again.
fn padlock_answers(on_lock: bool, hidden: bool, left_lock: &mut bool) -> bool {
    *left_lock |= !on_lock;
    locked_padlock_accepts(on_lock, hidden, *left_lock)
}

/// Non-client hit-test result for a locked mini window and whether the click-through style should be refreshed immediately.
fn locked_nchittest(on_lock: bool, hidden: bool, left_lock: bool) -> (u32, bool) {
    if locked_padlock_accepts(on_lock, hidden, left_lock) {
        (HTCLIENT, false)
    } else {
        (HTTRANSPARENT as u32, true)
    }
}

/// Filters a hit-test result for client mouse messages when the mini window may be locked.
fn effective_hit(hit: Option<Hit>, locked: bool, hidden: bool, left_lock: bool) -> Option<Hit> {
    if locked {
        hit.filter(|h| *h == Hit::Lock && locked_padlock_accepts(true, hidden, left_lock))
    } else {
        hit
    }
}

/// Updates `pressed` on `WM_LBUTTONDOWN` and returns `(should_capture, sync_through)`.
fn mouse_down(pressed: &mut Option<Hit>, raw: Option<Hit>, locked: bool, hidden: bool, left_lock: bool) -> (bool, bool) {
    let hit = effective_hit(raw, locked, hidden, left_lock);
    *pressed = hit;
    let capture = !locked || hit.is_some();
    (capture, locked && !capture)
}

/// Resolves `pressed` on `WM_LBUTTONUP` and returns `(clicked, sync_through)`.
fn mouse_up(pressed: &mut Option<Hit>, raw: Option<Hit>, locked: bool, hidden: bool, left_lock: bool) -> (Option<Hit>, bool) {
    let hit = effective_hit(raw, locked, hidden, left_lock);
    let clicked = pressed.take().filter(|prev| Some(*prev) == hit);
    (clicked, locked && hit.is_none())
}

fn finish_click(hwnd: HWND, resolve: impl FnOnce() -> bool) -> bool {
    // ReleaseCapture can synchronously deliver WM_CAPTURECHANGED, which cancels a pending press.
    // Finish the click and drop the mutable state borrow before that message can run.
    let sync_through = resolve();
    // SAFETY: only release capture owned by this window on the calling thread.
    unsafe {
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
    }
    sync_through
}

fn apply_through(hwnd: HWND, locked: bool) {
    // SAFETY: queries cursor position and updates click-through ex-style on our own window.
    unsafe {
        let mut p = POINT::default();
        let mut r = RECT::default();
        let _ = GetCursorPos(&mut p);
        let _ = ScreenToClient(hwnd, &mut p);
        let _ = GetClientRect(hwnd, &mut r);
        let inside = PtInRect(&r, p).as_bool();
        let (answers, layered) = with_state(hwnd, |s| {
            let scale = s.renderer.scale().max(0.25);
            let on_lock = inside && s.is_lock_hit(p.x as f32 / scale, p.y as f32 / scale);
            let ans = padlock_answers(on_lock, pointer_hidden(), &mut s.left_lock);
            if locked && !ans && s.hover.take().is_some() {
                s.emit(MiniEvent::Hover(None));
            }
            sync_lock_overlay(hwnd, s);
            (ans, s.renderer.layered())
        })
        .unwrap_or_default();
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let new = through_style(old, locked && !answers && GetCapture() != hwnd, layered);
        if new != old {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new as isize);
        }
    }
}

extern "system" fn mini_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = || POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    // SAFETY: standard Win32 message handling on our own mini window.
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => return LRESULT(1),
            // in the game it is a salvo (public issue 29): it must call nothing up
            WM_NCLBUTTONDBLCLK => return LRESULT(0),
            // A caption or border press in the system's non-client loop activates the window, also under
            // `WS_EX_NOACTIVATE` on Wine, and that loop moves it with `SetWindowPos` lacking `SWP_NOACTIVATE`.
            // Wine would manage the window from then on and KWin would put it under a full-screen game.
            WM_NCLBUTTONDOWN => {
                if !with_state(hwnd, |s| s.own_gestures).unwrap_or(false) {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
                if let Some(gesture) = begin_gesture(hwnd, wp.0 as u32) {
                    with_state(hwnd, |s| s.gesture = Some(gesture));
                    SetCapture(hwnd);
                }
                return LRESULT(0);
            }
            // from outside only (a task killer's polite try): the program closes it by dropping `MiniWin`
            WM_CLOSE => {
                with_state(hwnd, |s| s.emit(MiniEvent::Click(Hit::MiniClose)));
                return LRESULT(0);
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                with_state(hwnd, |s| {
                    s.shown = None;
                    s.render_current(hwnd);
                });
                return LRESULT(0);
            }
            WM_SIZE => {
                with_state(hwnd, |s| {
                    s.shown = None;
                    s.render_current(hwnd);
                });
                return LRESULT(0);
            }
            WM_SIZING => {
                if let Some(rect) = (lp.0 as *mut RECT).as_mut() {
                    with_state(hwnd, |s| {
                        *rect = s.resize_to(hwnd, wp.0 as u32, *rect);
                    });
                    return LRESULT(1);
                }
            }
            WM_EXITSIZEMOVE => {
                settle_window(hwnd);
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let new_dpi = ((wp.0 >> 16) as u16).max(96) as f32 / 96.0;
                if let Some(suggested) = (lp.0 as *const RECT).as_ref() {
                    let target = with_state(hwnd, |s| {
                        s.refresh_text = true;
                        s.shown = None;
                        mini_pixel_size(s.width, s.content_h, new_dpi * s.global_ui_scale * s.scale)
                    });
                    if let Some((pw, ph)) = target {
                        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), suggested.left, suggested.top, pw, ph, SWP_NOACTIVATE);
                    }
                }
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                with_state(hwnd, |s| {
                    s.refresh_text = true;
                    s.shown = None;
                    s.render_current(hwnd);
                });
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_NCHITTEST => {
                let mut p = point();
                let _ = ScreenToClient(hwnd, &mut p);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                let border = (RESIZE_BORDER_DIP * dpi).round().clamp(5.0, 12.0) as i32;
                let (ht, sync_through) = with_state(hwnd, |s| {
                    let scale = s.renderer.scale().max(0.25);
                    let (dx, dy) = (p.x as f32 / scale, p.y as f32 / scale);
                    if s.locked {
                        return locked_nchittest(s.is_lock_hit(dx, dy), pointer_hidden(), s.left_lock);
                    }
                    if let Some(edge_ht) = border_hit(p.x, p.y, client.right, client.bottom, border) {
                        return (edge_ht, false);
                    }
                    (if s.hit_at(dx, dy).is_some() { HTCLIENT } else { HTCAPTION }, false)
                })
                .unwrap_or((HTCLIENT, false));
                if sync_through {
                    apply_through(hwnd, true);
                }
                return LRESULT(ht as i32 as isize);
            }
            WM_MOUSEMOVE => {
                if with_state(hwnd, |s| s.gesture.is_some()).unwrap_or(false) {
                    drag_gesture(hwnd);
                    return LRESULT(0);
                }
                let p = point();
                let sync_through = with_state(hwnd, |s| {
                    if !std::mem::replace(&mut s.tracking, true) {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        });
                    }
                    let scale = s.renderer.scale().max(0.25);
                    let hidden = s.locked && pointer_hidden();
                    let raw = s.hit_at(p.x as f32 / scale, p.y as f32 / scale);
                    let hit = effective_hit(raw, s.locked, hidden, s.left_lock);
                    if hit != s.hover {
                        s.hover = hit;
                        s.emit(MiniEvent::Hover(hit));
                    }
                    s.locked && hit.is_none()
                })
                .unwrap_or(false);
                if sync_through {
                    apply_through(hwnd, true);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                with_state(hwnd, |s| {
                    s.tracking = false;
                    if s.hover.take().is_some() {
                        s.emit(MiniEvent::Hover(None));
                    }
                });
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let p = point();
                let (capture, sync_through) = with_state(hwnd, |s| {
                    let scale = s.renderer.scale().max(0.25);
                    let hidden = s.locked && pointer_hidden();
                    let raw = s.hit_at(p.x as f32 / scale, p.y as f32 / scale);
                    let (capture, sync_through) = mouse_down(&mut s.pressed, raw, s.locked, hidden, s.left_lock);
                    if sync_through && s.hover.take().is_some() {
                        s.emit(MiniEvent::Hover(None));
                    }
                    (capture, sync_through)
                })
                .unwrap_or((false, false));
                if capture {
                    SetCapture(hwnd);
                } else if sync_through {
                    if GetCapture() == hwnd {
                        let _ = ReleaseCapture();
                    }
                    apply_through(hwnd, true);
                }
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => {
                let lost_gesture = with_state(hwnd, |s| {
                    s.pressed = None;
                    s.gesture.take().is_some()
                })
                .unwrap_or(false);
                if lost_gesture {
                    settle_window(hwnd);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if with_state(hwnd, |s| s.gesture.take().is_some()).unwrap_or(false) {
                    let _ = ReleaseCapture();
                    settle_window(hwnd);
                    return LRESULT(0);
                }
                let p = point();
                let sync_through = finish_click(hwnd, || {
                    with_state(hwnd, |s| {
                        let scale = s.renderer.scale().max(0.25);
                        let hidden = s.locked && pointer_hidden();
                        let raw = s.hit_at(p.x as f32 / scale, p.y as f32 / scale);
                        let (clicked, sync_through) = mouse_up(&mut s.pressed, raw, s.locked, hidden, s.left_lock);
                        if let Some(hit) = clicked {
                            s.emit(MiniEvent::Click(hit));
                        }
                        if sync_through && s.hover.take().is_some() {
                            s.emit(MiniEvent::Hover(None));
                        }
                        sync_through
                    })
                    .unwrap_or(false)
                });
                if sync_through {
                    apply_through(hwnd, true);
                }
                return LRESULT(0);
            }
            WM_SETCURSOR if lp.0 as u16 as u32 == HTCLIENT => {
                let cursor = with_state(hwnd, |s| match s.gesture {
                    Some(Gesture::Resize { edge, .. }) => sizing_cursor(edge),
                    Some(Gesture::Move { .. }) | None => {
                        if s.hover.is_some() {
                            IDC_HAND
                        } else {
                            IDC_ARROW
                        }
                    }
                })
                .unwrap_or(IDC_ARROW);
                SetCursor(LoadCursorW(None, cursor).ok());
                return LRESULT(1);
            }
            WM_TIMER if wp.0 == TIMER_THROUGH => {
                apply_through(hwnd, true);
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_TOP => {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
                with_state(hwnd, |s| s.emit(MiniEvent::Poll));
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_ANIM => {
                with_state(hwnd, |s| s.emit(MiniEvent::Tick));
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_TRIM => {
                let _ = KillTimer(Some(hwnd), TIMER_TRIM);
                with_state(hwnd, |s| {
                    let _ = s.renderer.trim();
                });
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == TIMER_RETRY => {
                let _ = KillTimer(Some(hwnd), TIMER_RETRY);
                with_state(hwnd, |s| s.render_current(hwnd));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A player, 2026-12-25: "我小窗一直锁着的，但是打着打着不知道为啥就会点到解锁".
    #[test]
    fn mouse_up_resolves_the_click_before_releasing_capture() {
        let hwnd = create().unwrap();
        // SAFETY: both hidden windows live on this thread and are destroyed here.
        unsafe {
            let other = create().unwrap();
            SetCapture(hwnd);
            let held = finish_click(hwnd, || GetCapture() == hwnd);
            let released = GetCapture() != hwnd;
            SetCapture(other);
            finish_click(hwnd, || false);
            let retained = GetCapture() == other;
            let _ = ReleaseCapture();
            DestroyWindow(other).unwrap();
            DestroyWindow(hwnd).unwrap();
            assert!(held, "WM_CAPTURECHANGED clears the pending press");
            assert!(released && retained);
        }
    }

    #[test]
    fn a_shot_does_not_open_the_padlock() {
        // the view turns, the hidden pointer drifts onto the padlock: the shot is the game's
        let mut left = false;
        assert!(!padlock_answers(false, true, &mut left));
        assert!(!padlock_answers(true, true, &mut left));
        // shown again where it is (Ctrl held): now the padlock opens
        assert!(padlock_answers(true, false, &mut left));

        // just locked, the pointer still on it: only after it has been elsewhere
        let mut left = false;
        assert!(!padlock_answers(true, false, &mut left));
        assert!(!padlock_answers(true, false, &mut left));
        assert!(!padlock_answers(false, false, &mut left));
        assert!(padlock_answers(true, false, &mut left));
    }

    #[test]
    fn cursor_hidden_fails_open_when_query_fails() {
        assert!(cursor_hidden_from_flags(Some(0)));
        assert!(!cursor_hidden_from_flags(Some(CURSOR_SHOWING.0)));
        assert!(!cursor_hidden_from_flags(None));
    }

    /// Regression [M-6]: cursor hides and fires within the 50ms timer window after hovering the padlock.
    #[test]
    fn locked_messages_recheck_hidden_pointer_and_left_lock() {
        // Hidden cursor on padlock even with left_lock=true: nchittest rejects & requests THROUGH refresh,
        // lbuttondown refuses capture & does not arm pressed, lbuttonup never emits Click(Hit::Lock).
        let (ht, sync) = locked_nchittest(true, true, true);
        assert_eq!((ht as i32, sync), (HTTRANSPARENT, true));
        let mut pressed = None;
        assert_eq!(mouse_down(&mut pressed, Some(Hit::Lock), true, true, true), (false, true));
        assert_eq!(pressed, None);
        assert_eq!(mouse_up(&mut pressed, Some(Hit::Lock), true, true, true), (None, true));

        // Cursor was visible on down, then hid before up: pressed is cleared without unlocking.
        let mut pressed = None;
        assert_eq!(mouse_down(&mut pressed, Some(Hit::Lock), true, false, true), (true, false));
        assert_eq!(pressed, Some(Hit::Lock));
        assert_eq!(mouse_up(&mut pressed, Some(Hit::Lock), true, true, true), (None, true));
        assert_eq!(pressed, None);
        // Subsequent release with visible cursor does not replay the cleared press.
        assert_eq!(mouse_up(&mut pressed, Some(Hit::Lock), true, false, true), (None, false));

        // Just locked (left_lock=false): even a visible cursor over the padlock cannot hit or click it.
        let (ht, sync) = locked_nchittest(true, false, false);
        assert_eq!((ht as i32, sync), (HTTRANSPARENT, true));
        let mut pressed = None;
        assert_eq!(mouse_down(&mut pressed, Some(Hit::Lock), true, false, false), (false, true));
        assert_eq!(pressed, None);
        assert_eq!(mouse_up(&mut pressed, Some(Hit::Lock), true, false, false), (None, true));

        // Non-lock hits while locked are rejected and trigger THROUGH sync.
        let mut pressed = None;
        assert_eq!(effective_hit(Some(Hit::MiniClose), true, false, true), None);
        assert_eq!(mouse_down(&mut pressed, Some(Hit::MiniClose), true, false, true), (false, true));
        assert_eq!(mouse_up(&mut pressed, Some(Hit::MiniClose), true, false, true), (None, true));

        // Legitimate unlock: locked, cursor visible (or GetCursorInfo failed -> fail-open false), left_lock=true.
        let (ht, sync) = locked_nchittest(true, false, true);
        assert_eq!((ht, sync), (HTCLIENT, false));
        let mut pressed = None;
        assert_eq!(mouse_down(&mut pressed, Some(Hit::Lock), true, false, true), (true, false));
        assert_eq!(mouse_up(&mut pressed, Some(Hit::Lock), true, false, true), (Some(Hit::Lock), false));

        // Unlocked window keeps normal hit and click behavior regardless of left_lock.
        let mut pressed = None;
        assert_eq!(mouse_down(&mut pressed, Some(Hit::MiniClose), false, false, false), (true, false));
        assert_eq!(mouse_up(&mut pressed, Some(Hit::MiniClose), false, false, false), (Some(Hit::MiniClose), false));
    }

    #[test]
    fn clamp_mini_pos_keeps_window_inside_work_area_and_recovers_offscreen_monitor() {
        let work = (0, 0, 1920, 1040);
        assert_eq!(clamp_mini_pos(Some((400, 200)), (260, 174), work), (400, 200));
        // Unplugged secondary monitor on the right or far left gets clamped back inside visible work area.
        assert_eq!(clamp_mini_pos(Some((2500, 1400)), (260, 174), work), (1660, 866));
        assert_eq!(clamp_mini_pos(Some((-800, -100)), (260, 174), work), (0, 0));
        // Negative-coordinate secondary monitor (left of primary) works when its own work area is passed.
        let left_mon = (-1920, 0, 0, 1040);
        assert_eq!(clamp_mini_pos(Some((-1800, 100)), (260, 174), left_mon), (-1800, 100));
        // Default placement when no saved position exists.
        assert_eq!(clamp_mini_pos(None, (260, 174), work), (40, 40));
    }

    /// Over a borderless game the strip where the taskbar would be is part of the screen: left there, it stays there.
    /// (Says nothing on a machine whose taskbar hides itself or is not at the bottom.)
    #[test]
    fn a_place_over_the_taskbar_is_kept() {
        let size = (260, 174);
        // SAFETY: questions about the main screen, which starts at 0, 0.
        let pos = unsafe { (GetSystemMetrics(SM_CXSCREEN) - size.0, GetSystemMetrics(SM_CYSCREEN) - size.1) };
        assert_eq!(clamp_mini_pos(Some(pos), size, room(Some(pos), size)), pos);
    }

    #[test]
    fn compute_mini_sizing_horizontal_changes_width_only_and_clamps() {
        let content_h = 174.0;
        let base_scale = 1.0;
        let cur_w = 260.0;
        let cur_s = 1.0;

        // Dragging right edge wider adjusts width only, keeping scale and height fixed.
        let rect = RECT { left: 100, top: 50, right: 480, bottom: 260 };
        let (nw, ns, out) = compute_mini_sizing(WMSZ_RIGHT, rect, cur_w, cur_s, content_h, base_scale);
        assert!((nw - 380.0).abs() < 0.01);
        assert!((ns - 1.0).abs() < 0.001);
        assert_eq!((out.left, out.top, out.right, out.bottom), (100, 50, 480, 224));

        // Dragging left edge below MINI_MIN_W clamps and anchors right edge.
        let rect = RECT { left: 350, top: 50, right: 400, bottom: 224 };
        let (nw, ns, out) = compute_mini_sizing(WMSZ_LEFT, rect, cur_w, cur_s, content_h, base_scale);
        assert!((nw - MINI_MIN_W).abs() < 0.01);
        assert!((ns - 1.0).abs() < 0.001);
        assert_eq!(out.right, 400);
        assert_eq!(out.right - out.left, MINI_MIN_W as i32);

        // Dragging right edge past MINI_MAX_W clamps.
        let rect = RECT { left: 100, top: 50, right: 1200, bottom: 224 };
        let (nw, _, out) = compute_mini_sizing(WMSZ_RIGHT, rect, cur_w, cur_s, content_h, base_scale);
        assert!((nw - MINI_MAX_W).abs() < 0.01);
        assert_eq!(out.right - out.left, MINI_MAX_W as i32);
    }

    #[test]
    fn compute_mini_sizing_vertical_and_corner_scale_proportionally_and_anchor_opposite() {
        let content_h = 174.0;
        let base_scale = 1.0;
        let cur_w = 260.0;
        let cur_s = 1.0;

        // Bottom edge drag to 1.5x height scales both width and height by 1.5x, anchoring top-left.
        let rect = RECT { left: 100, top: 50, right: 360, bottom: 50 + 261 };
        let (nw, ns, out) = compute_mini_sizing(WMSZ_BOTTOM, rect, cur_w, cur_s, content_h, base_scale);
        assert!((nw - cur_w).abs() < 0.01);
        assert!((ns - 1.5).abs() < 0.01);
        assert_eq!((out.left, out.top, out.right - out.left, out.bottom - out.top), (100, 50, 390, 261));

        // Top-left corner drag anchors bottom-right and clamps to MINI_MIN_SCALE.
        let rect = RECT { left: 300, top: 200, right: 360, bottom: 224 };
        let (nw, ns, out) = compute_mini_sizing(WMSZ_TOPLEFT, rect, cur_w, cur_s, content_h, base_scale);
        assert!((nw - cur_w).abs() < 0.01);
        assert!((ns - MINI_MIN_SCALE).abs() < 0.001);
        assert_eq!((out.right, out.bottom), (360, 224));

        // Bottom-right corner drag past MINI_MAX_SCALE clamps cleanly and anchors top-left.
        let rect = RECT { left: 10, top: 20, right: 900, bottom: 900 };
        let (_, ns, out) = compute_mini_sizing(WMSZ_BOTTOMRIGHT, rect, cur_w, cur_s, content_h, base_scale);
        assert!((ns - MINI_MAX_SCALE).abs() < 0.001);
        assert_eq!((out.left, out.top), (10, 20));
        assert_eq!((out.right - out.left, out.bottom - out.top), mini_pixel_size(cur_w, content_h, MINI_MAX_SCALE));
    }

    /// The mouse held still off the diagonal, the system asking again and again: the size went from the width's to the
    /// height's and back at every question (user, 2026-12-24: "小窗缩放的时候光速频繁抖动").
    #[test]
    fn a_corner_held_still_leaves_the_size_still() {
        for edge in [WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT] {
            for (w, h) in [(340, 190), (270, 240), (200, 170), (240, 130)] {
                let ask = |scale| {
                    let (_, s, out) = compute_mini_sizing(edge, RECT { left: 100, top: 50, right: 100 + w, bottom: 50 + h }, 260.0, scale, 174.0, 1.0);
                    (s, (out.right - out.left, out.bottom - out.top))
                };
                let (scale, size) = ask(1.0);
                assert_eq!(ask(scale), (scale, size), "{edge} {w} x {h}");
                // a mouse a pixel further moves the window by about a pixel, not from one side's size to the other's
                let (_, _, on) = compute_mini_sizing(edge, RECT { left: 100, top: 50, right: 101 + w, bottom: 50 + h }, 260.0, scale, 174.0, 1.0);
                assert!((on.right - on.left - size.0).abs() <= 2, "{edge} {w} x {h}");
            }
        }
    }

    #[test]
    fn border_hit_detects_all_eight_edges_and_corners() {
        let (w, h, b) = (260, 174, 6);
        assert_eq!(border_hit(0, 0, w, h, b), Some(HTTOPLEFT));
        assert_eq!(border_hit(w - 1, 0, w, h, b), Some(HTTOPRIGHT));
        assert_eq!(border_hit(0, h - 1, w, h, b), Some(HTBOTTOMLEFT));
        assert_eq!(border_hit(w - 1, h - 1, w, h, b), Some(HTBOTTOMRIGHT));
        assert_eq!(border_hit(2, 80, w, h, b), Some(HTLEFT));
        assert_eq!(border_hit(w - 2, 80, w, h, b), Some(HTRIGHT));
        assert_eq!(border_hit(120, 2, w, h, b), Some(HTTOP));
        assert_eq!(border_hit(120, h - 2, w, h, b), Some(HTBOTTOM));
        assert_eq!(border_hit(120, 80, w, h, b), None);
    }

    /// No frame, so that Windows 11 neither rounds it nor snaps it, and a click on it leaves the keyboard with the game.
    #[test]
    fn the_real_window_is_all_client_area_and_takes_no_focus() {
        let hwnd = create().unwrap();
        // SAFETY: our own window, destroyed before returning.
        unsafe {
            SetWindowPos(hwnd, Some(HWND_TOPMOST), 40, 40, 260, 174, SWP_NOACTIVATE).unwrap();
            let (mut wr, mut cr) = (RECT::default(), RECT::default());
            GetWindowRect(hwnd, &mut wr).unwrap();
            GetClientRect(hwnd, &mut cr).unwrap();
            assert_eq!((wr.right - wr.left, wr.bottom - wr.top), (cr.right, cr.bottom));
            assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0), 0);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_eq!(ex & BASE_EX, BASE_EX);
            assert_eq!(mini_wndproc(hwnd, WM_MOUSEACTIVATE, WPARAM(0), LPARAM(0)).0, MA_NOACTIVATE as isize);
            DestroyWindow(hwnd).unwrap();
        }
    }

    #[test]
    fn hardware_switch_repaints_the_same_locked_mini_scene() {
        let (post, _news) = std::sync::mpsc::channel();
        // SAFETY: the null waker has no window to wake; this test only draws.
        let waker = unsafe { std::mem::transmute::<isize, Waker>(0) };
        let win = MiniWin::open(Some((40, 40)), MINI, 1.0, 1.0, post, waker).unwrap();
        win.set_locked(true);
        let scene = Scene { height: MINI.1, items: Vec::new() };
        win.update(scene.clone(), vec![], 0);
        let available = win.state.borrow().renderer.is_hardware_accelerated();
        for enabled in [false, true] {
            kit::renderer::set_hardware_acceleration(enabled);
            win.update(scene.clone(), vec![], 0);
            assert!(win.state.borrow().shown.is_none());
            mini_wndproc(win.hwnd, WM_TIMER, WPARAM(TIMER_RETRY), LPARAM(0));
            let state = win.state.borrow();
            assert!(state.locked && state.shown.as_ref() == Some(&scene));
            assert_eq!(state.renderer.is_hardware_accelerated(), enabled && available);
        }
    }

    /// Public issue 29 (2026-12-28): a double click is a salvo in the game, and one fired with the pointer over the
    /// unlocked mini window called the big window up over the game, which then took the next shots.
    #[test]
    fn a_salvo_over_the_unlocked_window_calls_nothing_up() {
        let (post, news) = std::sync::mpsc::channel();
        // SAFETY: a waker is a window's handle and nothing else; one of no window wakes nothing.
        let waker = unsafe { std::mem::transmute::<isize, Waker>(0) };
        let win = MiniWin::open(Some((40, 40)), MINI, 1.0, 1.0, post, waker).unwrap();
        let ground = LPARAM((120 << 16) | 100);
        mini_wndproc(win.hwnd, WM_NCLBUTTONDBLCLK, WPARAM(HTCAPTION as usize), ground);
        assert!(news.try_recv().is_err(), "the double click was passed on to the program");
    }

    /// OBS leaves tool windows out of its list, names the others by their titles, and picks how to capture by the class
    /// (user, 2026-12-24: "小窗无法被obs捕获", then a black picture under 自动).
    #[test]
    fn obs_lists_the_window_and_gets_its_picture() {
        let hwnd = create().unwrap();
        // SAFETY: our own window, destroyed before returning.
        unsafe {
            for locked in [false, true] {
                apply_through(hwnd, locked);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0, 0, "locked: {locked}");
            }
            assert!(GetWindowTextLengthW(hwnd) > 0);
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, &mut class) as usize;
            assert!(String::from_utf16_lossy(&class[..n]).contains("Chrome"));
            DestroyWindow(hwnd).unwrap();
        }
    }
}
