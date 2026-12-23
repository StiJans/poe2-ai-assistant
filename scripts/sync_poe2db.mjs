#!/usr/bin/env node
// Syncs compact PoE 2 modifier bounds, tiers, ilvl requirements, and canonical ModFamily
// mappings from poe2db.tw across all item slots into `src-tauri/data/poe2db_mods.json`.
// Run manually on major PoE 2 patches: `node scripts/sync_poe2db.mjs`

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const OUT_PATH = path.resolve(__dirname, "..", "src-tauri", "data", "poe2db_mods.json");

const LOCALES = ["us", "ru"];

const SLOT_PAGES = {
  body_armour: [
    "Body_Armours_str",
    "Body_Armours_dex",
    "Body_Armours_int",
    "Body_Armours_str_dex",
    "Body_Armours_str_int",
    "Body_Armours_dex_int",
    "Body_Armours_str_dex_int",
  ],
  helmet: [
    "Helmets_str",
    "Helmets_dex",
    "Helmets_int",
    "Helmets_str_dex",
    "Helmets_str_int",
    "Helmets_dex_int",
  ],
  gloves: [
    "Gloves_str",
    "Gloves_dex",
    "Gloves_int",
    "Gloves_str_dex",
    "Gloves_str_int",
    "Gloves_dex_int",
  ],
  boots: [
    "Boots_str",
    "Boots_dex",
    "Boots_int",
    "Boots_str_dex",
    "Boots_str_int",
    "Boots_dex_int",
  ],
  shield: ["Tower_Shields", "Crest_Shields", "Targes", "Bucklers"],
  focus: ["Foci"],
  amulet: ["Amulets"],
  ring: ["Rings"],
  belt: ["Belts"],
  quiver: ["Quivers"],
  bow: ["Bows"],
  crossbow: ["Crossbows"],
  wand: ["Wands"],
  staff: ["Staves"],
  quarterstaff: ["Quarterstaves"],
  sceptre: ["Sceptres"],
  one_hand_melee: [
    "One_Hand_Swords",
    "One_Hand_Axes",
    "One_Hand_Maces",
    "Daggers",
    "Claws",
    "Spears",
    "Flails",
  ],
  two_hand_melee: ["Two_Hand_Swords", "Two_Hand_Axes", "Two_Hand_Maces", "Talismans"],
  trap: ["Traps"],
  jewel: ["Emerald", "Ruby", "Sapphire", "Diamond"],
  flask: ["Life_Flasks", "Mana_Flasks", "Charms"],
};

function decodeEntities(s) {
  return s
    .replaceAll("&nbsp;", " ")
    .replaceAll("&amp;", "&")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&#39;", "'")
    .replaceAll("&mdash;", "—")
    .replaceAll("&ndash;", "–");
}

function splitModLines(htmlStr) {
  return String(htmlStr || "")
    .split(/<br\s*\/?>/i)
    .map((part) => decodeEntities(part.replace(/<[^>]+>/g, "")).replace(/\s+/g, " ").trim())
    .filter(Boolean);
}

// Extracts numeric bounds `{ lo, hi, dual }` from a poe2db English mod line:
// - Single scalar: `+(10—19) to maximum Life` -> `{ lo: 10, hi: 19, dual: false }`
// - Fixed scalar:  `30% increased Movement Speed` -> `{ lo: 30, hi: 30, dual: false }`
// - Dual `X to Y` damage range (including `1 to (2—4)`):
//   `Adds (10—15) to (18—26) Physical Damage` -> `{ lo: 14, hi: 20.5, dual: true }` (average damage bounds)
function extractLineBounds(line) {
  const tokenRe = /\(\s*([0-9]+(?:\.[0-9]+)?)\s*[—–-]\s*([0-9]+(?:\.[0-9]+)?)\s*\)|(?<![a-zA-Z0-9])([0-9]+(?:\.[0-9]+)?)(?![a-zA-Z0-9])/g;
  const tokens = [];
  let m;
  while ((m = tokenRe.exec(line)) !== null) {
    if (m[1] !== undefined && m[2] !== undefined) {
      const a = Number(m[1]);
      const b = Number(m[2]);
      if (Number.isFinite(a) && Number.isFinite(b)) {
        tokens.push({ lo: Math.min(a, b), hi: Math.max(a, b), start: m.index, end: m.index + m[0].length });
      }
    } else if (m[3] !== undefined) {
      const v = Number(m[3]);
      if (Number.isFinite(v)) {
        tokens.push({ lo: v, hi: v, start: m.index, end: m.index + m[0].length });
      }
    }
  }
  if (tokens.length === 1) {
    return { lo: tokens[0].lo, hi: tokens[0].hi, dual: false };
  }
  if (tokens.length === 2) {
    const between = line.slice(tokens[0].end, tokens[1].start).trim().toLowerCase();
    if (between === "to") {
      return {
        lo: (tokens[0].lo + tokens[1].lo) / 2,
        hi: (tokens[0].hi + tokens[1].hi) / 2,
        dual: true,
      };
    }
  }
  return null;
}

