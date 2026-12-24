---
title: "Conventions — how pages, ADRs and P-entries are written"
---
# Conventions — how pages, ADRs and P-entries are written

## Pages

- **Title:** "Topic — the point in half a sentence" (front matter `title:` and the H1 say the same).
- **One source per fact:** never copy what another page already says; link to it. Which fact lives where:

| Fact | Lives in |
| --- | --- |
| Why a decision was made | the ADR |
| The model contract between Julia and Rust | [[model-pipeline\|Model pipeline]] |
| What a task is and needs | its page in `backlog/<category>/`; open tasks in the [[backlog\|Backlog]], finished in [[done\|Done]] |
| What was last done, what comes next | [[status\|Status]] |
| Open questions | [[problem-log\|Problem log]] |
| Terms | [[glossary\|Glossary]] |

- **References** as Obsidian links: `[[filename|display text]]` (filename without `.md`).
- **Callouts** for the four standard boxes: `> [!info]` status, `> [!tip]` how to start, `> [!important]` what a page is for, `> [!warning]` what can break.
- The vault is in **English**; identifiers in code are English too.

## ADRs

One decision per ADR, following [[adr-nnnn|ADR template]], with a row in [[decisions|Decisions]]. Status is `proposed`, `accepted` or `superseded`; an accepted ADR is only superseded by a new ADR.

## Tasks

One task per page in `backlog/<category>/` (`core-engine`, `piano`, `electric-piano`, `hammond-organ`, `combo-organ`, `organ-pipes`, `synthesizer`), following [[t-nnn|Task template]]. Tasks are numbered T-nnn; those of instruments built in parallel have a letter of their own: E-nnn (electric pianos), H-nnn (Hammond organ), C-nnn (combo organs), O-nnn (pipe organ). Earlier ones keep their T number. An open task has a row on its category page (`backlog-<category>.md`) and a line on the [[backlog|Backlog]]; a done task has its row in [[done|Done]] instead. Area: `spec`, `rust`, `julia`, `docs`, `nix`, … Status `open`, `in progress` or `done`, kept the same on the page and in the row.

## P-entries

One open question per page, following [[p-nnn|P template]], with a row in the [[problem-log|Problem log]] that names the next step.

## Status

Whoever finishes a task **overwrites** [[status|Status]] (never appends): last done, next task with its *Read for that*, hints for the next session. About 30 lines at most. Hints that only one category needs go in its folder (e.g. [[piano-notes|Piano notes]]).
