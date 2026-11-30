# Agent notes — Monetopolis

A playable Rust + macroquad 2D financial sim (Kiyosaki-inspired ideas, not a licensed product). WASM, static hosting. Owner speaks Russian; UI strings are Russian.

## Commands (from `app/`)

```bash
cargo test                  # must stay green
cargo test --release
cargo run --release         # native 1280×720; sfx from ../assets/sfx
./build.sh                  # wasm into dist/; portable macOS/Linux bash
cd dist && python3 -m http.server 8000   # do not leave it running
```

Balance: `cargo run --release --bin balance_sim -- 60 teacher` then `python3 ../tools/balance_sim/plot.py`.

Save studio (replay, golden saves, migration — not a balance sim): `cargo run --bin save_studio -- --help`. Tests: `cargo test --bin save_studio`. Guide: `../tools/save_studio/README.md`.

Dev save at a given month: `cargo run --release --example make_save -- <seed> <tick> [modal|escape]`.

## Layout

- `data/*.json` — content, compiled in via `include_str!`. Live catalog is 96 assets (12 per tier) on `feat/more-purchases`; do not shrink or reshuffle ids of the original 32.
- `app/src/lib.rs` (`rdg_core`) — economy, bot, save, rivals. **No macroquad, no wall clock, no `rand` crate.**
- `app/src/ui/` — screens, audio, localStorage plugin. All rendering in logical 1280×720, letterboxed.
- `app/web/rdg_compat.js` — must load *before* `mq_js_bundle.js`. Polyfills WebGL1 VAO/instancing so the market still renders under Brave Shields fingerprinting (1.93+). Do not rely on `getSupportedExtensions()` being complete.
- `GDD.md` — design source of truth. `docs/DESIGN_V2.md` — approved character-UI plan.
- `tools/economy_sim.py` — Resercher's reference sim; do not overwrite.
- `TASK_FOR_OTHER_MODEL.md` — brief for another model (save/replay studio in `tools/save_studio/`, branch `feat/save-studio`). Do not start that work here and do not touch `tools/save_studio/`.
- `TASK_GROK_BUILD_WEB.md` — large distributed brief (Grok Build / parallel agents) to speed up and polish the **web** game: graphics, load, input latency, PWA. Branches `perf/*`, `gfx/*`, `web/*`, `qa/*`, integration `integration/web-v2`. Preview only; do not merge to `main` or deploy Vercel production without nixter. Do not overlap save-studio. On 2026-11-30 that branch builds wasm raw 1_091_904 / gzip-9 440_703; `site/` is larger than main because loose PNGs and atlases ship together. Replay FNV is unchanged.

## Conventions

- Determinism: all chance is `hash01(seed, t, id, key)` (`src/rng.rs`). No `exp`/`ln`/`sin` in the sim core (Irwin–Hall gauss).
- Player-facing text in Russian. Never use the strings “Cashflow”, “Rich Dad”, or “Fast Track” in the UI.
- No background music. SFX only; prefer WAV (Safari < 18.4 cannot decode OGG).
- Palette and sprite names: `assets/STYLE_GUIDE.md` (`ui_`, `bld_`, `char_`, `fx_`, `sfx_`, `font_`).
- Save envelope `{v, crc, body}` in `src/save.rs`. New fields: `#[serde(default)]`. Bump `v` only with a migration.
- Rust 2021, `f64` money, clamp with `MONEY_MAX`.

## Source control

- Public repo: https://github.com/Nixter77/Monetopolis (created 2026-11-30 at nixter's request). On-disk source of truth: `/Users/nikolay/gemini_projekts/mometopolis`.
- Commit green work and use a **normal push** only. No force-push, no history rewrite.
- `main` is the only long-lived branch. For new work, open a feature branch and **ask nixter before merging into `main`**.
- Vercel (Hobby): production is the prebuilt static tree in `site/` (`vercel.json` at the repo root), currently CLI-only (git integration is **not** linked — do not enable or change it). After game changes run `bash tools/prepare_site.sh` and commit `site/`. Do not enable paid Vercel features.

## Do / don't

- Do not add secrets, API keys, or `.env` files.
- Do not edit `GDD.md` or overwrite `tools/economy_sim.py`.
- Do not merge `rdg_core` and UI. If you change economy formulas, add or update a test.
- `cargo test` must pass before you claim done. After wasm changes, run `./build.sh` and report raw + gzip sizes.
- Concept art in `docs/concept/` is AI-generated mockup reference, not final shippable sprites (no guaranteed license / grid). Placeholder crops are OK until an art source is chosen (D-V2-1).
- Ship-building sprite provenance: `docs/ART_PROVENANCE.md`. The 64 extra catalog items (30.11.2026) each have a unique `bld_{id}.png`; do not reintroduce tint-reuse of the original 32.

## Tests worth knowing

Unit tests in `src/` (tax examples, format, save crc) plus `tests/economy.rs` (purchase examples from the GDD, DSR, slots, escape, bankruptcy, determinism, event gates) and rival tests (shared market, determinism of generated rivals, no double-buy). A change that shifts player RNG order will break determinism tests — process rivals *after* the existing player tick, with their own `id` salts.
