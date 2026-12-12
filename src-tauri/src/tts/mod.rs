//! Speech service: offline Windows engines (WinRT → SAPI fallback) plus online
//! engines (Microsoft Edge / Google Translate / custom URL template), all
//! owned by a single long-lived `tts-worker` thread.
//!
//! Public contract consumed by the command layer (stable):
//! - [`TtsService::spawn`] starts the dedicated worker thread and returns immediately;
//! - [`TtsService::speak`] queues/interrupts playback without ever blocking the caller;
//! - [`TtsService::stop`] immediately silences playback and drops pending work;
//! - [`TtsService::set_config`] applies rate/volume/repeat/voice for later requests;
//! - [`TtsService::reconfigure`] rebuilds the engines after settings were saved;
//! - [`TtsService::status`] returns a snapshot for the UI;
//! - [`TtsService::shutdown`] stops playback and terminates the worker.
//!
//! Engine model (see `docs/tts-online-design.md` §4): the worker always keeps a
//! `system` engine (WinRT, falling back to SAPI5) plus an `active` engine chosen
//! by the user settings. Online engines are tried first; on initialization or
//! synthesis failure the worker automatically falls back to the `system` engine
//! and reports `TtsStatus.fallback = true` — dictation never stops abruptly.
//!
//! Playback state is reported to the webview through the `tts-state` event with
//! a [`TtsStatePayload`] body.
//!
//! Threading model: a single long-lived `tts-worker` thread owns the COM
//! apartment, the WinRT/SAPI synthesizers, the online HTTP/WebSocket clients and
//! the audio device. The UI thread only bumps an epoch counter, optionally stops
//! the currently shared `rodio::Player`, and pushes a command into an mpsc
//! channel. Every worker step re-checks the epoch so a newer request cancels
//! the older one immediately.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;

use crate::models::TtsStatus;
use crate::storage::settings::TtsEngineKind;

pub mod gec;
pub mod plan;

#[cfg(windows)]
pub mod edge;
#[cfg(windows)]
pub mod online;
#[cfg(windows)]
pub mod sapi;
#[cfg(windows)]
pub mod winrt;

/// Event name consumed by the frontend (`src/lib/ipc.ts`).
pub const EVENT_NAME: &str = "tts-state";

/// Delay between repeated readings of the same word.
const REPEAT_PAUSE_MS: u64 = 800;
/// How long a single playback may block before we give up (safety net only).
const MAX_PLAYBACK_MS: u64 = 30_000;

/// Per-request speech configuration derived from user settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TtsConfig {
    /// Target speech rate in words per minute (legacy-compatible 60..=260).
    pub rate_wpm: i64,
    /// Playback volume in `0.0..=1.0`.
    pub volume: f64,
    /// Default repeat count for quiz playback (1..=5).
    pub repeat: u8,
    /// Preferred offline (system) voice id; `None` means "engine default English voice".
    pub voice_id: Option<String>,
    /// Preferred speech engine (`system` / `microsoft` / `google` / `custom`).
    pub engine: TtsEngineKind,
    /// Online voice id (e.g. `en-US-AriaNeural`); `None` means engine default.
    pub online_voice: Option<String>,
    /// Custom URL template; only used when `engine == custom`.
    pub custom_url: Option<String>,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            rate_wpm: 130,
            volume: 0.9,
            repeat: 2,
            voice_id: None,
            engine: TtsEngineKind::Microsoft,
            online_voice: None,
            custom_url: None,
        }
    }
}

/// Payload of the `tts-state` event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatePayload {
    /// One of `starting`, `ready`, `speaking`, `idle`, `error`.
    pub state: &'static str,
    /// Stable machine-readable error code, when `state == "error"`.
    pub code: Option<&'static str>,
    /// User-facing Chinese message, when `state == "error"`.
    pub message: Option<String>,
}

