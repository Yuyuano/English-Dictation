//! Single in-flight dictation session.
//!
//! The session owns the pure [`DictationRound`] state machine plus wall-clock
//! timing. Commands translate its output into IPC DTOs; statistics writes stay
//! in the command layer so the state machine remains free of I/O.
use std::time::Instant;

use crate::dictation::{DictationRound, Question, RoundResult};
use crate::error::{AppError, AppResult};
use crate::models::Word;

pub struct DictationSession {
    lib_name: String,
    round: DictationRound,
    started_at: Instant,
}

impl DictationSession {
    /// Create a session over the selected words. Empty selections are rejected
    /// here so no empty round can ever reach the UI.
    pub fn new(lib_name: impl Into<String>, words: Vec<Word>) -> AppResult<Self> {
        if words.is_empty() {
            return Err(AppError::invalid_input("请至少选择一个单词再开始听写"));
        }
        Ok(Self {
            lib_name: lib_name.into(),
            round: DictationRound::new(words),
            started_at: Instant::now(),
        })
    }

    pub fn lib_name(&self) -> &str {
        &self.lib_name
    }

    pub fn round(&self) -> &DictationRound {
        &self.round
    }

    pub fn round_mut(&mut self) -> &mut DictationRound {
        &mut self.round
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    /// Current question, or a session error when the round is already finished.
    pub fn question(&self) -> AppResult<Question> {
        self.round
            .question()
            .ok_or_else(|| AppError::session("本轮听写已结束"))
    }

    /// Current word (used for replay). Never exposed directly to the UI.
    pub fn current_word(&self) -> AppResult<Word> {
        self.round
            .current_word()
            .cloned()
            .ok_or_else(|| AppError::session("本轮听写已结束"))
    }

    pub fn answered(&self) -> usize {
        self.round.answered()
    }

    pub fn total(&self) -> usize {
        self.round.total()
    }

    pub fn result(&self) -> RoundResult {
        self.round.result()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Vec<Word> {
        vec![
            Word::new("apple", "苹果").expect("word"),
            Word::new("banana", "香蕉").expect("word"),
        ]
    }

    #[test]
    fn rejects_empty_selection() {
        assert!(DictationSession::new("lib", Vec::new()).is_err());
    }

    #[test]
    fn tracks_progress_and_timing() {
        let mut session = DictationSession::new("lib", words()).expect("session");
        assert_eq!(session.lib_name(), "lib");
        assert_eq!(session.total(), 2);
        let question = session.question().expect("question");
        session
            .round_mut()
            .submit(&question.word.word)
            .expect("submit");
        assert_eq!(session.answered(), 1);
        assert!(session.elapsed_ms() < 60_000);
    }

    #[test]
    fn finished_round_reports_session_error() {
        let mut session = DictationSession::new("lib", words()).expect("session");
        while !session.round().is_finished() {
            let question = session.question().expect("question");
            session
                .round_mut()
                .submit(&question.word.word)
                .expect("submit");
            session.round_mut().advance();
        }
        assert!(session.question().is_err());
        assert!(session.current_word().is_err());
        assert_eq!(session.result().answered(), 2);
    }
}
