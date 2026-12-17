# Update Proxy & Telemetry Collector (Cloudflare Worker)

Minimal Cloudflare Worker (free tier: 100k requests/day) providing five endpoints:

- `GET /latest.json`: proxies `latest.json` from GitHub Releases and counts anonymous daily unique checks (salted SHA-256 hash in KV, 48h TTL, no raw IPs stored).
- `POST /v1/flag`: forwards user-flagged items (explicit click on the Flag icon in the overlay) to a private Telegram chat.
- `POST /v1/anomaly`: stores automated parser/scoring anomaly reports in KV (rate-limited, max 200/day, 14-day TTL, no Telegram notifications).
- `POST /v1/ai`: optional rate-limited Cloud AI proxy via OpenRouter (3/min burst, 15/day per hashed IP, 1500/day global cap, server-enforced PoE 2 prompt).
- `GET /v1/anomalies`: returns collected anomalies (`?date=YYYY-MM-DD`, defaults to today) protected by `Authorization: Bearer <ADMIN_TOKEN>`.
- `GET /v1/stats`: returns `{ date, dau, flags, anomalies, ai_calls }` protected by `Authorization: Bearer <ADMIN_TOKEN>`.

## Deploy

```bash
cd server
npx wrangler login
npx wrangler kv namespace create STATS_KV
```

1. Paste the created KV namespace `id` and your `GITHUB_REPO` (`user/poe2-ai-assistant`) into `server/wrangler.toml`.
2. Set Worker secrets:
   ```bash
   npx wrangler secret put TELEGRAM_BOT_TOKEN
   npx wrangler secret put TELEGRAM_CHAT_ID
   npx wrangler secret put ADMIN_TOKEN
   npx wrangler secret put HASH_SALT
   ```
3. Deploy:
   ```bash
   npx wrangler deploy
   ```
4. Point the desktop app to your Worker URL:
   - `src-tauri/tauri.conf.json` -> `plugins.updater.endpoints`: `["https://<your-worker>.workers.dev/latest.json"]`
   - `src-tauri/src/lib.rs` -> `FEEDBACK_ENDPOINT`: `"https://<your-worker>.workers.dev"`

## Check Daily Active Users

```bash
curl -H "Authorization: Bearer <ADMIN_TOKEN>" https://<your-worker>.workers.dev/v1/stats
```
