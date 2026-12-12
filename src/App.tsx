import { useEffect } from "react";
import type { ReactElement } from "react";

import { Logo } from "./components/Logo";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { ToastHost } from "./components/ToastHost";
import { ipc } from "./lib/ipc";
import { applyPreviewScenario, readPreviewScenario } from "./lib/preview";
import { applyAppearance, watchSystemTheme } from "./lib/theme";
import { initWindowFocusState, windowControls } from "./lib/window";
import DictationPage from "./pages/DictationPage";
import LibraryPage from "./pages/LibraryPage";
import SettingsPage from "./pages/SettingsPage";
import StatsPage from "./pages/StatsPage";
import { useAppStore } from "./store/app";
import type { View } from "./lib/types";

const VIEW_ORDER: View[] = ["library", "dictation", "stats", "settings"];

const PAGES: Record<View, () => ReactElement> = {
  library: LibraryPage,
  dictation: DictationPage,
  stats: StatsPage,
  settings: SettingsPage,
};

function Splash() {
  const initError = useAppStore((state) => state.initError);
  return (
    <div className="app-window">
      <div className="splash">
        <Logo size={52} />
        <div className="splash__title">English Dictation</div>
        <div className="splash__desc">
          {initError ?? "正在载入词库与语音引擎…"}
        </div>
        {initError ? (
          <button
            type="button"
            className="btn btn--secondary"
            onClick={() => window.location.reload()}
          >
            重试
          </button>
        ) : null}
      </div>
    </div>
  );
}

export default function App() {
  const ready = useAppStore((state) => state.ready);
  const view = useAppStore((state) => state.view);
  const settings = useAppStore((state) => state.settings);
  const material = useAppStore((state) => state.material);

  useEffect(() => {
    let disposed = false;
    const cleanups: Array<() => void> = [];
    void (async () => {
      const focusCleanup = await initWindowFocusState();
      cleanups.push(focusCleanup);
      const unlisten = await ipc.onTtsState((payload) =>
        useAppStore.getState().setTtsState(payload),
      );
      cleanups.push(unlisten);
      await useAppStore.getState().init();
      if (disposed) return;
      const scenario = readPreviewScenario();
      await applyPreviewScenario(scenario);
      if (disposed) return;
      if (scenario.view) useAppStore.getState().setView(scenario.view);
      await windowControls.show();
      if (disposed) return;
      await ipc.windowReady();
    })();
    return () => {
      disposed = true;
      cleanups.forEach((cleanup) => cleanup());
    };
  }, []);

  // Appearance sync: theme tokens, reduced motion, acrylic fallback + DWM theme.
  useEffect(() => {
    if (!settings || !material) return;
    applyAppearance(settings, material.supported);
  }, [settings, material]);

  // System theme changes (only when the user chose "follow system").
  useEffect(() => {
    if (!settings || settings.theme !== "system") return;
    return watchSystemTheme(() => {
      const state = useAppStore.getState();
      if (state.settings && state.material) {
        applyAppearance(state.settings, state.material.supported);
      }
    });
  }, [settings]);

  // Ctrl+1..4 navigation (design spec §7.2 keyboard contract).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.metaKey) return;
      const index = Number.parseInt(event.key, 10);
      if (index >= 1 && index <= VIEW_ORDER.length) {
        event.preventDefault();
        const target = VIEW_ORDER[index - 1];
        if (target) useAppStore.getState().setView(target);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  if (!ready) return <Splash />;

  const Page = PAGES[view];
  return (
    <div className="app-window">
      <TitleBar />
      <div className="app-body">
        <Sidebar />
        <main className="main">
          <Page key={view} />
        </main>
      </div>
      <ToastHost />
    </div>
  );
}
