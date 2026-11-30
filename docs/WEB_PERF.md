# Замер веба Монетополиса

Harness потока 1, схема JSON 2. Считает холодный заход до играбельного титула, кадр на титуле, на доске и на рынке, отклик клика, трансфер, чёрные кадры и backing. Игровой код, `site/` и `tools/web_qa` не трогает.

База программы V3 — localhost `site/` коммита `c2a917da072f66e233688568075882fab7552dae`:

- JSON: `tools/web_perf/baselines/c2a917d.json`
- таблица: `tools/web_perf/baselines/c2a917d.md`

`baselines/main-4ae5d85.*` — снимок production `main` `4ae5d85` (wasm 1 212 606). Это не база V3 и не цель compare.

Preview этого SHA harness не выкатывает. Если `site/` в дереве нет, мерить нечего: сервер не подменяет сборку.

## Установка

```bash
cd tools/web_perf
npm install
npx playwright install chromium webkit
```

Версии Node, Playwright и браузеров пишутся в JSON прогона. `node_modules/` и кэш Playwright (`~/Library/Caches/ms-playwright` на macOS) в git не входят. `package-lock.json` коммитится.

### macOS

`npx playwright install chromium webkit` кладёт сборки в кэш. Отдельных системных пакетов нет.

Chromium запускается headless с `--ignore-gpu-blocklist`, `--enable-gpu`, `--enable-webgl`, `--disable-software-rasterizer`, на darwin ещё `--use-gl=angle --use-angle=metal`. Если флаги не подняли браузер, harness пишет это в `notes` и повторяет запуск без них. Строка `webgl:` в `notes` и поле `gpu.renderer` — фактический рендерер. `gpu.swiftShader: true` значит software (SwiftShader, llvmpipe и похожее): FPS этого прогона не база GPU.

### Debian и Ubuntu

```bash
cd tools/web_perf
npm install
sudo npx playwright install-deps chromium webkit
npx playwright install chromium webkit
```

На Linux флага ANGLE Metal нет. Ставятся `--use-gl=angle` и отключение software rasterizer. В контейнере без GPU рендерер может остаться SwiftShader — это видно по `gpu`, такой FPS не сравнивают с Metal.

## Одна команда

```bash
node tools/web_perf/run.mjs \
  --url http://127.0.0.1:8765/ \
  --out tools/web_perf/out/matrix \
  --matrix
```

URL `http://127.0.0.1:8765/` или `http://localhost:8765/` сам поднимает gzip-сервер и раздаёт `site/` этого дерева. Сервер отказывается стартовать, если `site/rich-dad-game.wasm` не ровно 1 083 488 байт. Пересобирать wasm для замера базы не нужно. Чужая сборка: `WEB_PERF_ALLOW_REBUILD=1`.

К URL дописывается `?nosw=1`. Контекст новый. У Chromium кэш выключен через CDP `Network.setCacheDisabled`.

Профили матрицы:

| id | браузер | viewport | DPR | проход |
| --- | --- | --- | --- | --- |
| chromium-1280x720-dpr1 | Chromium | 1280×720 | 1 | fps |
| chromium-1280x720-dpr2 | Chromium | 1280×720 | 2 | fps |
| webkit-1280x720-dpr1 | WebKit | 1280×720 | 1 | fps |
| webkit-1280x720-dpr2 | WebKit | 1280×720 | 2 | fps |
| chromium-narrow-390x844-dpr2 | Chromium | 390×844 | 2 | fps |
| webkit-narrow-390x844-dpr2 | WebKit | 390×844 | 2 | fps |
| chromium-1920x1080-dpr2 | Chromium | 1920×1080 | 2 | fps |
| webkit-1920x1080-dpr2 | WebKit | 1920×1080 | 2 | fps |
| chromium-black-150 | Chromium | 1280×720 | 1 | задержка 150 мс |
| webkit-black-150 | WebKit | 1280×720 | 1 | задержка 150 мс |

Один профиль: те же флаги без `--matrix`, плюс `--browser`, `--dpr`, `--viewport WxH`, `--pass fps|black`. `--network 30mbps` только Chromium (CDP, 40 мс latency). На WebKit цифра 30 Мбит/с не подставляется.

Код процесса: 0 — матрица без исключений, 1 — хотя бы один профиль упал (остальные всё равно в JSON), 2 — кривые аргументы.

## Что измеряется

`playableMs` — одновременно три условия: `#loader` скрыт, у `#glcanvas` ширина и высота больше нуля, на титуле видна «Новая игра» (синяя кромка `#3A86FF` и светлый центр). `canvasMs` — момент, когда лоадер уже скрыт и холст ненулевой; он может наступить раньше кнопки. Таймаут 120 с.

