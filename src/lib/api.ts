import { invoke } from "@tauri-apps/api/core";
import type { AppConfig, ContainerDisk, CustomizeTarget, LiveData, PowerPerms, ServerConfig, Snapshot, TempChoice, TerminalInfo } from "./types";

export interface MenuLabels {
  open: string;
  openProxmox: string;
  copyIp: string;
  ssh: string;
  customize: string;
  detach: string;
  /** expert mode texts ("<action>.menu" / ".title" / ".body" / ".doing" + shared ones) */
  power: Record<string, string>;
}

export interface BackendLabels {
  show: string;
  refresh: string;
  settings: string;
  quit: string;
  notifStopped: string;
  notifNoResponse: string;
  notifServer: string;
  notifServerError: string;
  notifGone: string;
  errorTitle: string;
  notifResourceTitle: string;
  notifResourceBody: string;
  metricCpu: string;
  metricRam: string;
  metricDisk: string;
  notifDiskWarn: string;
  notifDiskBad: string;
  notifDiskBody: string;
  /** reason code -> text with {n} */
  diskReasons: Record<string, string>;
}

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<AppConfig>("save_config", { config }),
  pickConfigFile: () => invoke<string | null>("pick_config_file"),
  importConfig: (path: string) => invoke<AppConfig>("import_config_from_file", { path }),
  exportConfig: () => invoke<string | null>("export_config"),
  setPinned: (pinned: boolean) => invoke<void>("set_pinned", { pinned }),
  getSnapshot: () => invoke<Snapshot>("get_snapshot"),
  getContainerDisk: (id: string) => invoke<ContainerDisk>("get_container_disk", { id }),
  getLive: (ids: string[]) => invoke<Record<string, LiveData>>("get_live", { ids }),
  refreshNow: () => invoke<void>("refresh_now"),
  fetchFingerprint: (host: string) => invoke<string>("fetch_fingerprint", { host }),
  testConnection: (server: ServerConfig) => invoke<number>("test_connection", { server }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openConfigFile: () => invoke<void>("open_config_file"),
  openSettings: () => invoke<void>("open_settings"),
  reattachCard: () => invoke<void>("reattach_card"),
  getPanelState: () => invoke<{ card: boolean; visible: boolean }>("get_panel_state"),
  hidePanel: () => invoke<void>("hide_panel"),
  quit: () => invoke<void>("quit_app"),
  resizePanel: (width: number, height: number) => invoke<void>("resize_panel", { width, height }),
  setLabels: (labels: BackendLabels) => invoke<void>("set_labels", { labels }),
  showContextMenu: (kind: "guest" | "server" | "container", id: string, parent: string | null, labels: MenuLabels) =>
    invoke<void>("show_context_menu", { kind, id, parent, labels }),
  checkPowerPermissions: (serverId: string) => invoke<PowerPerms>("check_power_permissions", { serverId }),
  listTerminals: () => invoke<TerminalInfo[]>("list_terminals"),
  setupSshKey: (host: string, user: string | null | undefined) => invoke<void>("setup_ssh_key", { host, user }),
  getCustomizeTarget: () => invoke<CustomizeTarget | null>("get_customize_target"),
  saveCustomization: (
    key: string,
    name: string,
    icon: string,
    url: string | null,
    ip: string | null,
    gpu: string | null,
    tempSensors: Record<string, boolean> | null = null,
  ) => invoke<void>("save_customization", { key, name, icon, url, ip, gpu, tempSensors }),
  getTempSensors: (serverId: string) => invoke<TempChoice[]>("get_temp_sensors", { serverId }),
};
