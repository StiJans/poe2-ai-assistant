# PoE2 AI Assistant

**[EN](#en) · [RU](#ru)** · [Download Latest Release](https://github.com/StiJans/poe2-ai-assistant/releases/latest)

## [EN]

Lightweight native Rust/Tauri overlay, craft helper, and price checker for **Path of Exile 2** (Windows, macOS, Linux; English & Russian clients).

**What it does:**
- Separates vendor trash from real drops in ~1 ms (`RANK S`-`D`, 0-100) with clear verdicts (`TRASH`, `CHEAP`, `DECENT`, `CRAFT`, `VALUABLE`, `CHASE`, `CURRENCY`, `IDENTIFY`, plus `RUN` / `CAUTION` / `DANGER` for Waystones), `[P|T]` affix badges, merged hybrid stats, and embedded `poe2db.tw` tier-notched roll bars (`T2 · 33-41 · ilvl 60`).
- **Craft Helper & Craft Diff**: suggests next steps (Exalt, Greater/Perfect Exalt, Omens, Quality, Runes, Anoint, Vaal) with PoE 2 currency icons, live `poe.ninja` prices, and offline 1-step hit odds (`% hit` + avg cost). Re-checking after a craft automatically shows before/after score deltas and `NEW` / `↻` mod badges.
- **Live PoE 2 Trade & Instant Caches**: checks official PoE 2 Trade inside the overlay (defaults to `Instant` buyout, filters `pDPS`/`eDPS`/`DPS`, defences, and uncorrupted copies, supports `This base` and listing tooltips with age, `ilvl`, sockets, and Vaal tags) + local `poe.ninja` and `poe2scout` caches for currency, runes, essences, omens, uniques, and unidentified unique bases (`0ms`).
- **Optional AI button**: on-demand synergy & craft review with 50 free daily checks built in (no setup), or connect your own OpenRouter, OpenAI, Gemini, DeepSeek, or local Ollama key.

**How it works:**
1. Set Path of Exile 2 to **Windowed Fullscreen** and launch the app (runs quietly in the system tray, 0% idle CPU).
2. Hover any item in-game and press `Alt+E`. It copies the tooltip via `Ctrl+Alt+C` / `Ctrl+C` (read-only, zero memory reading or hooks, GGG ToS compliant).
3. Local evaluation pops up instantly with 0 Trade API requests. Click **Trade** for live market prices or **AI** for a second opinion. Click back into the game, press `Esc`, or hit `Alt+E` on the next item to dismiss.

## [RU]

Лёгкий нативный оверлей (Rust/Tauri), помощник по крафту и прайс-чекер для **Path of Exile 2** (Windows, macOS, Linux; русский и английский клиенты).

**Что делает:**
- За ~1 мс отделяет мусор от годного лута (`РАНГ S`-`D`, 0-100), даёт понятный вердикт (`МУСОР`, `ДЕШЁВОЕ`, `ПРОХОДНОЕ`, `ПОД КРАФТ`, `ЦЕННОЕ`, `ДЖЕКПОТ`, `ВАЛЮТА`, `ОПОЗНАТЬ`, для карт: `БЕЖАТЬ` / `ОСТОРОЖНО` / `ОПАСНО`), показывает бейджи `[P|T]`, склейку гибридных модов и шкалы роллов из `poe2db.tw` с насечками тиров (`T2 · 33-41 · ilvl 60`).
- **Помощник по крафту и Craft Diff**: подсказывает следующий шаг (Экзальт, Greater/Perfect Exalt, Предзнаменования, качество, руны, помазание, Ваал) с иконками валюты PoE 2, живыми ценами `poe.ninja` и оффлайн-шансом прока (`% шанс` + средняя цена). Повторный `Alt+E` после крафта показывает дельту оценки и бейджи `NEW` / `↻` на изменённых модах.
- **Живой PoE 2 Trade и локальный кэш**: ищет аналоги на официальном PoE 2 Trade прямо в оверлее (по умолчанию реальный мгновенный `Выкуп`, фильтры `pDPS`/`eDPS`/`DPS`, защиты и неосквернённых копий, `Только база`, тултипы лотов с возрастом, `ilvl`, гнёздами и Ваалом) + кэш `poe.ninja` и `poe2scout` для валюты, рун, сущностей, оменов, уников и возможных уников на неопознанных базах (`0ms`).
- **Кнопка AI**: разбор синергии и крафта по клику, работает из коробки без ключей и VPN (50 бесплатных проверок в день) либо со своим ключом OpenRouter / Gemini / OpenAI / DeepSeek / Ollama.

**Как работает:**
1. Поставьте в PoE 2 режим **Оконный на весь экран** (Windowed Fullscreen) и запустите приложение (висит в трее, 0% CPU в простое).
2. Наведите курсор на предмет в игре и нажмите `Alt+E`. Ассистент копирует текст предмета через `Ctrl+Alt+C` / `Ctrl+C` (без чтения памяти и хуков, полностью по правилам GGG).
3. Локальный разбор появляется мгновенно без единого запроса к Trade API. Если предмет интересный, жмите **Trade** для проверки рынка или **AI** для второго мнения. Клик по игре, `Esc` или `Alt+E` по следующей вещи сразу закрывают оверлей.

## Screenshots

| English Client (Rank S + AI Verdict + Live Trade) | Russian Client (Rank A + AI Verdict + Live Trade) |
| :---: | :---: |
| ![English overlay with Rank S, AI verdict, merged tier bars, Live Trade, and Craft Next Steps](docs/screenshots/overlay-en.png) | ![Russian overlay with Rank A, AI verdict, tier-notched roll bars, Live Trade, and Craft Next Steps](docs/screenshots/overlay-ru.png) |

| Craft Helper & Offline Hit Odds (EN) | Помощник по крафту и шанс прока (RU) |
| :---: | :---: |
| ![English craft overlay showing Exalt prefix target with 27% hit chance and live currency price](docs/screenshots/craft-en.png) | ![Russian craft overlay showing Exalt prefix target with 27% hit chance and live currency price](docs/screenshots/craft-ru.png) |

## Feature Details

- **Verdicts at a glance**: `TRASH` (vendor/disenchant), `CHEAP` (confirmed below your Exalted threshold on Trade), `DECENT` (solid mid-tier), `CRAFT` (clean base with open slots worth an Exalt/Omen), `VALUABLE` / `CHASE` (endgame roll combo or confirmed high Trade value), `CURRENCY` (stack total), `SALVAGE` (socketed/quality white gear), `IDENTIFY` (possible uniques on unidentified unique bases with cached `poe2scout` prices), `CHECK TRADE` (uncached or Vaal-overrolled unique), plus Precursor Tablets (`N uses`) and `RUN` / `CAUTION` / `DANGER` for Waystones.
- **Deterministic Craft Helper & Diff**: offline 1-step hit probabilities from embedded `poe2db.tw` mod weights across 56 slot pools (respecting `ilvl`, occupied `ModFamily` exclusions, and safe `Omen of Whittling` checks), plus automatic before/after diff tracking when re-checking after Exalt, Chaos, Regal, Divine, or Vaal crafts.
- **Smart PoE 2 Trade**: defaults to `Instant` buyout (`From ~X · Median ~Y`), groups elemental resistances into pseudo total resistance, applies `pDPS` / `eDPS` / `DPS` (within 10%) and `corrupted: false` for clean gear, detects Vaal overrolls on uniques, and respects GGG's dynamic `X-Rate-Limit-Rules` with a 3-minute query cache.
- **Zero overlay clutter**: waits while your mouse is still so it never vanishes mid-read; starts a subtle countdown bar once you move away, pauses on hover, and closes immediately on any click back into the game.
- **Privacy & security**: API keys are stored in the OS keychain. All PoE 2 Trade requests go directly from your machine to GGG.

## Safe for your account (GGG ToS)

- No memory reading, DLL injection, or DirectX/Vulkan hooks.
- No gameplay automation, multi-action macros, or background polling.
- Strictly `1 keypress = 1 read-only action` (`Alt+E` copies tooltip text via `Ctrl+C` / `Ctrl+Alt+C`).
- Zero automatic Trade API requests on `Alt+E` (live Trade runs only when you click **Trade**).
- All Trade API requests go directly from your machine to GGG with dynamic rate-limit compliance.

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
