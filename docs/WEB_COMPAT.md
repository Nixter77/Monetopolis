# Совместимость веб-сборки

Прогон 2026-11-30, ветка `qa/compat` от `4ae5d85` (`4ae5d858fc45ab566b84842761aed07b91e68dd6`). Игровые строки сняты в `2026-11-30T17:20:33Z`. Контракт Chromium переснят сразу после этого: первый критерий ошибочно считал нативный геттер `devicePixelRatio` ограничением; поведение DPR было тем же (все чтения = 2). Сырой лог: `tools/web_qa/results/matrix.json`.

Среда: darwin 24.6.0, Playwright **1.65.1**, headless Chromium **159.0.8154.6**, headless WebKit **27.2**. Локальный сервер — `python3 -m http.server 8779` из закоммиченного `site/` (`Content-Type` wasm: `application/wasm`). Порт **8779**, не 8765. Ко всем URL добавлен `?nosw=1` (на проде он сохранился). `tools/web_perf/run.mjs` на ветке нет: матрица своя, harness не копировался и не вызывался.

`site/rdg_compat.js` и production — байты `4ae5d85`, без `__rdgQuality` (sha256 `a01cd7baac61eff4…`). Новый геттер только в `app/web/rdg_compat.js` (sha256 на момент прогона `604c94d503f64724…`). Подмена в игре — route Playwright, `site/` не переписывался.

## Инварианты

- Полифиллы VAO и instancing ставятся только если нативного расширения нет. В обычных прогонах `__rdgVaoPoly` и `__rdgInstPoly` ложны. WebGL в этой сборке — **WebGL 1.0** (`getParameter(VERSION)`). Отдельный контекст WebGL2 игра не запрашивает; core WebGL2 по-прежнему считается нативом, не полифиллом.
- Обёртка `getParameter` не менялась: только `VERSION` / `VENDOR` / `RENDERER` / `SHADING_LANGUAGE_VERSION`.
- Потолок `devicePixelRatio` только на Apple WebKit. Детектор `isAppleWebKit()` не менялся. Chromium (vendor `Google Inc.`) не ограничивается.
- Геттер не читает layout: в `webkitDprCeiling` и в теле геттера нет `clientWidth` / `getBoundingClientRect` / `innerWidth`. Статическая проверка это подтвердила.
- `index.html` не менялся. И в `app/web/index.html`, и в `site/index.html` `rdg_compat.js` стоит раньше `mq_js_bundle.js`. Во всех игровых прогонах порядок запросов: `rdg_compat.js` → `mq_js_bundle.js` → `rdg_storage.js` → `rich-dad-game.wasm`.

## Контракт `__rdgQuality`

На Apple WebKit потолок по умолчанию **1**. Если `window.__rdgQuality` — число ровно `1`, `1.5` или `2`, потолок равен этому числу, но не выше нативного DPR. Любое другое значение, строка `"2"`, `undefined` или отсутствие флага — потолок 1. На Chromium флаг не читается и свой геттер не ставится.

Это не возврат к 2560×1440 по умолчанию. 2560×1440 на WebKit в этом прогоне было только при явном `__rdgQuality = 2`.

Старый комментарий про потолок площади 1920×1080 описывал код, которого в геттере не было (и который читал бы layout). Жёсткий потолок площади не добавлялся: он конфликтует с opt-in 2×.

## Как повторить

```bash
cd tools/web_qa
npm ci
npx playwright install chromium webkit
node run.mjs
```

`node_modules` в git не входит. Браузеры Playwright ставятся в кэш пользователя, не в репозиторий.

## Матрица

FPS — это rAF **3 с на титуле** после `networkidle` (во всех игровых строках idle наступил). Формула: `1000 / средний dt`, первый интервал отброшен. Не рынок и не input-to-visual. p50/p95 — миллисекунды кадра.

