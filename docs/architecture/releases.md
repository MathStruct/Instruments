---
title: "Releases — bundles, platforms and what ships with the plugin"
---
# Releases — bundles, platforms and what ships with the plugin

- **One bundle for all instruments** ([[adr-0009-one-plugin-and-one-app-for-all-instruments|ADR-0009]]: `Instruments.clap`, with one CLAP plugin per instrument in it, `org.mathstruct.instruments.<instrument>`).
- **Bundling:** `cargo xtask bundle` builds the `.clap` for the host platform (a single shared library on Linux and Windows, a bundle directory on macOS), with the default model compiled in or placed next to it.
- **Install locations:** `~/.clap` (Linux), `%COMMONPROGRAMFILES%\CLAP` (Windows), `~/Library/Audio/Plug-Ins/CLAP` (macOS); documented in the README.
- **GitHub Releases:** a tag builds Linux, Windows and macOS bundles in CI and attaches them, together with `LICENSE`, `NOTICE` and attributions.
- **Nix:** `nix build .#instruments` builds the plugin (`lib/clap/Instruments.clap`) and the standalone app (`bin/instruments-standalone`) for Linux (ADR-0009).
- **macOS signing:** notarisation needs a paid Apple developer account. For a free project: ad-hoc signing in CI and README instructions to remove the quarantine attribute (`xattr -dr com.apple.quarantine <bundle>`). Windows bundles are unsigned too (SmartScreen warns on first use).
- **What ships:** the plugin (MIT) with the default model fitted from CC BY data only. Models fitted from MAESTRO or MAPS are separate downloads under CC BY-NC-SA 4.0 ([[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]]).
- **Later:** VST3 and AU through clap-wrapper ([[adr-0001-clap-first-with-clack|ADR-0001]]).
