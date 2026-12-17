# PoE2 AI Assistant

A lightweight overlay and price checker for **Path of Exile 2** (Windows, macOS, Linux).

Hover any item in-game, press `Alt+E`, and get an instant verdict — whether to vendor it, equip it while leveling, salvage it, slam an Exalt, or price-check it on Trade. Works out of the box with no API keys, no account login, and full support for **English** and **Russian** game clients.

## What it does

- **Separates vendor trash from real drops instantly (0 ms local check)**
  Scores rare and magic gear (`S` to `D`, 0-100) with a transparent per-mod breakdown: weapon tDPS, Armour/Evasion/ES totals, hybrid Life sums, Spirit, Movement Speed, +Skill Levels, resistances, and `T1`/`T2` tier badges from `Ctrl+Alt+C`.
- **Clear, actionable verdicts**
  Instead of guessing what a score means, the card tells you directly:
  - `TRASH` — safe to vendor or disenchant.
  - `SELF-USE` — solid upgrade for leveling or temporary gear, not worth spending currency on.
  - `SALVAGE` — white gear with sockets or quality for the Salvage Bench.
  - `CRAFT` — high-ilvl base with strong explicit rolls and open affix slots worth an Exalt/Omen.
  - `CHECK TRADE` — uncached currency/unique or a Vaal-overrolled unique whose roll may beat the floor price.
  - `SELL` — strong roll combo or live market price above your Exalted threshold.
- **Live PoE 2 Trade & `poe.ninja` prices inside the overlay**
  - Auto-selects the strongest mods, applies `type_filters` and `equipment_filters` (DPS, Armour/Evasion/ES, Spirit), trims price-fixer outliers, and opens the exact search in your browser in one click.
  - Detects Vaal-corrupted overrolls on uniques (e.g., rolls above the normal max range) and searches Trade using the exact rolled value instead of showing the 1 ex floor price.
  - Built-in sliding-window rate limiter and query cache to avoid 10-minute GGG `429` lockouts.
  - Local SQLite cache of `poe.ninja` prices for currency, runes, soul cores, essences, omens, and fragments.
- **Stays out of your way while mapping**
  - Waits while your mouse is still so it never disappears while you are reading; starts a quiet countdown bar once you move away, pauses on hover, and closes immediately on any click back into the game, `Esc`, or pressing `Alt+E` on the next item.
  - Native desktop footprint (~3-4 MB installer, ~6 MB executable, 0% CPU when hidden).
- **On-demand AI second opinion (Free built-in quota or Own Key)**
  Click the `AI` button in the overlay (highlighted automatically on borderline rares and fractured/desecrated drops) to get synergy and craft advice — includes 15 free daily checks out of the box with no setup, or connect your own OpenRouter, OpenAI, Google Gemini, DeepSeek, or local Ollama/LM Studio key for unlimited usage. API keys are stored in the OS keychain.

## Safe for your account (GGG ToS)

- No memory reading, DLL injection, or DirectX/Vulkan hooks.
- No gameplay automation or multi-action macros.
- Strictly `1 keypress = 1 read-only action` (`Alt+E` copies tooltip text via `Ctrl+C` / `Ctrl+Alt+C`).
- All Trade API requests go directly from your machine to GGG.

## Quick Start

1. Download the latest installer from [Releases](https://github.com/StiJans/poe2-ai-assistant/releases/latest) (Windows `.exe`, macOS `.dmg`, Linux `.AppImage` / `.deb` / `.rpm`).
2. Set Path of Exile 2 display mode to **Windowed Fullscreen**.
3. Open the app, pick your league, and click **Sync Prices**. Settings save automatically; closing the window keeps the overlay running in the system tray.
4. Hover an item in-game and press `Alt+E`.

> **Windows SmartScreen note**: Releases are open-source and not yet Authenticode-signed, so Windows may show an "Unknown publisher" prompt on the first run (*More info -> Run anyway*). Auto-updates inside the app are cryptographically verified via `minisign`.

### Linux & macOS notes
- **Linux (X11/Wayland)**: If global synthetic copy is blocked by your compositor, disable *1-Click Capture* in Settings -> Advanced and press `Ctrl+C` before `Alt+E`.
- **macOS**: Allow Accessibility permission in *System Settings -> Privacy & Security*, or use passive clipboard mode.

## Building from Source

Requires Rust `>= 1.82` and Node.js `>= 20` (on Windows: Visual Studio Build Tools C++ + WebView2; on Linux: `libwebkit2gtk-4.1-dev`, `libxdo-dev`, `libssl-dev`, `libappindicator3-dev`, `librsvg2-dev`).

```bash
npm install
npm run tauri dev          # Development build with hot reload
npm run tauri build        # Production build
```

Run checks:
```bash
npm run build
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test
```

## License

MIT — see [LICENSE](LICENSE).
