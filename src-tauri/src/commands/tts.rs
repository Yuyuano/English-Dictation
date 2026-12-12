//! Speech commands exposed to the UI.
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::models::TtsStatus;
use crate::state::AppState;

use super::settings::tts_config_from;

/// Speak an arbitrary word/phrase (used by word rows and the settings test).
#[tauri::command]
pub fn speak_word(
    state: State<'_, AppState>,
    word: String,
    repeat: Option<u8>,
) -> AppResult<()> {
    let text = word.trim();
    if text.is_empty() {
        return Err(AppError::invalid_input("朗读文本不能为空"));
    }
    if text.chars().count() > 200 {
        return Err(AppError::invalid_input("朗读文本过长"));
    }
    let settings = state.settings_snapshot();
    state.tts.set_config(tts_config_from(&settings));
    let repeat = repeat.unwrap_or(settings.tts_repeat).clamp(1, 5);
    state.tts.speak(text, Some(repeat));
    Ok(())
}

#[tauri::command]
pub fn stop_speaking(state: State<'_, AppState>) -> AppResult<()> {
    state.tts.stop();
    Ok(())
}

#[tauri::command]
pub fn get_tts_status(state: State<'_, AppState>) -> AppResult<TtsStatus> {
    Ok(state.tts.status())
}
