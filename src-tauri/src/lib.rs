//! English Dictation · Rust backend library.
//!
//! Domain logic lives here and never depends on the webview layer:
//! - [`answer`] answer normalization / comparison,
//! - [`dictation`] the round state machine,
//! - [`storage`] libraries, statistics and settings,
//! - [`session`] the single in-flight dictation session,
//! - [`tts`] the speech worker (Windows native engine),
//! - [`commands`] the IPC command layer,
//! - [`window_material`] real Windows 11 acrylic window backdrop.
pub mod answer;
pub mod commands;
pub mod dictation;
pub mod error;
pub mod logging;
pub mod models;
pub mod paths;
pub mod session;
pub mod state;
pub mod storage;
pub mod tts;
pub mod window_material;

use std::sync::Mutex;
use std::time::Duration;

use tauri::Manager;

use crate::commands::settings::tts_config_from;
use crate::logging::Logger;
use crate::paths::DataPaths;
use crate::state::{AppState, MaterialState};
use crate::storage::{LibraryRepository, SettingsStore, StatsRepository};
use crate::tts::TtsService;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            let paths = DataPaths::resolve(data_dir);
            paths.ensure()?;

            let logger = Logger::new(paths.log_file());
            let libraries = LibraryRepository::new(paths.libraries());
            let (stats, storage_warning) = match StatsRepository::open(&paths.stats_db()) {
                Ok(stats) => (stats, None),
                Err(error) => {
                    logger.log(
                        "storage_error",
                        &format!("统计数据库不可用，已降级为内存模式：{}", error.message()),
                    );
                    (
                        StatsRepository::open_in_memory()?,
                        Some(format!(
                            "统计数据无法保存到磁盘，本次会话使用临时内存数据库：{}",
                            error.message()
                        )),
                    )
                }
            };

            let settings_store = SettingsStore::new(paths.settings_file());
            let settings = settings_store.load();
            let tts = TtsService::spawn(
                handle.clone(),
                paths.root().join("tts-cache"),
                tts_config_from(&settings),
            );

            app.manage(AppState {
                paths,
                libraries,
                stats: Mutex::new(stats),
                settings_store,
                settings: Mutex::new(settings.clone()),
                session: Mutex::new(None),
                tts,
                logger: logger.clone(),
                material: Mutex::new(MaterialState::default()),
                storage_warning: Mutex::new(storage_warning),
            });

            // L0 material: real OS acrylic via DWM (with legacy composition fallback).
            if let Some(window) = app.get_webview_window("main") {
                let material = window_material::apply(&window, settings.acrylic);
                if let Some(reason) = material.reason.clone() {
                    logger.log("material", &reason);
                }
                if let Some(app_state) = app.try_state::<AppState>() {
                    app_state.set_material(material);
                }
            }

            // Safety net: reveal the window even if the frontend never calls window_ready.
            let reveal_handle = handle;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                if let Some(window) = reveal_handle.get_webview_window("main") {
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::list_libraries,
            commands::window_ready,
            commands::set_window_material,
            commands::set_window_theme,
            commands::open_data_dir,
            commands::import_legacy_data,
            commands::library::load_library,
            commands::library::create_library,
            commands::library::update_library,
            commands::library::delete_library,
            commands::library::import_library,
            commands::library::export_library,
            commands::dictation::start_dictation,
            commands::dictation::submit_answer,
            commands::dictation::advance_question,
            commands::dictation::replay_current,
            commands::dictation::get_round_result,
            commands::dictation::end_dictation,
            commands::dictation::clear_dictation,
            commands::dictation::get_dictation_session,
            commands::stats::get_stats,
            commands::stats::reset_stats,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::tts::speak_word,
            commands::tts::stop_speaking,
            commands::tts::get_tts_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running English Dictation");
}