| Браузер | Сценарий | Результат | FPS | Ошибки |
|---|---|---|---|---|
| — | Статика: геттер без layout, порядок скриптов, нет `tools/web_perf/run.mjs` | PASS | не измерялся | нет |
| WebKit 27.2, пустая страница, нативный DPR 2 | Исходник `app/web/rdg_compat.js`. Без флага DPR=1; `__rdgQuality` 2 → 2; 1.5 → 1.5; 1 → 1; 3 → 1; `"2"` / `undefined` / delete → 1. Геттер вызывает `webkitDprCeiling`, layout в `toString` нет. Vendor `Apple Computer, Inc.` | PASS | не измерялся | нет |
| Chromium 159 headless, пустая страница, нативный DPR 2 | Тот же исходник. Все чтения DPR = 2, в том числе при `__rdgQuality` 1 и 1.5. Геттер — нативный `[native code]`, не compat. Vendor `Google Inc.` | PASS | не измерялся | нет |
| Chromium, локальный `site/`, 1280×720, DPR 1 | Холст и `drawingBuffer` **1280×720**, `devicePixelRatio` 1, `__rdgDprCap` null, `__rdgVaoPoly` false, `__rdgInstPoly` false, WebGL 1.0 | PASS | 31.5 (p50 33.3 мс, p95 50.1 мс, n=95) | error/pageerror 0. Warning: 6 заглушек miniquad (см. ниже) и 4× GPU stall `ReadPixels` |
| WebKit, локальный `site/`, 1280×720, DPR 1 | `drawingBuffer` **1280×720**, не 2560. DPR 1, `__rdgDprCap` 1, полифиллы false, WebGL 1.0 | PASS | 41.8 (p50 17 мс, p95 18 мс, n=175) | error 0. Те же 6 warning miniquad. EncodingError нет |
| WebKit, локальный `site/` (старый compat), 1280×720, **DPR 2** | Потолок сработал: `drawingBuffer` **1280×720**, страница сообщает DPR 1 и `__rdgDprCap` 1. Не 2560×1440 | PASS | 46.4 (p50 17 мс, p95 21 мс, n=162) | error 0. 6 warning miniquad. EncodingError нет |
| Chromium, локальный `site/`, 1280×720, DPR 2 | Не ограничен: `drawingBuffer` **2560×1440**, DPR 2, `__rdgDprCap` null | PASS | 8.8 (p50 116.6 мс, p95 133.4 мс, n=27) | error 0. 6 warning miniquad. Это headless при backing 2×, не замер живого Chrome |
| Chromium, локальный `site/`, симуляция missing-extensions | `getExtension` возвращает null для `OES_vertex_array_object` и `ANGLE_instanced_arrays`. `__rdgVaoPoly` true, `__rdgInstPoly` true, холст 1280×720, alert нет | PASS | 25.9 (p50 33.4 мс, p95 66.6 мс, n=78) | error 0. **Это не Brave и не Shields** |
| WebKit, локальный `site/`, та же симуляция | Полифиллы включились (`__rdgVaoPoly` и `__rdgInstPoly` true), холст 1280×720, alert нет, страница не упала | PASS | 57.2 (p50 17 мс, p95 27 мс, n=172) | error 0. EncodingError нет. Не Brave |
| Chromium, узкий viewport 390×844, DPR 2, `hasTouch` | Нет устройства. UA десктопный HeadlessChrome, не Android. `drawingBuffer` **780×1688** (2×, потолок не применялся) | PASS | 19.1 (p50 50 мс, p95 83.3 мс, n=58) | error 0 |
| WebKit, узкий viewport 390×844, DPR 2, `hasTouch` | Нет устройства. Не iPhone и не мобильный UA. Потолок 1: `drawingBuffer` **390×844**, DPR страницы 1 | PASS | 59.8 (p50 17 мс, p95 23 мс, n=180) | error 0. EncodingError нет |
| WebKit, локальный `site/` + route на новый `rdg_compat.js`, DPR 2, флага нет | Дефолт нового файла: `drawingBuffer` **1280×720**, DPR 1, `__rdgDprCap` 1 | PASS | 58.4 (p50 17 мс, p95 28 мс, n=175) | error 0 |
| WebKit, подмена compat, DPR 2, `__rdgQuality=1.5` | Потолок поднялся: `drawingBuffer` **1920×1080**, DPR 1.5, `__rdgDprCap` 1.5 | PASS | 49.5 (p50 18 мс, p95 30 мс, n=148) | error 0 |
| WebKit, подмена compat, DPR 2, `__rdgQuality=2` | Opt-in, не дефолт: `drawingBuffer` **2560×1440**, DPR 2, `__rdgDprCap` 2 | PASS | 56 (p50 17 мс, p95 29 мс, n=168) | error 0 |
| Chromium, подмена compat, DPR 2, `__rdgQuality=1` | Флаг Chrome не режет: `drawingBuffer` **2560×1440**, DPR 2, `__rdgDprCap` null | PASS | 5.3 (p50 166.7 мс, p95 383.3 мс, n=17) | error 0. Headless, backing 2× |
| Chromium, https://monetopolis.vercel.app/?nosw=1, 1280×720, DPR 1 | `drawingBuffer` **1280×720**, полифиллы false, WebGL 1.0 | PASS | 20.6 (p50 50 мс, p95 66.7 мс, n=62) | error 0 |
| WebKit, production, 1280×720, DPR 1 | `drawingBuffer` **1280×720**, DPR 1, `__rdgDprCap` 1, полифиллы false. При deviceScaleFactor 1 это само по себе не доказывает потолок против 2×; потолок на DPR 2 снят локально (строка выше, 1280×720) | PASS | 59.8 (p50 17 мс, p95 20 мс, n=179) | error 0. EncodingError нет |

## Headless audio

Отдельной строкой, не блокер: `EncodingError` / `Decoding failed` / `Failed to decode audio` / `decodeAudioData`. В **этом** прогоне таких сообщений **0**, в том числе на headless WebKit (локально и на production). Прятать их скрипт не будет, если появятся: они пишутся в `audioErrors` и не валят матрицу.

## Предупреждения, не error

Во всех 14 игровых прогонах консоль дала одни и те же 6 `console.warn` из вендорного `mq_js_bundle.js` (заглушки отсутствующих функций): `glRenderbufferStorageMultisample`, `glFramebufferRenderbuffer`, `glCheckFramebufferStatus`, `glDeleteRenderbuffers`, `glReadBuffer`, `glBlitFramebuffer`. Это не ошибка compat.

Только `local-chromium-1280-dpr1`: ещё 4 warning драйвера `GPU stall due to ReadPixels` (`GL_CLOSE_PATH_NV`), последнее — «this message will no longer repeat».

Игровых `console.error`, `pageerror`, alert и HTTP-ошибок (кроме игнорируемого favicon) не было.

## Что не запускалось

- Живой iPhone и мобильный Safari — **нет устройства**. Узкий viewport Chromium/WebKit выше — замена, не телефон.
- Chrome Android на устройстве — нет.
- Safari.app — не запускался, только headless Playwright WebKit.
- Firefox — браузер не ставился.
- Brave со Shields — не запускался. Симуляция missing-extensions прячет два расширения через `getExtension` и не является Brave.
- Рынок и витрина 96 покупок не открывались. Пустые карточки при живых Shields этим прогоном не проверялись.
- `cargo test` не гонялся: Rust не менялся.
