// Checks that every file in src/locales has exactly the same keys as en.json.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = join(dirname(fileURLToPath(import.meta.url)), "..", "src", "locales");
const load = (f) => JSON.parse(readFileSync(join(dir, f), "utf8"));
const en = Object.keys(load("en.json"));
let bad = false;
for (const f of readdirSync(dir).filter((f) => f.endsWith(".json") && f !== "en.json")) {
  const keys = Object.keys(load(f));
  const missing = en.filter((k) => !keys.includes(k));
  const extra = keys.filter((k) => !en.includes(k));
  if (missing.length || extra.length) {
    bad = true;
    console.error(`${f}: missing [${missing.join(", ")}] extra [${extra.join(", ")}]`);
  }
}
if (bad) process.exit(1);
console.log("locales OK");
