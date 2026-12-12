/** Pure presentation helpers (unit-tested; no React or IPC dependencies). */

/** Format a 0..1 ratio as a rounded percentage string. */
export function formatPercent(ratio: number): string {
  if (!Number.isFinite(ratio)) return "—";
  return `${Math.round(Math.max(0, Math.min(1, ratio)) * 100)}%`;
}

/** Format milliseconds as `mm:ss`. */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

/** Neutral, non-exaggerated verdict for a finished round. */
export function evaluation(accuracy: number): string {
  if (accuracy >= 0.9) return "很稳，继续保持";
  if (accuracy >= 0.7) return "不错，错词再看一遍";
  return "先重练错词，把薄弱点补齐";
}

export type AccuracyTone = "success" | "warning" | "danger";

export function accuracyTone(accuracy: number): AccuracyTone {
  if (accuracy >= 0.8) return "success";
  if (accuracy >= 0.5) return "warning";
  return "danger";
}

/** Slider fill percentage for the `--slider-progress` custom property. */
export function sliderProgress(value: number, min: number, max: number): string {
  if (max <= min) return "0%";
  const ratio = (value - min) / (max - min);
  return `${Math.round(Math.min(1, Math.max(0, ratio)) * 100)}%`;
}

/** Human-readable relative day label used by the 7-day activity chart. */
export function shortDateLabel(isoDate: string, isToday: boolean): string {
  if (isToday) return "今天";
  return isoDate.length >= 10 ? isoDate.slice(5) : isoDate;
}

/** Choose which words the "薄弱词重练" action should include. */
export function selectWeakWords<T extends { rate: number; total: number }>(
  words: T[],
  threshold = 0.6,
  limit = 20,
): T[] {
  return words.filter((word) => word.total > 0 && word.rate < threshold).slice(0, limit);
}

/** Round count label, e.g. "第 3 / 20 题". */
export function questionLabel(index: number, total: number): string {
  return `第 ${index} / ${total} 题`;
}