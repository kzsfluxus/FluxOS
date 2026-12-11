#!/usr/bin/env bash
# Builds the egui spike into an existing drive folder (made by build.sh).
# Also refreshes the host and system files the spike needs.
#   ./spike.sh                 → dist/FluxOS
#   ./spike.sh /media/usb/FluxOS
set -euo pipefail
cd "$(dirname "$0")"

OUT="${1:-dist/FluxOS}"
T=wasm32-unknown-unknown
[ -d "$OUT/apps" ] || { echo "Előbb futtasd a ./build.sh-t ($OUT/apps nem létezik)"; exit 1; }
rustup target add "$T" >/dev/null 2>&1 || true
cp host/index.html host/gl.js host/dialogs.js host/host.js host/host.css host/logo.svg "$OUT/"
# Shared system files (fonts…). FluxOS's own files are refreshed; system/grants.json
# is written by the host and not part of assets/, so it stays untouched.
mkdir -p "$OUT/system" "$OUT/files"
cp -R assets/system/. "$OUT/system/"

build() {
  cargo build --release --target "$T" -p fluxos-egui-spike   # SIMD: see .cargo/config.toml
  local wasm="target/$T/release/fluxos_egui_spike.wasm"
  local dir="$OUT/apps/egui-spike"
  mkdir -p "$dir" "$OUT/data/egui-spike"
  if command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Os --strip-debug --enable-simd "$wasm" -o "$dir/app.wasm"
  else
    cp "$wasm" "$dir/app.wasm"
  fi
  cp apps/egui-spike/manifest.json "$dir/"
  local bytes; bytes=$(stat -c%s "$dir/app.wasm" 2>/dev/null || stat -f%z "$dir/app.wasm")
  local gz; gz=$(gzip -9 -c "$dir/app.wasm" | wc -c)
  printf '  %-18s %6s KB  (gzip: %s KB)\n' "egui-spike" $((bytes / 1024)) $((gz / 1024))
}

echo "Méret:"
build
command -v wasm-opt >/dev/null 2>&1 || echo "  (wasm-opt nélkül — telepítve kisebb lenne: binaryen)"
echo "Kész. Nyisd meg: $OUT/index.html → egui próba"
