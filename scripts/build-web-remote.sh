#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
OUT_DIR="${OUT_DIR:-$TARGET_DIR/web-remote}"
TMP_DIR=$(mktemp -d)
trap 'rm -rf "$TMP_DIR"' EXIT
cargo build --profile wasm-release --target wasm32-unknown-unknown -p instruments-remote-ui
wasm-bindgen --target web --no-typescript --out-dir "$TMP_DIR" \
    "$TARGET_DIR/wasm32-unknown-unknown/wasm-release/instruments_remote_ui.wasm"
wasm="$TMP_DIR/instruments_remote_ui_bg.wasm"
if command -v wasm-opt >/dev/null; then
    wasm-opt -Oz --enable-bulk-memory --enable-simd --enable-sign-ext --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue "$wasm" -o "$TMP_DIR/remote.wasm"
    wasm="$TMP_DIR/remote.wasm"
fi
mkdir -p "$OUT_DIR/assets"
asset() {
    local name
    name="assets/remote.$(sha256sum "$1" | cut -c1-12).$2"
    cp "$1" "$OUT_DIR/$name"
    echo "$name"
}
js=$(asset "$TMP_DIR/instruments_remote_ui.js" js)
wasm=$(asset "$wasm" wasm)
sed -e "s|__JS__|./$js|g" -e "s|__WASM__|./$wasm|g" crates/remote-ui/index.html > "$OUT_DIR/index.html"
printf '%-36s %12s %12s\n' FILE RAW 'GZIP -9'
total=0
compressed=0
for file in index.html "$js" "$wasm"; do
    target="$OUT_DIR/$file"
    gzip -9 -n -k -f "$target"
    raw=$(wc -c < "$target")
    gz=$(wc -c < "$target.gz")
    printf '%-36s %12d %12d\n' "$file" "$raw" "$gz"
    total=$((total+raw))
    compressed=$((compressed+gz))
done
printf '["index.html","%s","%s"]\n' "$js" "$wasm" > "$OUT_DIR/manifest.json"
printf '%-36s %12d %12d\n' TOTAL "$total" "$compressed"
