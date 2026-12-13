// Number / size / time formatting for the live stats (follows the UI language).
import { t } from "./i18n.svelte";

function nf(digits: number): Intl.NumberFormat {
  return new Intl.NumberFormat(document.documentElement.lang || undefined, {
    minimumFractionDigits: 0,
    maximumFractionDigits: digits,
    useGrouping: false,
  });
}

export const num = (v: number, digits = 1) => nf(digits).format(v);

/** Bytes -> "1.2 GB" (base 1024). */
export function bytes(b: number): string {
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let v = Math.max(0, b);
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${num(v, i === 0 ? 0 : 1)} ${units[i]}`;
}

export const pair = (used: number, total: number) => `${bytes(used)} / ${bytes(total)}`;
export const pct = (fraction: number) => `${Math.round(fraction * 100)}%`;

/** Seconds -> "6d 4h", "4h 12m", "12m", "30s". */
export function uptime(secs: number): string {
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (d > 0) return `${d}${t("fmt.d")} ${h}${t("fmt.h")}`;
  if (h > 0) return `${h}${t("fmt.h")} ${m}${t("fmt.m")}`;
  if (m > 0) return `${m}${t("fmt.m")}`;
  return `${secs}${t("fmt.s")}`;
}

/** "45 °C · 30 W / 170 W", or null if the reader sent neither. */
export function gpuLine(g: { tempC: number | null; powerW: number | null; powerLimitW: number | null }): string | null {
  const parts: string[] = [];
  if (g.tempC != null) parts.push(`${num(g.tempC, 0)} °C`);
  if (g.powerW != null) {
    parts.push(g.powerLimitW != null ? `${num(g.powerW, 0)} W / ${num(g.powerLimitW, 0)} W` : `${num(g.powerW, 0)} W`);
  }
  return parts.length ? parts.join(" · ") : null;
}

/** Short readable name for a sensor of the temperature reader ("k10temp/Tctl" -> "CPU"). */
export function tempName(chip: string, label: string): string {
  const c = chip.toLowerCase();
  if (["k10temp", "coretemp", "zenpower", "cpu_thermal"].includes(c)) {
    if (/^(tctl|tdie|package id \d+|cpu)$/i.test(label) || /^temp\d+$/i.test(label)) return "CPU";
    const ccd = /^tccd(\d+)$/i.exec(label);
    if (ccd) return `CCD ${ccd[1]}`;
    return label;
  }
  if (c.startsWith("nvme")) return !label || /^composite$/i.test(label) ? "NVMe" : `NVMe ${label}`;
  if (c === "acpitz") return "ACPI";
  if (!label || /^temp\d+$/i.test(label)) return chip || "?";
  return label.toLowerCase().includes(c) ? label : `${chip} ${label}`;
}

/** Display list: short names, per-core sensors hidden when a package temperature exists, duplicates numbered. */
export function tempList(
  temps: { chip: string; label: string; celsius: number; max: number | null; crit: number | null }[],
): { name: string; celsius: number; level: "" | "warm" | "hot" }[] {
  let rows = temps.map((x) => ({ ...x, name: tempName(x.chip, x.label) }));
  if (rows.some((r) => r.name === "CPU")) rows = rows.filter((r) => !/^core \d+$/i.test(r.name));
  const count: Record<string, number> = {};
  for (const r of rows) count[r.name] = (count[r.name] ?? 0) + 1;
  const seen: Record<string, number> = {};
  return rows.map((r) => {
    const name = count[r.name] > 1 ? `${r.name} ${(seen[r.name] = (seen[r.name] ?? 0) + 1)}` : r.name;
    const level =
      (r.crit != null && r.celsius >= r.crit) || (r.max != null && r.celsius >= r.max)
        ? "hot"
        : r.crit != null && r.celsius >= r.crit * 0.85
          ? "warm"
          : "";
    return { name, celsius: r.celsius, level };
  });
}

/** Reason codes the backend sends for a disk (see disks.rs); each has a "disks.reason.<code>" text. */
export const DISK_REASONS = ["failed", "critical", "spare", "pending", "realloc", "uncorrectable", "media", "life"];

/** "8 pending sectors" */
export const diskReason = (r: { code: string; n: number | null }) => t(`disks.reason.${r.code}`, { n: r.n ?? "" });

/** "SSD 477 GB", on a cluster "pve2 · SSD 477 GB". */
/** Disk size as printed on the box (base 1000): 512110190592 -> "512 GB", 1000204886016 -> "1 TB". */
export function diskSize(b: number): string {
  const gb = b / 1e9;
  return gb >= 1000 ? `${num(gb / 1000, 1)} TB` : `${num(gb, 0)} GB`;
}

export function diskLabel(d: { node: string | null; kind: string; size: number }): string {
  const kind = d.kind === "ssd" || d.kind === "hdd" || d.kind === "usb" ? d.kind.toUpperCase() : d.kind === "nvme" ? "NVMe" : t("disks.kindUnknown");
  const base = d.size > 0 ? `${kind} ${diskSize(d.size)}` : kind;
  return d.node ? `${d.node} · ${base}` : base;
}
