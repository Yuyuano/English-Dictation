/**
 * Browser-preview mock bridge (`pnpm dev` without Tauri).
 *
 * This is a development-only harness used to iterate on layout/visuals and to
 * take screenshots; the real app always talks to the Rust backend. It is a
 * deliberately simplified in-memory emulation — never a source of scoring truth.
 */
import type {
  Bootstrap,
  LibraryDetail,
  LibrarySummary,
  LegacyImportReport,
  QuestionView,
  RoundResultView,
  SessionView,
  Settings,
  StatsOverview,
  SubmitResult,
  TtsStatePayload,
  TtsStatus,
  Word,
  WordStat,
} from "./types";

const DEFAULT_SETTINGS: Settings = {
  ttsRate: 130,
  ttsVolume: 0.9,
  ttsRepeat: 2,
  ttsEngine: "microsoft",
  ttsVoice: null,
  ttsOnlineVoice: "en-US-AriaNeural",
  ttsCustomUrl: null,
  autoNextDelayMs: 2000,
  showMeaning: true,
  theme: "light",
  acrylic: true,
  reduceMotion: false,
};

/** Example Edge neural voices (mirrors the backend's English voice list). */
const ONLINE_VOICES = [
  { id: "en-US-AriaNeural", name: "Aria · 美式女声（Neural）", language: "en-US" },
  { id: "en-US-GuyNeural", name: "Guy · 美式男声（Neural）", language: "en-US" },
  { id: "en-GB-SoniaNeural", name: "Sonia · 英式女声（Neural）", language: "en-GB" },
];

const SYSTEM_VOICES = [
  { id: "Microsoft David Desktop", name: "Microsoft David - English (United States)", language: "en-US" },
  { id: "Microsoft Zira Desktop", name: "Microsoft Zira - English (United States)", language: "en-US" },
  { id: "Microsoft Mark Desktop", name: "Microsoft Mark - English (United States)", language: "en-US" },
];

const ENGINE_LABELS: Record<Settings["ttsEngine"], string> = {
  microsoft: "微软在线语音（Edge）",
  google: "谷歌在线语音",
  custom: "自定义在线语音",
  system: "Windows 离线语音",
};

/** Mirror the backend's `TtsStatus` projection for the current settings. */
function buildTtsStatus(): TtsStatus {
  const kind = settings.ttsEngine;
  const online = kind !== "system";
  return {
    available: true,
    engine: ENGINE_LABELS[kind] ?? ENGINE_LABELS.microsoft,
    kind,
    fallback: false,
    online,
    voices: online ? ONLINE_VOICES : SYSTEM_VOICES,
    message: null,
  };
}

type MockLibrary = { name: string; words: Word[]; updatedAtMs: number };

const demoLibraries: MockLibrary[] = [
  {
    name: "四级核心词",
    updatedAtMs: Date.now(),
    words: [
      { word: "abandon", meaning: "放弃；抛弃" },
      { word: "ability", meaning: "能力；才能" },
      { word: "absorb", meaning: "吸收；专注" },
      { word: "academic", meaning: "学术的；学院的" },
      { word: "access", meaning: "访问；使用权" },
      { word: "accompany", meaning: "陪伴；伴随" },
      { word: "accurate", meaning: "准确的" },
      { word: "achieve", meaning: "实现；达到" },
      { word: "acquire", meaning: "获得；习得" },
      { word: "adapt", meaning: "适应；改编" },
      { word: "adequate", meaning: "充足的" },
      { word: "adjust", meaning: "调整" },
      { word: "advocate", meaning: "提倡；拥护者" },
      { word: "alternative", meaning: "替代的；选择" },
      { word: "ambitious", meaning: "有雄心的" },
      { word: "analyze", meaning: "分析" },
      { word: "ancient", meaning: "古老的" },
      { word: "annual", meaning: "每年的" },
      { word: "apparent", meaning: "明显的" },
      { word: "appeal", meaning: "呼吁；吸引力" },
      { word: "appreciate", meaning: "欣赏；感激" },
      { word: "approach", meaning: "方法；接近" },
      { word: "appropriate", meaning: "恰当的" },
      { word: "approve", meaning: "批准；赞成" },
    ],
  },
  {
    name: "雅思高频词",
    updatedAtMs: Date.now() - 86_400_000,
    words: [
      { word: "deteriorate", meaning: "恶化" },
      { word: "sustainable", meaning: "可持续的" },
      { word: "inevitable", meaning: "不可避免的" },
      { word: "compensate", meaning: "补偿" },
      { word: "phenomenon", meaning: "现象" },
      { word: "subsidy", meaning: "补贴" },
      { word: "infrastructure", meaning: "基础设施" },
      { word: "surveillance", meaning: "监控" },
      { word: "skeptical", meaning: "怀疑的" },
      { word: "legitimate", meaning: "合法的" },
      { word: "diversify", meaning: "多样化" },
      { word: "redundant", meaning: "多余的；冗余的" },
      { word: "consensus", meaning: "共识" },
      { word: "allocate", meaning: "分配" },
      { word: "ambiguous", meaning: "模糊的" },
      { word: "thrive", meaning: "兴旺；茁壮成长" },
    ],
  },
  {
    name: "日常短语",
    updatedAtMs: Date.now() - 2 * 86_400_000,
    words: [
      { word: "look forward to", meaning: "期待；盼望" },
      { word: "come up with", meaning: "想出；提出" },
      { word: "run out of", meaning: "用完；耗尽" },
      { word: "keep track of", meaning: "记录；追踪" },
      { word: "on behalf of", meaning: "代表" },
      { word: "in terms of", meaning: "就……而言" },
      { word: "make sense", meaning: "讲得通；有道理" },
      { word: "take into account", meaning: "考虑到" },
      { word: "as a result of", meaning: "由于" },
      { word: "get rid of", meaning: "摆脱；去掉" },
    ],
  },
];

