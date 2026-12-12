//! Platform-independent planning helpers for the TTS worker.
//!
//! Everything in this module is a pure function: no COM, no WinRT, no audio
//! device, no filesystem, no network. That keeps the unit tests runnable on
//! machines without a sound card, which is exactly what CI does for this project.
use crate::models::VoiceInfo;
use crate::storage::settings::{TtsEngineKind, MAX_CUSTOM_URL_LEN};

use super::TtsConfig;

/// Voice id used when the user did not pin an Edge neural voice.
pub const DEFAULT_EDGE_VOICE: &str = "en-US-AriaNeural";
/// Voice id reported for the Google engine (single, fixed English voice).
pub const GOOGLE_VOICE_ID: &str = "en";
/// Cache-filename namespace for the Edge (Microsoft) provider.
pub const CACHE_NAMESPACE_EDGE: &str = "edge";
/// Cache-filename namespace for the Google provider.
pub const CACHE_NAMESPACE_GOOGLE: &str = "google";
/// Cache-filename namespace for user-provided endpoints.
pub const CACHE_NAMESPACE_CUSTOM: &str = "custom";

/// Heuristic baseline speech rate of the Windows default voice at
/// `SpeechSynthesizerOptions::SpeakingRate == 1.0`.
///
/// The WinRT API documents `SpeakingRate` as a *multiplier relative to the
/// voice's own default pace* and explicitly says it cannot be converted to
/// words-per-minute, because every voice/language has a different baseline.
/// Without a per-voice calibration pass we use the commonly observed ~150 wpm
/// of the Microsoft English voices as an **approximate** baseline. It is a
/// heuristic: 130 wpm (the legacy default) maps to roughly 0.87x, which is in
/// the same ballpark as the old pyttsx3 output. A future iteration can add a
/// calibration pass (synthesize a known 10-word sentence and measure the WAV
/// duration) and replace this constant with a measured baseline.
pub const BASELINE_WPM: f64 = 150.0;

/// Lower bound of the MVP `SpeakingRate` multiplier.
pub const MIN_SPEAKING_RATE: f64 = 0.5;
/// Upper bound of the MVP `SpeakingRate` multiplier.
pub const MAX_SPEAKING_RATE: f64 = 2.0;

/// Legacy-compatible words-per-minute lower bound (old `tts_rate` setting).
pub const MIN_WPM: i64 = 60;
/// Legacy-compatible words-per-minute upper bound (old `tts_rate` setting).
pub const MAX_WPM: i64 = 260;

/// Minimum accepted repeat count.
pub const MIN_REPEAT: u8 = 1;
/// Maximum accepted repeat count.
pub const MAX_REPEAT: u8 = 5;

/// Map a legacy words-per-minute value to a WinRT `SpeakingRate` multiplier.
///
/// The result is clamped to [`MIN_SPEAKING_RATE`]`..=`[`MAX_SPEAKING_RATE`]
/// (the WinRT API itself accepts 0.5..=6.0) and rounded to three decimals so
/// that it can be used verbatim in the WAV cache key.
pub fn speaking_rate(rate_wpm: i64) -> f64 {
    let raw = rate_wpm as f64 / BASELINE_WPM;
    let clamped = raw.clamp(MIN_SPEAKING_RATE, MAX_SPEAKING_RATE);
    (clamped * 1000.0).round() / 1000.0
}

/// Normalize user configuration into the supported ranges.
///
/// Out-of-range values are clamped instead of rejected: the settings layer is
/// the authoritative validator and this keeps the worker robust against old
/// `settings.json` files.
pub(crate) fn normalize_config(config: TtsConfig) -> TtsConfig {
    TtsConfig {
        rate_wpm: config.rate_wpm.clamp(MIN_WPM, MAX_WPM),
        volume: if config.volume.is_finite() {
            config.volume.clamp(0.0, 1.0)
        } else {
            TtsConfig::default().volume
        },
        repeat: config.repeat.clamp(MIN_REPEAT, MAX_REPEAT),
        voice_id: normalize_optional_id(config.voice_id, 128),
        engine: config.engine,
        online_voice: normalize_optional_id(config.online_voice, 128),
        custom_url: config
            .custom_url
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty())
            .map(|url| url.chars().take(MAX_CUSTOM_URL_LEN).collect()),
    }
}

fn normalize_optional_id(value: Option<String>, max_len: usize) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(max_len).collect())
}

