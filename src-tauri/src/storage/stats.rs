//! SQLite statistics repository.
//!
//! Compatibility contract: the legacy `record(lib_name, word, correct, total)`
//! table (primary key `(lib_name, word)`) stays the source of truth for per-word
//! accuracy, so an old `stats.db` keeps working after upgrade. A newer `attempt`
//! log table is added by the versioned migration below and powers today/7-day
//! activity reports. Schema changes must go through [`SCHEMA_VERSION`] and the
//! migration list in [`StatsRepository::migrate`] — never by editing tables ad hoc.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::error::{AppError, AppResult};

pub const SCHEMA_VERSION: i32 = 1;

#[derive(Debug, Clone)]
pub struct RawWordStat {
    pub word: String,
    pub correct: i64,
    pub total: i64,
    pub last_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct StatsAggregate {
    pub total: i64,
    pub correct: i64,
    pub words_with_records: i64,
}

#[derive(Debug, Clone)]
pub struct DailyCount {
    pub date: String,
    pub total: i64,
    pub correct: i64,
}

pub struct StatsRepository {
    connection: Connection,
    path: Option<PathBuf>,
}

impl StatsRepository {
    /// Open (and migrate) the statistics database at `path`.
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                AppError::storage(format!(
                    "无法创建数据目录 {}：{error}",
                    parent.display()
                ))
            })?;
        }
        let connection = Connection::open(path).map_err(|error| {
            AppError::storage(format!(
                "无法打开统计数据库 {}：{error}",
                path.display()
            ))
        })?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(|error| AppError::storage(format!("无法设置数据库超时：{error}")))?;
        let mut repository = Self {
            connection,
            path: Some(path.to_path_buf()),
        };
        repository.migrate()?;
        Ok(repository)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Open a transient in-memory database (used as a degraded fallback when the
    /// on-disk database cannot be opened).
    pub fn open_in_memory() -> AppResult<Self> {
        let connection = Connection::open_in_memory()
            .map_err(|error| AppError::storage(format!("无法创建内存数据库：{error}")))?;
        let mut repository = Self {
            connection,
            path: None,
        };
        repository.migrate()?;
        Ok(repository)
    }

    /// Apply pending schema migrations in order. Future versions are rejected
    /// instead of silently mutated.
    fn migrate(&mut self) -> AppResult<()> {
        self.connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(|error| AppError::storage(format!("初始化统计数据库失败：{error}")))?;

        let version: i32 = self
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| AppError::storage(format!("无法读取数据库版本：{error}")))?;

        if version > SCHEMA_VERSION {
            return Err(AppError::storage(format!(
                "统计数据由更新版本的应用写入（schema v{version}，当前支持 v{SCHEMA_VERSION}），请升级应用后再打开"
            )));
        }

        if version < 1 {
            // v1: legacy-compatible `record` table + activity log + index.
            self.connection
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS record (
                        lib_name TEXT,
                        word     TEXT,
                        correct  INTEGER DEFAULT 0,
                        total    INTEGER DEFAULT 0,
                        PRIMARY KEY (lib_name, word)
                    );
                    CREATE TABLE IF NOT EXISTS attempt (
                        id       INTEGER PRIMARY KEY AUTOINCREMENT,
                        lib_name TEXT NOT NULL,
                        word     TEXT NOT NULL,
                        correct  INTEGER NOT NULL,
                        at       INTEGER NOT NULL
                    );
                    CREATE INDEX IF NOT EXISTS idx_attempt_lib_at ON attempt (lib_name, at);
                    PRAGMA user_version = 1;",
                )
                .map_err(|error| AppError::storage(format!("统计数据库迁移失败：{error}")))?;
        }

        Ok(())
    }

    /// Return `(correct, total)` for one word; `(0, 0)` when never practiced.
    pub fn get(&self, lib_name: &str, word: &str) -> AppResult<(i64, i64)> {
        let row = self
            .connection
            .query_row(
                "SELECT correct, total FROM record WHERE lib_name = ?1 AND word = ?2",
                params![lib_name, word],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|error| AppError::storage(format!("读取单词统计失败：{error}")))?;
        Ok(row.unwrap_or((0, 0)))
    }

    /// Atomically record one scored attempt: upsert legacy aggregate + append activity log.
    pub fn record(
        &mut self,
        lib_name: &str,
        word: &str,
        correct: bool,
        at_seconds: i64,
    ) -> AppResult<()> {
        let transaction = self
            .connection
            .transaction()
            .map_err(|error| AppError::storage(format!("无法开始统计事务：{error}")))?;
        transaction
            .execute(
                "INSERT INTO record (lib_name, word, correct, total) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT(lib_name, word) DO UPDATE SET
                    correct = correct + excluded.correct,
                    total   = total + excluded.total",
                params![lib_name, word, i64::from(correct)],
            )
            .map_err(|error| AppError::storage(format!("写入单词统计失败：{error}")))?;
        transaction
            .execute(
                "INSERT INTO attempt (lib_name, word, correct, at) VALUES (?1, ?2, ?3, ?4)",
                params![lib_name, word, i64::from(correct), at_seconds],
            )
            .map_err(|error| AppError::storage(format!("写入练习记录失败：{error}")))?;
        transaction
            .commit()
            .map_err(|error| AppError::storage(format!("提交统计事务失败：{error}")))?;
        Ok(())
    }

    /// Aggregate totals for a library (legacy record table only).
    pub fn aggregate(&self, lib_name: &str) -> AppResult<StatsAggregate> {
        let row = self
            .connection
            .query_row(
                "SELECT COALESCE(SUM(total), 0), COALESCE(SUM(correct), 0), COUNT(*)
                 FROM record WHERE lib_name = ?1",
                params![lib_name],
                |row| {
                    Ok(StatsAggregate {
                        total: row.get(0)?,
                        correct: row.get(1)?,
                        words_with_records: row.get(2)?,
                    })
                },
            )
            .map_err(|error| AppError::storage(format!("读取统计汇总失败：{error}")))?;
        Ok(row)
    }

    /// Per-word rows, unsorted. Meaning and presentation are joined by the command layer.
    pub fn word_rows(&self, lib_name: &str) -> AppResult<Vec<RawWordStat>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT r.word, r.correct, r.total,
                        (SELECT MAX(a.at) FROM attempt a
                          WHERE a.lib_name = r.lib_name AND a.word = r.word)
                 FROM record r WHERE r.lib_name = ?1",
            )
            .map_err(|error| AppError::storage(format!("无法查询单词统计：{error}")))?;
        let rows = statement
            .query_map(params![lib_name], |row| {
                Ok(RawWordStat {
                    word: row.get(0)?,
                    correct: row.get(1)?,
                    total: row.get(2)?,
                    last_at: row.get(3)?,
                })
            })
            .map_err(|error| AppError::storage(format!("无法查询单词统计：{error}")))?;
        let mut stats = Vec::new();
        for row in rows {
            stats.push(
                row.map_err(|error| AppError::storage(format!("无法读取单词统计：{error}")))?,
            );
        }
        Ok(stats)
    }

    /// Daily attempt counts over the trailing `days` days (today last).
    pub fn daily(&self, lib_name: &str, days: u32) -> AppResult<Vec<DailyCount>> {
        let days = days.clamp(1, 31);
        let span = i64::from(days) - 1;
        let mut statement = self
            .connection
            .prepare(
                "WITH RECURSIVE d(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM d WHERE n < ?2)
                 SELECT date('now', 'localtime', '-' || n || ' days') AS day,
                        (SELECT COUNT(*) FROM attempt a
                          WHERE a.lib_name = ?1
                            AND date(a.at, 'unixepoch', 'localtime')
                                = date('now', 'localtime', '-' || n || ' days')),
                        (SELECT COALESCE(SUM(a.correct), 0) FROM attempt a
                          WHERE a.lib_name = ?1
                            AND date(a.at, 'unixepoch', 'localtime')
                                = date('now', 'localtime', '-' || n || ' days'))
                 FROM d ORDER BY day ASC",
            )
            .map_err(|error| AppError::storage(format!("无法查询每日统计：{error}")))?;
        let rows = statement
            .query_map(params![lib_name, span], |row| {
                Ok(DailyCount {
                    date: row.get(0)?,
                    total: row.get(1)?,
                    correct: row.get(2)?,
                })
            })
            .map_err(|error| AppError::storage(format!("无法查询每日统计：{error}")))?;
        let mut counts = Vec::new();
        for row in rows {
            counts.push(
                row.map_err(|error| AppError::storage(format!("无法读取每日统计：{error}")))?,
            );
        }
        Ok(counts)
    }

    /// Remove all statistics for one library. Returns deleted `record` rows.
    pub fn reset_lib(&mut self, lib_name: &str) -> AppResult<u64> {
        let transaction = self
            .connection
            .transaction()
            .map_err(|error| AppError::storage(format!("无法开始统计事务：{error}")))?;
        let deleted = transaction
            .execute("DELETE FROM record WHERE lib_name = ?1", params![lib_name])
            .map_err(|error| AppError::storage(format!("重置统计失败：{error}")))?;
        transaction
            .execute(
                "DELETE FROM attempt WHERE lib_name = ?1",
                params![lib_name],
            )
            .map_err(|error| AppError::storage(format!("重置统计失败：{error}")))?;
        transaction
            .commit()
            .map_err(|error| AppError::storage(format!("提交统计事务失败：{error}")))?;
        Ok(deleted as u64)
    }

    /// Merge the legacy-compatible `record` table from another SQLite file.
    ///
    /// This is used by the "从旧版导入" flow; per-attempt history cannot be
    /// reconstructed, so only the cumulative record table is merged.
    pub fn merge_legacy(&mut self, legacy_path: &Path) -> AppResult<usize> {
        if !legacy_path.exists() {
            return Err(AppError::storage(format!(
                "找不到旧版统计数据库：{}",
                legacy_path.display()
            )));
        }
        if let (Some(current), Ok(legacy_canonical)) =
            (self.path.as_deref(), fs::canonicalize(legacy_path))
        {
            if let Ok(current_canonical) = fs::canonicalize(current) {
                if current_canonical == legacy_canonical {
                    return Err(AppError::storage(
                        "不能从当前正在使用的统计数据库导入",
                    ));
                }
            }
        }

        let legacy = Connection::open_with_flags(legacy_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| {
                AppError::storage(format!(
                    "无法以只读模式打开旧版数据库 {}：{error}",
                    legacy_path.display()
                ))
            })?;
        let has_record: i64 = legacy
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'record'",
                [],
                |row| row.get(0),
            )
            .map_err(|error| AppError::storage(format!("无法检查旧版数据库结构：{error}")))?;
        if has_record == 0 {
            return Err(AppError::storage(
                "该数据库中不存在 record 表，可能不是旧版统计文件",
            ));
        }

        let mut statement = legacy
            .prepare("SELECT lib_name, word, correct, total FROM record")
            .map_err(|error| AppError::storage(format!("无法读取旧版统计表：{error}")))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(|error| AppError::storage(format!("无法读取旧版统计表：{error}")))?;
        let mut merged = Vec::new();
        for row in rows {
            let (lib_name, word, correct, total) =
                row.map_err(|error| AppError::storage(format!("无法读取旧版统计记录：{error}")))?;
            if lib_name.trim().is_empty() || word.trim().is_empty() || total <= 0 {
                continue;
            }
            merged.push((lib_name, word, correct.max(0), total));
        }
        drop(statement);
        drop(legacy);

        let transaction = self
            .connection
            .transaction()
            .map_err(|error| AppError::storage(format!("无法开始导入事务：{error}")))?;
        let mut merged_rows = 0usize;
        for (lib_name, word, correct, total) in &merged {
            transaction
                .execute(
                    "INSERT INTO record (lib_name, word, correct, total) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(lib_name, word) DO UPDATE SET
                        correct = correct + excluded.correct,
                        total   = total + excluded.total",
                    params![lib_name, word, correct, total],
                )
                .map_err(|error| AppError::storage(format!("导入旧版统计失败：{error}")))?;
            merged_rows += 1;
        }
        transaction
            .commit()
            .map_err(|error| AppError::storage(format!("提交导入事务失败：{error}")))?;
        Ok(merged_rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn now_seconds() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(0)
    }

    #[test]
    fn upsert_accumulates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        stats.record("lib", "apple", true, now_seconds()).expect("record");
        stats.record("lib", "apple", true, now_seconds()).expect("record");
        stats.record("lib", "apple", false, now_seconds()).expect("record");
        assert_eq!(stats.get("lib", "apple").expect("get"), (2, 3));
        assert_eq!(stats.get("lib", "nope").expect("get"), (0, 0));

        stats.record("lib2", "apple", false, now_seconds()).expect("record");
        let aggregate = stats.aggregate("lib").expect("aggregate");
        assert_eq!(aggregate.total, 3);
        assert_eq!(aggregate.correct, 2);
        assert_eq!(aggregate.words_with_records, 1);
    }

    #[test]
    fn reads_legacy_schema_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("old.db");
        {
            let connection = Connection::open(&db_path).expect("open");
            connection
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS record (
                        lib_name TEXT, word TEXT, correct INTEGER DEFAULT 0,
                        total INTEGER DEFAULT 0, PRIMARY KEY (lib_name, word));
                     INSERT INTO record VALUES ('old_lib', 'apple', 5, 10);",
                )
                .expect("setup");
        }
        let mut stats = StatsRepository::open(&db_path).expect("open");
        assert_eq!(stats.get("old_lib", "apple").expect("get"), (5, 10));
        stats.record("old_lib", "apple", true, now_seconds()).expect("record");
        assert_eq!(stats.get("old_lib", "apple").expect("get"), (6, 11));
    }

    #[test]
    fn rejects_newer_schema_versions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("future.db");
        {
            let connection = Connection::open(&db_path).expect("open");
            connection
                .execute_batch("PRAGMA user_version = 99;")
                .expect("set version");
        }
        assert!(StatsRepository::open(&db_path).is_err());
    }

    #[test]
    fn daily_reports_trailing_week() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        stats.record("lib", "apple", true, now_seconds()).expect("record");
        stats.record("lib", "apple", false, now_seconds()).expect("record");
        let daily = stats.daily("lib", 7).expect("daily");
        assert_eq!(daily.len(), 7);
        let today = daily.last().expect("today");
        assert_eq!(today.total, 2);
        assert_eq!(today.correct, 1);
        assert_eq!(today.date.len(), 10);
        assert_eq!(stats.daily("lib", 7).expect("daily").len(), 7);
    }

    #[test]
    fn reset_clears_records_and_activity() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        stats.record("lib", "apple", true, now_seconds()).expect("record");
        stats.record("other", "apple", true, now_seconds()).expect("record");
        let removed = stats.reset_lib("lib").expect("reset");
        assert_eq!(removed, 1);
        assert_eq!(stats.aggregate("lib").expect("aggregate").total, 0);
        assert_eq!(stats.aggregate("other").expect("aggregate").total, 1);
        assert!(stats.daily("lib", 7).expect("daily").iter().all(|day| day.total == 0));
    }

    #[test]
    fn word_rows_include_last_practiced() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        let at = now_seconds();
        stats.record("lib", "apple", true, at).expect("record");
        let rows = stats.word_rows("lib").expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].last_at, Some(at));
    }

    #[test]
    fn merges_legacy_database() {
        let dir = tempfile::tempdir().expect("tempdir");
        let legacy_path = dir.path().join("legacy.db");
        {
            let connection = Connection::open(&legacy_path).expect("open");
            connection
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS record (
                        lib_name TEXT, word TEXT, correct INTEGER DEFAULT 0,
                        total INTEGER DEFAULT 0, PRIMARY KEY (lib_name, word));
                     INSERT INTO record VALUES ('lib', 'apple', 3, 10);
                     INSERT INTO record VALUES ('lib', 'banana', 1, 2);",
                )
                .expect("setup");
        }
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        stats.record("lib", "apple", true, now_seconds()).expect("record");
        let merged = stats.merge_legacy(&legacy_path).expect("merge");
        assert_eq!(merged, 2);
        assert_eq!(stats.get("lib", "apple").expect("get"), (4, 11));
        assert_eq!(stats.get("lib", "banana").expect("get"), (1, 2));
    }

    #[test]
    fn merge_rejects_current_database() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("stats.db");
        let mut stats = StatsRepository::open(&path).expect("open");
        assert!(stats.merge_legacy(&path).is_err());
    }

    #[test]
    fn merge_rejects_non_statistics_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let other = dir.path().join("other.db");
        Connection::open(&other).expect("open");
        let mut stats = StatsRepository::open(&dir.path().join("stats.db")).expect("open");
        assert!(stats.merge_legacy(&other).is_err());
    }
}
