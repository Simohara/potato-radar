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
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow, PtInRect, ScreenToClient, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// OBS's 自动 takes a window whose class has "Chrome" in it by Windows Graphics Capture; any other by BitBlt, which gets
/// only black from a window without a redirection bitmap. It then finds the window again by its title alone: keep that fixed.
const CLASS: PCWSTR = w!("PotatoRadarMiniChromeless");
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

/// The place the player picked can be below the top of the expanded window.
/// Keep it in screen pixels, like Saved::mini_pos, across automatic size changes.
#[derive(Clone, Copy)]
struct MiniPlacement {
    origin: (i32, i32),
    drag_from: Option<(i32, i32)>,
    fit_on_release: bool,
}

impl MiniPlacement {
    fn new(origin: (i32, i32)) -> Self {
        Self { origin, drag_from: None, fit_on_release: false }
    }

    fn finish_drag(&mut self, at: (i32, i32)) -> (i32, i32) {
        // A caption click or a resize at the right edge need not move the window.
        if self.drag_from.take().is_some_and(|from| from != at) {
            self.origin = at;
        }
        self.origin
    }

    fn fit(self, before: RECT, size: (i32, i32), screen: impl FnOnce(RECT) -> (i32, i32, i32, i32)) -> (i32, i32) {
        // The new rectangle might fall mostly on a second screen below this one.
        clamp_mini_pos(Some(self.origin), size, screen(before))
    }
}

/// At startup there is no previous rectangle. The saved corner alone locates the screen.
fn corner((x, y): (i32, i32)) -> RECT {
    RECT { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) }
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

struct MiniState {
    renderer: Renderer<Style>,
    placement: MiniPlacement,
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
    state: Rc<RefCell<MiniState>>,
}

impl MiniWin {
    /// Made where it was left, moved onto the nearest screen if that is gone; not shown yet. `size`: the width and height
    /// before `scale` and the program's own scale.
    pub(super) fn open(pos: Option<(i32, i32)>, size: (f32, f32), scale: f32, global_ui_scale: f32, post: Sender<News>, waker: Waker) -> Option<Self> {
        let (width, content_h) = size;
        let hwnd = create()?;
        let bounds = room(pos.map(corner));
        let place = |dpi: u32| {
            let size = mini_pixel_size(width, content_h, dpi as f32 / 96.0 * global_ui_scale * scale);
            let (x, y) = clamp_mini_pos(pos, size, bounds);
            // SAFETY: moves our own window, not shown yet.
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, size.0, size.1, SWP_NOACTIVATE);
                ((x, y), GetDpiForWindow(hwnd).max(96))
            }
        };
        // once to land on its screen, and again by that screen's scale
        let (at, _) = place(place(96).1);

        let Ok(mut renderer) = Renderer::plain(hwnd) else {
            // SAFETY: destroys window we just created on renderer init failure.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return None;
        };
        renderer.set_translucent(true);
        renderer.set_ui_scale(global_ui_scale * scale);

        let state = Rc::new(RefCell::new(MiniState {
            renderer,
            placement: MiniPlacement::new(pos.unwrap_or(at)),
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
        }));
        let raw = Rc::as_ptr(&state) as isize;
        // SAFETY: `MiniWin` keeps `state` alive and clears `GWLP_USERDATA` before drop/destroy.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw);
            let _ = SetTimer(Some(hwnd), TIMER_TOP, 1000, None);
        }
        Some(Self { hwnd, state })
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
        {
            let mut s = self.state.borrow_mut();
            s.global_ui_scale = global_ui_scale;
            let eff_ui = global_ui_scale * s.scale;
            s.renderer.set_ui_scale(eff_ui);
            s.shown = None;
        }
        resize_keeping_origin(self.hwnd, None);
    }

    pub(super) fn set_content_height(&self, content_h: f32) {
        let content_h = content_h.max(40.0);
        {
            let mut s = self.state.borrow_mut();
            if (s.content_h - content_h).abs() < 0.25 {
                return;
            }
            s.content_h = content_h;
            s.shown = None;
        }
        resize_keeping_origin(self.hwnd, None);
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
        // no WS_THICKFRAME: with it Windows 11 rounds the corners, adds a shadow, and snaps it to the screen's edges
        CreateWindowExW(WINDOW_EX_STYLE(BASE_EX), CLASS, w!("海猴通鉴 小窗"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).ok()
    }
}

