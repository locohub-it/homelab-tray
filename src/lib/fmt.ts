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
