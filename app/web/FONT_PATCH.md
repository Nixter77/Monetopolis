# Патч выноса шрифта (координатор / поток 4)

Файл `assets/fonts/font_main_bold.ttf` **не переносить и не удалять**. Нативный запуск из `app/` ищет `../assets/fonts/…`, как WAV. Пока `main.rs` не пропатчен, `include_bytes!` остаётся, и копировать ttf в `dist/` не нужно: лишние 31_128 байт в `site/` без читателя.

Эффект, если патч применён поверх wasm-opt этого потока (оценка по gzip самого ttf, не отдельная пересборка — `main.rs` здесь не менялся):

| | raw | gzip-9 | brotli q11 |
|---|---:|---:|---:|
| wasm сейчас (`gzip -9 -c` как в verify) | 1_066_803 | 429_729 | 352_207 |
| минус файл шрифта (31_128 / gzip-9 18_477 / brotli q11 17_529) | ≈ 1_035_675 | ≈ 411_252 | ≈ 334_678 |

Цели 1_000_000 / 360_000 / 280_000 этим выносом **не** берутся. В wasm ещё лежит `ProggyClean.ttf` macroquad (41_208 байт, `FontsStorage::new`), его этот патч не трогает.

Шрифт нужен **до** `warmup_font` и заставки: `load_ttf_font`.await в начале уже async `main`.

## main.rs

Удалить:

```rust
const FONT: &[u8] = include_bytes!("../../assets/fonts/font_main_bold.ttf");
```

Вместо

```rust
    let font = load_ttf_font_from_bytes(FONT).expect("шрифт");
```

поставить

```rust
    let font = load_ui_font().await;
```

И добавить функцию (рядом с `warmup_font`; `load_ttf_font` уже в `macroquad::prelude::*`):

```rust
async fn load_ui_font() -> Font {
    #[cfg(target_arch = "wasm32")]
    let cands = ["assets/fonts/font_main_bold.ttf"];
    #[cfg(not(target_arch = "wasm32"))]
    let cands = [
        "assets/fonts/font_main_bold.ttf",
        "../assets/fonts/font_main_bold.ttf",
        "dist/assets/fonts/font_main_bold.ttf",
    ];
    for c in cands {
        #[cfg(not(target_arch = "wasm32"))]
        if !std::path::Path::new(c).exists() {
            continue;
        }
        if let Ok(font) = load_ttf_font(c).await {
            return font;
        }
    }
    panic!("шрифт assets/fonts/font_main_bold.ttf");
}
```

Кандидаты те же, что у `audio.rs` / `sprites.rs`. `OFL.txt` для рантайма не нужен.

## build.sh (только вместе с патчем main.rs)

После `mkdir -p dist/assets/...` добавить каталог и копирование. Исходник не двигать:

```bash
mkdir -p dist/assets/fonts
cp ../assets/fonts/font_main_bold.ttf dist/assets/fonts/
```

На wasm путь `assets/fonts/font_main_bold.ttf` относительно страницы. Без этого файла заставка паникует на `expect`/`panic!` шрифта.
