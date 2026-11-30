# Патч index.html для потока 8 / координатора

`app/web/index.html` этот поток **не** меняет. `build.sh` уже копирует `rdg_boot.js` в `dist/` рядом с `rdg_compat.js` (и `prepare_site.sh` заберёт его в `site/` как остальной `dist/`). Вендорный `mq_js_bundle.js` не переписан.

`load("rich-dad-game.wasm")` остаётся глобальным вызовом. `rdg_boot.js` после бандла подменяет `window.load`, `fetch` (только URL на `.wasm`, прогресс) и `WebAssembly.compileStreaming` (фаза `wasm-compile`, если сработал исходный `load`).

## Порядок тегов

Не менять относительный порядок. `rdg_boot.js` **строго после** `mq_js_bundle.js` и `rdg_storage.js` и **строго до** `load(...)`. Если поставить его раньше бандла, объявление `function load` затрёт обёртку.

Было:

```html
  <!-- порядок важен: compat (Brave Shields / WebGL) → бандл miniquad → плагин localStorage → wasm -->
  <script src="rdg_compat.js"></script>
  <script src="mq_js_bundle.js"></script>
  <script src="rdg_storage.js"></script>
  <script>load("rich-dad-game.wasm");</script>
```

Стало:

```html
  <!-- порядок важен: compat → бандл miniquad → storage → rdg_boot → load() -->
  <script src="rdg_compat.js"></script>
  <script src="mq_js_bundle.js"></script>
  <script src="rdg_storage.js"></script>
  <script src="rdg_boot.js"></script>
  <script>
    window.__rdgBootProgress = function (ev) {
      /* ev = {phase, loaded, total}. Лоадер потока 8 рисует ev.loaded / ev.total на wasm-download. */
    };
    load("rich-dad-game.wasm");
  </script>
```

Колбэк читается в момент события, не при разборе `rdg_boot.js`. Fetch не резолвится синхронно, поэтому назначить `__rdgBootProgress` можно и в следующем синхронном скрипте, но надёжнее — в том же блоке **до** `load`.

Дальше существующий скрипт лоадера (`#loader` / размер `#glcanvas`) не трогать и не оборачивать `requestAnimationFrame` до старта wasm.

## Прогресс

`window.__rdgBootProgress({phase, loaded, total})`. Числа — байты, не доли.

| phase | когда |
|---|---|
| `wasm-download` | кусок тела ответа; `loaded` растёт, `total` из `Content-Length` или 0, пока длина неизвестна |
| `wasm-instantiate` | старт `WebAssembly.instantiateStreaming` (или `instantiate` на fallback) |
| `wasm-compile` | fallback `WebAssembly.compile(arrayBuffer)`, либо исходный `compileStreaming` бандла |
| `wasm-fallback` | нет `instantiateStreaming`, MIME не `application/wasm` и не пустой, либо streaming отвергся |
| `wasm-ready` | экземпляр есть, сейчас будет `exports.main`. `loaded`/`total` — сколько байт прочитано |
| `wasm-error` | оба пути умерли, зовётся исходный `load` бандла (второй запрос) |

Streaming: `instantiateStreaming` на ответе `fetch` с `mode: "cors"`, `credentials: "omit"`, `priority: "high"`. Перед ним `register_plugins` и прокси на `importObject.env`: у модуля 6 импортов framebuffer, которых нет в gl.js, бандл ставит заглушки только **между** compile и instantiate. Прокси делает то же до streaming, иначе streaming всегда падает в arrayBuffer.

Если `Content-Type` не `application/wasm` (и не пустой), streaming не вызывается: сразу `arrayBuffer` + `compile` + `add_missing_functions_stabs` + `instantiate`. Пустой MIME — пробуем streaming, при отказе тот же fallback на **клоне** ответа, без второй загрузки. `application/wasm` на Vercel уже нужен (как сейчас для wasm); без него будет fallback, игра не должна ломаться.

## `<link rel=preload>` / `fetchpriority`

В `<head>`, до скриптов. `modulepreload` не нужен: скрипты классические, не ES-модули.

Запрос wasm в `rdg_boot.js` — CORS, cookies не шлём (`credentials: "omit"`). Preload обязан совпасть, иначе браузер скачает файл дважды:

```html
<link rel="preload" href="rich-dad-game.wasm" as="fetch" type="application/wasm" crossorigin="anonymous" fetchpriority="high">
<link rel="preload" href="mq_js_bundle.js" as="script" fetchpriority="high">
<link rel="preload" href="rdg_compat.js" as="script" fetchpriority="high">
<link rel="preload" href="rdg_storage.js" as="script">
<link rel="preload" href="rdg_boot.js" as="script">
```

`crossorigin="anonymous"` именно на wasm (не `use-credentials`). Картинки и WAV сюда не ставить: до титула их качает уже wasm, это потоки 2 и 7. `rdg_boot.js` сам добавит такой же preload wasm, если тега ещё нет — это подстраховка, головной `<link>` всё равно нужен, чтобы качать wasm параллельно с JS.

`fetchpriority=high` только у wasm, бандла и compat (compat маленький, но блокирует бандл: он обязан быть первым скриптом).