const settings: Settings = { ...DEFAULT_SETTINGS };
let materialAcrylic = true;

interface MockStats {
  correct: number;
  total: number;
  lastAt: number | null;
}
const statsStore = new Map<string, MockStats>();
const attemptLog: Array<{ lib: string; correct: boolean; at: number }> = [];

function statsKey(lib: string, word: string): string {
  return `${lib}\u0000${word.toLowerCase()}`;
}

/** Deterministic pseudo-random in [0,1) so demo data is stable across reloads. */
function pseudo(seed: number): number {
  const x = Math.sin(seed * 12.9898) * 43758.5453;
  return x - Math.floor(x);
}

function seedStats(): void {
  const now = Date.now();
  demoLibraries.forEach((lib, libIndex) => {
    lib.words.slice(0, Math.min(15, lib.words.length)).forEach((word, index) => {
      const total = 2 + Math.floor(pseudo(index + libIndex * 31 + 1) * 6);
      const rate = 0.25 + pseudo(index + libIndex * 17 + 7) * 0.75;
      const correct = Math.round(total * rate);
      statsStore.set(statsKey(lib.name, word.word), {
        correct,
        total,
        lastAt: now - Math.floor(pseudo(index + 13) * 6 * 86_400_000) / 1000,
      });
      for (let i = 0; i < total; i += 1) {
        const dayOffset = Math.floor(pseudo(index * 10 + i + libIndex) * 7);
        attemptLog.push({
          lib: lib.name,
          correct: i < correct,
          at: now - dayOffset * 86_400_000 - Math.floor(pseudo(i + index) * 3_600_000),
        });
      }
    });
  });
}
seedStats();

// ---------- dictation session ----------
interface MockSession {
  libName: string;
  deck: Word[];
  pos: number;
  answered: boolean;
  attempts: Array<{ word: Word; correct: boolean }>;
  startedAt: number;
}
let session: MockSession | null = null;

function normalizeAnswer(text: string): string {
  return text
    .toLowerCase()
    .replace(/[’‘]/g, "'")
    .replace(/[“”]/g, '"')
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^[^a-z0-9\u4e00-\u9fff]+|[^a-z0-9\u4e00-\u9fff]+$/g, "")
    .trim();
}

function currentQuestion(): QuestionView {
  if (!session) throw { code: "session_error", message: "当前没有进行中的听写" };
  const word = session.deck[session.pos];
  if (!word) throw { code: "session_error", message: "本轮听写已结束" };
  const stats = statsStore.get(statsKey(session.libName, word.word));
  return {
    index: session.pos + 1,
    total: session.deck.length,
    meaning: word.meaning,
    hasMeaning: Boolean(word.meaning),
    historyCorrect: stats?.correct ?? 0,
    historyTotal: stats?.total ?? 0,
  };
}

function findLibrary(name: string): MockLibrary | undefined {
  return demoLibraries.find((lib) => lib.name === name);
}

function fail(code: string, message: string): never {
  throw { code, message };
}

// ---------- tts event emitter ----------
const ttsListeners = new Set<(payload: TtsStatePayload) => void>();
let mockSpeakingTimer: number | undefined;

