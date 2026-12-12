//! SAPI5 speech fallback for Windows machines where WinRT `AllVoices()`
//! contains no English voice but a Desktop SAPI voice (e.g. Microsoft Zira)
//! is installed. All COM objects here are created and used **only** on the TTS
//! worker thread — `ISpVoice` is `!Send`/`!Sync`.
#![cfg(windows)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Media::Speech::{
    IEnumSpObjectTokens, ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SPCAT_VOICES,
    SPF_ASYNC, SPF_PURGEBEFORESPEAK, SPRS_DONE, SPRS_IS_SPEAKING,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

use crate::models::VoiceInfo;

/// Human readable engine label reported through `TtsStatus.engine`.
pub const DISPLAY_NAME: &str = "Windows 离线语音（SAPI）";

/// Name of the token data key holding SAPI voice attributes.
const ATTRIBUTES_KEY: &str = "Attributes";

fn clsid_spvoice() -> windows::core::GUID {
    windows::Win32::Media::Speech::SpVoice
}

fn clsid_token_category() -> windows::core::GUID {
    windows::Win32::Media::Speech::SpObjectTokenCategory
}

/// Convert a `PWSTR` to an owned String (never panics on invalid UTF-16).
fn pwstr_to_string(value: windows::core::PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    // SAFETY: SAPI returns a null-terminated wide string owned by COM.
    unsafe { value.to_string().unwrap_or_default() }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Read a token attribute by name.
///
/// SAPI voice metadata (`Name`, `Language`, `Gender`, …) lives under the token's
/// `Attributes` data key, while the token itself only exposes its own registry
/// values. Try the attributes key first and fall back to the token data key for
/// future/alternative layouts.
fn read_attribute(token: &ISpObjectToken, name: &str) -> String {
    unsafe {
        let attributes = wide(ATTRIBUTES_KEY);
        if let Ok(data_key) = token.OpenKey(PCWSTR(attributes.as_ptr())) {
            let name_wide = wide(name);
            if let Ok(value) = data_key.GetStringValue(PCWSTR(name_wide.as_ptr())) {
                let text = pwstr_to_string(value);
                if !text.trim().is_empty() {
                    return text;
                }
            }
        }
        let name_wide = wide(name);
        token
            .GetStringValue(PCWSTR(name_wide.as_ptr()))
            .map(pwstr_to_string)
            .unwrap_or_default()
    }
}

/// Enumerate installed SAPI Desktop voices; returns English voices only.
/// Best effort: any COM failure yields an empty list, never a panic.
pub fn enumerate_english_voices() -> Vec<VoiceInfo> {
    enumerate_english_voice_tokens()
        .map(|voices| voices.into_iter().map(|(info, _)| info).collect())
        .unwrap_or_default()
}

/// Enumerate English SAPI voices together with their COM tokens (the token is
/// needed to select the voice on an `ISpVoice`). Never crosses threads.
fn enumerate_english_voice_tokens() -> Result<Vec<(VoiceInfo, ISpObjectToken)>, String> {
    let mut result = Vec::new();
    unsafe {
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&clsid_token_category(), None, CLSCTX_ALL)
                .map_err(|error| format!("创建 SAPI 语音类别失败：{error}"))?;
        // SPCAT_VOICES is already a PCWSTR constant — pass it directly.
        category
            .SetId(SPCAT_VOICES, true)
            .map_err(|error| format!("选择 SAPI 语音类别失败：{error}"))?;
        let enumerator: IEnumSpObjectTokens = category
            .EnumTokens(PCWSTR::null(), PCWSTR::null())
            .map_err(|error| format!("枚举 SAPI 语音失败：{error}"))?;
        let mut count = 0u32;
        enumerator
            .GetCount(&mut count)
            .map_err(|error| format!("读取 SAPI 语音数量失败：{error}"))?;
        for index in 0..count {
            let token = match enumerator.Item(index) {
                Ok(token) => token,
                Err(_) => continue,
            };
            let id = token.GetId().map(pwstr_to_string).unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            let mut name = read_attribute(&token, "Name");
            if name.trim().is_empty() {
                name = read_attribute(&token, "Description");
            }
            if name.trim().is_empty() {
                name = id.clone();
            }
            let language = read_attribute(&token, "Language");
            if !is_english_sapi_language(&language) && !is_english_sapi_token_id(&id) {
                continue;
            }
            let language = normalize_sapi_language(&language, &id);
            result.push((VoiceInfo { id, name, language }, token));
        }
    }
    Ok(result)
}

