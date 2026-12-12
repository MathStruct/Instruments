#!/usr/bin/env bash
# Regenerate the bundled Simplified Chinese fallback from LXGW WenKai Screen
# (https://github.com/lxgw/LxgwWenKai-Screen/releases, LXGWWenKaiScreen.ttf).
# The OFL reserves the names "LXGW" and 霞鹜 for unmodified copies, so the subset is renamed.
# Requires Python 3, fontTools, and pyftsubset.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 /path/to/LXGWWenKaiScreen.ttf" >&2
    exit 2
fi
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
source_font=$1
output=InstrumentsKaiSC-Subset.ttf
subset=$(mktemp -d)
trap 'rm -r "$subset"' EXIT
python3 - "$source_font" "$root/crates/gui/assets/i18n/zh-Hans.toml" "$subset/chars.txt" <<'PY'
from pathlib import Path
import sys
import tomllib

from fontTools.ttLib import TTFont

font = TTFont(sys.argv[1], lazy=True)
if font["name"].getDebugName(1) != "LXGW WenKai Screen":
    sys.exit("Expected the LXGW WenKai Screen font")
cmap = font.getBestCmap()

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
missing = {c for c in chars if ord(c) > 0xFF}.difference(map(chr, cmap))
if missing:
    sys.exit(f"Source font lacks glyphs for {''.join(sorted(missing))}")
Path(sys.argv[3]).write_text("".join(sorted(chars)), encoding="utf-8")
PY
pyftsubset "$source_font" --text-file="$subset/chars.txt" --layout-features='*' \
    --name-IDs='*' --output-file="$subset/raw.ttf"
python3 - "$subset/raw.ttf" "$subset/$output" <<'PY'
import sys

from fontTools.ttLib import TTFont

font = TTFont(sys.argv[1])
names = font["name"]
# Drop every name record that carries a Reserved Font Name, then set our own.
for record in list(names.names):
    if record.nameID in (1, 3, 4, 6, 16, 17, 18, 21, 22) or record.nameID >= 256:
        names.removeNames(nameID=record.nameID)
family = "Instruments Kai SC"
for name_id, text in [(1, family), (2, "Regular"), (3, f"{family} Subset"), (4, family),
                      (6, "InstrumentsKaiSC-Regular")]:
    names.setName(text, name_id, 3, 1, 0x409)
    names.setName(text, name_id, 1, 0, 0)
names.setName("Subset of LXGW WenKai Screen 1.530 for the Instruments editor; renamed as the "
              "SIL Open Font License requires for its Reserved Font Names.", 10, 3, 1, 0x409)
for record in names.names:
    text = record.toUnicode()
    # Font names only: copyright, manufacturer, designer and licence records keep the attribution.
    if record.nameID in (1, 3, 4, 6, 16, 17, 18, 21, 22) and ("LXGW" in text or "霞鹜" in text):
        sys.exit(f"name {record.nameID} still carries a Reserved Font Name: {text}")
font.save(sys.argv[2])
PY
if [[ $(wc -c < "$subset/$output") -ge 2500000 ]]; then
    echo "CJK subset must be smaller than 2.5 MB" >&2
    exit 1
fi
cp "$subset/$output" "$root/crates/gui/assets/fonts/"