impl TtsStatePayload {
    pub fn simple(state: &'static str) -> Self {
        Self {
            state,
            code: None,
            message: None,
        }
    }

    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            state: "error",
            code: Some(code),
            message: Some(message.into()),
        }
    }
}

fn emit(app: &AppHandle, payload: &TtsStatePayload) {
    use tauri::Emitter;
    let _ = app.emit(EVENT_NAME, payload);
}

/// A single request to read `text` out loud.
#[derive(Debug, Clone)]
struct SpeakRequest {
    request_id: u64,
    text: String,
    repeat: u8,
    rate_wpm: i64,
    volume: f64,
    voice_id: Option<String>,
}

enum Command {
    Speak(SpeakRequest),
    Stop,
    /// Rebuild the engines after `save_settings` persisted a new configuration.
    Reconfigure(TtsConfig),
    Shutdown,
}

pub struct TtsService {
    sender: Sender<Command>,
    epoch: Arc<AtomicU64>,
    next_id: Arc<AtomicU64>,
    config: Arc<Mutex<TtsConfig>>,
    status: Arc<Mutex<TtsStatus>>,
    #[cfg(windows)]
    playing: Arc<Mutex<Option<Arc<rodio::Player>>>>,
}

impl TtsService {
    /// Start the speech worker. Never blocks and never touches the UI thread.
    pub fn spawn(app: AppHandle, cache_dir: PathBuf, config: TtsConfig) -> Self {
        let (sender, receiver) = mpsc::channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let next_id = Arc::new(AtomicU64::new(0));
        let config = Arc::new(Mutex::new(plan::normalize_config(config)));
        let status = Arc::new(Mutex::new(TtsStatus::initializing()));
        #[cfg(windows)]
        let playing = Arc::new(Mutex::new(None));

        let service = Self {
            sender: sender.clone(),
            epoch: epoch.clone(),
            next_id: next_id.clone(),
            config: config.clone(),
            status: status.clone(),
            #[cfg(windows)]
            playing: playing.clone(),
        };

        emit(&app, &TtsStatePayload::simple("starting"));

        let spawn_result = {
            let app = app.clone();
            let status = status.clone();
            std::thread::Builder::new()
                .name("tts-worker".to_string())
                .spawn(move || {
                    #[cfg(windows)]
                    worker::run(worker::WorkerContext {
                        app,
                        receiver,
                        epoch: epoch.clone(),
                        config,
                        status,
                        playing,
                        cache_dir,
                    });
                    #[cfg(not(windows))]
                    {
                        let _ = (receiver, epoch, config, status, cache_dir);
                        reject_all(&app, "engine_init_failed", "当前平台不支持语音朗读");
                    }
                })
        };

        if let Err(error) = spawn_result {
            if let Ok(mut guard) = status.lock() {
                guard.message = Some(format!("语音线程启动失败：{error}"));
            }
            emit(
                &app,
                &TtsStatePayload::error("engine_init_failed", "语音线程启动失败"),
            );
        }

        service
    }

    /// Update the configuration used by subsequent requests (never re-synthesizes).
    pub fn set_config(&self, config: TtsConfig) {
        if let Ok(mut guard) = self.config.lock() {
            *guard = plan::normalize_config(config);
        }
    }

    /// Apply a saved configuration: update it and ask the worker to rebuild the
    /// engines if the engine-relevant fields changed (fires a fresh `ready`).
    pub fn reconfigure(&self, config: TtsConfig) {
        let normalized = plan::normalize_config(config);
        if let Ok(mut guard) = self.config.lock() {
            *guard = normalized.clone();
        }
        let _ = self.sender.send(Command::Reconfigure(normalized));
    }

