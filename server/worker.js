// Cloudflare Worker for PoE2 AI Assistant:
// - GET  /latest.json    Proxies GitHub Releases latest.json and counts anonymous daily active checks
// - POST /v1/flag        Forwards user-flagged items (Flag button) to a private Telegram chat
// - GET  /v1/stats       Returns daily unique check count and flag count (Bearer ADMIN_TOKEN)

const MAX_FLAG_BYTES = 12_000;
const RATE_LIMIT_FLAGS_PER_HOUR = 20;

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);

    if (request.method === "GET" && (url.pathname === "/latest.json" || url.pathname === "/v1/latest.json")) {
      return handleLatestJson(request, env, ctx);
    }

    if (request.method === "POST" && url.pathname === "/v1/flag") {
      return handleFlag(request, env);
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
    const header = [
      `<b>Flag</b> · v${escHtml(data.app_version || "?")} · ${escHtml(data.locale || "?")} · ${escHtml(data.league || "")}`,
      `<b>${escHtml(data.item_name || "Unknown")}</b> (${escHtml(data.item_class || "")} / ${escHtml(data.rarity || "")})`,
      `Verdict: <code>${escHtml(data.verdict_action || "?")}${escHtml(scoreStr)}</code>`,
      data.summary ? escHtml(String(data.summary).slice(0, 300)) : "",
    ]
      .filter(Boolean)
      .join("\n");

    const clip = escHtml(String(data.raw_clipboard).trim().slice(0, 2600));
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
  return json({ date, dau, flags });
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
    .replaceAll(">", "&gt;");
}

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8" },
  });
}
