//! Domain value objects shared by every backend module.
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const MAX_WORD_LEN: usize = 120;
pub const MAX_MEANING_LEN: usize = 240;

/// One dictation word plus its (optional) Chinese meaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub word: String,
    #[serde(default)]
    pub meaning: String,
}

impl Word {
    /// Construct a validated word. Empty words are rejected; both fields are trimmed.
    pub fn new(word: impl AsRef<str>, meaning: impl AsRef<str>) -> AppResult<Self> {
        let word = word.as_ref().trim().to_string();
        let meaning = meaning.as_ref().trim().to_string();
        if word.is_empty() {
            return Err(AppError::invalid_input("单词不能为空"));
        }
        if word.chars().count() > MAX_WORD_LEN {
            return Err(AppError::invalid_input(format!(
                "单词过长（最多 {MAX_WORD_LEN} 个字符）"
            )));
        }
        if meaning.chars().count() > MAX_MEANING_LEN {
            return Err(AppError::invalid_input(format!(
                "释义过长（最多 {MAX_MEANING_LEN} 个字符）"
            )));
        }
        Ok(Self { word, meaning })
    }

    /// Stable identity used for de-duplication and selection (case-insensitive).
    pub fn key(&self) -> String {
        self.word.to_lowercase()
    }
}

/// Lightweight row rendered in the library sidebar/list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySummary {
    pub name: String,
    pub word_count: usize,
    /// File modification time in Unix milliseconds, when available.
    pub updated_at_ms: Option<u64>,
}

/// Fully loaded vocabulary library.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDetail {
    pub name: String,
    pub words: Vec<Word>,
}

/// Payload the frontend receives when a question becomes current.
///
/// The expected spelling is deliberately **not** part of this payload; the
/// answer is only revealed by a submit result. The UI stays honest even if a
/// devtools panel is opened.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    /// 1-based index of the current question.
    pub index: usize,
    pub total: usize,
    pub meaning: String,
    pub has_meaning: bool,
    /// Per-word historical accuracy for context (0 / 0 means never practiced).
    pub history_correct: i64,
    pub history_total: i64,
}

/// Outcome of a single answer submission.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitResult {
    /// Whether the submitted spelling matched.
    pub correct: bool,
    /// `false` means this was a practice re-answer and did not affect statistics.
    pub scored: bool,
    /// The correct spelling, revealed for feedback.
    pub expected: String,
    /// Display meaning of the current word.
    pub meaning: String,
    pub history_correct: i64,
    pub history_total: i64,
    /// Number of scored questions so far in this round.
    pub answered: usize,
    pub total: usize,
}

/// Final (or early-ended) summary of a dictation round.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundResultView {
    pub score: usize,
    pub answered: usize,
    pub total: usize,
    /// `score / answered` in the 0.0..=1.0 range (0.0 when nothing was answered).
    pub accuracy: f64,
    /// Whether every deck card was consumed (i.e. the round was not ended early).
    pub finished_all: bool,
    pub wrong_words: Vec<Word>,
    /// All words of this round, used by "再来一轮".
    pub round_words: Vec<Word>,
    /// Wall-clock duration of the round in milliseconds.
    pub duration_ms: u64,
}

/// Live snapshot of an in-flight round (used when navigating back to the quiz).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub lib_name: String,
    pub question: QuestionView,
    pub answered: usize,
    pub total: usize,
}

/// Per-word statistics row shown in the stats table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordStat {
    pub word: String,
    pub meaning: String,
    pub correct: i64,
    pub total: i64,
    /// `correct / total` in the 0.0..=1.0 range.
    pub rate: f64,
    /// Last time this word was practiced (Unix seconds), when known.
    pub last_practiced_at: Option<i64>,
}

/// One day of practice activity (local date, `YYYY-MM-DD`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyStat {
    pub date: String,
    pub total: i64,
    pub correct: i64,
}

/// Aggregated statistics for one library.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsOverview {
    pub lib_name: String,
    pub total_attempts: i64,
    pub correct_attempts: i64,
    pub accuracy: f64,
    pub practiced_words: i64,
    pub library_words: usize,
    pub today_total: i64,
    pub today_correct: i64,
    /// Oldest-to-newest activity for the trailing 7 days (today last).
    pub last7: Vec<DailyStat>,
    pub words: Vec<WordStat>,
}

/// One recognized system voice.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
}

/// Current speech-engine capability report shown in settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatus {
    /// Whether an engine is ready to read aloud right now.
    pub available: bool,
    /// Short human readable engine name, e.g. "微软在线语音（Edge）".
    pub engine: String,
    /// Machine-readable engine id: `microsoft` | `google` | `custom` | `system` | `none`.
    pub kind: String,
    /// `true` when the preferred engine failed and the offline engine took over.
    pub fallback: bool,
    /// `true` when the active engine needs the network.
    pub online: bool,
    pub voices: Vec<VoiceInfo>,
    pub message: Option<String>,
}

impl TtsStatus {
    /// Initial snapshot before the worker has resolved an engine.
    pub fn initializing() -> Self {
        Self {
            available: false,
            engine: "语音引擎".to_string(),
            kind: "none".to_string(),
            fallback: false,
            online: false,
            voices: Vec::new(),
            message: Some("语音引擎正在初始化…".to_string()),
        }
    }

    /// Snapshot when no engine at all could be created.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            available: false,
            engine: "语音引擎不可用".to_string(),
            kind: "none".to_string(),
            fallback: false,
            online: false,
            voices: Vec::new(),
            message: Some(message.into()),
        }
    }
}

