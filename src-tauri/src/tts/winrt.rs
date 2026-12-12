//! WinRT `SpeechSynthesizer` engine: the primary offline Windows backend.
//!
//! All COM/WinRT objects are created and used **only** on the dedicated
//! `tts-worker` thread (see `tts/mod.rs`); nothing here is `Send`.
#![cfg(windows)]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{Interface, HSTRING};
use windows::Media::SpeechSynthesis::{
    SpeechAppendedSilence, SpeechSynthesisStream, SpeechSynthesizer, VoiceInformation,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStream};
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows_future::AsyncStatus;

use crate::models::VoiceInfo;

use super::plan;

/// Human readable engine label reported through `TtsStatus.engine`.
pub const DISPLAY_NAME: &str = "Windows 离线语音（WinRT）";

/// WinRT synthesizer plus its WAV cache; owned by the worker thread.
pub struct WinRtEngine {
    synth: SpeechSynthesizer,
    voices: Vec<VoiceInfo>,
    windows_voices: Vec<VoiceInformation>,
    voice_index: usize,
    cache_dir: PathBuf,
    cache: HashMap<String, Arc<Vec<u8>>>,
}

impl WinRtEngine {
    /// Create the synthesizer and select an English voice.
    ///
    /// Fails with a short reason when no English WinRT voice is installed; the
    /// worker then falls back to SAPI (see `create_system_engine`).
    pub fn new(preferred_voice_id: Option<&str>, cache_dir: PathBuf) -> Result<Self, String> {
        let synth =
            SpeechSynthesizer::new().map_err(|error| format!("创建语音合成器失败：{error}"))?;
        let all =
            SpeechSynthesizer::AllVoices().map_err(|error| format!("枚举系统语音失败：{error}"))?;
        let count = all.Size().map_err(|error| error.to_string())?;

        let mut voices = Vec::with_capacity(count as usize);
        let mut windows_voices = Vec::with_capacity(count as usize);
        for index in 0..count {
            let voice = all.GetAt(index).map_err(|error| error.to_string())?;
            let id = voice
                .Id()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let name = voice
                .DisplayName()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let language = voice
                .Language()
                .map(|value| value.to_string())
                .unwrap_or_default();
            if id.is_empty() || !plan::is_english_language(&language) {
                continue;
            }
            voices.push(VoiceInfo { id, name, language });
            windows_voices.push(voice);
        }

        let Some(voice_index) = plan::pick_voice_index(&voices, preferred_voice_id) else {
            return Err("未检测到英文 WinRT 语音".to_string());
        };
        if let Some(voice) = windows_voices.get(voice_index) {
            synth
                .SetVoice(voice)
                .map_err(|error| format!("选择语音失败：{error}"))?;
        }

        Ok(Self {
            synth,
            voices,
            windows_voices,
            voice_index,
            cache_dir,
            cache: HashMap::new(),
        })
    }

