//! version, holds the data folder with its server, and the new one would show 等待对局 through a battle.
use std::os::windows::io::BorrowedHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};
use windows::core::{BOOL, PWSTR, w};

/// How long an old window has to finish: it stops its server and saves, as on its own ✕.
const WAIT_MS: u32 = 5000;
/// Brief grace after an old window exits, in case its child server is still releasing `serve.lock`.
const LOCK_RELEASE_WAIT: Duration = Duration::from_millis(500);
const LOCK_RELEASE_POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The data folder was not locked (or became free before any window needed closing).
    Free,
    /// Closed other window(s) working in the same data folder and the folder is now free.
    Closed,
    /// The lock was released, but at least one old process did not confirm exit in time.
    ReleasedAfterTimeout,
    /// The data folder is still in use after takeover (e.g. hung/elevated old window or standalone CLI).
    StillInUse {
        closed: usize,
        timed_out: usize,
        inaccessible: usize,
    },
}

impl Outcome {
    pub fn diagnostic(self) -> &'static str {
        match self {
            Self::Free => "数据目录未被占用",
            Self::ReleasedAfterTimeout => "数据目录已释放，但等待旧窗口退出超时",
            Self::Closed => "关掉了还开着的旧窗口，由这个窗口接手",
            Self::StillInUse { timed_out, inaccessible, .. } if timed_out > 0 && inaccessible > 0 => {
                "旧窗口未能让出数据目录（部分窗口退出超时，部分无权关闭，可能以管理员身份运行或已卡死）"
            }
            Self::StillInUse { timed_out, .. } if timed_out > 0 => {
                "旧窗口未能让出数据目录（等待退出超时，可能已卡死或仍在保存数据）"
            }
            Self::StillInUse { inaccessible, .. } if inaccessible > 0 => {
                "旧窗口未能让出数据目录（无权关闭旧窗口，可能以管理员身份运行）"
            }
            Self::StillInUse { closed, .. } if closed > 0 => {
                "已关闭旧窗口，但数据目录仍被占用（可能有其他后台进程仍在退出或运行）"
            }
            Self::StillInUse { .. } => {
                "数据目录仍被占用，未找到可关闭的旧窗口（可能是独立后台服务、清理任务，或旧窗口以更高权限运行）"
            }
        }
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an exclusively owned Win32 process handle.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Closes the other windows of the program working in `dir`, and waits until they are gone.
/// Asked as the ✕ asks, never killed. A free folder is left at once: no server holds it, so nothing is in the way.
/// shortcut: one that hangs or runs as administrator stays, and `watch` goes on trying; tell the user in the window if
/// that turns up.
pub fn close_others(dir: &Path) -> Outcome {
    close_others_with_wait(dir, WAIT_MS, LOCK_RELEASE_WAIT)
}

fn close_others_with_wait(dir: &Path, wait_ms: u32, lock_wait: Duration) -> Outcome {
    if !radar_cli::in_use(dir) {
        return Outcome::Free;
    }
    let (mut closed, mut timed_out, mut inaccessible) = (0usize, 0usize, 0usize);
    let mut visited_pids = Vec::new();
    for (hwnd, pid) in others() {
        if visited_pids.contains(&pid) || !window_belongs_to(hwnd, pid) {
            continue;
        }
        // SAFETY: `OwnedHandle` closes the process handle on all paths; `window_belongs_to` is re-checked while the
        // handle pins `pid`, right before `PostMessageW`.
        unsafe {
            let process = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) {
                Ok(raw) => OwnedHandle(raw),
                Err(e) => {
                    if e.code() == ERROR_ACCESS_DENIED.to_hresult() && open_denied_matches_dir(hwnd, pid, dir) {
                        visited_pids.push(pid);
                        inaccessible += 1;
                    }
                    continue;
                }
            };
            if !image(process.0).is_some_and(|exe| same(&radar_core::data::of(&exe, BorrowedHandle::borrow_raw(process.0.0)), dir)) {
                continue;
            }
            if !window_belongs_to(hwnd, pid) {
                continue;
            }
            match PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) {
                Ok(()) => {
                    visited_pids.push(pid);
                    if WaitForSingleObject(process.0, wait_ms) == WAIT_OBJECT_0 {
                        closed += 1;
                    } else {
                        timed_out += 1;
                    }
                }
                Err(e) => {
                    if e.code() == ERROR_ACCESS_DENIED.to_hresult() && window_belongs_to(hwnd, pid) {
                        visited_pids.push(pid);
                        inaccessible += 1;
                    }
                }
            }
        }
    }
    let still_in_use = if closed > 0 { !wait_lock_release(dir, lock_wait) } else { radar_cli::in_use(dir) };
    classify_outcome(still_in_use, closed, timed_out, inaccessible)
}

