//! User settings persisted to `settings.json`.
//!
//! Backward compatibility: the on-disk file keeps the legacy snake_case keys
//! (`tts_rate`, `tts_volume`, `auto_next_delay_ms`) so an existing settings file
//! from the Python build keeps working. The IPC representation uses camelCase.
//! Loading is tolerant (missing fields fall back to defaults, out-of-range values
//! are clamped, corrupt files fall back to defaults); saving surfaces errors.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::storage::atomic::write_atomic;

pub const RATE_MIN: i64 = 60;
pub const RATE_MAX: i64 = 260;
pub const VOLUME_MIN: f64 = 0.0;
pub const VOLUME_MAX: f64 = 1.0;
pub const REPEAT_MIN: u8 = 1;
pub const REPEAT_MAX: u8 = 5;
pub const DELAY_MIN_MS: i64 = 500;
pub const DELAY_MAX_MS: i64 = 10_000;
/// Maximum accepted length (in chars) of a custom TTS URL template.
pub const MAX_CUSTOM_URL_LEN: usize = 1024;
/// Offline voice ids are capped at this many chars (legacy storage guard).
const MAX_VOICE_ID_LEN: usize = 128;
/// Online (Edge neural) voice ids are longer than SAPI ids but still short.
const MAX_ONLINE_VOICE_LEN: usize = 128;

/// Which speech engine the user selected (`tts_engine` in `settings.json`).
///
/// Defaults to [`Self::Microsoft`]: the Edge read-aloud online engine is free,
/// key-less and gives Neural voices, so it is the out-of-the-box choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TtsEngineKind {
    /// Windows offline voices: WinRT first, SAPI5 fallback.
    System,
    /// Microsoft Edge read-aloud (online, free, no API key).
    #[default]
    Microsoft,
    /// Google Translate read-aloud (online, free, no API key).
    Google,
    /// User-provided URL template (must contain `{text}`).
    Custom,
}

impl TtsEngineKind {
    /// Stable machine-readable id shared with the frontend and `settings.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Microsoft => "microsoft",
            Self::Google => "google",
            Self::Custom => "custom",
        }
    }

    /// Whether this engine needs the network.
    pub fn is_online(self) -> bool {
        !matches!(self, Self::System)
    }

    fn from_legacy(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "windows" | "offline" => Some(Self::System),
            "microsoft" | "edge" => Some(Self::Microsoft),
            "google" => Some(Self::Google),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

/// Validate a custom online-TTS URL template.
///
/// Rules (see `docs/tts-online-design.md` §2): non-empty after trim, starts with
/// `http://` or `https://`, contains `{text}`, at most [`MAX_CUSTOM_URL_LEN`]
/// chars and no whitespace. Returns the trimmed template.
pub fn validate_custom_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_input(
            "自定义语音 URL 不能为空，请填写包含 {text} 的地址",
        ));
    }
    if trimmed.chars().count() > MAX_CUSTOM_URL_LEN {
        return Err(AppError::invalid_input(format!(
            "自定义语音 URL 过长（最多 {MAX_CUSTOM_URL_LEN} 个字符）"
        )));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(AppError::invalid_input(
            "自定义语音 URL 必须以 http:// 或 https:// 开头",
        ));
    }
    if !trimmed.contains("{text}") {
        return Err(AppError::invalid_input(
            "自定义语音 URL 必须包含 {text} 占位符（朗读时会替换为单词）",
        ));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(AppError::invalid_input(
            "自定义语音 URL 不能包含空格、换行等空白字符",
        ));
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    /// Product default: the app ships a light-first Fluent look.
    #[default]
    Light,
    System,
}

impl ThemeMode {
    fn from_legacy(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "system" | "auto" => Some(Self::System),
            _ => None,
        }
    }
}

