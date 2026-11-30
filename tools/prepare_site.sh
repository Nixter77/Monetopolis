#!/usr/bin/env bash
# Пересобрать wasm и обновить каталог site/ (его забирает Vercel).
# Запуск из корня репозитория: bash tools/prepare_site.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/app"

# Если исходник игры не менялся с последнего коммита site/rich-dad-game.wasm,
# после сборки вернём этот модуль (разная версия wasm-opt не должна давать новый SHA).
saved_wasm=""
wasm_commit=""
if git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1 && git -C "$ROOT" cat-file -e HEAD:site/rich-dad-game.wasm 2>/dev/null; then
  wasm_commit=$(git -C "$ROOT" log -1 --format=%H -- site/rich-dad-game.wasm || true)
  if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet "$wasm_commit" -- \
      app/src app/Cargo.toml app/Cargo.lock app/.cargo assets/fonts; then
    saved_wasm=$(mktemp "${TMPDIR:-/tmp}/rdg-wasm-keep.XXXXXX")
    git -C "$ROOT" show "${wasm_commit}:site/rich-dad-game.wasm" > "$saved_wasm"
    echo "prepare_site: исходник игры не менялся с ${wasm_commit}."
    echo "prepare_site: site/rich-dad-game.wasm оставлю прежним."
  fi
fi

./build.sh
mkdir -p dist/icons
cp -a web/icons/. dist/icons/
# manifest уже кладёт build.sh; не перезаписываем штампованный sw.js из исходников.
if [ ! -f dist/manifest.webmanifest ]; then
  cp web/manifest.webmanifest dist/
fi
rm -rf "$ROOT/site"
mkdir -p "$ROOT/site"
cp -a dist/. "$ROOT/site/"
find "$ROOT/site" -name .DS_Store -delete
# В деплой не кладём PNG/AVIF атласов (клиент — WebP nl60) и не используемый мусор.
if [ -d "$ROOT/site/assets/atlases" ]; then
  find "$ROOT/site/assets/atlases" -name '*.png' -delete
  find "$ROOT/site/assets/atlases" -name '*.avif' -delete
fi
if [ -n "$saved_wasm" ]; then
  cp "$saved_wasm" "$ROOT/site/rich-dad-game.wasm"
  rm -f "$saved_wasm"
  echo "prepare_site: wasm в site/ оставлен прежним."
fi
# На всякий случай штамп кэша ещё раз на готовом site/.
if command -v python3 >/dev/null 2>&1 && [ -f "$ROOT/site/rich-dad-game.wasm" ]; then
  python3 - "$ROOT/site" <<'PY'
import hashlib, sys
from pathlib import Path
root = Path(sys.argv[1])
stamp = hashlib.sha256((root / "rich-dad-game.wasm").read_bytes()).hexdigest()[:12]
for name in ("sw.js", "index.html"):
    path = root / name
    if path.is_file():
        text = path.read_text(encoding="utf-8")
        if "__RDG_CACHE_STAMP__" in text:
            path.write_text(text.replace("__RDG_CACHE_STAMP__", stamp), encoding="utf-8")
print("site sw cache stamp:", stamp)
PY
fi
echo "site/ обновлён из app/dist. Закоммить изменения перед деплоем."
if [ -n "$wasm_commit" ] && git -C "$ROOT" diff --quiet -- site/rich-dad-game.wasm; then
  echo "prepare_site: diff wasm пуст, коммить его не нужно."
fi
