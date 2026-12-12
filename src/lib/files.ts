/** Native file dialogs (JSON library import/export, legacy folder picker). */
import { open, save } from "@tauri-apps/plugin-dialog";

import { isTauri } from "./runtime";

const JSON_FILTER = [{ name: "JSON 词库", extensions: ["json"] }];

/** Browser preview cannot hand native paths to the backend. */
export async function pickImportFile(): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({ multiple: false, directory: false, filters: JSON_FILTER });
  return typeof selected === "string" ? selected : null;
}

export async function pickExportPath(defaultName: string): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await save({
    defaultPath: defaultName.endsWith(".json") ? defaultName : `${defaultName}.json`,
    filters: JSON_FILTER,
  });
  return selected ?? null;
}

export async function pickLegacyFolder(): Promise<string | null> {
  if (!isTauri) return null;
  const selected = await open({ multiple: false, directory: true });
  return typeof selected === "string" ? selected : null;
}
