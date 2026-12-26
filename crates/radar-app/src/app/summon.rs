//! window and keeps its handle to itself, so it is found by its class among this thread's windows.
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

const STAY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

/// The big window; None under test.
pub(super) fn window() -> Option<HWND> {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut name = [0u16; 32];
        // SAFETY: the class name goes into a local buffer, the handle to `window`'s own, which outlives the call.
        unsafe {
            let n = GetClassNameW(hwnd, &mut name) as usize;
            let big = name[..n] == *w!("PotatoRadar").as_wide();
            if big {
                *(found.0 as *mut HWND) = hwnd;
            }
            (!big).into()
        }
    }
    let mut found = HWND::default();
    // SAFETY: the callback runs inside the call, with a pointer to a local.
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(look), LPARAM(&raw mut found as isize));
    }
    (!found.is_invalid()).then_some(found)
}

/// The user sees it: not minimized, and more of it on show than under other programs' windows. Looked at in nine
/// places; one under the mini window says nothing.
pub(super) fn in_sight(hwnd: HWND) -> bool {
    // SAFETY: plain questions about windows, with local structs.
    unsafe {
        let mut r = RECT::default();
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() || GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        let (mut seen, mut hidden) = (0, 0);
        for i in 0..9 {
            let at = |from: i32, to: i32, k: i32| from + (to - from) * (2 * k + 1) / 6;
            let on = WindowFromPoint(POINT { x: at(r.left, r.right, i % 3), y: at(r.top, r.bottom, i / 3) });
            if on == hwnd {
                seen += 1;
            } else if GetWindowThreadProcessId(on, None) != GetCurrentThreadId() {
                hidden += 1;
            }
        }
        seen > hidden
    }
}

/// Over everything, as it was left, while the game keeps the keyboard.
pub(super) fn raise(hwnd: HWND) {
    // SAFETY: shows and moves our own window.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
    }
}

/// Down to the taskbar. The keyboard, if it is there, goes back to the window under it: the game.
pub(super) fn put_away(hwnd: HWND) {
    // SAFETY: moves and minimizes our own window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
        let _ = ShowWindow(hwnd, if GetForegroundWindow() == hwnd { SW_MINIMIZE } else { SW_SHOWMINNOACTIVE });
    }
}

/// Clicked into after `raise`, it is an ordinary window again, which the game covers once that is clicked. True then.
pub(super) fn settle() -> bool {
    // SAFETY: moves our own window.
    window().is_some_and(|hwnd| unsafe {
        let on = GetForegroundWindow() == hwnd;
        if on {
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
        }
        on
    })
}
