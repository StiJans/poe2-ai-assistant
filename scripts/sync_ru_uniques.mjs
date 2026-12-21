import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const OUT_PATH = path.resolve(__dirname, "../src-tauri/data/ru_uniques.json");

const UA = "PoE2-AI-Assistant/0.1.5 (https://github.com/StiJans/poe2-ai-assistant)";

async function fetchJson(url) {
  const res = await fetch(url, { headers: { "User-Agent": UA, Accept: "application/json" } });
  if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
  return res.json();
}

async function main() {
  const [enData, ruData] = await Promise.all([
    fetchJson("https://www.pathofexile.com/api/trade2/data/items"),
    fetchJson("https://ru.pathofexile.com/api/trade2/data/items"),
  ]);

  const extractUniques = (data) =>
    (data.result || []).flatMap((g) =>
      (g.entries || [])
        .filter((e) => e.flags && e.flags.unique && e.name)
        .map((e) => ({ group: g.id, name: String(e.name).trim() }))
    );

  const enUniques = extractUniques(enData);
  const ruUniques = extractUniques(ruData);
  if (enUniques.length !== ruUniques.length) {
    throw new Error(`EN/RU unique count mismatch: ${enUniques.length} vs ${ruUniques.length}`);
  }

  const pairs = {};
  for (let i = 0; i < enUniques.length; i++) {
    const enName = enUniques[i].name;
    const ruName = ruUniques[i].name;
    if (!enName || !ruName || enName === ruName) continue;
    const key = ruName.toLowerCase();
    pairs[key] = enName;
    const noYo = key.replace(/ё/g, "е");
    if (noYo !== key) {
      pairs[noYo] = enName;
    }
  }

  const sorted = Object.fromEntries(
    Object.entries(pairs).sort(([a], [b]) => a.localeCompare(b, "ru"))
  );
  fs.mkdirSync(path.dirname(OUT_PATH), { recursive: true });
  fs.writeFileSync(OUT_PATH, JSON.stringify(sorted) + "\n", "utf8");
  console.log(
    `Synced ${Object.keys(sorted).length} RU->EN unique mappings from ${enUniques.length} PoE2 uniques -> ${OUT_PATH} (${fs.statSync(OUT_PATH).size} bytes)`
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