    pub fn display_name(&self) -> &'static str {
        DISPLAY_NAME
    }

    pub fn voices(&self) -> &[VoiceInfo] {
        &self.voices
    }

    fn selected_voice_id(&self) -> String {
        self.voices
            .get(self.voice_index)
            .map(|voice| voice.id.clone())
            .unwrap_or_else(|| "default".to_string())
    }

    /// Switch to a user-selected English voice (no-op when unavailable).
    pub fn ensure_voice(&mut self, voice_id: Option<&str>) {
        let wanted = match voice_id {
            Some(id) if !id.trim().is_empty() => id.trim(),
            _ => return,
        };
        if self.selected_voice_id() == wanted {
            return;
        }
        if let Some(index) = plan::pick_voice_index(&self.voices, Some(wanted)) {
            if let Some(voice) = self.windows_voices.get(index) {
                if self.synth.SetVoice(voice).is_ok() {
                    self.voice_index = index;
                    // Different voice => cached audio is no longer valid.
                    self.cache.clear();
                }
            }
        }
    }

    /// Warm up the voice pipeline once (best effort); never fatal.
    pub fn prewarm(&mut self) {
        if let Ok(options) = self.synth.Options() {
            let _ = options.SetAudioVolume(1.0);
            let _ = options.SetAppendedSilence(SpeechAppendedSilence::Min);
        }
        let _ = self.wav_for("hello", 1.0);
    }

    /// Synthesize `text` into WAV bytes, using the in-memory/disk cache.
    pub fn synthesize(&mut self, text: &str, rate: f64) -> Result<Arc<Vec<u8>>, String> {
        self.wav_for(text, rate)
    }

    fn synth_to_wav(&self, text: &str, rate: f64) -> Result<Vec<u8>, String> {
        let options = self
            .synth
            .Options()
            .map_err(|error| format!("读取语音选项失败：{error}"))?;
        options
            .SetSpeakingRate(rate.clamp(plan::MIN_SPEAKING_RATE, plan::MAX_SPEAKING_RATE))
            .map_err(|error| format!("设置语速失败：{error}"))?;

        let operation = self
            .synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))
            .map_err(|error| format!("提交合成请求失败：{error}"))?;
        let stream = wait_for_operation(operation, "语音合成")?;
        Self::read_stream(&stream)
    }

    fn read_stream(stream: &SpeechSynthesisStream) -> Result<Vec<u8>, String> {
        let content_type = stream
            .ContentType()
            .map(|value| value.to_string())
            .unwrap_or_default();
        if !content_type.to_ascii_lowercase().contains("wav") {
            return Err(format!("意外的音频格式：{content_type}"));
        }
        let size = stream.Size().map_err(|error| error.to_string())?;
        let size = u32::try_from(size).map_err(|_| "合成音频过大".to_string())?;
        if size == 0 {
            return Err("合成音频为空".to_string());
        }
        let random_access: IRandomAccessStream =
            stream.cast().map_err(|error| error.to_string())?;
        let reader =
            DataReader::CreateDataReader(&random_access).map_err(|error| error.to_string())?;
        let load = reader.LoadAsync(size).map_err(|error| error.to_string())?;
        let loaded = wait_for_operation(load, "音频读取")?;
        if loaded != size {
            return Err(format!("音频流未读完：{loaded}/{size}"));
        }
        let buffer = reader.ReadBuffer(size).map_err(|error| error.to_string())?;
        let access: IBufferByteAccess = buffer.cast().map_err(|error| error.to_string())?;
        // SAFETY: `IBufferByteAccess::Buffer` exposes the buffer bytes for the
        // duration of the `DataReader`/`IBuffer` pair we still own.
        let pointer = unsafe { access.Buffer().map_err(|error| error.to_string())? };
        let bytes = unsafe { std::slice::from_raw_parts(pointer, size as usize) }.to_vec();
        Ok(bytes)
    }

    fn wav_for(&mut self, text: &str, rate: f64) -> Result<Arc<Vec<u8>>, String> {
        let key = plan::cache_key(text, &self.selected_voice_id(), rate);
        if let Some(bytes) = self.cache.get(&key) {
            return Ok(bytes.clone());
        }

        let path = self.cache_dir.join(&key);
        let cached = fs::read(&path)
            .ok()
            .filter(|bytes| plan::is_valid_wav(bytes));
        let bytes = match cached {
            Some(bytes) => Arc::new(bytes),
            None => {
                fs::create_dir_all(&self.cache_dir)
                    .map_err(|error| format!("创建语音缓存目录失败：{error}"))?;
                let synthesized = self.synth_to_wav(text, rate)?;
                if plan::is_valid_wav(&synthesized) {
                    let _ = super::write_cache_file(&path, &synthesized);
                }
                Arc::new(synthesized)
            }
        };

        if self.cache.len() >= 256 {
            self.cache.clear();
        }
        self.cache.insert(key, bytes.clone());
        Ok(bytes)
    }
}

/// Block the worker thread until a WinRT async operation completes.
///
/// `windows-future` 0.3 only exposes `IntoFuture` (async), so the worker polls
/// `Status()` with a short sleep. This runs exclusively on the TTS worker
/// thread — never on the UI thread — and the operation itself completes on a
/// Windows thread-pool thread, so polling inside an MTA is safe.
fn wait_for_operation<T>(
    operation: windows_future::IAsyncOperation<T>,
    what: &str,
) -> Result<T, String>
where
    T: windows::core::RuntimeType,
{
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let status = operation
            .Status()
            .map_err(|error| format!("{what}状态查询失败：{error}"))?;
        if status == AsyncStatus::Completed {
            return operation
                .GetResults()
                .map_err(|error| format!("{what}失败：{error}"));
        }
        if status == AsyncStatus::Error {
            let code = operation.ErrorCode().map(|code| code.0).unwrap_or(-1);
            return Err(format!("{what}失败（HRESULT 0x{code:08X}）"));
        }
        if status == AsyncStatus::Canceled {
            return Err(format!("{what}已取消"));
        }
        if Instant::now() > deadline {
            let _ = operation.Cancel();
            return Err(format!("{what}超时"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
