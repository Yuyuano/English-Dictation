/**
 * Window facade: the only place that talks to Tauri window APIs.
 * Every call is a no-op in browser preview (`pnpm dev`), so components stay testable.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { isTauri } from "./runtime";

export type ResolvedTheme = "dark" | "light";

async function current() {
  return getCurrentWindow();
}

export const windowControls = {
  async minimize(): Promise<void> {
    if (!isTauri) return;
    await (await current()).minimize();
  },
  /** Toggle maximize and return the new maximized state. */
  async toggleMaximize(): Promise<boolean> {
    if (!isTauri) return false;
    const win = await current();
    const maximized = await win.isMaximized();
    if (maximized) {
      await win.unmaximize();
      return false;
    }
    await win.maximize();
    return true;
  },
  async close(): Promise<void> {
    if (!isTauri) return;
    await (await current()).close();
  },
  async isMaximized(): Promise<boolean> {
    if (!isTauri) return false;
    return (await current()).isMaximized();
  },
  async show(): Promise<void> {
    if (!isTauri) return;
    const win = await current();
    await win.show();
    await win.setFocus();
  },
  async setTheme(dark: boolean): Promise<void> {
    if (!isTauri) return;
    try {
      await (await current()).setTheme(dark ? "dark" : "light");
    } catch {
      // Window theme support is best-effort; CSS tokens are authoritative.
    }
  },
  async onResized(handler: (maximized: boolean) => void): Promise<UnlistenFn> {
    if (!isTauri) return () => {};
    return (await current()).onResized(async () => {
      try {
        handler(await (await current()).isMaximized());
      } catch {
        // ignore transient window errors
      }
    });
  },
  async onFocusChanged(handler: (focused: boolean) => void): Promise<UnlistenFn> {
    if (!isTauri) return () => {};
    return (await current()).onFocusChanged((event) => handler(event.payload));
  },
};

/** Resolve the OS light/dark preference (fallback to light, the product default). */
export function prefersDark(): boolean {
  if (typeof window === "undefined" || !window.matchMedia) return false;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

function applyFocused(focused: boolean): void {
  document.documentElement.dataset.focused = focused ? "true" : "false";
}

/**
 * Window focus dual-state sync (design spec §7.1):
 * - pre-seed `data-focused="true"` to avoid a flash,
 * - prefer Tauri's focus event, fall back to DOM focus/blur for the browser preview,
 * - re-read the actual state once on startup.
 */
export async function initWindowFocusState(): Promise<() => void> {
  applyFocused(true);
  const onDomFocus = () => applyFocused(true);
  const onDomBlur = () => applyFocused(false);
  window.addEventListener("focus", onDomFocus);
  window.addEventListener("blur", onDomBlur);

  let unlisten: UnlistenFn = () => {};
  try {
    unlisten = await windowControls.onFocusChanged(applyFocused);
  } catch {
    // Browser preview: DOM events cover it.
  }

  if (isTauri) {
    try {
      const win = await current();
      applyFocused(await win.isFocused());
    } catch {
      // ignore
    }
  }

  return () => {
    unlisten();
    window.removeEventListener("focus", onDomFocus);
    window.removeEventListener("blur", onDomBlur);
  };
}
