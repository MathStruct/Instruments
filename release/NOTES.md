Instruments is an early work in progress. Each release ships the CLAP plugin,
the VST3 plugin and the standalone app.

## Packages (Linux)

- **Debian, Ubuntu, Raspberry Pi OS (bookworm+):** download
  `mathstruct-instruments_<version>_amd64.deb` (Intel/AMD 64-bit) or `…_arm64.deb`
  (64-bit ARM) and install with `sudo apt install ./mathstruct-instruments_<version>_<arch>.deb`.
- **Arch Linux (AUR):** `mathstruct-instruments-bin` (`PKGBUILD` and `SRCINFO`
  are attached for reference).
- **Nix:** `nix profile install github:MathStruct/Instruments#instruments` or
  `nix run github:MathStruct/Instruments`.

## Archives

| System | Archive ending |
| --- | --- |
| Linux, Intel/AMD 64-bit | `linux-x86_64.tar.gz` |
| Linux, 64-bit ARM (including Raspberry Pi) | `linux-aarch64.tar.gz` |
| Windows, Intel/AMD 64-bit | `windows-x86_64.zip` |
| macOS, Intel or Apple silicon | `macos-universal.zip` |

Extract the archive and follow `INSTALL.txt`. Verify downloads with `SHA256SUMS`.