/// Where the window may be: all of the screen `before` is nearest to, the taskbar's strip too, as a game without borders
/// covers it; with no place yet, the work area of the screen the big window is on.
fn room(before: Option<RECT>) -> (i32, i32, i32, i32) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: questions about screens, with local structs.
    unsafe {
        let mon = match before {
            Some(r) => MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(super::summon::window().unwrap_or_default(), MONITOR_DEFAULTTONEAREST),
        };
        let _ = GetMonitorInfoW(mon, &mut info);
    }
    let r = if before.is_some() { info.rcMonitor } else { info.rcWork };
    (r.left, r.top, r.right, r.bottom)
}

fn resize_keeping_origin(hwnd: HWND, dpi_change: Option<(f32, RECT)>) {
    // Release the borrow before SetWindowPos can synchronously send WM_SIZE.
    let Some((placement, width, content_h, scale)) = with_state(hwnd, |s| {
        // Defer a roster/settlement resize while the player has hold of the window.
        if s.placement.drag_from.is_some() && dpi_change.is_none() {
            s.placement.fit_on_release = true;
            return None;
        }
        Some((s.placement, s.width, s.content_h, s.global_ui_scale * s.scale))
    }).flatten() else { return };
    // SAFETY: repositions/resizes our own window within its monitor without activating.
    unsafe {
        let mut cur = RECT::default();
        if GetWindowRect(hwnd, &mut cur).is_err() {
            return;
        }
        let (dpi, suggested) = dpi_change.unwrap_or_else(|| (GetDpiForWindow(hwnd).max(96) as f32 / 96.0, cur));
        let size = mini_pixel_size(width, content_h, dpi * scale);
        let (x, y) = if placement.drag_from.is_some() {
            // Follow the pointer across monitors, including Windows' DPI correction.
            (suggested.left, suggested.top)
        } else {
            placement.fit(cur, size, |r| room(Some(r)))
        };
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
                let edge = wp.0 as u32;
                if let Some(rect) = (lp.0 as *mut RECT).as_mut() {
                    with_state(hwnd, |s| {
                        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                        let base = dpi * s.global_ui_scale;
                        let (next_w, next_s, adjusted) = compute_mini_sizing(edge, *rect, s.width, s.scale, s.content_h, base);
                        *rect = adjusted;
                        let w_changed = (next_w - s.width).abs() > 0.25;
                        let s_changed = (next_s - s.scale).abs() > 0.001;
                        s.width = next_w;
                        s.scale = next_s;
                        if s_changed {
                            s.renderer.set_ui_scale(s.global_ui_scale * next_s);
                            s.shown = None;
                        }
                        if w_changed || s_changed {
                            s.emit(MiniEvent::Sizing { width: next_w, scale: next_s });
                        }
                    });
                    return LRESULT(1);
                }
            }
            WM_ENTERSIZEMOVE => {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() {
                    with_state(hwnd, |s| s.placement.drag_from = Some((r.left, r.top)));
                }
                return LRESULT(0);
            }
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                let got = GetWindowRect(hwnd, &mut r).is_ok();
                let fit = with_state(hwnd, |s| {
                    if got {
                        s.shown = None;
                        s.render_current(hwnd);
                        let origin = s.placement.finish_drag((r.left, r.top));
                        s.emit(MiniEvent::Settled(origin));
                    } else {
                        s.placement.drag_from = None;
                    }
                    std::mem::take(&mut s.placement.fit_on_release)
                });
                if fit == Some(true) {
                    resize_keeping_origin(hwnd, None);
                }
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let new_dpi = ((wp.0 >> 16) as u16).max(96) as f32 / 96.0;
                if let Some(suggested) = (lp.0 as *const RECT).as_ref() {
                    with_state(hwnd, |s| {
                        s.refresh_text = true;
                        s.shown = None;
                    });
                    resize_keeping_origin(hwnd, Some((new_dpi, *suggested)));
                }
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if msg == WM_DISPLAYCHANGE {
                    resize_keeping_origin(hwnd, None);
                }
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
                with_state(hwnd, |s| {
                    s.pressed = None;
                });
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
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
                let hand = with_state(hwnd, |s| s.hover.is_some()).unwrap_or(false);
                SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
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

    #[test]
    fn mini_returns_to_the_bottom_until_dragged_elsewhere() {
        let screen = |_: RECT| (0, 0, 1920, 1080);
        let mut place = MiniPlacement::new((40, 1028));
        let head = RECT { left: 40, top: 1028, right: 300, bottom: 1080 };
        let full = RECT { top: 878, ..head };
        assert_eq!(place.fit(head, (260, 202), screen), (40, 878));
        // No movement during a caption click: keep the original, not the clamped corner.
        place.drag_from = Some((40, 878));
        assert_eq!(place.finish_drag((40, 878)), (40, 1028));
        assert_eq!(place.fit(full, (260, 52), screen), (40, 1028));
        // A real drag during the battle replaces it, even before the window folds.
        place.drag_from = Some((40, 878));
        assert_eq!(place.finish_drag((400, 500)), (400, 500));
        assert_eq!(place.fit(RECT { left: 400, top: 500, right: 660, bottom: 702 }, (260, 52), screen), (400, 500));
    }

    #[test]
    fn mini_expands_on_the_upper_monitor_even_when_more_of_it_would_land_below() {
        // MonitorFromRect chooses the largest intersection. Both screens have the same width.
        let upper = (0, 0, 1920, 1080);
        let lower = (0, 1080, 1920, 2160);
        let screen = |r: RECT| {
            let overlap = |top: i32, bottom: i32| (r.bottom.min(bottom) - r.top.max(top)).max(0);
            if overlap(1080, 2160) > overlap(0, 1080) { lower } else { upper }
        };
        let mut place = MiniPlacement::new((40, 1028));
        let head = RECT { left: 40, top: 1028, right: 300, bottom: 1080 };
        assert_eq!(screen(RECT { bottom: 1230, ..head }), lower); // old choice: 150 pixels below, 52 above
        assert_eq!(screen(corner(place.origin)), upper); // reopening during battle
        assert_eq!(place.fit(head, (260, 202), screen), (40, 878));
        assert_eq!(place.fit(RECT { top: 878, ..head }, (260, 52), screen), (40, 1028));
        // After dragging onto the 150% screen below, expand and fold there.
        place.drag_from = Some(place.origin);
        place.finish_drag((60, 2082));
        let head = RECT { left: 60, top: 2082, right: 450, bottom: 2160 };
        assert_eq!(place.fit(head, mini_pixel_size(260.0, 202.0, 1.5), screen), (60, 1857));
        assert_eq!(place.fit(RECT { top: 1857, ..head }, (390, 78), screen), (60, 2082));
        // A disconnected screen must not strand the window.
        assert_eq!(place.fit(head, (260, 52), |_| upper), (60, 1028));
    }

    #[test]
    fn mini_hidden_window_folds_back_after_a_roster_arrives_during_a_drag() {
        let (post, _) = std::sync::mpsc::channel();
        // SAFETY: no window to wake. Read only our own unshown mini window.
        let waker = unsafe { std::mem::transmute::<isize, Waker>(0) };
        let bottom = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let win = MiniWin::open(Some((40, bottom - 52)), (260.0, 52.0), 1.0, 1.0, post, waker).unwrap();
        let rect = || {
            let mut r = RECT::default();
            unsafe { GetWindowRect(win.hwnd, &mut r).unwrap() };
            (r.left, r.top, r.right, r.bottom)
        };
        let head = rect();
        assert_eq!(head.3, bottom);
        mini_wndproc(win.hwnd, WM_ENTERSIZEMOVE, WPARAM(0), LPARAM(0));
        win.set_content_height(202.0);
        assert_eq!(rect(), head);
        mini_wndproc(win.hwnd, WM_EXITSIZEMOVE, WPARAM(0), LPARAM(0));
        let full = rect();
        assert!(full.1 < head.1 && full.3 == bottom);
        win.set_content_height(52.0);
        assert_eq!(rect(), head);
    }

    /// Over a borderless game the strip where the taskbar would be is part of the screen: left there, it stays there.
    /// (Says nothing on a machine whose taskbar hides itself or is not at the bottom.)
    #[test]
    fn a_place_over_the_taskbar_is_kept() {
        let size = (260, 174);
        // SAFETY: questions about the main screen, which starts at 0, 0.
        let pos = unsafe { (GetSystemMetrics(SM_CXSCREEN) - size.0, GetSystemMetrics(SM_CYSCREEN) - size.1) };
        assert_eq!(clamp_mini_pos(Some(pos), size, room(Some(corner(pos)))), pos);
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
