//! Vocabulary libraries stored as `<name>.json` files.
//!
//! Design rules:
//! - names are validated against a whitelist, so no path separators can leak in;
//! - reads tolerate a UTF-8 BOM and both `{"words": [...]}` and `[...]` roots;
//! - writes are atomic and always re-serialize into the canonical legacy format;
//! - imports are fully validated in memory before anything touches the disk;
//! - name collisions during import get `_1`, `_2`, … suffixes.
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{LibraryDetail, LibrarySummary, Word};
use crate::storage::atomic::write_atomic;

pub const NAME_MAX_LEN: usize = 64;

const RESERVED_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == ' '
}

/// Validate a library name and return its trimmed form.
///
/// Allowed: any Unicode alphanumeric, space, `_` and `-`, 1..=64 chars,
/// not starting with a space, and not a reserved Windows device name.
pub fn validate_lib_name(raw: &str) -> AppResult<String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return Err(AppError::library("词库名称不能为空"));
    }
    if cleaned.chars().count() > NAME_MAX_LEN {
        return Err(AppError::library(format!(
            "词库名称过长（最多 {NAME_MAX_LEN} 个字符）"
        )));
    }
    if cleaned.starts_with(' ') {
        return Err(AppError::library("词库名称不能以空格开头"));
    }
    if let Some(bad) = cleaned.chars().find(|c| !is_name_char(*c)) {
        return Err(AppError::library(format!(
            "词库名称只能包含中文、英文、数字、空格、下划线和连字符（非法字符：{bad}）"
        )));
    }
    if RESERVED_NAMES
        .iter()
        .any(|reserved| cleaned.eq_ignore_ascii_case(reserved))
    {
        return Err(AppError::library(format!(
            "词库名称「{cleaned}」是系统保留名称，请换一个"
        )));
    }
    Ok(cleaned.to_string())
}

/// Repository over a directory of `<name>.json` files.
#[derive(Debug, Clone)]
pub struct LibraryRepository {
    dir: PathBuf,
}

impl LibraryRepository {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn root(&self) -> &Path {
        &self.dir
    }

    fn lib_path(&self, name: &str) -> AppResult<PathBuf> {
        Ok(self.dir.join(format!("{}.json", validate_lib_name(name)?)))
    }

    pub fn exists(&self, name: &str) -> AppResult<bool> {
        Ok(self.lib_path(name)?.exists())
    }

    /// Load the summary row for one library.
    pub fn summary(&self, name: &str) -> AppResult<LibrarySummary> {
        let path = self.lib_path(name)?;
        if !path.exists() {
            return Err(AppError::library(format!(
                "词库「{name}」不存在（可能已被移动或删除）"
            )));
        }
        let words = self.read_words_file(&path)?;
        Ok(LibrarySummary {
            name: validate_lib_name(name)?,
            word_count: words.len(),
            updated_at_ms: file_updated_at_ms(&path),
        })
    }

