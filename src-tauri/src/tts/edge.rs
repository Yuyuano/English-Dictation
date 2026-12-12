//! Microsoft Edge "read aloud" online TTS client (the default engine).
//!
//! Protocol summary (see `docs/tts-online-design.md` §5): connect to the Edge
//! read-aloud WebSocket with a `Sec-MS-GEC` v2 token, send a `speech.config`
//! text frame followed by a `ssml` text frame, then collect `Path:audio` binary
//! frame payloads until the `Path:turn.end` text frame arrives.
//!
//! Everything here runs on the TTS worker thread only; requests use a 10 s
//! timeout (`#[ignore]` tests cover the live protocol).
#![cfg(windows)]

use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{ClientRequestBuilder, Message, WebSocket};

use crate::models::VoiceInfo;

use super::plan;

/// Human readable engine label reported through `TtsStatus.engine`.
pub const DISPLAY_NAME: &str = "微软在线语音（Edge）";

const TRUSTED_CLIENT_TOKEN: &str = super::gec::TRUSTED_CLIENT_TOKEN;
/// Chromium/Edge version pair advertised to the service. The `Sec-MS-GEC-Version`
/// suffix (`2-<full version>`) and the `Edg/<major>` user agent must stay in sync
/// with the Edge build the read-aloud endpoint currently expects; a mismatch is
/// rejected with HTTP 403 at the WebSocket handshake.
const CHROMIUM_FULL_VERSION: &str = "143.0.3650.75";
const WS_HOST: &str = "speech.platform.bing.com";
const WS_PORT: u16 = 443;
const WS_PATH: &str = "/consumer/speech/synthesize/readaloud/edge/v1";
const VOICES_URL: &str =
    "https://speech.platform.bing.com/consumer/speech/synthesize/readaloud/voices/list";
const ORIGIN: &str = "chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0";
const OUTPUT_FORMAT: &str = "audio-24khz-48kbitrate-mono-mp3";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Default neural voice (US female, most widely available).
pub const DEFAULT_VOICE: &str = plan::DEFAULT_EDGE_VOICE;

/// HTTP client used for the voice-list endpoint (10 s budget, explicit statuses).
fn http_agent() -> ureq::Agent {
    // The build uses `native-tls` only (no rustls), so the provider must be
    // selected explicitly; otherwise ureq defaults to Rustls and panics.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .http_status_as_error(false)
        .tls_config(tls)
        .user_agent(USER_AGENT)
        .build();
    config.into()
}

