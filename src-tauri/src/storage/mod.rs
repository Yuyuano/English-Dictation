//! Persistence layer: vocabulary libraries, SQLite statistics, settings.
pub mod atomic;
pub mod library;
pub mod settings;
pub mod stats;

pub use library::LibraryRepository;
pub use settings::{Settings, SettingsStore, ThemeMode};
pub use stats::StatsRepository;
