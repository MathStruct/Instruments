---
title: "T-088 — The 𝄞 as the icon of the plugin, the standalone app and the websites"
---
# T-088 — The 𝄞 as the icon of the plugin, the standalone app and the websites

**Status:** done (2026-12-12) · **Area:** release, web, docs · **Depends on:** [[t-023-packaging-and-releases|T-023]] (done)

**Read for that:** [[releases|Releases]] (*Icon*).

**What:** the maintainer asked for the 𝄞 as the icon of the instrument and its websites, and for the math𝄞struct wordmark on this vault's site, linking to mathstruct.org/instruments/ (2026-12-12). Other MathStruct sites stay as they are.

## Result

- **Icon:** `release/icon/` (source `icon.svg`, `build.sh`, committed PNGs, `.icns`, `.ico`, and `clef.svg` for favicons). macOS: the bundle's `Contents/Resources/Instruments.icns` with `CFBundleIconFile` (`cargo xtask`); Windows: `instruments-standalone.exe` through `crates/standalone/build.rs` (`winresource`). Linux plugins and executables have no icon of their own.
- **Vault site:** `site/static/icon.png` (favicon and title icon); `site/quartz.layout.ts` sets `wordmarkStyle: "clef"` and `wordmarkHref`, options added to MathStruct's Quartz in [MathStruct/quartz#13](https://github.com/MathStruct/quartz/pull/13), default unchanged. `site/build.sh` pins that PR's commit.
- **Astro pages** on mathstruct.org/instruments: `Layout` takes an `icon`; the Instruments pages pass `/instruments/favicon.svg` ([MathStruct.github.io#33](https://github.com/MathStruct/MathStruct.github.io/pull/33)).

**Checked:** gates, `cargo xtask bundle --release` + clap-validator (38 passed), the vault built against the PR's Quartz (wordmark link and icon in the output), `astro build` (favicon on the Instruments pages only). **Not checked locally:** the macOS bundle and the Windows `.exe` (the `release-test` CI run builds both).
