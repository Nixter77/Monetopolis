# Сборка wasm «Монетополиса»

Релизный профиль (`app/Cargo.toml`): `opt-level = "z"`, `lto`, `codegen-units = 1`, `panic = "abort"`, `strip`.

`app/build.sh` после rustc гоняет `wasm-opt -Oz --strip-debug --strip-producers` (и узкие `--enable-*`, без SIMD).

## Зафиксированная версия wasm-opt

На боксе постановки V3 (1.12.2026) используется **binaryen / wasm-opt 120**. Разные версии wasm-opt дают **разный** байтовый размер при том же исходнике (это уже случалось: `9c7f771` vs `1f08e6a`).

Правило для координатора: **не коммитить** `site/rich-dad-game.wasm`, если исходники игры не менялись, а сдвинулась только версия wasm-opt. Скрипт пишет NOTE, если `wasm-opt --version` не содержит `120`.

Пол `tools/verify_release.sh` не ослаблять: raw ≤ 1 258 291, gzip-9 ≤ 460 800.

Шрифт по-прежнему вшит через `include_bytes!` в `main.rs` (~31 КБ). Атласы в wasm не класть.
