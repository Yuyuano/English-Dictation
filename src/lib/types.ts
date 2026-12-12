/**
 * IPC DTO types — the single source of truth mirrored from `src-tauri/src/models.rs`.
 * Keep names exactly in sync with the Rust `#[serde(rename_all = "camelCase")]` DTOs.
 */

export type ThemeMode = "dark" | "light" | "system";
export type TtsEngineKind = "microsoft" | "google" | "custom" | "system";
export type View = "library" | "dictation" | "stats" | "settings";

export interface Word {
  word: string;
  meaning: string;
}

export interface LibrarySummary {
  name: string;
  wordCount: number;
  updatedAtMs: number | null;
}

export interface LibraryDetail {
  name: string;
  words: Word[];
}

export interface Settings {
  /** Speech rate in words per minute (60..260). */
  ttsRate: number;
  /** 0.0..1.0 */
  ttsVolume: number;
  /** 1..5 */
  ttsRepeat: number;
  /**
   * Active speech engine. `microsoft` (Edge online) is the default; any online
   * engine failure falls back to `system` (Windows offline voices).
   * Mirrors `tts_engine` in settings.json (docs/tts-online-design.md §2).
   */
  ttsEngine: TtsEngineKind;
  /** System (offline) voice id; null = engine default English voice. */
  ttsVoice: string | null;
  /** Online voice id; null = engine default English voice. */
  ttsOnlineVoice: string | null;
  /** Custom online endpoint template (must contain `{text}`); only for `custom`. */
  ttsCustomUrl: string | null;
  autoNextDelayMs: number;
  showMeaning: boolean;
  theme: ThemeMode;
  acrylic: boolean;
  reduceMotion: boolean;
}

export interface VoiceInfo {
  id: string;
  name: string;
  language: string;
}

export interface TtsStatus {
  available: boolean;
  /** Human-readable current engine, e.g. "微软在线语音（Edge）". */
  engine: string;
  /** Machine id of the active engine: microsoft | google | custom | system | none. */
  kind: string;
  /** True when the preferred online engine failed and we fell back to offline. */
  fallback: boolean;
  /** True when the active engine needs the network. */
  online: boolean;
  /** Voices offered by the active engine (empty for custom endpoints). */
  voices: VoiceInfo[];
  message: string | null;
}

export interface MaterialInfo {
  acrylic: boolean;
  supported: boolean;
  reason: string | null;
}

export interface Bootstrap {
  version: string;
  dataDir: string;
  libraries: LibrarySummary[];
  settings: Settings;
  tts: TtsStatus;
  material: MaterialInfo;
  warnings: string[];
}

export interface QuestionView {
  index: number;
  total: number;
  meaning: string;
  hasMeaning: boolean;
  historyCorrect: number;
  historyTotal: number;
}

export interface SubmitResult {
  correct: boolean;
  scored: boolean;
  expected: string;
  meaning: string;
  historyCorrect: number;
  historyTotal: number;
  answered: number;
  total: number;
}

export interface RoundResultView {
  score: number;
  answered: number;
  total: number;
  accuracy: number;
  finishedAll: boolean;
  wrongWords: Word[];
  roundWords: Word[];
  durationMs: number;
}

export interface SessionView {
  libName: string;
  question: QuestionView;
  answered: number;
  total: number;
}

export interface WordStat {
  word: string;
  meaning: string;
  correct: number;
  total: number;
  rate: number;
  lastPracticedAt: number | null;
}

export interface DailyStat {
  date: string;
  total: number;
  correct: number;
}

export interface StatsOverview {
  libName: string;
  totalAttempts: number;
  correctAttempts: number;
  accuracy: number;
  practicedWords: number;
  libraryWords: number;
  todayTotal: number;
  todayCorrect: number;
  last7: DailyStat[];
  words: WordStat[];
}

export interface LegacyImportReport {
  librariesImported: string[];
  librariesSkipped: string[];
  statsRowsMerged: number;
  statsMessage: string | null;
}

export type TtsState = "starting" | "ready" | "speaking" | "idle" | "error";

export interface TtsStatePayload {
  state: TtsState;
  code: string | null;
  message: string | null;
}

/** Structured backend error (`AppError` serialization). */
export interface BackendError {
  code: string;
  message: string;
}

export function isBackendError(value: unknown): value is BackendError {
  return (
    typeof value === "object" &&
    value !== null &&
    "code" in value &&
    "message" in value &&
    typeof (value as { message: unknown }).message === "string"
  );
}
