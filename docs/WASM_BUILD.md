# Сборка wasm

Игровой бинарь — только `rich-dad-game`. Атласы и спрайты в wasm не вшиваются: `app/build.sh` копирует их в `dist/assets/`. Шрифт остаётся `include_bytes!` в `app/src/main.rs`. Профиль релиза в `app/Cargo.toml` не менялся: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`. `[[bin]] save_studio` не трогать.

`site/` на ветках потоков не коммитить. Его собирает координатор. Если исходник игры не менялся, `site/rich-dad-game.wasm` не пересобирать и не коммитить.

## Пин wasm-opt

Снято на машине сборки этого коммита, команда `wasm-opt --version`:

```
wasm-opt version 133 (version_133)
```

Файл: `/Users/nikolay/.local/binaryen-version_133/bin/wasm-opt` (ссылка из `~/.cargo/bin/wasm-opt`).

`app/build.sh` принимает только эту строку. Другая версия или отсутствие `wasm-opt` — ошибка, не тихий пропуск. Иначе один и тот же исходник даёт разный wasm.

Бриф `TASK_GFX_SPEED_V3.md` писал, что на другом боксе был binaryen 120. Это не замер этой машины. 120 сюда не подставлять.

Пол `tools/verify_release.sh` (raw ≤ 1 258 291) не ослаблять. На снимке базы `46da47c` координатор передал raw 1 083 488 и gzip-9 438 955 (их замер zlib). В брифе для того же снимка написано gzip-9 439 509. Этот поток wasm не пересобирал: исходник игры не менялся.

## Патч для координатора

`tools/prepare_site.sh` этим потоком не менялся. Владелец файла — координатор. Патч ниже не применять на ветке `perf/wasm-hygiene`.

Смысл: если с коммита, который последний раз менял `site/rich-dad-game.wasm`, не менялись `app/src`, `app/Cargo.toml`, `app/Cargo.lock`, `app/.cargo` и `assets/fonts`, оставить прежние байты wasm. Смена только `app/build.sh` (пин версии, те же флаги `-Oz`) wasm не обновляет.

Дифф проверен: `bash -n` на результате и `diff -u` от текущего `tools/prepare_site.sh`. В git он не входит.

```diff
--- a/tools/prepare_site.sh
+++ b/tools/prepare_site.sh
@@ -4,6 +4,21 @@
 set -euo pipefail
 ROOT="$(cd "$(dirname "$0")/.." && pwd)"
 cd "$ROOT/app"
+
+# Исходник игры. build.sh сюда не входит: пин wasm-opt не меняет уже собранный модуль.
+saved_wasm=""
+wasm_commit=""
+if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1 && git -C "$ROOT" cat-file -e HEAD:site/rich-dad-game.wasm 2>/dev/null; then
+  wasm_commit=$(git -C "$ROOT" log -1 --format=%H -- site/rich-dad-game.wasm || true)
+  if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet "$wasm_commit" -- \
+      app/src app/Cargo.toml app/Cargo.lock app/.cargo assets/fonts; then
+    saved_wasm=$(mktemp "${TMPDIR:-/tmp}/rdg-wasm-keep.XXXXXX")
+    git -C "$ROOT" show "${wasm_commit}:site/rich-dad-game.wasm" > "$saved_wasm"
+    echo "prepare_site: исходник игры не менялся с ${wasm_commit}."
+    echo "prepare_site: site/rich-dad-game.wasm не заменяю. Не коммитьте этот файл."
+  fi
+fi
+
 ./build.sh
 cp web/manifest.webmanifest web/sw.js dist/
 mkdir -p dist/icons
@@ -13,4 +28,12 @@
 # POSIX: копируем содержимое dist/ в site/
 cp -a dist/. "$ROOT/site/"
 find "$ROOT/site" -name .DS_Store -delete
+if [ -n "$saved_wasm" ]; then
+  cp "$saved_wasm" "$ROOT/site/rich-dad-game.wasm"
+  rm -f "$saved_wasm"
+  echo "prepare_site: wasm в site/ оставлен прежним."
+fi
 echo "site/ обновлён из app/dist. Закоммить изменения перед деплоем."
+if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet -- site/rich-dad-game.wasm; then
+  echo "prepare_site: diff wasm пуст, коммитить его не нужно."
+fi
```
