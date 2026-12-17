// Cloudflare Worker for PoE2 AI Assistant:
// - GET  /latest.json    Proxies GitHub Releases latest.json and counts anonymous daily active checks
// - POST /v1/flag        Forwards user-flagged items (Flag button) to a private Telegram chat
// - POST /v1/anomaly     Collects anonymous deduplicated parser/scoring anomalies into KV
// - POST /v1/ai          Rate-limited free Cloud AI item evaluation via OpenRouter / Workers AI (50/day, 5/min)
// - GET  /v1/anomalies   Reads collected anomalies for a date (Bearer ADMIN_TOKEN)
// - GET  /v1/stats       Returns daily unique check, flag, anomaly, and AI counts (Bearer ADMIN_TOKEN)

const MAX_FLAG_BYTES = 12_000;
const MAX_AI_BYTES = 6_000;
const RATE_LIMIT_FLAGS_PER_HOUR = 20;
const MAX_ANOMALIES_PER_DAY = 200;
const CLOUD_AI_PER_MIN = 5;
const CLOUD_AI_PER_DAY = 50;
const CLOUD_AI_GLOBAL_DAILY_CAP = 1500;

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
    const flagCountKey = `flags:${today}`;
    const todayFlags = Number((await env.STATS_KV.get(flagCountKey)) || "0");
    await env.STATS_KV.put(flagCountKey, String(todayFlags + 1), { expirationTtl: 60 * 60 * 24 * 30 });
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
  if (!payload || typeof payload.anomaly_kind !== "string") {
    return json({ error: "missing anomaly_kind" }, 400);
  }
  if (!env.STATS_KV) {
    return json({ ok: true });
  }

  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const rlKey = `arl:${new Date().toISOString().slice(0, 13)}:${await shortHash(ip, env.HASH_SALT || "poe2")}`;
  const curRl = Number((await env.STATS_KV.get(rlKey)) || "0");
  if (curRl >= 30) {
    return json({ error: "rate limit exceeded" }, 429);
  }
  await env.STATS_KV.put(rlKey, String(curRl + 1), { expirationTtl: 7200 });

  const today = todayUtc();
  const listKey = `anomalies:${today}`;
  let existing = [];
  try {
    const raw = await env.STATS_KV.get(listKey);
    if (raw) existing = JSON.parse(raw);
  } catch {
    existing = [];
  }

  if (existing.length < MAX_ANOMALIES_PER_DAY) {
    existing.push({
      ts: payload.ts || new Date().toISOString(),
      app_version: payload.app_version || "?",
      anomaly_kind: payload.anomaly_kind,
      data: payload.data || {},
    });
    await env.STATS_KV.put(listKey, JSON.stringify(existing), {
      expirationTtl: 60 * 60 * 24 * 14,
    });
  }

  return json({ ok: true });
}