    /// Read `text` aloud. Interrupts whatever is currently playing.
    pub fn speak(&self, text: &str, repeat: Option<u8>) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let config = match self.config.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let request_id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.epoch.store(request_id, Ordering::SeqCst);
        self.stop_current_player();
        let request = SpeakRequest {
            request_id,
            text: text.to_string(),
            repeat: repeat.unwrap_or(config.repeat).clamp(1, 5),
            rate_wpm: config.rate_wpm,
            volume: config.volume,
            voice_id: config.voice_id,
        };
        let _ = self.sender.send(Command::Speak(request));
    }

    /// Stop playback immediately and discard pending requests.
    pub fn stop(&self) {
        let request_id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.epoch.store(request_id, Ordering::SeqCst);
        self.stop_current_player();
        let _ = self.sender.send(Command::Stop);
    }

    /// Stop playback and terminate the worker thread.
    pub fn shutdown(&self) {
        self.epoch.store(u64::MAX, Ordering::SeqCst);
        self.stop_current_player();
        let _ = self.sender.send(Command::Shutdown);
    }

    pub fn status(&self) -> TtsStatus {
        match self.status.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    #[cfg(windows)]
    fn stop_current_player(&self) {
        let taken = match self.playing.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if let Some(player) = taken {
            player.stop();
        }
    }

    #[cfg(not(windows))]
    fn stop_current_player(&self) {}
}

#[cfg(not(windows))]
fn reject_all(app: &AppHandle, code: &'static str, message: &'static str) {
    emit(app, &TtsStatePayload::error(code, message));
}

/// Reply with an error event to every queued request so the UI never hangs
/// waiting for speech that can never happen (engine init failure path).
fn reject_pending(app: &AppHandle, receiver: &Receiver<Command>, code: &'static str, message: &str) {
    emit(app, &TtsStatePayload::error(code, message));
    while let Ok(command) = receiver.try_recv() {
        match command {
            Command::Speak(_) => emit(app, &TtsStatePayload::error(code, message)),
            Command::Stop => emit(app, &TtsStatePayload::simple("idle")),
            Command::Reconfigure(_) => {}
            Command::Shutdown => break,
        }
    }
}

/// Atomic cache write: temp file in the same directory, then rename.
#[cfg(windows)]
pub(crate) fn write_cache_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, path)
}

/// Unified speech engine owned by the worker thread.
///
/// The variant tells the worker how to speak: WinRT/online engines synthesize
/// bytes that rodio plays (so the same repeat/interrupt loop applies), whereas
/// SAPI speaks directly through its async COM voice.
#[cfg(windows)]
pub enum SpeechEngine {
    /// Windows WinRT `SpeechSynthesizer` (primary offline engine).
    WinRt(winrt::WinRtEngine),
    /// Windows SAPI5 fallback for machines with only Desktop English voices.
    Sapi(sapi::SapiEngine),
    /// Microsoft Edge / Google / custom online provider.
    Online(online::OnlineEngine),
}

#[cfg(windows)]
impl SpeechEngine {
    /// Machine-readable kind id reported through `TtsStatus.kind`.
    fn status_kind(&self) -> &'static str {
        match self {
            Self::WinRt(_) | Self::Sapi(_) => "system",
            Self::Online(engine) => engine.kind_id(),
        }
    }

    /// Human readable engine name reported through `TtsStatus.engine`.
    fn display_name(&self) -> &'static str {
        match self {
            Self::WinRt(engine) => engine.display_name(),
            Self::Sapi(engine) => engine.display_name(),
            Self::Online(engine) => engine.display_name(),
        }
    }

    fn is_online(&self) -> bool {
        matches!(self, Self::Online(_))
    }

    /// Whether the engine speaks directly (SAPI) instead of returning bytes.
    fn is_direct(&self) -> bool {
        matches!(self, Self::Sapi(_))
    }

    fn voices(&self) -> &[crate::models::VoiceInfo] {
        match self {
            Self::WinRt(engine) => engine.voices(),
            Self::Sapi(engine) => engine.voices(),
            Self::Online(engine) => engine.voices(),
        }
    }

    fn prewarm(&mut self) {
        match self {
            Self::WinRt(engine) => engine.prewarm(),
            Self::Sapi(_) | Self::Online(_) => {}
        }
    }

    fn synthesize(&mut self, text: &str, rate: f64) -> Result<Arc<Vec<u8>>, String> {
        match self {
            Self::WinRt(engine) => engine.synthesize(text, rate),
            Self::Online(engine) => engine.synthesize(text, rate),
            Self::Sapi(_) => Err("当前离线语音引擎不支持预合成".to_string()),
        }
    }
}

