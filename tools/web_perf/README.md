# web_perf

Одна команда снимает матрицу §4.1 на localhost `site/` (`?nosw=1`) и пишет JSON + Markdown.

```bash
cd tools/web_perf
npm install
npx playwright install chromium webkit
cd ../..
node tools/web_perf/run.mjs \
  --url http://127.0.0.1:8765/ \
  --out tools/web_perf/out/matrix \
  --matrix
```

Сервер на `127.0.0.1:8765` поднимается сам и отдаёт `site/` gzip-9. Ожидаемый wasm — 1 083 488 байт (`c2a917d`). Другой размер без `WEB_PERF_ALLOW_REBUILD=1` — ошибка, `site/` не пересобирать.

Матрица: Chromium и WebKit, 1280×720 при DPR 1 и 2, узкое окно 390×844 DPR 2, большое 1920×1080 DPR 2, плюс два прогона чёрных кадров (задержка 150 мс на запрос). В каждом FPS-прогоне: холодный контекст, играбельный титул (лоадер скрыт, canvas > 0, «Новая игра»), Resource Timing (html, js, wasm, атласы boot и сцены, encoded и decoded), 5 с rAF на титуле, на доске и на рынке, input-to-visual «Рынок» / назад, число запросов `.wasm`, консоль. `requestAnimationFrame` патчится только после playable.

Chromium на macOS: `--use-gl=angle --use-angle=metal`. Если рендерер SwiftShader или software, это написано в `gpu.swiftShader` и в Markdown. Такой FPS не база GPU.

Сравнение с допуском §3. Код 0 — в допуске, 1 — регрессия, 2 — кривой вызов. Файл с собой не падает:

```bash
node tools/web_perf/compare.mjs \
  --base tools/web_perf/baselines/c2a917d.json \
  --new tools/web_perf/baselines/c2a917d.json \
  --fail-on-regression
```

Допуск: FPS p50 не хуже −2 на том же backing; p95 не хуже +2 мс на том же backing; playable не хуже +5%; wasm raw/gzip не хуже +2%; критический трансфер не хуже +5%; чёрных кадров не больше; запросов `.wasm` не больше max(1, база); новых ошибок консоли нет. Игнор консоли: favicon и известный headless WebKit EncodingError декода WAV.

`schemaVersion` 2. После этого снимка поля не переименовывать без новой версии.

Один профиль без матрицы:

```bash
node tools/web_perf/run.mjs \
  --url http://127.0.0.1:8765/ \
  --out tools/web_perf/out/one \
  --browser webkit --dpr 2 --viewport 1920x1080
```

`--pass black` — только чёрные кадры с задержкой 150 мс, без цифры FPS.

На Debian перед браузерами: `sudo npx playwright install-deps chromium webkit`. На macOS пакеты не нужны. Firefox не входит в матрицу. `node_modules/`, кэш Playwright и `site/` в git не класть. GitHub Actions нет.

База этой программы: `baselines/c2a917d.json` и `baselines/c2a917d.md`. `baselines/main-4ae5d85.*` — старый production, не V3.

Подробности — в [`docs/WEB_PERF.md`](../../docs/WEB_PERF.md).

Тесты: `node --test tools/web_perf/*.test.mjs`.
