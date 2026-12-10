---
title: "T-030 — Piano settings export and import from the GUI: presets panel, validated .inpiano round-trips, file I/O off the audio thread"
---
# T-030 — Piano settings export and import from the GUI: presets panel, validated .inpiano round-trips, file I/O off the audio thread

**Status:** done (D1–D6 accepted by the maintainer, 2026-12-10; D2 = (b); DAW check pending) · **Area:** rust, piano · **Depends on:** [[t-019-state-and-presets|T-019]] (done), [[t-020-piano-editor|T-020]] (done)

**Read for that:** [[spec-003-piano-editor|Spec 003]] (*Window*, *Presets*, *egui and audio*), [[t-019-state-and-presets|T-019]] (D1–D5 and *Outcome*: `.inpiano` TOML format, `Snapshot`, user presets directory), [[t-020-piano-editor|T-020]], [[t-047-editor-inspector|T-047]] (D5–D6: `[notes]` and model-mismatch handling), [[t-068-editor-string-scope|T-068]] (D5: `[strings]` and incompatible-target reporting), [[t-049-mts-esp-and-scala|T-049]] (D6: `[tuning]` and `TuningsPanel`), [[piano-notes|Piano notes]], `crates/params/src/{lib,preset}.rs`, `crates/piano/src/{lib,params,presets,gui}.rs`, `crates/piano/src/gui/{tunings,system_theme,tests}.rs`.

**Why:** [[t-019-state-and-presets|T-019]] defined the versioned `.inpiano` preset format and exposed factory and user presets to CLAP hosts, and [[t-049-mts-esp-and-scala|T-049]], [[t-047-editor-inspector|T-047]], and [[t-068-editor-string-scope|T-068]] extended `Snapshot` and `.inpiano` to carry embedded Scala tunings, per-note edits, and per-string edits. Today, however, a user inside the editor cannot export their current piano setup to a file or import one back: there is no save/export path in the GUI, and hosts without a CLAP preset browser cannot even load factory or user `.inpiano` files.

## What

1. **Export from the GUI (D1, D2, D6):** build a `Snapshot` of the current instrument state (all parameters, loaded model identity, embedded Scala `.scl`/`.kbm` tuning, per-note edits, per-string edits) plus user-supplied metadata (*Name*, optional *Creator* and *Description*), encode it as a versioned `.inpiano` file (`Snapshot::to_preset`), validate size/format limits, confirm before overwriting an existing file, and write atomically off the audio thread.
2. **Import from the GUI (D1, D2, D4, D5):** load factory presets, user presets from the user presets directory, or an arbitrary `.inpiano` file path; read (capped at `MAX_PRESET_BYTES + 1`), parse, and validate Scala tuning completely off the audio thread before touching plugin state; apply through `PianoMainThread::apply_snapshot` (updating parameters, worker recompute, Scala tuning, note/string edits, host parameter rescan, and dirty state) and surface inline error or compatibility warnings (model mismatch, dropped out-of-range note/string records) in the GUI.
3. **Editor UI (D3):** a **Presets** view reachable from the editor header (beside *Details*), responsive across Narrow (`480 × 360`), Standard (`720 × 400`), and Wide (`1100 × 600`) windows, monochrome and Latin-1 like the rest of [[spec-003-piano-editor|Spec 003]].
4. **Audio-thread safety (D4):** all directory scans, file reads/writes, TOML parsing/encoding, and optional file-picker processes run strictly off the audio thread (`no_alloc` passes while exporting and importing during sounding notes).

Out of scope: changing `.inpiano` `format_version` (unless D1 chooses otherwise), exporting/importing UI-only preferences (`theme`, `editor_size`), standalone web-remote preset endpoints (T-027), or deleting/renaming presets on disk beyond overwrite-on-export.

## Decisions (accepted by the maintainer, 2026-12-10; D2 = (b))

