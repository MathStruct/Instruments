---
title: "T-135 — Electric grand: a free CP80 set, its limits and licence"
---
# T-135 — Electric grand: a free CP80 set, its limits and licence

**Status:** in progress: set found, fetched and first measured (2026-12-24) · **Scope:** data, docs, piano · **Depends on:** —

**Read for that:** [[adr-0007-licences-of-data-and-fitted-parameters|ADR-0007]], [[t-006-per-note-analysis-of-salamander|T-006]], [[piano-12-fitting-to-recordings|Piano 12]].

**What:** The maintainer cannot record an instrument, so free data has to do. There is one usable set: the CP80 of [Greg Sullivan's E-Pianos](https://github.com/sfzinstruments/GregSullivan.E-Pianos), CC BY 3.0 in the repository, CC BY 4.0 on [the author's page](http://www.sullivang.net/). `training/scripts/download.jl sullivan_cp80` fetches and checks it.

- **Content:** 81 notes at 23 pitches from D♯1 to B7, up to four layers (pp, mp, f, ff), mono, 44.1 kHz, 16 bit, 1.6–22.8 s long. A CP80 the author rented in 1998, all tone controls at neutral (his page).
- **Limits:** every note is normalised, so levels between notes and layers are lost; the files begin at the strike; bass notes end while still 7–20 dB below their start; no releases; the recording chain is not documented; one instrument of unknown condition.

First measurement (a script outside the repository, one fit of $f_n = n f_0\sqrt{1+Bn^2}$ per note over 1.5 s; median of the layers, rounded; to be repeated with the project's analysis):

| Note | D♯1 | F♯2 | D3 | A3 | C4 | F4 | C5 | E5 | C♯6 | E6 | G6 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| $B \cdot 10^4$ | 11 | 2.4 | 2.5 | 3.4 | 3.8 | 4.6 | 8.8 | 13 | 24 | 35 | 45 |

The layers of a note agree within about 10 %, except at A♯1/B1, where the fit has to be checked. Above B6 too few partials are left.

**Still to do:** the analysis of T-006 on the set (frequencies, decays, beats of the unisons); a listening check for hum, tremolo and loops; what the spectrum says about hammer, strike point and pickup, and what it cannot separate; which notes are held back for validation.

**Done when:** The per-note table is in `training/results/` with its attribution, the limits are stated, and T-140 knows which parameters the set determines.
