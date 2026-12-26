use std::ffi::OsString;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, RawHandle};
use std::path::{Path, PathBuf};

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

/// The `data` folder beside the running exe when there is one (a copy carried around in a folder), else
/// `%LOCALAPPDATA%\potato-radar`. Asked for afresh on every call: the window and its server are two processes of the
/// same exe and so agree.
///
/// The Store version has a name of its own there: Windows lays a package's private folder over the real one, and where
pub fn dir() -> PathBuf {
    pick(std::env::current_exe().ok().as_deref(), std::env::var_os("LOCALAPPDATA"), store())
}

/// The same for another running copy of the program, `process` at `exe`: the Store version has its own.
pub fn of(exe: &Path, process: BorrowedHandle) -> PathBuf {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetPackageFullName(process: RawHandle, len: *mut u32, name: *mut u16) -> u32;
    }
    // as in `store`, asked of the other process
    let store = unsafe { GetPackageFullName(process.as_raw_handle(), &mut 0, std::ptr::null_mut()) == ERROR_INSUFFICIENT_BUFFER };
    pick(Some(exe), std::env::var_os("LOCALAPPDATA"), store)
}

fn pick(exe: Option<&Path>, local: Option<OsString>, store: bool) -> PathBuf {
    let beside = exe.and_then(Path::parent).map(|d| d.join("data")).filter(|d| d.is_dir());
    beside.unwrap_or_else(|| PathBuf::from(local.unwrap_or_default()).join(if store { "potato-radar-store" } else { "potato-radar" }))
}

/// for no release and puts none in, uses its own data folder, and only asks the author's server, sending up nothing.
pub const fn store() -> bool {
    cfg!(feature = "msix")
}

/// `"portable"` when `dir` is the `data` folder beside the running exe, else `"appdata"`.
pub fn kind(dir: &Path) -> &'static str {
    let portable = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("data"))).is_some_and(|p| p.is_dir() && p == dir);
    if portable { "portable" } else { "appdata" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_reports_appdata_for_temp_dir() {
        assert_eq!(kind(&std::env::temp_dir().join("no-such-portable-data")), "appdata");
    }

    #[test]
    fn a_data_folder_beside_the_exe_wins() {
        let dir = std::env::temp_dir().join(format!("potato-radar-data-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, local) = (dir.join("radar-app.exe"), Some(OsString::from(r"C:\Users\x\AppData\Local")));
        let without = pick(Some(&exe), local.clone(), false);
        // a file of that name is not a data folder
        std::fs::write(dir.join("data"), "").unwrap();
        let file = pick(Some(&exe), local.clone(), false);
        std::fs::remove_file(dir.join("data")).unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        let with = pick(Some(&exe), local.clone(), false);
        std::fs::remove_dir_all(&dir).unwrap();
        let usual = PathBuf::from(r"C:\Users\x\AppData\Local\potato-radar");
        assert_eq!((without, file, with), (usual.clone(), usual.clone(), dir.join("data")));
        assert_eq!(pick(None, local.clone(), false), usual);
        assert_eq!(pick(None, local, true), PathBuf::from(r"C:\Users\x\AppData\Local\potato-radar-store"));
    }

    #[test]
    fn store_matches_msix_feature() {
        assert_eq!(store(), cfg!(feature = "msix"));
    }

    #[test]
    fn tests_that_move_localappdata_are_followed() {
        // no test exe has a `data` folder beside it, so the environment decides, as before this function
        let leaf = if cfg!(feature = "msix") { "potato-radar-store" } else { "potato-radar" };
        assert_eq!(dir(), PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(leaf));
    }
}
