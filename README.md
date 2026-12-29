# Instruments

Physically modelled software instruments as **Rust audio plugins**: a CLAP plugin, a VST3 plugin wrapped via `clap-wrapper` (AU later), and a standalone app for PC and Raspberry Pi. The models are **fitted in Julia** to recordings and run in Rust on the audio thread; the two share only a model file (safetensors + manifest) and golden test vectors.

The first instrument is a **modal piano** fitted to the Salamander Grand Piano: modal strings, hammer, dampers, pedals, sympathetic resonance and a soundboard, with presets, microtuning (Scala files, MTS-ESP) and an editor in English, German and Simplified Chinese.

The second is a small **pipe organ** ([Spec 005](docs/specifications/spec-005-pipe-organ.md)): two manuals and pedal, 15 stops, every pipe computed from published physics without recordings. MIDI channel 1 plays the Great, 2 the Swell, 3 the Pedal. It is a first version and has not been compared with real pipes.

Three electric organs, also first versions computed from published circuits and measurements, not from recordings: a **tonewheel organ** ([Spec 004](docs/specifications/spec-004-hammond-organ.md)) with drawbars, percussion, scanner vibrato and rotary speaker (channel 1 plays the upper manual, 2 the lower, 3 the pedals; the sustain pedal switches the rotary speaker), and two transistor **combo organs**, one with drawbars and one with tabs.

An **electric piano** ([Spec 006](docs/specifications/spec-006-electric-pianos.md)) with three models, each with a nonlinear pickup per key: a bright piano with struck tines and one with struck reeds, both computed from published values without recordings, and a warm one with tines, fitted to the free recordings jRhodes3d by Jeff Learman (CC BY 4.0). It is a first version: the direct signal, without amplifier and tremolo.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-editor-dark.png">
  <img alt="The Instruments Piano editor: tuning, hammer and pedal parameters, output meters and the 88-key keyboard" src="docs/assets/readme-editor-light.png">
</picture>

Documentation is the vault in [`docs/`](docs/index.md), published at <https://mathstruct.github.io/Instruments/>.

## Getting started

