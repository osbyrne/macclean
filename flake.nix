{
  description = "MacClean — cross-platform developer build artifact & cache cleaner with a shared Blood core and native UIs";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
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
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      git-hooks,
      updater,
    }:
    let
      version = "0.8.0";
      supportedSystems = [
        "aarch64-darwin"
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          let
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            };
            rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
            rustPlatform = pkgs.makeRustPlatform {
              cargo = rustToolchain;
              rustc = rustToolchain;
            };
            blood = pkgs.callPackage ./nix/blood.nix { };
          in
          f {
            inherit
              system
              pkgs
              rustToolchain
              rustPlatform
              blood
              ;
          }
        );

      mkBloodCore =
        { pkgs, blood }:
        let
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
        in
        pkgs.stdenv.mkDerivation {
          pname = "macclean-core";
          inherit version;

          src = pkgs.lib.cleanSourceWith {
            src = ./blood;
            filter =
              path: type:
              (type == "directory" && baseNameOf path == "mac")
              || (
                type == "regular"
                && (
                  pkgs.lib.hasSuffix ".blood" path || pkgs.lib.hasSuffix ".m" path || pkgs.lib.hasSuffix ".h" path
                )
              );
          };

          nativeBuildInputs = if isDarwin then [ pkgs.darwin.sigtool ] else [ pkgs.clang ];

          dontFixup = isDarwin;

          buildPhase = ''
            runHook preBuild
            export HOME="$TMPDIR" BLOOD_CC="$(command -v clang)" BLOOD_OFFLINE=1
            ${blood}/libexec/blood/blood build macclean.main -o macclean-core
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            ${pkgs.lib.optionalString isDarwin "codesign --force --sign - macclean-core"}
            install -Dm755 macclean-core "$out/bin/macclean-core"
            runHook postInstall
          '';
        };

      mkMacCleanLinux =
        {
          pkgs,
          rustPlatform,
          blood,
        }:
        let
          core = mkBloodCore { inherit pkgs blood; };
        in
        rustPlatform.buildRustPackage {
          pname = "macclean";
          inherit version;

          src = pkgs.lib.cleanSourceWith {
            src = ./linux;
            filter =
              path: type:
              let
                base = baseNameOf path;
              in
              !(builtins.elem base [ "target" ]) && pkgs.lib.cleanSourceFilter path type;
          };

          cargoLock.lockFile = ./linux/Cargo.lock;

          nativeBuildInputs = [
            pkgs.pkg-config
            pkgs.wrapGAppsHook4
          ];

          buildInputs = [
            pkgs.gtk4
            pkgs.libadwaita
          ];

          gappsWrapperArgs = [
            "--set"
            "MACCLEAN_CORE_BIN"
            "${core}/bin/macclean-core"
            "--set"
            "MACCLEAN_INSTALL_CHANNEL"
            "nix"
            "--prefix"
            "PATH"
            ":"
            "${pkgs.lib.makeBinPath [
              pkgs.curl
              pkgs.glib
              pkgs.libnotify
            ]}"
          ];

          postInstall = ''
            ln -s "${core}/bin/macclean-core" "$out/bin/macclean-core"
            install -Dm644 ${./packaging/flatpak/com.osbyrne.MacClean.desktop} \
              $out/share/applications/com.osbyrne.MacClean.desktop
            install -Dm644 ${./packaging/flatpak/com.osbyrne.MacClean.metainfo.xml} \
              $out/share/metainfo/com.osbyrne.MacClean.metainfo.xml
            install -Dm644 ${./Assets/AppIcon-512.png} \
              $out/share/icons/hicolor/512x512/apps/com.osbyrne.MacClean.png
          '';

          meta = with pkgs.lib; {
            description = "Cross-platform developer build artifact and package cache cleaner";
            homepage = "https://github.com/osbyrne/macclean";
            license = licenses.mit;
            mainProgram = "MacClean";
            platforms = platforms.linux;
          };
        };

      mkMacCleanDarwin =
        {
          pkgs,
          rustPlatform,
          blood,
        }:
        let
          core = mkBloodCore { inherit pkgs blood; };
          updaterHelper = rustPlatform.buildRustPackage {
            pname = "mac-app-updater";
            version = "0.1.0";
            src = updater;
            cargoBuildFlags = [ "--lib" ];
            checkFlags = [ "--skip=cryptokit_signatures_interoperate_and_are_isolated_per_app" ];
            installPhase = ''
              mkdir -p "$out/lib"
              cp target/*/release/libmac_app_updater.dylib "$out/lib/"
            '';
            cargoLock.lockFile = "${updater}/Cargo.lock";
          };
          ui = pkgs.stdenv.mkDerivation {
            pname = "macclean-ui";
            inherit version;
            src = pkgs.lib.cleanSourceWith {
              src = ./macos;
              filter = path: type: type == "regular" && pkgs.lib.hasSuffix ".swift" path;
            };
            nativeBuildInputs = [
              pkgs.swift
              pkgs.darwin.sigtool
            ];
            dontConfigure = true;
            buildPhase = ''
              runHook preBuild
              swiftc \
                -O \
                -whole-module-optimization \
                -parse-as-library \
                -framework SwiftUI \
                -framework AppKit \
                -framework Foundation \
                *.swift \
                -o MacClean
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              codesign --force --sign - MacClean
              install -Dm755 MacClean "$out/bin/MacClean"
              runHook postInstall
            '';
          };
        in
        pkgs.runCommand "macclean-${version}"
          {
            pname = "macclean";
            inherit version;
            nativeBuildInputs = [ pkgs.rcodesign ];
            meta = with pkgs.lib; {
              description = "Cross-platform developer build artifact and package cache cleaner";
              homepage = "https://github.com/osbyrne/macclean";
              license = licenses.mit;
              mainProgram = "MacClean";
              platforms = [ "aarch64-darwin" ];
            };
          }
          ''
            appDir="$out/Applications/MacClean.app"
            mkdir -p "$appDir/Contents/MacOS" "$appDir/Contents/Frameworks" "$appDir/Contents/Resources" "$out/bin"

            install -m755 ${ui}/bin/MacClean "$appDir/Contents/MacOS/MacClean"
            install -m755 ${core}/bin/macclean-core "$appDir/Contents/MacOS/macclean-core"
            install -m755 ${updaterHelper}/lib/libmac_app_updater.dylib "$appDir/Contents/Frameworks/libmac_app_updater.dylib"
            ln -s "../Applications/MacClean.app/Contents/MacOS/MacClean" "$out/bin/MacClean"
            ln -s "../Applications/MacClean.app/Contents/MacOS/macclean-core" "$out/bin/macclean-core"

            install -m644 ${./update-ed25519.pub} "$appDir/Contents/Resources/update-ed25519.pub"
            install -m644 ${./Assets/AppIcon.icns} "$appDir/Contents/Resources/AppIcon.icns"

            substitute ${./packaging/macos/Info.plist.in} "$appDir/Contents/Info.plist" \
              --replace-fail "@APP_NAME@" "MacClean" \
              --replace-fail "@BUNDLE_ID@" "com.osbyrne.MacClean" \
              --replace-fail "@APP_VERSION@" "${version}"

            rcodesign sign "$appDir/Contents/Frameworks/libmac_app_updater.dylib"
            rcodesign sign "$appDir/Contents/MacOS/macclean-core"
            rcodesign sign "$appDir/Contents/MacOS/MacClean"
            rcodesign sign "$appDir"
          '';

      mkMacClean =
        {
          pkgs,
          rustPlatform,
          blood,
        }:
        if pkgs.stdenv.hostPlatform.isDarwin then
          mkMacCleanDarwin { inherit pkgs rustPlatform blood; }
        else
          mkMacCleanLinux { inherit pkgs rustPlatform blood; };
    in
    {
      packages = forAllSystems (
        {
          pkgs,
          rustPlatform,
          blood,
          ...
        }:
        let
          macclean = mkMacClean { inherit pkgs rustPlatform blood; };
        in
        {
          inherit blood macclean;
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
        { system, ... }:
        {
          package = self.packages.${system}.macclean;
        }
      );

      devShells = forAllSystems (
        {
          pkgs,
          system,
          rustToolchain,
          blood,
          ...
        }:
        let
          isLinux = pkgs.stdenv.hostPlatform.isLinux;
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
          linuxDeps = pkgs.lib.optionals isLinux [
            pkgs.gtk4
            pkgs.libadwaita
            pkgs.clang
          ];
          darwinDeps = pkgs.lib.optionals isDarwin [
            pkgs.swift
            pkgs.darwin.sigtool
          ];

          preCommit = git-hooks.lib.${system}.run {
            src = ./.;
            hooks = {
              nixfmt.enable = true;

              cargo-fmt = {
                enable = true;
                name = "linux cargo fmt";
                entry = "${rustToolchain}/bin/cargo fmt --manifest-path linux/Cargo.toml --all -- --check";
                files = "^linux/.*\\.rs$";
                pass_filenames = false;
              };

              cargo-clippy = {
                enable = true;
                name = "linux cargo clippy";
                entry = "${rustToolchain}/bin/cargo clippy --manifest-path linux/Cargo.toml --all-targets --locked -- -D warnings";
                files = "^linux/(\\.rs$|Cargo\\.(toml|lock)$)";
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
              blood
              rustToolchain
              pkgs.pkg-config
              pkgs.jq
              pkgs.python3
              pkgs.bun
              pkgs.oxlint
              pkgs.oxfmt
            ]
            ++ preCommit.enabledPackages
            ++ linuxDeps
            ++ darwinDeps;

            shellHook = ''
              ${preCommit.shellHook}
            '';
          };
        }
      );
    };
}
