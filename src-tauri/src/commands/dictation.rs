//! Dictation-session commands. Scoring rules live in [`crate::dictation`]; this
//! layer only wires the session, statistics writes and TTS side effects.
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::dictation::Question;
use crate::error::{AppError, AppResult};
use crate::models::{QuestionView, RoundResultView, SessionView, SubmitResult, Word};
use crate::session::DictationSession;
use crate::state::AppState;
use crate::tts::TtsConfig;

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn tts_config(state: &AppState) -> TtsConfig {
    super::settings::tts_config_from(&state.settings_snapshot())
}

fn speak(state: &AppState, text: &str, repeat: u8) {
    state.tts.set_config(tts_config(state));
    state.tts.speak(text, Some(repeat));
}

fn history(state: &AppState, lib_name: &str, word: &str) -> AppResult<(i64, i64)> {
    let stats = state.stats_guard();
    stats.get(lib_name, word)
}

fn question_view(
    state: &AppState,
    lib_name: &str,
    question: &Question,
) -> AppResult<QuestionView> {
    let (history_correct, history_total) = history(state, lib_name, &question.word.word)?;
    Ok(QuestionView {
        index: question.index,
        total: question.total,
        meaning: question.word.meaning.clone(),
        has_meaning: !question.word.meaning.is_empty(),
        history_correct,
        history_total,
    })
}

fn select_words(all: &[Word], selected: Option<Vec<String>>) -> AppResult<Vec<Word>> {
    match selected {
        None => {
            if all.is_empty() {
                return Err(AppError::invalid_input("词库中没有任何单词，无法开始听写"));
            }
            Ok(all.to_vec())
        }
        Some(list) => {
            let wanted: HashSet<String> = list
                .iter()
                .map(|word| word.trim().to_lowercase())
                .filter(|word| !word.is_empty())
                .collect();
            if wanted.is_empty() {
                return Err(AppError::invalid_input("请至少选择一个单词再开始听写"));
            }
            let deck: Vec<Word> = all
                .iter()
                .filter(|word| wanted.contains(&word.key()))
                .cloned()
                .collect();
            if deck.is_empty() {
                return Err(AppError::invalid_input("所选单词在该词库中不存在"));
            }
            Ok(deck)
        }
    }
}

fn round_view(state: &AppState) -> AppResult<RoundResultView> {
    let (result, finished_all, total, elapsed_ms) = {
        let guard = state.session_guard();
        let session = guard
            .as_ref()
            .ok_or_else(|| AppError::session("当前没有进行中的听写"))?;
        (
            session.result(),
            session.round().is_finished(),
            session.total(),
            session.elapsed_ms(),
        )
    };
    Ok(RoundResultView {
        score: result.score(),
        answered: result.answered(),
        total,
        accuracy: result.accuracy(),
        finished_all,
        wrong_words: result.wrong_words(),
        round_words: result.round_words().to_vec(),
        duration_ms: elapsed_ms,
    })
}

/// Start a new round. `words = None` means "all words in the library".
#[tauri::command]
pub fn start_dictation(
    state: State<'_, AppState>,
    lib_name: String,
    words: Option<Vec<String>>,
) -> AppResult<QuestionView> {
    let library = state.libraries.load(&lib_name)?;
    let deck = select_words(&library.words, words)?;
    let repeat = state.settings_snapshot().tts_repeat;
    let session = DictationSession::new(library.name.clone(), deck)?;
    let question = session.question()?;
    let first_word = session.current_word()?;
    state.tts.stop();
    speak(state.inner(), &first_word.word, repeat);
    *state.session_guard() = Some(session);
    question_view(state.inner(), &library.name, &question)
}