/// Effective user settings (clamped on load and before save).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Speech rate in words per minute.
    pub tts_rate: i64,
    /// Playback volume in `0.0..=1.0`.
    pub tts_volume: f64,
    /// How many times a question is read aloud.
    pub tts_repeat: u8,
    /// Preferred offline (system) voice id; `None` means the engine default.
    pub tts_voice: Option<String>,
    /// Which speech engine to use; defaults to the online Edge engine.
    #[serde(default)]
    pub tts_engine: TtsEngineKind,
    /// Online voice id (e.g. `en-US-AriaNeural`); `None` means engine default.
    #[serde(default)]
    pub tts_online_voice: Option<String>,
    /// Custom online TTS URL template; only used when `tts_engine == custom`.
    #[serde(default)]
    pub tts_custom_url: Option<String>,
    /// Delay before auto-advancing after a correct answer.
    pub auto_next_delay_ms: i64,
    /// Whether the quiz shows the Chinese meaning as a hint.
    pub show_meaning: bool,
    pub theme: ThemeMode,
    /// Whether to request OS-level acrylic blur for the main window.
    pub acrylic: bool,
    /// Manual override for reduced motion (the OS preference is also honored).
    pub reduce_motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tts_rate: 130,
            tts_volume: 0.9,
            tts_repeat: 2,
            tts_voice: None,
            tts_engine: TtsEngineKind::Microsoft,
            tts_online_voice: None,
            tts_custom_url: None,
            auto_next_delay_ms: 2_000,
            show_meaning: true,
            theme: ThemeMode::Light,
            acrylic: true,
            reduce_motion: false,
        }
    }
}

impl Settings {
    /// Clamp every field into its supported range; also normalizes voice ids and
    /// the custom URL. Custom-URL *validity* is enforced by `save_settings`, not
    /// here: loading a slightly broken file must never block startup.
    pub fn sanitized(mut self) -> Self {
        self.tts_rate = self.tts_rate.clamp(RATE_MIN, RATE_MAX);
        self.tts_volume = if self.tts_volume.is_finite() {
            self.tts_volume.clamp(VOLUME_MIN, VOLUME_MAX)
        } else {
            Settings::default().tts_volume
        };
        self.tts_repeat = self.tts_repeat.clamp(REPEAT_MIN, REPEAT_MAX);
        self.auto_next_delay_ms = self.auto_next_delay_ms.clamp(DELAY_MIN_MS, DELAY_MAX_MS);
        self.tts_voice = normalize_id(self.tts_voice, MAX_VOICE_ID_LEN);
        self.tts_online_voice = normalize_id(self.tts_online_voice, MAX_ONLINE_VOICE_LEN);
        self.tts_custom_url = self
            .tts_custom_url
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty())
            .map(|url| url.chars().take(MAX_CUSTOM_URL_LEN).collect());
        self
    }
}

fn normalize_id(value: Option<String>, max_len: usize) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(max_len).collect())
}

/// On-disk representation (legacy snake_case keys, all optional for tolerance).
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct SettingsFile {
    tts_rate: Option<i64>,
    tts_volume: Option<f64>,
    tts_repeat: Option<u8>,
    tts_voice: Option<String>,
    tts_engine: Option<String>,
    tts_online_voice: Option<String>,
    tts_custom_url: Option<String>,
    auto_next_delay_ms: Option<i64>,
    show_meaning: Option<bool>,
    theme: Option<String>,
    acrylic: Option<bool>,
    reduce_motion: Option<bool>,
}

impl SettingsFile {
    fn into_settings(self) -> Settings {
        let defaults = Settings::default();
        let settings = Settings {
            tts_rate: self.tts_rate.unwrap_or(defaults.tts_rate),
            tts_volume: self.tts_volume.unwrap_or(defaults.tts_volume),
            tts_repeat: self.tts_repeat.unwrap_or(defaults.tts_repeat),
            tts_voice: self.tts_voice.or(defaults.tts_voice),
            tts_engine: self
                .tts_engine
                .as_deref()
                .and_then(TtsEngineKind::from_legacy)
                .unwrap_or(defaults.tts_engine),
            tts_online_voice: self.tts_online_voice.or(defaults.tts_online_voice),
            tts_custom_url: self.tts_custom_url.or(defaults.tts_custom_url),
            auto_next_delay_ms: self.auto_next_delay_ms.unwrap_or(defaults.auto_next_delay_ms),
            show_meaning: self.show_meaning.unwrap_or(defaults.show_meaning),
            theme: self
                .theme
                .as_deref()
                .and_then(ThemeMode::from_legacy)
                .unwrap_or(defaults.theme),
            acrylic: self.acrylic.unwrap_or(defaults.acrylic),
            reduce_motion: self.reduce_motion.unwrap_or(defaults.reduce_motion),
        };
        settings.sanitized()
    }

