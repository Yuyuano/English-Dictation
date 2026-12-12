//! Filesystem layout for all persistent data.
//!
//! Default root is `%APPDATA%\<bundle identifier>` supplied by Tauri at setup
//! time. Tests and portable builds can override it with the environment
//! variable [`DATA_DIR_ENV`].
use std::env;
use std::fs;
use std::path::PathBuf;

use crate::error::AppResult;

pub const DATA_DIR_ENV: &str = "ENGLISH_DICTATION_DATA_DIR";

#[derive(Debug, Clone)]
pub struct DataPaths {
    root: PathBuf,
}

impl DataPaths {
    /// Resolve the data root, preferring the environment override when present.
    pub fn resolve(default_root: PathBuf) -> Self {
        let override_root = env::var(DATA_DIR_ENV)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        Self {
            root: override_root.unwrap_or(default_root),
        }
    }

    /// Root directory of all user data.
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    /// Directory holding `<library>.json` files.
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    /// SQLite database with the legacy-compatible `record` table.
    pub fn stats_db(&self) -> PathBuf {
        self.root.join("stats.db")
    }

    /// User settings file (`settings.json`, legacy snake_case compatible).
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Application error log (non-sensitive metadata only).
    pub fn log_file(&self) -> PathBuf {
        self.root.join("error.log")
    }

    /// Create the directories required by the app. Idempotent.
    pub fn ensure(&self) -> AppResult<()> {
        fs::create_dir_all(&self.root).map_err(|error| {
            crate::error::AppError::storage(format!(
                "无法创建数据目录 {}：{error}",
                self.root.display()
            ))
        })?;
        fs::create_dir_all(self.libraries()).map_err(|error| {
            crate::error::AppError::storage(format!(
                "无法创建词库目录 {}：{error}",
                self.libraries().display()
            ))
        })?;
        Ok(())
    }
}
