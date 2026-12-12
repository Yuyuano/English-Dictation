/** Runtime detection: `pnpm dev` runs in a plain browser with a mock bridge. */
export const isTauri: boolean =
  typeof window !== "undefined" &&
  Boolean((window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__);
