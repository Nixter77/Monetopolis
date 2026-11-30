# Пайплайн атласов

На `c2a917d` (те же байты PNG в `46da47c`) сумма 15 листов PNG-32 — **14 695 202** байт, не 3 674 400. Раздел «Вес» ниже описывает старый квантованный набор, этих файлов больше нет. Замер AVIF/WebP и отказ от смены формата: `docs/ATLASES.md`. Пайплайн по-прежнему пишет PNG, который грузит игра. Lossy WebP рядом с атласом в `site/` не копировать: рантайм его не декодирует.

Скрипт `pack_atlases.py` собирает атласы из `assets/sprites/**/*.png`.
Исходные PNG не перезаписываются и не удаляются. Пиксели зданий этот поток не рисует.

Нужен Pillow (в системе уже есть 11.x; иначе `pip install --user -r tools/asset_pipeline/requirements.txt`).
Виртуальное окружение, если ставите его внутрь `tools/asset_pipeline/`, в git не класть.

```bash
python3 tools/asset_pipeline/pack_atlases.py          # пересобрать и проверить
python3 tools/asset_pipeline/pack_atlases.py --check  # только проверка манифестов
```

Выход: `assets/atlases/`. На группу — один лист ≤ 2048×2048:

| файл | что внутри | фильтр в игре |
|---|---|---|
| `buildings_t1` … `buildings_t8` | здания тира + силуэт `bld_t2`…`bld_t8` | **Nearest** |
| `boot_ui` | иконки UI | Linear (как было у отдельных PNG) |
| `boot_characters` | герой, соперники, плейсхолдеры | Linear |
| `bg_title`, `bg_board_*`, `bg_market` | фоны 1280×720, по одному | **Linear** |

Упаковка: отступ 2 px, extrude 1 px (копия края, не смешение), без trim и без поворота.
Манифест — TexturePacker JSON Hash: `frames[].frame {x,y,w,h}`, `spriteSourceSize`, `sourceSize`, `pivot`, `meta.image`, `meta.size`.
Рядом с именем файла лежит id актива (`t1_lemonade` → тот же прямоугольник, что `buildings/bld_t1_lemonade.png`).

## Фильтр

Здания — `FilterMode::Nearest` (STYLE_GUIDE). Фоны 1280×720 — `FilterMode::Linear`:
на одном текстурном объекте фильтр общий, поэтому фоны не лежат в атласе зданий.
UI и персонажи оставлены Linear, как `try_tex` делал до атласов. Поле `meta.filter` это фиксирует.

## WebP и PNG

На каждый атлас:

- `*.webp` — качество 82, `alpha_quality=100` (альфа без дыр; RGB lossy). Не AVIF.
- `*.png` — fallback. Здания/UI/персонажи: Fast Octree, 256 цветов, **без дизеринга**,
  чтобы не рвать контур и альфу. Фоны уже были PNG-8: в атлас кладётся их палитра, без перекраски.

Игра грузит **PNG**. `macroquad` 0.4 тянет `image` 0.24 без WebP, а `Texture2D::from_file_with_format`
при ошибке декодера паникует, а не возвращает `Err`. Запрашивать WebP из Rust нельзя, пока
поток 3 не включит декодер в `Cargo.toml`. Safari умеет оба формата; сейчас ему уходит PNG.
WebP лежит рядом для деплоя и для этого декодера.

## Вес (замер `pack_atlases.py`, не оценка)

Сумма исходных PNG `assets/sprites/buildings/` (103 файла, 256×256): **8 101 536** байт.

Атласы зданий после упаковки:

- PNG (то, что реально грузит игра): **1 601 713** байт
- WebP q82: **1 438 410** байт

Все атласы вместе (здания + UI + персонажи + 5 фонов): PNG **3 674 400**, WebP **2 561 046**.
Фоны почти не сжались относительно исходных PNG-8 (палитра сохранена); выигрыш — в зданиях.

## Загрузчик

`app/src/ui/sprites.rs`: если манифест и PNG найдены, атлас режется по UV.
`app.rs` по-прежнему получает `&Texture2D` из `building_of`: у кадра свой ключ 1×1,
рисунок берётся из общего атласа в `Gfx::texture_tint` / `draw_sprite_bottom_tint`.
Нет атласа — старые отдельные PNG.

`Sprites::load()` = `load_boot()` + фоны доски/рынка + все тиры. `main.rs` пока зовёт именно `load()`.
`load_boot()` — фон титула, UI, герой. `ensure_tier(t)` — этот тир и соседи.
Патч, который подменяет `load()` на `load_boot()` и очередь тира с рынка: `MAIN_RS_PATCH.md`.

## Патч для `app/build.sh` и `tools/prepare_site.sh`

В эти файлы поток 2 не пишет. Координатор вставляет сам.

В `app/build.sh` после копирования `assets/sprites/**` в `dist/assets/sprites/`:

```bash
# Атласы потока 2. Исходные PNG в dist/assets/sprites/ не удалять:
# загрузчик падает на них, если манифеста нет.
if [ -d ../assets/atlases ]; then
  mkdir -p dist/assets/atlases
  cp -R ../assets/atlases/. dist/assets/atlases/
fi
```

Куда: **`dist/assets/atlases/`** (json + png + webp). На сайте это `/assets/atlases/`,
потому что wasm грузит путь `assets/atlases/<stem>.json` от корня страницы.

`tools/prepare_site.sh` уже делает `cp -a dist/. site/`. Отдельная строка не нужна,
если `build.sh` положил атласы в `dist/`. Если `dist/` собирали без этого хука,
перед копированием в `site/`:

```bash
mkdir -p "$ROOT/app/dist/assets/atlases"
cp -R "$ROOT/assets/atlases/." "$ROOT/app/dist/assets/atlases/"
```

`site/` на ветке `gfx/atlas` не коммитить.

## Проверка и картинки

`pack_atlases.py` проверяет: все 96 id из `data/assets.json` и исходные 32 имени
есть в манифесте, кадр ненулевой и внутри атласа ≤ 2048, нет поворота, trim и пересечений,
extrude совпадает с краем до квантизации. То же по JSON без GL: `app/tests/atlas_manifest.rs`
(`cargo test --offline`).

Скрин витрины игры не снят: браузерный прогон не запускался.
Контакт-листы (не в git, каждый < 2 МБ):

- `/tmp/monetopolis-atlas-contact.png` — все здания из исходников, сетка
- `/tmp/monetopolis-atlas-t1.png` — кропы T1 из атласа
- `/tmp/monetopolis-atlas-t8.png` — кропы T8 из атласа
