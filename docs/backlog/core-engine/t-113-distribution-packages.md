---
title: "T-113 — Distribution packages: a .deb, an AUR PKGBUILD and the flake, installed like any other program"
---
# T-113 — Distribution packages: a .deb, an AUR PKGBUILD and the flake, installed like any other program

**Status:** open (decisions D1–D7 proposed by Claude, 2026-12-18; the maintainer decides before any code) · **Area:** ci, rust, nix, docs · **Depends on:** [[t-023-packaging-and-releases|T-023]] (done), [[t-112-standalone-as-a-desktop-app|T-112]] (done)

**Read for that:** [[releases|Releases]], [[t-023-packaging-and-releases|T-023]] (D1, D2, D6), [[t-112-standalone-as-a-desktop-app|T-112]] (*Result*: the Linux archive's features, the Nix package's wrapper), `crates/xtask/src/package.rs`, `.github/workflows/release.yml`, `release/INSTALL.txt`, `flake.nix` (`packages.instruments`).

**Why:** on Linux a release is a tarball today. To install it you copy files by hand into `~/.clap`, `~/.vst3`, `~/.local/bin` and `~/.local/share` (`release/INSTALL.txt`). The package manager then does not know about the files, and nothing updates or removes them. Debian/Ubuntu (and Raspberry Pi OS on the Pi) and Arch are the distributions in use around the project. The flake already has a package, but it is not documented as a way to install.

## What exists

- Every tag builds `Instruments-<version>-linux-{x86_64,aarch64}.tar.gz`, checked by `clap-validator`, Steinberg's `validator` and `instruments-standalone --version` (T-023 D6). It is built on Ubuntu 22.04 (glibc ≥ 2.35), with the app's features `window,pulseaudio,jack` (`LINUX_APP_FEATURES`). It contains the plugins, the app, `instruments-standalone.desktop`, `instruments.png` and the licence files.
- `nix build .#instruments` gives `lib/clap/Instruments.clap`, `lib/vst3/Instruments.vst3`, `bin/instruments-standalone` (wrapped for Mesa outside NixOS) and the `.desktop` file and icon under `share/`.
- System-wide plugin paths: CLAP searches `/usr/lib/clap` (CLAP `entry.h`), and VST3 searches `/usr/lib/vst3`.

## Decisions (proposed; say which are wrong)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | Which formats | (a) **`.deb` (amd64, arm64) + AUR `-bin` PKGBUILD + the flake documented**; (b) also `.rpm` (Fedora/openSUSE, e.g. with `cargo-generate-rpm`); (c) also Flatpak / AppImage; (d) also a nixpkgs submission | **(a)**. `.rpm` is cheap to add once the `.deb` exists, so it becomes its own task if anyone asks for it. Flatpak fits plugins badly: a Flatpak DAW only loads plugins shipped as `org.freedesktop.LinuxAudio.Plugins` extensions, and a host outside Flatpak does not see them. AppImage would cover only the app. Getting into nixpkgs means a nixpkgs maintainer and nixpkgs' review rules, so it is a later task. |
| **D2** | What goes into the packages | (a) **the binaries from the release archive, unchanged**; (b) a build from source per distribution (`cargo-deb`, a source PKGBUILD) | **(a)**: the packages ship exactly the binaries T-023 D6 checked, and they need no second build or Rust toolchain on the distribution's side. glibc ≥ 2.35 covers Debian 12+, Ubuntu 22.04+, Raspberry Pi OS bookworm+ and Arch. A source PKGBUILD (`mathstruct-instruments`, without `-bin`) can follow later. |
| **D3** | Package name | (a) `instruments`; (b) **`mathstruct-instruments`** (AUR `mathstruct-instruments-bin`) | **(b)**: `instruments` is too generic and would collide or confuse in Debian and the AUR. The program keeps its name, `instruments-standalone`. |
| **D4** | Install paths | — | `/usr/lib/clap/Instruments.clap`, `/usr/lib/vst3/Instruments.vst3/`, `/usr/bin/instruments-standalone`, `/usr/share/applications/instruments-standalone.desktop`, the icons in `/usr/share/icons/hicolor/<n>x<n>/apps/instruments.png` (all sizes from `release/icon/`), and the licences in `/usr/share/doc/mathstruct-instruments/` (Debian: `copyright` in machine-readable format) or `/usr/share/licenses/mathstruct-instruments/` (Arch). |
| **D5** | Dependencies | (a) **read from the binaries' `NEEDED` entries (`readelf -d`), mapped by hand to package names, with a test that fails when the `NEEDED` list changes**; (b) `dpkg-shlibdeps` (needs a Debian build environment) | **(a)**: libraries loaded at run time (OpenGL, Wayland, xkbcommon, JACK) become `Recommends` or `optdepends`, not hard dependencies, so the plugin installs on a headless machine. Watch for Debian's `libasound2` → `libasound2t64` rename: write `libasound2t64 \| libasound2`. |
| **D6** | Who builds and publishes | (a) **`cargo xtask package` also writes the `.deb` (with `dpkg-deb` from nixpkgs) and fills `PKGBUILD` + `.SRCINFO` with the version and the archives' SHA-256; the release workflow attaches the `.deb`s and the PKGBUILD to the draft release (listed in `SHA256SUMS`); the maintainer pushes the PKGBUILD to the AUR by hand**; (b) CI also pushes to the AUR (an SSH key as a secret); (c) its own apt repository | **(a)**. (b) can come later, once the AUR package exists. (c) would need a signing key and hosting, and nothing yet justifies that: `sudo apt install ./mathstruct-instruments_<version>_amd64.deb` is enough. |
| **D7** | Nix | (a) **document the flake (`nix profile install github:MathStruct/Instruments#instruments`, `nix run …`), add `apps.default` and an `overlays.default`, leave nixpkgs for later**; (b) submit to nixpkgs now | **(a)**: see D1. The package already works on NixOS and elsewhere (T-112). |

