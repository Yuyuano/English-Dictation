//! Shared application state managed by Tauri.
use std::sync::{Mutex, MutexGuard};

use crate::logging::Logger;
use crate::paths::DataPaths;
use crate::session::DictationSession;
use crate::storage::{LibraryRepository, Settings, SettingsStore, StatsRepository};
use crate::tts::TtsService;

/// Lock a mutex and recover from poisoning instead of panicking: a poisoned
/// mutex must never take down the app (commands are not allowed to unwrap).
pub fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Result of probing/applying the OS window material (real Acrylic backdrop).
#[derive(Debug, Clone, Default)]
pub struct MaterialState {
    /// Whether a real OS blur path (DWM backdrop or legacy acrylic) is available.
    pub acrylic_supported: bool,
    /// Whether acrylic is currently applied (can be false when the user disabled it).
    pub acrylic_effective: bool,
    /// Diagnostic reason when the preferred path failed or a fallback was used.
    pub reason: Option<String>,
}

pub struct AppState {
    pub paths: DataPaths,
    pub libraries: LibraryRepository,
    pub stats: Mutex<StatsRepository>,
    pub settings_store: SettingsStore,
    pub settings: Mutex<Settings>,
    pub session: Mutex<Option<DictationSession>>,
    pub tts: TtsService,
    pub logger: Logger,
    pub material: Mutex<MaterialState>,
    /// Non-fatal storage degradation notice surfaced in the UI.
    pub storage_warning: Mutex<Option<String>>,
}

impl AppState {
    pub fn settings_snapshot(&self) -> Settings {
        lock_or_recover(&self.settings).clone()
    }

    pub fn stats_guard(&self) -> MutexGuard<'_, StatsRepository> {
        lock_or_recover(&self.stats)
    }

    pub fn session_guard(&self) -> MutexGuard<'_, Option<DictationSession>> {
        lock_or_recover(&self.session)
    }

    pub fn material_snapshot(&self) -> MaterialState {
        lock_or_recover(&self.material).clone()
    }

    pub fn storage_warning_snapshot(&self) -> Option<String> {
        lock_or_recover(&self.storage_warning).clone()
    }

    pub fn set_material(&self, material: MaterialState) {
        *lock_or_recover(&self.material) = material;
    }

    pub fn set_settings(&self, settings: Settings) {
        *lock_or_recover(&self.settings) = settings;
    }
}
