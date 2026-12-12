/**
 * Global application store (Zustand).
 * Cross-page domain state lives here; the Rust backend remains the source of truth.
 */
import { create } from "zustand";

import { describeError } from "../lib/errors";
import { ipc } from "../lib/ipc";
import type {
  Bootstrap,
  LibrarySummary,
  MaterialInfo,
  Settings,
  TtsState,
  TtsStatePayload,
  TtsStatus,
  View,
} from "../lib/types";

let toastSeq = 0;

export interface ToastItem {
  id: number;
  kind: "success" | "info" | "warning" | "error";
  message: string;
}

interface AppStore {
  ready: boolean;
  initError: string | null;
  bootstrap: Bootstrap | null;
  libraries: LibrarySummary[];
  settings: Settings | null;
  tts: TtsStatus | null;
  ttsState: TtsState;
  material: MaterialInfo | null;
  version: string;
  dataDir: string;
  warnings: string[];
  view: View;
  /** Currently selected vocabulary library (shared by library/stats pages). */
  activeLibrary: string | null;
  toasts: ToastItem[];
  init: () => Promise<void>;
  setView: (view: View) => void;
  setActiveLibrary: (name: string | null) => void;
  setLibraries: (libraries: LibrarySummary[]) => void;
  refreshLibraries: () => Promise<LibrarySummary[]>;
  persistSettings: (next: Settings) => Promise<Settings | null>;
  setTtsState: (payload: TtsStatePayload) => void;
  setTts: (tts: TtsStatus) => void;
  notify: (kind: ToastItem["kind"], message: string) => void;
  dismissToast: (id: number) => void;
}

function initialTtsState(bootstrap: Bootstrap): TtsState {
  if (bootstrap.tts.available) return "ready";
  return bootstrap.tts.message ? "error" : "starting";
}

/** Cheap structural comparison so a `tts-state` refresh never loops on renders. */
function sameTtsStatus(a: TtsStatus, b: TtsStatus): boolean {
  return (
    a.available === b.available &&
    a.engine === b.engine &&
    a.kind === b.kind &&
    a.fallback === b.fallback &&
    a.online === b.online &&
    a.message === b.message &&
    a.voices.length === b.voices.length
  );
}

export const useAppStore = create<AppStore>((set, get) => ({
  ready: false,
  initError: null,
  bootstrap: null,
  libraries: [],
  settings: null,
  tts: null,
  ttsState: "starting",
  material: null,
  version: "",
  dataDir: "",
  warnings: [],
  view: "library",
  activeLibrary: null,
  toasts: [],

  async init() {
    try {
      const bootstrap = await ipc.getBootstrap();
      set({
        ready: true,
        bootstrap,
        libraries: bootstrap.libraries,
        activeLibrary: bootstrap.libraries[0]?.name ?? null,
        settings: bootstrap.settings,
        tts: bootstrap.tts,
        ttsState: initialTtsState(bootstrap),
        material: bootstrap.material,
        version: bootstrap.version,
        dataDir: bootstrap.dataDir,
        warnings: bootstrap.warnings,
      });
      bootstrap.warnings.forEach((warning) => get().notify("warning", warning));
    } catch (error) {
      const message = describeError(error);
      set({ initError: message });
      get().notify("error", message);
    }
  },

  setView(view) {
    set({ view });
  },

  setActiveLibrary(name) {
    set({ activeLibrary: name });
  },

  setLibraries(libraries) {
    set({ libraries });
  },

  async refreshLibraries() {
    try {
      const libraries = await ipc.listLibraries();
      const current = get().activeLibrary;
      const nextActive =
        current && libraries.some((library) => library.name === current)
          ? current
          : libraries[0]?.name ?? null;
      set({ libraries, activeLibrary: nextActive });
      return libraries;
    } catch (error) {
      get().notify("error", describeError(error));
      return [];
    }
  },

  async persistSettings(next) {
    try {
      const sanitized = await ipc.saveSettings(next);
      set({ settings: sanitized });
      return sanitized;
    } catch (error) {
      get().notify("error", describeError(error));
      return null;
    }
  },

  setTtsState(payload) {
    set({ ttsState: payload.state });
    if (payload.state !== "ready" && payload.state !== "error") return;
    // Engine switches / fallbacks emit a fresh `ready` (or `error`) event; pull
    // the authoritative detail from the backend instead of guessing it locally.
    // Only commit when something actually changed → no event/render loop.
    void (async () => {
      try {
        const next = await ipc.getTtsStatus();
        const current = get().tts;
        if (current && sameTtsStatus(current, next)) return;
        set({ tts: next });
      } catch {
        // Status refresh is best-effort; the event payload already updated the UI.
      }
    })();
  },

  setTts(tts) {
    set({ tts, ttsState: tts.available ? "ready" : tts.message ? "error" : "starting" });
  },

  notify(kind, message) {
    const id = ++toastSeq;
    const toast: ToastItem = { id, kind, message };
    set((state) => ({ toasts: [...state.toasts.slice(-2), toast] }));
    window.setTimeout(() => get().dismissToast(id), kind === "error" ? 6000 : 4200);
  },

  dismissToast(id) {
    set((state) => ({ toasts: state.toasts.filter((toast) => toast.id !== id) }));
  },
}));

/** Convenience helpers for components. */
export const notify = (kind: ToastItem["kind"], message: string) =>
  useAppStore.getState().notify(kind, message);
