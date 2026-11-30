# Размер wasm (поток 3, ветка perf/wasm)

Замер 30.11.2026, worktree `perf-wasm`, rustc **1.99.1**, wasm-opt **133** (official binaryen `version_133-x86_64-macos`, не brew: на Intel Homebrew собирает binaryen из исходников и тянет обновление cmake). Профиль релиза не менялся по числам: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. Сборка: `cargo build --release --target wasm32-unknown-unknown --bin rich-dad-game`.

Цели §3: raw ≤ 1_000_000, gzip-9 ≤ 360_000, brotli q11 ≤ 280_000. Жёсткий пол `verify_release.sh` (raw ≤ 1_258_291, gzip ≤ 460_800) не ослаблялся.

## До / после

| | raw | gzip-9 | brotli q11 |
|---|---:|---:|---:|
| `site/rich-dad-game.wasm` на `4ae5d85` | 1_212_606 | 443_115 в ТЗ; тот же файл нашим `gzip -9 -c`: **441_552** | 355_644 |
| этот rustc, **до** wasm-opt (`gzip -9 -c` файла `base.wasm`) | 1_210_909 | 440_766 | 354_928 |
| **после**, `dist/rich-dad-game.wasm`, тот же `gzip -9 -c`, что в `verify_release.sh` | **1_066_803** | **429_729** | **352_207** |
| цель | 1_000_000 | 360_000 | 280_000 |
| до цели не хватает | 66_803 | 69_729 | 72_207 |

`gzip -9 -c` кладёт в заголовок имя файла, поэтому один и тот же модуль даёт 429_719 как `ozc.wasm` и **429_729** как `rich-dad-game.wasm` (разница 10 байт — длина имени). В таблице «после» число verify. zlib/python без имени файла: 429_710. Brotli от имени не зависит. Расхождение ТЗ 443_115 и нашего 441_552 на том же `site/` wasm — разный gzip, не другие байты: raw и brotli q11 совпали.

Magic `\x00asm` на результате есть. `balance_sim` / `balance_d1` в байтах модуля **нет** (отдельные `[[bin]]`, в веб-сборку не передаются: `build.sh` зовёт только `--bin rich-dad-game`).

`build.sh` гоняет три набора и оставляет меньший валидный файл. Победитель — строка «после» (на 531 байт raw меньше, чем тот же `-Oz` без `--converge`: 1_067_334 / gzip-9 CLI 429_903 / brotli 352_276). `--strip-target-features` один, без `--converge`, raw не уменьшил.

## Что не стало меньше, и почему это не баг флагов

| эксперимент | raw | gzip-9 | brotli q11 |
|---|---:|---:|---:|
| `-Oz` + те же enable, без `--converge` | 1_067_334 | 429_903 | 352_276 |
| `-Oz --all-features` (sign-ext, multivalue, reference-types) | 1_067_334 | тот же raw, что строка выше | 352_276 |
| `-O2` / `-Os` / `-O3` wasm-opt | 1_102_250 / 1_073_636 / 1_077_647 | ~429–430 КБ | ~351–352 КБ |
| rustc `opt-level=3`, затем wasm-opt `-Oz` | **1_536_997** | **549_857** | **419_232** |

`-all` не уменьшил модуль и в `build.sh` не включён: разрешённые, но отсутствующие в входе фичи оптимизатор может начать эмитить. `--closed-world` не включался: может выкинуть экспорт `main`, который зовёт только JS. `--low-memory-unused` и `--fast-math` не включались (низкая память у Rust занята, fast-math ломает детерминизм `f64`).

Вход уже содержит `memory.copy` / `memory.fill` и `i32.trunc_sat_*` (bulk-memory и nontrapping-fp-to-int). Это не мы добавили: тот же отказ wasm-opt даёт и `site/rich-dad-game.wasm` с `4ae5d85`. Старый `build.sh` делал `wasm-opt … || echo пропущено` и при binaryen 133 **молчком** оставлял модуль без `-Oz`.

## Секции итогового модуля (1_066_803)

| секция | байт |
|---|---:|
| type | 1_084 |
| import | 2_585 |
| function | 1_949 |
| table + memory + global | 27 |
| export | 351 |
| element | 809 |
| datacount | 2 |
| **code** | **789_992** |
| **data** | **269_965** |

Отдельно сжатые секции (верхняя оценка вклада, сумма чуть выше сжатия целого файла):

| | raw | gzip-9 | brotli q11 |
|---|---:|---:|---:|
| секция code | 789_992 | 315_175 | 253_738 |
| секция data | 269_965 | 110_680 | 94_458 |
| весь модуль (`gzip -9 -c` как verify, имя `rich-dad-game.wasm`) | 1_066_803 | 429_729 | 352_207 |

Код один уже почти съедает бюджет gzip 360_000 и brotli 280_000. Данные добавляют ~111 КБ gzip / ~94 КБ brotli.

## Откуда data (до wasm-opt, те же байты файлов)