/// `system` engines try WinRT first and fall back to SAPI5; online engines are
/// constructed for `microsoft` / `google` / `custom`.
#[cfg(windows)]
fn create_engine(
    kind: TtsEngineKind,
    config: &TtsConfig,
    cache_dir: &std::path::Path,
    online_voices: &[crate::models::VoiceInfo],
) -> Result<SpeechEngine, String> {
    if kind == TtsEngineKind::System {
        return create_system_engine(config.voice_id.as_deref(), cache_dir);
    }
    let engine = online::OnlineEngine::new(
        kind,
        config.online_voice.clone(),
        config.custom_url.clone(),
        cache_dir.to_path_buf(),
        online_voices.to_vec(),
    )?;
    Ok(SpeechEngine::Online(engine))
}

/// Create the offline engine: WinRT first, SAPI5 as the last resort.
#[cfg(windows)]
fn create_system_engine(
    preferred_voice: Option<&str>,
    cache_dir: &std::path::Path,
) -> Result<SpeechEngine, String> {
    match winrt::WinRtEngine::new(preferred_voice, cache_dir.to_path_buf()) {
        Ok(engine) => Ok(SpeechEngine::WinRt(engine)),
        Err(winrt_error) => match sapi::SapiEngine::new(preferred_voice) {
            Ok(engine) => Ok(SpeechEngine::Sapi(engine)),
            Err(sapi_error) => Err(format!(
                "WinRT（{winrt_error}）；SAPI（{sapi_error}）"
            )),
        },
    }
}

#[cfg(windows)]
mod worker {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use tauri::AppHandle;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    use super::plan;
    use super::{
        create_engine, create_system_engine, emit, reject_pending, Command, SpeakRequest,
        SpeechEngine, TtsConfig, TtsStatePayload, EVENT_NAME, MAX_PLAYBACK_MS, REPEAT_PAUSE_MS,
    };
    use crate::models::{TtsStatus, VoiceInfo};
    use crate::storage::settings::TtsEngineKind;

