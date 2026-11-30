#!/usr/bin/env bash
# Пересобрать wasm и обновить каталог site/ (его забирает Vercel).
# Запуск из корня репозитория: bash tools/prepare_site.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/app"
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
