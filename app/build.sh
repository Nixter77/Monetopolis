#!/usr/bin/env bash
# Сборка wasm-версии в dist/.
# Работает в bash на Linux и macOS (Intel / Apple Silicon) и при запуске ./build.sh из zsh.
# Нужно: rustup target add wasm32-unknown-unknown
# На macOS ALSA не нужна (звук идёт через CoreAudio). wasm-opt (binaryen) опционален.
set -euo pipefail
cd "$(dirname "$0")"

filesize() {
  # POSIX: `wc -c <file` есть и в GNU, и в BSD; убираем пробелы.
  wc -c < "$1" | tr -d ' [:space:]'
}

cargo build --release --target wasm32-unknown-unknown --bin rich-dad-game
rm -rf dist && mkdir -p dist/assets/sfx dist/assets/sprites/placeholders dist/assets/sprites/backgrounds dist/assets/sprites/buildings dist/assets/sprites/characters dist/assets/sprites/ui
cp target/wasm32-unknown-unknown/release/rich-dad-game.wasm dist/
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Oz --strip-debug --strip-producers dist/rich-dad-game.wasm -o dist/rich-dad-game.wasm || echo "wasm-opt: пропущено"
fi
cp web/index.html web/rdg_storage.js web/rdg_compat.js dist/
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

echo "dist/ ready:"
ls -lh dist/ dist/assets/sfx/ dist/assets/sprites/placeholders/
wasm_bytes=$(filesize dist/rich-dad-game.wasm)
gzip_bytes=$(gzip -9 -c dist/rich-dad-game.wasm | wc -c | tr -d ' [:space:]')
echo "wasm: ${wasm_bytes} байт, gzip -9: ${gzip_bytes} байт"
if [ "$wasm_bytes" -gt 1258291 ]; then
  echo "WARNING: wasm превышает 1,2 МБ (${wasm_bytes} > 1258291)" >&2
fi
