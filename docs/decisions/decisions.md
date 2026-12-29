---
title: "Decisions — all ADRs with their status"
---
# Decisions — all ADRs with their status

One row per ADR; the next free number is **0010**.

| Status | Meaning |
| --- | --- |
| `accepted` | Holds. Re-opened only by a new ADR. |
| `proposed` | Planning material; ask before building code on it. |
| `superseded` | Replaced by a later ADR, named in its status line. |

| ADR | Decision | Status |
| --- | --- | --- |
| [[adr-0001-clap-first-with-clack\|0001]] | CLAP first, implemented directly with clack; VST3 and AU later through clap-wrapper | accepted |
| [[adr-0002-dsp-core-independent-of-the-plugin-framework\|0002]] | The DSP core is a crate independent of the plugin framework | accepted |
| [[adr-0003-julia-trains-rust-infers-via-safetensors\|0003]] | Julia trains, Rust infers; they share only safetensors + manifest + golden vectors | accepted |
| [[adr-0004-nix-flake-for-the-toolchain\|0004]] | A Nix flake provides the toolchain; Julia from the system if recent enough | accepted |
| [[adr-0005-quartz-vault-for-documentation\|0005]] | Documentation is an Obsidian vault in `docs/`, published with Quartz | accepted |
| [[adr-0006-gui-with-egui\|0006]] | The plugin GUI is written with egui, embedded through baseview | accepted |
| [[adr-0007-licences-of-data-and-fitted-parameters\|0007]] | Recordings are never redistributed; fitted parameters carry the licence of the data they come from | accepted |
| [[adr-0008-standalone-instrument-with-web-remote\|0008]] | A standalone instrument for PC and Raspberry Pi, controlled from a phone through a web UI; no mobile app | accepted |
| [[adr-0009-one-plugin-and-one-app-for-all-instruments\|0009]] | One plugin and one standalone app for all instruments; shared Rust crates and Julia modules, each crate usable on its own | accepted |
| [[adr-0010-interchangeable-model-kinds\|0010]] | Each instrument plays through interchangeable model kinds behind one engine interface; the physical model has a live and a reference tier and may teach cheaper kinds | accepted |
| [[adr-0011-keyboards-as-key-codes-controls-as-parameters\|0011]] | Further keyboards are key codes, every other control is a parameter | proposed |
