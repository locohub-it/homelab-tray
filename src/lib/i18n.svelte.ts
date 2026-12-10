// Tiny i18n helper. Every file in src/locales/*.json is a language; en.json is the fallback.
// Adding a language = adding a JSON file with the same keys (see CONTRIBUTING.md).

type Dict = Record<string, string>;

const modules = import.meta.glob("../locales/*.json", { eager: true, import: "default" }) as Record<string, Dict>;

const dicts: Record<string, Dict> = {};
for (const [path, dict] of Object.entries(modules)) {
  const code = path.split("/").pop()!.replace(/\.json$/, "");
  dicts[code] = dict;
}

export const languages: { code: string; name: string }[] = Object.entries(dicts)
  .map(([code, d]) => ({ code, name: d._name ?? code }))
  .sort((a, b) => a.name.localeCompare(b.name));

const state = $state({ code: "en" });

/** "it-IT" -> "it"; falls back to "en". */
export function resolveLanguage(pref: string): string {
  const wanted = pref && pref !== "auto" ? pref : (navigator.language || "en");
  const lower = wanted.toLowerCase();
  if (dicts[lower]) return lower;
  const base = lower.split("-")[0];
  if (dicts[base]) return base;
  const exact = Object.keys(dicts).find((c) => c.toLowerCase() === lower);
  return exact ?? "en";
}

export function setLanguage(pref: string) {
  state.code = resolveLanguage(pref);
  document.documentElement.lang = state.code;
}

export function t(key: string, params?: Record<string, string | number>): string {
  let s = dicts[state.code]?.[key] ?? dicts.en?.[key] ?? key;
  if (params) for (const [k, v] of Object.entries(params)) s = s.replaceAll(`{${k}}`, String(v));
  return s;
}

/** Error code from the backend ("noPermission", "http:500", ...) -> text. */
export function errText(code: string): string {
  const [name, arg] = code.split(":");
  return t(`err.${name}`, { code: arg ?? "" });
}
