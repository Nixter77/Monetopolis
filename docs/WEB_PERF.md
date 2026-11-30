# Замер веба Монетополиса

Харнесс потока 1. Считает холодный заход до кликабельной «Новой игры», кадр на титуле и на рынке, отклик клика и draw call. Игровой код и `site/` не трогает: читает уже собранный `site/` и production `https://monetopolis.vercel.app`.

Базовый снимок коммита `4ae5d858fc45ab566b84842761aed07b91e68dd6`:

- JSON: `tools/web_perf/baselines/main-4ae5d85.json`
- таблица: `tools/web_perf/baselines/main-4ae5d85.md`

Числа в таблице взяты только из JSON прогонов. Повторный замер — тем же harness, иначе допуск compare несопоставим.

## Версии

Снимок снят на macOS:

| инструмент | версия |
| --- | --- |
| Node.js | 26.0.0 |
| npm | 11.12.1 |
| Playwright | 1.65.1 |

Зафиксировано в `tools/web_perf/package-lock.json`. Браузеры качаются в кэш Playwright (`npx playwright install`), в репозиторий не кладутся.

## Установка

Общее:

```bash
cd tools/web_perf
npm install
npx playwright install chromium webkit
```

Firefox не обязателен для приёмки. Если нужен флаг `--browser firefox`:

```bash
npx playwright install firefox
```

### macOS

Отдельных системных пакетов нет. `npx playwright install chromium webkit` кладёт сборки в `~/Library/Caches/ms-playwright`. На этой машине в том же кэше уже был Firefox 159.0 (сборка Playwright `firefox-1572`); сценарий приёмки его не гонял.

Chromium в harness запускается headless с GPU: `--ignore-gpu-blocklist`, `--enable-gpu`, `--enable-webgl`, `--disable-software-rasterizer`, на darwin ещё `--use-gl=angle --use-angle=metal`. Без этого headless садится на SwiftShader и FPS титула падает примерно до 11 при том же сценарии. Если GPU-флаги не подняли браузер, harness пишет это в `notes` и повторяет запуск без них. В `notes` каждого прогона есть строка `webgl: …` (рендерер).

### Debian и Ubuntu

Сначала библиотеки (нужен root), потом сами браузеры:

```bash
cd tools/web_perf
npm install
sudo npx playwright install-deps chromium webkit
npx playwright install chromium webkit
```

На Linux флаги ANGLE Metal не ставятся. Ставятся `--use-gl=angle` и отключение software rasterizer. В контейнере без GPU рендерер может остаться SwiftShader — это видно по `notes`, такой FPS не сравнивают с прогоном на Metal/GPU.

`sudo npx playwright install-deps webkit` на Debian ставит зависимости WebKit (libwoff1, gstreamer, libopus и прочее по списку Playwright). То же для Chromium, если `install-deps chromium` ещё не выполнялся.

## Команды

Один вход:

```bash
node tools/web_perf/run.mjs --url <URL> --out <dir> \
  [--browser chromium|webkit|firefox] \
  [--dpr 1|2] \
  [--network online|30mbps] \
  [--shields off|missing-extensions]
```

URL `http://127.0.0.1:8765/` или `http://localhost:8765/` сам поднимает gzip-сервер и раздаёт `site/` этого worktree. Сервер отказывается стартовать, если `site/rich-dad-game.wasm` не ровно 1 212 606 байт. Пересобирать wasm (`app/build.sh`) для замера не нужно: уйдёт размер и оптимизация production.

К URL всегда дописывается `?nosw=1`. Контекст новый, кэш Chromium выключен через CDP `Network.setCacheDisabled`. Viewport 1280×720.

Примеры:

```bash
node tools/web_perf/run.mjs \
  --url http://127.0.0.1:8765/ \
  --out tools/web_perf/out/chromium-dpr1-online-local \
  --browser chromium --dpr 1 --network online --shields off

node tools/web_perf/run.mjs \
  --url https://monetopolis.vercel.app \
  --out tools/web_perf/out/webkit-dpr1-online-prod \
  --browser webkit --dpr 1 --network online --shields off
```

Сравнение с базой. Регрессия даёт код 1, кривой вызов или битый JSON — код 2, иначе 0:

```bash
node tools/web_perf/compare.mjs \
  --base tools/web_perf/baselines/main-4ae5d85.json \
  --new path/to/run.json \
  --fail-on-regression
```

`--new` может быть одним прогоном, массивом или документом `{ "schemaVersion": 1, "runs": [ ... ] }`. Пара сопоставляется по ключу: локальный хост или host URL, браузер, viewport, dpr, сеть, shields.