/// SAPI stores `Language` as an LCID hex string (`409` = en-US, `809` = en-GB,
/// `1009` = en-CA, `C09` = en-AU …) or as a BCP-47 tag on newer tokens.
fn is_english_sapi_language(language: &str) -> bool {
    let lower = language.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("en") {
        return true;
    }
    // Primary language id of the LCID is the low byte: English = 0x09.
    let hex = lower.trim_start_matches("0x");
    u32::from_str_radix(hex, 16)
        .map(|lcid| lcid & 0xFF == 0x09)
        .unwrap_or(false)
}

/// Voice token ids embed the locale (e.g. `...\TTS_MS_EN-US_ZIRA_11.0`); use it
/// as a fallback when the `Language` attribute is missing.
fn is_english_sapi_token_id(id: &str) -> bool {
    language_from_token_id(id).is_some()
}

fn language_from_token_id(id: &str) -> Option<String> {
    let upper = id.to_ascii_uppercase();
    for part in upper.split('_') {
        if part.starts_with("EN") {
            return Some(part.replace('_', "-").to_ascii_lowercase());
        }
    }
    None
}

/// Normalize a SAPI language value into a display-friendly BCP-47 tag.
///
/// Raw values are either LCID hex strings (`409`) or already BCP-47; the token
/// id often embeds the locale as a fallback.
fn normalize_sapi_language(language: &str, id: &str) -> String {
    let trimmed = language.trim();
    if trimmed.to_ascii_lowercase().starts_with("en") || trimmed.contains('-') {
        return normalize_bcp47(trimmed);
    }
    if let Some(from_id) = language_from_token_id(id) {
        return normalize_bcp47(&from_id);
    }
    let hex = trimmed.trim_start_matches("0x");
    match u32::from_str_radix(hex, 16) {
        Ok(lcid) if lcid & 0xFF == 0x09 => lcid_to_bcp47(lcid),
        _ => "en-US".to_string(),
    }
}

/// `en-us` / `EN_US` -> `en-US`.
fn normalize_bcp47(value: &str) -> String {
    let unified = value.replace('_', "-");
    let mut parts = unified.split('-');
    let mut normalized = parts.next().unwrap_or_default().to_ascii_lowercase();
    for part in parts {
        normalized.push('-');
        normalized.push_str(&part.to_ascii_uppercase());
    }
    if normalized.is_empty() {
        "en-US".to_string()
    } else {
        normalized
    }
}

/// Common English LCIDs (primary language id 0x09) -> BCP-47 tags.
fn lcid_to_bcp47(lcid: u32) -> String {
    match lcid {
        0x0409 => "en-US",
        0x0809 => "en-GB",
        0x0C09 => "en-AU",
        0x1009 => "en-CA",
        0x1409 => "en-NZ",
        0x1809 => "en-IE",
        0x1C09 => "en-ZA",
        0x2009 => "en-JM",
        0x2809 => "en-BZ",
        0x2C09 => "en-TT",
        0x3009 => "en-ZW",
        0x3409 => "en-PH",
        0x4009 => "en-IN",
        0x4409 => "en-MY",
        0x4809 => "en-SG",
        _ => "en-US",
    }
    .to_string()
}

