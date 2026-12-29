{
  description = "Instruments: Rust audio plugins (CLAP/VST3) with models trained in Julia";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Code graph + memory for coding agents (MCP server and CLI). No flake upstream:
    # built from source below. Move the tag to update.
    graphicle = {
      url = "github:Graphicle-AI/graphicle/v0.1.19";
      flake = false;
    };
    vst3sdk = {
      url = "git+https://github.com/steinbergmedia/vst3sdk?ref=refs/tags/v3.8.1_build_84&submodules=1";
      flake = false;
    };
    # CLAP plugin validator (not in nixpkgs): built from source below. Move the revision to update.
    # Pinned past 0.4.1 to master 55f0ff0 (2026-11-29): 0.4.1 deadlocks on a preset location
    # holding two or more presets (free-audio/clap-validator#54, fixed in 91ee840; T-019).
    clap-validator = {
      url = "github:free-audio/clap-validator/55f0ff0ec38a0e8f67e8c7958ed8552ccc32e878";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      graphicle,
      clap-validator,
      vst3sdk,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );

      # Oldest Julia accepted from the system before the flake's own is used instead.
      minJulia = "1.13";

      # A program built against Nix's libglvnd looks for OpenGL drivers only where NixOS puts
      # them (/run/opengl-driver). On another distribution the standalone's window then finds
      # no driver ("Found no glutin configs"). This shell snippet points it at Nix's Mesa there,
      # unless the user chose an EGL/GLX vendor already (T-112 B). Mesa covers Intel and AMD.
      useNixMesa = pkgs: ''
        if [ ! -e /run/opengl-driver ] && [ -z "''${__EGL_VENDOR_LIBRARY_FILENAMES-}''${__EGL_VENDOR_LIBRARY_DIRS-}" ]; then
          export __EGL_VENDOR_LIBRARY_FILENAMES=${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json
          export __GLX_VENDOR_LIBRARY_NAME="''${__GLX_VENDOR_LIBRARY_NAME:-mesa}"
          export LIBGL_DRIVERS_PATH="''${LIBGL_DRIVERS_PATH:-${pkgs.mesa}/lib/dri}"
          # libGLX_mesa for X11, found by name; last, so nothing of the system's is shadowed.
          export LD_LIBRARY_PATH="''${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}${pkgs.mesa}/lib"
        fi
      '';
    in
    {
      packages = forAllSystems (
        pkgs:
        {
          vst3-validator = pkgs.stdenv.mkDerivation {
            pname = "vst3-validator";
            version = "3.8.1-build-84";
            src = vst3sdk;
            nativeBuildInputs = [
              pkgs.cmake
              pkgs.ninja
            ];
            cmakeFlags = [
              "-DSMTG_ENABLE_VST3_PLUGIN_EXAMPLES=OFF"
              # validator is unconditional. editorhost would require GTK.
              "-DSMTG_ENABLE_VST3_HOSTING_EXAMPLES=OFF"
              "-DSMTG_ENABLE_VSTGUI_SUPPORT=OFF"
            ];
            ninjaFlags = [ "validator" ];
            installPhase = ''
              install -Dm755 bin/Release/validator $out/bin/vst3-validator
            '';
            meta = {
              license = pkgs.lib.licenses.mit;
              mainProgram = "vst3-validator";
            };
          };

          clap-validator = pkgs.rustPlatform.buildRustPackage {
            pname = "clap-validator";
            version = "0.4.1-unstable-2026-11-29";
            src = clap-validator;
            # Its clack dependencies come from git; fetched at evaluation time at the revision
            # pinned in its Cargo.lock (works where GitHub's API is blocked).
            cargoLock = {
              lockFile = "${clap-validator}/Cargo.lock";
              allowBuiltinFetchGit = true;
            };
            # Its tests load test plugins built separately.
            doCheck = false;
            meta = {
              description = "Validator and automated test suite for CLAP plugins";
              homepage = "https://github.com/free-audio/clap-validator";
              license = pkgs.lib.licenses.mit;
              mainProgram = "clap-validator";
            };
          };

          graphicle = pkgs.rustPlatform.buildRustPackage {
            pname = "graphicle";
            version = "0.1.19";
            src = graphicle;
            # A workspace of path crates; the program and its Cargo.lock live here.
            cargoRoot = "crates/graphicle";
            buildAndTestSubdir = "crates/graphicle";
            cargoLock.lockFile = "${graphicle}/crates/graphicle/Cargo.lock";
            # tree-sitter-language-pack's build script downloads its grammar sources; the Nix
            # sandbox has no network, so the bundle and its checksum sidecar are fetched here
            # and handed over as a file:// URL. Bump both when Cargo.lock moves the crate.
            TSLP_SOURCE_BUNDLE_URL =
              let
                version = "1.20.0";
                sha256 = "381b9ed7a781f822e43d3b3c8c5d030e3335f19f9c8eb7015b6a6f35a930ea54";
                name = "parser-sources-${version}.tar.zst";
                bundle = pkgs.fetchurl {
                  url = "https://github.com/xberg-io/tree-sitter-language-pack/releases/download/v${version}/${name}";
                  inherit sha256;
                };
                dir = pkgs.runCommand "tslp-parser-sources-${version}" { } ''
                  mkdir $out
                  ln -s ${bundle} $out/${name}
                  echo "${sha256}  ${name}" > $out/${name}.sha256
                '';
              in
              "file://${dir}/${name}";
            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = [
              pkgs.zstd
              pkgs.sqlite
            ];
            # Its integration tests drive the program against Git repos and servers.
            doCheck = false;
            meta = {
              description = "Code graph and project memory for coding agents (MCP)";
              homepage = "https://github.com/Graphicle-AI/graphicle";
              license = pkgs.lib.licenses.asl20;
              mainProgram = "graphicle";
            };
          };

          # Official Julia binaries, patched for Nix. Realised lazily by the default shell
          # only when the system has no (recent enough) julia of its own.
          julia = pkgs.julia-bin;
          default = self.packages.${pkgs.stdenv.hostPlatform.system}.julia;
        }
        // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          # The CLAP and VST3 plugins and the standalone app ($out/bin), for Linux (ADR-0009).
          instruments =
            let
              inherit (pkgs) lib;
              rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
              vst3Module = "lib/vst3/Instruments.vst3/Contents/${pkgs.stdenv.hostPlatform.uname.processor}-linux/Instruments.so";
              # Loaded at run time by the editor, so not found by the linker.
              runtimeLibs = with pkgs; [
                libGL
                libx11
                libxcursor
                libxrandr
                libxi
                libxcb
                libxkbcommon
              ];
            in
            (pkgs.makeRustPlatform {
              cargo = rust;
              rustc = rust;
            }).buildRustPackage
              {
                pname = "instruments";
                version = (lib.importTOML ./Cargo.toml).workspace.package.version;
                src = lib.fileset.toSource {
                  root = ./.;
                  fileset = lib.fileset.unions [
                    ./Cargo.toml
                    ./Cargo.lock
                    ./crates
                    ./spikes
                    ./models
                    ./LICENSE
                    ./NOTICE
                    ./release/linux
                    ./release/icon
                  ];
                };
                cargoLock = {
                  lockFile = ./Cargo.lock;
                  allowBuiltinFetchGit = true;
                };
                cargoBuildFlags = [
                  "--package=instruments-plugin"
                  "--package=instruments-vst3"
                  "--package=instruments-standalone"
                ];
                nativeBuildInputs = [
                  pkgs.pkg-config
                  pkgs.rustPlatform.bindgenHook
                  pkgs.makeWrapper
                ];
                buildInputs = runtimeLibs ++ [
                  pkgs.alsa-lib
                  pkgs.pipewire
                  pkgs.libjack2
                ];
                # The gates run in the dev shell.
                doCheck = false;
                postInstall = ''
                  mkdir -p $out/lib/clap
                  mv $out/lib/libinstruments_plugin.so $out/lib/clap/Instruments.clap
                  install -Dm755 $out/lib/libinstruments_vst3.so $out/${vst3Module}
                  rm -f $out/lib/*.rlib $out/lib/*.so
                  install -Dm644 release/linux/instruments-standalone.desktop \
                    $out/share/applications/instruments-standalone.desktop
                  for size in 16 32 48 64 128 256 512 1024; do
                    install -Dm644 "release/icon/icon-''${size}.png" \
                      "$out/share/icons/hicolor/''${size}x''${size}/apps/instruments.png"
                  done
                  # The built-in models under CC BY need their licence and credit beside them; the
                  # list is that of crates/xtask/src/package.rs.
                  licenses=$out/share/doc/mathstruct-instruments/licenses
                  install -Dm644 LICENSE NOTICE -t $licenses/..
                  install -Dm644 crates/gui/assets/fonts/*.txt -t $licenses/fonts
                  install -Dm644 models/piano/salamander-c5/2026-12-18/{LICENSE,ATTRIBUTION.md} \
                    -t $licenses/piano-model
                  install -Dm644 models/electric-piano/tine-piano-fitted/2026-12-27/{LICENSE,ATTRIBUTION.md} \
                    -t $licenses/warm-tine-piano-model
                '';
                postFixup = ''
                  patchelf --add-rpath ${
                    lib.makeLibraryPath (runtimeLibs ++ [ pkgs.stdenv.cc.cc.lib ])
                  } $out/${vst3Module}
                  patchelf --add-rpath ${lib.makeLibraryPath runtimeLibs} $out/lib/clap/Instruments.clap
                  # The standalone's window (T-112 B): winit and glutin load these at run time.
                  patchelf --add-rpath ${
                    lib.makeLibraryPath (runtimeLibs ++ [ pkgs.wayland ])
                  } $out/bin/instruments-standalone
                  # Outside NixOS, Nix's libglvnd finds no OpenGL driver: give the window Nix's Mesa.
                  wrapProgram $out/bin/instruments-standalone --run ${lib.escapeShellArg (useNixMesa pkgs)}
                '';
                meta = {
                  description = "The Instruments CLAP and VST3 plugins and standalone app";
                  license = [
                    lib.licenses.mit
                    lib.licenses.cc-by-40
                  ];
                  mainProgram = "instruments-standalone";
                };
              };
        }
      );

      devShells = forAllSystems (
        pkgs:
        let
          inherit (pkgs) lib stdenv;
          system = stdenv.hostPlatform.system;

          # Same toolchain as rustup would pick: rust-toolchain.toml is the single source.
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

          # Libraries a plugin's standalone build and its GUI (baseview / egui / vizia) link
          # or dlopen on Linux. macOS gets CoreAudio and Cocoa from the SDK.
          linuxLibs = with pkgs; [
            alsa-lib
            libjack2
            pipewire # cpal's native PipeWire host (T-112 D1)
            libGL
            libx11
            libxcursor
            libxrandr
            libxi
            libxcb
            libxcb-wm
            libxkbcommon
            vulkan-loader
            wayland
          ];

          common = with pkgs; [
            rust
            pkg-config
            cargo-nextest # faster test runner
            cargo-deny # licence / advisory checks
            just # task runner
            git
            nodejs_22 # Quartz (site/build.sh)
            nixfmt
            self.packages.${system}.vst3-validator
            self.packages.${system}.clap-validator # cargo xtask bundle + clap-validator validate
            vorbis-tools # oggenc: the demo renders (cargo xtask render-demos, T-040)
            # Cross-build for the Raspberry Pi 3 (T-028 D1, T-078 part C): zig links against a
            # pinned glibc, so the binary runs on Raspberry Pi OS (bookworm, glibc 2.36), e.g.
            # cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.36
            cargo-zigbuild
            zig
            # Browser build of the editor spike (T-027): wasm-bindgen 0.2.130 matches
            # Cargo.lock's wasm-bindgen; binaryen's wasm-opt shrinks the .wasm.
            wasm-bindgen-cli
            binaryen
          ];

          # Store paths of the lazily realised packages' derivations. Building these directly
          # avoids re-evaluating the flake inside the shell hook (which would need GitHub's API).
          drvOf = pkg: builtins.unsafeDiscardStringContext pkg.drvPath;
          juliaDrv = drvOf self.packages.${system}.julia;
          graphicleDrv = drvOf self.packages.${system}.graphicle;

          mkDevShell =
            { withJulia }:
            pkgs.mkShell {
              packages =
                common
                ++ lib.optionals stdenv.hostPlatform.isLinux [ pkgs.dpkg ]
                ++ lib.optionals withJulia [ pkgs.julia-bin ];
              buildInputs = lib.optionals stdenv.hostPlatform.isLinux linuxLibs;

              LD_LIBRARY_PATH = lib.optionalString stdenv.hostPlatform.isLinux (lib.makeLibraryPath linuxLibs);
              RUST_SRC_PATH = "${rust}/lib/rustlib/src/rust/library";
              # bindgen (pipewire-sys, libspa-sys) needs libclang (T-112 D1).
              LIBCLANG_PATH = lib.optionalString stdenv.hostPlatform.isLinux "${pkgs.llvmPackages.libclang.lib}/lib";
              # A binary built here links Nix's alsa-lib, which looks for ALSA plugins only in
              # its own directory: give it Nix's PipeWire and PulseAudio plugins, so the ALSA
              # path reaches a non-NixOS system's sound server too (T-112 A).
              ALSA_PLUGIN_DIR = lib.optionalString stdenv.hostPlatform.isLinux "${pkgs.symlinkJoin {
                name = "instruments-alsa-plugins";
                paths = [
                  "${pkgs.pipewire}/lib/alsa-lib"
                  "${pkgs.alsa-plugins}/lib/alsa-lib"
                ];
              }}";
              # Julia's environment for training lives in training/ (Project.toml + Manifest.toml).
              JULIA_PROJECT = "@.";

              shellHook =
                lib.optionalString stdenv.hostPlatform.isLinux (useNixMesa pkgs)
                + lib.optionalString (!withJulia) ''
                  # Use the system's julia when it is recent enough, otherwise fetch the flake's.
                  # Set INSTRUMENTS_NIX_JULIA=1 to always use the flake's (pinned) Julia.
                  _sys_julia="$(command -v julia || true)"
                  _use_nix=1
                  if [ -n "$_sys_julia" ] && [ "''${INSTRUMENTS_NIX_JULIA:-0}" != 1 ]; then
                    _v="$("$_sys_julia" --startup-file=no -e 'print(VERSION.major, ".", VERSION.minor)' 2>/dev/null || true)"
                    if [ -n "$_v" ] && [ "$(printf '%s\n%s\n' "${minJulia}" "$_v" | sort -V | head -n1)" = "${minJulia}" ]; then
                      _use_nix=0
                      echo "instruments: using system julia $_v ($_sys_julia)"
                    else
                      echo "instruments: system julia ''${_v:-?} is older than ${minJulia}; using the flake's"
                    fi
                  fi
                  if [ "$_use_nix" = 1 ]; then
                    _jl="$(nix build --no-link --print-out-paths '${juliaDrv}^out')" \
                      && export PATH="$_jl/bin:$PATH" \
                      && echo "instruments: using flake julia ($_jl)"
                  fi
                  unset _sys_julia _use_nix _v _jl
                ''
                + ''
                  # Graphicle is optional: a system install is used as it is. The flake's build
                  # (from source, ~20 min the first time) only with INSTRUMENTS_NIX_GRAPHICLE=1.
                  if [ "''${INSTRUMENTS_NIX_GRAPHICLE:-0}" = 1 ]; then
                    _gr="$(nix build --no-link --print-out-paths '${graphicleDrv}^out')" \
                      && export PATH="$_gr/bin:$PATH" \
                      && export GRAPHICLE_NO_UPDATE_NOTIFIER=1 \
                      && echo "instruments: using flake graphicle ($_gr)"
                    unset _gr
                  elif ! command -v graphicle >/dev/null; then
                    echo "instruments: graphicle not found (optional; INSTRUMENTS_NIX_GRAPHICLE=1 builds the flake's)"
                  fi
                '';
            };
        in
        {
          # Julia from the system if present (>= minJulia), else from nixpkgs.
          default = mkDevShell { withJulia = false; };
          # Fully pinned, including Julia: for CI and bit-for-bit reproduction.
          pure = mkDevShell { withJulia = true; };
        }
        // lib.optionalAttrs stdenv.hostPlatform.isLinux {
          # For the X11 GUI smoke test (scripts/gui-smoke-test.sh): a virtual X server and
          # Mesa's software OpenGL from Nix, so it doesn't depend on the system's drivers.
          gui-test = pkgs.mkShell {
            packages = common ++ [ pkgs.xvfb-run ];
            buildInputs = linuxLibs;
            LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
            LD_LIBRARY_PATH = lib.makeLibraryPath (linuxLibs ++ [ pkgs.mesa ]);
            __GLX_VENDOR_LIBRARY_NAME = "mesa";
            # Where the X server and the client find Mesa's drivers outside NixOS.
            LIBGL_DRIVERS_PATH = "${pkgs.mesa}/lib/dri";
            __EGL_VENDOR_LIBRARY_FILENAMES = "${pkgs.mesa}/share/glvnd/egl_vendor.d/50_mesa.json";
            LIBGL_ALWAYS_SOFTWARE = "1";
          };
        }
      );

      apps =
        nixpkgs.lib.genAttrs
          [
            "x86_64-linux"
            "aarch64-linux"
          ]
          (system: {
            default = {
              type = "app";
              program = "${self.packages.${system}.instruments}/bin/instruments-standalone";
              meta.description = "The Instruments standalone app";
            };
          });

      overlays.default =
        _final: prev:
        prev.lib.optionalAttrs ((self.packages.${prev.stdenv.hostPlatform.system} or { }) ? instruments) {
          instruments = self.packages.${prev.stdenv.hostPlatform.system}.instruments;
        };

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
