import { invoke } from "@tauri-apps/api/core";
import type { AppConfig, ServerConfig, Snapshot } from "./types";

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<AppConfig>("save_config", { config }),
  importConfig: (path: string) => invoke<AppConfig>("import_config_from_file", { path }),
  proxmoxbarConfigPath: () => invoke<string | null>("proxmoxbar_config_path"),
  setPinned: (pinned: boolean) => invoke<void>("set_pinned", { pinned }),
  getSnapshot: () => invoke<Snapshot>("get_snapshot"),
  refreshNow: () => invoke<void>("refresh_now"),
  fetchFingerprint: (host: string) => invoke<string>("fetch_fingerprint", { host }),
  testConnection: (server: ServerConfig) => invoke<number>("test_connection", { server }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openConfigFile: () => invoke<void>("open_config_file"),
  openSettings: () => invoke<void>("open_settings"),
  hidePanel: () => invoke<void>("hide_panel"),
  quit: () => invoke<void>("quit_app"),
  resizePanel: (width: number, height: number) => invoke<void>("resize_panel", { width, height }),
  setTrayLabels: (labels: { show: string; refresh: string; settings: string; quit: string }) =>
    invoke<void>("set_tray_labels", { labels }),
};
