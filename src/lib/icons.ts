// Lucide icons available to guests / servers / containers (config `icons` stores the kebab-case name).
// To offer more icons: import them here, add them to `registry` (and to `pickerIcons` to show them in the
// Customize window). Every name the SF Symbol -> Lucide map can produce (src-tauri/src/iconmap.rs) must be here:
// a Rust test checks it.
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
import IContainer from "@lucide/svelte/icons/container";
import IShield from "@lucide/svelte/icons/shield";
import IGitBranch from "@lucide/svelte/icons/git-branch";
import IRadio from "@lucide/svelte/icons/radio";
import ITv from "@lucide/svelte/icons/tv";
import IBot from "@lucide/svelte/icons/bot";
import IShoppingCart from "@lucide/svelte/icons/shopping-cart";
import ICopy from "@lucide/svelte/icons/copy";
import IList from "@lucide/svelte/icons/list";
import IBriefcaseMedical from "@lucide/svelte/icons/briefcase-medical";
import ISend from "@lucide/svelte/icons/send";
import IFlaskConical from "@lucide/svelte/icons/flask-conical";
import IInbox from "@lucide/svelte/icons/inbox";
import IKey from "@lucide/svelte/icons/key";
import IBook from "@lucide/svelte/icons/book";
import ILeaf from "@lucide/svelte/icons/leaf";
import ICamera from "@lucide/svelte/icons/camera";
import IRadioTower from "@lucide/svelte/icons/radio-tower";
import IMessagesSquare from "@lucide/svelte/icons/messages-square";
import IUser from "@lucide/svelte/icons/user";
import IBriefcase from "@lucide/svelte/icons/briefcase";
import IFileText from "@lucide/svelte/icons/file-text";
import IBell from "@lucide/svelte/icons/bell";
import IRocket from "@lucide/svelte/icons/rocket";
import IRouter from "@lucide/svelte/icons/router";
import ISmartphone from "@lucide/svelte/icons/smartphone";
import IVideo from "@lucide/svelte/icons/video";
import ISquareDashed from "@lucide/svelte/icons/square-dashed";
import IExternalLink from "@lucide/svelte/icons/external-link";
import ITriangleAlert from "@lucide/svelte/icons/triangle-alert";
import IRefreshCw from "@lucide/svelte/icons/refresh-cw";
import IPower from "@lucide/svelte/icons/power";
import IPin from "@lucide/svelte/icons/pin";

const c = (x: unknown) => x as Component<any>;

export const registry: Record<string, Component<any>> = {
  "film": c(IFilm),
  "house": c(IHouse),
  "hard-drive": c(IHardDrive),
  "circle-arrow-down": c(ICircleArrowDown),
  "layers": c(ILayers),
  "cpu": c(ICpu),
  "file-search": c(IFileSearch),
  "plane": c(IPlane),
  "test-tubes": c(ITestTubes),
  "database": c(IDatabase),
  "tag": c(ITag),
  "heart": c(IHeart),
  "layout-dashboard": c(ILayoutDashboard),
  "globe": c(IGlobe),
  "workflow": c(IWorkflow),
  "wrench": c(IWrench),
  "star": c(IStar),
  "zap": c(IZap),
  "music": c(IMusic),
  "image": c(IImage),
  "gamepad-2": c(IGamepad2),
  "printer": c(IPrinter),
  "wifi": c(IWifi),
  "lock": c(ILock),
  "terminal": c(ITerminal),
  "chart-bar": c(IChartBar),
  "calendar": c(ICalendar),
  "mail": c(IMail),
  "cloud": c(ICloud),
  "network": c(INetwork),
  "settings": c(ISettings),
  "folder": c(IFolder),
  "server": c(IServer),
  "monitor": c(IMonitor),
  "package": c(IPackage),
  "box": c(IBox),
  "container": c(IContainer),
  "shield": c(IShield),
  "git-branch": c(IGitBranch),
  "radio": c(IRadio),
  "tv": c(ITv),
  "bot": c(IBot),
  "shopping-cart": c(IShoppingCart),
  "copy": c(ICopy),
  "list": c(IList),
  "briefcase-medical": c(IBriefcaseMedical),
  "send": c(ISend),
  "flask-conical": c(IFlaskConical),
  "inbox": c(IInbox),
  "key": c(IKey),
  "book": c(IBook),
  "leaf": c(ILeaf),
  "camera": c(ICamera),
  "radio-tower": c(IRadioTower),
  "messages-square": c(IMessagesSquare),
  "user": c(IUser),
  "briefcase": c(IBriefcase),
  "file-text": c(IFileText),
  "bell": c(IBell),
  "rocket": c(IRocket),
  "router": c(IRouter),
  "smartphone": c(ISmartphone),
  "video": c(IVideo),
  "square-dashed": c(ISquareDashed),
  "external-link": c(IExternalLink),
  "triangle-alert": c(ITriangleAlert),
  "refresh-cw": c(IRefreshCw),
  "power": c(IPower),
  "pin": c(IPin),
};

/// Shown in the Customize window (after "Automatic").
export const pickerIcons: string[] = [
  "film",
  "house",
  "hard-drive",
  "circle-arrow-down",
  "layers",
  "cpu",
  "file-search",
  "plane",
  "test-tubes",
  "database",
  "tag",
  "heart",
  "layout-dashboard",
  "globe",
  "workflow",
  "wrench",
  "star",
  "zap",
  "music",
  "image",
  "gamepad-2",
  "printer",
  "wifi",
  "lock",
  "terminal",
  "chart-bar",
  "calendar",
  "mail",
  "cloud",
  "network",
  "settings",
  "folder",
  "server",
  "monitor",
  "package",
  "box",
  "container",
  "shield",
  "git-branch",
  "radio",
  "tv",
  "bot",
  "shopping-cart",
  "copy",
  "list",
  "briefcase-medical",
  "send",
  "flask-conical",
  "inbox",
  "key",
  "book",
  "leaf",
  "camera",
  "radio-tower",
  "messages-square",
  "user",
  "briefcase",
  "file-text",
  "bell",
  "rocket",
  "router",
  "smartphone",
  "video",
];

export type RowKind = "server" | "vm" | "lxc" | "docker";
export const TYPE_ICON: Record<RowKind, string> = { server: "server", vm: "monitor", lxc: "package", docker: "container" };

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

/// Icon for a name from the rules, or null.
export function autoIcon(original: string): string | null {
  const l = original.toLowerCase();
  for (const [keys, icon] of rules) if (keys.some((k) => l.includes(k))) return icon;
  return null;
}

/// Custom icon (known name) > automatic rule by name > icon of the row type (never a placeholder).
export function iconFor(original: string, custom: string | undefined, kind: RowKind): string {
  // own keys only: "constructor" / "__proto__" from an imported config must not match
  if (custom && Object.prototype.hasOwnProperty.call(registry, custom)) return custom;
  return autoIcon(original) ?? TYPE_ICON[kind];
}
