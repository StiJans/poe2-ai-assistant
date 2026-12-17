# Contributing

Pull requests and issue reports are welcome (new client languages, scorer adjustments, Linux/macOS platform work, or real item test fixtures).

## Guidelines

1. **GGG ToS compliance**: Do not add memory reading, process injection, graphics hooks, or multi-action macros. Keep interactions strictly `1 user keypress = 1 read-only action`.
2. **Low overhead**: Avoid heavy runtime dependencies or large bundled assets.
3. **Deterministic math in Rust**: Weapon DPS, roll scoring, and stat calculations belong in Rust (`src-tauri/src/parser/`, `build/`, `passive/`), not in LLM prompts.

## Adding a Client Language

1. Add a `LocaleSpec` in `src-tauri/src/parser/locale.rs`.
2. Update `detect_locale()` and `parse_rarity()`.
3. Add clipboard fixtures in `src-tauri/src/parser/mod.rs` and verify with `cargo test`.
4. Optionally add UI strings in `src/i18n/index.ts`.

## Checks Before Opening a PR

```bash
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test
cd .. && npm run build
```
