export interface ServerConfig {
  id: string;
  name: string;
  host: string;
  tokenId: string;
  fingerprint: string;
  tokenSecret?: string | null;
  sshUser?: string | null;
  /** Set by the backend: a secret is stored (the secret itself never reaches the UI). */
  hasSecret?: boolean;
}

export interface DockerHostConfig {
  name: string;
  url: string;
  attachTo: string;
}

export interface AppConfig {
  servers: ServerConfig[];
  dockerHosts: DockerHostConfig[];
  urlOverrides: Record<string, string>;
  ipOverrides: Record<string, string>;
  refreshSeconds: number;
  names: Record<string, string>;
  icons: Record<string, string>;
  textScale: number;
  notifications: boolean;
  gpuMonitors: Record<string, string>;
  pinned: boolean;
  terminalApp: string;
  menuBarIcon: "rack" | "stack" | "drive" | string;
  language: string;
  [extra: string]: unknown;
}

export interface ContainerRow {
  id: string;
  dockerHost: string;
  name: string;
  running: boolean;
  url: string | null;
}

export interface GuestRow {
  id: string;
  vmid: number;
  name: string;
  kind: "vm" | "lxc";
  running: boolean;
  ip: string | null;
  url: string;
  urlIsProxmox: boolean;
  proxmoxUrl: string;
  containers: ContainerRow[] | null;
  dockerError: string | null;
}

export interface Section {
  id: string;
  name: string;
  error: string | null;
  node: string | null;
  rows: GuestRow[];
}

export interface Snapshot {
  sections: Section[];
  lastUpdate: number | null;
  loading: boolean;
}
