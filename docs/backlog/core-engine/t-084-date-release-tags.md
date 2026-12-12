---
title: "T-084 — Release tags by date: YYYYMMDD.N instead of v<semver>"
---
# T-084 — Release tags by date: YYYYMMDD.N instead of v<semver>

**Status:** open (D1–D2 decided by the maintainer 2026-12-12, as proposed) · **Area:** ci, rust, docs · **Depends on:** [[t-023-packaging-and-releases|T-023]] (done)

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