/// Whether a settings change requires the worker to rebuild its engines.
///
/// Rate/volume/repeat are per-request values and never need a rebuild; the
/// engine choice, the relevant voice and the custom URL do. The offline voice id
/// only matters for the offline engine (online engines select their own voice).
pub fn engine_config_changed(old: &TtsConfig, new: &TtsConfig) -> bool {
    if old.engine != new.engine {
        return true;
    }
    match new.engine {
        TtsEngineKind::System => old.voice_id != new.voice_id,
        TtsEngineKind::Microsoft => old.online_voice != new.online_voice,
        TtsEngineKind::Google => false,
        TtsEngineKind::Custom => old.custom_url != new.custom_url,
    }
}

/// Human readable engine label for the UI (`TtsStatus.engine`).
pub fn engine_display_name(engine: TtsEngineKind) -> &'static str {
    match engine {
        TtsEngineKind::System => "Windows 离线语音",
        TtsEngineKind::Microsoft => "微软在线语音（Edge）",
        TtsEngineKind::Google => "谷歌在线语音（Google 翻译）",
        TtsEngineKind::Custom => "自定义在线语音",
    }
}

/// Cache filename namespace for an online provider.
pub fn online_cache_namespace(engine: TtsEngineKind) -> Option<&'static str> {
    match engine {
        TtsEngineKind::Microsoft => Some(CACHE_NAMESPACE_EDGE),
        TtsEngineKind::Google => Some(CACHE_NAMESPACE_GOOGLE),
        TtsEngineKind::Custom => Some(CACHE_NAMESPACE_CUSTOM),
        TtsEngineKind::System => None,
    }
}

/// Whether the worker may still fall back to the offline engine.
pub fn can_fall_back(already_fell_back: bool, system_available: bool) -> bool {
    !already_fell_back && system_available
}

/// User-facing status message after an automatic fallback to the offline engine.
pub fn fallback_message(reason: &str) -> String {
    if reason.trim().is_empty() {
        "在线语音不可用，已自动回退到 Windows 离线语音".to_string()
    } else {
        format!("在线语音不可用，已自动回退到 Windows 离线语音：{reason}")
    }
}

/// Convert a WinRT-style speaking-rate multiplier (0.5..=2.0) into the Edge
/// `prosody rate` percentage. Edge accepts roughly -50%..=+100%.
pub fn edge_rate_percent(rate_multiplier: f64) -> i32 {
    let percent = ((rate_multiplier - 1.0) * 100.0).round() as i32;
    percent.clamp(-50, 100)
}

/// Sanitize one path segment of an online cache filename.
pub fn sanitize_cache_segment(value: &str) -> String {
    let mut segment: String = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    if segment.is_empty() {
        segment.push_str("default");
    }
    segment
}

/// Stable cache key (without extension) for online-synthesized audio.
///
/// Layout: `{namespace}-{voice}-{fnv16}`, e.g. `edge-en-us-arianeural-0123abcd`.
/// The hash covers provider, voice, rate and text so switching voices/rates never
/// plays a stale file. Offline WAV cache keys are unchanged (see [`cache_key`]).
pub fn online_cache_key(
    namespace: &str,
    voice_id: &str,
    text: &str,
    speaking_rate: f64,
) -> String {
    let rate = format!("{speaking_rate:.3}");
    let voice = sanitize_cache_segment(voice_id);
    let mut hash = FNV_OFFSET_BASIS;
    hash = fnv1a_update(hash, b"tts-online-v1");
    for part in [
        namespace.as_bytes(),
        voice_id.as_bytes(),
        rate.as_bytes(),
        text.as_bytes(),
    ] {
        hash = fnv1a_update(hash, &(part.len() as u64).to_le_bytes());
        hash = fnv1a_update(hash, part);
    }
    format!("{namespace}-{voice}-{hash:016x}")
}

/// Detected container format of a synthesized audio payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    Wav,
    Mp3,
}

impl AudioFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
        }
    }
}

/// Structural MP3 validation: an `ID3` tag followed by frames, or a bare MPEG
/// frame sync (`0xFF 0xEx`). Edge returns raw frames, Google usually starts with
/// an `ID3` tag; both are accepted.
pub fn is_valid_mp3(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    if bytes.starts_with(b"ID3") {
        return true;
    }
    bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0
}

