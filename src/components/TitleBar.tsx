/** Custom Windows 11 style titlebar (drag region + caption buttons). */
import { useEffect, useState } from "react";

import { windowControls } from "../lib/window";
import { useAppStore } from "../store/app";
import { Icon } from "./Icon";
import { Logo } from "./Logo";

/** Compact engine state shown next to the brand (mirrors the sidebar status). */
function speechBadge(state: string, available: boolean): { tone: string; label: string } {
  if (!available) return { tone: "danger", label: "语音不可用" };
  switch (state) {
    case "speaking":
      return { tone: "accent", label: "朗读中" };
    case "ready":
      return { tone: "success", label: "语音就绪" };
    case "error":
      return { tone: "danger", label: "语音不可用" };
    case "starting":
      return { tone: "muted", label: "语音准备中" };
    default:
      return { tone: "muted", label: "语音空闲" };
  }
}

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  const ttsState = useAppStore((state) => state.ttsState);
  const tts = useAppStore((state) => state.tts);
  const setView = useAppStore((state) => state.setView);

  useEffect(() => {
    let disposed = false;
    let cleanup: (() => void) | undefined;
    void (async () => {
      const off = await windowControls.onResized((next) => {
        if (!disposed) setMaximized(next);
      });
      const initial = await windowControls.isMaximized();
      if (!disposed) {
        setMaximized(initial);
        cleanup = off;
      } else {
        off();
      }
    })();
    return () => {
      disposed = true;
      cleanup?.();
    };
  }, []);

  const toggleMaximize = async () => {
    const next = await windowControls.toggleMaximize();
    setMaximized(next);
  };

  const speech = speechBadge(ttsState, tts?.available ?? true);

  return (
    <header className="titlebar" data-testid="titlebar">
      <div
        className="titlebar__brand"
        data-tauri-drag-region
        onDoubleClick={() => void toggleMaximize()}
      >
        <span className="titlebar__mark" data-tauri-drag-region>
          <Logo size={18} />
        </span>
        <span className="titlebar__name" data-tauri-drag-region>
          English Dictation
        </span>
        <span className="titlebar__meta" data-tauri-drag-region title={speech.label}>
          <span
            className="titlebar__status-dot"
            data-tone={speech.tone}
            role="img"
            aria-label={speech.label}
          />
          <span aria-hidden="true">{speech.label}</span>
        </span>
      </div>
      <div />
      <div className="titlebar__actions">
        <button
          type="button"
          className="btn btn--icon"
          aria-label="打开设置"
          title="设置 (Ctrl+4)"
          onClick={() => setView("settings")}
        >
          <Icon name="settings" />
        </button>
      </div>
      <div className="caption-group">
        <button
          type="button"
          className="caption-btn"
          aria-label="最小化"
          title="最小化"
          onClick={() => void windowControls.minimize()}
        >
          <Icon name="minimize" />
        </button>
        <button
          type="button"
          className="caption-btn"
          aria-label={maximized ? "还原" : "最大化"}
          title={maximized ? "还原" : "最大化"}
          onClick={() => void toggleMaximize()}
        >
          <Icon name={maximized ? "restore" : "maximize"} />
        </button>
        <button
          type="button"
          className="caption-btn caption-btn--close"
          aria-label="关闭"
          title="关闭"
          onClick={() => void windowControls.close()}
        >
          <Icon name="dismiss" />
        </button>
      </div>
    </header>
  );
}