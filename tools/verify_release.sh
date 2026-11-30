#!/usr/bin/env bash
# Проверка релиза: тесты, wasm-бюджет, ассеты, запрещённые строки и глифы.
# macOS и Linux. Запуск из любой папки: bash tools/verify_release.sh
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT/app"

filesize() {
  wc -c < "$1" | tr -d ' [:space:]'
}

echo "== cargo test =="
cargo test
echo "== cargo test --release =="
cargo test --release
echo "== build.sh =="
./build.sh

wasm="$ROOT/app/dist/rich-dad-game.wasm"
raw=$(filesize "$wasm")
gz=$(gzip -9 -c "$wasm" | wc -c | tr -d ' [:space:]')
echo "wasm raw: ${raw}"
echo "wasm gzip -9: ${gz}"
if [ "$raw" -gt 1258291 ]; then
  echo "FAIL: wasm raw ${raw} > 1258291" >&2
  exit 1
fi
if [ "$gz" -gt 460800 ]; then
  echo "FAIL: gzip -9 ${gz} > 460800" >&2
  exit 1
fi

sfx_list=$(grep -oE 'sfx_[a-z0-9_]+\.wav' "$ROOT/app/src/ui/audio.rs" | sort -u)
sfx_n=$(printf '%s\n' "$sfx_list" | sed '/^$/d' | wc -l | tr -d ' [:space:]')
if [ "$sfx_n" -ne 10 ]; then
  echo "FAIL: в audio.rs найдено ${sfx_n} wav, нужно 10" >&2
  exit 1
fi
sfx_fail=0
while IFS= read -r f; do
  [ -n "$f" ] || continue
  path="$ROOT/app/dist/assets/sfx/$f"
  if [ ! -f "$path" ]; then
    echo "FAIL: нет dist/assets/sfx/$f" >&2
    sfx_fail=1
    continue
  fi
  # WAV LE: каналы на байте 22, частота на 24, битность на 34.
  set -- $(od -An -t u1 -j 22 -N 14 "$path")
  ch=$(( ${1} + ${2} * 256 ))
  rate=$(( ${3} + ${4} * 256 + ${5} * 65536 + ${6} * 16777216 ))
  bits=$(( ${13} + ${14} * 256 ))
  if [ "$ch" -ne 1 ] || [ "$rate" -ne 22050 ] || [ "$bits" -ne 16 ]; then
    echo "FAIL: $f не 22050 Гц 16-bit mono (каналы=$ch частота=$rate бит=$bits)" >&2
    sfx_fail=1
  fi
done <<EOF
$sfx_list
EOF
if [ "$sfx_fail" -ne 0 ]; then
  exit 1
fi

# Атласы в деплое: JSON + WebP. Loose PNG каталога больше не обязательны.
atlas_n=0
atlas_fail=0
if [ ! -d "$ROOT/app/dist/assets/atlases" ]; then
  echo "FAIL: нет dist/assets/atlases" >&2
  exit 1
fi
for json in "$ROOT/assets/atlases"/*.json; do
  [ -f "$json" ] || continue
  base=$(basename "$json")
  [ "$base" = "index.json" ] && continue
  atlas_n=$((atlas_n + 1))
  if [ ! -f "$ROOT/app/dist/assets/atlases/$base" ]; then
    echo "FAIL: нет dist/assets/atlases/$base" >&2
    atlas_fail=1
  fi
  webp=${base%.json}.webp
  if [ ! -f "$ROOT/app/dist/assets/atlases/$webp" ]; then
    echo "FAIL: нет dist/assets/atlases/$webp" >&2
    atlas_fail=1
  fi
done
if [ "$atlas_n" -lt 1 ]; then
  echo "FAIL: в assets/atlases нет манифестов" >&2
  exit 1
fi
if [ "$atlas_fail" -ne 0 ]; then
  exit 1
fi
# Плейсхолдеры — аварийный фолбэк персонажей, их копируем всегда.
ph_fail=0
for rel in placeholders/char_hero_front.png placeholders/char_hero_back.png; do
  if [ ! -f "$ROOT/app/dist/assets/sprites/$rel" ]; then
    echo "FAIL: нет dist/assets/sprites/$rel" >&2
    ph_fail=1
  fi
done
if [ "$ph_fail" -ne 0 ]; then
  exit 1
fi
echo "sfx: ${sfx_n}, atlases: ${atlas_n}, placeholders: ok"

if grep -RInE 'Cashflow|Rich Dad|Fast Track' "$ROOT/app/src/ui" "$ROOT/data"; then
  echo "FAIL: запрещённая строка в ui/ или data/" >&2
  exit 1
fi
if grep -RInE '→|★|▲|▼|🔒|⚠|✓' "$ROOT/app/src/ui" "$ROOT/data"; then
  echo "FAIL: глиф вне шрифта в ui/ или data/" >&2
  exit 1
fi

echo "verify_release: OK"