fn classify_outcome(still_in_use: bool, closed: usize, timed_out: usize, inaccessible: usize) -> Outcome {
    if still_in_use {
        Outcome::StillInUse { closed, timed_out, inaccessible }
    } else if timed_out > 0 {
        Outcome::ReleasedAfterTimeout
    } else if closed > 0 {
        Outcome::Closed
    } else {
        Outcome::Free
    }
}

fn wait_lock_release(dir: &Path, max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    loop {
        if !radar_cli::in_use(dir) {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        std::thread::sleep((deadline - now).min(LOCK_RELEASE_POLL));
    }
}

/// Checks if a process whose `SYNCHRONIZE` open was denied (typically an elevated window) runs in `dir`,
/// re-verifying `hwnd` ownership while the handle pins `pid`.
fn open_denied_matches_dir(hwnd: HWND, pid: u32, dir: &Path) -> bool {
    // SAFETY: queries image path with limited rights only; closed by `OwnedHandle`.
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(raw) => {
                let process = OwnedHandle(raw);
                window_belongs_to(hwnd, pid) && image(process.0).is_some_and(|exe| same(&radar_core::data::of(&exe, BorrowedHandle::borrow_raw(process.0.0)), dir))
            }
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult() && window_belongs_to(hwnd, pid),
        }
    }
}

/// Re-verifies that `hwnd` is still a `PotatoRadar` window owned by `expected_pid` right before `PostMessageW`.
fn window_belongs_to(hwnd: HWND, expected_pid: u32) -> bool {
    let (mut name, mut pid) = ([0u16; 32], 0u32);
    // SAFETY: writes window owner PID and class name into local stack buffers.
    unsafe {
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if tid == 0 || pid != expected_pid {
            return false;
        }
        let n = GetClassNameW(hwnd, &mut name) as usize;
        name[..n] == *w!("PotatoRadar").as_wide()
    }
}

/// The big windows of other processes on this desktop, minimized ones too, with their process.
fn others() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        let (mut name, mut pid) = ([0u16; 32], 0);
        // SAFETY: the name and the number go into locals, the window into `others`' own list, which outlives the call.
        unsafe {
            let n = GetClassNameW(hwnd, &mut name) as usize;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if name[..n] == *w!("PotatoRadar").as_wide() && pid != 0 && pid != std::process::id() {
                (*(found.0 as *mut Vec<(HWND, u32)>)).push((hwnd, pid));
            }
        }
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: the callback runs inside the call, with a pointer to a local.
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&raw mut found as isize));
    }
    found
}

/// The exe `process` runs.
fn image(process: HANDLE) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the path goes into a local buffer of the length given.
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len) }.ok()?;
    Some(String::from_utf16(&path[..len as usize]).ok()?.into())
}

