//! Online TTS providers behind the [`OnlineEngine`]: Microsoft Edge,
//! Google Translate and user-provided URL templates.
//!
//! All network calls block the TTS worker thread (never the UI thread) and are
//! bounded by a 10 s timeout. Responses are validated structurally before they
//! are played or cached. See `docs/tts-online-design.md` §5/§6.
#![cfg(windows)]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::models::VoiceInfo;
use crate::storage::settings::{validate_custom_url, TtsEngineKind};

use super::{edge, plan};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const GOOGLE_TTS_URL: &str = "https://translate.googleapis.com/translate_tts";
/// Google Translate rejects longer queries; speech input is already capped by
/// the command layer but the worker validates this independently.
const MAX_PROVIDER_TEXT_CHARS: usize = 200;

/// Fixed synthetic voice row reported for the Google engine.
pub fn google_voices() -> Vec<VoiceInfo> {
    vec![VoiceInfo {
        id: plan::GOOGLE_VOICE_ID.to_string(),
        name: "英语（Google 翻译默认音色）".to_string(),
        language: "en-US".to_string(),
    }]
}

/// RFC 3986 percent-encoding (unreserved bytes kept, everything else `%XX`).
pub fn percent_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len() * 3);
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(*byte));
            }
            _ => {
                use std::fmt::Write as _;
                // Writing into a String cannot fail.
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

/// Google Translate read-aloud URL for `text`.
pub fn google_url(text: &str, rate_multiplier: f64) -> String {
    let speed = rate_multiplier.clamp(0.5, 2.0);
    format!(
        "{GOOGLE_TTS_URL}?ie=UTF-8&client=gtx&tl=en&ttsspeed={speed:.2}&q={}",
        percent_encode(text)
    )
}

/// Fill the user's URL template (`{text}` / `{lang}` placeholders).
pub fn custom_url_template(template: &str, text: &str) -> String {
    template
        .replace("{text}", &percent_encode(text))
        .replace("{lang}", "en-US")
}

fn http_agent() -> ureq::Agent {
    // Native TLS (SChannel) is the only TLS backend compiled into the build.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .http_status_as_error(false)
        .tls_config(tls)
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0",
        )
        .build();
    config.into()
}

/// GET a URL and return the raw body, mapping HTTP/transport failures to
/// user-readable Chinese messages.
fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let mut response = http_agent()
        .get(url)
        .call()
        .map_err(|error| format!("请求在线语音失败：{error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("在线语音服务返回 HTTP {status}"));
    }
    response
        .body_mut()
        .read_to_vec()
        .map_err(|error| format!("读取在线语音数据失败：{error}"))
}

/// Google Translate read-aloud: returns MP3 bytes.
pub fn google_synthesize(text: &str, rate_multiplier: f64) -> Result<Vec<u8>, String> {
    let bytes = http_get_bytes(&google_url(text, rate_multiplier))?;
    if !plan::is_acceptable_online_audio(&bytes) {
        return Err("谷歌在线语音返回的数据不是有效的音频".to_string());
    }
    Ok(bytes)
}

/// Custom endpoint: substitute the placeholders and GET the response.
pub fn custom_synthesize(template: &str, text: &str) -> Result<Vec<u8>, String> {
    let url = custom_url_template(template, text);
    let bytes = http_get_bytes(&url)?;
    if !plan::is_acceptable_online_audio(&bytes) {
        return Err("自定义在线语音返回的数据不是有效的音频（需要 WAV 或 MP3）".to_string());
    }
    Ok(bytes)
}

/// One online provider instance, owned by the TTS worker thread.
pub struct OnlineEngine {
    engine: TtsEngineKind,
    voice_id: Option<String>,
    custom_url: Option<String>,
    voices: Vec<VoiceInfo>,
    cache_dir: PathBuf,
    cache: HashMap<String, Arc<Vec<u8>>>,
}