async function handleListAnomalies(request, env) {
  const token = env.ADMIN_TOKEN;
  const auth = request.headers.get("Authorization") || "";
  if (!token || auth !== `Bearer ${token}`) {
    return json({ error: "unauthorized" }, 401);
  }
  if (!env.STATS_KV) {
    return json({ error: "STATS_KV not bound" }, 500);
  }
  const url = new URL(request.url);
  const date = url.searchParams.get("date") || todayUtc();
  const raw = await env.STATS_KV.get(`anomalies:${date}`);
  const items = raw ? JSON.parse(raw) : [];
  return json({ date, count: items.length, items });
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

  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const today = todayUtc();
  let remainingToday = CLOUD_AI_PER_DAY;

  if (env.STATS_KV) {
    const ipHash = await shortHash(ip, env.HASH_SALT || "poe2");

    // 1. Per-IP burst limit
    const minKey = `aimin:${new Date().toISOString().slice(0, 16)}:${ipHash}`;
    const minHits = Number((await env.STATS_KV.get(minKey)) || "0");
    if (minHits >= CLOUD_AI_PER_MIN) {
      return json(
        {
          error: "burst_limit",
          retry_after: 30,
          message:
            lang === "ru"
              ? `Слишком частые запросы AI (макс. ${CLOUD_AI_PER_MIN}/мин) — подождите 30 сек.`
              : `Too many AI requests (max ${CLOUD_AI_PER_MIN}/min) — wait 30s.`,
        },
        429
      );
    }

    // 2. Per-IP daily quota
    const dayKey = `aiday:${today}:${ipHash}`;
    const dayHits = Number((await env.STATS_KV.get(dayKey)) || "0");
    if (dayHits >= CLOUD_AI_PER_DAY) {
      return json(
        {
          error: "daily_limit",
          remaining_today: 0,
          daily_limit: CLOUD_AI_PER_DAY,
          message:
            lang === "ru"
              ? `Дневной лимит бесплатного AI (${CLOUD_AI_PER_DAY}/день) исчерпан — подключите свой ключ в Настройках или приходите завтра.`
              : `Free daily AI quota (${CLOUD_AI_PER_DAY}/day) reached — add your own API key in Settings or try tomorrow.`,
        },
        429
      );
    }

    // 3. Global daily cap across all users
    const globalKey = `aiglobal:${today}`;
    const globalHits = Number((await env.STATS_KV.get(globalKey)) || "0");
    if (globalHits >= CLOUD_AI_GLOBAL_DAILY_CAP) {
      return json(
        {
          error: "global_cap",
          message:
            lang === "ru"
              ? "Дневной лимит бесплатного Cloud AI временно исчерпан — подключите свой ключ в Настройках."
              : "Free Cloud AI daily pool is temporarily exhausted — add your own API key in Settings.",
        },
        503
      );
    }

    // Check quotas before calling OpenRouter; increment daily counters only on success
    await env.STATS_KV.put(minKey, String(minHits + 1), { expirationTtl: 120 });
    remainingToday = Math.max(0, CLOUD_AI_PER_DAY - (dayHits + 1));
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
    `7. Write 1–2 complete, natural sentences (up to ~170 chars, NEVER cut off mid-word) in \`summary\` matching your \`action\`: for \`trash\`, state clearly what is weak or missing (never praise a trash item as "good"); for \`sell\`/\`keep\`/\`craft\`, cite the 2–3 key mods/synergy. NEVER repeat item name/grade or write vague stubs. Keep \`craft_advice\` short and complete. ${langInstruction}\n` +
    '8. Output ONLY raw JSON (no markdown fences):\n{"action":"trash"|"sell"|"craft"|"keep","summary":"...","craft_advice":null|"...","key_mods":["..."],"estimated_tier":"vendor"|"low"|"mid"|"high"|"chase"}';

  let lastStatus = 502;
  let chosenModel = primaryModel;
  let content = null;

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
            { role: "user", content: itemContext.slice(0, 3500) },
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
            { role: "user", content: itemContext.slice(0, 3500) },
          ],
          temperature: 0.0,
          ...cfModel.extra,
        });
        const raw =
          aiRes?.response ?? aiRes?.choices?.[0]?.message?.content ?? null;
        if (typeof raw === "string" && raw.trim()) {
          content = raw;
          chosenModel = cfModel.id.split("/").pop() || cfModel.id;
          break;
        } else if (raw && typeof raw === "object") {
          content = JSON.stringify(raw);
          chosenModel = cfModel.id.split("/").pop() || cfModel.id;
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
            ? "Бесплатный Cloud AI временно недоступен — подключите свой API-ключ в Настройках."
            : "Free Cloud AI is temporarily unavailable — add your own API key in Settings.",
      },
      503
    );
  }

  if (env.STATS_KV) {
    const ipHash = await shortHash(ip, env.HASH_SALT || "poe2");
    const dayKey = `aiday:${today}:${ipHash}`;
    const globalKey = `aiglobal:${today}`;
    const dayHits = Number((await env.STATS_KV.get(dayKey)) || "0");
    const globalHits = Number((await env.STATS_KV.get(globalKey)) || "0");
    await env.STATS_KV.put(dayKey, String(dayHits + 1), { expirationTtl: 60 * 60 * 48 });
    await env.STATS_KV.put(globalKey, String(globalHits + 1), { expirationTtl: 60 * 60 * 24 * 30 });
    remainingToday = Math.max(0, CLOUD_AI_PER_DAY - (dayHits + 1));
  }

  return json({
    content,
    model: chosenModel,
    remaining_today: remainingToday,
    daily_limit: CLOUD_AI_PER_DAY,
  });
}

async function handleStats(request, env) {
  const token = env.ADMIN_TOKEN;
  const auth = request.headers.get("Authorization") || "";
  if (!token || auth !== `Bearer ${token}`) {
    return json({ error: "unauthorized" }, 401);
  }
  if (!env.STATS_KV) {
    return json({ error: "STATS_KV not bound" }, 500);
  }

  const url = new URL(request.url);
  const date = url.searchParams.get("date") || todayUtc();
  const dau = Number((await env.STATS_KV.get(`dau_count:${date}`)) || "0");
  const flags = Number((await env.STATS_KV.get(`flags:${date}`)) || "0");
  const rawAnom = await env.STATS_KV.get(`anomalies:${date}`);
  const anomalies = rawAnom ? JSON.parse(rawAnom).length : 0;
  const aiCalls = Number((await env.STATS_KV.get(`aiglobal:${date}`)) || "0");
  return json({ date, dau, flags, anomalies, ai_calls: aiCalls });
}

async function recordDailyCheck(request, env) {
  const today = todayUtc();
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const ua = request.headers.get("User-Agent") || "";
  const hash = await shortHash(`${today}:${ip}:${ua}`, env.HASH_SALT || "poe2");
  const seenKey = `seen:${today}:${hash}`;

  const already = await env.STATS_KV.get(seenKey);
  if (!already) {
    await env.STATS_KV.put(seenKey, "1", { expirationTtl: 60 * 60 * 48 });
    const countKey = `dau_count:${today}`;
    const cur = Number((await env.STATS_KV.get(countKey)) || "0");
    await env.STATS_KV.put(countKey, String(cur + 1), { expirationTtl: 60 * 60 * 24 * 60 });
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

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8" },
  });
}
