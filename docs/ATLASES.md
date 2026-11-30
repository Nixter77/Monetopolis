# Атласы V3

Исходник в репозитории: PNG-32 lossless в `assets/atlases/*.png` (не квантовать в 256 цветов).

**Клиенту отдаётся WebP near-lossless 60** (`cwebp -near_lossless 60`): ошибка канала на непрозрачных пикселях **≤ 2**, визуально без потерь. В `site/` копируются только JSON + WebP, не PNG и не AVIF атласов и не весь каталог loose PNG (~11 МБ).

На базе `c2a917d`:

| формат | сумма 15 атласов | качество vs PNG-32 (непрозрачные) |
|---|---|---|
| PNG-32 | 14 695 202 (~14,7 МБ) | исходник |
| старый WebP q82 (грязный, не использовать) | 2 560 850 | max десятки–80 |
| AVIF q90 (`avifenc -q 90 --qalpha 100 --yuv 444 -s 6`) | 5 959 589 (~5,96 МБ) | max RGB до 33 (`buildings_t2`), p99 ~5, unique colors падают |
| WebP near-lossless 60 | **6 504 984 (~6,50 МБ)** | max RGB ≤ 2, gt2 = 0 |

Цель ТЗ «трансфер ≤ 4,5 МБ» при visually-lossless не достигается без видимой грязи (WebP q95 = 4,36 МБ, но p99 ~20). AVIF q90 меньше на ~0,5 МБ, но даёт заметную ошибку — **в клиент не идёт**. Файлы `assets/atlases/*.avif` оставлены для сравнения (команда `python3 tools/asset_pipeline/encode_avif.py`).

Рантайм: в манифесте предпочитаем `image_webp`. На нативе декодирует crate `image-webp`. На wasm `index.html` перекодирует XHR `.webp` → PNG до `load_file`, чтобы не раздувать wasm декодером (пол `verify_release` не ослабляем). Фолбэк — PNG, если файл есть. Битый файл не паникует. UV и батч сетки — в `sprites.rs` / `batch.rs` (один draw на тень+спрайт).

Перепаковка:

```bash
python3 tools/asset_pipeline/pack_atlases.py
python3 tools/asset_pipeline/pack_atlases.py --check
```
