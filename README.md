# Instruments

Software instruments as **Rust audio plugins** (CLAP + VST3, standalone), with learned models (state-space models) **trained in Julia** and run in Rust on the audio thread.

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

Download the archive for your system from [GitHub Releases](https://github.com/MathStruct/Instruments/releases). Extract it and follow `INSTALL.txt` to install the CLAP plugin or run the standalone app.

## Releases

Run `cargo xtask release-version` to set the workspace version and update `Cargo.lock`. Commit both files, tag that commit with the printed `YYYYMMDD.N` tag, and push the commit and tag. GitHub Actions builds the archives and creates a draft release.

## Building the plugin

```bash
cargo nextest run                         # tests (in the dev shell)
cargo xtask bundle --release             # → target/bundled/Instruments.clap
clap-validator validate target/bundled/Instruments.clap
```

Install by copying the bundle to `~/.clap` (Linux), `~/Library/Audio/Plug-Ins/CLAP` (macOS) or `%COMMONPROGRAMFILES%\CLAP` (Windows). The piano is work in progress: it plays the stage-1 modal piano fitted to the Salamander Grand Piano (dampers fitted to its release samples).

## Listening

Demo renders of the current piano (a few MIDI pieces, refreshed by every task that changes the sound) are on the branch [`listening`](https://github.com/DanielBoigk/Instruments/tree/listening/demos): sources and licences in [`demos/README.md`](demos/README.md), what changed in [`demos/CHANGES.md`](demos/CHANGES.md).

## Layout

| Path | What |
| --- | --- |
| `flake.nix`, `rust-toolchain.toml` | The toolchain ([docs](docs/architecture/toolchain.md)) |
| `docs/` | Obsidian vault: spec, architecture, decisions, backlog |
| `site/` | Builds the vault with Quartz |
| `crates/dsp`, `crates/instrument`, `crates/piano`, `crates/plugin`, `crates/standalone`, `crates/demos`, `crates/xtask` | Shared DSP, the instrument interface, the piano engine, the CLAP plugin, the headless app (`instruments-standalone`), demo renders, bundling |
| `demos/` | The demo set (MIDI, sources and licences) |
| `training/`, `models/` | Planned: see [Overview](docs/architecture/overview.md) |

## License

[MIT](LICENSE). See [NOTICE](NOTICE) for model and font attributions.
