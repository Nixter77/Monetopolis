#!/usr/bin/env bash
# Пересобрать wasm и обновить каталог site/ (его забирает Vercel).
# Запуск из корня репозитория: bash tools/prepare_site.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/app"

# Исходник игры. build.sh сюда не входит: пин wasm-opt не меняет уже собранный модуль.
saved_wasm=""
wasm_commit=""
if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1 && git -C "$ROOT" cat-file -e HEAD:site/rich-dad-game.wasm 2>/dev/null; then
  wasm_commit=$(git -C "$ROOT" log -1 --format=%H -- site/rich-dad-game.wasm || true)
  if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet "$wasm_commit" -- \
      app/src app/Cargo.toml app/Cargo.lock app/.cargo assets/fonts; then
    saved_wasm=$(mktemp "${TMPDIR:-/tmp}/rdg-wasm-keep.XXXXXX")
    git -C "$ROOT" show "${wasm_commit}:site/rich-dad-game.wasm" > "$saved_wasm"
    echo "prepare_site: исходник игры не менялся с ${wasm_commit}."
    echo "prepare_site: site/rich-dad-game.wasm не заменяю. Не коммитьте этот файл."
  fi
fi

./build.sh
cp web/manifest.webmanifest web/sw.js dist/
mkdir -p dist/icons
cp -a web/icons/. dist/icons/
rm -rf "$ROOT/site"
mkdir -p "$ROOT/site"
# POSIX: копируем содержимое dist/ в site/
cp -a dist/. "$ROOT/site/"
find "$ROOT/site" -name .DS_Store -delete
# 15 атласов в деплое только AVIF. PNG и неиспользуемый WebP этих листов не кладём.
# Мелкие PNG интерфейса и персонажей лежат в assets/sprites и остаются.
if [ -d "$ROOT/site/assets/atlases" ]; then
  find "$ROOT/site/assets/atlases" -name '*.png' -delete
  find "$ROOT/site/assets/atlases" -name '*.webp' -delete
fi
if [ -n "$saved_wasm" ]; then
  cp "$saved_wasm" "$ROOT/site/rich-dad-game.wasm"
  rm -f "$saved_wasm"
  echo "prepare_site: wasm в site/ оставлен прежним."
fi
if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  cache_rev=$(git -C "$ROOT" rev-parse --short=12 HEAD)
  if [ -n "$cache_rev" ] && [ -f "$ROOT/site/sw.js" ]; then
    perl -i -pe "s/monetopolis-shell-v2/monetopolis-shell-${cache_rev}/g" "$ROOT/site/sw.js"
    echo "prepare_site: кэш SW = monetopolis-shell-${cache_rev}"
  fi
fi
echo "site/ обновлён из app/dist. Закоммить изменения перед деплоем."
if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet -- site/rich-dad-game.wasm; then
  echo "prepare_site: diff wasm пуст, коммить его не нужно."
fi
