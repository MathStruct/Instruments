# AGENTS.md — start here

**Instruments**: audio plugins in Rust (CLAP written directly with clack; VST3/AU later via clap-wrapper; GUI with egui via egui-baseview), with models trained in Julia and run in Rust. Julia and Rust share only a model file (safetensors + manifest) and golden test vectors.

`docs/` is the **vault**, the design memory of the project (Obsidian, published with Quartz). Maintain it when you change something, but do **not** read it all.

1. **Start:** read `docs/status.md` and exactly the pages it names, plus the task's page in `docs/backlog/<category>/` (piano tasks also `docs/backlog/piano/piano-notes.md`). Where code contradicts a page, the code wins; then fix the page.
2. **Work** on that one task, following the flow in `docs/backlog/backlog.md` (tests first, gates green, then vault). If the task has no page yet, write it first.
3. **End:** set the task's status on its page and its category page (a done task moves from there and from `docs/backlog/backlog.md` to `docs/backlog/done.md`), update the pages the task touched, **overwrite** the handover in `docs/status.md` (last done, next task with *Read for that*, hints), then commit and push.

Rules:

- Do not start writing code unprompted; the maintainer decides when implementation begins.
- `proposed` ADRs (`docs/decisions/decisions.md`) are planning material: ask before building on them.
- The toolchain comes from `nix develop`; do not install tools globally. Rust version: `rust-toolchain.toml`. **In a cloud session** (GitHub's API blocked, `git clone` works) use `scripts/nix-develop-git.sh` instead of `nix develop` (same arguments, e.g. `scripts/nix-develop-git.sh -c cargo test`).
- Gates before every commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`; Julia: `julia --project=training -e 'using Pkg; Pkg.test()'`. When plugin code changed also `cargo xtask bundle --release` + `clap-validator validate target/bundled/Instruments.clap`, and when GUI code changed `scripts/gui-smoke-test.sh` in the `.#gui-test` shell. Run them quietly (`-q`, read only the tail or the errors).
- Git: commit to `main` and push when the gates are green (single maintainer; GitHub Actions runs the Rust and Julia gates on every push, `.github/workflows/ci.yml`, but the plugin and GUI gates stay local); one commit per task or per coherent step, message saying what and why.
- No plugin-framework API from memory: check the real crate docs or source (`~/.cargo/registry/src/`).
- The audio thread never allocates, locks, or does I/O (`docs/architecture/plugin-formats.md`).
- Conventions for pages, ADRs and tasks: `docs/templates/conventions.md`.
