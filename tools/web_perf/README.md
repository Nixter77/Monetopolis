# web_perf

Харнесс холодного захода Монетополиса: Playwright, один сценарий, JSON прогона и сравнение с допуском §3.

Полное описание — в [`docs/WEB_PERF.md`](../../docs/WEB_PERF.md). Базовый снимок `main` `4ae5d85` — в [`baselines/`](baselines/).

## Версии в этом снимке

- Node.js 26.0.0, npm 11.12.1
- Playwright 1.65.1 (`package-lock.json`)

## Установка

Из корня репозитория:

```bash
cd tools/web_perf
npm install
npx playwright install chromium webkit
```

Firefox по желанию: `npx playwright install firefox`.

На Debian/Ubuntu перед браузерами нужны системные библиотеки (от root):

```bash
cd tools/web_perf
npm install
sudo npx playwright install-deps chromium webkit
npx playwright install chromium webkit
```

На macOS `install-deps` не нужен: ставятся сами сборки Chromium и WebKit.

`node_modules/` в git не входит. `package-lock.json` коммитится.

## Прогон

Локальный `site/` этого worktree (уже собранный wasm, сервер сам поднимается на `127.0.0.1:8765`, gzip):

```bash
node tools/web_perf/run.mjs \
  --url http://127.0.0.1:8765/ \
  --out tools/web_perf/out/chromium-dpr1-online-local \
  --browser chromium --dpr 1 --network online --shields off
```

Production:

```bash
node tools/web_perf/run.mjs \
  --url https://monetopolis.vercel.app \
  --out tools/web_perf/out/chromium-dpr1-online-prod \
  --browser chromium --dpr 1 --network online --shields off
```

Флаги: `--browser chromium|webkit|firefox`, `--dpr 1|2`, `--network online|30mbps`, `--shields off|missing-extensions`.

`30mbps` применяется только в Chromium (CDP). На WebKit прогон сети не снимается и цифру не подставляет.

## Сравнение

```bash
node tools/web_perf/compare.mjs \
  --base tools/web_perf/baselines/main-4ae5d85.json \
  --new tools/web_perf/out/some/run.json \
  --fail-on-regression
```

Код 0 — в допуске, 1 — регрессия, 2 — ошибка вызова. Шум ±1 кадр (`n`, `max`, `avg`) не валит.

Тесты:

```bash
node --test tools/web_perf/*.test.mjs
```