// Normalizes a mod line into a language-preserving template where numbers/ranges become `#`,
// matching the Rust normalizer in `src-tauri/src/parser/poe2db.rs`.
function normalizeTemplate(line) {
  let s = line
    // Replace parenthesized ranges `(10—19)` or `(18.1-23)` with `#`
    .replace(/\(\s*[0-9]+(?:\.[0-9]+)?\s*[—–-]\s*[0-9]+(?:\.[0-9]+)?\s*\)/g, "#")
    // Replace remaining numbers with `#`
    .replace(/[0-9]+(?:\.[0-9]+)?/g, "#")
    // Remove leading/inline `+` before `#` so `+#%` and `#%` unify cleanly
    .replace(/\+#/g, "#")
    // Strip PoE 2 unscalable annotations if present
    .replace(/\s*[—–-]\s*(?:unscalable value|неизменяемое значение)\s*$/i, "")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .trim();
  // Collapse any accidental `##`
  s = s.replace(/#+/g, "#");
  return s;
}

function parseModsView(html) {
  const marker = "new ModsView(";
  const start = html.indexOf(marker);
  if (start === -1) return null;
  const jsonStart = start + marker.length;
  // Find matching closing `});`
  let depth = 0;
  let inStr = false;
  let esc = false;
  for (let i = jsonStart; i < html.length; i++) {
    const ch = html[i];
    if (inStr) {
      if (esc) esc = false;
      else if (ch === "\\") esc = true;
      else if (ch === '"') inStr = false;
      continue;
    }
    if (ch === '"') inStr = true;
    else if (ch === "{") depth++;
    else if (ch === "}") {
      depth--;
      if (depth === 0) {
        return JSON.parse(html.slice(jsonStart, i + 1));
      }
    }
  }
  return null;
}

async function fetchPage(locale, slug) {
  const url = `https://poe2db.tw/${locale}/${slug}`;
  const resp = await fetch(url, {
    headers: { "User-Agent": "PoE2-AI-Assistant-Sync/1.0" },
  });
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status} for ${url}`);
  }
  const html = await resp.text();
  return parseModsView(html);
}

async function runPool(tasks, concurrency = 6) {
  const results = new Array(tasks.length);
  let next = 0;
  async function worker() {
    while (next < tasks.length) {
      const idx = next++;
      results[idx] = await tasks[idx]();
    }
  }
  await Promise.all(Array.from({ length: Math.min(concurrency, tasks.length) }, worker));
  return results;
}

function roundClean(n) {
  return Math.round(n * 100) / 100;
}

async function main() {
  // Unique pages across all slots
  const uniqueSlugs = [...new Set(Object.values(SLOT_PAGES).flat())];
  console.log(`Fetching ${uniqueSlugs.length} poe2db pages x ${LOCALES.length} locales...`);

  const cache = new Map(); // `${locale}:${slug}` -> ModsView
  const tasks = [];
  for (const locale of LOCALES) {
    for (const slug of uniqueSlugs) {
      tasks.push(async () => {
        try {
          const mv = await fetchPage(locale, slug);
          if (mv?.normal) {
            cache.set(`${locale}:${slug}`, mv.normal);
          }
        } catch (err) {
          console.warn(`WARN: ${locale}/${slug}: ${err.message}`);
        }
      });
    }
  }
  await runPool(tasks, 6);
  console.log(`Fetched ${cache.size}/${tasks.length} pages successfully.`);

  // Assign canonical integer IDs to (family, lineIdx, isHybrid) using US as anchor,
  // and map every locale's normalized template text -> canonical ID.
  // Key for canonical stat: `${family}|${isHybrid ? "H" : "S"}|${lineIdx}|${usTemplate}`
  const templateToId = new Map(); // normalizedTemplate (any locale) -> statId
  const idToMeta = []; // statId -> { family, hybrid, usTemplate }
  const keyToId = new Map();

  // Per-slot stats: slot -> Map<statId, { min, max, t1Ilvl, levels: Set, side }>
  const slotStats = {};
  // Per-exact-page crafting weight pools (for accurate 1-step Exalt/Omen probabilities):
  // poolFamilies: unique ModFamily names, pools: { slugLower: [[famIdx, side("P"|"S"), [[ilvl, weight, hi], ...]], ...] }
  const poolFamilyToIdx = new Map();
  const poolFamilies = [];
  const poolsObj = {};
  const getPoolFamilyIdx = (fam) => {
    let idx = poolFamilyToIdx.get(fam);
    if (idx === undefined) {
      idx = poolFamilies.length;
      poolFamilyToIdx.set(fam, idx);
      poolFamilies.push(fam);
    }
    return idx;
  };

  function getOrCreateStatId(canonicalKey, family, isHybrid, usTemplate) {
    let id = keyToId.get(canonicalKey);
    if (id === undefined) {
      id = idToMeta.length;
      keyToId.set(canonicalKey, id);
      idToMeta.push({ family, hybrid: isHybrid, us: usTemplate });
    }
    return id;
  }

  for (const [slot, slugs] of Object.entries(SLOT_PAGES)) {
    const slotMap = new Map();
    slotStats[slot] = slotMap;

    for (const slug of slugs) {
      const usMods = cache.get(`us:${slug}`) || [];
      const ruMods = cache.get(`ru:${slug}`) || [];
      const slugKey = slug.toLowerCase();
      // Collect per-slug weight pool grouped by (family, side) so Armour/Evasion/ES bases stay strictly separate
      const slugPoolMap = new Map();
      // Align RU mods by `(ModGenerationTypeID, Level, ModFamilyList.join(','), localIdx)`
      const buildOrderKey = (m) =>
        `${m.ModGenerationTypeID}|${m.Level}|${(m.ModFamilyList || []).join(",")}`;
      const ruBuckets = new Map();
      for (const m of ruMods) {
        const k = buildOrderKey(m);
        if (!ruBuckets.has(k)) ruBuckets.set(k, []);
        ruBuckets.get(k).push(m);
      }
      const usSeen = new Map();

      for (const m of usMods) {
        const side = m.ModGenerationTypeID === "1" ? "P" : m.ModGenerationTypeID === "2" ? "S" : null;
        if (!side) continue;
        const family = (m.ModFamilyList && m.ModFamilyList[0]) || "Unknown";
        const level = Number(m.Level) || 1;
        const k = buildOrderKey(m);
        const occ = usSeen.get(k) || 0;
        usSeen.set(k, occ + 1);
        const ruMatch = (ruBuckets.get(k) || [])[occ] || null;

        const usLines = splitModLines(m.str);
        const ruLines = ruMatch ? splitModLines(ruMatch.str) : [];
        const isHybrid = usLines.length > 1;
        const dropWeight = Number(m.DropChance) || 0;
        if (dropWeight > 0 && usLines.length > 0) {
          const firstBounds = extractLineBounds(usLines[0]);
          const hiVal = firstBounds ? roundClean(firstBounds.hi) : 0;
          const famIdx = getPoolFamilyIdx(family);
          const pk = `${famIdx}:${side}`;
          let arr = slugPoolMap.get(pk);
          if (!arr) {
            arr = { famIdx, side, tiers: [] };
            slugPoolMap.set(pk, arr);
          }
          arr.tiers.push([level, dropWeight, hiVal]);
        }

        for (let li = 0; li < usLines.length; li++) {
          const usLine = usLines[li];
          const usTpl = normalizeTemplate(usLine);
          if (!usTpl || usTpl === "#") continue;

          // Use `(isHybrid, usTpl)` as the canonical stat key so the same stat template
          // across different families (e.g. Life on pure vs hybrid) stays separated by `isHybrid`,
          // while identical templates share one ID across slots.
          const canonicalKey = `${isHybrid ? "H" : "S"}|${usTpl}`;
          const statId = getOrCreateStatId(canonicalKey, family, isHybrid, usTpl);

          // Register EN template (prefer single-line over hybrid if same text collides)
          const tplKeyEn = `${isHybrid ? "h:" : ""}${usTpl}`;
          if (!templateToId.has(tplKeyEn)) {
            templateToId.set(tplKeyEn, statId);
          }

          if (ruLines.length === usLines.length && ruLines[li]) {
            const ruTpl = normalizeTemplate(ruLines[li]);
            if (ruTpl && ruTpl !== "#") {
              const tplKeyRu = `${isHybrid ? "h:" : ""}${ruTpl}`;
              if (!templateToId.has(tplKeyRu)) {
                templateToId.set(tplKeyRu, statId);
              }
            }
          }

          const bounds = extractLineBounds(usLine);
          let entry = slotMap.get(statId);
          if (!entry) {
            entry = {
              min: bounds ? bounds.lo : null,
              max: bounds ? bounds.hi : null,
              dual: bounds ? bounds.dual : false,
              t1Ilvl: level,
              tierKeys: new Set(),
              tierSpans: new Map(),
              side,
            };
            slotMap.set(statId, entry);
          }
          const spanKey = bounds ? `${roundClean(bounds.lo)}-${roundClean(bounds.hi)}` : usLine;
          entry.tierKeys.add(`${level}:${spanKey}`);
          if (level > entry.t1Ilvl) entry.t1Ilvl = level;
          if (bounds) {
            if (bounds.dual) entry.dual = true;
            entry.min = entry.min === null ? bounds.lo : Math.min(entry.min, bounds.lo);
            entry.max = entry.max === null ? bounds.hi : Math.max(entry.max, bounds.hi);
            const prevSpan = entry.tierSpans.get(spanKey);
            if (!prevSpan || level < prevSpan[2]) {
              entry.tierSpans.set(spanKey, [roundClean(bounds.lo), roundClean(bounds.hi), level]);
            }
          }
        }
      }
      if (slugPoolMap.size > 0 && !poolsObj[slugKey]) {
        const entries = [];
        for (const p of slugPoolMap.values()) {
          p.tiers.sort((a, b) => a[0] - b[0] || a[2] - b[2]);
          entries.push([p.famIdx, p.side, p.tiers]);
        }
        entries.sort((a, b) => a[0] - b[0]);
        poolsObj[slugKey] = entries;
      }
    }
  }

  // Serialize compactly:
  // - templates: { "h?normalized_text": statId }
  // - families:  [ familyName, ... ] indexed by statId
  // - labels:    [ usTemplate, ... ] indexed by statId (compact English label for AI slot-meta hints)
  // - slots:     { slotName: { [statId]: [min, max, t1_ilvl, tiers, side] } }
  const templatesObj = Object.fromEntries(
    [...templateToId.entries()].sort((a, b) => a[0].localeCompare(b[0]))
  );
  const familiesArr = idToMeta.map((m) => m.family);
  const slotsObj = {};
  let totalSlotEntries = 0;

  function computeTierBands(entry) {
    if (entry.min === null || entry.max === null || entry.max <= entry.min) return [];
    const spans = [...entry.tierSpans.values()].sort(
      (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]
    );
    if (spans.length < 2) return [];
    const cleaned = [];
    for (const cur of spans) {
      if (cleaned.length === 0) {
        cleaned.push([...cur]);
        continue;
      }
      const prev = cleaned[cleaned.length - 1];
      // Skip duplicate or subsumed overlapping tiers from sibling weapon bases
      if (cur[0] <= prev[0] && cur[1] <= prev[1]) continue;
      if (cur[0] === prev[0] && cur[1] > prev[1]) {
        prev[1] = cur[1];
        prev[2] = Math.min(prev[2], cur[2]);
        continue;
      }
      cleaned.push([...cur]);
    }
    return cleaned.length >= 2 ? cleaned : [];
  }

  for (const [slot, slotMap] of Object.entries(slotStats)) {
    const obj = {};
    for (const [statId, e] of [...slotMap.entries()].sort((a, b) => a[0] - b[0])) {
      const bands = computeTierBands(e);
      const row = [
        e.min !== null ? roundClean(e.min) : null,
        e.max !== null ? roundClean(e.max) : null,
        e.t1Ilvl,
        e.tierKeys.size,
        e.side,
        e.dual ? 1 : 0,
      ];
      if (bands.length > 0) row.push(bands);
      obj[statId] = row;
      totalSlotEntries++;
    }
    slotsObj[slot] = obj;
  }

  const output = {
    source: "poe2db.tw",
    generated_at: new Date().toISOString().slice(0, 10),
    locales: LOCALES,
    families: familiesArr,
    templates: templatesObj,
    slots: slotsObj,
    pool_families: poolFamilies,
    pools: poolsObj,
  };

  fs.mkdirSync(path.dirname(OUT_PATH), { recursive: true });
  const jsonStr = JSON.stringify(output);
  fs.writeFileSync(OUT_PATH, jsonStr, "utf8");
  const kb = (Buffer.byteLength(jsonStr, "utf8") / 1024).toFixed(1);
  console.log(
    `Wrote ${OUT_PATH}\n` +
      `  Size: ${kb} KB\n` +
      `  Unique stats: ${idToMeta.length}\n` +
      `  Templates (EN+RU): ${templateToId.size}\n` +
      `  Slots: ${Object.keys(slotsObj).length}, total slot-mod entries: ${totalSlotEntries}\n` +
      `  Weight pools: ${Object.keys(poolsObj).length}, pool families: ${poolFamilies.length}`
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