/// Detect WAV vs MP3 from magic bytes.
pub fn detect_audio_format(bytes: &[u8]) -> Option<AudioFormat> {
    if is_valid_wav(bytes) {
        Some(AudioFormat::Wav)
    } else if is_valid_mp3(bytes) {
        Some(AudioFormat::Mp3)
    } else {
        None
    }
}

/// Minimum accepted size of an online audio response (guards against HTML error
/// pages and truncated payloads).
pub const MIN_ONLINE_AUDIO_BYTES: usize = 512;

/// Whether an online response is acceptable audio: known container + big enough.
pub fn is_acceptable_online_audio(bytes: &[u8]) -> bool {
    bytes.len() >= MIN_ONLINE_AUDIO_BYTES && detect_audio_format(bytes).is_some()
}

/// Whether a WinRT language tag (e.g. `en-US`, `en-GB`, `zh-CN`) is English.
pub fn is_english_language(language: &str) -> bool {
    language.trim().to_ascii_lowercase().starts_with("en")
}

/// Pick the voice the synthesizer should use.
///
/// Preference order:
/// 1. an exact match of the user-configured `VoiceInformation::Id` (English voices only),
/// 2. the first English voice (`Language` starting with `en`, e.g. `en-US` / `en-GB`),
/// 3. `None` — no English voice is installed, the UI must show the actionable hint.
///
/// `voices` is expected to contain the detected voices with their raw WinRT
/// language tags; the helper filters English voices itself so it is directly
/// testable with a mixed voice list.
pub fn pick_voice_index(voices: &[VoiceInfo], preferred_voice_id: Option<&str>) -> Option<usize> {
    let preferred = preferred_voice_id
        .map(str::trim)
        .filter(|voice_id| !voice_id.is_empty());
    if let Some(voice_id) = preferred {
        if let Some(index) = voices
            .iter()
            .position(|voice| voice.id == voice_id && is_english_language(&voice.language))
        {
            return Some(index);
        }
    }
    voices
        .iter()
        .position(|voice| is_english_language(&voice.language))
}

/// FNV-1a (64 bit) offset basis. Fixed values keep the cache key stable across
/// Rust releases, unlike `DefaultHasher` whose output is explicitly unspecified.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a (64 bit) prime.
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Stable WAV cache key: hash of `(text, voice id, speaking rate)`.
///
/// Volume and pitch are deliberately absent: changing them must never force a
/// re-synthesis. The rate has already been quantized to three decimals by
/// [`speaking_rate`], so 130 wpm always produces the same key. The algorithm
/// is a hand-written FNV-1a rather than `DefaultHasher` so keys survive
/// toolchain upgrades.
pub fn cache_key(text: &str, voice_id: &str, speaking_rate: f64) -> String {
    let rate = format!("{speaking_rate:.3}");
    let mut hash = FNV_OFFSET_BASIS;
    hash = fnv1a_update(hash, b"tts-wav-v1");
    for part in [text.as_bytes(), voice_id.as_bytes(), rate.as_bytes()] {
        hash = fnv1a_update(hash, &(part.len() as u64).to_le_bytes());
        hash = fnv1a_update(hash, part);
    }
    format!("{hash:016x}.wav")
}

