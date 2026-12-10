// Lucide icons available to guests / servers / containers (config `icons` stores the kebab-case name).
// To offer more icons: import them here and add them to `registry`.
import type { Component } from "svelte";
import IFilm from "@lucide/svelte/icons/film";
import IHouse from "@lucide/svelte/icons/house";
import IHardDrive from "@lucide/svelte/icons/hard-drive";
import ICircleArrowDown from "@lucide/svelte/icons/circle-arrow-down";
import ILayers from "@lucide/svelte/icons/layers";
import ICpu from "@lucide/svelte/icons/cpu";
import IFileSearch from "@lucide/svelte/icons/file-search";
import IPlane from "@lucide/svelte/icons/plane";
import ITestTubes from "@lucide/svelte/icons/test-tubes";
import IDatabase from "@lucide/svelte/icons/database";
import ITag from "@lucide/svelte/icons/tag";
import IHeart from "@lucide/svelte/icons/heart";
import ILayoutDashboard from "@lucide/svelte/icons/layout-dashboard";
import IGlobe from "@lucide/svelte/icons/globe";
import IWorkflow from "@lucide/svelte/icons/workflow";
import IWrench from "@lucide/svelte/icons/wrench";
import IStar from "@lucide/svelte/icons/star";
import IZap from "@lucide/svelte/icons/zap";
import IMusic from "@lucide/svelte/icons/music";
import IImage from "@lucide/svelte/icons/image";
import IGamepad2 from "@lucide/svelte/icons/gamepad-2";
import IPrinter from "@lucide/svelte/icons/printer";
import IWifi from "@lucide/svelte/icons/wifi";
import ILock from "@lucide/svelte/icons/lock";
import ITerminal from "@lucide/svelte/icons/terminal";
import IChartBar from "@lucide/svelte/icons/chart-bar";
import ICalendar from "@lucide/svelte/icons/calendar";
import IMail from "@lucide/svelte/icons/mail";
import ICloud from "@lucide/svelte/icons/cloud";
import INetwork from "@lucide/svelte/icons/network";
import ISettings from "@lucide/svelte/icons/settings";
import IFolder from "@lucide/svelte/icons/folder";
import IServer from "@lucide/svelte/icons/server";
import IMonitor from "@lucide/svelte/icons/monitor";
import IPackage from "@lucide/svelte/icons/package";
import IBox from "@lucide/svelte/icons/box";
import ISquareDashed from "@lucide/svelte/icons/square-dashed";
import IContainer from "@lucide/svelte/icons/container";
import IShield from "@lucide/svelte/icons/shield";
import IGitBranch from "@lucide/svelte/icons/git-branch";
import IRadio from "@lucide/svelte/icons/radio";
import ITv from "@lucide/svelte/icons/tv";
import IBot from "@lucide/svelte/icons/bot";
import IShoppingCart from "@lucide/svelte/icons/shopping-cart";

export const registry: Record<string, Component<any>> = {
  "film": IFilm as unknown as Component<any>,
  "house": IHouse as unknown as Component<any>,
  "hard-drive": IHardDrive as unknown as Component<any>,
  "circle-arrow-down": ICircleArrowDown as unknown as Component<any>,
  "layers": ILayers as unknown as Component<any>,
  "cpu": ICpu as unknown as Component<any>,
  "file-search": IFileSearch as unknown as Component<any>,
  "plane": IPlane as unknown as Component<any>,
  "test-tubes": ITestTubes as unknown as Component<any>,
  "database": IDatabase as unknown as Component<any>,
  "tag": ITag as unknown as Component<any>,
  "heart": IHeart as unknown as Component<any>,
  "layout-dashboard": ILayoutDashboard as unknown as Component<any>,
  "globe": IGlobe as unknown as Component<any>,
  "workflow": IWorkflow as unknown as Component<any>,
  "wrench": IWrench as unknown as Component<any>,
  "star": IStar as unknown as Component<any>,
  "zap": IZap as unknown as Component<any>,
  "music": IMusic as unknown as Component<any>,
  "image": IImage as unknown as Component<any>,
  "gamepad-2": IGamepad2 as unknown as Component<any>,
  "printer": IPrinter as unknown as Component<any>,
  "wifi": IWifi as unknown as Component<any>,
  "lock": ILock as unknown as Component<any>,
  "terminal": ITerminal as unknown as Component<any>,
  "chart-bar": IChartBar as unknown as Component<any>,
  "calendar": ICalendar as unknown as Component<any>,
  "mail": IMail as unknown as Component<any>,
  "cloud": ICloud as unknown as Component<any>,
  "network": INetwork as unknown as Component<any>,
  "settings": ISettings as unknown as Component<any>,
  "folder": IFolder as unknown as Component<any>,
  "server": IServer as unknown as Component<any>,
  "monitor": IMonitor as unknown as Component<any>,
  "package": IPackage as unknown as Component<any>,
  "box": IBox as unknown as Component<any>,
  "square-dashed": ISquareDashed as unknown as Component<any>,
  "container": IContainer as unknown as Component<any>,
  "shield": IShield as unknown as Component<any>,
  "git-branch": IGitBranch as unknown as Component<any>,
  "radio": IRadio as unknown as Component<any>,
  "tv": ITv as unknown as Component<any>,
  "bot": IBot as unknown as Component<any>,
  "shopping-cart": IShoppingCart as unknown as Component<any>,
};

export const TYPE_ICON = { server: "server", vm: "monitor", lxc: "package", docker: "container" } as const;

/// Automatic icon rules: the first that matches wins (lower-case substring of the guest name).
const rules: [string[], string][] = [
  [["jellyfin", "plex", "emby", "media", "movie"], "film"],
  [["haos", "home assistant", "homeassistant", "hass"], "house"],
  [["nas", "synology", "xpenology", "truenas", "nextcloud", "samba"], "hard-drive"],
  [["download", "torrent", "qbittorrent", "transmission", "sonarr", "radarr"], "circle-arrow-down"],
  [["portainer"], "layers"],
  [["ollama", "llm", "gpu"], "cpu"],
  [["postgres", "mysql", "maria", "mongo", "redis", "adminer", "db"], "database"],
  [["n8n", "node-red", "automation"], "workflow"],
  [["wordpress", "nginx", "caddy", "traefik", "web", "proxy"], "globe"],
  [["grafana", "prometheus", "influx", "monitor"], "chart-bar"],
  [["pihole", "pi-hole", "adguard", "dns", "vpn", "wireguard"], "shield"],
  [["git", "gitea", "gitlab", "runner"], "git-branch"],
  [["mqtt", "zigbee"], "radio"],
  [["backup", "pbs"], "hard-drive"],
  [["mail", "smtp"], "mail"],
];

export function autoIcon(original: string): string {
  const l = original.toLowerCase();
  for (const [keys, icon] of rules) if (keys.some((k) => l.includes(k))) return icon;
  return "square-dashed";
}

/// Custom icon (valid name) > automatic rule > default.
export function iconFor(original: string, custom?: string): string {
  if (custom && registry[custom]) return custom;
  return autoIcon(original);
}
