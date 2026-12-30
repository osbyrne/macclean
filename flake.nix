{
  description = "MacClean — macOS developer build artifact & cache cleaner with a Blood core and native SwiftUI interface";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    updater = {
      url = "github:osbyrne/app-updater";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      git-hooks,
      updater,
    }:
    let
      version = "0.12.0";
      supportedSystems = [ "aarch64-darwin" ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          let
            pkgs = import nixpkgs { inherit system; };
            blood = pkgs.callPackage ./nix/blood.nix { };
          in
          f {
            inherit
              system
              pkgs
              blood
              ;
          }
        );

      mkBloodCore =
        { pkgs, blood }:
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
                  baseNameOf path == "package.lock"
                  || pkgs.lib.hasSuffix ".blood" path
                  || pkgs.lib.hasSuffix ".m" path
                  || pkgs.lib.hasSuffix ".h" path
                )
              );
          };

          nativeBuildInputs = [ pkgs.darwin.sigtool ];

          dontFixup = true;

          buildPhase = ''
            runHook preBuild
            mkdir -p vendor
            cp -R ${updater}/app_updater vendor/app_updater
            chmod -R u+w vendor/app_updater
            export HOME="$TMPDIR" BLOOD_CC="$(command -v clang)" BLOOD_OFFLINE=1
            ${blood}/libexec/blood/blood build macclean.main -o macclean-core
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            codesign --force --sign - macclean-core
            install -Dm755 macclean-core "$out/bin/macclean-core"
            runHook postInstall
          '';
        };

      mkMacClean =
        { pkgs, blood }:
        let
          core = mkBloodCore { inherit pkgs blood; };
          updaterHelper = pkgs.callPackage updater { inherit blood; };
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
              description = "macOS developer build artifact and package cache cleaner";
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
            install -m755 ${updaterHelper}/lib/libapp_updater.dylib "$appDir/Contents/Frameworks/libapp_updater.dylib"
            ln -s "../Applications/MacClean.app/Contents/MacOS/MacClean" "$out/bin/MacClean"
            ln -s "../Applications/MacClean.app/Contents/MacOS/macclean-core" "$out/bin/macclean-core"

            install -m644 ${./update-ed25519.pub} "$appDir/Contents/Resources/update-ed25519.pub"
            install -m644 ${./Assets/AppIcon.icns} "$appDir/Contents/Resources/AppIcon.icns"

            substitute ${./packaging/macos/Info.plist.in} "$appDir/Contents/Info.plist" \
              --replace-fail "@APP_NAME@" "MacClean" \
              --replace-fail "@BUNDLE_ID@" "com.osbyrne.MacClean" \
              --replace-fail "@APP_VERSION@" "${version}"

            rcodesign sign "$appDir/Contents/Frameworks/libapp_updater.dylib"
            rcodesign sign "$appDir/Contents/MacOS/macclean-core"
            rcodesign sign "$appDir/Contents/MacOS/MacClean"
            rcodesign sign "$appDir"
          '';
    in
    {
      packages = forAllSystems (
        { pkgs, blood, ... }:
        let
          macclean = mkMacClean { inherit pkgs blood; };
        in
        {
          inherit blood macclean;
          default = macclean;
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
          blood,
          ...
        }:
        let
          preCommit = git-hooks.lib.${system}.run {
            src = ./.;
            hooks = {
              nixfmt.enable = true;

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
              pkgs.swift
              pkgs.darwin.sigtool
              pkgs.jq
              pkgs.python3
              pkgs.bun
              pkgs.oxlint
              pkgs.oxfmt
            ]
            ++ preCommit.enabledPackages;

            shellHook = ''
              ${preCommit.shellHook}
              if [ -d blood ]; then
                mkdir -p blood/vendor
                rm -rf blood/vendor/app_updater
                cp -R ${updater}/app_updater blood/vendor/app_updater
                chmod -R u+w blood/vendor/app_updater
              fi
            '';
          };
        }
      );
    };
}
