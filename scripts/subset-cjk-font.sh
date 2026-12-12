#!/usr/bin/env bash
# Regenerate the bundled Simplified Chinese fallback from NotoSansCJK-Regular.ttc.
# Requires Python 3, fontTools, and pyftsubset.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 /path/to/NotoSansCJK-Regular.ttc" >&2
    exit 2
fi
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
source_font=$1
subset=$(mktemp -d)
trap 'rm -r "$subset"' EXIT
face=$(python3 - "$source_font" "$root/crates/gui/assets/i18n/zh-Hans.toml" "$subset/chars.txt" <<'PY'
from pathlib import Path
import sys
import tomllib

from fontTools.ttLib import TTCollection

with TTCollection(sys.argv[1], lazy=True) as collection:
    face = next(
        i for i, font in enumerate(collection.fonts)
        if font["name"].getDebugName(1) == "Noto Sans CJK SC"
    )
    cmap = collection.fonts[face].getBestCmap()

chars = set()
for row in range(0xB0, 0xD8):
    for cell in range(0xA1, 0xFF):
        try:
            chars.add(bytes((row, cell)).decode("gb2312"))
        except UnicodeDecodeError:
            pass
for first, last in [(0x3000, 0x303F), (0xFE10, 0xFE1F), (0xFE30, 0xFE4F), (0xFF00, 0xFFEF)]:
    chars.update(chr(code) for code in range(first, last + 1) if code in cmap)
with open(sys.argv[2], "rb") as catalogue:
    for value in tomllib.load(catalogue).values():
        chars.update(value)
missing = chars.difference(map(chr, cmap))
if missing:
    sys.exit(f"Source font lacks glyphs for {''.join(sorted(missing))}")
Path(sys.argv[3]).write_text("".join(sorted(chars)), encoding="utf-8")
print(face)
PY
)
pyftsubset "$source_font" --font-number="$face" --text-file="$subset/chars.txt" \
    --name-IDs='*' --output-file="$subset/NotoSansSC-Subset.otf"
if [[ $(wc -c < "$subset/NotoSansSC-Subset.otf") -ge 2500000 ]]; then
    echo "CJK subset must be smaller than 2.5 MB" >&2
    exit 1
fi
cp "$subset/NotoSansSC-Subset.otf" "$root/crates/gui/assets/fonts/"
