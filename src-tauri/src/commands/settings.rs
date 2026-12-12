//! Settings commands + mapping helpers shared with other command modules.
use tauri::{AppHandle, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::settings::{validate_custom_url, TtsEngineKind};
use crate::storage::Settings;
use crate::tts::TtsConfig;

/// Map persisted settings onto the TTS worker configuration.
pub(crate) fn tts_config_from(settings: &Settings) -> TtsConfig {
    TtsConfig {
        rate_wpm: settings.tts_rate,
        volume: settings.tts_volume,
        repeat: settings.tts_repeat,
        voice_id: settings.tts_voice.clone(),
        engine: settings.tts_engine,
        online_voice: settings.tts_online_voice.clone(),
        custom_url: settings.tts_custom_url.clone(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    Ok(state.settings_snapshot())
}

/// Persist settings (clamped + validated), update the speech worker and apply
/// material changes.
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> AppResult<Settings> {
    let previous_acrylic = state.settings_snapshot().acrylic;
    let mut sanitized = settings.sanitized();
    // The custom engine is useless without a well-formed URL template, so an
    // invalid one is rejected here with a structured error instead of silently
    // degrading at speak time.
    if sanitized.tts_engine == TtsEngineKind::Custom {
        let url = sanitized.tts_custom_url.as_deref().ok_or_else(|| {
            AppError::invalid_input("请填写自定义在线语音 URL（必须包含 {text} 占位符）")
        })?;
        sanitized.tts_custom_url = Some(validate_custom_url(url)?);
    }
    state.settings_store.save(&sanitized)?;
    state.set_settings(sanitized.clone());
    // Rebuild the engines when the engine/voice/URL changed; cheap no-op otherwise.
    state.tts.reconfigure(tts_config_from(&sanitized));
    if previous_acrylic != sanitized.acrylic {
        if let Some(window) = app.get_webview_window("main") {
            let material = crate::window_material::apply(&window, sanitized.acrylic);
            state.set_material(material);
        }
    }
    Ok(sanitized)
}