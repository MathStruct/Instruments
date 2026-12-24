---
title: "O-008 — The organ in the standalone's window and the web remote"
---
# O-008 — The organ in the standalone's window and the web remote

**Status:** open · **Scope:** rust, standalone, remote · **Depends on:** O-006

**What:** `crates/remote-ui` always draws the piano's editor, so `--instrument pipe-organ` refuses `--gui on` and `--web on` and starts without both otherwise. Let the remote choose the editor from the `Hello` message's `instrument_id`, carry held keys of three keyboards and the pipe count, and accept key codes above 127 from a paired client.

**Done when:** the window and a paired phone show and play the organ, the piano's remote is unchanged, and `RemoteInstrument::HAS_REMOTE` is gone.
