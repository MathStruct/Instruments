---
title: "Status — handover: what was last done and what comes next"
---
# Status — handover: what was last done and what comes next

> [!important] What this page is for
> The **handover from one session to the next**. Whoever starts a task reads only this page and the pages under *Read for that*. Whoever finishes a task **overwrites** the three sections below (never appends). About 30 lines at most.

## Last done

[[t-078-room-in-the-products|T-078]] part C is implemented, except for the Pi 3 run. It adds room tail presets (`RoomTail`: full, −60 dB, −40 dB; only the late tail is cut, with a 10 ms fade). The standalone app now has the room **on** by default (`[room]` in the settings, `--room off|on|full|60db|40db`). Its default tail is full, or −40 dB on aarch64, which is provisional. The plugin is unchanged: *Room* is off and the tail is always full. The maintainer decided C1–C3 as proposed. On the desktop the tail length barely changes the cost (room peak 0.056–0.060 ms). The aarch64 cross-build now works from the dev shell with `cargo-zigbuild`, and the binary needs glibc 2.35 at most.

## Next task

[[t-078-room-in-the-products|T-078]] part C, the Pi 3 measurement, as soon as the Pi is reachable over ssh (prerequisite 1, `ssh pi true`). Cross-build the `room_cost` binary, run it three times on the Pi under `scripts/pi-clock-log.sh`, choose the tail by the rule, set `default_room_tail()` for aarch64, and write *Part C result*. If the Pi stays unavailable, take another task from [[backlog|Backlog]] instead.

**Read for that:** [[t-078-room-in-the-products|T-078]] (*Part C plan*, *Part C implementation*), [[t-055-profiling-on-the-raspberry-pi-3|T-055]] (the Pi run protocol), [[t-028-raspberry-pi-3|T-028]] (*Outcome*, the cross-build).

## Hints for the next session

- Cross-build: `nix develop -c cargo-zigbuild test --release --no-run --target aarch64-unknown-linux-gnu.2.36 -p instruments-piano --lib`. Call `cargo-zigbuild test` directly, because `cargo zigbuild` has no `test` subcommand. The last line prints the binary's path. Run it on the Pi as `<binary> room_cost --ignored --nocapture`.
- `cargo build --release --tests -p instruments-piano` fails on any target, because the integration test `tests/piano.rs` imports `assert_no_alloc::AllocDisabler`, which only exists in debug builds. This was already the case before T-078. Use `--lib`.
- The standalone's cross-build (it needs ALSA for aarch64) has not been tried yet. It is needed for T-028's own Pi steps, not for T-078.
- Pending piano listening and model-selection decisions are under *Left over* in [[backlog|Backlog]].
