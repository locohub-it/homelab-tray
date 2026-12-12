export interface ServerConfig {
  id: string;
  name: string;
  host: string;
  tokenId: string;
  fingerprint: string;
  tokenSecret?: string | null;
  sshUser?: string | null;
  /** optional temperature reader (extras/temp-reader) on the Proxmox host */
  tempReaderUrl?: string | null;
  /** Set by the backend: a secret is stored (the secret itself never reaches the UI). */
  hasSecret?: boolean;
}

export interface DockerHostConfig {
  name: string;
  url: string;
  attachTo: string;
}

export interface ResourceAlerts {
  enabled: boolean;
  cpu: number;
  ram: number;
  disk: number;
  minutes: number;
}

export interface ExpertConfig {
  enabled: boolean;
  guestPower: boolean;
  nodePower: boolean;
}

export interface PowerPerms {
  guest: boolean;
  node: boolean;
}

export interface AppConfig {
  servers: ServerConfig[];
  dockerHosts: DockerHostConfig[];
  urlOverrides: Record<string, string>;
  ipOverrides: Record<string, string>;
  refreshSeconds: number;
  resourceAlerts: ResourceAlerts;
  expert: ExpertConfig;
  /** logical size of the Settings window (set by the backend when the user resizes it) */
  settingsSize?: { w: number; h: number } | null;
  names: Record<string, string>;
  icons: Record<string, string>;
  textScale: number;
  notifications: boolean;
  gpuMonitors: Record<string, string>;
  pinned: boolean;
  /** id of the terminal used for SSH (see list_terminals); empty = first installed */
  terminalApp: string;
  pinnedOrigin?: { x: number; y: number } | null;
  menuBarIcon: "rack" | "stack" | "drive" | "chip" | "home" | "cube" | "pulse" | "cloud" | string;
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
  node: string;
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
  /** exact network error text (tooltip of an unreachable server) */
  errorDetail: string | null;
  node: string | null;
  rows: GuestRow[];
}

export interface Snapshot {
  sections: Section[];
  lastUpdate: number | null;
  loading: boolean;
  /** keys of items that went down and are not running again: "srv:<id>", "<serverId>/<vmid>", "c:<guest>|<container id>" */
  flagged: string[];
}

export interface GuestStats {
  running: boolean;
  cpu: number;
  cpus: number;
  mem: number;
  maxmem: number;
  disk: number;
  maxdisk: number;
  uptime: number;
  netin: number;
  netout: number;
}

export interface NodeStats {
  cpu: number;
  cpus: number;
  memUsed: number;
  memTotal: number;
  uptime: number;
}

export interface StorageStat {
  name: string;
  used: number;
  total: number;
  avail: number;
}

export interface GpuInfo {
  name: string;
  util: number | null;
  memUsedMb: number | null;
  memTotalMb: number | null;
  tempC: number | null;
  powerW: number | null;
  powerLimitW: number | null;
}

export interface MountInfo {
  /** host path (bind) or volume name */
  source: string;
  destination: string;
  readOnly: boolean;
  kind: "bind" | "volume" | string;
}

export interface ContainerStats {
  /** volumes and bind mounts (names and paths only, no sizes) */
  mounts: MountInfo[];
  /** like `docker stats`: 100 = one full core */
  cpuPct: number;
  cpus: number;
  memUsed: number;
  memLimit: number;
  netRx: number | null;
  netTx: number | null;
  blkRead: number | null;
  blkWrite: number | null;
  uptime: number | null;
}

export interface TempInfo {
  chip: string;
  label: string;
  celsius: number;
  max: number | null;
  crit: number | null;
}

export interface LiveData {
  guest: GuestStats | null;
  node: NodeStats | null;
  storages: StorageStat[] | null;
  gpuConfigured: boolean;
  gpus: GpuInfo[] | null;
  container: ContainerStats | null;
  temps: TempInfo[] | null;
}

export interface TerminalInfo {
  id: string;
  name: string;
}

export interface CustomizeTarget {
  key: string;
  original: string;
  kind: "guest" | "server" | "container";
}