Кадр: 5 с `requestAnimationFrame` на титуле, затем после «Новая игра» → профессия на доске, затем на рынке. `fps` — 1000 / p50 интервала, не среднее. Обёртка rAF и счётчик `draw*` ставятся в `evaluate` только после playable. До старта wasm `requestAnimationFrame` не патчится. На Apple WebKit `rdg_compat.js` держит второй цикл rAF (наблюдатель кадра). Harness схлопывает колбэки с одним и тем же timestamp vsync в один интервал, иначе p50 смотрит на щель между двумя колбэками, а не на кадр. Проход `black` кадры не снимает: задержка сети не должна стать цифрой FPS. На узком viewport кромка плашки бывает тоньше одного CSS-пикселя: если лоадер уже скрыт 0.8 с, а цвет кромки не пойман, harness кликает центр титула и пишет это в `notes`. Эти 0.8 с входят в `playableMs` только такого прогона.

`cap` читается после титула: `devicePixelRatio`, `__rdgDprCap`, `__rdgQuality`, CSS-размер холста, `drawingBufferWidth/Height`, число пикселей, бюджет 5 000 000, `overBudget`. Потолок DPR в игре есть только у Apple WebKit. Chromium harness не режет. Жёсткий `__rdgQuality` harness не выставляет.

`inputToVisual` — 15 чередований «Рынок» и «Назад»: `pointerdown` → первый кадр, где область шапки изменилась. Клики в логике 1280×720, letterbox как в игре. Перед рынком harness жмёт пробел, чтобы модалка события не забрала клики. Это приём ввода, не правка игры.

Resource Timing к концу сценария лежит в `resources.kinds`: `html`, `js`, `wasm`, `atlasBoot` (`boot_*`, `bg_title`, `index.json`), `atlasScene` (остальные `/atlases/`), `other`. У каждой корзины encoded и decoded. `transfer.criticalCompressed` — сумма compressed записей с `responseEnd` ≤ `playableMs`. Если `transferSize` равен 0, берётся `encodedBodySize`.

`wasmRequests` — число запросов, у которых URL кончается на `.wasm`, включая preload. `wasm.raw` / `wasm.gzip` в прогоне — из Resource Timing. `site.wasmRaw` и `site.wasmGzip9` в документе матрицы — размер файла и gzip-9 сервера.

Чёрные кадры: на проходе `black` каждый запрос ждёт 150 мс. Скриншот viewport примерно каждые 150 мс, пока сценарий доходит до рынка. Кадр чёрный, если ≥ 90% пикселей имеют rgb < 8. Фон `#121826` не считается чёрным. В JSON: `blackFrames.black` и `blackFrames.samples`.

Консоль: `errors`, `pageerrors`, `warnings`, `webgl` (строки про WebGL, `glBind`, `texImage2D`, `GL_INVALID`, context lost). Игнор только favicon и известный headless WebKit `EncodingError` декода WAV (в `notes` как `known-headless-audio`). Предупреждение `GPU stall due to ReadPixels` порождает сам замер отклика, в warnings оно не пишется.

## Сравнение

```bash
node tools/web_perf/compare.mjs \
  --base tools/web_perf/baselines/c2a917d.json \
  --new path/to/run.json \
  --fail-on-regression
```

`--new` может быть одним прогоном, массивом или `{ "schemaVersion": 2, "runs": [...] }`. Пара с тем же ключом: локальный хост или host URL, браузер, viewport, dpr, сеть, shields, `profile.pass` (`fps` или `black150`). У прогона v1 без `pass` ключ заканчивается на `fps`.

Допуск относительно базы, код 1 при выходе за него:

- FPS p50 не хуже чем на 2, только если `drawingBufferWidth/Height` совпали. Другой backing — строка пропуска, не регрессия.
- p95 кадра не хуже чем на +2 мс, на том же backing.
- `playableMs` не хуже чем на +5%.
- `wasm.raw` и `wasm.gzip` не хуже чем на +2%, только если число есть с обеих сторон.
- `transfer.criticalCompressed` не хуже чем на +5%.
- `blackFrames.black` не больше базы, если поле есть с обеих сторон.
- `wasmRequests` не больше `max(1, база)`.
- новая строка в `console.errors` или `console.pageerrors` — регрессия.

`n`, `max` и `avg` кадра не сравниваются. Сравнение файла с собой даёт код 0: равные числа не регрессия, даже если запросов wasm в самой базе больше одного (такой факт пишется в Markdown, а не прячется).

Схему JSON 2 после этого снимка не менять без новой `schemaVersion` и правки compare.

Юнит-тесты:

```bash
node --test tools/web_perf/*.test.mjs
```

GitHub Actions и платный CI к harness не подключаются.
