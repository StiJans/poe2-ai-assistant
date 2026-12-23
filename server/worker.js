// Cloudflare Worker for PoE2 AI Assistant:
// - GET  /latest.json        Proxies GitHub Releases latest.json and counts anonymous daily active checks
// - POST /v1/flag            Forwards user-flagged items (Flag button) to Telegram and stores recent items in KV
// - POST /v1/anomaly         Collects anonymous deduplicated parser/scoring anomalies into KV
// - POST /v1/ai              Rate-limited free Cloud AI item evaluation via OpenRouter / Workers AI (50/day, 5/min)
// - GET  /v1/anomalies       Reads collected anomalies for a date (Bearer ADMIN_TOKEN)
// - GET  /v1/stats           Returns daily stats summary (Bearer ADMIN_TOKEN)
// - GET  /v1/admin/overview  Returns multi-day dashboard metrics & breakdowns (Bearer ADMIN_TOKEN)
// - GET  /v1/admin/flags     Returns saved flagged items for a date (Bearer ADMIN_TOKEN)
// - GET  /admin              Serves optional private dashboard HTML stored in STATS_KV (key: admin_ui_html)

const MAX_FLAG_BYTES = 12_000;
const MAX_AI_BYTES = 6_000;
const RATE_LIMIT_FLAGS_PER_HOUR = 20;
const RATE_LIMIT_ANOMALIES_PER_HOUR = 30;
const MAX_ANOMALIES_PER_DAY = 200;
const MAX_FLAGS_PER_DAY = 60;
const CLOUD_AI_PER_MIN = 5;
const CLOUD_AI_PER_DAY = 50;
const CLOUD_AI_GLOBAL_DAILY_CAP = 1500;
const CF_NEURONS_FREE_DAILY = 10_000;
const KV_WRITES_FREE_DAILY = 1000;

const STATS_TTL_SEC = 60 * 60 * 24 * 60; // 60 days
const ITEMS_TTL_SEC = 60 * 60 * 24 * 30; // 30 days
const ADMIN_FAIL_MAX = 5;
const ADMIN_FAIL_TTL_SEC = 900; // 15 min
const ADMIN_UI_KV_KEY = "admin_ui_html";
const MAX_MAP_KEYS = 24;

// Approximate pricing (USD per 1M tokens) for OpenRouter fallback estimation when usage.cost is absent
const OR_MODEL_RATES = {
  "google/gemini-3.5-flash-lite": { inPer1M: 0.10, outPer1M: 0.40 },
  "deepseek/deepseek-chat-v3.1": { inPer1M: 0.25, outPer1M: 0.85 },
  "openai/gpt-4o-mini": { inPer1M: 0.15, outPer1M: 0.60 },
};

// Approximate Cloudflare Workers AI neuron rates per 1M tokens
const CF_MODEL_NEURONS = {
  "mistral-small-3.1-24b-instruct": { inPer1M: 31_876, outPer1M: 50_488 },
  "llama-4-scout-17b-16e-instruct": { inPer1M: 24_545, outPer1M: 77_273 },
  "llama-3.3-70b-instruct-fp8-fast": { inPer1M: 26_668, outPer1M: 204_805 },
};

// Lightweight per-isolate in-memory rate limit maps (0 KV writes)
const memAiBurst = new Map();
const memAnomalyRl = new Map();

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);

    if (request.method === "GET" && (url.pathname === "/latest.json" || url.pathname === "/v1/latest.json")) {
      return handleLatestJson(request, env, ctx);
    }

    if (request.method === "POST" && url.pathname === "/v1/flag") {
      return handleFlag(request, env);
    }

    if (request.method === "POST" && url.pathname === "/v1/anomaly") {
      return handleAnomaly(request, env);
    }

    if (request.method === "POST" && url.pathname === "/v1/ai") {
      return handleCloudAi(request, env);
    }

    if (request.method === "GET" && url.pathname === "/v1/anomalies") {
      return handleListAnomalies(request, env);
    }

    if (request.method === "GET" && url.pathname === "/v1/stats") {
      return handleStats(request, env);
    }

    if (request.method === "GET" && url.pathname === "/v1/admin/overview") {
      return handleAdminOverview(request, env);
    }

    if (request.method === "GET" && url.pathname === "/v1/admin/flags") {
      return handleListFlags(request, env);
    }

    if (request.method === "GET" && (url.pathname === "/admin" || url.pathname === "/admin/")) {
      return handleAdminPage(env);
    }

    if (request.method === "GET" && url.pathname === "/health") {
      return json({ ok: true });
    }

    return json({ error: "not found" }, 404);
  },
};

async function handleLatestJson(request, env, ctx) {
  const repo = env.GITHUB_REPO;
  if (!repo || repo.includes("OWNER")) {
    return json({ error: "GITHUB_REPO is not configured" }, 503);
  }

  // Record anonymous daily unique check asynchronously (salted hash only, no raw IP stored)
  if (env.STATS_KV) {
    ctx.waitUntil(recordDailyCheck(request, env));
  }

  const upstream = `https://github.com/${repo}/releases/latest/download/latest.json`;
  const resp = await fetch(upstream, {
    headers: { "User-Agent": "poe2-ai-assistant-updater-proxy/1.0" },
    cf: { cacheTtl: 300, cacheEverything: true },
  });

  if (!resp.ok) {
    return new Response(resp.status === 404 ? "No release published yet" : "Upstream error", {
      status: resp.status,
    });
  }

  const body = await resp.text();
  return new Response(body, {
    status: 200,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "public, max-age=300",
    },
  });
}

