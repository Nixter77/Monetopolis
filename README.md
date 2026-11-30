# Монетополис (рабочее название)

[![GitHub](https://img.shields.io/badge/GitHub-Nixter77%2FMonetopolis-181717?logo=github)](https://github.com/Nixter77/Monetopolis)

2D-симулятор личных финансов по идеям «Богатого папы»: от ларька с лимонадом до владения странами. Rust + macroquad → WebAssembly, статика на Vercel. Только звуковые эффекты, без музыки.

Публичный репозиторий: [github.com/Nixter77/Monetopolis](https://github.com/Nixter77/Monetopolis). Для работы на своём компьютере и с другими моделями: **`HANDOFF.md`** (как собрать на Mac) и **`AGENTS.md`** (правила для агентов). Дизайн персонажей: **`docs/DESIGN_V2.md`**. Макеты в **`docs/concept/`** — ИИ-сгенерированные концепты, не финальный арт.

**Состояние на 30.11.2026:** играбельный прототип с полной экономикой по GDD (8 тиров, **96 активов** — по 12 на тир T1–T8, исходные 32 вида сохранены; 20 событий), дизайном v2 (герой на переднем плане, мультяшный город, 4 ИИ-соперника, рейтинг) и живым балансом D-1 (гибрид C). Репозиторий публичный. Production: [https://monetopolis.vercel.app](https://monetopolis.vercel.app) (ветка `feat/vercel-deploy`, в `main` не слита). Расширенный каталог — ветка `feat/more-purchases` (preview, не production, пока nixter не скажет «можно»).

## How to run

Кратко: `cd app && cargo test && cargo run --release`. Веб-сборка: `./build.sh`, затем `cd dist && python3 -m http.server 8000` (сервер после игры остановить, Ctrl+C). Подробности — в разделе [Сборка и запуск](#сборка-и-запуск).

## Онлайн (Vercel)

Игра на Vercel отдаётся как готовая статика из каталога `site/` (Hobby, команда Nixter77's projects). Облачная сборка Rust не используется: образ Vercel плохо подходит для wasm + macroquad. После правок игры: `bash tools/prepare_site.sh` и коммит `site/`.

Рабочий адрес (production): [https://monetopolis.vercel.app](https://monetopolis.vercel.app). Слияние в `main` и замена production — только с разрешения nixter. Расширение витрины покупок живёт в `feat/more-purchases`.

## Что где лежит

| Путь | Что |
|---|---|
| `GDD.md` | Геймдизайн-документ (Resercher) — источник правды по механикам |
| `docs/ARCHITECTURE.md` | Модули, состояние, тик, экраны, сохранение, размер wasm, сервер на будущее, риски |
| `docs/BALANCE.md` | Результаты балансного симулятора и сверка с GDD |
| `docs/ROADMAP.md` | Что сделано, вехи M1–M4 и v2, **открытые решения D-1…D-8 и D-V2-*** |
| `docs/screenshots/` | Снимки экранов из headless Chrome (wasm-сборка) |
| `data/` | Контент в JSON: `balance.json`, `assets.json`, `events.json`, `rivals.json` (встраивается при сборке) |
| `app/` | Код игры: ядро `src/lib.rs` (+ модули), UI `src/ui/`, тесты `tests/`, `build.sh`, `vercel.json` |
| `tools/balance_sim/` | Симулятор на ядре игры + `plot.py` → `results/progression.png` |
| `tools/economy_sim.py` | Эталонный симулятор Resercher (Python) |
| `assets/` | Стайлгайд, папки спрайтов, звуки (`sfx/*.wav`, `gen_sfx.py`), шрифт Nunito (OFL) |

## Сборка и запуск

Нужно: Rust stable (проверено на 1.100.1) и `rustup target add wasm32-unknown-unknown`. На Linux для нативного звука ещё нужен `libasound2-dev`; на macOS ничего дополнительно ставить не нужно.

```bash
cd app

# Тесты экономики и соперников (33: 5 модульных + 28 интеграционных)
cargo test
bash ../tools/verify_release.sh   # тесты, сборка, размер wasm, звуки, спрайты, запрещённые строки

# Нативная версия (окно 1280×720). Запускать из app/: звуки ищутся в ../assets/sfx
cargo run --release

# Веб-версия → app/dist/
./build.sh
```

Запустить веб-версию локально (сервер разовый — остановите его Ctrl+C, когда закончите):
```bash
cd app/dist && python3 -m http.server 8000
# открыть http://localhost:8000
```
Открывать `index.html` двойным кликом нельзя: браузер не загрузит wasm по `file://`.

Управление: мышь; **пробел** — пауза; **1–4** — скорость (8× — после выхода из крысиных бегов); **M** — рынок, **P** — портфель, **B** — банк, **E** — события, **L** — лавка соблазнов, **R** — рейтинг соперников; **N** — звук; **Esc** — назад/меню. Сохранение автоматическое: в браузере — localStorage, в нативной версии — файл `monetopolis.save.json` в рабочей папке (обычно `app/`).

Баланс:
```bash
cd app && cargo run --release --bin balance_sim -- 60 teacher   # 60 забегов, ≈ 1 с
python3 ../tools/balance_sim/plot.py                             # график в tools/balance_sim/results/
```
Сохранение «на нужном месяце» для проверки экранов: `cargo run --release --example make_save -- <seed> <тик> [modal|escape] [rivals] > save.txt`. Потом в консоли браузера выполнить `localStorage.setItem("monetopolis.save", "<содержимое>")` и перезагрузить страницу.

## Цифры прототипа

* `cargo test` и `cargo test --release`: 33 теста (5 юнит + 28 интеграционных), все зелёные, 0 предупреждений компилятора. Проверено 29.11.2026 (`bash tools/verify_release.sh`: `sfx: 10, png: 76`, `verify_release: OK`).
* wasm: **1 168 146 байт (≈ 1,11 МБ) raw, 428 378 байт (≈ 418 КБ) gzip -9**. В бюджете GDD §9.10 (≤ 1,2 МБ / ≤ 450 КБ): фоны, все 32/32 уникальных зданий, персонажи и UI-иконки вынесены в `dist/assets/sprites/` и грузятся асинхронно.
* Звуки: все 10 WAV-эффектов из GDD §6.1 в `dist/assets/sfx/`.
* Баланс (бот × 1,3, темп GDD, без соперников): базовый (без улучшений) — выход ≈ **28 мин**, первый завод ≈ **88 мин**, три страны ≈ **2 ч 49 мин**; с улучшениями и BRRRR-рефинансированием — ранний выход ≈ **141 тик** и быстрый рост портфеля.
* Для будущих моделей: см. [`docs/NEXT_MODELS_HANDOFF.md`](docs/NEXT_MODELS_HANDOFF.md).


## Что менялось в чужих файлах

* `app/` (каркас Backender): в `Cargo.toml` добавлены lib/bin-цели, serde, serde_json и фича `audio` у macroquad. `src/main.rs` теперь точка входа игры, а не пустое окно. `build.sh` собирает только бинарь игры и копирует `rdg_storage.js` и WAV-звуки. В `web/index.html` новый заголовок и подключён плагин хранилища. В `vercel.json` добавлены кэш-заголовки для `/assets/*` и `no-cache` для `index.html`. Добавлен `.cargo/config.toml`: без `--allow-undefined` wasm со звуком не линкуется на rustc 1.100. Профиль release не трогал.
* `assets/fonts/`: добавлены `font_main_bold.ttf` (подмножество Nunito, 31 КБ) и `OFL.txt`. `README.md` в этой папке не менялся.
* `GDD.md`, `tools/economy_sim.py`, `assets/STYLE_GUIDE.md` и `assets/sprites/` не менялись. Четыре старых WAV приведены к 22 050 Гц, 16 бит, моно, пик как у новых; имена файлов те же (переименование ждёт D-4).
