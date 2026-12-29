#!/usr/bin/env bash
# Runs the ignored X11 GUI smoke tests on a virtual X server: the plugin's editor
# (crates/plugin/tests/gui_x11.rs), then the standalone's window (crates/standalone/tests/window_x11.rs).
# Run it in the `gui-test` dev shell, which brings Xvfb and Mesa's software OpenGL from Nix:
#
#   nix develop .#gui-test -c scripts/gui-smoke-test.sh
#   scripts/nix-develop-git.sh .#gui-test -c scripts/gui-smoke-test.sh   # cloud sessions
#
# Extra arguments go to the test binary. For themed captures:
#   GUI_SMOKE_THEME=light GUI_SMOKE_PPM=/tmp/piano-light.ppm scripts/gui-smoke-test.sh
#   GUI_SMOKE_THEME=dark GUI_SMOKE_PPM=/tmp/piano-dark.ppm scripts/gui-smoke-test.sh
# Set GUI_SMOKE_SCALE=1.5 or 2 for a high-DPI capture, and GUI_SMOKE_SIZE=1100x600 (logical
# points) to resize the open editor before the capture.
# GUI_SMOKE_ORGAN_PPM captures the organ's editor.
# Override the editor language with GUI_SMOKE_LANGUAGE=en|de|zh-Hans.
# -noreset: otherwise the server resets when an editor's last client leaves, and refuses the next one.
set -euo pipefail
if [[ -n ${GUI_SMOKE_LANGUAGE:-} ]]; then
    export INSTRUMENTS_LANGUAGE="$GUI_SMOKE_LANGUAGE"
fi
cd "$(dirname "${BASH_SOURCE[0]}")/.."
xvfb-run -a -s "-screen 0 2560x1600x24 +extension GLX -noreset" \
  cargo test -p instruments-plugin --test gui_x11 -- --ignored --nocapture --test-threads=1 "$@"
exec xvfb-run -a -s "-screen 0 1920x1200x24 +extension GLX -noreset" \
  cargo test -p instruments-standalone --test window_x11 -- --ignored --nocapture
