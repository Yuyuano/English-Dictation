/** Appearance sync: theme tokens, reduced motion, material fallback, DWM theme. */
import type { Settings } from "./types";
import { prefersDark, windowControls } from "./window";

export type ResolvedTheme = "dark" | "light";

export function resolveTheme(mode: Settings["theme"]): ResolvedTheme {
  if (mode === "dark") return "dark";
  if (mode === "light") return "light";
  return prefersDark() ? "dark" : "light";
}

/**
 * Apply appearance-related attributes on `<html>`:
 * - `data-theme` drives the CSS token blocks,
 * - `data-reduce-motion` force-disables animation tokens,
 * - `data-material="fallback"` switches to opaque color + noise when the OS
 *   acrylic is unavailable or disabled by the user,
 * - never applies opacity/filter to the window root (would dim OS blur).
 */
export function applyAppearance(settings: Settings, acrylicSupported: boolean): ResolvedTheme {
  const root = document.documentElement;
  const resolved = resolveTheme(settings.theme);
  root.dataset.theme = resolved;
  root.dataset.reduceMotion = settings.reduceMotion ? "true" : "false";
  root.dataset.material = settings.acrylic && acrylicSupported ? "acrylic" : "fallback";
  void windowControls.setTheme(resolved === "dark");
  return resolved;
}

/** Subscribe to OS color-scheme changes (only matters when theme === "system"). */
export function watchSystemTheme(onChange: () => void): () => void {
  if (typeof window === "undefined" || !window.matchMedia) return () => {};
  const query = window.matchMedia("(prefers-color-scheme: dark)");
  const listener = () => onChange();
  query.addEventListener("change", listener);
  return () => query.removeEventListener("change", listener);
}
