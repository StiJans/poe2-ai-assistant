# PoE2 AI Assistant

Lightweight desktop overlay and price checker for Path of Exile 2, built with Tauri v2 (Rust + React + TypeScript).

Works offline/locally out of the box with no API key: parses clipboard items (`EN` and `RU`), scores rolls deterministically, caches `poe.ninja` prices in SQLite, and queries the official PoE 2 Trade API. Optional OpenAI-compatible AI support (Gemini, OpenAI, OpenRouter, DeepSeek, Ollama, LM Studio) can be enabled in Settings.

## Features

- Small footprint (~6 MB Windows binary, native WebView2, settings window destroyed on close, 0% idle CPU).
- Local item scoring (`S` to `D`, 0-100) with per-mod breakdown, `T1`/`T2` tier labels, and `ilvl`-scaled thresholds for leveling and endgame.
- Covers weapons (1H/2H/Quarterstaff/Wand/Staff/Sceptre/Trap), armour (with total Armour/Evasion/ES scoring), jewellery, 2-3 charm slot belts, quivers, jewels, flasks/charms, waystones, Sekhema relics, and Precursor tablets.
- Unidentified and quest items are detected explicitly instead of being scored as low-roll gear.
- `poe.ninja` economy cache (30-min SQLite TTL) for currency, runes, soul cores, essences, omens, and fragments.
- Official PoE 2 Trade API search from the overlay:
  - Auto-selects strong mods and sums duplicate/hybrid stats (e.g. flat + hybrid Life).
  - Applies `type_filters` (category, rarity, ilvl) and `equipment_filters` (`dps`, `crit`, `spirit`, `ar`, `ev`, `es`).
  - Detects corrupted Vaal overrolls above normal unique ranges and queries Trade using the exact overrolled value.
  - Trims low price-fixer outliers and respects `X-Rate-Limit-Ip` / `Retry-After` headers.
- English and Russian PoE 2 client support, including `Ctrl+Alt+C` tiers, `(min-max)` roll ranges, English `(rune)` tags inside Russian tooltips, `Grants Skill:` / `Дарует умение:`, and fractured/desecrated headers.
- Signed auto-updates via `tauri-plugin-updater` (`minisign`) with startup check and manual check button.
- Optional BYOK AI via any OpenAI-compatible endpoint, with API keys stored in the OS keychain.

*Build import (`PoB2` / GGG OAuth) and passive node hover analysis are present in the codebase behind a feature flag (`ENABLE_BUILD_FEATURES` / `ENABLE_PASSIVE_ADVISOR`) and disabled in v0.1.*

## GGG ToS Compliance

- No memory reading, DLL injection, or graphics hooks.
- No gameplay automation or multi-action macros.
- Strictly `1 user keypress = 1 read-only action` (`Alt+E` copies tooltip text via `Ctrl+C` / `Ctrl+Alt+C`).
- Trade API requests run directly from the user's machine with client-side rate limiting.

## Quick Start

### Windows
1. Set Path of Exile 2 display mode to **Windowed Fullscreen**.
2. Download the latest release from GitHub Releases and run it.
3. Select your active league and click **Sync Prices**.
4. Close the settings window to minimize to the system tray.
5. Hover an item in-game and press `Alt+E`. Drag the overlay by its header, pin it, toggle Trade mod checkboxes, or press `Esc` to close.

### Linux / macOS
- **Linux (X11/Wayland)**: If global synthetic input is restricted, disable *1-Click Capture* in Settings -> Advanced and press `Ctrl+C` before `Alt+E`.
- **macOS**: Grant Accessibility permission in System Settings -> Privacy & Security and use passive clipboard mode if needed.

## Development

### Prerequisites
- Rust (`>= 1.82`)
- Node.js (`>= 20`)
- Windows: Visual Studio 2022 Build Tools (C++ workload) + WebView2 Runtime
- Linux (Debian/Ubuntu):
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libappindicator3-dev librsvg2-dev patchelf
  ```
- macOS: `xcode-select --install`

### Commands
```bash
npm install

# Dev mode
npm run tauri dev

# Lint and tests
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run build

# Release binary
npm run tauri build -- --no-bundle
```

### Signed Releases (GitHub Actions)
1. Set your repository owner in `src-tauri/tauri.conf.json` (`plugins.updater.endpoints`).
2. Add `TAURI_SIGNING_PRIVATE_KEY` (and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) in GitHub repository Secrets.
3. Tag and push (`git tag v0.1.0 && git push --tags`). `.github/workflows/release.yml` builds installers and generates `latest.json`.

## Project Layout

```text
.github/workflows/          CI and release workflows
server/                     Optional Cloudflare Worker (update proxy, DAU stats, flag -> Telegram)
src/
  windows/
    OverlayWindow.tsx       Item overlay, Trade checkboxes, price display
    SettingsWindow.tsx      Settings, test tab, updater UI
  i18n/index.ts             EN / RU strings
  lib/tauri.ts              IPC bindings
src-tauri/src/
  parser/
    mod.rs                  EN/RU clipboard item parser
    locale.rs               Localization tables and RU->EN lookups
    scorer/                 Local roll scorer (mod, mods, craft, special, tests)
  market/                   poe.ninja sync and PoE 2 Trade API client
  platform/                 OS window focus, input, and overlay adapters
  ai/                       OpenAI-compatible client (optional BYOK)
  storage/                  SQLite WAL cache, JSONL eval log, OS keychain
  build/                    PoB2 / GGG OAuth modules (gated for v0.2)
  passive/                  Passive tooltip OCR / StatEngine (gated for v0.2)
  lib.rs                    Tray, hotkeys, updater commands, Tauri entrypoint
```

## License

MIT. See [LICENSE](LICENSE).
