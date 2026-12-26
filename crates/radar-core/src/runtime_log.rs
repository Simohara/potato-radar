//! Local runtime diagnostics written by the desktop app and its backend.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const PREVIEW_BYTES: u64 = 64 * 1024;
const PREVIEW_LINES: usize = 40;

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("serve.log")
}

fn open(data_dir: &Path) -> io::Result<File> {
    let path = path(data_dir);
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "serve.log is not a regular file"));
    }
    File::open(path)
}

/// Returns up to 40 recent lines, using at most 64 KiB of log contents for the preview.
pub fn recent(data_dir: &Path) -> io::Result<String> {
    let mut log = open(data_dir)?;
    let end = log.metadata()?.len();
    let start = end.saturating_sub(PREVIEW_BYTES);
    let mut previous = *b"\n";
    if start > 0 {
        log.seek(SeekFrom::Start(start - 1))?;
        log.read_exact(&mut previous)?;
    }
    let mut bytes = Vec::new();
    log.take(end - start).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = if previous[0] != b'\n' {
        text.split_once('\n').map_or(&*text, |(_, rest)| rest)
    } else {
        &text
    };
    let lines: Vec<_> = text.lines().rev().take(PREVIEW_LINES).collect();
    Ok(lines.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

/// Exports the log to a new local file, the user's folder (`profile`) written as `%USERPROFILE%`.
/// Existing destinations are refused, including aliases of the active log.
pub fn export(data_dir: &Path, destination: &Path, profile: Option<&str>) -> io::Result<()> {
    let mut bytes = Vec::new();
    open(data_dir)?.read_to_end(&mut bytes)?;
    let text = crate::feedback::scrub_profile(&String::from_utf8_lossy(&bytes), profile);
    let mut output = OpenOptions::new().write(true).create_new(true).open(destination)?;
    let written = output.write_all(text.as_bytes());
    drop(output);
    if written.is_err() {
        let _ = crate::own::remove_file(destination);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_and_export_use_the_same_local_log() {
        let dir = std::env::temp_dir().join(format!("potato-radar-runtime-log-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();

        let source = path(&dir);
        let destination = dir.join("export.txt");
        let lines = (0..60).map(|i| format!("日志 {i}\r\n")).collect::<String>();
        let text = format!("{}\n{lines}", "x".repeat(PREVIEW_BYTES as usize));
        fs::write(&source, &text).unwrap();
        let preview = recent(&dir).unwrap();
        assert_eq!(preview.lines().count(), PREVIEW_LINES);
        assert_eq!(preview.lines().next(), Some("日志 20"));
        assert_eq!(preview.lines().last(), Some("日志 59"));

        export(&dir, &destination, None).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), text.as_bytes());
        assert_eq!(export(&dir, &destination, None).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(export(&dir, &source, None).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&source).unwrap(), text.as_bytes());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_export_leaves_out_the_windows_user_and_a_missing_log_is_not_found() {
        let dir = std::env::temp_dir().join(format!("potato-radar-runtime-log-user-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let to = dir.join("out.txt");
        assert_eq!(export(&dir, &to, None).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert!(!to.exists());
        fs::write(path(&dir), "读 C:\\Users\\Bob\\Games 和 c:/users/bob/x，玩家 Player_01\n").unwrap();
        export(&dir, &to, Some(r"C:\Users\Bob")).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "读 %USERPROFILE%\\Games 和 %USERPROFILE%/x，玩家 Player_01\n");
        fs::remove_dir_all(&dir).unwrap();
    }
}
