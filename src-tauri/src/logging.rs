//! Minimal append-only error log.
//!
//! Guardrail: log entries carry error codes, file names and counts only — never
//! word lists or user answers. The log rotates once it grows past [`MAX_LOG_BYTES`].
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone)]
pub struct Logger {
    path: PathBuf,
}

impl Logger {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one line. Failures are ignored on purpose: logging must never
    /// break a user action.
    pub fn log(&self, code: &str, detail: &str) {
        self.rotate_if_needed();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(file, "{timestamp} [{code}] {detail}");
        }
    }

    fn rotate_if_needed(&self) {
        let too_big = fs::metadata(&self.path)
            .map(|metadata| metadata.len() > MAX_LOG_BYTES)
            .unwrap_or(false);
        if too_big {
            let _ = fs::rename(&self.path, self.path.with_extension("log.old"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_lines() {
        let dir = tempfile::tempdir().expect("tempdir");
        let logger = Logger::new(dir.path().join("error.log"));
        logger.log("library_error", "示例 · bad.json");
        logger.log("tts_error", "engine init failed");
        let content = fs::read_to_string(logger.path()).expect("read");
        assert_eq!(content.lines().count(), 2);
        assert!(content.contains("[library_error]"));
    }
}