## What to build (once D1–D7 are settled)

1. `xtask package` on Linux: after the archive, stage the D4 tree from the same files and write `mathstruct-instruments_<version>_<arch>.deb` (`control` with `Depends` / `Recommends` from D5, `copyright`, `postinst` / `postrm` only if `update-desktop-database` / `gtk-update-icon-cache` need them; dpkg triggers usually do this). The version is `YYYYMMDD.N` ([[t-084-date-release-tags|T-084]]); it sorts correctly as a Debian version.
2. `release/arch/PKGBUILD.in`, filled by `xtask` into `PKGBUILD` and `.SRCINFO`: `source_x86_64` / `source_aarch64` = the release archives' URLs, `sha256sums_*` from `SHA256SUMS`.
3. `release.yml`: build and attach the `.deb`s and the PKGBUILD, and add them to `SHA256SUMS`.
4. A check job in `release.yml` for every package before the release: install the `.deb` in `debian:bookworm` and `ubuntu:24.04` containers (amd64; arm64 on the aarch64 runner) with `apt install ./….deb`, then run `instruments-standalone --version`, `clap-validator validate /usr/lib/clap/Instruments.clap`, `validator /usr/lib/vst3/Instruments.vst3`, `apt remove` (no files left). Run `lintian` with no errors. In `archlinux:latest` (x86_64): `makepkg -si` against the archive just built (via a `file://` source), then the same checks, and `namcap` with no errors.
5. Flake: `apps.default`, `overlays.default`.
6. README and `release/INSTALL.txt`: one section per way to install (`.deb`, AUR, Nix, archive). [[releases|Releases]]: what is built and where it installs.

**Done when:** a push to `release-test` gives, beside the four archives, `mathstruct-instruments_<version>_amd64.deb`, `…_arm64.deb` and a filled `PKGBUILD` + `.SRCINFO`, and the check job of step 4 passes for each. The `NEEDED` → dependency test is in `cargo nextest run`. README, `INSTALL.txt` and [[releases|Releases]] describe the three ways to install. The first AUR upload (it needs the maintainer's AUR account) is the maintainer's.

**Not in this task:** `.rpm`, Flatpak, AppImage, nixpkgs, an apt repository, pushing to the AUR from CI, the PipeWire-native app build (T-112: the archive keeps PulseAudio).