| кусок | raw | gzip-9 | brotli q11 | можно убрать в этом потоке? |
|---|---:|---:|---:|---|
| `assets/fonts/font_main_bold.ttf` (ровно один раз, `include_bytes!` в `main.rs`) | 31_128 | 18_477 | 17_529 | нет: патч `main.rs` не наш. Текст — `FONT_PATCH.md` |
| `ProggyClean.ttf` macroquad (ровно один раз, `FontsStorage::new` в `text.rs` 0.4.16) | 41_208 | 5_964 | 4_936 | нет: безусловный `include_bytes!` зависимости |
| `data/{assets,balance,events,rivals}.json` (все четыре лежат в wasm целиком) | 51_094 | 10_528 | — | нет: `include_str!` в ядре |
| прочий rodata (формат, паники, имена serde, таблицы) | ~146 КБ | ~76 КБ | — | нет без правки ядра и UI |

Даже если вынуть **оба** шрифта и **все** JSON (JSON и Proggy нам запрещены):

- raw ≈ 1_066_803 − 31_128 − 41_208 − 51_094 = **943_373** (цель raw взялась бы);
- gzip ≈ 429_729 − 18_477 − 5_964 − 10_528 = **394_760** — всё ещё **выше 360_000**;
- brotli кода один 253_738, плюс остаток data после шрифтов и JSON (~76 КБ gzip / сопоставимый brotli) держит brotli **выше 280_000**.

Реалистичный потолок **этого** потока плюс патч шрифта координатора (только наш TTF, Proggy остаётся):

| | raw | gzip-9 | brotli q11 |
|---|---:|---:|---:|
| сейчас | 1_066_803 | 429_729 | 352_207 |
| минус `font_main_bold.ttf` | ≈ 1_035_675 | ≈ 411_252 | ≈ 334_678 |
| цель | 1_000_000 | 360_000 | 280_000 |

Raw 1_000_000 после выноса только нашего шрифта **не достигается** (~36 КБ). Он достижим только вместе с вырезанием `ProggyClean.ttf` из macroquad (правка чужого крейта, не делалась). gzip-9 и brotli q11 **не достижимы** даже без обоих шрифтов и без JSON: пол — энтропия code (~315 КБ gzip / ~254 КБ brotli) плюс строки и мономорфизации.

## Крупнейшие функции до wasm-opt

Имена из name-секции сборки `strip=false` (тот же `opt-level=z`). Индекс — function index wasm. Размеры — тела в секции code, сумма тел 925_692. После `-Oz` число функций падает (2159 → 1946 локальных), один инлайн раздувается до **106_989** байт, зато сумма code 789_992. Имена у итогового файла сняты `--strip-debug`; таблица ниже — кто ест размер **до** инлайна binaryen.

| байт | функция (v0-манглинг разобран вручную) |
|---:|---|
| 29_456 | `fontdue::font::Font::from_bytes` (шрифт macroquad) |
| 28_032 | serde `Deserialize` для `rdg_core::data::Effect` |
| 26_104 | future/drop `rich_dad_game::ui::sprites::Sprites::load` |
| 22_825 | `ui::app::App::draw_modals` |
| 22_466 | `ui::app::App::draw_main` |
| 21_564 | `ui::app::App::frame` |
| 21_042 | async-обёртка `amain` macroquad |
| 17_017 | `main` |
| 14_626 | `App::draw_market` |
| 14_267 | `png::decoder::stream::StreamingDecoder::next_state` |
| 13_799 | `App::draw_portfolio` |
| 13_383 | `rdg_core::data::GameData::from_json` |
| 12_516 | `macroquad::texture::Texture2D::from_file_with_format` |
| 11_821 | png interlaced row (`image`) |
| 11_781 | `rdg_core::save::from_str` |
| 11_598 | `miniquad` `EventHandler::draw` |
| 10_500 | `rdg_core::economy::model::State::tick` |

Грубо по подстроке крейта в символе (первое совпадение, мономорфизации serde сидят в `rdg_core`):

| подстрока | байт code |
|---|---:|
| `rdg_core` | 291_411 |
| `rich_dad_game` (UI, `app.rs` / `sprites.rs` / `main`) | 243_745 |
| `macroquad` | 80_018 |
| `core` | 56_538 |
| `png` | 53_404 |
| `fontdue` | 38_404 |
| `serde_json` | 35_434 |
| `miniquad` | 30_559 |
| `ttf_parser` | 24_359 |
| `image` + `fdeflate` + `miniz_oxide` | 26_895 |
| `compiler_builtins` + `dlmalloc` | 19_833 |

`quad-snd` на wasm — это `web_snd.rs` (декод в браузере). `mixer.rs` / lewton / ogg в wasm **не** попадают (`#[cfg(not(target_arch = "wasm32))]`).

Импортов 117, все `env`. Шести нет в `mq_js_bundle.js` / `rdg_storage.js`, их закрывает `add_missing_functions_stabs` (и прокси в `rdg_boot.js` до `instantiateStreaming`): `glBlitFramebuffer`, `glCheckFramebufferStatus`, `glDeleteRenderbuffers`, `glFramebufferRenderbuffer`, `glReadBuffer`, `glRenderbufferStorageMultisample`.

Дальше режут размер только чужие файлы: дробление `app.rs` (поток 5), ленивый PNG (поток 2), вынос шрифта (`FONT_PATCH.md`), и не наш ProggyClean внутри macroquad. Ядро, `rand` и `REPLAY_FNV` не трогались.
