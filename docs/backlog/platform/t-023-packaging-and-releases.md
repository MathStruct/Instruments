---
title: "T-023 — A tag builds the plugin and the app for every platform as a draft release"
---
# T-023 — A tag builds the plugin and the app for every platform as a draft release

**Status:** in progress · **Area:** ci, rust · **Depends on:** T-009 (done), T-071 (done)

**Read for that:** [[releases|Releases]], [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]] (4, 6), [[t-071-one-plugin-for-all-instruments|T-071]] (*Result*).

**Why:** nobody can use the plugin without building it, and neither macOS nor Windows has ever been built.

## Decisions (Claude, 2026-12-11; say if one is wrong)

- **D1 Platforms:** `linux-x86_64`, `linux-aarch64` (the Pi), `windows-x86_64`, `macos-universal` (arm64 + x86_64, joined with `lipo`). Linux is built on Ubuntu 22.04, so it needs glibc 2.35 or newer. Windows links the C runtime statically, so no redistributable is needed. macOS 11 or newer.
- **D2 One archive per platform**, `Instruments-<version>-<platform>.tar.gz` (Linux) or `.zip`, holding one directory of the same name: `Instruments.clap`, `instruments-standalone`, `INSTALL.txt`, `LICENSE`, `NOTICE`, `THIRD-PARTY-LICENSES.txt`, and the model's and fonts' licence files in `licenses/`. `SHA256SUMS` beside the archives.
- **D3 The packaging is in `cargo xtask package`**, so a platform's archive can be made and tried without CI.
- **D4 Version:** a tag `v<version>` must equal the workspace version, else the run fails before building.
- **D5 A tag makes a *draft* release.** The maintainer reads it and publishes it by hand. A push to the scratch branch `release-test`, or a manual run, builds the same archives without a release.
- **D6 Every archive is checked before it is released:** `clap-validator` (at the flake's revision) on the plugin from the archive, and `instruments-standalone --version`. This is the first check of macOS and Windows; the test suite itself stays on Linux.
- **D7 Third-party licences** come from `cargo-about`, which fails on a licence that is not on its list. `NOTICE` is written by hand (ADR-0007, 6).
- **Signing:** ad-hoc on macOS; Windows unsigned ([[releases|Releases]]).

**Done when:** a push to `release-test` gives four checked archives with the contents of D2; a tag that does not match the version fails; the README says how to install from a release. Cutting the first release (the tag) is the maintainer's decision.
