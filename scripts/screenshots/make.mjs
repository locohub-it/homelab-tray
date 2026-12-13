// Makes the README pictures in docs/ from the real interface and invented data (see mock.js).
//   npm run build && node scripts/screenshots/make.mjs
// Needs Node 22+ and Chrome / Chromium (set CHROME=/path/to/chrome if it is not found).
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const dist = join(root, "dist");
const out = join(root, "docs");
const chrome = [
  process.env.CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
].find((p) => p && existsSync(p));
if (!chrome) throw new Error("Chrome not found: set CHROME");

const PANEL = ["MINI PC", "jellyfin", "nextcloud", "ollama"];
const shots = [
  { file: "panel-light.png", clicks: PANEL, dark: false, width: 408, height: 1400, sel: ".panel" },
  { file: "panel-dark.png", clicks: PANEL, dark: true, width: 408, height: 1400, sel: ".panel" },
  { file: "settings-light.png", query: "&window=settings", clicks: ["General"], dark: false, width: 780, height: 640 },
  { file: "settings-dark.png", query: "&window=settings", clicks: ["General"], dark: true, width: 780, height: 640 },
];

const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const web = createServer((req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  let body;
  if (path === "/") {
    body = readFileSync(join(dist, "index.html"), "utf8").replace("<head>", '<head><script src="/mock.js"></script>');
  } else {
    const file = path === "/mock.js" ? join(here, "mock.js") : join(dist, normalize(path));
    if (!existsSync(file)) return res.writeHead(404).end();
    body = readFileSync(file);
  }
  res.writeHead(200, { "content-type": types[path === "/" ? ".html" : extname(path)] ?? "application/octet-stream" }).end(body);
});
await new Promise((r) => web.listen(0, "127.0.0.1", r));

const profile = mkdtempSync(join(tmpdir(), "hlt-shots-"));
const proc = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars", "about:blank"]);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
try {
  const portFile = join(profile, "DevToolsActivePort");
  for (let i = 0; i < 100 && !existsSync(portFile); i++) await sleep(100);
  await sleep(200);
  const port = readFileSync(portFile, "utf8").split("\n")[0];
  const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((p) => p.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const waiting = {};
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) waiting[d.id](d);
  };
  const cdp = async (method, params = {}) => {
    const n = ++id;
    const p = new Promise((r) => (waiting[n] = r));
    ws.send(JSON.stringify({ id: n, method, params }));
    const d = await p;
    if (d.error) throw new Error(`${method}: ${d.error.message}`);
    return d.result;
  };
  const js = async (expression) => {
    const r = await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "script error");
    return r.result.value;
  };

  mkdirSync(out, { recursive: true });
  await cdp("Emulation.setLocaleOverride", { locale: "en-GB" });
  await cdp("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  for (const s of shots) {
    await cdp("Emulation.setDeviceMetricsOverride", { width: s.width, height: s.height, screenWidth: 1920, screenHeight: 1900, deviceScaleFactor: 2, mobile: false });
    await cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: s.dark ? "dark" : "light" }] });
    await cdp("Page.navigate", { url: `http://127.0.0.1:${web.address().port}/?lang=en${s.query ?? ""}` });
    await sleep(800);
    for (const text of s.clicks) {
      await js(`(() => {
        const el = [...document.querySelectorAll(".sec-name, .name, .tabs button")].find((e) => e.textContent.trim() === ${JSON.stringify(text)});
        if (!el) throw new Error("not found: " + ${JSON.stringify(text)});
        el.click();
      })()`);
    }
    await js("document.activeElement?.blur()");
    await sleep(900);
    const clip = s.sel
      ? await js(`(() => { const r = document.querySelector(${JSON.stringify(s.sel)}).getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, scale: 1 }; })()`)
      : { x: 0, y: 0, width: s.width, height: s.height, scale: 1 };
    const { data } = await cdp("Page.captureScreenshot", { format: "png", clip });
    writeFileSync(join(out, s.file), Buffer.from(data, "base64"));
    console.log(`docs/${s.file}  ${Math.round(clip.width)}x${Math.round(clip.height)}`);
  }
  ws.close();
} finally {
  const gone = new Promise((r) => proc.once("exit", r));
  proc.kill();
  await gone;
  web.close();
  await sleep(500); // Chrome helper processes may still be writing to the profile
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  } catch {
    /* a leftover temporary folder is harmless */
  }
}