| | Question | Options | Proposal |
| --- | --- | --- | --- |
| **D1** | File format and scope of exported settings | (a) **Reuse T-019's `.inpiano` TOML format (`format = "instruments-piano-preset"`, `format_version = 1`) verbatim**: round-trips all 19 instrument parameters (`[params]`), `[model]` (`name`, `version`), embedded Scala `.scl`/`.kbm` (`[tuning]`), per-note edits (`[notes]`), per-string edits (`[strings]`), and `[preset]` metadata (`name`, `creator`, `description`). Editor-only UI preferences (`theme`, `editor_size`) stay in host project state (`EDIT`), outside `.inpiano` (matching T-044); (b) Separate `.inpiano-settings` format (TOML/JSON or binary v4 state) including `theme` and `editor_size`; (c) Bump `.inpiano` to `format_version = 2` to add `theme` and `editor_size` | **(a)**: T-019 explicitly designed `.inpiano` for T-030 to build on. One format means anything exported from the GUI into the user presets directory is immediately discoverable by CLAP hosts (T-019 D4), diffable, and portable across machines (Scala text embedded). UI theme and window size are per-host-window preferences, not instrument settings |
| **D2** | File picking and OS integration | (a) **In-editor Presets panel with Factory + User preset lists (scanning the user presets directory `$XDG_DATA_HOME/Instruments/Piano/Presets` etc., with *Rescan*), metadata fields + path input for arbitrary `.inpiano` paths, PLUS an optional non-blocking *Browse…* button using an out-of-process OS picker** on a joined background thread (Linux: `zenity` or `kdialog` child process — same zero-runtime-thread principle as `gui/system_theme.rs`, avoiding both GTK3 host conflicts and `zbus` threads that survive `dlclose`; macOS: `osascript`; Windows: PowerShell/.NET dialog; gracefully omitted or disabled if unavailable, leaving the path field always usable); (b) **Pure in-editor Presets panel (Factory + User lists + editable file path, no OS dialog subprocess)** — zero OS-picker edge cases, identical on every OS and host, 100% testable headlessly; (c) Add the `rfd` crate for native file dialogs (note: on Linux `rfd` requires either `gtk3` — not in `flake.nix` and unsafe to mix with Qt/GTK hosts — or `xdg-portal` via `zbus`/`ashpd`, which adds ~40 crates and background runtime threads unsafe across plugin unload) | **(b)** (or **(a)** if you want a click-to-browse OS file picker in DAWs right away). Both avoid GTK3/D-Bus in-process hazards and add zero new crate dependencies; (b) is the simplest and mirrors T-049 D6's `TuningsPanel`, while (a) adds convenient arbitrary-folder browsing on desktop Linux/macOS/Windows with clean fallback to the path field |
| **D3** | Where the UI lives in the editor | (a) **A *Presets* pill in the header beside *Details***, opening an overlay view in the central panel (the same pattern as *Details*, keeping the bottom dock visible and leaving *Play* and *Edit* uncluttered across Narrow `480 × 360`, Standard `720 × 400`, and Wide `1100 × 600`; clicking *Play*, *Edit*, or *Presets* again returns to the tab); (b) Compact *Import* and *Export* buttons directly in the header; (c) A section inside *Details* | **(a)**: *Details* already uses this header-pill pattern cleanly; at Narrow `480 px` two extra header buttons would crowd the header, while an overlay view gives comfortable room for preset lists, metadata, path entry, overwrite confirmation, and inline status/warning messages |
| **D4** | Threading and state-application path | (a) **File I/O, parsing, and Scala pre-validation run off the audio thread (GUI thread or helper thread); applying an imported `Snapshot` hops to `PianoMainThread::on_main_thread()`** via a `Mutex<Option<PendingImport>>` on `PianoShared` + `host.request_callback()` (matching `grip_request` in `lib.rs`). `PianoMainThread` calls the single authoritative `apply_snapshot(&snapshot)`, marks host state dirty (`HostState::mark_dirty`), rescans parameter values (`HostParams::rescan(VALUES)`), and writes an `ApplyReport` (warnings/counts) back to a shared slot for the GUI to display; active GUI drag gestures are closed before import; (b) Apply the snapshot directly from the GUI thread without going through `PianoMainThread` | **(a)**: guarantees every state load, CLAP `preset-load`, and GUI import runs the exact same `apply_snapshot` code path on the CLAP main thread, keeping `HostParams::rescan`, `HostState::mark_dirty`, and `HostLog` strictly main-thread-compliant per the CLAP spec and zero-allocation on the audio thread |
| **D5** | Validation, error handling, and compatibility feedback | (a) **Atomic refusal on invalid files, soft inline warnings on compatible partial loads**: files that are unreadable, > 64 KiB, invalid UTF-8/TOML, wrong `format` or unknown `format_version`, oversized/unparsable `[tuning]`, or over note/string record caps are refused before touching any plugin state and show a concise inline error; valid files with a different `[model]` identity or dropped unknown/out-of-range note/string targets (e.g. string edits loaded on `measured-modal`) apply all compatible settings and show a concise inline notice (matching `apply_snapshot` / T-019 D2 / T-047 D6 / T-068 D5); (b) Refuse any file whose `[model]` differs or that contains any incompatible note/string record | **(a)**: matches Spec 003 (*"on load, incompatible targets are reported and compatible edits kept"*) and ensures a user sees compatibility notices in the editor even when the DAW's plugin log is hidden |
| **D6** | Export filename derivation, overwrite protection, and atomic writes | (a) **Default target is `<user-presets-dir>/<slug>.inpiano`** (slug derived from *Name*, ASCII `[a-z0-9-]`, `.inpiano` appended if missing; creates the user presets directory on first save). Users can also edit the path to export anywhere. If the target file already exists, require an explicit inline confirmation (*"File exists. Overwrite?"* — *Overwrite* / *Cancel*) before writing; write atomically via a temporary file in the target directory + `rename` so a failed write never corrupts an existing file; factory presets are read-only; (b) Silently overwrite existing files on Export | **(a)**: protects hand-voiced per-note/per-string setups from accidental overwrite or truncated writes, and auto-creates the user presets directory so CLAP preset discovery can see saved user presets on re-crawl |

