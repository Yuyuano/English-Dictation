//! Tauri command layer (thin): validate inputs, call domain/repositories, map to DTOs.
//!
//! Every command returns `Result<T, AppError>`; `AppError` serializes to
//! `{ code, message }` and messages are user-facing Chinese text.
pub mod dictation;
pub mod library;
pub mod settings;
pub mod stats;
pub mod tts;

use std::fs;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::{AppError, AppResult};
use crate::models::{LibrarySummary, TtsStatus};
use crate::state::AppState;
use crate::storage::Settings;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialInfo {
    /// Whether the user wants acrylic (from settings).
    pub acrylic: bool,
    /// Whether a real OS blur path is available on this machine.
    pub supported: bool,
    /// Diagnostic reason (fallback used / unsupported) for the settings page.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub version: String,
    pub data_dir: String,
    pub libraries: Vec<LibrarySummary>,
    pub settings: Settings,
    pub tts: TtsStatus,
    pub material: MaterialInfo,
    pub warnings: Vec<String>,
}

/// Initial state snapshot for the frontend (libraries, settings, TTS readiness).
#[tauri::command]
pub fn get_bootstrap(state: State<'_, AppState>) -> AppResult<BootstrapPayload> {
    let libraries = state.libraries.scan()?;
    let settings = state.settings_snapshot();
    let material_state = state.material_snapshot();
    let material_info = MaterialInfo {
        acrylic: settings.acrylic,
        supported: material_state.acrylic_supported,
        reason: material_state.reason.clone(),
    };
    let mut warnings = Vec::new();
    if let Some(warning) = state.storage_warning_snapshot() {
        warnings.push(warning);
    }
    Ok(BootstrapPayload {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.paths.root().display().to_string(),
        libraries,
        settings,
        tts: state.tts.status(),
        material: material_info,
        warnings,
    })
}

/// List libraries (used to refresh after create/delete/import).
#[tauri::command]
pub fn list_libraries(state: State<'_, AppState>) -> AppResult<Vec<LibrarySummary>> {
    state.libraries.scan()
}

/// Reveal the window once the frontend has painted its first frame.
#[tauri::command]
pub fn window_ready(app: AppHandle) -> AppResult<()> {
    match app.get_webview_window("main") {
        Some(window) => {
            window
                .show()
                .map_err(|error| AppError::storage(format!("显示窗口失败：{error}")))?;
            let _ = window.set_focus();
            Ok(())
        }
        None => Ok(()),
    }
}

/// Runtime acrylic toggle from the settings page. Returns the effective state.
#[tauri::command]
pub fn set_window_material(
    app: AppHandle,
    state: State<'_, AppState>,
    acrylic: bool,
) -> AppResult<bool> {
    let mut settings = state.settings_snapshot();
    settings.acrylic = acrylic;
    let sanitized = settings.sanitized();
    state.settings_store.save(&sanitized)?;
    state.set_settings(sanitized);
    match app.get_webview_window("main") {
        Some(window) => {
            let material = crate::window_material::apply(&window, acrylic);
            let effective = acrylic && material.acrylic_effective;
            state.set_material(material);
            Ok(effective)
        }
        None => Ok(false),
    }
}

/// Apply the DWM dark-mode flag for the chosen theme.
#[tauri::command]
pub fn set_window_theme(app: AppHandle, dark: bool) -> AppResult<()> {
    if let Some(window) = app.get_webview_window("main") {
        crate::window_material::set_dark_mode(&window, dark);
    }
    Ok(())
}

/// Reveal the data directory in Explorer.
#[tauri::command]
pub fn open_data_dir(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let path = state.paths.root().to_path_buf();
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|error| AppError::storage(format!("无法打开数据目录：{error}")))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportReport {
    pub libraries_imported: Vec<String>,
    pub libraries_skipped: Vec<String>,
    pub stats_rows_merged: usize,
    pub stats_message: Option<String>,
}

/// Import a legacy Python-build data folder (`stats.db` + `Libraries/*.json`).
#[tauri::command]
pub fn import_legacy_data(state: State<'_, AppState>, dir: String) -> AppResult<LegacyImportReport> {
    let root = PathBuf::from(dir.trim());
    if root.as_os_str().is_empty() {
        return Err(AppError::invalid_input(
            "请选择一个包含旧版数据文件的文件夹",
        ));
    }
    if !root.is_dir() {
        return Err(AppError::invalid_input(format!(
            "文件夹不存在：{}",
            root.display()
        )));
    }

    let mut report = LegacyImportReport {
        libraries_imported: Vec::new(),
        libraries_skipped: Vec::new(),
        stats_rows_merged: 0,
        stats_message: None,
    };

    let libraries_dir = if root.join("Libraries").is_dir() {
        root.join("Libraries")
    } else {
        root.clone()
    };
    let mut json_seen = false;
    if let Ok(entries) = fs::read_dir(&libraries_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_json = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
            if !is_json {
                continue;
            }
            json_seen = true;
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("（未知文件）")
                .to_string();
            match state.libraries.import(&path) {
                Ok(name) => report.libraries_imported.push(name),
                Err(error) => report
                    .libraries_skipped
                    .push(format!("{file_name}：{}", error.message())),
            }
        }
    }
    if !json_seen {
        report
            .libraries_skipped
            .push("所选目录中没有发现 JSON 词库".to_string());
    }

    let stats_path = root.join("stats.db");
    if stats_path.is_file() {
        let mut stats = state.stats_guard();
        match stats.merge_legacy(&stats_path) {
            Ok(rows) => report.stats_rows_merged = rows,
            Err(error) => report.stats_message = Some(error.message().to_string()),
        }
    } else {
        report.stats_message = Some("未找到旧版 stats.db（跳过统计导入）".to_string());
    }

    Ok(report)
}
