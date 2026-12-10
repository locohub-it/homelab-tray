import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { setLanguage } from "./i18n.svelte";
import type { AppConfig, Snapshot } from "./types";

export const app = $state<{ config: AppConfig | null; snapshot: Snapshot }>({
  config: null,
  snapshot: { sections: [], lastUpdate: null, loading: false, flagged: [] },
});

export async function reloadConfig() {
  app.config = await api.getConfig();
  setLanguage(app.config.language);
}

/** Loads config + snapshot and keeps them in sync with the backend. */
export async function initStore() {
  await reloadConfig();
  app.snapshot = await api.getSnapshot();
  await listen<Snapshot>("snapshot", (e) => (app.snapshot = e.payload));
  await listen("config-changed", () => reloadConfig());
}
