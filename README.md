# PoE2 AI Assistant

**[EN](#en) · [RU](#ru)** · [Download Latest Release](https://github.com/StiJans/poe2-ai-assistant/releases/latest)

## [EN]

Lightweight desktop overlay and price checker for **Path of Exile 2** (Windows, macOS, Linux; English & Russian clients).

**What it does:**
- Separates vendor trash from real drops in ~1 ms (`RANK S`–`D`, 0–100) with clear verdicts (`TRASH`, `DECENT`, `CRAFT`, `VALUABLE`, `CURRENCY`, plus `RUN` / `CAUTION` / `DANGER` for Waystones) and embedded `poe2db.tw` tier-notched roll bars with hover tier tooltips (`T2 · 33–41 · ilvl 60`).
- Checks live PoE 2 Trade prices right inside the overlay (auto-picks key mods, applies weapon DPS / defense filters, trims price-fixer outliers, shows Fast / Fair sell range) and caches `poe.ninja` prices for currency, runes, essences, omens, and uniques.
- Optional **AI** button in the overlay for mod synergy & crafting advice: 50 free daily checks built in (no setup), or connect your own OpenRouter, OpenAI, Gemini, DeepSeek, or local Ollama key.

**How it works:**
1. Set Path of Exile 2 to **Windowed Fullscreen** and launch the app (runs quietly in the system tray, ~6 MB, 0% idle CPU).
2. Hover any item in-game and press `Alt+E`. It copies the item tooltip via `Ctrl+Alt+C` / `Ctrl+C` (read-only, zero memory reading or hooks, GGG ToS compliant).
3. Local evaluation pops up instantly. Click **Trade** for live market prices or **AI** for a second opinion. Click back into the game, press `Esc`, or hit `Alt+E` on the next item to dismiss.

## [RU]

Лёгкий оверлей и прайс-чекер для **Path of Exile 2** (Windows, macOS, Linux; русский и английский клиенты).

**Что делает:**
- За ~1 мс отделяет мусор от годного лута (`РАНГ S`–`D`, 0–100), даёт понятный вердикт (`МУСОР`, `ГОДНОЕ`, `ПОД КРАФТ`, `ЦЕННОЕ`, `ВАЛЮТА`, для карт: `БЕЖАТЬ` / `ОСТОРОЖНО` / `ОПАСНО`) и показывает встроенные шкалы роллов из `poe2db.tw` с насечками тиров и подсказкой при наведении (`T2 · 33–41 · ilvl 60`).
- Проверяет живые цены на PoE 2 Trade прямо в оверлее (сам отмечает сильные моды, фильтрует по DPS / броне / щиту, отсекает фейк-лоты и показывает вилку «Быстро / Рынок») + локальный кэш `poe.ninja` для валюты, рун, сущностей, оменов и уников.
- Кнопка **AI** прямо в оверлее для разбора синергии и советов по крафту: работает из коробки без ключей и VPN (50 бесплатных проверок в день) либо со своим ключом OpenRouter / Gemini / OpenAI / DeepSeek / Ollama.

**Как работает:**
1. Поставьте в PoE 2 режим **Оконный на весь экран** (Windowed Fullscreen) и запустите приложение (висит в трее, ~6 МБ, 0% CPU в простое).
2. Наведите курсор на предмет в игре и нажмите `Alt+E`. Ассистент просто копирует текст предмета через `Ctrl+Alt+C` / `Ctrl+C` (без чтения памяти и хуков, полностью по правилам GGG).
3. Локальный разбор появляется мгновенно. Если предмет интересный, жмите **Trade** для проверки рынка или **AI** для второго мнения. Клик по игре, `Esc` или `Alt+E` по следующей вещи сразу закрывают оверлей.

## Screenshots

| English Client (Rank S + AI Verdict + Live Trade) | Russian Client (Rank S + AI Verdict + Live Trade) |
| :---: | :---: |
| ![English overlay with Rank S, AI verdict, tier-notched roll bars, and Trade estimate](docs/screenshots/quiver-en.jpg) | ![Russian overlay with Rank S, AI verdict, tier-notched roll bars, and Trade estimate](docs/screenshots/quiver-ru.jpg) |

## Feature Details

- **Verdicts at a glance**: `TRASH` (vendor/disenchant), `DECENT` (solid mid-tier), `CRAFT` (clean base with open slots worth an Exalt/Omen), `VALUABLE` (endgame roll combo or Trade value above your Exalted threshold), `CURRENCY` (stack total), `SALVAGE` (socketed/quality white gear), `CHECK TRADE` (uncached or Vaal-overrolled unique), and `RUN` / `CAUTION` / `DANGER` for Waystones.
- **Smart PoE 2 Trade**: Detects Vaal-corrupted overrolls on uniques and queries the exact rolled stat instead of showing a 1 ex floor price. Built-in sliding-window rate limiter and 3-minute query cache prevent 10-minute GGG `429` lockouts.
- **Zero overlay clutter**: Waits while your mouse is still so it never vanishes mid-read; starts a subtle countdown bar once you move away, pauses on hover, and closes immediately on any click back into the game.
- **Privacy & security**: API keys are stored in the OS keychain. All PoE 2 Trade requests go directly from your machine to GGG.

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

## License & Notice

MIT ([LICENSE](LICENSE)).

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
