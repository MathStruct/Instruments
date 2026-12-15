#!/usr/bin/env bash
# T-027 step 1: builds the web remote spike (spikes/web-remote) for the browser and
# measures what a phone downloads. Run it in the dev shell, which brings wasm-bindgen
# and wasm-opt (binaryen):
#
#   nix develop -c scripts/build-web-spike.sh
#   scripts/nix-develop-git.sh -c scripts/build-web-spike.sh   # cloud sessions
#
# OUT_DIR=target/web-spike by default. Serve it over plain HTTP (no COOP/COEP needed):
#
#   python3 -m http.server -d target/web-spike 8000
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
OUT_DIR="${OUT_DIR:-${TARGET_DIR}/web-spike}"

echo "Building web-remote-spike for wasm32-unknown-unknown…"
cargo build --release --target wasm32-unknown-unknown -p web-remote-spike

mkdir -p "${OUT_DIR}"
echo "Running wasm-bindgen into ${OUT_DIR}…"
wasm-bindgen \
    --target web \
    --no-typescript \
    --out-dir "${OUT_DIR}" \
    "${TARGET_DIR}/wasm32-unknown-unknown/release/web_remote_spike.wasm"

if command -v wasm-opt >/dev/null; then
    echo "Optimising ${OUT_DIR}/web_remote_spike_bg.wasm with wasm-opt -O3…"
    wasm-opt -O3 "${OUT_DIR}/web_remote_spike_bg.wasm" \
        -o "${OUT_DIR}/web_remote_spike_bg.wasm.opt"
    mv "${OUT_DIR}/web_remote_spike_bg.wasm.opt" "${OUT_DIR}/web_remote_spike_bg.wasm"
else
    echo "wasm-opt not found: skipping the -O3 pass"
fi

cp spikes/web-remote/index.html "${OUT_DIR}/index.html"

# What a phone downloads: raw and gzip -9 (what a plain HTTP server sends when the
# phone asks for Content-Encoding: gzip).
printf '\n%-34s %12s %12s\n' "FILE" "RAW" "GZIP -9"
total_raw=0
total_gzip=0
while IFS= read -r file; do
    raw=$(stat -c %s "${file}")
    gzip=$(gzip -9 -c "${file}" | wc -c)
    printf '%-34s %10d B %10d B\n' "${file#"${OUT_DIR}"/}" "${raw}" "${gzip}"
    total_raw=$((total_raw + raw))
    total_gzip=$((total_gzip + gzip))
done < <(find "${OUT_DIR}" -maxdepth 1 -type f | sort)
printf '%-34s %10d B %10d B\n' "TOTAL" "${total_raw}" "${total_gzip}"
