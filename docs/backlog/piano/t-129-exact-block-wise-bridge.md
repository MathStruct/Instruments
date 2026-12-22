---
title: "T-129 — Solve the bridge per block instead of per sample"
---
# T-129 — Solve the bridge per block instead of per sample

**Status:** open (proposed) · **Scope:** rust, dsp, piano · **Depends on:** T-091, T-092 (done)

**Read for that:** [[repository-audit-2026-12-22|Audit 2026-12-22]] (*Performance*), [[t-093-physical-reference-tier-and-live-budget|T-093]], [[t070-variants|T-070 variants]] (*CPU*), [[t-055-profiling-on-the-raspberry-pi-3|T-055]].

**What:** The coupled physical engine visits every active partial twice **per sample** (predict, solve the bridge, correct). That costs about 2.7 times the uncoupled variant, which runs over whole blocks, it needs thread barriers in every sample and so cannot use the host's thread pool. Those barriers also make it depend on undisturbed cores: on the documented desktop four threads help (RTF 0.282 → 0.164), on a shared 4-vCPU cloud machine they doubled the mean block (595 → 1119 µs, single runs, 2026-12-22).

The bridge is linear and the strings are linear between hammer contacts, so the coupling can be solved exactly for a block:

1. Run each key's partials freely over $B$ samples and sum their bridge force $f_0[n]$.
2. The bridge velocity satisfies $v = f_0 * y - h * v$ with $h$ the strings' summed admittance response. Over one block that is a lower-triangular Toeplitz system, solved forward in $O(B^2/2)$, once for all keys. $h$ changes only when a key's damping changes.
3. Run the partials a second time, driven by $v$.

Keys in hammer contact stay per sample (felt force is non-linear) or iterate over the block. The measured model's sympathetic bridge has the same form.

This is an estimate from the operation count, **not** a measurement. Start with a spike on the pedalled passage, and stop if it is not at least 1.5 times faster.

**Done when:** Difference to the per-sample engine below 1e-4 of the peak (the golden tolerance) at blocks 1, 64 and 513; energy stays passive; mean and worst block for `toolbox-bench` and `chord_attack` before and after, on the desktop and the Pi 3; works with the host's thread pool.