## Done when

- The maintainer has approved D1–D6 before implementation starts.
- **Tests (written first from specification, independent model family):**
  - **Export/import file I/O & validation (`crates/piano`):**
    - Full round-trip of all 19 parameters, `[model]`, embedded Scala `.scl` + `.kbm` `[tuning]`, `[notes]` edits, and `[strings]` edits (tested on both `measured-modal` and `salamander-c5-physical` via `testing::use_physical_model(true)`): exported file equals the live state when re-imported, and matches equivalent CLAP state save/load.
    - Rejection with zero state mutation: missing file, directory path, file > 64 KiB, invalid UTF-8, malformed TOML, wrong `format`, newer `format_version`, oversized or invalid Scala `.scl`/`.kbm` in `[tuning]`, excessive note/string record counts.
    - Compatibility reporting: different `[model]` identity keeps parameters + compatible edits and reports the mismatch in `ApplyReport`; out-of-range/unknown note and string records (including `[strings]` loaded onto `measured-modal`) are dropped and reported while valid fields load cleanly.
    - Filename slugification (empty/punctuation/non-ASCII names, `.inpiano` suffix, path-traversal characters stripped in auto-slug), atomic write leaves no leftover temp file and preserves an existing file if writing fails, user presets directory created on demand.
  - **Host integration (`clack-host`):**
    - GUI-triggered import runs through `on_main_thread` → `apply_snapshot`, updates audio output (e.g., imported A4 / Gain / note edit / Scala tuning heard in rendered audio), notifies `HostParams::rescan(VALUES)` and `HostState::mark_dirty()`.
    - Exporting a preset to a file and loading it back through CLAP `preset-load` (`Location::File`) leaves the plugin state identical to GUI import.
    - `no_alloc` passes while settings are exported and imported during active sounding notes.
  - **Editor egui frame tests (`crates/piano/src/gui/tests.rs`):**
    - Header *Presets* pill opens/closes the Presets view cleanly across Narrow (`480 × 360`), Standard (`720 × 400`), and Wide (`1100 × 600`) layouts; switching to *Play*/*Edit* closes it.
    - Factory presets list loads a factory preset; User presets list scans a temp directory, loads a user preset, and refreshes on *Rescan* and after *Export*.
    - Export creates a valid `.inpiano` file; exporting over an existing file prompts for overwrite confirmation (*Cancel* preserves original bytes, *Overwrite* replaces them).
    - Importing an invalid file shows an inline error and leaves parameters/edits/tuning untouched; importing a mismatched-model or partially incompatible preset shows the inline warning notice.
    - All UI strings stay within Latin-1.
- **X11 smoke captures** (`.#gui-test`): captures of the *Presets* view (light and dark at `720 × 400`, wide `1100 × 600`, narrow `480 × 360`, and scale 2) plus existing Play/Edit smoke tests, attached to *Outcome*.
- **Independent cross-family review** of the implementation triaged, every reproduced finding backed by a regression test.
- **All `AGENTS.md` gates green:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, `cargo test -p instruments-piano`, `julia --project=training -e 'using Pkg; Pkg.test()'`, `cargo xtask bundle piano --release`, `clap-validator validate "target/bundled/Instruments Piano.clap"`, and `scripts/gui-smoke-test.sh` in `.#gui-test`.
- **Vault updated:** [[spec-003-piano-editor|Spec 003]], [[piano-notes|Piano notes]], this page moved to [[done|Done]], and [[status|Status]] overwritten.

## Outcome

### 1. Preset file I/O, path safety & `ApplyReport` (`crates/piano/src/presets.rs`, `params.rs`)

- **Shared export snapshot (`export_snapshot`):** collects all 19 parameters, `[model]` identity, embedded Scala `[tuning]`, `[notes]`, and `[strings]` into one `Snapshot` shared by both `PluginStateImpl::save` and GUI export so project state and `.inpiano` files never drift (D1).
- **Validated file I/O (`read_preset_file`, `write_preset_file`, `list_user_presets`):**
  - `read_preset_file` rejects directories/non-regular files, caps reads at `Snapshot::MAX_PRESET_BYTES + 1` (64 KiB), validates UTF-8, TOML, `format`, `format_version`, record caps, and Scala `.scl`/`.kbm` via `tuning::parse` before returning `Ok` (D5).
  - `write_preset_file` encodes before touching disk, refuses directories, symlinks (live or dangling), FIFOs, and sockets via `symlink_metadata`, creates parent directories on demand, and commits atomically via a unique sibling temp file + `sync_all` + `rename`, cleaning up the temp file on any error (D6).
  - `preset_slug` yields safe ASCII `[a-z0-9-]` stems (fallback `"preset"`, strips path separators/`..`, prefixes Windows reserved device names `con`/`prn`/`aux`/`nul`/`com1–9`/`lpt1–9`). `resolve_user_path` expands `~/`, resolves relative paths inside the user presets directory (never the host's cwd), and rejects trailing separators; `normalize_preset_path` appends `.inpiano` only when no extension is present and never turns `dir/` into `dir/.inpiano`.
  - `list_user_presets` returns `UserPresetScan { entries, skipped, error }` so corrupt `.inpiano` files and directory-read errors are reported rather than hidden.
- **`ApplyReport` (`apply_snapshot`):** returns `model_mismatch`, `kept_note_edits`, `kept_string_edits`, `dropped_note_edits`, `dropped_string_edits`, and strictly Latin-1 `warnings()` lines while keeping all existing host log lines intact.

### 2. Main-thread hop & CLAP lifecycle (`crates/piano/src/lib.rs`, `params.rs`, `presets.rs`)

- Added `PendingImport` (`snapshot`, `label`, `origin: Option<PresetOrigin>`) and `ImportFeedback` (`seq`, `label`, `result`) on `PianoShared` (never touched by `PianoAudioProcessor::process`).
- `PianoMainThread::on_main_thread` takes `pending_import` before releasing its mutex guard, runs `apply_snapshot` on the main thread, marks host state dirty (`HostState::mark_dirty`), notifies `HostPresetLoad::loaded` (for both factory keys and file paths), stores `ImportFeedback`, and repaints the editor (D4).
- Both `PluginStateImpl::load` and `PluginPresetLoadImpl::load_from_location` clear any queued `pending_import` and stale `import_feedback` on success so an older GUI click cannot overwrite a newer host load.
- Added thread-local test hooks in `instruments_piano::testing`: `export_last_instance`, `queue_import_last_instance`, `queue_factory_import_last_instance`, `take_last_import_report`, `pending_import_unlocked`, `use_preset_dir`, `open_editor_presets`, and `GUI_SMOKE_VIEW=presets` in `crates/piano/tests/gui_x11.rs`.

### 3. Presets overlay UI (`crates/piano/src/gui/presets.rs`, `gui.rs`)

- Added a monochrome **Presets** pill in the editor header beside *Details* (closing active gestures and editor notes on view switch, clearing pending overwrite prompts on close) with the bottom dock remaining visible (D3).
- Pure in-editor **Presets** panel (D2 = (b)): lazy user-directory scan on first `show` (keeping editor open fast), *Factory presets* (4 read-only built-in presets), *User presets* with *Rescan* and skipped/error notices, *Export to file* (aligned 78 pt label column for *Name*, *Creator*, *Description*, *File*, auto-derived path resetting when cleared, inline named overwrite confirmation cleared whenever target/view changes), *Import from file* (placed under Export in the right column on Standard/Wide so all four sections fit at default `720 × 400` without scrolling, single column on Narrow `480 × 360`), and a pinned feedback banner above the `ScrollArea` (bounded single-line Latin-1 errors and `ApplyReport` warnings, seeded with the current `seq` on open so reopened editors do not replay old banners).

### 4. Spec tests, independent review triage & gates

- **Spec-driven tests (Claude Sonnet, written before implementation):** `crates/piano/tests/settings_io_spec.rs` (23 tests + 5 review regression tests = 28 total; 1 constant tweaked `1000..6000` → `1000..7000` so the over-64 KiB test actually exceeded 65,536 bytes) and 2 new `no_alloc` tests in `crates/piano/tests/no_alloc.rs` (measured + physical).
- **Implementation:** Codex (`gpt-6.2-astra`) implemented `presets.rs`/`params.rs` before hitting its 5-hour quota; GLM-5.3 (`vibe`) completed `lib.rs`, `gui/presets.rs`, `gui.rs`, `gui/tests.rs` (16 new headless egui frame tests), `common/mod.rs`, `gui_x11.rs`, and all review fixes; main session added the final 5 integration regression tests, `loaded_path` origin fix, and 78 pt label alignment / right-column Import layout polish after visually inspecting the X11 captures.
- **Independent review (Claude Opus, read-only plan mode, defects only):** 19 points reported (1 High, 8 Medium, 6 Low, 4 Minor):

| # | Point | Right? | Done |
| --- | --- | --- | --- |
| 1 | High: stale `overwrite` target could overwrite `a.inpiano` after editing Name/File to `b.inpiano` | **right** | cleared `overwrite` on target change/import/rescan/close, named target file in prompt, regression test |
| 2 | Med: `~/` and relative paths wrote into DAW cwd | **right** | added `resolve_user_path` (`~/` expansion, relative → user preset dir, require absolute if no dir), regression tests |
| 3 | Med: `is_file()` missed dangling symlinks/FIFOs before `rename` | **right** | switched both `write_atomic` and GUI check to `symlink_metadata` refusing non-regular files, Unix symlink regression test |
| 4 | Med: feedback banner scrolled off-screen at 480 × 360 | **right** | pinned `notice_line` above `ScrollArea`, 480 × 360 scrolled-notice regression test |
| 5 | Med: user preset button names unfiltered for non-Latin-1 / control chars | **right** | hardened `latin1()` to strip control chars, filtered & bounded button labels with `push_id(&entry.path)`, regression test |
| 6 | Med: `pending_import` mutex held across `apply_snapshot` inside `if let` | **right** | extracted `let pending = ...take();` before `if let`, verified via `pending_unlocked` during `HostParams::rescan` |
| 7 | Med: queued GUI import could overwrite newer `state.load` or `preset-load` | **right** | cleared `pending_import` & `import_feedback` on `state.load` and `preset-load`, regression test |
| 8 | Med: `dir/` normalized to `dir/.inpiano`; `.toml` kept | **partly right** | stopped `normalize_preset_path` from appending `.inpiano` on empty/trailing-separator paths (+ test); keeping explicit user extensions (`.toml`) is intentional per spec |
| 9 | Med: maxed-out physical edits (~230 strings × 6) can exceed 64 KiB TOML | **out of scope** | T-019 fixed the 64 KiB cap and `to_preset` encoding; D1 reuses format v1 verbatim |
| 10 | Low: reopening editor replayed stale feedback banner | **right** | seeded `feedback_seq` from shared slot on `PresetsPanel::scan`, regression test |
| 11 | Low: blank *Name* allowed on export / blank user button | **right** | refused blank *Name* on export, fell back to `file_name` in list, regression test |
| 12 | Low: corrupt user presets / read errors vanished silently | **right** | `list_user_presets` returns `UserPresetScan { entries, skipped, error }` displayed inline, regression test |
| 13 | Low: multi-line TOML parse errors unbounded in inline banner | **right** | single-line `latin1` + 160-char cap in `show_error`, regression test |
| 14 | Low: user directory scanned on host main thread at editor open | **right** | made scan lazy on first `PresetsPanel::show` |
| 15 | Low: GUI loads did not notify `HostPresetLoad::loaded` | **right** | added `PresetOrigin` on `PendingImport` and called `HostPresetLoad::loaded` in `on_main_thread`, regression test |
| 16 | Minor: `export_path_edited` never reset when *File* cleared | **right** | reset flag when *File* becomes blank |
| 17 | Minor: Windows reserved stems (`con`, `aux`, `com1`…) | **right** | prefixed reserved stems with `preset-`, regression test |
| 18 | Minor: right column inherited 24 pt `item_spacing.x` | **right** | reset `item_spacing.x = 8.0` in right column + aligned 78 pt label column |
| 19 | Minor: test gaps (dir isolation, host callback/rescan, symlink) | **right** | isolated all GUI tests with `PresetDir`, added `HostState`/`HostPresetLoad`/symlink/lock-release tests |

- **All `AGENTS.md` gates green (2026-12-10):**
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings)
  - `cargo nextest run`: **569 passed**, 0 failed, 2 skipped
  - `cargo test -p instruments-piano` (single-process CI gate): **174 passed**, 0 failed, 1 ignored
  - `julia --project=training -e 'using Pkg; Pkg.test()'`: **14,368 / 14,368 passed**
  - `cargo xtask bundle piano --release` + `clap-validator validate "target/bundled/Instruments Piano.clap"`: **44 run, 38 passed**, 0 failed, 0 warnings, 6 skipped
  - `nix develop .#gui-test -c scripts/gui-smoke-test.sh`: Play smoke passed (click peak 0.53, tail 0.0015) + **6/6 Presets view captures** (`720 × 400` light/dark/2×, `1100 × 600` light/dark, `480 × 360` narrow).
- **Default sound unchanged** (no DSP or model change; no demo refresh needed).
- **Not checked:** a real DAW (exporting/importing presets inside Reaper/Bitwig, verifying host preset browser sync on `HostPresetLoad::loaded`), macOS, Windows.

Captures from the X11 smoke test (`GUI_SMOKE_VIEW=presets`, two user presets in a temporary directory): 720 × 400 light and dark, 1100 × 600 light and dark, 480 × 360 narrow, and 720 × 400 at scale 2.

![[t-030-presets-light.png]]

![[t-030-presets-dark.png]]

![[t-030-presets-wide-light.png]]

![[t-030-presets-wide-dark.png]]

![[t-030-presets-narrow-light.png]]

![[t-030-presets-light-2x.png]]
