//! Vocabulary-library commands.
use std::collections::HashMap;
use std::path::Path;

use tauri::State;

use crate::error::{AppError, AppResult};
use crate::models::{LibraryDetail, LibrarySummary, Word};
use crate::state::AppState;
use crate::storage::library::validate_lib_name;

fn validated_words(words: Vec<Word>) -> AppResult<Vec<Word>> {
    if words.is_empty() {
        return Err(AppError::invalid_input("请至少录入一个单词"));
    }
    let mut validated = Vec::with_capacity(words.len());
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (index, candidate) in words.into_iter().enumerate() {
        let position = index + 1;
        let word = Word::new(candidate.word, candidate.meaning).map_err(|error| {
            AppError::invalid_input(format!("第 {position} 条单词无效：{}", error.message()))
        })?;
        let key = word.key();
        if let Some(previous) = seen.insert(key, position) {
            return Err(AppError::invalid_input(format!(
                "存在重复单词「{}」（第 {previous} 条与第 {position} 条）",
                word.word
            )));
        }
        validated.push(word);
    }
    Ok(validated)
}

#[tauri::command]
pub fn load_library(state: State<'_, AppState>, name: String) -> AppResult<LibraryDetail> {
    state.libraries.load(&name)
}

#[tauri::command]
pub fn create_library(
    state: State<'_, AppState>,
    name: String,
    words: Vec<Word>,
    overwrite: bool,
) -> AppResult<LibrarySummary> {
    let name = validate_lib_name(&name)?;
    let words = validated_words(words)?;
    state
        .libraries
        .save(&LibraryDetail {
            name: name.clone(),
            words,
        }, overwrite)?;
    state.libraries.summary(&name)
}

#[tauri::command]
pub fn update_library(
    state: State<'_, AppState>,
    name: String,
    words: Vec<Word>,
) -> AppResult<LibrarySummary> {
    let name = validate_lib_name(&name)?;
    if !state.libraries.exists(&name)? {
        return Err(AppError::library(format!("词库「{name}」不存在")));
    }
    let words = validated_words(words)?;
    state
        .libraries
        .save(&LibraryDetail {
            name: name.clone(),
            words,
        }, true)?;
    state.libraries.summary(&name)
}

#[tauri::command]
pub fn delete_library(state: State<'_, AppState>, name: String) -> AppResult<()> {
    state.libraries.delete(&name)?;
    Ok(())
}

#[tauri::command]
pub fn import_library(state: State<'_, AppState>, path: String) -> AppResult<LibrarySummary> {
    let name = state.libraries.import(Path::new(path.trim()))?;
    state.libraries.summary(&name)
}

#[tauri::command]
pub fn export_library(
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> AppResult<()> {
    state.libraries.export(&name, Path::new(path.trim()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_word_list() {
        assert!(validated_words(Vec::new()).is_err());
    }

    #[test]
    fn rejects_duplicate_words_case_insensitively() {
        let error = validated_words(vec![
            Word::new("apple", "苹果").expect("word"),
            Word::new("Apple", "苹果").expect("word"),
        ])
        .expect_err("should reject");
        assert!(error.message().contains("重复"));
    }

    #[test]
    fn accepts_valid_words() {
        let words = validated_words(vec![
            Word::new(" apple ", "苹果").expect("word"),
            Word::new("look forward to", "期待").expect("word"),
        ])
        .expect("valid");
        assert_eq!(words[0].word, "apple");
        assert_eq!(words[1].word, "look forward to");
    }
}
