---
title: "Backlog — the open tasks, and the flow per task"
---
# Backlog — the open tasks, and the flow per task

The tasks still to do, by category. Read only your category's page (linked in each heading) for the full row; finished tasks are in [[done|Done]]. The next free number is **T-145**; the instruments built in parallel have numbers of their own (E, H, C, O), the next free one is on their category pages.

**Session rule:** one task per session, the one [[status|Status]] names. If the task has no page yet, the first step is to write it (template: [[t-nnn|task template]]) in its category folder and stop for the maintainer's review if anything in it is a real decision.

**Flow per task:** **tests first** → implement until the gates are green (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`; Julia: `julia --project=training -e 'using Pkg; Pkg.test()'`) → **update vault and backlog**; if the task changed the sound (model, engine, plugin DSP), refresh the demo renders ([[t-040-demo-renders|T-040]]): `cargo xtask render-demos`, a line in `demos/CHANGES.md`, and after the commit `scripts/publish-demos.sh` → [[status|Status]].

**When a task is done:** remove it from this page and from its category page, and add it to [[done|Done]].

## [[backlog-core-engine|Core engine (shared by all instruments)]]

- [[t-120-standalone-midi-timing|T-120]] Standalone MIDI at its time within the block (proposed)
- [[t-121-reverb-crate|T-121]] A reverb crate of its own: true stereo, adjustable, after the instrument (proposed)
- [[t-122-engine-structure-before-new-kinds|T-122]] Engine structure before the next model kind or instrument (in progress)
- [[t-123-events-for-the-next-instruments|T-123]] Performance events the next instruments need (proposed)
- [[t-124-standalone-recorder-and-player|T-124]] Record and play back in the standalone app (proposed)
- [[t-125-sound-and-speed-regression-check|T-125]] A regression check for sound and speed (proposed)
- [[t-133-assemble-the-instruments|T-133]] Assemble the instruments built on separate branches into one plugin and app (in progress)
- [[t-142-standalone-crackle-under-load|T-142]] Standalone crackles under many keys: RealtimeKit priority, two threads by default (implemented, review and listening pending)
- [[t-143-midi-assignment-in-the-standalone|T-143]] MIDI assignment in the standalone, and pedals that can be inverted (A: inverting implemented, review pending; B, C proposed)

## [[backlog-piano|Piano]]

- [[t-085-models-from-maps-and-maestro|T-085]] Piano models from MAPS and MAESTRO, unrecorded keys filled in by the physical fit (proposed)
- [[t-086-keys-outside-the-instruments-range|T-086]] Option to play keys outside the 88, extrapolated by the physical model (proposed)
- [[t-097-spectral-modelling-piano|T-097]] Plan: a spectral-modelling piano kind (SMS), trained on physical-model renders (proposed)
- [[t-098-digital-waveguide-piano|T-098]] Plan: digital waveguide (DWG) and commuted-synthesis piano kind (proposed)
- [[t-099-fdtd-fem-offline-teacher-piano|T-099]] Plan: offline FDTD/FEM PDE piano as the gold-standard physical teacher (proposed)
- [[t-100-functional-transformation-method-piano|T-100]] Plan: Functional Transformation Method (FTM) for inhomogeneous piano strings (proposed)
- [[t-101-wdf-and-port-hamiltonian-piano|T-101]] Plan: Wave Digital Filter (WDF) and Port-Hamiltonian (PHS) passive physical blocks (proposed)
- [[t-102-wavetable-and-source-filter-piano|T-102]] Plan: ultra-performant wavetable, spectral-morphing, and source–filter piano kinds (proposed)
- [[t-103-ddsp-learnable-oscillator-piano|T-103]] Plan: DDSP / learnable-function oscillator piano kind (proposed)
- [[t-104-ssm-piano|T-104]] Plan: State-Space Model (SSM) piano kind — linear & deep nonlinear SSMs (proposed)
- [[t-105-neural-audio-piano|T-105]] Plan: black-box neural audio piano — causal GRU / FiLM-TCN / WaveNet (proposed)
- [[t-106-neural-latent-codec-piano|T-106]] Plan: real-time neural latent / codec piano — RAVE-style multiband autoencoder (proposed)
- [[t-115-literature-pianos-listening-and-scores|T-115]] Literature pianos (T-096): listening acceptance per design and the hybrid's T-022/T-066 scores (clips and scores in place after T-116; awaiting maintainer listening verdict)
- [[t-126-bridge-and-radiation-per-key|T-126]] The bridge and the radiation of each key: a place on the soundboard (proposed)
- [[t-127-damper-motion-and-release-velocity|T-127]] Dampers that move: release speed, position and felt (measured in part)
- [[t-128-lid-and-microphone-position|T-128]] Lid and microphone position (Spec 001's missing controls) (proposed)
- [[t-129-exact-block-wise-bridge|T-129]] Solve the bridge per block instead of per sample (proposed)
- [[t-130-strike-to-strike-variation|T-130]] No two strikes alike (built, review pending)
- [[t-131-duplex-scale-and-pitch-glide|T-131]] Duplex scale and pitch glide: measure, then decide (measured, review pending)
- [[t-144-dull-literature-pianos|T-144]] The literature pianos sound dull: string-to-bridge coupling flat over the partials (proposed)
- *Electric grand (Yamaha CP-70/80), a variant of the piano*
  - [[t-134-electric-grand-sources-and-decisions|T-134]] The electric grand (Yamaha CP-70/80): sources, an explanatory page and the decisions (proposed)
  - [[t-135-electric-grand-data-and-measurements|T-135]] Electric grand: a free CP80 set, its limits and licence (in progress)
  - [[t-136-electric-grand-reference-model|T-136]] Electric grand: reference model in Julia (proposed)
  - [[t-137-pickup-output-in-the-piano-engine|T-137]] A pickup output in the physical piano engine and its model file (proposed)
  - [[t-138-electric-grand-preamp-and-tremolo|T-138]] Electric grand: preamp, tone controls, tremolo and stereo output (proposed)
  - [[t-139-electric-grand-in-the-plugin|T-139]] The electric grand in the plugin: model choice, controls and editor (proposed)
  - [[t-140-fit-the-electric-grand|T-140]] Fit the electric grand to recordings (proposed)
  - [[t-141-ship-the-electric-grand|T-141]] Electric grand: validate, listen and ship (proposed)

## [[backlog-electric-piano|Electric piano]]

- **T-031** Electric piano: Rhodes, Wurlitzer and Clavinet, as E-001 to E-028 (series done for the first two: [[electric-piano-00-overview|Electric piano 00]]–14, T-073) — after all piano tasks
- *Groundwork*
  - [[e-005-values-from-published-sources|E-005]] Missing values from published sources, instead of own measurements (proposed)
- *Spikes and tools*
  - [[e-008-model-file-formats|E-008]] Model files for bars with pickups and for the Clavinet (proposed)
- *Reference models*
  - [[e-009-bar-pickup-reference-model|E-009]] Julia reference model of the Rhodes and the Wurlitzer, with models from published values (proposed)
  - [[e-010-clavinet-reference-model|E-010]] Julia reference model of the Clavinet, with a model from published values (proposed)
- *Engine and product*
  - [[e-011-bar-pickup-engine|E-011]] Rust engine stage 1: a playable Tine Piano and Reed Piano through a DI (proposed)
  - [[e-012-clavinet-engine|E-012]] Rust engine stage 1: a playable Electric Clavichord (proposed)
  - [[e-013-choose-the-instrument|E-013]] Choose the instrument in the plugin, the standalone app and the web remote (proposed)
  - [[e-014-parameters-editor-and-presets|E-014]] Parameters, editor and presets for the electric pianos (proposed)
- *Fitting*
  - [[e-015-note-analysis-bars-and-pickups|E-015]] Note analysis that tells bar modes from pickup harmonics (proposed)
  - [[e-016-fit-the-rhodes|E-016]] Fit the Rhodes (proposed)
  - [[e-017-fit-the-wurlitzer|E-017]] Fit the Wurlitzer (proposed)
  - [[e-018-fit-the-clavinet|E-018]] Fit the Clavinet (proposed)
- *Amplifiers and effects*
  - [[e-019-circuit-stages-and-wurlitzer-amplifier|E-019]] Shared circuit stages, and the Wurlitzer's preamp, tremolo, amplifier and speakers (proposed)
  - [[e-020-rhodes-suitcase-chain|E-020]] The Rhodes Suitcase: preamp, stereo vibrato, amplifier and cabinet (proposed)
  - [[e-021-external-valve-amplifier|E-021]] An external valve amplifier for the Rhodes and the Clavinet: decide, then build (proposed)
  - [[e-022-clavinet-preamp|E-022]] The Clavinet's preamp and tone switches (proposed)
- *Details*
  - [[e-023-releases-and-mechanical-noises|E-023]] Releases and mechanical noises (proposed)
  - [[e-024-voicing-setup-and-age|E-024]] Voicing, setup and age as controls (proposed)
  - [[e-025-coupled-hammer|E-025]] A coupled hammer for repeated notes (proposed)
  - [[e-026-quality-levels-and-cost|E-026]] Quality levels and measured cost (proposed)
- *Validate and ship*
  - [[e-027-evaluation-and-listening|E-027]] Evaluation against recordings, and listening tests (proposed)
  - [[e-028-ship-the-electric-pianos|E-028]] Ship: default models, demos, documentation, release (proposed)

## [[backlog-hammond-organ|Hammond organ]]

- Tasks **H-001** to **H-009** (they replace T-032), started before the piano is finished at the maintainer's request (2026-12-23): engine stage 1 built, review pending. See [[backlog-hammond-organ|the category page]].

## [[backlog-combo-organ|Combo organ]]

- Tasks **C-001** to **C-004**, started at the maintainer's request (2026-12-23): two transistor organs from their circuit diagrams, with spring reverberation and a guitar amplifier, built, review pending. See [[backlog-combo-organ|the category page]].

## [[backlog-organ-pipes|Organ pipes (pipe organ)]]

- [[o-002-flue-pipes|O-002]] Flue pipes that sound by themselves (built, independent review pending)
- [[o-003-reed-pipes|O-003]] Reed pipes with a beating tongue (built, independent review pending)
- [[o-004-organ-engine|O-004]] The organ engine: wind, swell box, room (built, independent review pending)
- [[o-005-keyboards-by-midi-channel|O-005]] Three keyboards on three MIDI channels (built, independent review pending)
- [[o-006-organ-in-plugin-and-standalone|O-006]] The organ in the plugin and the standalone app (built, independent review pending)
- [[o-007-compare-with-real-pipes|O-007]] Compare the pipes with recordings of real ones (in progress: published figures compared; recordings and listening open)
- [[o-008-organ-in-the-window-and-web-remote|O-008]] The organ in the standalone's window and the web remote (built, independent review pending)
- [[o-009-chinese-texts|O-009]] Chinese texts for the organ (built, needs a reader of Chinese who knows organs)
- [[o-010-timing-on-the-raspberry-pi-3|O-010]] Timing on the Raspberry Pi 3 (open)
- [[o-011-microtuning|O-011]] Scala and MTS-ESP tuning for the organ (built, independent review pending)
- [[o-012-even-out-the-room|O-012]] Spread the room's work over the buffers (waits for a measurement on the Pi 3)

## [[backlog-synthesizer|Synthesizer]]

- **T-034** Synthesizer variant of each instrument (Spec 002) — after T-031, T-032 and the organ (O-001 to O-011)

## Left over from done tasks

- Maintainer: listen to the pipe organ and note what sounds wrong per stop ([[o-007-compare-with-real-pipes|O-007]]): `cargo run --release -p instruments-pipe-organ --example listen -- organ.wav` renders a tour of the registrations. Then play it in a DAW with a MIDI keyboard on channels 1 to 3 ([[o-006-organ-in-plugin-and-standalone|O-006]]).

- Maintainer: perform the first AUR upload of `mathstruct-instruments-bin`, and start the app from an installed package on a real desktop (the package checks in `release.yml` pass) ([[t-113-distribution-packages|T-113]]).
- Maintainer: inspect the physical units, read-only *Physical values* groups, and absolute physical Note controls (*Hammer mass*, *Felt stiffness*, *Felt exponent*, *Strike position*, *Hammer width*) across a physical, measured, T-096, and v11 pulse model in the editor and standalone window ([[t-095-physical-units-in-editor-and-model|T-095]]).
- Maintainer: start the standalone on the desktop (`nix develop -c cargo run --release -p instruments-standalone`): the window opens, *Setup* switches audio system and device by ear, closing the window ends the app; try *Setup* from a paired phone; install the Linux archive's `.desktop` entry ([[t-112-standalone-as-a-desktop-app|T-112]], *Left to check*).

- Maintainer: record the same live MIDI performance through the plugin again and confirm the scratching with many keys is gone ([[t-111-output-headroom-and-safety-limiter|T-111]]). New instances start at *Gain* −6 dB; a project saved earlier keeps its 0 dB, and the limiter protects it too.
- Maintainer: in a DAW, switch *Room engine* (Edit tab, *Quality*) while the reverb is ringing, and compare both engines by ear; on the Pi 3, try `--room ssm` live ([[t-079-ssm-reverb|T-079]] §10).
- Maintainer: test the interactive **Models** overlay, header **A | B** toggle, capability-disabled hover tooltips, and live **Details** telemetry across plugin, `instruments-standalone --models-dir models/piano`, and the web remote ([[t-107-model-selector-and-comparison-toolbox|T-107]]).
- Maintainer: load `Instruments.vst3` in a VST3 DAW (Ableton Live, Reaper, Cubase or Bitwig) and verify audio, MIDI/pedals, parameter automation, state save/reload, presets overlay, and editor resize/DPI ([[t-110-vst3-wrapper|T-110]]).

- Maintainer: with a real controller in a DAW, learn, invert and forget a parameter, with a toggle and a pick-up mapping, and confirm the map survives restarting the plugin and drives the standalone player ([[t-082-midi-mapping-per-control|T-082]]).
- Maintainer: read the German editor (`INSTRUMENTS_LANGUAGE=de`, or Details → Language) for wording ([[t-081-localisation|T-081]], D5; [[t-089-translate-the-remaining-editor-text|T-089]] added values, headings, pedals and messages); before release, a native speaker reads the Chinese.
- Maintainer: hover and Tab through the editor in a DAW ([[t-080-short-labels-and-hover-descriptions|T-080]]): every control shows its short label, and its description on hover and after Tab; read the labels for wording.
- Maintainer: play the editor's keyboard in a DAW ([[t-046-keys-from-the-editor|T-046]]): click and glide in Play, Audition and selection in Edit, zoom, the note picker; a host note and a mouse note on one key.
- Maintainer: edit a note in the inspector in a DAW ([[t-047-editor-inspector|T-047]]): hear *Tune*, *Level*, *Brightness*, *Sustain*, *Release*, *Hammer contact* on one note; the project's dirty mark; save and reopen; a preset with `[notes]`.
- Maintainer: listen to T-066's MAESTRO excerpts in `data/t066/excerpts/*_pair.wav` ([[t-066-performance-error-measure|T-066]]): `onset`, `after_release`, `pedal_down`, `notes_8plus`, `soft_pedal` (recording → 0.6 s silence → render), and confirm whether T-065's refreshed demos click.
- Maintainer: listen to T-056's clips in `data/t056/*.wav` ([[t-056-sympathetic-resonance|T-056]]): single C4 up vs down, C-major chord up/half/down, silent-key C4 over staccato C3, sostenuto under staccato, and judge default *Sympathetic resonance* (100 %, $\eta_0 = 0.25$) vs stronger (up to 200 %) in the plugin and refreshed demos.
- Maintainer: listen to T-057's clips in `data/t057/*.wav` ([[t-057-mechanical-noises|T-057]]): `pedal_down_then_up.wav`, `releases_off_then_on.wav`, `repeated_c4.wav`, and judge default *Key release noise* (id 18, 100 %) and *Pedal noise* (id 19, 100 %) in the plugin and refreshed demos.
- Maintainer: listen to T-058's physical-strings clips in `data/t058/*.wav` ([[t-058-physical-strings|T-058]]): single notes `*_rec_v6_physical.wav` (`A0`, `C2`, `C3`, `C4`, `C6` × `v2/v8/v16`), `C4/C6_sweep_*.wav`, `C4/A4_una_corda_off_on.wav`, and `pedalled_phrase.wav`.
- Maintainer: listen to T-067's A/B demo pairs in `data/t067/bench_measured/wav/` vs `data/t067/bench_physical/wav/` ([[t-067-rust-physical-engine|T-067]]): all 8 repertoire/composed pieces rendered in Rust with `salamander-c5` (`measured-modal`) vs `salamander-c5-physical` (`physical`, coupled nonlinear hammer, modal soundboard, real una corda, D5 knock, T-057 noises).
- Maintainer: listen to T-060's bass phantom-partial clips in `data/t060/*.wav` ([[t-060-phantom-partials|T-060]]): `A0`/`C1`/`F#1`/`C2`/`F#2` at `v4`/`v12`/`v16` (recording → linear physical → physical + phantom), `A0`/`C2` velocity sweeps, and `bass_chord_lin_then_phantom.wav`.
- Maintainer: take the T-022 baseline blinded listening test (`python3 scripts/listening-test.py data/t022/baseline-2026-12-10`, 16 ABX + 12 MUSHRA items; [[t-022-evaluation-protocol|T-022]], [[t022-baseline|T-022 baseline]]), then import the saved JSON with `julia --project=training training/scripts/t022_eval.jl report data/t022/baseline-2026-12-10 <results.json> --out docs/evaluation/t022-baseline-listening.md`.
- Maintainer: take the T-061 3-way blinded listening test (`python3 scripts/listening-test.py data/t022/t061-2026-12-10`, 16 ABX vs `physical-t061` + 12 MUSHRA items comparing `measured-modal`, `physical-t058`, and `physical-t061`; [[t-061-fit-and-validate|T-061]], [[t061-validation|T-061 validation]]), import results with `julia --project=training training/scripts/t022_eval.jl report data/t022/t061-2026-12-10 <results.json> --out docs/evaluation/t061-listening.md`, and decide whether to switch the shipped CLAP plugin default from `measured-modal` to `physical`.
- Maintainer: test the editor's **Presets** overlay in a DAW ([[t-030-settings-export-import|T-030]]): export a setup with note edits and Scala tuning, confirm overwrite protection, import back, and verify the host's preset browser and dirty indicator update cleanly.
- Maintainer: play `instruments-standalone` with a real MIDI keyboard ([[t-026-standalone-app|T-026]], *Using it*): pedals, unplugging and replugging the keyboard, and whether 128 frames feels immediate.
- Maintainer: test **Quality** levels and offline Ultra bounce in a DAW ([[t-029-quality-levels-and-cost-settings|T-029]]): switch Ultra/High/Medium/Low/Custom while holding the sustain pedal, verify Custom activates the individual cost controls in the Edit tab's *Quality* group, and bounce a project set to Low to confirm the offline render upgrades transparently to Ultra.
- Maintainer: take the T-070 (`data/t022/t070-2026-12-13/`) and T-092 (`python3 scripts/listening-test.py data/t022/t092-2026-12-13`, 16 ABX + 12 MUSHRA comparing `fitted`, `attack-t063`, `uncoupled`) blinded listening tests ([[t-070-model-variants-and-selector|T-070]], [[t-092-uncoupled-strings|T-092]], [[t070-variants|T-070 variants]]).
- Maintainer: take the T-094 blinded listening test (`python3 scripts/listening-test.py data/t022/t094-2026-12-14`, 16 ABX vs `student` + 12 MUSHRA comparing `shipped`, `baseline24`, `student`, `teacher_only`; [[t-094-measured-modal-student-from-reference-renders|T-094]], [[t094-student|T-094 student]]), import results with `julia --project=training training/scripts/t022_eval.jl report data/t022/t094-2026-12-14 <results.json> --out docs/evaluation/t094-listening.md`, and decide whether to ship `salamander-c5-student/2026-12-14` or iterate on the physical teacher first.
- Maintainer: test the **egui web remote** ([[t-027-egui-web-remote|T-027]]) from a phone against `instruments-standalone` (built with `scripts/build-web-remote.sh` and `INSTRUMENTS_WEB_DIR=target/web-remote` or `--web-dir target/web-remote`): confirm unpaired read-only lock, enter the printed 6-digit pairing code, change a parameter and hear it, send a mapped MIDI CC and see it update on the phone, play keys from the phone's collapsible `Keys` dock, and switch to Chinese to verify lazy font download.