impl OnlineEngine {
    /// Create an online engine. Fails for `system` and for a missing/invalid
    /// custom URL so the worker can fall back to the offline engine.
    pub fn new(
        engine: TtsEngineKind,
        voice_id: Option<String>,
        custom_url: Option<String>,
        cache_dir: PathBuf,
        voices: Vec<VoiceInfo>,
    ) -> Result<Self, String> {
        let voice_id = voice_id
            .map(|voice| voice.trim().to_string())
            .filter(|voice| !voice.is_empty());
        let custom_url = custom_url
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty());
        match engine {
            TtsEngineKind::System => {
                return Err("离线引擎不能按在线引擎初始化".to_string());
            }
            TtsEngineKind::Microsoft | TtsEngineKind::Google => {}
            TtsEngineKind::Custom => {
                let url = custom_url
                    .as_deref()
                    .ok_or_else(|| "尚未填写自定义语音 URL".to_string())?;
                validate_custom_url(url).map_err(|error| error.message().to_string())?;
            }
        }
        Ok(Self {
            engine,
            voice_id,
            custom_url,
            voices,
            cache_dir,
            cache: HashMap::new(),
        })
    }

    pub fn display_name(&self) -> &'static str {
        plan::engine_display_name(self.engine)
    }

    /// Machine-readable engine id (`microsoft` / `google` / `custom`).
    pub fn kind_id(&self) -> &'static str {
        self.engine.id()
    }

    pub fn voices(&self) -> &[VoiceInfo] {
        &self.voices
    }

    fn cache_namespace(&self) -> &'static str {
        plan::online_cache_namespace(self.engine).unwrap_or(plan::CACHE_NAMESPACE_CUSTOM)
    }

    fn provider_voice(&self) -> Option<&str> {
        match self.engine {
            TtsEngineKind::Microsoft => self.voice_id.as_deref().or(Some(plan::DEFAULT_EDGE_VOICE)),
            TtsEngineKind::Google => Some(plan::GOOGLE_VOICE_ID),
            _ => self.voice_id.as_deref(),
        }
    }

    fn fetch(&self, text: &str, rate: f64) -> Result<Vec<u8>, String> {
        if text.chars().count() > MAX_PROVIDER_TEXT_CHARS {
            return Err(format!(
                "在线语音文本过长（最多 {MAX_PROVIDER_TEXT_CHARS} 个字符）"
            ));
        }
        match self.engine {
            TtsEngineKind::Microsoft => edge::synthesize(text, self.provider_voice(), rate),
            TtsEngineKind::Google => google_synthesize(text, rate),
            TtsEngineKind::Custom => {
                let template = self
                    .custom_url
                    .as_deref()
                    .ok_or_else(|| "尚未填写自定义语音 URL".to_string())?;
                custom_synthesize(template, text)
            }
            TtsEngineKind::System => Err("离线引擎不能合成在线音频".to_string()),
        }
    }

    fn cache_key(&self, text: &str, rate: f64) -> String {
        plan::online_cache_key(
            self.cache_namespace(),
            self.provider_voice().unwrap_or("default"),
            text,
            rate,
        )
    }

    fn read_disk_cache(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        for format in [plan::AudioFormat::Mp3, plan::AudioFormat::Wav] {
            let path = self.cache_dir.join(format!("{key}.{}", format.extension()));
            if let Ok(bytes) = fs::read(&path) {
                if plan::detect_audio_format(&bytes) == Some(format)
                    && plan::is_acceptable_online_audio(&bytes)
                {
                    return Some(Arc::new(bytes));
                }
            }
        }
        None
    }

    fn write_disk_cache(&self, key: &str, bytes: &[u8]) {
        let Some(format) = plan::detect_audio_format(bytes) else {
            return;
        };
        if fs::create_dir_all(&self.cache_dir).is_err() {
            return;
        }
        let path = self.cache_dir.join(format!("{key}.{}", format.extension()));
        let _ = super::write_cache_file(&path, bytes);
    }

    /// Synthesize `text` into audio bytes, using the memory/disk cache.
    pub fn synthesize(&mut self, text: &str, rate: f64) -> Result<Arc<Vec<u8>>, String> {
        let key = self.cache_key(text, rate);
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached.clone());
        }
        let bytes = match self.read_disk_cache(&key) {
            Some(cached) => cached,
            None => {
                let fetched = self.fetch(text, rate)?;
                self.write_disk_cache(&key, &fetched);
                Arc::new(fetched)
            }
        };
        if self.cache.len() >= 128 {
            self.cache.clear();
        }
        self.cache.insert(key, bytes.clone());
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(engine: TtsEngineKind, voice: Option<&str>, url: Option<&str>) -> OnlineEngine {
        let voices = match engine {
            TtsEngineKind::Microsoft => edge::builtin_voices(),
            TtsEngineKind::Google => google_voices(),
            _ => Vec::new(),
        };
        OnlineEngine::new(
            engine,
            voice.map(str::to_string),
            url.map(str::to_string),
            std::env::temp_dir(),
            voices,
        )
        .expect("engine")
    }

    #[test]
    fn percent_encoding_matches_rfc3986() {
        assert_eq!(percent_encode("hello world"), "hello%20world");
        assert_eq!(percent_encode("look forward to"), "look%20forward%20to");
        assert_eq!(percent_encode("A-Z.a_z~0"), "A-Z.a_z~0");
        assert_eq!(percent_encode("a&b=c?d/e"), "a%26b%3Dc%3Fd%2Fe");
        assert_eq!(percent_encode("'quote'"), "%27quote%27");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
        assert_eq!(percent_encode("中文"), "%E4%B8%AD%E6%96%87");
        assert_eq!(percent_encode(""), "");
    }

    #[test]
    fn google_url_contains_required_params() {
        let url = google_url("look forward to", 1.0);
        assert!(url.starts_with("https://translate.googleapis.com/translate_tts?"));
        assert!(url.contains("ie=UTF-8"));
        assert!(url.contains("client=gtx"));
        assert!(url.contains("tl=en"));
        assert!(url.contains("ttsspeed=1.00"));
        assert!(url.contains("q=look%20forward%20to"));
        assert!(google_url("hi", 0.867).contains("ttsspeed=0.87"));
        assert!(google_url("hi", 99.0).contains("ttsspeed=2.00"));
        assert!(google_url("hi", 0.0).contains("ttsspeed=0.50"));
    }

    #[test]
    fn custom_template_substitutes_placeholders() {
        let template = "https://example.com/tts?lang={lang}&q={text}";
        let url = custom_url_template(template, "look forward to");
        assert_eq!(
            url,
            "https://example.com/tts?lang=en-US&q=look%20forward%20to"
        );
        // A template without {lang} is used as-is apart from {text}.
        assert_eq!(
            custom_url_template("http://localhost:8080/{text}", "a&b"),
            "http://localhost:8080/a%26b"
        );
        assert_eq!(
            custom_url_template("https://example.com/{text}?x={text}", "hi"),
            "https://example.com/hi?x=hi"
        );
    }

    #[test]
    fn custom_engine_requires_valid_url() {
        let error = OnlineEngine::new(
            TtsEngineKind::Custom,
            None,
            None,
            std::env::temp_dir(),
            Vec::new(),
        )
        .err()
        .expect("missing url");
        assert!(error.contains("URL"), "{error}");

        let error = OnlineEngine::new(
            TtsEngineKind::Custom,
            None,
            Some("ftp://example.com/{text}".to_string()),
            std::env::temp_dir(),
            Vec::new(),
        )
        .err()
        .expect("invalid url");
        assert!(error.contains("http"), "{error}");

        assert!(OnlineEngine::new(
            TtsEngineKind::Custom,
            None,
            Some("https://example.com/tts?q={text}".to_string()),
            std::env::temp_dir(),
            Vec::new(),
        )
        .is_ok());
    }

    #[test]
    fn online_engine_metadata() {
        let microsoft = engine(TtsEngineKind::Microsoft, None, None);
        assert_eq!(microsoft.display_name(), "微软在线语音（Edge）");
        assert_eq!(microsoft.provider_voice(), Some(plan::DEFAULT_EDGE_VOICE));
        assert_eq!(microsoft.cache_namespace(), plan::CACHE_NAMESPACE_EDGE);
        assert!(!microsoft.voices().is_empty());

        let google = engine(TtsEngineKind::Google, None, None);
        assert_eq!(google.display_name(), "谷歌在线语音（Google 翻译）");
        assert_eq!(google.provider_voice(), Some(plan::GOOGLE_VOICE_ID));
        assert_eq!(google.cache_namespace(), plan::CACHE_NAMESPACE_GOOGLE);
        assert_eq!(google.voices().len(), 1);

        let custom = engine(
            TtsEngineKind::Custom,
            None,
            Some("https://example.com/{text}"),
        );
        assert_eq!(custom.display_name(), "自定义在线语音");
        assert_eq!(custom.cache_namespace(), plan::CACHE_NAMESPACE_CUSTOM);
        assert!(custom.voices().is_empty());
    }

    #[test]
    fn cache_keys_are_provider_scoped() {
        let microsoft = engine(TtsEngineKind::Microsoft, None, None);
        let google = engine(TtsEngineKind::Google, None, None);
        let key = microsoft.cache_key("hello", 1.0);
        assert!(key.starts_with("edge-"));
        assert_eq!(key, microsoft.cache_key("hello", 1.0));
        assert_ne!(key, google.cache_key("hello", 1.0));
        // Provider voice overrides feed into the key.
        let aria = engine(TtsEngineKind::Microsoft, Some("en-US-AriaNeural"), None);
        let guy = engine(TtsEngineKind::Microsoft, Some("en-US-GuyNeural"), None);
        assert_ne!(aria.cache_key("hello", 1.0), guy.cache_key("hello", 1.0));
    }

    #[test]
    fn oversized_text_is_rejected_without_network() {
        let microsoft = engine(TtsEngineKind::Microsoft, None, None);
        let too_long = "a".repeat(MAX_PROVIDER_TEXT_CHARS + 1);
        let error = microsoft.fetch(&too_long, 1.0).expect_err("too long");
        assert!(error.contains("过长"), "{error}");
    }

    /// Live Google check (network; this machine may not reach Google).
    #[test]
    #[ignore = "网络测试：需要访问 translate.googleapis.com（本机可能不可达）"]
    fn live_google_synthesis_returns_mp3() {
        let bytes = google_synthesize("hello", 1.0).expect("google mp3");
        assert!(plan::is_valid_mp3(&bytes), "{} bytes", bytes.len());
    }

    /// Live cache round-trip: the second engine instance must play from disk
    /// cache without hitting the network again.
    #[test]
    #[ignore = "网络测试：需要访问 speech.platform.bing.com（首次合成）"]
    fn live_edge_disk_cache_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut first = OnlineEngine::new(
            TtsEngineKind::Microsoft,
            None,
            None,
            dir.path().to_path_buf(),
            edge::builtin_voices(),
        )
        .expect("engine");
        let audio = first.synthesize("cache round trip", 0.867).expect("first");
        assert!(plan::is_acceptable_online_audio(&audio));
        let files: Vec<_> = std::fs::read_dir(dir.path())
            .expect("cache dir")
            .filter_map(Result::ok)
            .collect();
        assert_eq!(files.len(), 1, "one cached file expected");
        let name = files[0].file_name().to_string_lossy().to_string();
        assert!(name.starts_with("edge-"), "{name}");
        assert!(name.ends_with(".mp3"), "{name}");

        // A fresh engine instance must serve the same bytes from disk.
        let mut second = OnlineEngine::new(
            TtsEngineKind::Microsoft,
            None,
            None,
            dir.path().to_path_buf(),
            edge::builtin_voices(),
        )
        .expect("engine");
        let cached = second
            .synthesize("cache round trip", 0.867)
            .expect("cached");
        assert_eq!(audio.as_ref(), cached.as_ref());
    }
}