Юнит-тесты допуска (искусственная пауза +50% к playable падает, сдвиг ровно на границе допуска проходит, ±1 кадр не валит):

```bash
node --test tools/web_perf/*.test.mjs
```

## Что измеряется

`playableMs` — момент, когда на титуле видна и кликабельна «Новая игра» (синяя обводка `#3A86FF` и светлый центр кнопки), не размер холста. `canvasMs` — раньше: `#loader` скрыт и у `#glcanvas` атрибуты width/height больше нуля. Таймаут 120 с.

Кадр: 5 с `requestAnimationFrame` после playable на титуле и ещё 5 с на рынке. `fps` в JSON — это 1000 / p50 интервала, не среднее. Обёртка rAF и `drawArrays` / `drawElements` / instanced ставится в `evaluate` только после playable. До старта wasm `requestAnimationFrame` не патчится.

Клики в логике 1280×720. Letterbox как `View` в игре: `s = min(cssW/1280, cssH/720)`, поля по центру. На главной перед рынком harness жмёт пробел: тик скорости 0 — 3 с, без паузы модалка события забирает клики замера. Это только приём ввода в сценарии, не правка игры.

`inputToVisual` — 15 чередований «РЫНОК» и «« Назад»: `pointerdown` → первый кадр, где область шапки изменилась (readPixels в конце rAF). Если буфер пустой, запасной путь — скриншот, и в `notes` написано, что цифра включает задержку опроса.

Критический трансфер — сумма ресурсов с `responseEnd` ≤ `playableMs`. Игра до титула ждёт весь каталог, поэтому в сумму входят HTML, JS, wasm и ассеты. Если `transferSize` равен 0 (нет Timing-Allow-Origin), берётся `encodedBodySize` и в `transfer.note` есть пометка.

`30mbps` — только Chromium, CDP `Network.emulateNetworkConditions`: download и upload `30e6/8` байт/с, latency 40 мс. На WebKit и Firefox в JSON `playableMs: null` и заметка `throttling-unavailable`. Цифра скорости не выдумывается.

`--shields missing-extensions` ставит init-script, который прячет только `OES_vertex_array_object` и `ANGLE_instanced_arrays` (`getExtension` → null, их нет в `getSupportedExtensions`). На обычном прогоне скрипт не ставится. Скрипт вешается до `rdg_compat.js`, чтобы полифилл игры увидел отсутствие расширений.

Headless WebKit иногда пишет `EncodingError` / `Decoding failed` на WAV. Такие строки уходят в `notes` как `known-headless-audio` и не попадают в `console.errors` / `pageerrors`. В снимке `4ae5d85` этих строк не было. Favicon в списке сбоев игнорируется. Предупреждение драйвера `GPU stall due to ReadPixels` порождает сам замер отклика; в `console.warnings` оно не пишется.

## Допуск compare (§3)

Относительно пары с тем же профилем:

- FPS p50 не хуже чем на 2 (ровно −2 проходит, −2.1 нет);
- p95 кадра не хуже чем на +2 мс (ровно +2 проходит);
- `playableMs` не хуже чем на +5% (строго больше 5% — регрессия);
- `wasm.raw` и `wasm.gzip` не хуже чем на +1%, только если число есть с обеих сторон;
- `transfer.criticalCompressed` не хуже чем на +5%;
- новая строка в `console.errors` или `console.pageerrors` — регрессия.

Поля `n`, `max` и `avg` кадра не сравниваются: шум ±1 кадр не валит прогон.

Профиль `missing-extensions` и DPR 2 в базовом JSON лежат справочно. Сравнивать их с прогоном `dpr 1 / shields off` нельзя: ключ профиля другой.

## Почему localhost и production расходятся

Один и тот же wasm (1 212 606 байт декодированных). Локальный сервер отдаёт его gzip-9 (в Resource Timing encoded около 441 533 байт). Production отдаёт `content-encoding: br`, encoded wasm около 441 КБ — близко к локальному gzip, не к офлайн-brotli q11. PNG почти не жмутся, поэтому критический трансфер и там и там около 12,0 МБ. Разница `playableMs` — это RTT и канал до Vercel, плюс у Chromium кэш выключен через CDP, у WebKit только новый контекст. Кадр (FPS, backing store) при DPR 1 на localhost и production совпадает по порядку: сеть на рэндерер не влияет. Подробные цифры — в `baselines/main-4ae5d85.md`.
