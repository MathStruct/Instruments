---
title: "Instruments"
description: Software instruments as Rust audio plugins, with learned models (state-space models) trained in Julia — specification, architecture, decisions and open problems.
---
# Instruments

**Instruments** builds playable software instruments as **audio plugins in Rust** (CLAP, written directly with clack; VST3 through clap-wrapper, AU later). Some instruments contain a **learned model** — a state-space model (SSM) or similar — that is **trained in Julia** on recorded samples and **run in Rust** inside the real-time audio thread. Julia and Rust share nothing at runtime but a **model file** (weights + manifest) and a set of **golden test vectors**. This vault is the project's design memory: one page per topic.

> [!info] Status
> First project: a **piano made purely by physical modelling** ([[spec-001-physical-piano|Spec 001]]), explained step by step in the **[[piano-00-overview|piano series]]**; the **[[electric-piano-00-overview|electric piano series]]**, the **[[pipe-organ-00-overview|pipe organ series]]** and the **[[hammond-organ-00-overview|Hammond organ series]]** are written ahead. Then an electric piano, a Hammond organ and a pipe organ the same way; last, a synthesizer (oscillators, modulators, SSMs) as a second variant of each instrument, with a UI for editing its blocks ([[roadmap|Roadmap]]). No code yet; next steps: **[[status|Status]]**.

## Start here

1. [[status|Status]] — the handover: what was last done, what comes next
2. [[roadmap|Roadmap]] — the two projects and their milestones
3. [[piano-00-overview|Piano series]] — how a piano makes sound and how we model it, from the ideal string to the full instrument
4. [[overview|Overview]] — the system and the repository layout in one page
5. [[plugin-formats|Plugin formats]] — CLAP, VST3, AU, LV2, the Rust frameworks, and why not C
6. [[model-pipeline|Model pipeline]] — training in Julia, inference in Rust, and how the two agree
7. [[toolchain|Toolchain]] — the Nix flake, Julia from the system or from Nix
8. [[decisions|Decisions]] — all ADRs with their status

## Areas

