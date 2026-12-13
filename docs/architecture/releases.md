---
title: "Releases — bundles, platforms and what ships with the plugin"
---
# Releases — bundles, platforms and what ships with the plugin

- **One bundle for all instruments** ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]]: `Instruments.clap`, with one CLAP plugin per instrument in it, `org.mathstruct.instruments.<instrument>`).
- **Bundling:** `cargo xtask bundle` builds the `.clap` for the host platform (a single shared library on Linux and Windows, a bundle directory on macOS), with the default model compiled in or placed next to it.
- **Install locations:** `~/.clap` (Linux), `%COMMONPROGRAMFILES%\CLAP` (Windows), `~/Library/Audio/Plug-Ins/CLAP` (macOS); documented in the README.
- **GitHub Releases** ([[t-023-packaging-and-releases|T-023]], [[t-084-date-release-tags|T-084]]). Run `cargo xtask release-version` to update `Cargo.toml` and `Cargo.lock`, commit both files, tag that commit with the printed `YYYYMMDD.N` tag, and push the commit and tag. The tag builds and checks one archive per platform (Linux x86_64 and aarch64, Windows x86_64, macOS universal) with the plugin, the standalone app, `LICENSE`, `NOTICE` and the other licence texts. GitHub Actions creates a **draft** release for review and manual publication. A push to `release-test` builds and checks the archives. Use `cargo xtask package` to make the archive locally.
- **Icon:** the 𝄞 (Noto Music's G clef, SIL OFL 1.1, as outlines). Source `release/icon/icon.svg`; `release/icon/build.sh` renders the PNGs, `Instruments.icns` (macOS bundle, `CFBundleIconFile`) and `Instruments.ico` (`instruments-standalone.exe`, through `crates/standalone/build.rs`); all outputs are committed. The vault's site has it as `site/static/icon.png` (`rsvg-convert -w 200 -h 200 release/icon/icon.svg`), and the Astro pages on mathstruct.org use `release/icon/clef.svg` as `landing/public/instruments/favicon.svg`.
- **Nix:** `nix build .#instruments` builds the plugin (`lib/clap/Instruments.clap`) and the standalone app (`bin/instruments-standalone`) for Linux (ADR-0009).
- **macOS signing:** notarisation needs a paid Apple developer account. For a free project: ad-hoc signing in CI and README instructions to remove the quarantine attribute (`xattr -dr com.apple.quarantine <bundle>`). Windows bundles are unsigned too (SmartScreen warns on first use).
- **What ships:** the plugin (MIT) with the default model fitted from CC BY data only. Models fitted from MAESTRO or MAPS are separate downloads under CC BY-NC-SA 4.0 ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).
- **Later:** VST3 and AU through clap-wrapper ([[adr-0001-clap-first-with-clack|ADR-0001]]).
