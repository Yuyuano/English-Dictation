//! Unified error type for every fallible backend operation.
//!
//! Every command returns `Result<T, AppError>`; the type serializes to the
//! frontend as `{ code, message }` where `message` is written in Chinese and
//! safe to show directly in a toast/dialog.
use serde::ser::{Serialize, SerializeStruct, Serializer};

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Clone)]
pub enum AppError {
    /// Vocabulary-library problems: invalid names, malformed JSON, I/O failures.
    Library(String),
    /// Persistence problems: settings, atomically written files.
    Storage(String),
    /// Dictation-session state violations.
    Session(String),
    /// Speech engine problems (device missing, synthesis failed).
    Tts(String),
    /// Caller supplied invalid input that failed validation.
    InvalidInput(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Library(_) => "library_error",
            Self::Storage(_) => "storage_error",
            Self::Session(_) => "session_error",
            Self::Tts(_) => "tts_error",
            Self::InvalidInput(_) => "invalid_input",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Library(msg)
            | Self::Storage(msg)
            | Self::Session(msg)
            | Self::Tts(msg)
            | Self::InvalidInput(msg) => msg,
        }
    }

    pub fn library(message: impl Into<String>) -> Self {
        Self::Library(message.into())
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::Storage(message.into())
    }

    pub fn session(message: impl Into<String>) -> Self {
        Self::Session(message.into())
    }

    pub fn tts(message: impl Into<String>) -> Self {
        Self::Tts(message.into())
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for AppError {}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", self.message())?;
        state.end()
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Storage(format!("文件读写失败：{error}"))
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(format!("统计数据库错误：{error}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::Storage(format!("数据格式错误：{error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_code_and_message() {
        let error = AppError::library("词库名称不能为空");
        let value = serde_json::to_value(&error).expect("serialize");
        assert_eq!(value["code"], "library_error");
        assert_eq!(value["message"], "词库名称不能为空");
    }

    #[test]
    fn display_uses_message_only() {
        assert_eq!(
            AppError::invalid_input("参数错误").to_string(),
            "参数错误"
        );
    }
}