async function handleFlag(request, env) {
  const contentLen = Number(request.headers.get("content-length") || "0");
  if (contentLen > MAX_FLAG_BYTES) {
    return json({ error: "payload too large" }, 413);
  }

  const rawBody = await request.text();
  if (rawBody.length > MAX_FLAG_BYTES) {
    return json({ error: "payload too large" }, 413);
  }

  let data;
  try {
    data = JSON.parse(rawBody);
  } catch {
    return json({ error: "invalid json" }, 400);
  }

  if (!data || typeof data.raw_clipboard !== "string" || !data.raw_clipboard.trim()) {
    return json({ error: "missing raw_clipboard" }, 400);
  }

  // Per-IP hourly rate limit using hashed key
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  if (env.STATS_KV) {
    const hourKey = `rl:${new Date().toISOString().slice(0, 13)}:${await shortHash(ip, env.HASH_SALT || "poe2")}`;
    const cur = Number((await env.STATS_KV.get(hourKey)) || "0");
    if (cur >= RATE_LIMIT_FLAGS_PER_HOUR) {
      return json({ error: "rate limit exceeded" }, 429);
    }
    await env.STATS_KV.put(hourKey, String(cur + 1), { expirationTtl: 7200 });

    const today = todayUtc();
    const version = parseVersion(data.app_version);
    const locale = parseLang(data.locale);

    // Save structured flag item for admin review (30d TTL)
    const itemsKey = `flags_items:${today}`;
    let items = [];
    try {
      const raw = await env.STATS_KV.get(itemsKey);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) items = parsed;
      }
    } catch {
      items = [];
    }

    if (items.length < MAX_FLAGS_PER_DAY) {
      const safeTradeUrl =
        typeof data.trade_url === "string" && /^https:\/\/(www\.)?pathofexile\.com\//.test(data.trade_url.trim())
          ? data.trade_url.trim().slice(0, 400)
          : null;

      items.push({
        ts: typeof data.ts === "string" && data.ts.length <= 40 ? data.ts : new Date().toISOString(),
        app_version: version || String(data.app_version || "?").slice(0, 20),
        locale: locale || String(data.locale || "?").slice(0, 8),
        league: String(data.league || "").slice(0, 60),
        item_name: String(data.item_name || "Unknown").slice(0, 140),
        base_type: String(data.base_type || "").slice(0, 100),
        item_class: String(data.item_class || "").slice(0, 80),
        rarity: String(data.rarity || "").slice(0, 30),
        verdict_action: String(data.verdict_action || "?").slice(0, 30),
        score: typeof data.score === "number" && Number.isFinite(data.score) ? data.score : null,
        engine: String(data.engine || "").slice(0, 80),
        price_info: data.price_info ? String(data.price_info).slice(0, 220) : null,
        trade_url: safeTradeUrl,
        breakdown: data.breakdown ? String(data.breakdown).slice(0, 400) : null,
        summary: data.summary ? String(data.summary).slice(0, 350) : null,
        raw_clipboard: String(data.raw_clipboard).trim().slice(0, 2500),
      });

      await env.STATS_KV.put(itemsKey, JSON.stringify(items), { expirationTtl: ITEMS_TTL_SEC });
    }

    await updateDailyStats(env, today, (stats) => {
      stats.flags += 1;
      if (locale) bumpMap(stats.langs, locale, 1);
      if (version) bumpMap(stats.versions, version, 1);
    });
  }

  if (env.TELEGRAM_BOT_TOKEN && env.TELEGRAM_CHAT_ID) {
    const scoreStr = data.score !== null && data.score !== undefined ? ` (${data.score}/100)` : "";
    const engineStr = data.engine ? ` · ${escHtml(String(data.engine).slice(0, 60))}` : "";
    const tradeLink =
      data.trade_url && /^https:\/\//.test(String(data.trade_url))
        ? ` · <a href="${escHtml(String(data.trade_url))}">Trade</a>`
        : "";
    const header = [
      `<b>Flag</b> · v${escHtml(data.app_version || "?")} · ${escHtml(data.locale || "?")} · ${escHtml(data.league || "")}`,
      `<b>${escHtml(data.item_name || "Unknown")}</b> (${escHtml(data.item_class || "")} / ${escHtml(data.rarity || "")})`,
      `Verdict: <code>${escHtml(data.verdict_action || "?")}${escHtml(scoreStr)}</code>${engineStr}`,
      data.price_info ? `Price: <b>${escHtml(String(data.price_info).slice(0, 220))}</b>${tradeLink}` : "",
      data.breakdown ? `Score: <code>${escHtml(String(data.breakdown).slice(0, 350))}</code>` : "",
      data.summary ? escHtml(String(data.summary).slice(0, 300)) : "",
    ]
      .filter(Boolean)
      .join("\n");

    const clip = escHtml(String(data.raw_clipboard).trim().slice(0, 2300));
    const text = `${header}\n\n<pre>${clip}</pre>`;

    const botToken = String(env.TELEGRAM_BOT_TOKEN).trim().replace(/^bot/i, "");
    const chatId = String(env.TELEGRAM_CHAT_ID).trim();
    const tgResp = await fetch(`https://api.telegram.org/bot${botToken}/sendMessage`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        chat_id: chatId,
        text,
        parse_mode: "HTML",
        disable_web_page_preview: true,
      }),
    });
    if (!tgResp.ok) {
      const errBody = await tgResp.text().catch(() => "");
      console.error("Telegram sendMessage failed:", tgResp.status, errBody.slice(0, 200));
    }
  }

  return json({ ok: true });
}

async function handleAnomaly(request, env) {
  const rawBody = await request.text();
  if (rawBody.length > MAX_FLAG_BYTES) {
    return json({ error: "payload too large" }, 413);
  }
  let payload;
  try {
    payload = JSON.parse(rawBody);
  } catch {
    return json({ error: "invalid json" }, 400);
  }
  if (!payload || typeof payload.anomaly_kind !== "string" || !payload.anomaly_kind.trim()) {
    return json({ error: "missing anomaly_kind" }, 400);
  }
  if (!env.STATS_KV) {
    return json({ ok: true });
  }

  // Per-IP hourly rate limit in isolate memory (0 KV writes; daily list cap protects KV)
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const ipHash = await shortHash(ip, env.HASH_SALT || "poe2");
  const hourBucket = new Date().toISOString().slice(0, 13);
  if (!checkMemRateLimit(memAnomalyRl, `${hourBucket}:${ipHash}`, RATE_LIMIT_ANOMALIES_PER_HOUR)) {
    return json({ error: "rate limit exceeded" }, 429);
  }

  const today = todayUtc();
  const listKey = `anomalies:${today}`;
  let existing = [];
  try {
    const raw = await env.STATS_KV.get(listKey);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) existing = parsed;
    }
  } catch {
    existing = [];
  }

  const kind = String(payload.anomaly_kind).trim().slice(0, 60);
  const version = parseVersion(payload.app_version);

  if (existing.length < MAX_ANOMALIES_PER_DAY) {
    existing.push({
      ts: payload.ts || new Date().toISOString(),
      app_version: version || String(payload.app_version || "?").slice(0, 20),
      anomaly_kind: kind,
      data: payload.data || {},
    });
    await env.STATS_KV.put(listKey, JSON.stringify(existing), {
      expirationTtl: ITEMS_TTL_SEC,
    });

    await updateDailyStats(env, today, (stats) => {
      stats.anomalies = existing.length;
      bumpMap(stats.anomaly_kinds, kind, 1);
      if (version) bumpMap(stats.versions, version, 1);
    });
  }

  return json({ ok: true });
}

