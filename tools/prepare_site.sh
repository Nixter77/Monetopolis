#!/usr/bin/env bash
# Пересобрать wasm и обновить каталог site/ (его забирает Vercel).
# Запуск из корня репозитория: bash tools/prepare_site.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/app"
./build.sh
cp web/manifest.webmanifest web/sw.js dist/
mkdir -p dist/icons
cp -a web/icons/. dist/icons/
rm -rf "$ROOT/site"
mkdir -p "$ROOT/site"
# POSIX: копируем содержимое dist/ в site/
cp -a dist/. "$ROOT/site/"
find "$ROOT/site" -name .DS_Store -delete
echo "site/ обновлён из app/dist. Закоммить изменения перед деплоем."
