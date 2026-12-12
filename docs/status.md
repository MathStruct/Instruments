---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-017-partitioned-convolution|T-017]] implements zero-latency non-uniform partitioned convolution in `crates/convolution`. `RoomStage` uses it and retains the microphone's 24 samples of latency. Rust room parity tests pass and the selected response meets the peak callback target.

## Next task

[[t-078-room-in-the-products|T-078]] parts B and C cover the room controls in the plugin and the default room preset in the standalone app.

**Read for that:** [[t-078-room-in-the-products|T-078]], [[t-017-partitioned-convolution|T-017]] (*Result*), [[t-076-room-response|T-076]] (*Design* and *Conclusion*), [[t-029-quality-levels-and-cost-settings|T-029]], [[t-026-standalone-app|T-026]], [[plugin-formats|Plugin formats]].

## Hints for the next session

- `RoomSetup::parse` reads the Julia `rust-setup` export. The demo embeds placement A at 48 kHz in `crates/demos/data/room-t076.txt` and uses offline FFT overlap-add.
- The standalone default needs callback measurements with the piano and on the Pi 3. T-017 measured the room stage on the desktop.
- T-076's fresh holdout E meets 30 of 48 limits. See its *Conclusion* for the early-to-late balance errors.
- Pending piano listening and model-selection decisions are under *Left over* in [[backlog|Backlog]].