async function handleListAnomalies(request, env) {
  const auth = await verifyAdminAuth(request, env);
  if (!auth.ok) return auth.response;
  if (!env.STATS_KV) {
    return adminJson({ error: "STATS_KV not bound" }, 500);
  }
  const url = new URL(request.url);
  const date = parseDateParam(url.searchParams.get("date")) || todayUtc();
  const raw = await env.STATS_KV.get(`anomalies:${date}`);
  let items = [];
  try {
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) items = parsed;
    }
  } catch {
    items = [];
  }
  return adminJson({ date, count: items.length, items });
}

async function handleListFlags(request, env) {
  const auth = await verifyAdminAuth(request, env);
  if (!auth.ok) return auth.response;
  if (!env.STATS_KV) {
    return adminJson({ error: "STATS_KV not bound" }, 500);
  }
  const url = new URL(request.url);
  const date = parseDateParam(url.searchParams.get("date")) || todayUtc();
  const raw = await env.STATS_KV.get(`flags_items:${date}`);
  let items = [];
  try {
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) items = parsed;
    }
  } catch {
    items = [];
  }
  return adminJson({ date, count: items.length, items });
}

async function handleCloudAi(request, env) {
  const apiKey = String(env.OPENROUTER_API_KEY || "").trim();
  if (!apiKey && !env.AI) {
    return json(
      {
        error: "cloud_ai_unavailable",
        message: "Cloud AI is not configured on this server. Add your own API key in Settings.",
      },
      503
    );
  }

  const rawBody = await request.text();
  if (rawBody.length > MAX_AI_BYTES) {
    return json({ error: "payload too large" }, 413);
  }

  let body;
  try {
    body = JSON.parse(rawBody);
  } catch {
    return json({ error: "invalid json" }, 400);
  }

  const itemContext = typeof body?.item_context === "string" ? body.item_context.trim() : "";
  if (!itemContext || itemContext.length < 20 || !itemContext.includes("Item:")) {
    return json({ error: "invalid item_context" }, 400);
  }
  const lang = body.lang === "ru" ? "ru" : "en";
  const minExalted = Number(body.min_exalted) >= 0 ? Number(body.min_exalted) : 5;
  const clientVersion = parseVersion(body.app_version) || extractVersionFromRequest(request);

  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const today = todayUtc();
  const currentMinute = new Date().toISOString().slice(0, 16);
  let remainingToday = CLOUD_AI_PER_DAY;
  let ipHash = "";
  let dayState = { d: 0, m: currentMinute, mc: 0 };

  if (env.STATS_KV) {
    ipHash = await shortHash(ip, env.HASH_SALT || "poe2");

    // 1. Per-IP burst & daily quota (combined in a single KV key + isolate memory guard)
    const dayKey = `aiday:${today}:${ipHash}`;
    const [rawDay, todayStats] = await Promise.all([
      env.STATS_KV.get(dayKey),
      loadDailyStats(env, today),
    ]);
    dayState = parseAiDayState(rawDay, currentMinute);

    const memBurstKey = `${currentMinute}:${ipHash}`;
    const memHits = memAiBurst.get(memBurstKey) || 0;
    const effectiveMinHits = Math.max(dayState.m === currentMinute ? dayState.mc : 0, memHits);

    if (effectiveMinHits >= CLOUD_AI_PER_MIN) {
      return json(
        {
          error: "burst_limit",
          retry_after: 30,
          message:
            lang === "ru"
              ? `Слишком частые запросы AI (макс. ${CLOUD_AI_PER_MIN}/мин): подождите 30 сек.`
              : `Too many AI requests (max ${CLOUD_AI_PER_MIN}/min): wait 30s.`,
        },
        429
      );
    }

    if (dayState.d >= CLOUD_AI_PER_DAY) {
      return json(
        {
          error: "daily_limit",
          remaining_today: 0,
          daily_limit: CLOUD_AI_PER_DAY,
          message:
            lang === "ru"
              ? `Дневной лимит бесплатного AI (${CLOUD_AI_PER_DAY}/день) исчерпан. Подключите свой ключ в Настройках или приходите завтра.`
              : `Free daily AI quota (${CLOUD_AI_PER_DAY}/day) reached. Add your own API key in Settings or try tomorrow.`,
        },
        429
      );
    }

    if (todayStats.ai_total >= CLOUD_AI_GLOBAL_DAILY_CAP) {
      return json(
        {
          error: "global_cap",
          message:
            lang === "ru"
              ? "Дневной лимит бесплатного Cloud AI временно исчерпан. Подключите свой ключ в Настройках."
              : "Free Cloud AI daily pool is temporarily exhausted. Add your own API key in Settings.",
        },
        503
      );
    }

    // Track burst in isolate memory immediately (0 KV writes)
    bumpMemCounter(memAiBurst, memBurstKey, effectiveMinHits + 1);
    remainingToday = Math.max(0, CLOUD_AI_PER_DAY - (dayState.d + 1));
  }

  const primaryModel = String(env.CLOUD_AI_MODEL || "google/gemini-3.5-flash-lite").trim();
  const fallbackModels = [
    primaryModel,
    "deepseek/deepseek-chat-v3.1",
    "openai/gpt-4o-mini",
  ].filter((m, i, arr) => m && arr.indexOf(m) === i);

  const langInstruction =
    lang === "ru"
      ? "Respond strictly in concise Russian (PoE 2 terms allowed: экзы, дивайны, префикс, суффикс, крафт, омен)."
      : "Respond strictly in concise English.";

  const systemPrompt =
    "You are a strict, veteran Path of Exile 2 trade & crafting assistant inside a compact in-game overlay.\n" +
    "POE 2 RULES:\n" +
    "1. NEVER invent exact currency prices. Cite market numbers ONLY if provided in `Verified Market Price` or `Live Trade Estimate`.\n" +
    "2. Tier numbering: T1 is BEST, higher numbers are lower tiers. Judge by ACTUAL STAT VALUES (Life, Res, DPS, Spirit, +Skills, MS), NOT tier number alone — Life/Armour/Damage have 10+ tiers so T4-T5 (+100 Life, 28% Res) are still solid rolls.\n" +
    "3. NO Crafting Bench exists in PoE 2 — never suggest 'adding a crafted mod'. Crafting uses Exalted Orbs, Omens, Essences, Chaos, Vaal, Runes/Soul Cores.\n" +
    "4. Attack weapons at ilvl 65+ with low DPS (<150 tDPS 1H / <260 tDPS 2H) and weak stats are `trash` — never `sell` or `craft`.\n" +
    "5. Action rules (anchor on `Local Heuristic Baseline`, `Verified Market Price`, and `Live Trade Estimate`): `sell` = strong tradeable endgame item (Grade A/S at ilvl 65+, or verified/trade price >= min threshold); `keep` = usable self-use/leveling gear (Grade B or low ilvl) not worth trading; `craft` = clean ilvl 65+ rare/magic base with strong rolls AND open slots worth an Exalt/Omen; `trash` = weak rolls/base or cheap commodity. Never mark Grade A/S (score >= 65) as `trash` without a fatal flaw. NEVER output `craft` for Unique or Corrupted items; set `craft_advice` to `null` for `trash`, Unique, Corrupted, or full 0P/0S items.\n" +
    `6. HARD MARKET RULE: If \`Verified Market Price\` or \`Live Trade Estimate\` is present and BELOW ${minExalted.toFixed(1)} Exalted (with no Vaal overroll), NEVER output \`sell\` — output \`trash\` (or \`keep\` only if useful for leveling). If NO market/trade price is provided, NEVER mention the ${minExalted.toFixed(1)} ex threshold in \`summary\`.\n` +
    "7. WAYSTONES (Maps): When Class is Waystones / Путевые камни, evaluate map danger vs loot juice (Rarity/Pack/Maps/Revives), NOT gear prefixes/suffixes or crafting. Use `keep` for runnable maps, `sell` only for high-tier juiced T15+ maps, and `trash` for rippy/dangerous maps (e.g. -max res, less recovery, pen, stacked extra damage). Set `craft_advice` to `null`.\n" +
    `8. Write 1-2 complete, natural sentences (up to ~170 chars, NEVER cut off mid-word) in \`summary\` matching your \`action\`: for \`trash\`, state clearly what is weak or missing (never praise a trash item as "good"); NEVER praise dead/junk mods (reduced Attribute Requirements, Thorns, Light Radius, reduced Poison/Bleed Duration). NEVER contradict \`Open Affixes\` (if 0 Prefixes, NEVER say "add a prefix"; Chaos Res is a Suffix). Keep \`craft_advice\` as JSON \`null\` (never the string "null") unless giving a concrete valid tip. ${langInstruction}\n` +
    '9. Output ONLY raw JSON (no markdown fences):\n{"action":"trash"|"sell"|"craft"|"keep","summary":"...","craft_advice":null|"...","key_mods":["..."],"estimated_tier":"vendor"|"low"|"mid"|"high"|"chase"}';

  const userContent = itemContext.slice(0, 3500);
  let lastStatus = 502;
  let chosenModel = primaryModel;
  let provider = "openrouter";
  let content = null;
  let inTokens = 0;
  let outTokens = 0;
  let exactCostUsd = null;

  if (apiKey) {
    for (const candidate of fallbackModels) {
      const upstreamResp = await fetch("https://openrouter.ai/api/v1/chat/completions", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${apiKey}`,
          "Content-Type": "application/json",
          "User-Agent": "PoE2-AI-Assistant-Worker/1.0",
          "HTTP-Referer": "https://github.com/StiJans/poe2-ai-assistant",
          "X-Title": "PoE2 AI Assistant",
        },
        body: JSON.stringify({
          model: candidate,
          messages: [
            { role: "system", content: systemPrompt },
            { role: "user", content: userContent },
          ],
          temperature: 0.0,
          max_tokens: 700,
        }),
      });

      if (upstreamResp.ok) {
        const data = await upstreamResp.json();
        const text = data?.choices?.[0]?.message?.content;
        if (typeof text === "string" && text.trim()) {
          content = text;
          chosenModel = candidate;
          provider = "openrouter";
          inTokens = Number(data?.usage?.prompt_tokens) || estimateTokens(systemPrompt + userContent);
          outTokens = Number(data?.usage?.completion_tokens) || estimateTokens(text);
          if (typeof data?.usage?.cost === "number" && Number.isFinite(data.usage.cost) && data.usage.cost >= 0) {
            exactCostUsd = data.usage.cost;
          }
          break;
        }
        lastStatus = 502;
        continue;
      }

      lastStatus = upstreamResp.status;
      const errText = await upstreamResp.text().catch(() => "");
      console.error(`OpenRouter /v1/ai (${candidate}) failed:`, lastStatus, errText.slice(0, 260));

      // OpenRouter WAF policy block (e.g. geo-blocked edge PoP) affects all OpenRouter models — jump straight to Workers AI
      if (lastStatus === 403 && errText.includes("security policy")) {
        break;
      }
      if (lastStatus === 401 || lastStatus === 402) {
        break;
      }
    }
  }

  // Native Cloudflare Workers AI fallback (zero geo-blocks, works for RU/CIS without VPN)
  if (!content && env.AI) {
    const cfModels = [
      { id: "@cf/mistralai/mistral-small-3.1-24b-instruct", extra: { max_tokens: 700 } },
      { id: "@cf/meta/llama-4-scout-17b-16e-instruct", extra: { max_tokens: 700 } },
      { id: "@cf/meta/llama-3.3-70b-instruct-fp8-fast", extra: { max_tokens: 700 } },
    ];
    for (const cfModel of cfModels) {
      try {
        const aiRes = await env.AI.run(cfModel.id, {
          messages: [
            { role: "system", content: systemPrompt },
            { role: "user", content: userContent },
          ],
          temperature: 0.0,
          ...cfModel.extra,
        });
        const raw = aiRes?.response ?? aiRes?.choices?.[0]?.message?.content ?? null;
        if (typeof raw === "string" && raw.trim()) {
          content = raw;
          chosenModel = cfModel.id.split("/").pop() || cfModel.id;
          provider = "workers_ai";
          inTokens = Number(aiRes?.usage?.prompt_tokens) || estimateTokens(systemPrompt + userContent);
          outTokens = Number(aiRes?.usage?.completion_tokens) || estimateTokens(raw);
          break;
        } else if (raw && typeof raw === "object") {
          content = JSON.stringify(raw);
          chosenModel = cfModel.id.split("/").pop() || cfModel.id;
          provider = "workers_ai";
          inTokens = Number(aiRes?.usage?.prompt_tokens) || estimateTokens(systemPrompt + userContent);
          outTokens = Number(aiRes?.usage?.completion_tokens) || estimateTokens(content);
          break;
        }
      } catch (err) {
        console.error(`Workers AI (${cfModel.id}) failed:`, String(err).slice(0, 240));
      }
    }
  }

  if (!content) {
    return json(
      {
        error: `cloud_ai_${lastStatus}`,
        message:
          lang === "ru"
            ? "Бесплатный Cloud AI временно недоступен. Подключите свой API-ключ в Настройках."
            : "Free Cloud AI is temporarily unavailable. Add your own API key in Settings.",
      },
      503
    );
  }

  // Sanitize stringified "null"/"none" craft_advice from smaller models before returning to clients.
  try {
    const start = content.indexOf("{");
    const end = content.lastIndexOf("}");
    if (start >= 0 && end > start) {
      const parsed = JSON.parse(content.slice(start, end + 1));
      if (parsed && typeof parsed.craft_advice === "string") {
        const low = parsed.craft_advice.trim().toLowerCase();
        if (!low || low === "null" || low === "none" || low === "n/a" || low === "-") {
          parsed.craft_advice = null;
          content = JSON.stringify(parsed);
        }
      }
    }
  } catch {
    // Keep original content for client-side extraction if model returned non-strict JSON.
  }

  // Persist user quota + aggregated daily stats (only 2 KV writes total per successful AI call)
  if (env.STATS_KV) {
    const dayKey = `aiday:${today}:${ipHash}`;
    const nextDay = dayState.d + 1;
    const nextMinCount = dayState.m === currentMinute ? dayState.mc + 1 : 1;
    const nextState = { d: nextDay, m: currentMinute, mc: nextMinCount };

    const callCostUsd =
      provider === "openrouter"
        ? exactCostUsd !== null
          ? exactCostUsd
          : estimateOpenRouterCost(chosenModel, inTokens, outTokens)
        : 0;
    const callNeurons =
      provider === "workers_ai" ? estimateCfNeurons(chosenModel, inTokens, outTokens) : 0;

    await Promise.all([
      env.STATS_KV.put(dayKey, JSON.stringify(nextState), { expirationTtl: 60 * 60 * 48 }),
      updateDailyStats(env, today, (stats) => {
        stats.ai_total += 1;
        if (provider === "openrouter") {
          stats.ai_or += 1;
          stats.or_in_tok += inTokens;
          stats.or_out_tok += outTokens;
          stats.or_cost_usd = roundUsd(stats.or_cost_usd + callCostUsd);
        } else {
          stats.ai_cf += 1;
          stats.cf_in_tok += inTokens;
          stats.cf_out_tok += outTokens;
          stats.cf_neurons = Math.round(stats.cf_neurons + callNeurons);
        }
        bumpMap(stats.ai_models, chosenModel, 1);
        bumpMap(stats.langs, lang, 1);
        if (clientVersion) bumpMap(stats.versions, clientVersion, 1);
      }),
    ]);

    remainingToday = Math.max(0, CLOUD_AI_PER_DAY - nextDay);
  }

  return json({
    content,
    model: chosenModel,
    remaining_today: remainingToday,
    daily_limit: CLOUD_AI_PER_DAY,
  });
}

async function handleStats(request, env) {
  const auth = await verifyAdminAuth(request, env);
  if (!auth.ok) return auth.response;
  if (!env.STATS_KV) {
    return adminJson({ error: "STATS_KV not bound" }, 500);
  }

  const url = new URL(request.url);
  const date = parseDateParam(url.searchParams.get("date")) || todayUtc();
  const [stats, rawAnom] = await Promise.all([
    loadDailyStats(env, date),
    env.STATS_KV.get(`anomalies:${date}`),
  ]);
  let anomCount = stats.anomalies;
  if (rawAnom) {
    try {
      const parsed = JSON.parse(rawAnom);
      if (Array.isArray(parsed)) anomCount = parsed.length;
    } catch {
      // ignore
    }
  }
  return adminJson({
    date,
    dau: stats.dau,
    flags: stats.flags,
    anomalies: anomCount,
    ai_calls: stats.ai_total,
    ai_or: stats.ai_or,
    ai_cf: stats.ai_cf,
    or_cost_usd: stats.or_cost_usd,
    cf_neurons: stats.cf_neurons,
    langs: stats.langs,
    versions: stats.versions,
  });
}

async function handleAdminOverview(request, env) {
  const auth = await verifyAdminAuth(request, env);
  if (!auth.ok) return auth.response;
  if (!env.STATS_KV) {
    return adminJson({ error: "STATS_KV not bound" }, 500);
  }

  const url = new URL(request.url);
  const reqDays = Number(url.searchParams.get("days") || "14");
  const days = reqDays === 7 || reqDays === 30 ? reqDays : 14;
  const today = todayUtc();
  const dateList = buildDateRange(today, days); // oldest -> today

  // Discover existing keys with 3 list calls (keeps total subrequests safely < 50 on Free plan)
  const [statsList, anomList, flagItemsList] = await Promise.all([
    env.STATS_KV.list({ prefix: "stats:" }),
    env.STATS_KV.list({ prefix: "anomalies:" }),
    env.STATS_KV.list({ prefix: "flags_items:" }),
  ]);

  const statsKeySet = new Set(statsList.keys.map((k) => k.name));
  const anomDates = extractDates(anomList.keys, "anomalies:");
  const flagDates = extractDates(flagItemsList.keys, "flags_items:");
  const anomDateSet = new Set(anomDates);

  const missingStatsDates = dateList.filter((d) => !statsKeySet.has(`stats:${d}`));

  // Only list legacy keys if there are dates without new stats:* records
  let legacyDauSet = new Set();
  let legacyAiSet = new Set();
  let legacyFlagsSet = new Set();
  let budgetLeft = 42 - 4; // 1 admfail + 3 lists already spent; stay well below 50 subrequest cap

  if (missingStatsDates.length > 0 && budgetLeft > 6) {
    const [dauL, aiL, flL] = await Promise.all([
      env.STATS_KV.list({ prefix: "dau_count:" }),
      env.STATS_KV.list({ prefix: "aiglobal:" }),
      env.STATS_KV.list({ prefix: "flags:" }),
    ]);
    budgetLeft -= 3;
    legacyDauSet = new Set(dauL.keys.map((k) => k.name));
    legacyAiSet = new Set(aiL.keys.map((k) => k.name));
    legacyFlagsSet = new Set(flL.keys.map((k) => k.name));
  }

  // Fetch existing days (newest first so most recent dates always fit in budget)
  const byDate = new Map();
  for (const d of dateList) {
    byDate.set(d, emptyDailyStats());
  }

  const tasks = [];
  for (let i = dateList.length - 1; i >= 0; i--) {
    const d = dateList[i];
    if (statsKeySet.has(`stats:${d}`)) {
      if (budgetLeft <= 0) break;
      budgetLeft -= 1;
      tasks.push(
        env.STATS_KV.get(`stats:${d}`).then((raw) => {
          if (raw) byDate.set(d, normalizeDailyStats(safeJsonParse(raw)));
        })
      );
    } else {
      // Legacy fallback: only read keys that actually exist
      const needed = [];
      if (legacyDauSet.has(`dau_count:${d}`)) needed.push("dau");
      if (legacyAiSet.has(`aiglobal:${d}`)) needed.push("ai");
      if (legacyFlagsSet.has(`flags:${d}`)) needed.push("flags");
      if (anomDateSet.has(d)) needed.push("anom");
      if (needed.length === 0 || budgetLeft < needed.length) continue;
      budgetLeft -= needed.length;

      tasks.push(
        Promise.all(
          needed.map(async (kind) => {
            const st = byDate.get(d);
            if (kind === "dau") {
              st.dau = Number((await env.STATS_KV.get(`dau_count:${d}`)) || "0");
            } else if (kind === "ai") {
              st.ai_total = Number((await env.STATS_KV.get(`aiglobal:${d}`)) || "0");
            } else if (kind === "flags") {
              st.flags = Number((await env.STATS_KV.get(`flags:${d}`)) || "0");
            } else if (kind === "anom") {
              const raw = await env.STATS_KV.get(`anomalies:${d}`);
              const arr = safeJsonParse(raw);
              if (Array.isArray(arr)) {
                st.anomalies = arr.length;
                for (const item of arr) {
                  if (item?.anomaly_kind) bumpMap(st.anomaly_kinds, String(item.anomaly_kind), 1);
                  const v = parseVersion(item?.app_version);
                  if (v) bumpMap(st.versions, v, 1);
                }
              }
            }
          })
        )
      );
    }
  }

  await Promise.all(tasks);

  const series = [];
  const totals = {
    dau_sum: 0,
    dau_avg: 0,
    dau_peak: 0,
    flags: 0,
    anomalies: 0,
    ai_total: 0,
    ai_or: 0,
    ai_cf: 0,
    or_cost_usd: 0,
    cf_neurons: 0,
  };
  const breakdowns = {
    versions: {},
    langs: {},
    ai_models: {},
    anomaly_kinds: {},
  };

  for (const d of dateList) {
    const st = byDate.get(d) || emptyDailyStats();
    series.push({
      date: d,
      dau: st.dau,
      flags: st.flags,
      anomalies: st.anomalies,
      ai_total: st.ai_total,
      ai_or: st.ai_or,
      ai_cf: st.ai_cf,
      ai_unknown: Math.max(0, st.ai_total - st.ai_or - st.ai_cf),
      or_cost_usd: roundUsd(st.or_cost_usd),
      cf_neurons: Math.round(st.cf_neurons),
      or_in_tok: st.or_in_tok,
      or_out_tok: st.or_out_tok,
      cf_in_tok: st.cf_in_tok,
      cf_out_tok: st.cf_out_tok,
    });

    totals.dau_sum += st.dau;
    if (st.dau > totals.dau_peak) totals.dau_peak = st.dau;
    totals.flags += st.flags;
    totals.anomalies += st.anomalies;
    totals.ai_total += st.ai_total;
    totals.ai_or += st.ai_or;
    totals.ai_cf += st.ai_cf;
    totals.or_cost_usd = roundUsd(totals.or_cost_usd + st.or_cost_usd);
    totals.cf_neurons = Math.round(totals.cf_neurons + st.cf_neurons);

    mergeMap(breakdowns.versions, st.versions);
    mergeMap(breakdowns.langs, st.langs);
    mergeMap(breakdowns.ai_models, st.ai_models);
    mergeMap(breakdowns.anomaly_kinds, st.anomaly_kinds);
  }

  totals.dau_avg = Math.round((totals.dau_sum / days) * 10) / 10;
  const todayStats = series[series.length - 1] || null;

  return adminJson({
    days,
    today,
    limits: {
      ai_global_daily_cap: CLOUD_AI_GLOBAL_DAILY_CAP,
      ai_per_user_daily: CLOUD_AI_PER_DAY,
      cf_neurons_free_daily: CF_NEURONS_FREE_DAILY,
      kv_writes_free_daily: KV_WRITES_FREE_DAILY,
    },
    series,
    totals,
    today_stats: todayStats,
    breakdowns,
    available_dates: {
      flags: flagDates.slice(0, 30),
      anomalies: anomDates.slice(0, 30),
    },
  });
}

async function handleAdminPage(env) {
  if (!env.STATS_KV) {
    return new Response("Not found", { status: 404, headers: adminSecurityHeaders() });
  }
  const html = await env.STATS_KV.get(ADMIN_UI_KV_KEY);
  if (!html) {
    return new Response("Not found", { status: 404, headers: adminSecurityHeaders() });
  }

  const nonceBytes = new Uint8Array(16);
  crypto.getRandomValues(nonceBytes);
  const nonce = btoa(String.fromCharCode(...nonceBytes));
  const rendered = html.replaceAll("__CSP_NONCE__", nonce);

  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "connect-src 'self'",
    "img-src 'self' data:",
    "font-src 'self'",
    "frame-ancestors 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join("; ");

  return new Response(rendered, {
    status: 200,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Content-Security-Policy": csp,
      ...adminSecurityHeaders(),
    },
  });
}

async function recordDailyCheck(request, env) {
  const today = todayUtc();
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const ua = request.headers.get("User-Agent") || "";
  const hash = await shortHash(`${today}:${ip}:${ua}`, env.HASH_SALT || "poe2");
  const seenKey = `seen:${today}:${hash}`;

  const already = await env.STATS_KV.get(seenKey);
  if (!already) {
    const version = extractVersionFromRequest(request);
    await env.STATS_KV.put(seenKey, "1", { expirationTtl: 60 * 60 * 48 });
    await updateDailyStats(env, today, (stats) => {
      stats.dau += 1;
      if (version) bumpMap(stats.versions, version, 1);
    });
  }
}

async function verifyAdminAuth(request, env) {
  const expected = String(env.ADMIN_TOKEN || "").trim();
  if (!expected) {
    return { ok: false, response: adminJson({ error: "admin_not_configured" }, 503) };
  }

  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  let failKey = null;
  let currentFails = 0;

  if (env.STATS_KV) {
    const ipHash = await shortHash(ip, env.HASH_SALT || "poe2");
    failKey = `admfail:${ipHash}`;
    currentFails = Number((await env.STATS_KV.get(failKey)) || "0");
    if (currentFails >= ADMIN_FAIL_MAX) {
      return {
        ok: false,
        response: adminJson(
          { error: "too_many_attempts", retry_after: ADMIN_FAIL_TTL_SEC },
          429,
          { "Retry-After": String(ADMIN_FAIL_TTL_SEC) }
        ),
      };
    }
  }

  const authHeader = request.headers.get("Authorization") || "";
  const provided = authHeader.startsWith("Bearer ") ? authHeader.slice(7).trim() : "";
  const matched = provided.length > 0 && (await constantTimeEqual(provided, expected));

  if (!matched) {
    if (env.STATS_KV && failKey) {
      await env.STATS_KV.put(failKey, String(currentFails + 1), {
        expirationTtl: ADMIN_FAIL_TTL_SEC,
      });
    }
    return { ok: false, response: adminJson({ error: "unauthorized" }, 401) };
  }

  return { ok: true };
}

async function constantTimeEqual(a, b) {
  const enc = new TextEncoder();
  const [ha, hb] = await Promise.all([
    crypto.subtle.digest("SHA-256", enc.encode(String(a))),
    crypto.subtle.digest("SHA-256", enc.encode(String(b))),
  ]);
  const va = new Uint8Array(ha);
  const vb = new Uint8Array(hb);
  let diff = 0;
  for (let i = 0; i < va.length; i++) {
    diff |= va[i] ^ vb[i];
  }
  return diff === 0;
}

function emptyDailyStats() {
  return {
    dau: 0,
    flags: 0,
    anomalies: 0,
    ai_total: 0,
    ai_or: 0,
    ai_cf: 0,
    or_in_tok: 0,
    or_out_tok: 0,
    or_cost_usd: 0,
    cf_in_tok: 0,
    cf_out_tok: 0,
    cf_neurons: 0,
    ai_models: {},
    langs: {},
    versions: {},
    anomaly_kinds: {},
  };
}

function normalizeDailyStats(raw) {
  const base = emptyDailyStats();
  if (!raw || typeof raw !== "object") return base;
  base.dau = numOr0(raw.dau);
  base.flags = numOr0(raw.flags);
  base.anomalies = numOr0(raw.anomalies);
  base.ai_total = numOr0(raw.ai_total);
  base.ai_or = numOr0(raw.ai_or);
  base.ai_cf = numOr0(raw.ai_cf);
  base.or_in_tok = numOr0(raw.or_in_tok);
  base.or_out_tok = numOr0(raw.or_out_tok);
  base.or_cost_usd = numOr0(raw.or_cost_usd);
  base.cf_in_tok = numOr0(raw.cf_in_tok);
  base.cf_out_tok = numOr0(raw.cf_out_tok);
  base.cf_neurons = numOr0(raw.cf_neurons);
  if (raw.ai_models && typeof raw.ai_models === "object") base.ai_models = { ...raw.ai_models };
  if (raw.langs && typeof raw.langs === "object") base.langs = { ...raw.langs };
  if (raw.versions && typeof raw.versions === "object") base.versions = { ...raw.versions };
  if (raw.anomaly_kinds && typeof raw.anomaly_kinds === "object") {
    base.anomaly_kinds = { ...raw.anomaly_kinds };
  }
  return base;
}

async function loadDailyStats(env, date) {
  const raw = await env.STATS_KV.get(`stats:${date}`);
  if (raw) {
    return normalizeDailyStats(safeJsonParse(raw));
  }
  // Seamless fallback / migration from legacy separate keys
  const [dauRaw, flagsRaw, aiRaw, anomRaw] = await Promise.all([
    env.STATS_KV.get(`dau_count:${date}`),
    env.STATS_KV.get(`flags:${date}`),
    env.STATS_KV.get(`aiglobal:${date}`),
    env.STATS_KV.get(`anomalies:${date}`),
  ]);
  const stats = emptyDailyStats();
  stats.dau = Number(dauRaw || "0") || 0;
  stats.flags = Number(flagsRaw || "0") || 0;
  stats.ai_total = Number(aiRaw || "0") || 0;
  const anomArr = safeJsonParse(anomRaw);
  if (Array.isArray(anomArr)) {
    stats.anomalies = anomArr.length;
    for (const item of anomArr) {
      if (item?.anomaly_kind) bumpMap(stats.anomaly_kinds, String(item.anomaly_kind), 1);
      const v = parseVersion(item?.app_version);
      if (v) bumpMap(stats.versions, v, 1);
    }
  }
  return stats;
}

async function updateDailyStats(env, date, mutator) {
  const stats = await loadDailyStats(env, date);
  mutator(stats);
  await env.STATS_KV.put(`stats:${date}`, JSON.stringify(stats), {
    expirationTtl: STATS_TTL_SEC,
  });
}

function parseAiDayState(raw, currentMinute) {
  if (!raw) return { d: 0, m: currentMinute, mc: 0 };
  if (/^\d+$/.test(raw)) {
    return { d: Number(raw) || 0, m: currentMinute, mc: 0 };
  }
  const parsed = safeJsonParse(raw);
  if (!parsed || typeof parsed !== "object") {
    return { d: 0, m: currentMinute, mc: 0 };
  }
  return {
    d: numOr0(parsed.d),
    m: typeof parsed.m === "string" ? parsed.m : currentMinute,
    mc: numOr0(parsed.mc),
  };
}

function checkMemRateLimit(map, key, maxPerBucket) {
  const cur = map.get(key) || 0;
  if (cur >= maxPerBucket) return false;
  bumpMemCounter(map, key, cur + 1);
  return true;
}

function bumpMemCounter(map, key, nextVal) {
  if (map.size > 2000) {
    map.clear();
  }
  map.set(key, nextVal);
}

function estimateTokens(str) {
  return Math.max(1, Math.ceil(String(str || "").length / 4));
}

function estimateOpenRouterCost(model, inTok, outTok) {
  const rate = OR_MODEL_RATES[model] || { inPer1M: 0.15, outPer1M: 0.60 };
  return (inTok * rate.inPer1M + outTok * rate.outPer1M) / 1_000_000;
}

function estimateCfNeurons(model, inTok, outTok) {
  const rate = CF_MODEL_NEURONS[model] || { inPer1M: 31_876, outPer1M: 50_488 };
  return (inTok * rate.inPer1M + outTok * rate.outPer1M) / 1_000_000;
}

function roundUsd(val) {
  return Math.round((Number(val) || 0) * 1_000_000) / 1_000_000;
}

function numOr0(v) {
  const n = Number(v);
  return Number.isFinite(n) && n >= 0 ? n : 0;
}

function bumpMap(obj, key, delta) {
  const k = String(key || "").trim().slice(0, 64);
  if (!k) return;
  if (!(k in obj) && Object.keys(obj).length >= MAX_MAP_KEYS) return;
  obj[k] = (Number(obj[k]) || 0) + delta;
}

function mergeMap(target, source) {
  if (!source || typeof source !== "object") return;
  for (const [k, v] of Object.entries(source)) {
    const n = Number(v) || 0;
    if (n > 0) target[k] = (target[k] || 0) + n;
  }
}

function parseVersion(raw) {
  if (typeof raw !== "string") return null;
  const cleaned = raw.trim().replace(/^v/i, "");
  if (/^\d+\.\d+\.\d+(?:[-+][a-zA-Z0-9._-]{1,12})?$/.test(cleaned)) {
    return cleaned;
  }
  return null;
}

function extractVersionFromRequest(request) {
  const headerVer = parseVersion(request.headers.get("X-App-Version") || "");
  if (headerVer) return headerVer;
  try {
    const url = new URL(request.url);
    const qVer = parseVersion(url.searchParams.get("v") || "");
    if (qVer) return qVer;
  } catch {
    // ignore
  }
  const ua = request.headers.get("User-Agent") || "";
  const m = ua.match(/(?:poe2[-_ ]ai[-_ ]assistant|tauri)[/ ]v?(\d+\.\d+\.\d+)/i);
  return m ? parseVersion(m[1]) : null;
}

function parseLang(raw) {
  if (typeof raw !== "string") return null;
  const v = raw.trim().toLowerCase().slice(0, 2);
  return v === "ru" || v === "en" ? v : null;
}

function parseDateParam(raw) {
  if (typeof raw !== "string") return null;
  const v = raw.trim();
  return /^\d{4}-\d{2}-\d{2}$/.test(v) ? v : null;
}

function buildDateRange(endDateStr, days) {
  const [y, m, d] = endDateStr.split("-").map(Number);
  const endMs = Date.UTC(y, m - 1, d);
  const out = [];
  for (let i = days - 1; i >= 0; i--) {
    const dt = new Date(endMs - i * 86_400_000);
    out.push(dt.toISOString().slice(0, 10));
  }
  return out;
}

function extractDates(keys, prefix) {
  return keys
    .map((k) => k.name.slice(prefix.length))
    .filter((d) => /^\d{4}-\d{2}-\d{2}$/.test(d))
    .sort()
    .reverse();
}

function safeJsonParse(raw) {
  if (!raw || typeof raw !== "string") return null;
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

async function shortHash(input, salt) {
  const bytes = new TextEncoder().encode(`${salt}:${input}`);
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)]
    .slice(0, 8)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

function todayUtc() {
  return new Date().toISOString().slice(0, 10);
}

function escHtml(s) {
  return String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function adminSecurityHeaders() {
  return {
    "Cache-Control": "no-store, private",
    "X-Robots-Tag": "noindex, nofollow, noarchive",
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "no-referrer",
  };
}

function adminJson(obj, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      ...adminSecurityHeaders(),
      ...extraHeaders,
    },
  });
}

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8" },
  });
}