    /// RAII COM apartment guard for the worker thread.
    struct ComGuard;

    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    fn init_com() -> Result<ComGuard, String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|error| format!("CoInitializeEx 失败：{error}"))?;
        Ok(ComGuard)
    }

    /// Everything the worker thread needs; bundled to keep the signature small.
    pub(super) struct WorkerContext {
        pub app: AppHandle,
        pub receiver: Receiver<Command>,
        pub epoch: Arc<AtomicU64>,
        pub config: Arc<Mutex<TtsConfig>>,
        pub status: Arc<Mutex<TtsStatus>>,
        pub playing: Arc<Mutex<Option<Arc<rodio::Player>>>>,
        pub cache_dir: PathBuf,
    }

    pub(super) fn run(context: WorkerContext) {
        let WorkerContext {
            app,
            receiver,
            epoch,
            config,
            status,
            playing,
            cache_dir,
        } = context;
        let _com = match init_com() {
            Ok(guard) => guard,
            Err(error) => {
                set_status(&status, TtsStatus::unavailable(&error));
                reject_pending(
                    &app,
                    &receiver,
                    "engine_init_failed",
                    "语音引擎初始化失败，朗读功能暂不可用",
                );
                return;
            }
        };

        let initial_config = match config.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let mut worker = WorkerState::new(app, epoch, status, playing, cache_dir, initial_config);
        worker.bootstrap();

        while let Ok(first) = receiver.recv() {
            let mut pending = vec![first];
            while let Ok(command) = receiver.try_recv() {
                pending.push(command);
            }

            let mut speak: Option<SpeakRequest> = None;
            let mut shutdown = false;
            for command in pending {
                match command {
                    Command::Speak(request) => {
                        // Coalesce: only the newest request can still be current
                        // (older ones are cancelled by the epoch counter).
                        if request.request_id >= speak.as_ref().map_or(0, |r| r.request_id) {
                            speak = Some(request);
                        }
                    }
                    Command::Stop => {
                        speak = None;
                        emit(&worker.app, &TtsStatePayload::simple("idle"));
                    }
                    Command::Reconfigure(config) => {
                        worker.apply_config(config);
                    }
                    Command::Shutdown => {
                        shutdown = true;
                        break;
                    }
                }
            }
            if shutdown {
                break;
            }
            if let Some(request) = speak {
                if worker.epoch.load(Ordering::SeqCst) == request.request_id {
                    worker.handle_speak(request);
                }
            }
        }

        worker.shutdown();
        // Keep the event name referenced so a future publisher stays in sync.
        let _ = EVENT_NAME;
    }

    fn set_status(status: &Mutex<TtsStatus>, value: TtsStatus) {
        match status.lock() {
            Ok(mut guard) => *guard = value,
            Err(poisoned) => *poisoned.into_inner() = value,
        }
    }

    /// The complete worker state: both engines, the shared audio sink and caches.
    struct WorkerState {
        app: AppHandle,
        epoch: Arc<AtomicU64>,
        status: Arc<Mutex<TtsStatus>>,
        config: TtsConfig,
        /// Offline engine kept for the automatic fallback path.
        system: Option<SpeechEngine>,
        /// Engine used for the next request (system or online).
        active: Option<SpeechEngine>,
        /// `true` once an online engine failed and the offline engine took over.
        fallback: bool,
        /// Cached Edge voice list (network is only hit once per process).
        edge_voices: Option<Vec<VoiceInfo>>,
        /// Non-fatal note (e.g. voice-list fetch failure) surfaced via status.
        voices_warning: Option<String>,
        sink: Option<rodio::MixerDeviceSink>,
        playing: Arc<Mutex<Option<Arc<rodio::Player>>>>,
        cache_dir: PathBuf,
    }

    impl WorkerState {
        fn new(
            app: AppHandle,
            epoch: Arc<AtomicU64>,
            status: Arc<Mutex<TtsStatus>>,
            playing: Arc<Mutex<Option<Arc<rodio::Player>>>>,
            cache_dir: PathBuf,
            config: TtsConfig,
        ) -> Self {
            Self {
                app,
                epoch,
                status,
                config,
                system: None,
                active: None,
                fallback: false,
                edge_voices: None,
                voices_warning: None,
                sink: None,
                playing,
                cache_dir,
            }
        }

        /// Create both engines and publish the initial status + `ready` event.
        fn bootstrap(&mut self) {
            if !self.rebuild_engines(true) {
                return;
            }
            self.prewarm_active();
        }

        fn publish_status(&self, message: Option<String>) {
            let message = message.or_else(|| self.voices_warning.clone());
            let snapshot = match self.active.as_ref() {
                Some(engine) => TtsStatus {
                    available: true,
                    engine: engine.display_name().to_string(),
                    kind: engine.status_kind().to_string(),
                    fallback: self.fallback,
                    online: engine.is_online(),
                    voices: engine.voices().to_vec(),
                    message,
                },
                None => TtsStatus {
                    available: false,
                    engine: "语音引擎不可用".to_string(),
                    kind: "none".to_string(),
                    fallback: false,
                    online: false,
                    voices: Vec::new(),
                    message,
                },
            };
            set_status(&self.status, snapshot);
        }

        /// (Re)create the offline engine and the configured primary engine.
        ///
        /// Returns whether an engine is available. When the primary engine
        /// fails, the offline engine takes over and `fallback` is set.
        fn rebuild_engines(&mut self, announce: bool) -> bool {
            self.fallback = false;
            self.system = create_system_engine(self.config.voice_id.as_deref(), &self.cache_dir).ok();

            let message = match self.create_primary_engine() {
                Ok(engine) => {
                    self.active = Some(engine);
                    self.voices_warning.clone()
                }
                Err(error) => self.apply_startup_failure(&error),
            };
            let available = self.active.is_some();
            self.publish_status(message.clone());
            if announce {
                if available {
                    emit(&self.app, &TtsStatePayload::simple("ready"));
                } else {
                    let text = message.unwrap_or_else(|| {
                        "未检测到可用的语音引擎：请检查网络连接，或在设置中选择 Windows 离线语音"
                            .to_string()
                    });
                    emit(&self.app, &TtsStatePayload::error("engine_init_failed", text));
                }
            }
            available
        }

        fn apply_startup_failure(&mut self, error: &str) -> Option<String> {
            if plan::can_fall_back(self.fallback, self.system.is_some()) {
                self.active = self.system.take();
                self.fallback = true;
                Some(plan::fallback_message(error))
            } else {
                self.active = None;
                Some(format!(
                    "语音引擎初始化失败：{error}。请检查网络连接，或在设置中选择 Windows 离线语音（需先在 Windows 设置中安装英语语音包）"
                ))
            }
        }

        fn create_primary_engine(&mut self) -> Result<SpeechEngine, String> {
            let kind = self.config.engine;
            let online_voices = if kind == TtsEngineKind::System {
                Vec::new()
            } else {
                self.online_voices(kind)
            };
            create_engine(kind, &self.config, &self.cache_dir, &online_voices)
        }

        /// Voice list for an online engine; Edge prefers the live list and falls
        /// back to the built-in English list (never fails the engine creation).
        fn online_voices(&mut self, kind: TtsEngineKind) -> Vec<VoiceInfo> {
            match kind {
                TtsEngineKind::Microsoft => {
                    if let Some(voices) = &self.edge_voices {
                        return voices.clone();
                    }
                    match super::edge::fetch_voices() {
                        Ok(voices) => {
                            self.voices_warning = None;
                            self.edge_voices = Some(voices.clone());
                            voices
                        }
                        Err(error) => {
                            self.voices_warning = Some(format!(
                                "在线音色列表获取失败，已使用内置英文音色（{error}）"
                            ));
                            let builtin = super::edge::builtin_voices();
                            self.edge_voices = Some(builtin.clone());
                            builtin
                        }
                    }
                }
                TtsEngineKind::Google => super::online::google_voices(),
                _ => Vec::new(),
            }
        }

        fn prewarm_active(&mut self) {
            if let Some(engine) = self.active.as_mut() {
                engine.prewarm();
            }
        }

        /// Apply a configuration saved by the settings command.
        fn apply_config(&mut self, config: TtsConfig) {
            let needs_rebuild = plan::engine_config_changed(&self.config, &config);
            self.config = config;
            if !needs_rebuild {
                return;
            }
            if self.rebuild_engines(true) {
                self.prewarm_active();
            }
        }

        fn handle_speak(&mut self, request: SpeakRequest) {
            if request.text.trim().is_empty() {
                return;
            }
            let rate = plan::speaking_rate(request.rate_wpm);
            let mut tried_fallback = false;
            loop {
                if self.epoch.load(Ordering::SeqCst) != request.request_id {
                    return;
                }
                let Some(active) = self.active.as_ref() else {
                    emit(
                        &self.app,
                        &TtsStatePayload::error(
                            "no_engine",
                            "当前没有可用的语音引擎：请检查网络连接，或在设置中选择 Windows 离线语音",
                        ),
                    );
                    return;
                };
                if active.is_direct() {
                    self.speak_direct(&request);
                    return;
                }

                if let Some(SpeechEngine::WinRt(engine)) = self.active.as_mut() {
                    engine.ensure_voice(request.voice_id.as_deref());
                }
                let synthesized = match self.active.as_mut() {
                    Some(engine) => engine.synthesize(&request.text, rate),
                    None => Err("语音引擎不可用".to_string()),
                };
                match synthesized {
                    Ok(bytes) => {
                        if let Ok(mut guard) = self.status.lock() {
                            guard.available = true;
                        }
                        self.play_repeats(&bytes, &request);
                        return;
                    }
                    Err(error) => {
                        let online = self
                            .active
                            .as_ref()
                            .is_some_and(SpeechEngine::is_online);
                        if online && !tried_fallback {
                            tried_fallback = true;
                            if self.fallback_to_system(&error) {
                                continue;
                            }
                        }
                        // Never log the user's text, only the engine error.
                        eprintln!("[tts] 语音合成失败：{error}");
                        emit(
                            &self.app,
                            &TtsStatePayload::error(
                                "synthesis_failed",
                                format!("朗读合成失败：{error}"),
                            ),
                        );
                        return;
                    }
                }
            }
        }

        /// Switch from the online engine to the offline one and tell the UI.
        fn fallback_to_system(&mut self, reason: &str) -> bool {
            if !plan::can_fall_back(self.fallback, self.system.is_some()) {
                return false;
            }
            let Some(system) = self.system.take() else {
                return false;
            };
            self.active = Some(system);
            self.fallback = true;
            self.voices_warning = None;
            self.publish_status(Some(plan::fallback_message(reason)));
            emit(&self.app, &TtsStatePayload::simple("ready"));
            true
        }

        /// Speak via SAPI5, which plays synchronously on this thread.
        fn speak_direct(&mut self, request: &SpeakRequest) {
            let rate = plan::speaking_rate(request.rate_wpm);
            let total = request.repeat.max(1);
            for index in 0..total {
                if self.epoch.load(Ordering::SeqCst) != request.request_id {
                    return;
                }
                emit(&self.app, &TtsStatePayload::simple("speaking"));
                let completed = match self.active.as_ref() {
                    Some(SpeechEngine::Sapi(engine)) => engine.speak(
                        &request.text,
                        rate,
                        request.volume,
                        request.request_id,
                        &self.epoch,
                    ),
                    _ => true,
                };
                if !completed {
                    return;
                }
                if index + 1 < total
                    && !pause_interruptible(REPEAT_PAUSE_MS, request.request_id, &self.epoch)
                {
                    return;
                }
            }
            if self.epoch.load(Ordering::SeqCst) == request.request_id {
                emit(&self.app, &TtsStatePayload::simple("idle"));
            }
        }

        /// Synthesized-bytes path (WinRT WAV or online MP3), repeated N times.
        fn play_repeats(&mut self, audio: &Arc<Vec<u8>>, request: &SpeakRequest) {
            let total = request.repeat.max(1);
            for index in 0..total {
                if self.epoch.load(Ordering::SeqCst) != request.request_id {
                    return;
                }
                emit(&self.app, &TtsStatePayload::simple("speaking"));
                match self.play_once(audio, request.volume as f32, request.request_id) {
                    Ok(true) => {}
                    Ok(false) => return,
                    Err(error) => {
                        eprintln!("[tts] 音频播放失败：{error}");
                        emit(
                            &self.app,
                            &TtsStatePayload::error(
                                "playback_failed",
                                "音频播放失败，请检查扬声器或耳机是否可用",
                            ),
                        );
                        return;
                    }
                }
                if index + 1 < total
                    && !pause_interruptible(REPEAT_PAUSE_MS, request.request_id, &self.epoch)
                {
                    return;
                }
            }
            if self.epoch.load(Ordering::SeqCst) == request.request_id {
                emit(&self.app, &TtsStatePayload::simple("idle"));
            }
        }

        fn ensure_sink(&mut self) -> Result<&rodio::MixerDeviceSink, String> {
            if self.sink.is_none() {
                let sink = rodio::DeviceSinkBuilder::open_default_sink()
                    .map_err(|error| format!("打开音频输出失败：{error}"))?;
                self.sink = Some(sink);
            }
            self.sink
                .as_ref()
                .ok_or_else(|| "音频输出不可用".to_string())
        }

        /// Play one audio buffer and block until it ends, the request is
        /// cancelled, or a safety timeout expires. Returns `false` when cancelled.
        fn play_once(
            &mut self,
            audio: &Arc<Vec<u8>>,
            volume: f32,
            request_id: u64,
        ) -> Result<bool, String> {
            let mixer = self.ensure_sink()?.mixer().clone();
            let cursor = std::io::Cursor::new(audio.as_ref().clone());
            let source = rodio::Decoder::try_from(cursor)
                .map_err(|error| format!("音频解码失败：{error}"))?;
            let player = Arc::new(rodio::Player::connect_new(&mixer));
            player.set_volume(volume.clamp(0.0, 1.0));
            player.append(source);

            if self.epoch.load(Ordering::SeqCst) != request_id {
                player.stop();
                return Ok(false);
            }
            {
                let mut slot = match self.playing.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                *slot = Some(player.clone());
            }

            let started = Instant::now();
            let mut cancelled = false;
            while !player.empty() {
                if self.epoch.load(Ordering::SeqCst) != request_id {
                    cancelled = true;
                    break;
                }
                if started.elapsed() > Duration::from_millis(MAX_PLAYBACK_MS) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            {
                let mut slot = match self.playing.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if slot
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &player))
                {
                    *slot = None;
                }
            }
            player.stop();
            Ok(!cancelled)
        }

        fn shutdown(&mut self) {
            if let Ok(mut guard) = self.playing.lock() {
                if let Some(player) = guard.take() {
                    player.stop();
                }
            }
            self.active = None;
            self.system = None;
        }
    }

    /// Sleep between repeats while staying interruptible (10 ms granularity).
    fn pause_interruptible(ms: u64, request_id: u64, epoch: &AtomicU64) -> bool {
        let deadline = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < deadline {
            if epoch.load(Ordering::SeqCst) != request_id {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    // Keep the event name referenced so a future publisher stays in sync.
    #[allow(dead_code)]
    const _EVENT_NAME: &str = EVENT_NAME;
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Live engine-resolution check (network not required for the offline part).
    ///
    /// On this machine WinRT only exposes `zh-CN`, so `create_system_engine` must
    /// fall back to a SAPI English voice instead of reporting "engine unavailable".
    /// The online engine construction is offline (voice list is injected).
    #[cfg(windows)]
    #[test]
    #[ignore = "真机测试：需要 COM 与已安装的 Windows 语音"]
    fn live_engine_resolution_uses_sapi_fallback() {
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

        let cache = std::env::temp_dir().join("english-dictation-tts-system-test");
        let system = create_system_engine(None, &cache).expect("system engine");
        assert_eq!(system.status_kind(), "system");
        assert!(!system.is_online());
        assert!(!system.voices().is_empty());
        eprintln!(
            "system engine resolved: {} ({} English voices)",
            system.display_name(),
            system.voices().len()
        );

        let config = TtsConfig {
            engine: TtsEngineKind::Microsoft,
            ..TtsConfig::default()
        };
        let online = create_engine(
            TtsEngineKind::Microsoft,
            &config,
            &cache,
            &edge::builtin_voices(),
        )
        .expect("online engine");
        assert!(matches!(online, SpeechEngine::Online(_)));
        assert_eq!(online.status_kind(), "microsoft");
        assert!(online.is_online());
        assert!(!online.voices().is_empty());
    }
}
