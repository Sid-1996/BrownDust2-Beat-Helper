//! The optional file log.
//!
//! The log lives in `%LOCALAPPDATA%\BrownDust2-Beat-Helper\logs\`, never
//! in the repository, so the working tree stays clean. One file per day,
//! with a size limit: when the file grows too big it is rotated and the
//! oldest rotation is dropped.

use std::io::Write;
use std::path::{Path, PathBuf};

/// How big one log file may get before it is rotated.
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// How many rotated files are kept next to the current one.
pub const MAX_ROTATIONS: usize = 3;

/// The environment variable that overrides the log directory.
///
/// The tests use it to keep their writes out of the log of the user.
pub const LOG_DIR_ENV: &str = "BD2_LOG_DIR";

/// The directory the logs live in.
///
/// `None` when the environment does not name a local application data
/// directory; the memory ring buffer works without it.
pub fn log_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(LOG_DIR_ENV) {
        return Some(PathBuf::from(dir));
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local"))
        })?;
    Some(base.join("BrownDust2-Beat-Helper").join("logs"))
}

/// The file of today.
pub fn current_file(now_ms: u64) -> Option<PathBuf> {
    let dir = log_dir()?;
    Some(dir.join(format!("bd2-{}.log", day_stamp(now_ms))))
}

/// The date of the day `now_ms` belongs to, as `YYYY-MM-DD`.
pub fn day_stamp(now_ms: u64) -> String {
    let (y, m, d) = civil_date(now_ms / 1000);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The wall clock time of `now_ms`, as `YYYY-MM-DD HH:MM:SS.mmm`.
pub fn stamp(now_ms: u64) -> String {
    let secs = now_ms / 1000;
    let (y, m, d) = civil_date(secs);
    let day = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{:03}",
        day / 3600,
        (day % 3600) / 60,
        day % 60,
        now_ms % 1000
    )
}

/// The time of day of `now_ms`, as `HH:MM:SS`.
pub fn clock(now_ms: u64) -> String {
    let day = (now_ms / 1000) % 86_400;
    format!("{:02}:{:02}:{:02}", day / 3600, (day % 3600) / 60, day % 60)
}

/// The calendar date of a unix timestamp (Howard Hinnant's algorithm).
fn civil_date(secs: u64) -> (i64, u32, u32) {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The file log: one open file, appended line by line.
#[derive(Debug)]
pub struct FileLog {
    path: PathBuf,
    file: Option<std::fs::File>,
    written: u64,
    rotation: usize,
}

impl FileLog {
    /// Open (or create) the log file of today.
    pub fn open(now_ms: u64) -> Option<FileLog> {
        FileLog::open_in(&log_dir()?, now_ms)
    }

    /// Open (or create) the log file of today in a given directory.
    pub fn open_in(dir: &Path, now_ms: u64) -> Option<FileLog> {
        let path = dir.join(format!("bd2-{}.log", day_stamp(now_ms)));
        let dir = path.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()?;
        let written = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some(FileLog {
            path,
            file: Some(file),
            written,
            rotation: 0,
        })
    }

    /// The file the log is written to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one line. Failures are ignored: the log must never be the
    /// reason the tool misbehaves.
    pub fn write_line(&mut self, line: &str) {
        if self.file.is_none() {
            return;
        }
        if self.written > MAX_FILE_BYTES {
            self.rotate();
        }
        let Some(file) = self.file.as_mut() else {
            return;
        };
        let text = format!("{line}\n");
        if file.write_all(text.as_bytes()).is_err() {
            return;
        }
        let _ = file.flush();
        self.written += text.len() as u64;
    }

    /// Move the current file aside and start a new one.
    fn rotate(&mut self) {
        self.rotation += 1;
        let rotation = self.rotation;
        if self.rotation > MAX_ROTATIONS {
            // The oldest rotation is dropped, so the directory stays bounded.
            let old = self.path.with_file_name(format!(
                "{}-{}",
                self.path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                self.rotation - MAX_ROTATIONS - 1
            ));
            let _ = std::fs::remove_file(old);
        }
        let rotated = self.path.with_file_name(format!(
            "{}-{rotation}.log",
            self.path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
        let _ = std::fs::rename(&self.path, &rotated);
        self.file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .ok();
        self.written = 0;
    }
}

/// Write a single line into today's log file.
///
/// The panic hook uses this one: it opens the file for the line and closes
/// it again, so it never waits for a lock a panicking thread may hold.
pub fn append_line(now_ms: u64, line: &str) {
    let Some(path) = current_file(now_ms) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    let _ = file.write_all(format!("{line}\n").as_bytes());
    let _ = file.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_stamp_is_the_calendar_date() {
        assert_eq!(day_stamp(0), "1970-01-01");
        // 2026-12-31 00:00:00 UTC
        assert_eq!(day_stamp(1_767_225_600_000), "2026-01-01");
    }

    #[test]
    fn the_log_is_written_into_the_file_of_the_day() {
        let dir = std::env::temp_dir().join(format!("bd2-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = FileLog::open_in(&dir, 1_767_225_600_000).unwrap();
        log.write_line("first line");
        let text = std::fs::read_to_string(dir.join("bd2-2026-01-01.log")).unwrap();
        assert!(text.contains("first line"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_log_is_rotated_when_it_grows_too_big() {
        let dir = std::env::temp_dir().join(format!("bd2-log-rotate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = FileLog::open_in(&dir, 1_767_225_600_000).unwrap();
        let line = "x".repeat(1024);
        for _ in 0..(MAX_FILE_BYTES / 1024 + 10) {
            log.write_line(&line);
        }
        let rotated: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains("-1.log"))
            .collect();
        assert!(!rotated.is_empty(), "the big log must be rotated");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_stamp_carries_the_time_of_day() {
        let s = stamp(1_767_225_600_123);
        assert!(s.starts_with("2026-01-01 "), "{s}");
        assert!(s.ends_with(".123"), "{s}");
    }
}
