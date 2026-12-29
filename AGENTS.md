# AGENTS.md — start here

**Instruments**: audio plugins in Rust (CLAP written directly with clack; VST3 validated in CI; GUI with egui via egui-baseview), with models trained in Julia and run in Rust. Julia and Rust share only a model file (safetensors + manifest) and golden test vectors.

`docs/` is the **vault**, the design memory of the project (Obsidian, published with Quartz). Maintain it when you change something, but do **not** read it all.

1. **Start:** read `docs/status.md` and exactly the pages it names, plus the task's page in `docs/backlog/<category>/` (piano tasks also `docs/backlog/piano/piano-notes.md`). Code shows current behaviour. Compare discrepancies with accepted requirements, ADRs and validated physical models before correcting either source.
2. **Work** on that one task, following the flow in `docs/backlog/backlog.md` (tests first, gates green, then vault). If the task has no page yet, write it first.
3. **End:** set the task's status on its page and its category page (a done task moves from there and from `docs/backlog/backlog.md` to `docs/backlog/done.md`), update the pages the task touched, **overwrite** the handover in `docs/status.md` (last done, next task with *Read for that*, hints), then follow the review and publication rules below.

Rules:

- Do not start writing code unprompted; the maintainer decides when implementation begins.
- `proposed` ADRs (`docs/decisions/decisions.md`) are planning material: ask before building on them.
- The toolchain comes from `nix develop`; do not install tools globally. Rust version: `rust-toolchain.toml`. **In a cloud session** (GitHub's API blocked, `git clone` works) use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments, e.g. `scripts/nix-develop-git.sh -c cargo test`).
- Gates before every commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`; Julia: `julia --project=training -e 'using Pkg; Pkg.test()'`. When plugin code changed also `cargo xtask bundle --release` + `clap-validator validate target/bundled/Instruments.clap`, also validate VST3 with `vst3-validator target/bundled/Instruments.vst3` in the `.#gui-test` shell, and when GUI code changed `scripts/gui-smoke-test.sh` in the `.#gui-test` shell. Run them quietly (`-q`, read only the tail or the errors).
- Git: only the orchestrator commits to `main` and pushes after required independent review, triage, green final gates and vault updates (single maintainer; GitHub Actions runs all gates on every push, `.github/workflows/ci.yml`); one commit per task or per coherent step, message saying what and why.
- No plugin-framework API from memory: check the real crate docs or source (`~/.cargo/registry/src/`).
- The audio thread never allocates, locks, or does I/O (`docs/architecture/plugin-formats.md`).
- Conventions for pages, ADRs and tasks: `docs/templates/conventions.md`.
- **Clean your target dir.** At the end of a session that compiled, run `du -sh target` in your own worktree (or on your own `CARGO_TARGET_DIR`). If it is over 30 GB, run `cargo clean` for it and say so in your report. Never clean another worktree's, and not while a build is running.

## Review and evidence

Helpers work in isolated sibling worktrees and return changes without committing or pushing. Review the integrated diff with another family. For numerical or real-time changes use two independent reviewing families distinct from the authors. Record findings, regression tests and remaining gaps. Leave unreviewed changes pending.

For DSP changes state units, sample rates and stability assumptions. Separate measurements, fitted parameters and estimates. Validate against independent observations and Julia/Rust golden vectors where applicable. Never choose a physical parameter solely to meet a test bound. For timing claims measure on target hardware and report buffer size, sample rate, workload and missed deadlines. Mark unavailable hardware explicitly.

Listening: a file that exists only on the session's computer does not reach the maintainer. Send short, compressed audio in the chat, or publish it where a browser can play it (demo renders: branch `listening`). Ask for a verdict only when something may sound wrong. Two plausible versions, such as one from published values or measurements and one fitted to a recording, can both stay: make a preset of each, named for how it sounds, and record where each comes from. Where only one can stay, decide by sources and measurements and record the choice. No task waits for a listening verdict alone.

<!-- graphicle:start (added by graphicle setup; graphicle disconnect removes it) -->
## Graphicle
Use the `graphicle` MCP server for where or how something works, for questions across files or history, and before changing unfamiliar code: `recall_project` or `query_graph` with the question, then `get_node` and `get_neighbors` for one symbol; answers cite file and lines. For an exact identifier you already know, grep is enough.
Without the server, run `graphicle context "<question>"` in a terminal.
<!-- graphicle:end -->
