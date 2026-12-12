---
title: "T-017 — Zero-latency non-uniform partitioned convolution"
---
# T-017 — Zero-latency non-uniform partitioned convolution

**Status:** done · **Scope:** rust, dsp · **Depends on:** T-003

**Read for that:** [[t-076-room-response|T-076]] (*Code*, *Cost of the selected configuration*), [[t-078-room-in-the-products|T-078]], [[t-071-one-plugin-for-all-instruments|T-071]] (D1), [[plugin-formats|Plugin formats]].

**What:** A convolver for long impulse responses that adds no latency, runs on the audio thread without allocating, locking or doing I/O, and costs a small, even amount per callback. It replaces the direct-form convolver in `RoomStage` (T-076: 67.9 µs per input sample, 8.881 ms peak callback at 48 kHz / 128 against a 2.667 ms budget), without changing the response. Later users: T-070's convolution soundboard, external measured responses, the pipe organ's room.

**Done when:**

- Output equals direct convolution of the same kernel (f64 reference) on generated kernels and inputs: lengths 0, 1, around every partition boundary, and the 113,251-frame room; host blocks of 1, odd sizes, varying sizes inside one run, and larger than the largest partition. Error ≤ $10^{-12}$ relative to $\lVert h \rVert_1 \max|x|$.
- Zero latency: a unit impulse returns the kernel from its first sample.
- No allocation in `process` (`assert_no_alloc`), nor in `set_kernel` within prepared capacity.
- Identical output whatever the host block sizes (deterministic: an offline bounce equals the real-time render).
- `RoomStage` keeps its API and its T-076 golden and Julia/Rust parity tests pass.
- `room_cost` (48 kHz, block 128): mean per input sample and peak callback recorded here for the selected T-076 room; peak below 25 % of the budget (0.667 ms) on the reference machine.

## Design (2026-12-12)

**Crate.** `crates/convolution` (`instruments-convolution`), as T-071 D1 planned for the first convolution task; `instruments-dsp` depends on it for `RoomStage`. FFT: `realfft` (already in the lockfile through `crates/demos`), planned in `prepare`, run with preallocated scratch.

**Shape.** One mono input, `C` output channels (the room: `C = 2`) that share the input spectra. Kernel and arithmetic in `f64`; input and output `f32` slices like `RoomStage::process`, the output added into the caller's buffers (`process_add`), so the dry/mic path stays outside.

**Partitioning** (Gardner, uniform partitions per level, overlap-save):

- **Head:** direct form for taps $[0, 2P_0)$, $P_0 = 64$ by default.
- **Level $k$:** partition size $N_k = P_0 2^k$, FFT size $2N_k$, starting at kernel offset $s_k$ with $s_k \ge 2N_k$ and $s_k$ a multiple of $N_k$. Each level holds $m$ partitions ($m = 2$ by default), until $N_k$ reaches $N_\max$ (8192 by default); the last level holds all remaining partitions. Where the next level would start before $2N_{k+1}$, the current level takes more partitions until it does not. Sizes are `Partitioning { head_block, max_block, per_level }`, so the cost trade-off can be measured.
- A level's output block that starts at time $t$ depends on input only up to $t - N_k$ (since $s_k \ge 2N_k$), so its work has $N_k$ samples of slack.

**Time-distributed work, one thread.** Every $P_0$ input samples (on the global sample clock, not the host block) each level advances its work in proportion to the elapsed part of its period: the forward FFT of the newest $2N_k$ input frame, then one partition's complex multiply-accumulate per step, then one inverse FFT per channel. At the end of a period all steps are done and the double-buffered output block is swapped in. The peak callback therefore stays near the mean. No worker thread: the result is deterministic, with no wait or lock on the audio thread (a background thread would need one in offline bounce).

**Silence.** An input frame that is all zero marks its spectrum slot as zero (no forward FFT); zero slots are skipped in the accumulation, and a level whose accumulator stayed zero skips its inverse FFTs. Silence then costs almost nothing, and the result stays exact.

**Kernel changes.** `Convolver::<C>::prepare(max_len, max_host_block, Partitioning)` allocates everything (the host block needs no storage: input is streamed per sample); `set_kernel(&[[f64; C]])` (forward, tap-major) partitions and transforms the kernel into prepared storage without allocating (it runs FFTs, so it belongs off the audio thread or at load); the input history and spectra are kept, so a new kernel applies from the next sample. Crossfading between kernels is out of scope.

**Fallback.** The task row named "reported latency" as a fallback. Not needed while the measured peak stays within the target; if it does not, the first remedy is to tune `Partitioning`.

## Result

`instruments-convolution` implements the direct head and partitioned wet tail with the default 64 / 8192 / 2 layout. Levels share the input history and share each level's input spectra across output channels. Real FFTs use prepared scratch, with inverse scaling folded into the kernel spectra. A kernel update rebuilds the current output block and the completed work for the next block from retained input spectra. Zero frames and zero kernel partitions skip spectral work.

`RoomStage` keeps the microphone's 24-sample latency and its finite silence cutoff. It merges the stereo wet taps in forward order and preserves their delays, including the leading zeros. The original room tests and both Julia/Rust room parity tests passed. The convolver tests cover direct f64 parity, block-size determinism, silence, kernel changes and zero allocations.

The release `room_cost` run on the Ryzen 7 7800X3D used `crates/demos/data/room-t076.txt` at 48 kHz, with 128 samples per callback and 300 timed callbacks. The selected room has 113,251 late frames and 15,699 reflection FIR frames. It measured **143.4 ns/sample** and a **0.059 ms peak**, below the 0.667 ms target.

**Review (GLM-5.3).** No defects. 21 probes against direct convolution and the old direct-form `RoomStage`: kernel lengths around every boundary, 13 partitionings (`per_level` 1 and 3, `head_block` 1 and 3, `max_block == head_block`), host block patterns, kernel swaps at deep phases, silence, allocation. Note: `Level::capture` treats a frame as silent only after $2N + P_0$ zero samples, conservative by up to $P_0$ (the frame is still scanned, so exactness is unaffected): kept.
