#!/usr/bin/env bash
# Сборка wasm-версии в dist/.
# Работает в bash на Linux и macOS (Intel / Apple Silicon) и при запуске ./build.sh из zsh.
# Нужно: rustup target add wasm32-unknown-unknown
# На macOS ALSA не нужна (звук идёт через CoreAudio).
# wasm-opt обязателен и только запиненной версии: docs/WASM_BUILD.md.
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

# Пин binaryen. Снято на этой машине 2026-11-30: `wasm-opt --version` печатает
# ровно «wasm-opt version 133 (version_133)». Бинарь: ~/.local/binaryen-version_133/bin/wasm-opt.
# Другая версия даёт другой wasm при том же исходнике. Молча не подменяем.
# Бриф V3 писал, что на другом боксе был binaryen 120. Это не замер этой машины.
WASM_OPT_PIN_LINE='wasm-opt version 133 (version_133)'

require_wasm_opt_pin() {
  if ! command -v wasm-opt >/dev/null 2>&1; then
    echo "FAIL: нет wasm-opt. Нужен binaryen, у которого --version печатает: ${WASM_OPT_PIN_LINE}" >&2
    echo "См. docs/WASM_BUILD.md" >&2
    exit 1
  fi
  local got
  got=$(wasm-opt --version 2>&1 | head -n 1 | tr -d '\r')
  if [ "$got" != "$WASM_OPT_PIN_LINE" ]; then
    echo "FAIL: wasm-opt не той версии." >&2
    echo "нужно: ${WASM_OPT_PIN_LINE}" >&2
    echo "сейчас: ${got}" >&2
    exit 1
  fi
}

# wasm-opt -Oz. Флаги шире базовых оставляем только если файл стал меньше и magic жив.
# --all-features не используем: оптимизатор может дописать simd/reference-types.
optimize_wasm() {
  local src="$1"
  require_wasm_opt_pin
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
rm -rf dist && mkdir -p dist/assets/sfx dist/assets/sprites/placeholders dist/assets/sprites/backgrounds dist/assets/sprites/buildings dist/assets/sprites/characters dist/assets/sprites/ui
cp target/wasm32-unknown-unknown/release/rich-dad-game.wasm dist/
optimize_wasm dist/rich-dad-game.wasm
cp web/index.html web/rdg_storage.js web/rdg_compat.js web/rdg_boot.js dist/
if [ ! -f web/mq_js_bundle.js ]; then
  curl -fsSL "https://not-fl3.github.io/miniquad-samples/mq_js_bundle.js" -o web/mq_js_bundle.js
fi
cp web/mq_js_bundle.js dist/
# Звуки: только WAV (OGG не декодируется в Safari < 18.4, GDD §6.2)
cp ../assets/sfx/*.wav dist/assets/sfx/
# Спрайты и фоны вынесены из wasm в статику (держим wasm <= 1,2 МБ)
cp ../assets/sprites/placeholders/*.png dist/assets/sprites/placeholders/
cp ../assets/sprites/backgrounds/*.png dist/assets/sprites/backgrounds/
cp ../assets/sprites/buildings/*.png dist/assets/sprites/buildings/
cp ../assets/sprites/characters/*.png dist/assets/sprites/characters/
cp ../assets/sprites/ui/*.png dist/assets/sprites/ui/
# Атласы. Исходные PNG выше не удалять: без манифеста загрузчик берёт их.
if [ -d ../assets/atlases ]; then
  mkdir -p dist/assets/atlases
  cp -R ../assets/atlases/. dist/assets/atlases/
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