/// One folder, however each of the two is written (case, a link on the way).
fn same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Not a test by itself: run by the ones below as a copy of this exe with `data` beside it, it is the old window.
    #[test]
    fn an_old_window() {
        let Some(mode) = std::env::var_os("RADAR_OLD_WINDOW") else {
            return;
        };
        let hang = mode.to_string_lossy() == "hang";
        let lock = std::fs::File::create(radar_core::data::dir().join("serve.lock")).unwrap();
        lock.try_lock().unwrap();
        unsafe extern "system" fn close_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: ends this thread's loop with its only window, else the default handling.
            unsafe {
                if msg == WM_DESTROY {
                    PostQuitMessage(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        unsafe extern "system" fn hang_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: ignores WM_CLOSE to simulate a hung/busy window that refuses to exit.
            unsafe {
                if msg == WM_CLOSE {
                    return windows::Win32::Foundation::LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        // SAFETY: a window never shown, of a class made from static strings, and its loop.
        unsafe {
            let proc = if hang { hang_proc } else { close_proc };
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("PotatoRadar"), ..Default::default() });
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("PotatoRadar"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            println!("\nup");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        }
    }

    /// 2026-12-24: 0.1.17 opened with 0.1.16 still open had no server for as long as that stayed, and showed 等待对局.
    #[test]
    fn a_window_left_open_on_the_same_data_is_closed_and_no_other() {
        let root = std::env::temp_dir().join(format!("potato-radar-takeover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (data, elsewhere) = (root.join("data"), root.join("elsewhere"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        assert_eq!(close_others(&data), Outcome::Free, "a free folder has nobody to close");

        let exe = root.join("old.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let mut old = Command::new(&exe).args(["--exact", "takeover::tests::an_old_window", "--nocapture"]).env("RADAR_OLD_WINDOW", "1").stdout(Stdio::piped()).spawn().unwrap();
        let mut old_out = BufReader::new(old.stdout.take().unwrap()).lines();
        assert!(old_out.by_ref().map_while(Result::ok).any(|l| l == "up"), "the old window never came up");

        // another folder, in use as well: the window does not work there
        let held = std::fs::File::create(elsewhere.join("serve.lock")).unwrap();
        held.try_lock().unwrap();
        let wrong = close_others(&elsewhere);
        let alive = old.try_wait().unwrap().is_none();
        let outcome = close_others(&data);
        drop(old_out);
        let gone = old.try_wait().unwrap().is_some();
        let _ = old.kill();
        let _ = old.wait();
        let free = !radar_cli::in_use(&data);
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!((wrong, alive), (Outcome::StillInUse { closed: 0, timed_out: 0, inaccessible: 0 }, true), "a window of another data folder was closed");
        assert_eq!((outcome, gone, free), (Outcome::Closed, true, true), "the old window still holds the folder");
    }

    #[test]
    fn hung_old_window_reports_still_in_use_after_timeout() {
        let root = std::env::temp_dir().join(format!("potato-radar-takeover-hang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();

        let exe = root.join("old.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let mut old = Command::new(&exe).args(["--exact", "takeover::tests::an_old_window", "--nocapture"]).env("RADAR_OLD_WINDOW", "hang").stdout(Stdio::piped()).spawn().unwrap();
        let mut old_out = BufReader::new(old.stdout.take().unwrap()).lines();
        assert!(old_out.by_ref().map_while(Result::ok).any(|l| l == "up"), "the hung window never came up");

        let outcome = close_others_with_wait(&data, 200, Duration::from_millis(50));
        let still_alive = old.try_wait().unwrap().is_none();
        let still_locked = radar_cli::in_use(&data);
        let _ = old.kill();
        let _ = old.wait();
        drop(old_out);
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(outcome, Outcome::StillInUse { closed: 0, timed_out: 1, inaccessible: 0 });
        assert!(outcome.diagnostic().contains("超时"));
        assert!(still_alive, "takeover must never force-kill the old window");
        assert!(still_locked, "data folder should remain locked while hung window lives");
    }

    #[test]
    fn window_belongs_to_verifies_pid_class_and_liveness() {
        unsafe extern "system" fn noop(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: default window message handling for the temporary test window.
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        let me = std::process::id();
        // SAFETY: creates and destroys temporary hidden windows in this test process.
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(noop), lpszClassName: w!("PotatoRadar"), ..Default::default() });
            let ours = CreateWindowExW(WINDOW_EX_STYLE(0), w!("PotatoRadar"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            assert!(window_belongs_to(ours, me));
            assert!(!window_belongs_to(ours, me.wrapping_add(1)));
            assert!(!window_belongs_to(ours, 0));
            let _ = DestroyWindow(ours);
            assert!(!window_belongs_to(ours, me));

            let other = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            assert!(!window_belongs_to(other, me));
            let _ = DestroyWindow(other);
        }
    }

    #[test]
    fn classify_outcome_and_diagnostics_cover_all_states() {
        assert_eq!(classify_outcome(false, 0, 0, 0), Outcome::Free);
        assert_eq!(classify_outcome(false, 1, 0, 0), Outcome::Closed);
        for closed in [0, 1] {
            let released = classify_outcome(false, closed, 1, 0);
            assert_eq!(released.diagnostic(), "数据目录已释放，但等待旧窗口退出超时");
        }

        let timeout = classify_outcome(true, 0, 1, 0);
        assert_eq!(timeout, Outcome::StillInUse { closed: 0, timed_out: 1, inaccessible: 0 });
        assert!(timeout.diagnostic().contains("超时"));

        let denied = classify_outcome(true, 0, 0, 1);
        assert_eq!(denied, Outcome::StillInUse { closed: 0, timed_out: 0, inaccessible: 1 });
        assert!(denied.diagnostic().contains("管理员"));

        let both = classify_outcome(true, 0, 1, 1);
        assert!(both.diagnostic().contains("超时") && both.diagnostic().contains("管理员"));

        let closed_still_busy = classify_outcome(true, 1, 0, 0);
        assert!(closed_still_busy.diagnostic().contains("仍被占用"));

        let unknown = classify_outcome(true, 0, 0, 0);
        assert!(unknown.diagnostic().contains("未找到可关闭的旧窗口"));
    }
}
