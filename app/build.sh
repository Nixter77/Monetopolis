#!/usr/bin/env bash
# Сборка wasm-версии в dist/.
# Работает в bash на Linux и macOS (Intel / Apple Silicon) и при запуске ./build.sh из zsh.
# Нужно: rustup target add wasm32-unknown-unknown
# На macOS ALSA не нужна (звук идёт через CoreAudio).
# wasm-opt обязателен. Зафиксированная версия этого репозитория — binaryen 120
# (см. docs/WASM_BUILD.md). Другая версия даёт другой модуль; prepare_site.sh
# тогда оставляет уже закоммиченный wasm, если исходник игры не менялся.
set -euo pipefail
cd "$(dirname "$0")"

filesize() {
  # POSIX: `wc -c <file` есть и в GNU, и в BSD; убираем пробелы.
  wc -c < "$1" | tr -d ' [:space:]'
}

wasm_magic_ok() {
  # \0asm == 0 97 115 109. Сравнение по байтам, без склейки чисел.
  set -- $(od -An -t u1 -N 4 "$1")
  [ "${1:-}" = 0 ] && [ "${2:-}" = 97 ] && [ "${3:-}" = 115 ] && [ "${4:-}" = 109 ]
}

# wasm-opt -Oz. Флаги шире базовых оставляем только если файл стал меньше и magic жив.
# --all-features не используем: оптимизатор может дописать simd/reference-types.
optimize_wasm() {
  local src="$1"
  if ! command -v wasm-opt >/dev/null 2>&1; then
    echo "FAIL: нет wasm-opt. Нужен binaryen (зафиксировано: version 120). См. docs/WASM_BUILD.md" >&2
    exit 1
  fi
  echo "wasm-opt: $(wasm-opt --version) (документированная версия: binaryen 120, см. docs/WASM_BUILD.md)"
  case "$(wasm-opt --version)" in
    *\ 120*) ;;
    *) echo "NOTE: версия wasm-opt не 120 — не коммитьте site/*.wasm, если исходники игры не менялись" >&2 ;;
  esac
  local orig tmp start_size best_size
  orig=$(mktemp "${TMPDIR:-/tmp}/rdg-wasm-in.XXXXXX")
  tmp=$(mktemp "${TMPDIR:-/tmp}/rdg-wasm-out.XXXXXX")
  cp "$src" "$orig"
  start_size=$(filesize "$src")
  # bash 3.2: локальные переменные родителя видны вызываемой функции.
  best_size=$start_size
  try_wasm_opt() {
    local flags="$1" sz
    # shellcheck disable=SC2086
    if wasm-opt $flags "$orig" -o "$tmp" && wasm_magic_ok "$tmp"; then
      sz=$(filesize "$tmp")
      if [ "$sz" -lt "$best_size" ]; then
        cp "$tmp" "$src"
        best_size=$sz
        echo "wasm-opt: оставлен меньший модуль, ${sz} байт (${flags})"
      else
        echo "wasm-opt: ${sz} байт не меньше ${best_size}, набор не оставлен (${flags})"
      fi
    else
      echo "wasm-opt: набор не применился (${flags})" >&2
    fi
  }
  # rustc 1.82+ / 1.99 кладёт memory.copy и trunc_sat. Без этих enable wasm-opt 133
  # отклоняет модуль, и прежний `|| echo пропущено` молча оставлял неоптимизированный wasm.
  local base_flags="-Oz --strip-debug --strip-producers --enable-bulk-memory --enable-nontrapping-float-to-int"
  try_wasm_opt "$base_flags"
  try_wasm_opt "$base_flags --strip-target-features"
  try_wasm_opt "-Oz --converge --strip-debug --strip-producers --strip-target-features --enable-bulk-memory --enable-nontrapping-float-to-int"
  if [ "$(filesize "$src")" -eq "$start_size" ]; then
    # На будущее: если rustc начнёт эмитить ещё sign-ext/multivalue, минимального набора мало.
    try_wasm_opt "-Oz --strip-debug --strip-producers --strip-target-features --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-multivalue --enable-reference-types"
  fi
  rm -f "$orig" "$tmp"
}

