# Атласы V3

Исходник в репозитории: PNG-32 lossless в `assets/atlases/*.png` (не квантовать в 256 цветов). Клиенту отдаётся **WebP near-lossless 60** (`cwebp -near_lossless 60`): ошибка канала на непрозрачных пикселях **≤ 2**, визуально без потерь.

На базе `c2a917d`:

| формат | сумма 15 атласов |
|---|---|
| PNG-32 | 14 695 202 (~14,7 МБ) |
| старый WebP q82 (не использовался, грязный) | 2 560 850 |
| WebP near-lossless 60 | **6 504 984 (~6,50 МБ)** |

Цель ТЗ «трансфер ≤ 4,5 МБ compressed» при visually-lossless не достигается без видимой грязи (WebP q95 = 4,36 МБ, но p99 ошибки ~20, max ~70). 6,50 МБ — честный бюджет качества. Gzip/brotli WebP почти не жмёт.

Рантайм: в манифесте предпочитаем `image_webp`. На нативе декодирует crate `image-webp`. На wasm `index.html` перекодирует XHR `.webp` → PNG до `load_file`, чтобы не раздувать wasm декодером (пол verify_release не ослабляем). Фолбэк — PNG, если файл есть. В `site/` копируются только JSON + WebP, не PNG атласов и не весь каталог loose PNG (~11 МБ). Нативный фолбэк персонажей — `assets/sprites/placeholders`. Битый файл не паникует.

Перепаковка:

```bash
python3 tools/asset_pipeline/pack_atlases.py
python3 tools/asset_pipeline/pack_atlases.py --check
```
