/**
 * Typed IPC facade — the ONLY module allowed to call `invoke`.
 * In browser preview (`pnpm dev`) each call routes to the in-memory mock bridge.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { mockBridge } from "./mock";
import { isTauri } from "./runtime";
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
} from "./types";

function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const ipc = {
  // ----- bootstrap / libraries -----
  getBootstrap(): Promise<Bootstrap> {
    return isTauri ? call<Bootstrap>("get_bootstrap") : mockBridge.getBootstrap();
  },
  listLibraries(): Promise<LibrarySummary[]> {
    return isTauri ? call<LibrarySummary[]>("list_libraries") : mockBridge.listLibraries();
  },
  loadLibrary(name: string): Promise<LibraryDetail> {
    return isTauri
      ? call<LibraryDetail>("load_library", { name })
      : mockBridge.loadLibrary(name);
  },
  createLibrary(name: string, words: Word[], overwrite: boolean): Promise<LibrarySummary> {
    return isTauri
      ? call<LibrarySummary>("create_library", { name, words, overwrite })
      : mockBridge.createLibrary(name, words, overwrite);
  },
  updateLibrary(name: string, words: Word[]): Promise<LibrarySummary> {
    return isTauri
      ? call<LibrarySummary>("update_library", { name, words })
      : mockBridge.updateLibrary(name, words);
  },
  deleteLibrary(name: string): Promise<void> {
    return isTauri
      ? call<void>("delete_library", { name })
      : mockBridge.deleteLibrary(name);
  },
  importLibrary(path: string): Promise<LibrarySummary> {
    return isTauri
      ? call<LibrarySummary>("import_library", { path })
      : mockBridge.importLibrary(path);
  },
  exportLibrary(name: string, path: string): Promise<void> {
    return isTauri
      ? call<void>("export_library", { name, path })
      : mockBridge.exportLibrary(name, path);
  },

  // ----- dictation session -----
  startDictation(libName: string, words: string[] | null): Promise<QuestionView> {
    return isTauri
      ? call<QuestionView>("start_dictation", { libName, words })
      : mockBridge.startDictation(libName, words);
  },
  submitAnswer(text: string): Promise<SubmitResult> {
    return isTauri
      ? call<SubmitResult>("submit_answer", { text })
      : mockBridge.submitAnswer(text);
  },
  advanceQuestion(): Promise<QuestionView | null> {
    return isTauri
      ? call<QuestionView | null>("advance_question")
      : mockBridge.advanceQuestion();
  },
  replayCurrent(): Promise<void> {
    return isTauri ? call<void>("replay_current") : mockBridge.replayCurrent();
  },
  getRoundResult(): Promise<RoundResultView> {
    return isTauri
      ? call<RoundResultView>("get_round_result")
      : mockBridge.getRoundResult();
  },
  endDictation(): Promise<RoundResultView> {
    return isTauri
      ? call<RoundResultView>("end_dictation")
      : mockBridge.endDictation();
  },
  clearDictation(): Promise<void> {
    return isTauri ? call<void>("clear_dictation") : mockBridge.clearDictation();
  },
  getDictationSession(): Promise<SessionView | null> {
    return isTauri
      ? call<SessionView | null>("get_dictation_session")
      : mockBridge.getDictationSession();
  },

  // ----- statistics -----
  getStats(libName: string): Promise<StatsOverview> {
    return isTauri
      ? call<StatsOverview>("get_stats", { libName })
      : mockBridge.getStats(libName);
  },
  resetStats(libName: string): Promise<number> {
    return isTauri
      ? call<number>("reset_stats", { libName })
      : mockBridge.resetStats(libName);
  },

  // ----- settings / tts / system -----
  getSettings(): Promise<Settings> {
    return isTauri ? call<Settings>("get_settings") : mockBridge.getSettings();
  },
  saveSettings(settings: Settings): Promise<Settings> {
    return isTauri
      ? call<Settings>("save_settings", { settings })
      : mockBridge.saveSettings(settings);
  },
  speakWord(word: string, repeat?: number): Promise<void> {
    return isTauri
      ? call<void>("speak_word", { word, repeat })
      : mockBridge.speakWord(word, repeat);
  },
  stopSpeaking(): Promise<void> {
    return isTauri ? call<void>("stop_speaking") : mockBridge.stopSpeaking();
  },
  getTtsStatus(): Promise<TtsStatus> {
    return isTauri ? call<TtsStatus>("get_tts_status") : mockBridge.getTtsStatus();
  },
  openDataDir(): Promise<void> {
    return isTauri ? call<void>("open_data_dir") : mockBridge.openDataDir();
  },
  importLegacyData(dir: string): Promise<LegacyImportReport> {
    return isTauri
      ? call<LegacyImportReport>("import_legacy_data", { dir })
      : mockBridge.importLegacyData(dir);
  },
  windowReady(): Promise<void> {
    return isTauri ? call<void>("window_ready") : Promise.resolve();
  },
  setWindowMaterial(acrylic: boolean): Promise<boolean> {
    return isTauri
      ? call<boolean>("set_window_material", { acrylic })
      : mockBridge.setWindowMaterial(acrylic);
  },

  /** Subscribe to speech engine state changes (`tts-state` event). */
  async onTtsState(handler: (payload: TtsStatePayload) => void): Promise<UnlistenFn> {
    if (!isTauri) return mockBridge.onTtsState(handler);
    return listen<TtsStatePayload>("tts-state", (event) => handler(event.payload));
  },
};