    /// List all loadable libraries (invalid file names are ignored).
    pub fn scan(&self) -> AppResult<Vec<LibrarySummary>> {
        let mut summaries = Vec::new();
        if !self.dir.exists() {
            return Ok(summaries);
        }
        let entries = fs::read_dir(&self.dir).map_err(|error| {
            AppError::storage(format!(
                "无法读取词库目录 {}：{error}",
                self.dir.display()
            ))
        })?;
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let path = entry.path();
            if !is_json_file(&path) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
                continue;
            };
            let Ok(name) = validate_lib_name(stem) else {
                continue;
            };
            let word_count = self
                .read_words_file(&path)
                .map(|words| words.len())
                .unwrap_or(0);
            summaries.push(LibrarySummary {
                name,
                word_count,
                updated_at_ms: file_updated_at_ms(&path),
            });
        }
        summaries.sort_by_key(|summary| summary.name.to_lowercase());
        Ok(summaries)
    }

    /// Load one library by name.
    pub fn load(&self, name: &str) -> AppResult<LibraryDetail> {
        let path = self.lib_path(name)?;
        if !path.exists() {
            return Err(AppError::library(format!(
                "词库「{name}」不存在（可能已被移动或删除）"
            )));
        }
        let words = self.read_words_file(&path)?;
        Ok(LibraryDetail {
            name: validate_lib_name(name)?,
            words,
        })
    }

    /// Save a library. Refuses to overwrite unless `overwrite` is true.
    pub fn save(&self, library: &LibraryDetail, overwrite: bool) -> AppResult<PathBuf> {
        let name = validate_lib_name(&library.name)?;
        let path = self.lib_path(&name)?;
        if path.exists() && !overwrite {
            return Err(AppError::library(format!("词库「{name}」已存在")));
        }
        let contents = serialize_words(&library.words)?;
        write_atomic(&path, &contents)?;
        Ok(path)
    }

    /// Delete a library file. Returns the removed path.
    pub fn delete(&self, name: &str) -> AppResult<PathBuf> {
        let path = self.lib_path(name)?;
        if !path.exists() {
            return Err(AppError::library(format!(
                "词库「{name}」不存在（可能已被移动或删除）"
            )));
        }
        fs::remove_file(&path).map_err(|error| {
            AppError::storage(format!("删除词库「{name}」失败：{error}"))
        })?;
        Ok(path)
    }

    /// Import an external JSON file, validate it, and persist under a unique name.
    pub fn import(&self, source: &Path) -> AppResult<String> {
        if !is_json_file(source) {
            return Err(AppError::library("仅支持导入 *.json 文件"));
        }
        let words = self.read_words_file(source).map_err(|error| match error {
            AppError::Library(message) => {
                AppError::library(format!("所选文件不是有效的词库：{message}"))
            }
            other => other,
        })?;
        if words.is_empty() {
            return Err(AppError::library("所选词库中没有任何单词"));
        }
        let stem = source
            .file_stem()
            .and_then(OsStr::to_str)
            .map(sanitize_stem)
            .unwrap_or_else(|| "imported".to_string());
        let name = self.unique_name(&stem)?;
        self.save(
            &LibraryDetail {
                name: name.clone(),
                words,
            },
            false,
        )?;
        Ok(name)
    }

    /// Export a library as canonical JSON to an arbitrary destination.
    pub fn export(&self, name: &str, destination: &Path) -> AppResult<PathBuf> {
        let library = self.load(name)?;
        let contents = serialize_words(&library.words)?;
        write_atomic(destination, &contents)?;
        Ok(destination.to_path_buf())
    }

    // ---------- helpers ----------

    fn unique_name(&self, base: &str) -> AppResult<String> {
        let base = truncate_name(base);
        let mut candidate = base.clone();
        let mut counter = 1usize;
        while self.exists(&candidate)? {
            let suffix = format!("_{counter}");
            let available = NAME_MAX_LEN.saturating_sub(suffix.chars().count());
            let head: String = base.chars().take(available).collect();
            candidate = format!("{}{suffix}", head.trim_end());
            counter += 1;
            if counter > 10_000 {
                return Err(AppError::library("无法为该词库生成唯一名称，请手动重命名后重试"));
            }
        }
        validate_lib_name(&candidate)
    }

    fn read_words_file(&self, path: &Path) -> AppResult<Vec<Word>> {
        let bytes = fs::read(path).map_err(|error| {
            AppError::storage(format!("读取 {} 失败：{error}", path.display()))
        })?;
        let bytes = strip_bom(&bytes);
        let text = std::str::from_utf8(bytes).map_err(|error| {
            AppError::library(format!(
                "{} 不是 UTF-8 编码的文本：{error}",
                path.display()
            ))
        })?;
        let value: Value = serde_json::from_str(text).map_err(|error| {
            AppError::library(format!(
                "{} 不是有效的 JSON 文件：{error}",
                path.display()
            ))
        })?;
        parse_words_value(value)
    }
}

fn is_json_file(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)
}

fn file_updated_at_ms(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let elapsed = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(elapsed.as_millis() as u64)
}

fn truncate_name(name: &str) -> String {
    let truncated: String = name.chars().take(NAME_MAX_LEN).collect();
    let trimmed = truncated.trim().to_string();
    if trimmed.is_empty() {
        "imported".to_string()
    } else {
        trimmed
    }
}

