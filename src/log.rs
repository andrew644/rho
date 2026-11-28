use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::session::civil_from_days;

pub fn log_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rho")
        .join("log")
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn day_name(secs: u64) -> String {
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}_{m:02}_{d:02}")
}

fn clock(secs: u64) -> String {
    let sod = secs % 86_400;
    format!("{:02}:{:02}:{:02}", sod / 3600, (sod % 3600) / 60, sod % 60)
}

/// Appends every transcript line the window shows to a per-day log file,
/// one file per day named by date (2026_02_14) under ~/.config/rho/log.
pub struct TranscriptLog {
    dir: Option<PathBuf>,
    file: Option<fs::File>,
    day: String,
    error: Option<String>,
}

impl TranscriptLog {
    pub fn open() -> Self {
        Self::at(log_dir())
    }

    pub fn at(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            file: None,
            day: String::new(),
            error: None,
        }
    }

    pub fn disabled() -> Self {
        Self {
            dir: None,
            file: None,
            day: String::new(),
            error: None,
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(day_name(epoch_secs())))
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    pub fn record(&mut self, prefix: &str, text: &str, output: Option<&str>) {
        self.record_at(epoch_secs(), prefix, text, output);
    }

    fn record_at(&mut self, secs: u64, prefix: &str, text: &str, output: Option<&str>) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        let day = day_name(secs);
        if self.file.is_none() || self.day != day {
            self.file = None;
            self.day = day.clone();
            let path = dir.join(&day);
            match fs::create_dir_all(&dir)
                .and_then(|_| OpenOptions::new().create(true).append(true).open(&path))
            {
                Ok(file) => self.file = Some(file),
                Err(e) => {
                    self.error = Some(format!("failed to open log {}: {e}", path.display()));
                    return;
                }
            }
        }
        let (y, m, d) = civil_from_days((secs / 86_400) as i64);
        let mut block = format!("[{y:04}-{m:02}-{d:02} {}] {prefix}{text}\n", clock(secs));
        if let Some(output) = output {
            for line in output.lines() {
                block.push_str("  ");
                block.push_str(line);
                block.push('\n');
            }
        }
        let Some(file) = &mut self.file else {
            return;
        };
        if let Err(e) = file.write_all(block.as_bytes()) {
            self.error = Some(format!(
                "failed to write log {}: {e}",
                dir.join(&self.day).display()
            ));
            self.file = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 1_739_491_200; // 2025-02-14 00:00:00Z

    #[test]
    fn day_name_formats_year_month_day() {
        assert_eq!(day_name(DAY), "2025_02_14");
    }

    #[test]
    fn records_named_blocks_with_output() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = TranscriptLog::at(dir.path().to_path_buf());
        log.record_at(DAY, "❯ ", "hello", None);
        log.record_at(DAY, "# ", "bash ls ✓", Some("a\nb"));
        let text = std::fs::read_to_string(dir.path().join("2025_02_14")).unwrap();
        assert_eq!(
            text,
            "[2025-02-14 00:00:00] ❯ hello\n[2025-02-14 00:00:00] # bash ls ✓\n  a\n  b\n"
        );
    }

    #[test]
    fn a_new_day_opens_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = TranscriptLog::at(dir.path().to_path_buf());
        log.record_at(DAY, "· ", "first", None);
        log.record_at(DAY + 86_400, "· ", "next day", None);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("2025_02_14")).unwrap(),
            "[2025-02-14 00:00:00] · first\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("2025_02_15")).unwrap(),
            "[2025-02-15 00:00:00] · next day\n"
        );
    }

    #[test]
    fn a_broken_log_dir_reports_an_error_once() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a dir").unwrap();
        let mut log = TranscriptLog::at(blocked.join("log"));
        log.record_at(DAY, "· ", "lost", None);
        assert!(log.take_error().unwrap().contains("failed to open log"));
        assert!(log.take_error().is_none());
    }

    #[test]
    fn disabled_logs_nothing() {
        let mut log = TranscriptLog::disabled();
        log.record("· ", "gone", None);
        assert!(log.path().is_none());
        assert!(log.take_error().is_none());
    }
}
