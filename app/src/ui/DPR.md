# Контракт DPR для JS

Этот файл — контракт для `app/web/rdg_compat.js` (и qa/compat). Сам скрипт отсюда не меняется. В `window_conf` остаётся `high_dpi: true`. Letterbox по-прежнему считает `View::current()` в логических 1280×720.

## Apple WebKit по умолчанию

Геттер `window.devicePixelRatio` ставится только в Apple WebKit и держит значение **≤ 1** (`min(нативный DPR, 1)`).

Геттер **не читает layout**: ни `clientWidth` / `clientHeight`, ни `getBoundingClientRect`, ни `offsetWidth`. `dpi_scale()` в miniquad читает `devicePixelRatio` на горячем пути; чтение размеров DOM внутри геттера даёт reflow. Потолок площади, если он нужен, задаётся отдельно и не из этого геттера.

Пока потолок 1, CSS-холст 1280×720 не получает backing **2560×1440**.

## `window.__rdgQuality`

Допустимые значения: `1`, `1.5`, `2`. Они поднимают потолок DPR **только если** JS в qa/compat уже читает этот флаг и сам подставляет его вместо жёсткой единицы.

Пока флага нет (сейчас `rdg_compat.js` его не читает и держит `MAX_DPR = 1`), потолок не растёт и backing не становится 2560×1440. Отсутствие флага — не разрешение на Retina ×2.

## Chrome и Brave

Этот геттер их **не ограничивает**. `isAppleWebKit()` для Chrome / Chromium / Brave ложен, нативный `devicePixelRatio` остаётся. Полифилы VAO/instancing тут ни при чём: они не про DPR.

## Просьба потоку 2

`sprites.rs` этот поток не правит. Сейчас `try_tex` ставит `FilterMode::Linear` на все текстуры.

- Здания (`bld_*`) — `FilterMode::Nearest` (пиксель-арт не мылить).
- Фоны (`bg_*`) — оставить `FilterMode::Linear`.