    fn from_settings(settings: &Settings) -> Self {
        Self {
            tts_rate: Some(settings.tts_rate),
            tts_volume: Some(settings.tts_volume),
            tts_repeat: Some(settings.tts_repeat),
            tts_voice: settings.tts_voice.clone(),
            tts_engine: Some(settings.tts_engine.id().to_string()),
            tts_online_voice: settings.tts_online_voice.clone(),
            tts_custom_url: settings.tts_custom_url.clone(),
            auto_next_delay_ms: Some(settings.auto_next_delay_ms),
            show_meaning: Some(settings.show_meaning),
            theme: Some(match settings.theme {
                ThemeMode::Dark => "dark".to_string(),
                ThemeMode::Light => "light".to_string(),
                ThemeMode::System => "system".to_string(),
            }),
            acrylic: Some(settings.acrylic),
            reduce_motion: Some(settings.reduce_motion),
        }
    }
}

/// Reads/writes `settings.json`.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Tolerant load: any problem yields defaults instead of blocking startup.
    pub fn load(&self) -> Settings {
        self.try_load().unwrap_or_default()
    }

    /// Fallible load; `NotFound` is treated as "no settings yet".
    pub fn try_load(&self) -> AppResult<Settings> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Settings::default())
            }
            Err(error) => {
                return Err(AppError::storage(format!(
                    "读取设置文件 {} 失败：{error}",
                    self.path.display()
                )))
            }
        };
        let bytes = bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(&bytes);
        let text = std::str::from_utf8(bytes).map_err(|error| {
            AppError::storage(format!("设置文件不是有效的 UTF-8 文本：{error}"))
        })?;
        let file: SettingsFile = serde_json::from_str(text).map_err(|error| {
            AppError::storage(format!("设置文件不是有效的 JSON：{error}"))
        })?;
        Ok(file.into_settings())
    }

    /// Persist settings atomically. Values are clamped before writing.
    pub fn save(&self, settings: &Settings) -> AppResult<()> {
        let file = SettingsFile::from_settings(&settings.clone().sanitized());
        let mut bytes = serde_json::to_vec_pretty(&file)?;
        bytes.push(b'\n');
        write_atomic(&self.path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn defaults_are_valid() {
        let settings = Settings::default();
        assert_eq!(settings, settings.clone().sanitized());
        assert_eq!(settings.tts_rate, 130);
        assert_eq!(settings.tts_repeat, 2);
        assert_eq!(
            settings.tts_engine,
            TtsEngineKind::Microsoft,
            "online Edge engine is the default"
        );
        assert!(settings.tts_engine.is_online());
        assert_eq!(settings.theme, ThemeMode::Light, "light is the default theme");
        assert_eq!(settings.tts_online_voice, None);
        assert_eq!(settings.tts_custom_url, None);
    }

    #[test]
    fn clamps_out_of_range_values() {
        let settings = Settings {
            tts_rate: 9_999,
            tts_volume: 42.0,
            tts_repeat: 0,
            auto_next_delay_ms: -5,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.tts_rate, RATE_MAX);
        assert_eq!(settings.tts_volume, VOLUME_MAX);
        assert_eq!(settings.tts_repeat, REPEAT_MIN);
        assert_eq!(settings.auto_next_delay_ms, DELAY_MIN_MS);
    }

    #[test]
    fn non_finite_volume_falls_back_to_default() {
        let settings = Settings {
            tts_volume: f64::NAN,
            ..Settings::default()
        }
        .sanitized();
        assert!((settings.tts_volume - 0.9).abs() < f64::EPSILON);
    }

    #[test]
    fn loads_legacy_snake_case_settings() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        fs::write(
            store.path(),
            r#"{"tts_rate": 200, "tts_volume": 0.5, "auto_next_delay_ms": 1500}"#,
        )
        .expect("write");
        let settings = store.load();
        assert_eq!(settings.tts_rate, 200);
        assert!((settings.tts_volume - 0.5).abs() < f64::EPSILON);
        assert_eq!(settings.auto_next_delay_ms, 1500);
        assert_eq!(settings.tts_repeat, 2);
        assert_eq!(settings.theme, ThemeMode::Light);
        // Old files have no engine keys: defaults must apply without an error.
        assert_eq!(settings.tts_engine, TtsEngineKind::Microsoft);
        assert_eq!(settings.tts_online_voice, None);
        assert_eq!(settings.tts_custom_url, None);
    }

    #[test]
    fn loads_engine_settings_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let settings = Settings {
            tts_engine: TtsEngineKind::Custom,
            tts_online_voice: Some("en-GB-RyanNeural".to_string()),
            tts_custom_url: Some("https://example.com/tts?q={text}".to_string()),
            ..Settings::default()
        }
        .sanitized();
        store.save(&settings).expect("save");
        assert_eq!(store.load(), settings);
        let text = fs::read_to_string(store.path()).expect("read");
        assert!(text.contains("\"tts_engine\": \"custom\""), "{text}");
        assert!(text.contains("\"tts_online_voice\""));
        assert!(text.contains("\"tts_custom_url\""));
    }

    #[test]
    fn unknown_engine_falls_back_to_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        fs::write(store.path(), r#"{"tts_engine": "whisper-9000"}"#).expect("write");
        assert_eq!(store.load().tts_engine, TtsEngineKind::Microsoft);
    }

    #[test]
    fn engine_aliases_are_accepted() {
        for (raw, expected) in [
            ("system", TtsEngineKind::System),
            ("windows", TtsEngineKind::System),
            ("offline", TtsEngineKind::System),
            ("edge", TtsEngineKind::Microsoft),
            ("GOOGLE", TtsEngineKind::Google),
            ("custom", TtsEngineKind::Custom),
        ] {
            assert_eq!(TtsEngineKind::from_legacy(raw), Some(expected), "{raw}");
        }
        assert_eq!(TtsEngineKind::from_legacy("nope"), None);
    }

    #[test]
    fn custom_url_validation_accepts_valid_templates() {
        let url = "  https://example.com/tts?q={text}&lang={lang}  ";
        assert_eq!(
            validate_custom_url(url).expect("valid"),
            "https://example.com/tts?q={text}&lang={lang}"
        );
        assert!(validate_custom_url("http://localhost:8080/say/{text}").is_ok());
    }

    #[test]
    fn custom_url_validation_rejects_invalid_templates() {
        for (input, hint) in [
            ("", "不能为空"),
            ("   ", "不能为空"),
            ("ftp://example.com/{text}", "http"),
            ("example.com/{text}", "http"),
            ("https://example.com/tts?q=hello", "{text}"),
            ("https://example.com/{text} bad", "空白"),
            ("https://example.com/{text}\tmore", "空白"),
            ("https://example.com/{text}\nmore", "空白"),
        ] {
            let error = validate_custom_url(input).expect_err(input);
            assert_eq!(error.code(), "invalid_input", "{input}");
            assert!(
                error.message().contains(hint),
                "{input}: {}",
                error.message()
            );
        }
        let too_long = format!("https://example.com/{{text}}?q={}", "a".repeat(MAX_CUSTOM_URL_LEN));
        assert!(validate_custom_url(&too_long).is_err());
    }

    #[test]
    fn sanitized_trims_engine_fields() {
        let settings = Settings {
            tts_online_voice: Some("  en-US-AriaNeural  ".to_string()),
            tts_custom_url: Some("  https://example.com/{text}  ".to_string()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.tts_online_voice.as_deref(), Some("en-US-AriaNeural"));
        assert_eq!(
            settings.tts_custom_url.as_deref(),
            Some("https://example.com/{text}")
        );

        let blank = Settings {
            tts_online_voice: Some("   ".to_string()),
            tts_custom_url: Some("   ".to_string()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(blank.tts_online_voice, None);
        assert_eq!(blank.tts_custom_url, None);
    }

    #[test]
    fn saves_then_loads_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let settings = Settings {
            tts_rate: 180,
            tts_volume: 0.65,
            tts_repeat: 3,
            tts_voice: Some("Microsoft David".to_string()),
            auto_next_delay_ms: 1200,
            show_meaning: false,
            theme: ThemeMode::Dark,
            acrylic: false,
            reduce_motion: true,
            ..Settings::default()
        }
        .sanitized();
        store.save(&settings).expect("save");
        assert_eq!(store.load(), settings);
        let text = fs::read_to_string(store.path()).expect("read");
        assert!(text.contains("\"tts_rate\""), "legacy keys must be preserved");
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        fs::write(store.path(), "{ not json").expect("write");
        assert!(store.try_load().is_err());
        assert_eq!(store.load(), Settings::default());
    }

    #[test]
    fn unknown_theme_falls_back_to_default_light() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SettingsStore::new(dir.path().join("settings.json"));
        fs::write(store.path(), r#"{"theme": "sepia"}"#).expect("write");
        assert_eq!(store.load().theme, ThemeMode::Light);
    }

    #[test]
    fn voice_ids_are_trimmed_and_dropped_when_blank() {
        let settings = Settings {
            tts_voice: Some("   ".to_string()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(settings.tts_voice, None);
    }
}