---
title: "T-084 — Release tags by date: YYYYMMDD.N instead of v<semver>"
---
# T-084 — Release tags by date: YYYYMMDD.N instead of v<semver>

**Status:** done (2026-12-13) · **Area:** ci, rust, docs · **Depends on:** [[t-023-packaging-and-releases|T-023]] (done)

**Read for that:** [[releases|Releases]], [[t-023-packaging-and-releases|T-023]], `.github/workflows/release.yml`, `crates/xtask/src/package.rs` (`check_tag`, `package_names`), `crates/xtask/src/main.rs` (macOS `Info.plist`).

**Why:** the maintainer wants releases tagged `YYYYMMDD.1` (the date, then a counter for a second release on the same day) (2026-12-12). Today a tag `v*` triggers the release, and `cargo xtask check-tag` requires it to equal `v` + the workspace version (0.1.0).

## What

1. The release workflow triggers on tags `[0-9]{8}.[0-9]+`; `check-tag` accepts a valid date (not in the future) and N ≥ 1, and checks it against the workspace version (D1).
2. The version shown everywhere (archive names `Instruments-20261212.1-<platform>`, CLAP descriptor, `instruments-standalone --version`, `Info.plist`, the GitHub release title) is `YYYYMMDD.N`.
3. `cargo xtask release-version` writes today's date and the next free N (from `git tag`) into the workspace version, so cutting a release is: run it, commit, tag, push.
4. [[releases|Releases]] and the README say how.

## Decisions (decided by the maintainer 2026-12-12: the proposals)

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | The Cargo version (Cargo needs semver, three numbers) | (a) **`version = "YYYYMMDD.N.0"` in the workspace, shown as `YYYYMMDD.N` (the `.0` dropped)**; (b) Cargo stays `0.1.0`, the release version comes from the tag through an environment variable at build time | **(a)**: local builds and `nix build` show the real version too; (b) gives every non-CI build a wrong version |
| **D2** | Which date | (a) **the UTC date of the release commit's day, written by `release-version`**; (b) the tag's date checked by CI | **(a)**, with `check-tag` checking only that the date is valid and not in the future, so a tag pushed after midnight still passes |

## Done when

- Tests for `check-tag` (valid, malformed, N = 0, impossible date, version mismatch) and for the displayed version.
- A push to `release-test` builds archives named with the date version; the first real tag makes the draft release.

## Implementation design (2026-12-13)

**I1 — The displayed version.** `crates/instrument/src/version.rs` (re-exported as `instruments_instrument::version`): `display_version(cargo: &str) -> &str` drops the `.0` from `YYYYMMDD.N.0` (eight digits, then N ≥ 1 without a leading zero, then `.0`) and returns any other version unchanged (`0.1.0` stays `0.1.0` until the first release), and `VERSION` / `version()` applies it to `env!("CARGO_PKG_VERSION")` (all crates share the workspace version). The plugin descriptor and `instruments-standalone --version` use it; xtask includes the same file with `#[path]` (no dependency on the instrument crate, one implementation) for archive names, `Info.plist` (`CFBundleShortVersionString` and `CFBundleVersion`) and `check-tag`.

**I2 — `check-tag TAG`** (D1, D2). Accepts `^[0-9]{8}\.[1-9][0-9]*$` whose date is a real Gregorian date (leap years) not after today's UTC date, and equal to `display_version` of the workspace version; anything else fails with a message naming the tag and what is wrong. Today comes from `SystemTime` converted to a civil date without a new dependency; the check takes it as an argument so tests fix it.

**I3 — `release-version`.** Takes today's UTC date, reads `git tag --list`, picks N = 1 + the largest N among tags `<today>.N` (1 if none), replaces the one `version = "…"` line in the root `Cargo.toml`'s `[workspace.package]` with `"<today>.N.0"` (an error, nothing written, unless exactly one such line), runs `cargo update --workspace` so `Cargo.lock` follows (the release workflow uses `--locked`), and prints the tag and the commands left (commit, `git tag <today>.N`, push both). The choice of N is a pure function tested on its own.

**I4 — The workflow.** `release.yml` triggers on tags `[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9].*` (`check-tag` does the exact check); the draft's title stays `Instruments $GITHUB_REF_NAME`. `nix build` keeps Cargo's version (`YYYYMMDD.N.0`) as the derivation version.

**I5 — Tests** (Done when). `display_version`: a date version with N = 1 and N = 12, `0.1.0`, `20261212.1.1`, seven or nine digits, N = 0. `check-tag`: valid; today; tomorrow; malformed (`v0.1.0`, `20261212`, `20261212.`, `20261212.01`, `20261212.1.0`, spaces); N = 0; impossible dates (`20261301`, `20260230`, `20250229`) and a leap day (`20280229`); a version mismatch. `release-version`'s N: no tags, other days' tags, `<today>.1` and `<today>.3`, junk tags like `<today>.x`. Archive names with a date version.

## Outcome (2026-12-13)

Built as designed. Codex implemented; GLM reviewed (no defects; it ran `release-version` end to end in a scratch git repository, including the restore of `Cargo.toml` when `cargo update` fails). Gemini was out of quota.

- `instruments_instrument::version::{display_version, version}`; xtask includes the same file with `#[path]`. `check-tag` takes today's UTC date as an argument (`package::today_utc` in the binary).
- `release-version` restores `Cargo.toml` if `cargo update --workspace` fails, and prints the commit, tag and push commands.
- The workspace version stays `0.1.0` until the first release; the first tag is the maintainer's.
- A push to `release-test` with `release-version`'s output (run 49086195754) built and checked `Instruments-20261213.1-<platform>` on all four platforms, including macOS `codesign --verify` with the date version in `Info.plist`.
