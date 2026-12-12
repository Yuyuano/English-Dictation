/**
 * Browser-preview scenarios (`?view=…&demo=…&theme=…`), development only.
 *
 * `pnpm dev` has no backend, so this module drives the in-memory mock bridge to
 * reach states that normally require interaction (an in-flight quiz, a finished
 * round, an explicit theme for visual QA). It is a no-op inside Tauri and must
 * never influence real scoring.
 */
import { ipc } from "./ipc";
import type { ThemeMode, View } from "./types";
import { isTauri } from "./runtime";
import { useAppStore } from "../store/app";

const VIEWS: View[] = ["library", "dictation", "stats", "settings"];
const THEMES: ThemeMode[] = ["light", "dark", "system"];

function parseView(value: string | null): View | null {
  if (!value) return null;
  return VIEWS.includes(value as View) ? (value as View) : null;
}

function parseTheme(value: string | null): ThemeMode | null {
  if (!value) return null;
  return THEMES.includes(value as ThemeMode) ? (value as ThemeMode) : null;
}

export interface PreviewScenario {
  view: View | null;
  demo: string | null;
  theme: ThemeMode | null;
}

export function readPreviewScenario(): PreviewScenario {
  if (typeof window === "undefined") return { view: null, demo: null, theme: null };
  const params = new URLSearchParams(window.location.search);
  return {
    view: parseView(params.get("view")),
    demo: params.get("demo"),
    theme: parseTheme(params.get("theme")),
  };
}

/** Seed mock state so screenshots can show the quiz/result/stats screens. */
export async function applyPreviewScenario(scenario: PreviewScenario): Promise<void> {
  if (isTauri) return;

  // Visual QA for the dark theme without a real backend (`?theme=dark`).
  if (scenario.theme) {
    const current = useAppStore.getState().settings;
    if (current && current.theme !== scenario.theme) {
      await useAppStore.getState().persistSettings({ ...current, theme: scenario.theme });
    }
  }

  if (!scenario.demo) return;
  const libraries = await ipc.listLibraries();
  const first = libraries[0];
  if (!first) return;

  if (scenario.demo === "quiz" || scenario.demo === "result") {
    const detail = await ipc.loadLibrary(first.name).catch(() => null);
    const byMeaning = new Map<string, string>();
    detail?.words.forEach((word) => {
      if (word.meaning) byMeaning.set(word.meaning, word.word);
    });

    const question = await ipc.startDictation(first.name, null);
    if (scenario.demo === "result") {
      // Answer every question, mixing correct and wrong answers, then finish so
      // the result screen can be inspected (and screenshotted).
      let index = 0;
      let current: typeof question | null = question;
      while (current) {
        const shouldFail = index % 3 === 1;
        const correct = byMeaning.get(current.meaning) ?? current.meaning;
        await ipc.submitAnswer(shouldFail ? "zzz" : correct);
        const next = await ipc.advanceQuestion();
        current = next;
        index += 1;
        if (index > 40) break;
      }
    }
  }
}