/// How long to wait for an async SAPI utterance to actually start speaking.
const SPEAK_START_TIMEOUT: Duration = Duration::from_millis(500);
/// Hard cap for one utterance (safety net only).
const MAX_SPEAK_DURATION: Duration = Duration::from_secs(60);

/// A SAPI voice engine owned exclusively by the worker thread.
pub struct SapiEngine {
    voice: ISpVoice,
    voices: Vec<VoiceInfo>,
}

impl SapiEngine {
    /// Create a SAPI voice and select an English one.
    ///
    /// The user's preferred voice is honoured when it matches an installed
    /// English token; otherwise the first English voice is selected explicitly
    /// (the system default is frequently a Chinese voice on zh-CN Windows).
    pub fn new(preferred_voice_id: Option<&str>) -> Result<Self, String> {
        let mut tokens = enumerate_english_voice_tokens()?;
        if tokens.is_empty() {
            return Err("未检测到英文 SAPI 语音".to_string());
        }
        let voice: ISpVoice = unsafe {
            CoCreateInstance(&clsid_spvoice(), None, CLSCTX_ALL)
                .map_err(|error| format!("创建 SAPI 语音引擎失败：{error}"))?
        };
        let preferred = preferred_voice_id.map(str::trim).filter(|id| !id.is_empty());
        let selected = preferred
            .and_then(|wanted| tokens.iter().position(|(info, _)| info.id == wanted))
            .unwrap_or(0);
        let selected_token = tokens.swap_remove(selected);
        unsafe {
            voice
                .SetVoice(&selected_token.1)
                .map_err(|error| format!("选择 SAPI 语音失败：{error}"))?;
            let _ = voice.SetRate(0);
            let _ = voice.SetVolume(100);
        }
        let voices = std::iter::once(selected_token.0)
            .chain(tokens.into_iter().map(|(info, _)| info))
            .collect();
        Ok(Self { voice, voices })
    }

    pub fn voices(&self) -> &[VoiceInfo] {
        &self.voices
    }