/// Minimal structural validation of synthesized WAV bytes.
///
/// The WinRT stream is documented as `audio/wav` but the exact sample rate /
/// bit depth is engine-defined, so we only verify the RIFF/WAVE container plus
/// the presence of a `fmt ` and a non-empty `data` chunk. Cached files failing
/// this check are treated as corrupt and re-synthesized.
pub fn is_valid_wav(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return false;
    }

    let mut offset = 12usize;
    let mut format_ok = false;
    let mut data_ok = false;

    while offset.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let chunk_body = offset + 8;

        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return false;
            }
            format_ok = chunk_body
                .checked_add(chunk_size)
                .is_some_and(|end| end <= bytes.len());
        } else if chunk_id == b"data" {
            data_ok = chunk_size > 0
                && chunk_body
                    .checked_add(chunk_size)
                    .is_some_and(|end| end <= bytes.len());
            break;
        }

        // Chunks are word-aligned: an odd payload is followed by one pad byte.
        offset = match chunk_body
            .checked_add(chunk_size)
            .and_then(|end| end.checked_add(chunk_size & 1))
        {
            Some(next) => next,
            None => return false,
        };
    }

    format_ok && data_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(id: &str, language: &str) -> VoiceInfo {
        VoiceInfo {
            id: id.to_string(),
            name: format!("{id} ({language})"),
            language: language.to_string(),
        }
    }

    fn wav_with_data(data_len: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&22_050u32.to_le_bytes()); // sample rate
        bytes.extend_from_slice(&44_100u32.to_le_bytes()); // byte rate
        bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
        bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data_len as u32).to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len));
        bytes
    }

    #[test]
    fn speaking_rate_maps_and_clamps_wpm() {
        assert!((speaking_rate(150) - 1.0).abs() < f64::EPSILON);
        assert!((speaking_rate(130) - 0.867).abs() < f64::EPSILON);
        assert!((speaking_rate(60) - 0.5).abs() < f64::EPSILON);
        assert!((speaking_rate(260) - 1.733).abs() < f64::EPSILON);
        assert!((speaking_rate(900) - 2.0).abs() < f64::EPSILON);
        assert!((speaking_rate(-5) - 0.5).abs() < f64::EPSILON);
        // Always quantized to three decimals so it can be part of a cache key.
        let rate = speaking_rate(131);
        assert_eq!(rate, (rate * 1000.0).round() / 1000.0);
    }

    #[test]
    fn normalize_config_clamps_legacy_ranges() {
        let config = TtsConfig {
            rate_wpm: 400,
            volume: 1.4,
            repeat: 12,
            voice_id: Some("  Microsoft David  ".to_string()),
            engine: TtsEngineKind::System,
            online_voice: Some("  en-US-AriaNeural ".to_string()),
            custom_url: Some("  https://example.com/{text}  ".to_string()),
        };
        let normalized = normalize_config(config);
        assert_eq!(normalized.rate_wpm, MAX_WPM);
        assert!((normalized.volume - 1.0).abs() < f64::EPSILON);
        assert_eq!(normalized.repeat, MAX_REPEAT);
        assert_eq!(
            normalized.voice_id.as_deref(),
            Some("Microsoft David"),
            "voice ids are trimmed"
        );
        assert_eq!(
            normalized.online_voice.as_deref(),
            Some("en-US-AriaNeural")
        );
        assert_eq!(
            normalized.custom_url.as_deref(),
            Some("https://example.com/{text}")
        );

        let defaults = normalize_config(TtsConfig::default());
        assert_eq!(defaults.rate_wpm, 130);
        assert_eq!(defaults.repeat, 2);
        assert_eq!(defaults.engine, TtsEngineKind::Microsoft);

        let nan = normalize_config(TtsConfig {
            volume: f64::NAN,
            ..TtsConfig::default()
        });
        assert!((nan.volume - TtsConfig::default().volume).abs() < f64::EPSILON);
    }

    #[test]
    fn blank_voice_id_normalizes_to_none() {
        let config = normalize_config(TtsConfig {
            voice_id: Some("   ".to_string()),
            online_voice: Some("".to_string()),
            custom_url: Some("  ".to_string()),
            ..TtsConfig::default()
        });
        assert_eq!(config.voice_id, None);
        assert_eq!(config.online_voice, None);
        assert_eq!(config.custom_url, None);
    }

    fn config(engine: TtsEngineKind, voice: Option<&str>, online: Option<&str>, url: Option<&str>) -> TtsConfig {
        TtsConfig {
            engine,
            voice_id: voice.map(str::to_string),
            online_voice: online.map(str::to_string),
            custom_url: url.map(str::to_string),
            ..TtsConfig::default()
        }
    }

    #[test]
    fn engine_rebuild_only_for_engine_relevant_changes() {
        let base = config(TtsEngineKind::Microsoft, None, Some("en-US-AriaNeural"), None);
        // Rate/volume/repeat never force a rebuild.
        let louder = TtsConfig {
            rate_wpm: 200,
            volume: 0.3,
            repeat: 4,
            ..base.clone()
        };
        assert!(!engine_config_changed(&base, &louder));
        // Voice change forces a rebuild for online engines.
        let other_voice = config(TtsEngineKind::Microsoft, None, Some("en-GB-RyanNeural"), None);
        assert!(engine_config_changed(&base, &other_voice));
        // The offline voice id is irrelevant while an online engine is active.
        let offline_voice = config(TtsEngineKind::Microsoft, Some("Microsoft Zira"), Some("en-US-AriaNeural"), None);
        assert!(!engine_config_changed(&base, &offline_voice));
        // ... but it matters for the offline engine.
        let system = config(TtsEngineKind::System, Some("Microsoft David"), None, None);
        let system_other = config(TtsEngineKind::System, Some("Microsoft Zira"), None, None);
        assert!(engine_config_changed(&system, &system_other));
        // Engine switches always force a rebuild.
        assert!(engine_config_changed(&base, &system));
        // Custom URL changes force a rebuild; Google has no voice setting.
        let custom = config(TtsEngineKind::Custom, None, None, Some("https://a.example/{text}"));
        let custom_2 = config(TtsEngineKind::Custom, None, None, Some("https://b.example/{text}"));
        assert!(engine_config_changed(&custom, &custom_2));
        let google = config(TtsEngineKind::Google, None, None, None);
        let google_voice = config(TtsEngineKind::Google, None, Some("en-GB"), None);
        assert!(!engine_config_changed(&google, &google_voice));
    }

    #[test]
    fn engine_labels_and_online_flags() {
        assert_eq!(engine_display_name(TtsEngineKind::Microsoft), "微软在线语音（Edge）");
        assert_eq!(engine_display_name(TtsEngineKind::Google), "谷歌在线语音（Google 翻译）");
        assert_eq!(engine_display_name(TtsEngineKind::Custom), "自定义在线语音");
        assert_eq!(engine_display_name(TtsEngineKind::System), "Windows 离线语音");
        assert!(TtsEngineKind::Microsoft.is_online());
        assert!(TtsEngineKind::Google.is_online());
        assert!(TtsEngineKind::Custom.is_online());
        assert!(!TtsEngineKind::System.is_online());
        assert_eq!(
            online_cache_namespace(TtsEngineKind::Microsoft),
            Some(CACHE_NAMESPACE_EDGE)
        );
        assert_eq!(online_cache_namespace(TtsEngineKind::System), None);
    }

    #[test]
    fn fallback_gate_and_message() {
        assert!(can_fall_back(false, true));
        assert!(!can_fall_back(true, true), "no second fallback in one session");
        assert!(!can_fall_back(false, false), "nothing to fall back to");
        let message = fallback_message("网络不可用");
        assert!(message.contains("回退"));
        assert!(message.contains("网络不可用"));
        assert!(!fallback_message("  ").ends_with('：'));
    }

    #[test]
    fn edge_rate_percent_maps_and_clamps() {
        assert_eq!(edge_rate_percent(1.0), 0);
        assert_eq!(edge_rate_percent(0.867), -13);
        assert_eq!(edge_rate_percent(1.733), 73);
        assert_eq!(edge_rate_percent(0.1), -50);
        assert_eq!(edge_rate_percent(5.0), 100);
    }

    #[test]
    fn online_cache_keys_are_namespaced_and_input_sensitive() {
        let key = online_cache_key(CACHE_NAMESPACE_EDGE, "en-US-AriaNeural", "hello", 0.867);
        assert!(key.starts_with("edge-en-us-arianeural-"), "{key}");
        assert_eq!(key.len(), "edge-".len() + "en-us-arianeural".len() + 1 + 16);
        assert_eq!(
            key,
            online_cache_key(CACHE_NAMESPACE_EDGE, "en-US-AriaNeural", "hello", 0.867)
        );
        assert_ne!(
            key,
            online_cache_key(CACHE_NAMESPACE_GOOGLE, "en-US-AriaNeural", "hello", 0.867)
        );
        assert_ne!(
            key,
            online_cache_key(CACHE_NAMESPACE_EDGE, "en-GB-RyanNeural", "hello", 0.867)
        );
        assert_ne!(
            key,
            online_cache_key(CACHE_NAMESPACE_EDGE, "en-US-AriaNeural", "world", 0.867)
        );
        assert_ne!(
            key,
            online_cache_key(CACHE_NAMESPACE_EDGE, "en-US-AriaNeural", "hello", 1.0)
        );
        // No path separators or Windows-reserved characters can leak in.
        let hostile = online_cache_key(CACHE_NAMESPACE_CUSTOM, "../..\\:*?\"<>| ", "x", 1.0);
        assert!(!hostile.contains('/') && !hostile.contains('\\') && !hostile.contains(':'));
        assert_eq!(
            online_cache_key(CACHE_NAMESPACE_EDGE, " ", "x", 1.0),
            online_cache_key(CACHE_NAMESPACE_EDGE, " ", "x", 1.0),
            "empty voice still yields a stable key"
        );
    }

    #[test]
    fn online_audio_validation_accepts_mp3_and_wav() {
        let mut id3 = b"ID3".to_vec();
        id3.extend(std::iter::repeat_n(0u8, MIN_ONLINE_AUDIO_BYTES));
        assert!(is_valid_mp3(&id3));
        assert!(is_acceptable_online_audio(&id3));

        let mut frame = vec![0xFF, 0xFB, 0x90, 0x64];
        frame.extend(std::iter::repeat_n(0u8, MIN_ONLINE_AUDIO_BYTES));
        assert!(is_valid_mp3(&frame));
        assert!(is_acceptable_online_audio(&frame));
        assert_eq!(detect_audio_format(&frame), Some(AudioFormat::Mp3));

        let wav = wav_with_data(600);
        assert_eq!(detect_audio_format(&wav), Some(AudioFormat::Wav));
        assert!(is_acceptable_online_audio(&wav));

        // Too small, HTML error pages and random bytes are rejected.
        let short = vec![0xFF, 0xFB, 0x90, 0x64];
        assert!(!is_acceptable_online_audio(&short));
        let html = b"<html><body>error</body></html>".repeat(40);
        assert!(!is_acceptable_online_audio(&html));
        assert_eq!(detect_audio_format(&html), None);
        assert!(!is_valid_mp3(b""));
    }

    #[test]
    fn pick_voice_prefers_exact_id_then_first_english() {
        let voices = [
            voice("Microsoft Huihui", "zh-CN"),
            voice("Microsoft David", "en-US"),
            voice("Microsoft Zira", "en-GB"),
        ];
        assert_eq!(pick_voice_index(&voices, Some("Microsoft Zira")), Some(2));
        // Unknown preference falls back to the first English voice, not zh.
        assert_eq!(pick_voice_index(&voices, Some("missing")), Some(1));
        assert_eq!(pick_voice_index(&voices, None), Some(1));
        // A non-English preferred id is not accepted for English playback.
        assert_eq!(
            pick_voice_index(&voices, Some("Microsoft Huihui")),
            Some(1)
        );
        assert_eq!(pick_voice_index(&[], None), None);
        assert_eq!(
            pick_voice_index(&[voice("Microsoft Huihui", "zh-CN")], None),
            None
        );
    }

    #[test]
    fn is_english_language_accepts_bcp47_tags() {
        assert!(is_english_language("en-US"));
        assert!(is_english_language("EN-gb"));
        assert!(is_english_language(" en-AU "));
        assert!(!is_english_language("zh-CN"));
        assert!(!is_english_language(""));
    }

    #[test]
    fn cache_key_is_stable_and_input_sensitive() {
        let first = cache_key("look forward to", "Microsoft David", 0.867);
        assert_eq!(first, cache_key("look forward to", "Microsoft David", 0.867));
        assert_eq!(first.len(), 20, "16 hex digits plus .wav");
        assert_ne!(first, cache_key("look forward", "Microsoft David", 0.867));
        assert_ne!(first, cache_key("look forward to", "Microsoft Zira", 0.867));
        assert_ne!(first, cache_key("look forward to", "Microsoft David", 1.0));
    }

    #[test]
    fn cache_key_ignores_rate_digits_below_three_decimals() {
        // The rate is quantized before hashing, so equivalent multipliers share
        // the same key even if they differ in the 4th decimal.
        assert_eq!(
            cache_key("word", "voice", 0.8670),
            cache_key("word", "voice", 0.867),
        );
    }

    #[test]
    fn wav_validation_accepts_riff_pcm_and_rejects_truncation() {
        let valid = wav_with_data(8);
        assert!(is_valid_wav(&valid));

        assert!(!is_valid_wav(&[]));
        assert!(!is_valid_wav(b"not a wav"));
        assert!(!is_valid_wav(&valid[..valid.len() - 1]), "truncated data");

        let mut wrong_magic = valid.clone();
        wrong_magic[0] = b'X';
        assert!(!is_valid_wav(&wrong_magic));

        let empty_data = wav_with_data(0);
        assert!(!is_valid_wav(&empty_data));

        let mut missing_fmt = valid[36..].to_vec();
        missing_fmt.splice(0..0, b"WAVE".repeat(3));
        // Not a valid RIFF header anymore; just assert it is rejected.
        assert!(!is_valid_wav(&missing_fmt));
    }
}
