{
  description = "MacClean — cross-platform developer build artifact & cache cleaner built with Rust and Rune";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    # Last nixpkgs series with Intel Mac support.
    nixpkgs-intel.url = "github:NixOS/nixpkgs/nixpkgs-26.05-darwin";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    updater = {
      url = "github:osbyrne/mac-app-updater";
      flake = false;
    };
    rune = {
      url = "github:anomalyco/rune/dev";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-intel,
      rust-overlay,
      git-hooks,
      rune,
      updater,
    }:
    let
      supportedSystems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          let
            source = if system == "x86_64-darwin" then nixpkgs-intel else nixpkgs;
            pkgs = import source {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            };
            rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
            rustPlatform = pkgs.makeRustPlatform {
              cargo = rustToolchain;
              rustc = rustToolchain;
            };
          in
          f {
            inherit
              system
              pkgs
              rustToolchain
              rustPlatform
              ;
          }
        );

      mkMacClean =
        { pkgs, rustPlatform }:
        let
          isLinux = pkgs.stdenv.hostPlatform.isLinux;
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
          linuxRuntimeLibs = pkgs.lib.optionals isLinux [
            pkgs.libxkbcommon
            pkgs.wayland
            pkgs.vulkan-loader
            pkgs.libGL
            pkgs.libx11
            pkgs.libxcursor
            pkgs.libxi
            pkgs.libxrandr
            pkgs.libxcb
            pkgs.dbus
            pkgs.fontconfig
            pkgs.freetype
          ];
          cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        in
        rustPlatform.buildRustPackage {
          pname = "macclean";
          version = cargoToml.package.version;

          # Mark Nix builds so the in-app updater stays notify-only and never
          # attempts to mutate the read-only /nix/store path.
          MACCLEAN_INSTALL_CHANNEL = "nix";

          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter =
              path: type:
              let
                base = baseNameOf path;
              in
              !(builtins.elem base [
                "target"
                ".build"
                "docs"
                "MacClean.app"
                "result"
              ])
              && pkgs.lib.cleanSourceFilter path type;
          };

          cargoLock = {
            lockFile = ./Cargo.lock;
            outputHashes = {
              "mac-app-updater-0.1.0" = updater.narHash;
              "rune-0.0.1" = rune.narHash;
            };
          };

          nativeBuildInputs = [
            pkgs.pkg-config
          ]
          ++ pkgs.lib.optionals isLinux [ pkgs.makeWrapper ];

          buildInputs = linuxRuntimeLibs;

          postInstall =
            pkgs.lib.optionalString isLinux ''
              wrapProgram $out/bin/MacClean \
                --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath linuxRuntimeLibs}" \
                --prefix PATH : "${pkgs.lib.makeBinPath [ pkgs.curl ]}"

              install -Dm644 packaging/flatpak/com.osbyrne.MacClean.desktop \
                $out/share/applications/com.osbyrne.MacClean.desktop
              install -Dm644 packaging/flatpak/com.osbyrne.MacClean.metainfo.xml \
                $out/share/metainfo/com.osbyrne.MacClean.metainfo.xml
              install -Dm644 Assets/AppIcon-512.png \
                $out/share/icons/hicolor/512x512/apps/com.osbyrne.MacClean.png
            ''
            + pkgs.lib.optionalString isDarwin ''
              appDir="$out/Applications/MacClean.app"
              mkdir -p "$appDir/Contents/MacOS" "$appDir/Contents/Resources"

              mv "$out/bin/MacClean" "$appDir/Contents/MacOS/MacClean"
              ln -s "../Applications/MacClean.app/Contents/MacOS/MacClean" "$out/bin/MacClean"

              install -m644 update-ed25519.pub "$appDir/Contents/Resources/"
              install -m644 Assets/AppIcon.icns "$appDir/Contents/Resources/AppIcon.icns"

              substitute packaging/macos/Info.plist.in "$appDir/Contents/Info.plist" \
                --replace-fail "@APP_NAME@" "MacClean" \
                --replace-fail "@BUNDLE_ID@" "com.osbyrne.MacClean" \
                --replace-fail "@APP_VERSION@" "${cargoToml.package.version}"
            '';

          # The linker signs only the executable. Seal the finished bundle after stripping.
          postFixup = pkgs.lib.optionalString isDarwin ''
            ${pkgs.rcodesign}/bin/rcodesign sign "$out/Applications/MacClean.app"
          '';

          meta = with pkgs.lib; {
            description = "Cross-platform developer build artifact and package cache cleaner";
            homepage = "https://github.com/osbyrne/macclean";
            license = licenses.mit;
            mainProgram = "MacClean";
            platforms = platforms.linux ++ platforms.darwin;
          };
        };
    in
    {
      packages = forAllSystems (
        { pkgs, rustPlatform, ... }:
        let
          macclean = mkMacClean { inherit pkgs rustPlatform; };
        in
        {
          inherit macclean;
          default = macclean;
        }
        // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isDarwin {
          default-bin = pkgs.callPackage ./packaging/macos/prebuilt.nix { };
        }
      );

      apps = forAllSystems (
        { system, ... }:
        {
          default = {
            type = "app";
            program = "${self.packages.${system}.default}/bin/MacClean";
            meta = self.packages.${system}.default.meta;
          };
        }
      );

      overlays.default = final: prev: {
        macclean = self.packages.${final.stdenv.hostPlatform.system}.macclean;
      };

      checks = forAllSystems (
        { pkgs, system, ... }:
        let
          expectedRev = rune.rev or "";
        in
        {
          rune-pin = pkgs.runCommand "check-rune-pin" { } ''
            if [ -z "${expectedRev}" ]; then
              echo "ERROR: rune flake input has no locked rev" >&2
              exit 1
            fi
            if ! grep -Fq 'rev = "${expectedRev}"' ${./Cargo.toml}; then
              echo "ERROR: Cargo.toml Rune rev does not match flake.lock (${expectedRev})" >&2
              echo "Run ./scripts/sync-rune-pin.sh to synchronize Cargo.toml and Cargo.lock." >&2
              exit 1
            fi
            echo "Verified Cargo.toml Rune rev matches flake.lock (${expectedRev})" > $out
          '';
          package = self.packages.${system}.macclean;
        }
      );

      devShells = forAllSystems (
        {
          pkgs,
          system,
          rustToolchain,
          ...
        }:
        let
          isLinux = pkgs.stdenv.hostPlatform.isLinux;
          linuxRuntimeLibs = pkgs.lib.optionals isLinux [
            pkgs.libxkbcommon
            pkgs.wayland
            pkgs.vulkan-loader
            pkgs.libGL
            pkgs.libx11
            pkgs.libxcursor
            pkgs.libxi
            pkgs.libxrandr
            pkgs.libxcb
            pkgs.dbus
            pkgs.fontconfig
            pkgs.freetype
          ];

          preCommit = git-hooks.lib.${system}.run {
            src = ./.;
            hooks = {
              nixfmt.enable = true;

              cargo-fmt = {
                enable = true;
                name = "cargo fmt";
                entry = "${rustToolchain}/bin/cargo fmt --all -- --check";
                files = "\\.rs$";
                pass_filenames = false;
              };

              cargo-clippy = {
                enable = true;
                name = "cargo clippy";
                entry = "${rustToolchain}/bin/cargo clippy --all-targets --locked -- -D warnings";
                files = "\\.rs$|Cargo\\.(toml|lock)$";
                pass_filenames = false;
              };

              cargo-test = {
                enable = true;
                name = "cargo test";
                entry = "${rustToolchain}/bin/cargo test --locked";
                files = "\\.rs$|Cargo\\.(toml|lock)$";
                pass_filenames = false;
              };

              rune-pin = {
                enable = true;
                name = "check rune pin";
                entry = toString (
                  pkgs.writeShellScript "check-rune-pin" ''
                    set -euo pipefail
                    REV="$(${pkgs.jq}/bin/jq -r '.nodes.rune.locked.rev' flake.lock)"
                    if ! grep -Fq "rev = \"$REV\"" Cargo.toml; then
                      echo "ERROR: Cargo.toml Rune rev does not match flake.lock ($REV)" >&2
                      echo "Run ./scripts/sync-rune-pin.sh to synchronize Cargo.toml and Cargo.lock." >&2
                      exit 1
                    fi
                  ''
                );
                files = "^(Cargo\\.toml|flake\\.lock)$";
                pass_filenames = false;
              };

              docs-typecheck = {
                enable = true;
                name = "docs tsc";
                entry = toString (
                  pkgs.writeShellScript "docs-typecheck" ''
                    set -euo pipefail
                    cd docs
                    ${pkgs.bun}/bin/bun run check
                  ''
                );
                files = "^docs/";
                pass_filenames = false;
              };

              docs-oxlint = {
                enable = true;
                name = "docs oxlint";
                entry = "${pkgs.oxlint}/bin/oxlint --deny-warnings docs";
                files = "^docs/";
                pass_filenames = false;
              };

              docs-oxfmt = {
                enable = true;
                name = "docs oxfmt";
                entry = "${pkgs.oxfmt}/bin/oxfmt --check docs";
                files = "^docs/";
                pass_filenames = false;
              };

              docs-test = {
                enable = true;
                name = "docs test";
                entry = toString (
                  pkgs.writeShellScript "docs-test" ''
                    set -euo pipefail
                    cd docs
                    ${pkgs.bun}/bin/bun test
                  ''
                );
                files = "^docs/";
                pass_filenames = false;
              };
            };
          };
        in
        {
          default = pkgs.mkShell {
            packages = [
              rustToolchain
              pkgs.pkg-config
              pkgs.jq
              pkgs.python3
              pkgs.bun
              pkgs.oxlint
              pkgs.oxfmt
            ]
            ++ preCommit.enabledPackages
            ++ linuxRuntimeLibs;

            shellHook = ''
              ${preCommit.shellHook}
            '';

            RUNE_SRC = "${rune}";
            RUNE_REV = rune.rev or "unknown";
            LD_LIBRARY_PATH = pkgs.lib.optionalString isLinux (pkgs.lib.makeLibraryPath linuxRuntimeLibs);
          };
        }
      );
    };
}