function emitTts(payload: TtsStatePayload): void {
  ttsListeners.forEach((listener) => listener(payload));
}

function mockSpeak(text: string): void {
  if (!text.trim()) return;
  if (mockSpeakingTimer !== undefined) window.clearTimeout(mockSpeakingTimer);
  emitTts({ state: "speaking", code: null, message: null });
  mockSpeakingTimer = window.setTimeout(() => {
    emitTts({ state: "idle", code: null, message: null });
    mockSpeakingTimer = undefined;
  }, 900);
}

function librarySummaries(): LibrarySummary[] {
  return demoLibraries
    .slice()
    .sort((a, b) => a.name.localeCompare(b.name, "zh-Hans-CN"))
    .map((lib) => ({ name: lib.name, wordCount: lib.words.length, updatedAtMs: lib.updatedAtMs }));
}

// ---------- mock bridge ----------
export const mockBridge = {
  async getBootstrap(): Promise<Bootstrap> {
    return {
      version: "3.0.0-mock",
      dataDir: String.raw`%APPDATA%\com.yuyuano.englishdictation`,
      libraries: librarySummaries(),
      settings: { ...settings },
      tts: buildTtsStatus(),
      material: { acrylic: materialAcrylic, supported: true, reason: null },
      warnings: [],
    };
  },

  async listLibraries(): Promise<LibrarySummary[]> {
    return librarySummaries();
  },

  async loadLibrary(name: string): Promise<LibraryDetail> {
    const lib = findLibrary(name) ?? fail("library_error", `词库「${name}」不存在`);
    return { name: lib.name, words: lib.words.map((word) => ({ ...word })) };
  },

  async createLibrary(name: string, words: Word[], overwrite: boolean): Promise<LibrarySummary> {
    const trimmed = name.trim();
    if (!trimmed) fail("library_error", "词库名称不能为空");
    const existing = findLibrary(trimmed);
    if (existing && !overwrite) fail("library_error", `词库「${trimmed}」已存在`);
    if (existing) {
      existing.words = words.map((word) => ({ ...word }));
      existing.updatedAtMs = Date.now();
      return { name: trimmed, wordCount: existing.words.length, updatedAtMs: existing.updatedAtMs };
    }
    const lib: MockLibrary = {
      name: trimmed,
      words: words.map((word) => ({ ...word })),
      updatedAtMs: Date.now(),
    };
    demoLibraries.push(lib);
    return { name: lib.name, wordCount: lib.words.length, updatedAtMs: lib.updatedAtMs };
  },

  async updateLibrary(name: string, words: Word[]): Promise<LibrarySummary> {
    return mockBridge.createLibrary(name, words, true);
  },

  async deleteLibrary(name: string): Promise<void> {
    const index = demoLibraries.findIndex((lib) => lib.name === name);
    if (index < 0) fail("library_error", `词库「${name}」不存在`);
    demoLibraries.splice(index, 1);
    for (const key of [...statsStore.keys()]) {
      if (key.startsWith(`${name}\u0000`)) statsStore.delete(key);
    }
  },

  async importLibrary(path: string): Promise<LibrarySummary> {
    const stem = path.split(/[\\/]/).pop()?.replace(/\.json$/i, "") ?? "导入词库";
    const baseName = stem.trim() || "导入词库";
    let candidate = baseName;
    let counter = 1;
    while (findLibrary(candidate)) {
      candidate = `${baseName}_${counter}`;
      counter += 1;
    }
    return mockBridge.createLibrary(candidate, [
      { word: "example", meaning: "例子（演示导入）" },
      { word: "practice", meaning: "练习" },
    ], false);
  },

  async exportLibrary(name: string, path: string): Promise<void> {
    const lib = findLibrary(name) ?? fail("library_error", `词库「${name}」不存在`);
    if (!path.trim()) fail("library_error", "导出路径不能为空");
    void lib;
  },

  async startDictation(libName: string, words: string[] | null): Promise<QuestionView> {
    const lib = findLibrary(libName) ?? fail("library_error", `词库「${libName}」不存在`);
    let deck: Word[];
    if (words) {
      const wanted = new Set(words.map((word) => word.trim().toLowerCase()));
      deck = lib.words.filter((word) => wanted.has(word.word.toLowerCase()));
      if (deck.length === 0) fail("invalid_input", "所选单词在该词库中不存在");
    } else {
      deck = lib.words.slice();
    }
    if (deck.length === 0) fail("invalid_input", "词库中没有任何单词");
    deck.sort(() => Math.random() - 0.5);
    session = {
      libName,
      deck,
      pos: 0,
      answered: false,
      attempts: [],
      startedAt: Date.now(),
    };
    mockSpeak(deck[0]?.word ?? "");
    return currentQuestion();
  },

  async submitAnswer(text: string): Promise<SubmitResult> {
    if (!session) fail("session_error", "当前没有进行中的听写，请先从词库开始一轮");
    const word = session.deck[session.pos];
    if (!word) fail("session_error", "本轮听写已结束");
    if (!text.trim()) fail("invalid_input", "请先输入拼写");
    const correct = normalizeAnswer(text) === normalizeAnswer(word.word);
    const scored = !session.answered;
    if (scored) {
      session.answered = true;
      session.attempts.push({ word, correct });
      const key = statsKey(session.libName, word.word);
      const stats = statsStore.get(key) ?? { correct: 0, total: 0, lastAt: null };
      statsStore.set(key, {
        correct: stats.correct + (correct ? 1 : 0),
        total: stats.total + 1,
        lastAt: Date.now() / 1000,
      });
      attemptLog.push({ lib: session.libName, correct, at: Date.now() });
    }
    const stats = statsStore.get(statsKey(session.libName, word.word));
    return {
      correct,
      scored,
      expected: word.word,
      meaning: word.meaning,
      historyCorrect: stats?.correct ?? 0,
      historyTotal: stats?.total ?? 0,
      answered: session.attempts.length,
      total: session.deck.length,
    };
  },

  async advanceQuestion(): Promise<QuestionView | null> {
    if (!session) fail("session_error", "当前没有进行中的听写");
    if (!session.answered) {
      session.answered = true;
      const word = session.deck[session.pos];
      if (word) session.attempts.push({ word, correct: false });
    }
    session.pos += 1;
    if (session.pos >= session.deck.length) return null;
    session.answered = false;
    mockSpeak(session.deck[session.pos]?.word ?? "");
    return currentQuestion();
  },

  async replayCurrent(): Promise<void> {
    if (!session) return;
    const word = session.deck[session.pos];
    if (word) mockSpeak(word.word);
  },

  async getRoundResult(): Promise<RoundResultView> {
    if (!session) fail("session_error", "当前没有进行中的听写");
    const attempts = session.attempts;
    const score = attempts.filter((attempt) => attempt.correct).length;
    const seen = new Set<string>();
    const wrongWords: Word[] = [];
    for (const attempt of attempts) {
      const key = attempt.word.word.toLowerCase();
      if (!attempt.correct && !seen.has(key)) {
        seen.add(key);
        wrongWords.push({ ...attempt.word });
      }
    }
    return {
      score,
      answered: attempts.length,
      total: session.deck.length,
      accuracy: attempts.length ? score / attempts.length : 0,
      finishedAll: session.pos >= session.deck.length,
      wrongWords,
      roundWords: session.deck.map((word) => ({ ...word })),
      durationMs: Date.now() - session.startedAt,
    };
  },

  async endDictation(): Promise<RoundResultView> {
    return mockBridge.getRoundResult();
  },

  async clearDictation(): Promise<void> {
    session = null;
  },

  async getDictationSession(): Promise<SessionView | null> {
    if (!session || session.pos >= session.deck.length) return null;
    return {
      libName: session.libName,
      question: currentQuestion(),
      answered: session.attempts.length,
      total: session.deck.length,
    };
  },

  async getStats(libName: string): Promise<StatsOverview> {
    const lib = findLibrary(libName);
    const meanings = new Map<string, string>(lib?.words.map((word) => [word.word, word.meaning]) ?? []);
    const words: WordStat[] = [...statsStore.entries()]
      .filter(([key]) => key.startsWith(`${libName}\u0000`))
      .map(([key, stats]) => {
        const word = key.split("\u0000")[1] ?? "";
        return {
          word,
          meaning: meanings.get(word) ?? "",
          correct: stats.correct,
          total: stats.total,
          rate: stats.total ? stats.correct / stats.total : 0,
          lastPracticedAt: stats.lastAt,
        };
      })
      .sort((a, b) => a.rate - b.rate || b.total - a.total);
    const totalAttempts = words.reduce((sum, word) => sum + word.total, 0);
    const correctAttempts = words.reduce((sum, word) => sum + word.correct, 0);
    const now = new Date();
    const last7 = Array.from({ length: 7 }, (_, index) => {
      const day = new Date(now.getTime() - (6 - index) * 86_400_000);
      const date = day.toISOString().slice(0, 10);
      const entries = attemptLog.filter(
        (entry) => entry.lib === libName && new Date(entry.at).toISOString().slice(0, 10) === date,
      );
      return {
        date,
        total: entries.length,
        correct: entries.filter((entry) => entry.correct).length,
      };
    });
    const today = last7[last7.length - 1] ?? { total: 0, correct: 0 };
    return {
      libName,
      totalAttempts,
      correctAttempts,
      accuracy: totalAttempts ? correctAttempts / totalAttempts : 0,
      practicedWords: words.length,
      libraryWords: lib?.words.length ?? 0,
      todayTotal: today.total,
      todayCorrect: today.correct,
      last7,
      words,
    };
  },

  async resetStats(libName: string): Promise<number> {
    let removed = 0;
    for (const key of [...statsStore.keys()]) {
      if (key.startsWith(`${libName}\u0000`)) {
        statsStore.delete(key);
        removed += 1;
      }
    }
    for (let index = attemptLog.length - 1; index >= 0; index -= 1) {
      if (attemptLog[index]?.lib === libName) attemptLog.splice(index, 1);
    }
    return removed;
  },

  async getSettings(): Promise<Settings> {
    return { ...settings };
  },

  async saveSettings(next: Settings): Promise<Settings> {
    const customUrl = next.ttsCustomUrl?.trim() || null;
    // Mirror the backend: `custom` is rejected until a `{text}` template exists.
    if (next.ttsEngine === "custom" && !customUrl) {
      fail("invalid_input", "请填写自定义在线语音 URL（必须包含 {text} 占位符）");
    }
    if (customUrl) {
      if (customUrl.length > 1024) {
        fail("invalid_input", "自定义语音地址不能超过 1024 个字符");
      }
      if (!/^https?:\/\//i.test(customUrl)) {
        fail("invalid_input", "自定义语音地址必须以 http:// 或 https:// 开头");
      }
      if (!customUrl.includes("{text}")) {
        fail("invalid_input", "自定义语音地址必须包含 {text} 占位符");
      }
      if (/\s/.test(customUrl)) {
        fail("invalid_input", "自定义语音地址不能包含空格或换行");
      }
    }
    const previousEngine = settings.ttsEngine;
    const clamped: Settings = {
      ...next,
      ttsRate: Math.min(260, Math.max(60, Math.round(next.ttsRate))),
      ttsVolume: Math.min(1, Math.max(0, next.ttsVolume)),
      ttsRepeat: Math.min(5, Math.max(1, Math.round(next.ttsRepeat))),
      ttsEngine: next.ttsEngine ?? "microsoft",
      ttsVoice: next.ttsVoice?.trim() || null,
      ttsOnlineVoice: next.ttsOnlineVoice?.trim() || null,
      ttsCustomUrl: customUrl,
      autoNextDelayMs: Math.min(10_000, Math.max(500, Math.round(next.autoNextDelayMs))),
    };
    Object.assign(settings, clamped);
    // Rebuilding the speech engine mirrors the backend `tts.reconfigure` path,
    // so the preview exercises the same ready → status-refresh flow.
    if (clamped.ttsEngine !== previousEngine) {
      emitTts({ state: "starting", code: null, message: null });
      window.setTimeout(() => {
        emitTts({ state: "ready", code: null, message: null });
      }, 180);
    }
    return { ...settings };
  },

  async speakWord(word: string, repeat?: number): Promise<void> {
    void repeat;
    mockSpeak(word);
  },

  async stopSpeaking(): Promise<void> {
    if (mockSpeakingTimer !== undefined) window.clearTimeout(mockSpeakingTimer);
    mockSpeakingTimer = undefined;
    emitTts({ state: "idle", code: null, message: null });
  },

  async getTtsStatus(): Promise<TtsStatus> {
    return buildTtsStatus();
  },

  async openDataDir(): Promise<void> {},

  async importLegacyData(dir: string): Promise<LegacyImportReport> {
    void dir;
    return {
      librariesImported: ["旧版词库（演示）"],
      librariesSkipped: [],
      statsRowsMerged: 42,
      statsMessage: null,
    };
  },

  async setWindowMaterial(acrylic: boolean): Promise<boolean> {
    materialAcrylic = acrylic;
    settings.acrylic = acrylic;
    return acrylic;
  },

  async onTtsState(handler: (payload: TtsStatePayload) => void): Promise<() => void> {
    ttsListeners.add(handler);
    return () => ttsListeners.delete(handler);
  },
};