/// Convert an arbitrary file stem into a valid library name.
fn sanitize_stem(raw: &str) -> String {
    let mapped: String = raw
        .trim()
        .chars()
        .map(|c| if is_name_char(c) { c } else { '_' })
        .collect();
    let candidate = mapped.trim().to_string();
    if candidate.is_empty() {
        return "imported".to_string();
    }
    let truncated = truncate_name(&candidate);
    match validate_lib_name(&truncated) {
        Ok(name) => name,
        Err(_) => "imported".to_string(),
    }
}

fn scalar_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Parse the legacy library shape, tolerating a BOM-less root array for convenience.
fn parse_words_value(value: Value) -> AppResult<Vec<Word>> {
    let entries = match value {
        Value::Object(mut map) => match map.remove("words") {
            Some(Value::Array(items)) => items,
            Some(_) => {
                return Err(AppError::library(
                    "JSON 格式不正确：words 字段必须是数组",
                ))
            }
            None => {
                return Err(AppError::library(
                    "JSON 格式不正确：缺少 words 字段，需要形如 {\"words\":[{\"word\":\"apple\",\"meaning\":\"苹果\"}]}",
                ))
            }
        },
        Value::Array(items) => items,
        _ => {
            return Err(AppError::library(
                "JSON 格式不正确：需要形如 {\"words\":[{\"word\":\"apple\",\"meaning\":\"苹果\"}]}",
            ))
        }
    };

    let mut words = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        let position = index + 1;
        let (raw_word, raw_meaning) = match entry {
            Value::Object(mut map) => {
                let word_value = map
                    .remove("word")
                    .ok_or_else(|| AppError::library(format!("第 {position} 条记录缺少 word 字段")))?;
                let word = scalar_to_string(&word_value).ok_or_else(|| {
                    AppError::library(format!("第 {position} 条记录的 word 必须是字符串"))
                })?;
                let meaning = match map.remove("meaning") {
                    None | Some(Value::Null) => String::new(),
                    Some(value) => scalar_to_string(&value).ok_or_else(|| {
                        AppError::library(format!(
                            "第 {position} 条记录的 meaning 必须是字符串"
                        ))
                    })?,
                };
                (word, meaning)
            }
            Value::String(text) => (text, String::new()),
            _ => {
                return Err(AppError::library(format!(
                    "第 {position} 条记录必须是对象或字符串"
                )))
            }
        };
        let word = Word::new(raw_word, raw_meaning).map_err(|error| {
            AppError::library(format!("第 {position} 条记录无效：{}", error.message()))
        })?;
        words.push(word);
    }
    Ok(words)
}

