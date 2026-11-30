# sprites/buildings

Уникальные изометрические здания каталога: 32 исходных вида плюс 64 спрайта новых покупок (30.11.2026), все `256×256` RGBA PNG. Имя файла = поле `sprite` в `data/assets.json` (`bld_t1_lemonade`, `bld_t1_shoe_shine`, …). Фолбэки силуэта тира — `bld_t2`…`bld_t8`.

Стиль: мультяшная изометрия в 3/4, контур `#2B2D42`, палитра `assets/STYLE_GUIDE.md`, якорь (0,5; 1,0), в игре `FilterMode::Nearest`. Анимация апгрейда — в effects (`fx_build_upgrade`).

Происхождение арта и постобработка новых 64 кадров: `docs/ART_PROVENANCE.md`. Исходные 32 файла при расширении каталога не перезаписывались.

Атлас собирает `tools/asset_pipeline/pack_atlases.py` в `assets/atlases/buildings_tN.*` (исходные PNG не перерисовываются и не удаляются). Кадр 256×256, отступ 2 px, extrude 1 px, без trim и поворота, якорь (0.5, 1.0). В игре здания — `FilterMode::Nearest`; фоны 1280×720 остаются `Linear` (см. `tools/asset_pipeline/README.md`).