# Только игровой бин. balance_sim / balance_d1 в этот wasm не линкуются.
cargo build --release --target wasm32-unknown-unknown --bin rich-dad-game
rm -rf dist && mkdir -p dist/assets/sfx dist/assets/sprites/placeholders dist/assets/atlases
cp target/wasm32-unknown-unknown/release/rich-dad-game.wasm dist/
optimize_wasm dist/rich-dad-game.wasm
cp web/index.html web/rdg_storage.js web/rdg_compat.js web/rdg_boot.js web/sw.js web/manifest.webmanifest dist/
if [ ! -f web/mq_js_bundle.js ]; then
  curl -fsSL "https://not-fl3.github.io/miniquad-samples/mq_js_bundle.js" -o web/mq_js_bundle.js
fi
cp web/mq_js_bundle.js dist/
# Звуки: только WAV (OGG не декодируется в Safari < 18.4, GDD §6.2)
cp ../assets/sfx/*.wav dist/assets/sfx/
# Только плейсхолдеры: полный каталог PNG (~11 МБ) в деплой не кладём — есть атласы + градиентный фолбэк.
cp ../assets/sprites/placeholders/*.png dist/assets/sprites/placeholders/
# Атласы: WebP (клиент) + JSON. PNG-32 остаётся в assets/atlases репозитория как исходник, в site/ не копируем.
if [ -d ../assets/atlases ]; then
  for f in ../assets/atlases/*.json ../assets/atlases/*.webp; do
    [ -f "$f" ] || continue
    cp "$f" dist/assets/atlases/
  done
fi
# Штамп имени кэша SW по содержимому wasm (старые кэши снесёт activate).
if command -v python3 >/dev/null 2>&1; then
  python3 - "$PWD/dist" <<'PY'
import hashlib, sys
from pathlib import Path
root = Path(sys.argv[1])
wasm = (root / "rich-dad-game.wasm").read_bytes()
stamp = hashlib.sha256(wasm).hexdigest()[:12]
for name in ("sw.js", "index.html"):
    path = root / name
    if path.is_file():
        text = path.read_text(encoding="utf-8")
        path.write_text(text.replace("__RDG_CACHE_STAMP__", stamp), encoding="utf-8")
print("sw cache stamp:", stamp)
PY
fi


echo "dist/ ready:"
ls -lh dist/ dist/assets/sfx/ dist/assets/sprites/placeholders/
if ! wasm_magic_ok dist/rich-dad-game.wasm; then
  echo "FAIL: dist/rich-dad-game.wasm не начинается с magic \x00asm" >&2
  exit 1
fi
wasm_bytes=$(filesize dist/rich-dad-game.wasm)
gzip_bytes=$(gzip -9 -c dist/rich-dad-game.wasm | wc -c | tr -d ' [:space:]')
echo "wasm raw: ${wasm_bytes}"
echo "wasm gzip-9: ${gzip_bytes}"
if command -v brotli >/dev/null 2>&1; then
  brotli_bytes=$(brotli -q 11 -c dist/rich-dad-game.wasm | wc -c | tr -d ' [:space:]')
  echo "wasm brotli q11: ${brotli_bytes}"
  if [ "$brotli_bytes" -gt 280000 ]; then
    echo "NOTE: brotli q11 ${brotli_bytes} > цель 280000" >&2
  fi
else
  echo "wasm brotli q11: пропущено (нет команды brotli)"
fi
if grep -a -q balance_sim dist/rich-dad-game.wasm || grep -a -q balance_d1 dist/rich-dad-game.wasm; then
  echo "WARNING: в wasm есть строка balance_sim/balance_d1 — проверьте, что линкуется только --bin rich-dad-game" >&2
fi
# Жёсткий потолок verify_release.sh не ослабляем. Цели 1_000_000/360_000/280_000 — заметка, не fail:
# физический пол macroquad выше, см. app/web/WASM_SIZE.md.
if [ "$wasm_bytes" -gt 1258291 ]; then
  echo "WARNING: wasm превышает 1,2 МБ (${wasm_bytes} > 1258291)" >&2
fi
if [ "$wasm_bytes" -gt 1000000 ]; then
  echo "NOTE: wasm raw ${wasm_bytes} > цель 1000000" >&2
fi
if [ "$gzip_bytes" -gt 360000 ]; then
  echo "NOTE: gzip-9 ${gzip_bytes} > цель 360000" >&2
fi