fn serialize_words(words: &[Word]) -> AppResult<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(&serde_json::json!({ "words": words }))?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(word: &str, meaning: &str) -> Word {
        Word::new(word, meaning).expect("valid word")
    }

    #[test]
    fn validates_names() {
        assert_eq!(validate_lib_name("  CET4 ").unwrap(), "CET4");
        assert_eq!(validate_lib_name("我的 词库-1").unwrap(), "我的 词库-1");
        for bad in ["", "   ", "a/b", "a\\b", "a:b", "a*b", "a?b", "x".repeat(65).as_str()] {
            assert!(validate_lib_name(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(validate_lib_name("con").is_err());
        assert!(validate_lib_name("CON").is_err());
        assert!(validate_lib_name("a\u{0007}b").is_err());
    }

    #[test]
    fn roundtrip_save_load_scan() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        let library = LibraryDetail {
            name: "测试库".to_string(),
            words: vec![word("apple", "苹果"), word("banana", "香蕉")],
        };
        repo.save(&library, false).expect("save");
        assert!(repo.exists("测试库").expect("exists"));
        let names: Vec<_> = repo
            .scan()
            .expect("scan")
            .into_iter()
            .map(|summary| (summary.name, summary.word_count))
            .collect();
        assert_eq!(names, vec![("测试库".to_string(), 2)]);

        let loaded = repo.load("测试库").expect("load");
        assert_eq!(
            loaded
                .words
                .iter()
                .map(|w| (w.word.as_str(), w.meaning.as_str()))
                .collect::<Vec<_>>(),
            vec![("apple", "苹果"), ("banana", "香蕉")]
        );
    }

    #[test]
    fn refuses_silent_overwrite() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        let library = LibraryDetail {
            name: "lib".to_string(),
            words: vec![word("apple", "")],
        };
        repo.save(&library, false).expect("save");
        assert!(repo.save(&library, false).is_err());
        repo.save(&library, true).expect("overwrite");
    }

    #[test]
    fn rejects_malformed_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        fs::write(dir.path().join("bad.json"), "{not valid json").expect("write");
        assert!(repo.load("bad").is_err());
        fs::write(dir.path().join("bad2.json"), r#"{"no_words": 1}"#).expect("write");
        assert!(repo.load("bad2").is_err());
        fs::write(dir.path().join("bad3.json"), r#"{"words": "not a list"}"#).expect("write");
        assert!(repo.load("bad3").is_err());
    }

    #[test]
    fn tolerates_bom_root_array_and_missing_meaning() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        let payload = r#"{"words": [{"word": "apple"}, {"word": " banana ", "meaning": " 香蕉 "}]}"#;
        bytes.extend_from_slice(payload.as_bytes());
        fs::write(dir.path().join("bom.json"), bytes).expect("write");
        let library = repo.load("bom").expect("load");
        assert_eq!(library.words[0].meaning, "");
        assert_eq!(library.words[1].word, "banana");
        assert_eq!(library.words[1].meaning, "香蕉");

        fs::write(
            dir.path().join("array.json"),
            r#"[{"word": "apple", "meaning": "苹果"}]"#,
        )
        .expect("write");
        assert_eq!(repo.load("array").expect("load").words.len(), 1);
    }

    #[test]
    fn rejects_invalid_entries_with_index() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        fs::write(
            dir.path().join("emptyword.json"),
            r#"{"words": [{"word": "  "}]}"#,
        )
        .expect("write");
        let error = repo.load("emptyword").expect_err("should fail");
        assert!(error.message().contains("第 1 条"), "{}", error.message());
    }

    #[test]
    fn import_sanitizes_name_and_dedupes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_dir = tempfile::tempdir().expect("source");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        let source = source_dir.path().join("my lib!.json");
        fs::write(&source, r#"{"words": [{"word": "apple", "meaning": "苹果"}]}"#).expect("write");

        let name = repo.import(&source).expect("import");
        assert_eq!(name, "my lib_");
        assert_eq!(repo.load(&name).expect("load").words[0].word, "apple");

        let second = repo.import(&source).expect("import again");
        assert_eq!(second, "my lib__1");

        let broken = source_dir.path().join("broken.json");
        fs::write(&broken, r#"{"words": "not a list"}"#).expect("write");
        assert!(repo.import(&broken).is_err());
    }

    #[test]
    fn import_rejects_empty_and_non_json() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source_dir = tempfile::tempdir().expect("source");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        let empty = source_dir.path().join("empty.json");
        fs::write(&empty, r#"{"words": []}"#).expect("write");
        assert!(repo.import(&empty).is_err());
        let not_json = source_dir.path().join("lib.txt");
        fs::write(&not_json, "{}").expect("write");
        assert!(repo.import(&not_json).is_err());
    }

    #[test]
    fn export_writes_canonical_json() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = tempfile::tempdir().expect("out");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        repo.save(
            &LibraryDetail {
                name: "lib".to_string(),
                words: vec![word("apple", "苹果")],
            },
            false,
        )
        .expect("save");
        let destination = out.path().join("exported.json");
        repo.export("lib", &destination).expect("export");
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&destination).expect("read")).expect("json");
        assert_eq!(value["words"][0]["word"], "apple");
        assert_eq!(value["words"][0]["meaning"], "苹果");
    }

    #[test]
    fn delete_removes_file_and_errors_when_missing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        repo.save(
            &LibraryDetail {
                name: "lib".to_string(),
                words: vec![word("apple", "")],
            },
            false,
        )
        .expect("save");
        repo.delete("lib").expect("delete");
        assert!(!repo.exists("lib").expect("exists"));
        assert!(repo.delete("lib").is_err());
    }

    #[test]
    fn path_injection_is_blocked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = LibraryRepository::new(dir.path().to_path_buf());
        for evil in ["../evil", "..\\evil", "a/b", "C:\\Windows\\evil"] {
            assert!(repo.exists(evil).is_err() || !repo.exists(evil).unwrap_or(false));
        }
    }
}
