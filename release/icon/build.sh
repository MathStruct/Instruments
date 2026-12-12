#!/usr/bin/env bash
# Render the 𝄞 icon (icon.svg) to the PNG sizes, the macOS .icns and the Windows .ico.
# The outputs are committed, so builds need none of its tools. To regenerate, from the repository
# root, with the tools from the flake's pinned nixpkgs:
#   nix shell --inputs-from . nixpkgs#librsvg nixpkgs#imagemagick nixpkgs#python3 -c release/icon/build.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
for s in 16 32 48 64 128 256 512 1024; do rsvg-convert -w "$s" -h "$s" icon.svg -o "icon-$s.png"; done
magick icon-16.png icon-32.png icon-48.png icon-64.png icon-128.png icon-256.png Instruments.ico
# .icns: "icns", total length, then (type, length incl. 8-byte header, PNG) per size (big-endian)
python3 - <<'PY'
import struct
entries = [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256),
           (b"ic09", 512), (b"ic10", 1024)]
body = b""
for kind, size in entries:
    png = open(f"icon-{size}.png", "rb").read()
    body += kind + struct.pack(">I", len(png) + 8) + png
open("Instruments.icns", "wb").write(b"icns" + struct.pack(">I", len(body) + 8) + body)
PY