| Area | Pages |
| --- | --- |
| Architecture | [[overview\|Overview]] · [[plugin-formats\|Plugin formats]] · [[model-pipeline\|Model pipeline]] · [[piano-model-file\|Piano model file]] · [[electric-piano-model-file\|Electric piano model file]] · [[testing-and-evaluation\|Testing and evaluation]] · [[releases\|Releases]] · [[standalone-and-remote-control\|Standalone and remote]] · [[toolchain\|Toolchain]] |
| Decisions | [[decisions\|Decisions]] — all ADRs with their status |
| Piano (physical model) | [[piano-00-overview\|00 Overview]] · [[piano-01-the-ideal-string\|01 Ideal string]] · [[piano-02-digital-waveguide\|02 Waveguide]] · [[piano-03-losses\|03 Losses]] · [[piano-04-stiffness-and-inharmonicity\|04 Stiffness]] · [[piano-05-the-hammer\|05 Hammer]] · [[piano-06-bridge-and-soundboard\|06 Soundboard]] · [[piano-07-unisons-and-coupled-strings\|07 Unisons]] · [[piano-08-nonlinear-string\|08 Nonlinear string]] · [[piano-09-dampers-pedals-sympathetic\|09 Dampers & pedals]] · [[piano-10-mechanical-noises\|10 Noises]] · [[piano-11-radiation-and-room\|11 Room]] · [[piano-12-fitting-to-recordings\|12 Fitting]] · [[piano-13-real-time-implementation\|13 Real time]] · [[piano-14-computational-cost\|14 Cost & quality levels]] |
| Electric piano (planned) | [[electric-piano-00-overview\|00 Overview]] · [[electric-piano-01-the-clamped-bar\|01 Clamped bar]] · [[electric-piano-02-the-rhodes-tine-and-tonebar\|02 Tine & tonebar]] · [[electric-piano-03-the-hammer-and-the-strike\|03 Hammer]] · [[electric-piano-04-the-rhodes-pickup\|04 Rhodes pickup]] · [[electric-piano-05-the-wurlitzer-reed\|05 Wurlitzer reed]] · [[electric-piano-06-the-wurlitzer-pickup\|06 Wurlitzer pickup]] · [[electric-piano-07-dampers-pedal-and-noises\|07 Dampers & noises]] · [[electric-piano-08-preamp-amplifier-and-speaker\|08 Amplifier]] · [[electric-piano-09-tremolo-and-stereo-vibrato\|09 Tremolo]] · [[electric-piano-10-di-microphones-and-the-acoustic-sound\|10 DI & mics]] · [[electric-piano-11-models-relatives-and-ageing\|11 Models & ageing]] · [[electric-piano-12-fitting-to-recordings\|12 Fitting]] · [[electric-piano-13-real-time-implementation\|13 Real time]] · [[electric-piano-14-computational-cost\|14 Cost & quality levels]] · [[electric-piano-15-parameters-and-sources\|15 Parameters & sources]] · [[electric-piano-16-the-clavinet-string-tangent-and-anvil\|16 Clavinet string]] · [[electric-piano-17-the-clavinet-release-and-yarn\|17 Clavinet release]] · [[electric-piano-18-the-clavinet-pickups-and-preamp\|18 Clavinet pickups]] · [[electric-piano-19-the-clavinet-fitting-real-time-and-cost\|19 Clavinet fitting & cost]] · [[electric-piano-20-circuits-and-component-values\|20 Circuits]] · [[electric-piano-21-what-the-sources-contain\|21 Sources in short]] |
| Pipe organ (physical model, first version) | [[pipe-organ-00-overview\|00 Overview]] · [[pipe-organ-01-the-air-column\|01 Air column]] · [[pipe-organ-02-the-pipe-as-a-waveguide\|02 Waveguide]] · [[pipe-organ-03-losses-and-radiation\|03 Losses]] · [[pipe-organ-04-the-flue-jet-and-labium\|04 Flue]] · [[pipe-organ-05-speech-attack-noise-voicing\|05 Speech]] · [[pipe-organ-06-the-reed-pipe\|06 Reed]] · [[pipe-organ-07-ranks-stops-and-scaling\|07 Ranks]] · [[pipe-organ-08-the-wind-system\|08 Wind]] · [[pipe-organ-09-coupled-pipes\|09 Coupling]] · [[pipe-organ-10-action-swell-and-noises\|10 Action & swell]] · [[pipe-organ-11-placement-radiation-and-room\|11 Room]] · [[pipe-organ-12-fitting-to-recordings\|12 Fitting]] · [[pipe-organ-13-real-time-implementation\|13 Real time]] · [[pipe-organ-14-computational-cost\|14 Cost & quality levels]] |
| Hammond organ (planned) | [[hammond-organ-00-overview\|00 Overview]] · [[hammond-organ-01-the-tonewheel-generator\|01 Generator]] · [[hammond-organ-02-the-tonewheel-and-its-pickup\|02 Tonewheel]] · [[hammond-organ-03-leakage-crosstalk-and-noise\|03 Leakage]] · [[hammond-organ-04-drawbars-busbars-and-the-mix\|04 Drawbars]] · [[hammond-organ-05-key-contacts-and-key-click\|05 Key click]] · [[hammond-organ-06-percussion\|06 Percussion]] · [[hammond-organ-07-vibrato-and-chorus-scanner\|07 Vibrato]] · [[hammond-organ-08-preamp-expression-and-overdrive\|08 Preamp]] · [[hammond-organ-09-the-leslie-rotors\|09 Leslie rotors]] · [[hammond-organ-10-the-leslie-cabinet-and-microphones\|10 Leslie cabinet]] · [[hammond-organ-11-manuals-pedals-models-and-ageing\|11 Instrument & ageing]] · [[hammond-organ-12-fitting-to-recordings\|12 Fitting]] · [[hammond-organ-13-real-time-implementation\|13 Real time]] · [[hammond-organ-14-computational-cost\|14 Cost & quality levels]] |
| Specification | [[spec-001-physical-piano\|Spec 001 — physical piano]] · [[spec-003-piano-editor\|Spec 003 — piano editor]] · [[spec-005-pipe-organ\|Spec 005 — pipe organ]] · [[spec-004-hammond-organ\|Spec 004 — Hammond organ]] · [[spec-006-electric-pianos\|Spec 006 — electric pianos]] · [[spec-002-synthesizer\|Spec 002 — synthesizer (last)]] |
| Planning | [[status\|Status]] · [[roadmap\|Roadmap]] · [[backlog\|Backlog]] · [[done\|Done]] |
| Problems | [[problem-log\|Problem log]] |
| Conventions | [[conventions\|Conventions]] · [[adr-nnnn\|ADR template]] · [[p-nnn\|P template]] · [[t-nnn\|Task template]] |
| Glossary | [[glossary\|Glossary]] |