    pub fn display_name(&self) -> &'static str {
        DISPLAY_NAME
    }

    /// Speak via SAPI, blocking until done or cancelled.
    ///
    /// `rate` is a WinRT-style multiplier (0.5..2.0); SAPI uses -10..10, so we
    /// approximate with a log scale (true calibration is impossible since SAPI
    /// exposes no synthesized audio buffer).
    /// The epoch is checked every 20ms; cancellation issues a purge from this
    /// same thread (required — ISpVoice is not Send).
    pub fn speak(
        &self,
        text: &str,
        rate_multiplier: f64,
        volume: f64,
        request_id: u64,
        epoch: &AtomicU64,
    ) -> bool {
        if text.trim().is_empty() {
            return true;
        }
        let rate = (10.0 * rate_multiplier.ln() / 3.0_f64.ln()).round() as i32;
        let rate = rate.clamp(-10, 10);
        let volume = (volume.clamp(0.0, 1.0) * 100.0).round() as u16;

        let mut wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if self.voice.SetRate(rate).is_err() || self.voice.SetVolume(volume).is_err() {
                return true;
            }
            let flags = SPF_ASYNC.0 as u32;
            if self
                .voice
                .Speak(PCWSTR(wide.as_mut_ptr()), flags, None)
                .is_err()
            {
                return true;
            }

            let started = Instant::now();
            let mut observed_speaking = false;
            loop {
                if epoch.load(Ordering::SeqCst) != request_id {
                    let cancel = (SPF_PURGEBEFORESPEAK.0 | SPF_ASYNC.0) as u32;
                    let _ = self.voice.Speak(PCWSTR::null(), cancel, None);
                    return false;
                }
                let mut status = std::mem::zeroed();
                if self.voice.GetStatus(&mut status, std::ptr::null_mut()).is_err() {
                    return true;
                }
                let speaking =
                    status.dwRunningState & (SPRS_IS_SPEAKING.0 as u32) != 0;
                let done = status.dwRunningState & (SPRS_DONE.0 as u32) != 0;
                if speaking {
                    observed_speaking = true;
                }
                // `GetStatus` may briefly report "not speaking" before an async
                // utterance starts, so only trust that state after it started or
                // after a short grace period (very short words may finish within
                // one poll interval).
                if done
                    || (observed_speaking && !speaking)
                    || (!observed_speaking && started.elapsed() >= SPEAK_START_TIMEOUT)
                {
                    return true;
                }
                if started.elapsed() > MAX_SPEAK_DURATION {
                    let cancel = (SPF_PURGEBEFORESPEAK.0 | SPF_ASYNC.0) as u32;
                    let _ = self.voice.Speak(PCWSTR::null(), cancel, None);
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_language_detection_accepts_lcid_and_bcp47() {
        for language in ["409", "809", "1009", "C09", "0409", "en-US", "EN-gb", "en"] {
            assert!(is_english_sapi_language(language), "{language}");
        }
        for language in ["", "  ", "804", "zh-CN", "0804", "fr-FR", "de"] {
            assert!(!is_english_sapi_language(language), "{language}");
        }
    }

    #[test]
    fn english_token_id_fallback() {
        assert!(is_english_sapi_token_id(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens\\TTS_MS_EN-US_ZIRA_11.0"
        ));
        assert!(is_english_sapi_token_id(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens\\TTS_MS_EN-GB_HAZEL_11.0"
        ));
        assert!(!is_english_sapi_token_id(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens\\TTS_MS_ZH-CN_HUIHUI_11.0"
        ));
        assert_eq!(
            language_from_token_id("TTS_MS_EN-US_ZIRA_11.0").as_deref(),
            Some("en-us")
        );
    }

    #[test]
    fn language_values_normalize_for_display() {
        assert_eq!(normalize_sapi_language("409", "TTS_MS_ZH-CN_HUIHUI_11.0"), "en-US");
        assert_eq!(normalize_sapi_language("409", "TTS_MS_EN-US_ZIRA_11.0"), "en-US");
        assert_eq!(normalize_sapi_language("en-gb", ""), "en-GB");
        assert_eq!(normalize_sapi_language("EN_us", ""), "en-US");
        assert_eq!(normalize_sapi_language("", "TTS_MS_EN-CA_LIAM_11.0"), "en-CA");
        assert_eq!(normalize_bcp47("en-us"), "en-US");
        assert_eq!(normalize_bcp47(""), "en-US");
        assert_eq!(lcid_to_bcp47(0x0409), "en-US");
        assert_eq!(lcid_to_bcp47(0x0809), "en-GB");
    }

    /// Real playback check (audible): resolves an English SAPI voice, speaks a
    /// short word and verifies the worker-blocking call waited for the audio.
    #[test]
    #[ignore = "真机测试：会通过扬声器播放约 0.5 秒音频"]
    fn live_sapi_speaks_through_english_voice() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        struct ComGuard;
        impl Drop for ComGuard {
            fn drop(&mut self) {
                unsafe { CoUninitialize() };
            }
        }

        // SAFETY: initialized and uninitialized on this same test thread.
        let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
        assert!(initialized.is_ok(), "CoInitializeEx failed");
        let _guard = ComGuard;

        let engine = SapiEngine::new(None).expect("English SAPI engine");
        let selected = &engine.voices()[0];
        assert!(selected.language.to_ascii_lowercase().starts_with("en"));
        eprintln!("SAPI voice: {} ({})", selected.name, selected.language);

        let epoch = AtomicU64::new(7);
        let started = Instant::now();
        let completed = engine.speak("hello", 0.867, 0.25, 7, &epoch);
        let elapsed = started.elapsed();
        assert!(completed);
        assert!(
            elapsed >= Duration::from_millis(100),
            "SAPI returned before speaking ({} ms)",
            elapsed.as_millis()
        );
        eprintln!("SAPI spoke in {} ms", elapsed.as_millis());
    }
}