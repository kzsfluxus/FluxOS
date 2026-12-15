#!/usr/bin/env bash
# Builds every app to wasm and assembles a ready-to-copy drive folder.
#   ./build.sh                 → dist/FluxOS
#   ./build.sh /media/usb/FluxOS
# Existing files in data/ are never overwritten.
set -euo pipefail
cd "$(dirname "$0")"

OUT="${1:-dist/FluxOS}"
APPS=(editor calendar photo calculator files sheet writer settings search todo archive music books passwords news)
TARGET=wasm32-unknown-unknown

rustup target add "$TARGET" >/dev/null 2>&1 || true

pkgs=()
for a in "${APPS[@]}"; do pkgs+=(-p "fluxos-$a"); done
cargo build --release --target "$TARGET" "${pkgs[@]}"

mkdir -p "$OUT/apps" "$OUT/data"
cp host/index.html host/gl.js host/dialogs.js host/vault.js host/worker.js host/host.js host/i18n.js host/host.css host/logo.svg "$OUT/"
# Every script and stylesheet index.html loads must be there (a missing one only shows up in the browser).
for f in $(grep -oE '(src|href)="[^":]+\.(js|css|svg)"' host/index.html | sed -E 's/^[a-z]+="//; s/"$//'); do
  [ -f "$OUT/$f" ] || { echo "build.sh: $f is loaded by index.html but was not copied" >&2; exit 1; }
done
# Shared system files (fonts…). FluxOS's own files are refreshed; system/grants.json
# is written by the host and not part of assets/, so it stays untouched.
mkdir -p "$OUT/system" "$OUT/files"
cp -R assets/system/. "$OUT/system/"

for a in "${APPS[@]}"; do
  mkdir -p "$OUT/apps/$a" "$OUT/data/$a"
  cp "apps/$a/manifest.json" "$OUT/apps/$a/"
  for icon in apps/$a/*.svg apps/$a/*.png; do
    if [ -e "$icon" ]; then cp "$icon" "$OUT/apps/$a/"; fi
  done
  wasm="target/$TARGET/release/fluxos_$a.wasm"
  if command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Os --strip-debug --enable-simd "$wasm" -o "$OUT/apps/$a/app.wasm"
  else
    cp "$wasm" "$OUT/apps/$a/app.wasm"
  fi
  printf '  %-10s %6s KB\n' "$a" "$(( $(stat -c%s "$OUT/apps/$a/app.wasm" 2>/dev/null || stat -f%z "$OUT/apps/$a/app.wasm") / 1024 ))"
done

# Sample documents, only where nothing exists yet (never overwrites your files).
if [ -d sample-files ]; then
  cp -Rn sample-files/. "$OUT/files/" 2>/dev/null || true
fi

echo "Kész: $OUT — nyisd meg az index.html-t Chrome-ban vagy Edge-ben."
