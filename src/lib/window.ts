import { getCurrentWindow } from "@tauri-apps/api/window";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>);

let cached: ReturnType<typeof getCurrentWindow> | null = null;
function win() {
  if (!cached) cached = getCurrentWindow();
  return cached;
}

export async function winMinimize() {
  if (isTauri) await win().minimize();
}

export async function winToggleMaximize() {
  if (isTauri) await win().toggleMaximize();
}

export async function winClose() {
  if (isTauri) await win().close();
}