/// Submit the current answer. Only the first submission is scored (enforced by
/// the domain state machine); statistics are written only when scored.
#[tauri::command]
pub fn submit_answer(state: State<'_, AppState>, text: String) -> AppResult<SubmitResult> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("请先输入拼写"));
    }
    if text.chars().count() > 200 {
        return Err(AppError::invalid_input("输入内容过长"));
    }
    let (lib_name, outcome, answered, total) = {
        let mut guard = state.session_guard();
        let session = guard
            .as_mut()
            .ok_or_else(|| AppError::session("当前没有进行中的听写，请先从词库开始一轮"))?;
        let outcome = session
            .round_mut()
            .submit(&text)
            .map_err(|error| AppError::session(error.to_string()))?;
        (
            session.lib_name().to_string(),
            outcome,
            session.answered(),
            session.total(),
        )
    };
    if outcome.scored {
        let mut stats = state.stats_guard();
        stats.record(
            &lib_name,
            &outcome.word.word,
            outcome.correct,
            now_seconds(),
        )?;
    }
    let (history_correct, history_total) = {
        let stats = state.stats_guard();
        stats.get(&lib_name, &outcome.word.word)?
    };
    Ok(SubmitResult {
        correct: outcome.correct,
        scored: outcome.scored,
        expected: outcome.expected,
        meaning: outcome.word.meaning,
        history_correct,
        history_total,
        answered,
        total,
    })
}

/// Advance to the next question; returns `None` when the round is finished.
#[tauri::command]
pub fn advance_question(state: State<'_, AppState>) -> AppResult<Option<QuestionView>> {
    let (lib_name, next) = {
        let mut guard = state.session_guard();
        let session = guard
            .as_mut()
            .ok_or_else(|| AppError::session("当前没有进行中的听写"))?;
        let lib_name = session.lib_name().to_string();
        let next = session.round_mut().advance();
        (lib_name, next)
    };
    match next {
        None => {
            state.tts.stop();
            Ok(None)
        }
        Some(question) => {
            let repeat = state.settings_snapshot().tts_repeat;
            speak(state.inner(), &question.word.word, repeat);
            let view = question_view(state.inner(), &lib_name, &question)?;
            Ok(Some(view))
        }
    }
}

/// Replay the current word once.
#[tauri::command]
pub fn replay_current(state: State<'_, AppState>) -> AppResult<()> {
    let word = {
        let guard = state.session_guard();
        let session = guard
            .as_ref()
            .ok_or_else(|| AppError::session("当前没有进行中的听写"))?;
        session.current_word()?
    };
    speak(state.inner(), &word.word, 1);
    Ok(())
}

/// Current round summary (works for finished rounds and early "结束").
#[tauri::command]
pub fn get_round_result(state: State<'_, AppState>) -> AppResult<RoundResultView> {
    round_view(state.inner())
}

#[tauri::command]
pub fn end_dictation(state: State<'_, AppState>) -> AppResult<RoundResultView> {
    state.tts.stop();
    round_view(state.inner())
}

/// Drop the session (leave the dictation screen).
#[tauri::command]
pub fn clear_dictation(state: State<'_, AppState>) -> AppResult<()> {
    state.tts.stop();
    *state.session_guard() = None;
    Ok(())
}

/// Live session snapshot for restoring the dictation screen after navigation.
#[tauri::command]
pub fn get_dictation_session(state: State<'_, AppState>) -> AppResult<Option<SessionView>> {
    let info = {
        let guard = state.session_guard();
        match guard.as_ref() {
            None => None,
            Some(session) => {
                if session.round().is_finished() {
                    None
                } else {
                    Some((
                        session.lib_name().to_string(),
                        session.question()?,
                        session.answered(),
                        session.total(),
                    ))
                }
            }
        }
    };
    let Some((lib_name, question, answered, total)) = info else {
        return Ok(None);
    };
    let view = question_view(state.inner(), &lib_name, &question)?;
    Ok(Some(SessionView {
        lib_name,
        question: view,
        answered,
        total,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Vec<Word> {
        vec![
            Word::new("apple", "苹果").expect("word"),
            Word::new("Banana", "香蕉").expect("word"),
        ]
    }

    #[test]
    fn selection_all_and_case_insensitive() {
        let all = words();
        assert_eq!(select_words(&all, None).expect("all").len(), 2);
        let deck = select_words(&all, Some(vec!["APPLE".to_string()])).expect("selected");
        assert_eq!(deck.len(), 1);
        assert_eq!(deck[0].word, "apple");
        assert!(select_words(&all, Some(vec!["missing".to_string()])).is_err());
        assert!(select_words(&all, Some(vec!["  ".to_string()])).is_err());
    }
}
