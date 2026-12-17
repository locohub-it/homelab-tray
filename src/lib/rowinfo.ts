import { app } from "./store.svelte";
import { iconFor, registry, TYPE_ICON } from "./icons";
import type { ContainerRow, GuestRow, Section } from "./types";

/** Name chosen by the user for a row (config key), or the original one. */
export function displayName(key: string, original: string): string {
  const n = (app.config?.names[key] ?? "").trim();
  return n || original;
}

export const iconOf = (key: string, original: string, kind: "vm" | "lxc" | "docker") =>
  iconFor(original, app.config?.icons[key], kind);

export function secIcon(id: string): string {
  const c = app.config?.icons[id];
  return c && registry[c] ? c : TYPE_ICON.server;
}

/** What a detached card shows: the row behind a live id ("srv:<id>", "<serverId>/<vmid>", "c:<guestId>|<containerId>"). */
export type CardTarget =
  | { kind: "server"; sec: Section }
  | { kind: "guest"; sec: Section; row: GuestRow }
  | { kind: "container"; sec: Section; row: GuestRow; c: ContainerRow };

export function resolveCard(id: string, sections: Section[]): CardTarget | null {
  if (id.startsWith("srv:")) {
    const sec = sections.find((s) => s.id === id.slice(4));
    return sec ? { kind: "server", sec } : null;
  }
  const [guestId, containerId] = id.startsWith("c:") ? id.slice(2).split("|") : [id, null];
  for (const sec of sections) {
    const row = sec.rows.find((r) => r.id === guestId);
    if (!row) continue;
    if (containerId == null) return { kind: "guest", sec, row };
    const c = (row.containers ?? []).find((x) => x.id === containerId);
    return c ? { kind: "container", sec, row, c } : null;
  }
  return null;
}
