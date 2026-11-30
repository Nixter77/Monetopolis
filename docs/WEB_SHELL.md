# Оболочка веба «Монетополиса»

Страница: `app/web/index.html`. Рядом `sw.js`, `manifest.webmanifest`, `icons/icon-192.png`, `icons/icon-512.png`. Этот поток не меняет `rdg_boot.js`, `rdg_compat.js`, `rdg_storage.js`, `mq_js_bundle.js`, `build.sh`, `prepare_site.sh`, игру и `site/`. `vercel.json` уже отдаёт wasm и `/assets/` с `must-revalidate`, HTML и `sw.js` с `no-cache`. Его не переписывали.

Порядок скриптов не менялся:

```html
<script src="rdg_compat.js"></script>
<script src="mq_js_bundle.js"></script>
<script src="rdg_storage.js"></script>
<script src="rdg_boot.js"></script>
<script>load("rich-dad-game.wasm");</script>
```

## Лоадер

Фон `#121826` на `html`, `body`, `canvas` и на `#loader`. Полоса `#F2C14E` и процент видны в первом HTML: «Модуль игры: 0 КБ · 0%», ширина полосы 0%. Пока нет `Content-Length`, процент остаётся 0, байты — фактические. С длиной: «Модуль игры: 420 КБ из 1,16 МБ · 36%». После тела: «Сборка модуля: … · 100%».

Полноэкранный лоадер скрывает только `window.__rdgMarkGameReady`. Его вызывает `rdg_ui_ready` в `rdg_storage.js` (игра сказала, что титул готов). Ненулевые `width` / `height` у `#glcanvas` лоадер не прячут: иначе виден чёрный clear до boot-ready.

Догрузка сцены после этого — `#load-mini` внизу экрана (фон `#121826`, полоса и проценты). Это не второй чёрный холст. Игру лоадер больше не накрывает.

Если 25 с нет байтов и `rdg_ui_ready` так и не пришёл — «Не удалось загрузить игру. Нужны WebAssembly и WebGL.»

Service worker ставится после скрытия лоадера, чтобы не отнимать канал у wasm.

## Потеря WebGL

`webglcontextlost` и `webglcontextrestored` слушаются на `#glcanvas` (capture), не на `window`. `rdg_compat.js` по-прежнему слушает `window`; этот файл не менялся. На `contextlost` вызывается `preventDefault` (иначе контекст не восстановить) и оверлей `#loader` с фоном `#121826` и текстом «контекст потерян, обновляю…». Текст ставится на следующем тике, чтобы подпись compat его не затёрла.

Если за 1200 мс пришёл `webglcontextrestored`, перезагрузки нет, оверлей снимается (или снова показывается прогресс, если титул ещё не готов). Если не пришёл — одна `location.reload`. Флаг `sessionStorage.rdg_gl_reloaded` не даёт второй перезагрузке. Флаг сбрасывается, когда лоадер скрылся по boot-ready, поэтому потеря уже в игре снова может обновить страницу один раз.

## Service worker и `?nosw=1`

Имя кэша только в `sw.js`: `monetopolis-shell-v2`. Страница в Cache Storage больше не пишет. Раньше одно и то же тело клали `storeBody` в `index.html` и `cache.put` в `revalidate`. Остался путь воркера.

`activate` удаляет любой кэш с другим именем.

`SHELL` при установке: страница, `rdg_compat.js`, `mq_js_bundle.js`, `rdg_storage.js`, `rdg_boot.js`, манифест, обе иконки.

`/assets/*` не копятся все. После записи воркер держит список `./rdg-asset-lru` и оставляет 24 последних URL. Wasm в этот список не входит; в кэше остаётся один wasm-URL.

`?nosw=1` как раньше: страница не вызывает `register`; если воркер уже контролирует вкладку, регистрации снимаются и один раз за сессию делается `reload` (`rdg_nosw_reloaded`). `fetch` в `sw.js` не вызывает `respondWith`, если `nosw=1` в URL запроса или в `Referer`.

| Запрос | Поведение |
|---|---|
| Навигация, HTML, `*.js`, манифест, `/icons/*.png` | Сеть. Успех пишется как офлайн-запас. |
| `*.wasm`, `/assets/` | Условный запрос. 200 пишет воркер (ассеты — с лимитом 24). 304 и офлайн — кэш. |
| `sw.js`, не-GET, чужой origin, `?nosw=1` | Не перехватывается. |

## Запросы wasm

Preload в HTML оставлен:

```html
<link rel="preload" href="rich-dad-game.wasm" as="fetch" type="application/wasm" crossorigin="anonymous" fetchpriority="high">
```

Baseline `tools/web_perf/baselines/c2a917d.md`: Chromium считает 1 запрос `.wasm`, headless WebKit — 2 записи Resource Timing одного URL (preload и `fetch` из `rdg_boot.js` с `credentials: "same-origin"`). В `rdg_boot.js` сказано, что на Chromium такой preload идёт как same-origin и склеивается с fetch; другой режим качает wasm дважды. Preload не снимался. Склейку записей WebKit этот поток не делал: загрузчик в `rdg_boot.js` не его файл. Повторно число запросов не измерялось.

## Патч `tools/prepare_site.sh`

Файл не коммитился. Вставить после копирования `dist/` в `site/` (после `find … .DS_Store`). Штамп только у `site/sw.js`. Исходник `app/web/sw.js` остаётся `monetopolis-shell-v2`.

```diff
 find "$ROOT/site" -name .DS_Store -delete
+if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
+  cache_rev=$(git -C "$ROOT" rev-parse --short=12 HEAD)
+  if [ -n "$cache_rev" ] && [ -f "$ROOT/site/sw.js" ]; then
+    perl -i -pe "s/monetopolis-shell-v2/monetopolis-shell-${cache_rev}/g" "$ROOT/site/sw.js"
+    echo "prepare_site: кэш SW = monetopolis-shell-${cache_rev}"
+  fi
+fi
 if [ -n "$saved_wasm" ]; then
```

## Как проверить

`?nosw=1`: открыть игру с этим query. В консоли `navigator.serviceWorker.controller` пустой, `getRegistrations()` после старта — пустой список. Запросы не помечены `fromServiceWorker`.

Потеря контекста (после того как у холста есть WebGL):

```js
var c = document.getElementById("glcanvas");
var gl = c.getContext("webgl") || c.getContext("webgl2");
var ext = gl && gl.getExtension("WEBGL_lose_context");
ext.loseContext();
```

Ждать оверлей «контекст потерян, обновляю…» и одну перезагрузку. Повторный `loseContext()` в той же вкладке до boot-ready вторую перезагрузку не делает. `ext.restoreContext()` быстрее 1200 мс перезагрузку отменяет.

Кэш: после второй загрузки без `nosw` в `caches.keys()` одно имя `monetopolis-shell-v2` (или `monetopolis-shell-<sha>`, если координатор применил штамп). Старого `monetopolis-shell-v1` нет. Записей `/assets/` в кэше не больше 24, не считая служебный `rdg-asset-lru`.

## Что не гонялось

Rust не менялся, `cargo test` не запускался. Wasm не пересобирался. `site/` не коммитился. Preview и `--prod` не деплоились. Офлайн, 304, реальный Safari и повторный замер Resource Timing в этом коммите не проверялись.
