import { open } from "@tauri-apps/plugin-dialog";

function normalizeSelection(result: string | string[] | null): string[] {
  if (result === null) return [];
  return Array.isArray(result) ? result : [result];
}

/** Opens the native Windows file picker (multi-select). */
export async function pickFiles(): Promise<string[]> {
  const result = await open({
    title: "Choose files to send",
    multiple: true,
    directory: false,
  });
  return normalizeSelection(result);
}

/** Opens the native Windows folder picker (multi-select). */
export async function pickFolders(): Promise<string[]> {
  const result = await open({
    title: "Choose folders to send",
    multiple: true,
    directory: true,
  });
  return normalizeSelection(result);
}

/** Opens the native folder picker to choose where received files are saved. */
export async function pickDownloadFolder(current: string): Promise<string | null> {
  const result = await open({
    title: "Choose download folder",
    multiple: false,
    directory: true,
    defaultPath: current,
  });
  if (typeof result === "string" && result.length > 0) return result;
  return null;
}
