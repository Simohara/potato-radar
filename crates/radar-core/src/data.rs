use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The `data` folder beside the running exe when there is one (a copy carried around in a folder), else
/// `%LOCALAPPDATA%\potato-radar` on Windows, `~/Library/Application Support/potato-radar` on macOS, and
/// `$XDG_DATA_HOME/potato-radar` (`~/.local/share/potato-radar`) elsewhere. Asked for afresh on every call: the
/// window and its server are two processes of the same exe and so agree.
pub fn dir() -> PathBuf {
    pick(std::env::current_exe().ok().as_deref(), base())
}

/// The folder the platform keeps an app's data in.
fn base() -> Option<OsString> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| Path::new(&home).join("Library").join("Application Support").into_os_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME").or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local").join("share").into_os_string()))
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

fn pick(exe: Option<&Path>, local: Option<OsString>) -> PathBuf {
    let beside = exe.and_then(Path::parent).map(|d| d.join("data")).filter(|d| d.is_dir());
    beside.unwrap_or_else(|| PathBuf::from(local.unwrap_or_default()).join("potato-radar"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_folder_beside_the_exe_wins() {
        let dir = std::env::temp_dir().join(format!("potato-radar-data-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, local) = (dir.join("radar-app.exe"), Some(OsString::from(r"C:\Users\x\AppData\Local")));
        let without = pick(Some(&exe), local.clone());
        // a file of that name is not a data folder
        std::fs::write(dir.join("data"), "").unwrap();
        let file = pick(Some(&exe), local.clone());
        std::fs::remove_file(dir.join("data")).unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        let with = pick(Some(&exe), local.clone());
        std::fs::remove_dir_all(&dir).unwrap();
        let usual = PathBuf::from(r"C:\Users\x\AppData\Local").join("potato-radar");
        assert_eq!((without, file, with), (usual.clone(), usual.clone(), dir.join("data")));
        assert_eq!(pick(None, local), usual);
    }

    #[test]
    fn the_default_folder_sits_in_the_platform_data_dir() {
        // no test exe has a `data` folder beside it, so the platform's data folder decides
        let usual = base().unwrap_or_default();
        assert_eq!(dir(), PathBuf::from(usual).join("potato-radar"));
    }
}