Requires [Nix](https://nixos.org/download) with flakes enabled.

```bash
nix develop          # Rust, Node, audio/GUI libs; Julia from your system if >= 1.13, else from Nix
nix develop .#pure   # the same, but always the flake's pinned Julia
```

With direnv: `direnv allow` once.

[Graphicle](https://github.com/Graphicle-AI/graphicle) (code graph for coding agents) is optional: an installed `graphicle` is used as it is; `INSTRUMENTS_NIX_GRAPHICLE=1 nix develop` builds the flake's pinned one instead (from source, ~20 min the first time).

```bash
just docs-serve      # preview the vault on http://localhost:8080
```

## Installing from a release

Releases on [GitHub Releases](https://github.com/MathStruct/Instruments/releases) ship the CLAP plugin, the VST3 plugin and the `instruments-standalone` app.

### Debian, Ubuntu and Raspberry Pi OS (`.deb`)

Download `mathstruct-instruments_<version>_amd64.deb` (x86_64) or `mathstruct-instruments_<version>_arm64.deb` (ARM64, Raspberry Pi OS bookworm+) and install with:

```bash
sudo apt install ./mathstruct-instruments_<version>_amd64.deb
```

Installs into `/usr/lib/clap`, `/usr/lib/vst3`, `/usr/bin`, `/usr/share/applications` and `/usr/share/icons/hicolor`. Requires glibc 2.35 or newer. GUI and JACK libraries are `Recommends`, so the package also installs cleanly on headless machines.

### Arch Linux (AUR)

Install `mathstruct-instruments-bin` from the AUR (or build from the `PKGBUILD` attached to each release):

```bash
paru -S mathstruct-instruments-bin   # or yay -S mathstruct-instruments-bin
```

### Nix (Linux)

```bash
nix profile install github:MathStruct/Instruments#instruments
nix run github:MathStruct/Instruments          # run instruments-standalone directly
```

For NixOS / Home Manager flakes, add `inputs.instruments.overlays.default` to `nixpkgs.overlays` to get `pkgs.instruments`.

### Release archives (Linux, macOS, Windows)

Download the `.tar.gz` (Linux x86_64 / aarch64) or `.zip` (Windows x86_64 / macOS universal) from [GitHub Releases](https://github.com/MathStruct/Instruments/releases), extract it and follow `INSTALL.txt`.

## Releases

Run `cargo xtask release-version` to set the workspace version and update `Cargo.lock`. Commit both files, tag that commit with the printed `YYYYMMDD.N` tag, and push the commit and tag. GitHub Actions builds and validates the archives, `.deb` packages (`debian:bookworm` and `ubuntu:24.04` containers + `lintian`) and Arch `PKGBUILD` / `.SRCINFO` (`archlinux:latest` container + `namcap`), then creates a draft release.

## Building the plugin

```bash
cargo nextest run                         # tests (in the dev shell)
cargo xtask bundle --release             # → target/bundled/Instruments.{clap,vst3}
clap-validator validate target/bundled/Instruments.clap
vst3-validator target/bundled/Instruments.vst3
```

Install by copying `Instruments.clap` to `~/.clap` (Linux), `~/Library/Audio/Plug-Ins/CLAP` (macOS) or `%COMMONPROGRAMFILES%\CLAP` (Windows), and `Instruments.vst3` to `~/.vst3` (Linux), `~/Library/Audio/Plug-Ins/VST3` (macOS) or `%COMMONPROGRAMFILES%\VST3` (Windows). The piano is work in progress: the plugin plays the `salamander-c5` model (`models/piano/`); physical variants with a convolution soundboard are being compared in listening tests.

## Listening

Demo renders of the current piano (a few MIDI pieces, refreshed by every task that changes the sound) are on the branch [`listening`](https://github.com/MathStruct/Instruments/tree/listening/demos): sources and licences in [`demos/README.md`](demos/README.md), what changed in [`demos/CHANGES.md`](demos/CHANGES.md).

## Standalone app

```bash
cargo run --release -p instruments-standalone -- --instrument piano   # audio via cpal, MIDI via midir
```

On a desktop it opens the editor in its own window; closing the window ends it. Where there is no screen (a service, a bare console, SSH) its controls are a web remote instead, the same egui editor in a browser on the local network ([ADR-0008](docs/decisions/adr-0008-standalone-instrument-with-web-remote.md)); on a desktop start that too with `--web on` or `--port 8099` (default port 8080). The address and pairing code are printed at the start. `--gui on|off` forces the window on or off.

It plays through PipeWire, PulseAudio (natively, also through PipeWire's PulseAudio server), JACK when chosen, or ALSA (`--audio-system`, default: whichever runs, in that order). The *Setup* page, in the window and on a paired phone, switches the audio system, output device, sample rate, buffer and MIDI inputs while it plays, and saves them in `~/.config/instruments/standalone.toml`. The Raspberry Pi build has no window and only ALSA (`--no-default-features`, [T-028](docs/backlog/core-engine/t-028-raspberry-pi-3.md)).

## Layout

| Path | What |
| --- | --- |
| `flake.nix`, `rust-toolchain.toml` | The toolchain ([docs](docs/architecture/toolchain.md)) |
| `docs/` | Obsidian vault: spec, architecture, decisions, backlog |
| `site/` | Builds the vault with Quartz |
| `crates/dsp`, `crates/convolution` | Framework-free DSP core; zero-latency partitioned convolution |
| `crates/instrument`, `crates/params`, `crates/model-format`, `crates/tuning` | The instrument interface and presets; parameter descriptions and state; model file reader; microtuning |
| `crates/piano` | The piano: engine, parameters, models, presets, its editor |
| `crates/gui`, `crates/plugin`, `crates/vst3`, `crates/standalone` | Shared egui widgets; the CLAP plugin; the VST3 wrapper (`clap-wrapper`); the app without a DAW (`instruments-standalone`) |
| `crates/demos`, `crates/xtask` | Offline demo renders; bundling and releases |
| `training/` | Julia: analysis of recordings, fitting, evaluation ([README](training/README.md)) |
| `models/` | Fitted models that are shipped or compared (safetensors + manifest) |
| `demos/`, `release/` | The demo set (MIDI, sources and licences); release files (install notes, icons) |

## License

[MIT](LICENSE). See [NOTICE](NOTICE) for model and font attributions.