/// Built-in fallback list of English Edge neural voices, used when the live
/// voice-list request fails (offline start) or returns nothing usable.
pub fn builtin_voices() -> Vec<VoiceInfo> {
    const BUILTIN: [(&str, &str, &str); 17] = [
        ("en-US-AriaNeural", "Aria", "en-US"),
        ("en-US-GuyNeural", "Guy", "en-US"),
        ("en-US-JennyNeural", "Jenny", "en-US"),
        ("en-US-DavisNeural", "Davis", "en-US"),
        ("en-GB-SoniaNeural", "Sonia", "en-GB"),
        ("en-GB-RyanNeural", "Ryan", "en-GB"),
        ("en-AU-NatashaNeural", "Natasha", "en-AU"),
        ("en-AU-WilliamNeural", "William", "en-AU"),
        ("en-CA-ClaraNeural", "Clara", "en-CA"),
        ("en-CA-LiamNeural", "Liam", "en-CA"),
        ("en-IN-NeerjaNeural", "Neerja", "en-IN"),
        ("en-IN-PrabhatNeural", "Prabhat", "en-IN"),
        ("en-IE-EmilyNeural", "Emily", "en-IE"),
        ("en-IE-ConnorNeural", "Connor", "en-IE"),
        ("en-NZ-MitchellNeural", "Mitchell", "en-NZ"),
        ("en-ZA-LeahNeural", "Leah", "en-ZA"),
        ("en-SG-LunaNeural", "Luna", "en-SG"),
    ];
    BUILTIN
        .iter()
        .map(|(id, name, language)| VoiceInfo {
            id: (*id).to_string(),
            name: format!("Microsoft {name} Online (Natural) - English"),
            language: (*language).to_string(),
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct VoiceEntry {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "ShortName", default)]
    short_name: String,
    #[serde(rename = "Locale", default)]
    locale: String,
}

/// Parse the Edge voice-list JSON into English [`VoiceInfo`] rows.
pub fn parse_voices(json: &str) -> Result<Vec<VoiceInfo>, String> {
    let entries: Vec<VoiceEntry> =
        serde_json::from_str(json).map_err(|error| format!("解析在线音色列表失败：{error}"))?;
    let voices: Vec<VoiceInfo> = entries
        .into_iter()
        .filter(|entry| {
            !entry.short_name.trim().is_empty() && plan::is_english_language(&entry.locale)
        })
        .map(|entry| VoiceInfo {
            name: if entry.name.trim().is_empty() {
                entry.short_name.clone()
            } else {
                entry.name.clone()
            },
            id: entry.short_name.trim().to_string(),
            language: entry.locale.trim().to_string(),
        })
        .collect();
    if voices.is_empty() {
        return Err("在线音色列表中没有英文音色".to_string());
    }
    Ok(voices)
}

/// Fetch the live Edge voice list (blocking, ≤10 s).
pub fn fetch_voices() -> Result<Vec<VoiceInfo>, String> {
    let url = format!("{VOICES_URL}?trustedclienttoken={TRUSTED_CLIENT_TOKEN}");
    let mut response = http_agent()
        .get(&url)
        .call()
        .map_err(|error| format!("请求在线音色列表失败：{error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("在线音色列表接口返回 HTTP {status}"));
    }
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("读取在线音色列表失败：{error}"))?;
    parse_voices(&body)
}

/// Token algorithm + Edge version used by the WebSocket handshake.
pub fn sec_ms_gec_token() -> Result<String, String> {
    super::gec::sec_ms_gec_v2_now().ok_or_else(|| "生成在线语音安全令牌失败".to_string())
}

/// `Sec-MS-GEC-Version` query value (`2-<Edge full version>`).
pub fn sec_ms_gec_version() -> String {
    format!("2-{CHROMIUM_FULL_VERSION}")
}

/// WebSocket URL for one synthesis connection.
pub fn build_ws_url(connection_id: &str, token: &str) -> String {
    format!(
        "wss://{WS_HOST}{WS_PATH}?TrustedClientToken={TRUSTED_CLIENT_TOKEN}\
         &ConnectionId={connection_id}&Sec-MS-GEC={token}&Sec-MS-GEC-Version={}",
        sec_ms_gec_version()
    )
}

/// A fresh 32-hex connection id (no external RNG dependency).
pub fn new_connection_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let pid = u128::from(std::process::id());
    let stack = &nanos as *const u128 as usize as u128;
    let seed = nanos
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(pid << 32)
        .wrapping_add(stack.rotate_left(17));
    let first = fnv1a64(&seed.to_le_bytes());
    let second = fnv1a64(&first.to_le_bytes()).rotate_left(29) ^ first;
    format!("{first:016x}{second:016x}")
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Format a Unix timestamp like Python's
/// `%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)` — the exact
/// `X-Timestamp` shape the Edge service expects.
pub fn edge_timestamp(unix_seconds: i64) -> String {
    const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = unix_seconds.div_euclid(86_400);
    let seconds_of_day = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;
    let weekday = WEEKDAYS[((days + 3).rem_euclid(7)) as usize];
    let month_name = MONTHS[(month - 1) as usize];
    format!(
        "{weekday} {month_name} {day:02} {year} {hour:02}:{minute:02}:{second:02} \
         GMT+0000 (Coordinated Universal Time)"
    )
}

/// Howard Hinnant's `civil_from_days` (proleptic Gregorian calendar, UTC).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

/// `speech.config` text frame.
pub fn speech_config_message(timestamp: &str) -> String {
    format!(
        "X-Timestamp:{timestamp}\r\n\
         Content-Type:application/json; charset=utf-8\r\n\
         Path:speech.config\r\n\r\n\
         {{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":\
         {{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\
         \"outputFormat\":\"{OUTPUT_FORMAT}\"}}}}}}}}"
    )
}

/// Escape text for embedding in the SSML document body.
pub fn escape_ssml_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Whether a voice id is safe to embed into the SSML `voice name` attribute.
pub fn is_safe_voice_id(voice_id: &str) -> bool {
    !voice_id.is_empty()
        && voice_id.len() <= 64
        && voice_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

/// `ssml` text frame for one request.
pub fn ssml_message(
    timestamp: &str,
    request_id: &str,
    text: &str,
    voice: &str,
    rate_percent: i32,
) -> String {
    format!(
        "X-RequestId:{request_id}\r\n\
         Content-Type:application/ssml+xml\r\n\
         X-Timestamp:{timestamp}\r\n\
         Path:ssml\r\n\r\n\
         <speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'>\
         <voice name='{voice}'><prosody pitch='+0Hz' rate='{rate_percent:+}%' volume='+0%'>\
         {}</prosody></voice></speak>",
        escape_ssml_text(text)
    )
}

/// Extract the MP3 payload of a binary `Path:audio` frame.
///
/// Binary frame layout: 2-byte big-endian header length, ASCII header
/// (`X-RequestId:…\r\nPath:audio\r\n`), then the audio payload.
pub fn extract_audio_payload(frame: &[u8]) -> Option<&[u8]> {
    if frame.len() < 2 {
        return None;
    }
    let header_len = usize::from(u16::from_be_bytes([frame[0], frame[1]]));
    if header_len == 0 || frame.len() < 2 + header_len {
        return None;
    }
    let header = std::str::from_utf8(&frame[2..2 + header_len]).ok()?;
    let is_audio = header
        .split("\r\n")
        .any(|line| line.trim().eq_ignore_ascii_case("Path:audio"));
    is_audio.then(|| &frame[2 + header_len..])
}

fn connect_stream() -> Result<TcpStream, String> {
    let addresses = (WS_HOST, WS_PORT)
        .to_socket_addrs()
        .map_err(|error| format!("解析微软在线语音地址失败：{error}"))?;
    let mut last_error = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, REQUEST_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
                let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(format!(
        "连接微软在线语音失败：{}",
        last_error
            .map(|error| error.to_string())
            .unwrap_or_else(|| "没有可用的网络地址".to_string())
    ))
}

fn apply_socket_timeouts(socket: &WebSocket<MaybeTlsStream<TcpStream>>) {
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => {
            let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
            let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
        }
        MaybeTlsStream::NativeTls(stream) => {
            let tcp = stream.get_ref();
            let _ = tcp.set_read_timeout(Some(REQUEST_TIMEOUT));
            let _ = tcp.set_write_timeout(Some(REQUEST_TIMEOUT));
        }
        // `MaybeTlsStream` is `#[non_exhaustive]`; future TLS backends still rely
        // on the TCP-level timeouts set before the handshake.
        _ => {}
    }
}

/// Synthesize `text` with an Edge neural voice, returning MP3 bytes.
///
/// `rate_multiplier` is the WinRT-style multiplier from `plan::speaking_rate`.
pub fn synthesize(
    text: &str,
    voice_id: Option<&str>,
    rate_multiplier: f64,
) -> Result<Vec<u8>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("朗读文本不能为空".to_string());
    }
    let voice = voice_id
        .map(str::trim)
        .filter(|voice| !voice.is_empty())
        .unwrap_or(DEFAULT_VOICE);
    if !is_safe_voice_id(voice) {
        return Err("在线音色的 id 非法".to_string());
    }
    let token = sec_ms_gec_token()?;
    let connection_id = new_connection_id();
    let url = build_ws_url(&connection_id, &token);
    let request_uri = url
        .parse::<tungstenite::http::Uri>()
        .map_err(|error| format!("构造在线语音地址失败：{error}"))?;
    let request = ClientRequestBuilder::new(request_uri)
        .with_header("Origin", ORIGIN)
        .with_header("User-Agent", USER_AGENT)
        .with_header("Pragma", "no-cache")
        .with_header("Cache-Control", "no-cache");

    let stream = connect_stream()?;
    let (mut socket, _response) = tungstenite::client_tls_with_config(request, stream, None, None)
        .map_err(|error| format!("连接微软在线语音失败：{error:?}"))?;
    apply_socket_timeouts(&socket);

    let timestamp = edge_timestamp(now_unix_seconds());
    socket
        .send(Message::text(speech_config_message(&timestamp)))
        .map_err(|error| format!("发送在线语音配置失败：{error}"))?;
    socket
        .send(Message::text(ssml_message(
            &timestamp,
            &connection_id,
            text,
            voice,
            plan::edge_rate_percent(rate_multiplier),
        )))
        .map_err(|error| format!("发送在线语音请求失败：{error}"))?;

    let mut audio: Vec<u8> = Vec::new();
    loop {
        let message = socket
            .read()
            .map_err(|error| format!("接收微软在线语音数据失败：{error}"))?;
        match message {
            Message::Binary(frame) => {
                if let Some(payload) = extract_audio_payload(&frame) {
                    audio.extend_from_slice(payload);
                }
            }
            Message::Text(text) => {
                if text.as_str().contains("Path:turn.end") {
                    break;
                }
            }
            Message::Ping(payload) => {
                let _ = socket.send(Message::Pong(payload));
            }
            Message::Pong(_) | Message::Close(_) | Message::Frame(_) => {}
        }
    }
    let _ = socket.close(None);

    if audio.is_empty() {
        return Err("微软在线语音返回了空音频".to_string());
    }
    if !plan::is_valid_mp3(&audio) {
        return Err("微软在线语音返回了非 MP3 数据".to_string());
    }
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws_url_contains_required_params() {
        let url = build_ws_url("0123456789abcdef0123456789abcdef", "ABCDEF0123456789-00FF");
        assert!(url.starts_with("wss://speech.platform.bing.com/"));
        assert!(url.contains("TrustedClientToken=6A5AA1D4EAFF4E9FB37E23D68491D6F4"));
        assert!(url.contains("ConnectionId=0123456789abcdef0123456789abcdef"));
        assert!(url.contains("Sec-MS-GEC=ABCDEF0123456789-00FF"));
        assert!(
            url.contains("Sec-MS-GEC-Version=2-143.0.3650.75"),
            "Edge rejects the handshake when the version does not match the UA: {url}"
        );
    }

    #[test]
    fn edge_version_matches_user_agent() {
        // The read-aloud endpoint requires the advertised Chromium version to be
        // consistent between the UA and `Sec-MS-GEC-Version` (otherwise: 403).
        let major = CHROMIUM_FULL_VERSION
            .split('.')
            .next()
            .expect("full version has a major part");
        assert!(
            USER_AGENT.contains(&format!("Chrome/{major}.0.0.0")),
            "{USER_AGENT}"
        );
        assert!(
            USER_AGENT.contains(&format!("Edg/{major}.0.0.0")),
            "{USER_AGENT}"
        );
        assert_eq!(sec_ms_gec_version(), format!("2-{CHROMIUM_FULL_VERSION}"));
    }

    #[test]
    fn connection_ids_are_32_hex_and_unique() {
        let first = new_connection_id();
        let second = new_connection_id();
        assert_eq!(first.len(), 32, "{first}");
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn timestamp_format_matches_python_reference() {
        assert_eq!(
            edge_timestamp(0),
            "Thu Jan 01 1970 00:00:00 GMT+0000 (Coordinated Universal Time)"
        );
        // 2026-12-11T14:15:56Z
        assert_eq!(
            edge_timestamp(1_796_998_556),
            "Fri Dec 11 2026 14:15:56 GMT+0000 (Coordinated Universal Time)"
        );
    }

    #[test]
    fn speech_config_message_shape() {
        let message =
            speech_config_message("Thu Dec 11 2026 14:15:56 GMT+0000 (Coordinated Universal Time)");
        assert!(message.starts_with("X-Timestamp:"));
        assert!(message.contains("Path:speech.config\r\n\r\n"));
        assert!(message.contains("\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\""));
        assert!(message.ends_with("}}}"));
    }

    #[test]
    fn ssml_message_escapes_text_and_sets_rate() {
        let message = ssml_message(
            "Thu Dec 11 2026 14:15:56 GMT+0000 (Coordinated Universal Time)",
            "abc123",
            "look <forward> & 'to' \"it\"",
            DEFAULT_VOICE,
            -13,
        );
        assert!(message.contains("Path:ssml\r\n\r\n<speak version='1.0'"));
        assert!(message.contains("<voice name='en-US-AriaNeural'>"));
        assert!(message.contains("rate='-13%'"));
        assert!(message.contains("look &lt;forward&gt; &amp; &apos;to&apos; &quot;it&quot;"));
        assert!(!message.contains("<forward>"));
        assert!(ssml_message("t", "id", "hi", "en-GB-RyanNeural", 0).contains("rate='+0%'"));
    }

    #[test]
    fn voice_ids_are_validated() {
        assert!(is_safe_voice_id("en-US-AriaNeural"));
        assert!(is_safe_voice_id("en_GB_Ryan"));
        assert!(!is_safe_voice_id(""));
        assert!(!is_safe_voice_id("en-US-AriaNeural'/><script>"));
        assert!(!is_safe_voice_id("x".repeat(65).as_str()));
    }

    #[test]
    fn binary_audio_frames_are_parsed() {
        let payload = b"ID3\x04\x00\x00";
        let header = b"X-RequestId:abc\r\nPath:audio\r\n";
        let mut frame = Vec::new();
        frame.extend_from_slice(&(header.len() as u16).to_be_bytes());
        frame.extend_from_slice(header);
        frame.extend_from_slice(payload);
        assert_eq!(extract_audio_payload(&frame), Some(payload.as_slice()));

        // Non-audio paths and malformed frames are ignored.
        let header = b"X-RequestId:abc\r\nPath:turn.start\r\n";
        let mut other = Vec::new();
        other.extend_from_slice(&(header.len() as u16).to_be_bytes());
        other.extend_from_slice(header);
        other.extend_from_slice(b"ignored");
        assert_eq!(extract_audio_payload(&other), None);
        assert_eq!(extract_audio_payload(&[]), None);
        assert_eq!(extract_audio_payload(&[0, 9]), None);
        assert_eq!(extract_audio_payload(&[0, 0]), None);
    }

    #[test]
    fn parses_voice_list_json_and_filters_english() {
        let json = r#"[
            {"Name":"Microsoft Aria Online (Natural) - English (United States)",
             "ShortName":"en-US-AriaNeural","Gender":"Female","Locale":"en-US"},
            {"Name":"Microsoft Xiaoxiao Online (Natural) - Chinese (Mainland)",
             "ShortName":"zh-CN-XiaoxiaoNeural","Gender":"Female","Locale":"zh-CN"},
            {"Name":"Microsoft Ryan Online (Natural) - English (United Kingdom)",
             "ShortName":"en-GB-RyanNeural","Gender":"Male","Locale":"en-GB"}
        ]"#;
        let voices = parse_voices(json).expect("voices");
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].id, "en-US-AriaNeural");
        assert_eq!(voices[0].language, "en-US");
        assert_eq!(voices[1].id, "en-GB-RyanNeural");

        assert!(parse_voices("[]").is_err());
        assert!(
            parse_voices(r#"[{"ShortName":"zh-CN-XiaoxiaoNeural","Locale":"zh-CN"}]"#).is_err()
        );
        assert!(parse_voices("not json").is_err());
    }

    #[test]
    fn builtin_voices_are_english_and_nonempty() {
        let voices = builtin_voices();
        assert!(voices.len() >= 10);
        assert!(voices.iter().all(|voice| voice.language.starts_with("en")));
        assert!(voices.iter().any(|voice| voice.id == DEFAULT_VOICE));
        assert!(voices.iter().all(|voice| is_safe_voice_id(&voice.id)));
    }

    /// Live protocol check: Edge voice list (network, run with `--ignored`).
    #[test]
    #[ignore = "网络测试：需要访问 speech.platform.bing.com"]
    fn live_voice_list_returns_english_voices() {
        let voices = fetch_voices().expect("voice list");
        assert!(!voices.is_empty());
        assert!(voices.iter().all(|voice| voice.language.starts_with("en")));
        assert!(voices.iter().any(|voice| voice.id == "en-US-AriaNeural"));
    }

    /// Live protocol check: full WebSocket synthesis must produce decodable MP3.
    #[test]
    #[ignore = "网络测试：需要访问 speech.platform.bing.com（WebSocket）"]
    fn live_synthesis_returns_mp3() {
        let bytes = synthesize("hello", Some(DEFAULT_VOICE), 0.867).expect("mp3 bytes");
        assert!(
            bytes.len() >= plan::MIN_ONLINE_AUDIO_BYTES,
            "{}",
            bytes.len()
        );
        assert!(plan::is_valid_mp3(&bytes));
        assert_eq!(
            plan::detect_audio_format(&bytes),
            Some(plan::AudioFormat::Mp3)
        );
        // The playback path must be able to decode the response (mp3 feature).
        use rodio::Source as _;
        let source = rodio::Decoder::try_from(std::io::Cursor::new(bytes.clone()))
            .expect("rodio decodes the Edge MP3");
        let channels = u64::from(source.channels().get());
        let sample_rate = source.sample_rate().get();
        let samples = source.count() as u64;
        let millis = samples * 1000 / (channels.max(1) * u64::from(sample_rate).max(1));
        assert!(millis >= 100, "decoded audio is only {millis} ms");
    }
}
