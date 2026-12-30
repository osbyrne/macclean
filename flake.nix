{
  description = "MacClean — macOS developer build artifact & cache cleaner written entirely in Blood";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    updater = {
      url = "github:osbyrne/app-updater";
      inputs.nixpkgs.follows = "nixpkgs";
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
      version = "0.13.2";
      supportedSystems = [ "aarch64-darwin" ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          let
            pkgs = import nixpkgs { inherit system; };
            blood = pkgs.callPackage ./nix/blood.nix { };
            updaterDist = updater.packages.${system}.app-updater-dist;
          in
          f {
            inherit
              system
              pkgs
              blood
              updaterDist
              ;
          }
        );

      bloodSrc =
        pkgs:
        pkgs.lib.cleanSourceWith {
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

      mkBloodDeps =
        {
          pkgs,
          blood,
          updaterDist,
        }:
        pkgs.stdenvNoCC.mkDerivation {
          pname = "macclean-blood-deps";
          inherit version;
          src = bloodSrc pkgs;
          nativeBuildInputs = [
            pkgs.git
            pkgs.cacert
          ];
          outputHashMode = "recursive";
          outputHashAlgo = "sha256";
          outputHash = "sha256-/C2zGlFJJKfLuqaubhRhoV2P4exilfMdBbA3MZAJQJc=";

          buildPhase = ''
            mkdir -p vendor
            cp -R ${updaterDist}/share/app-updater/blood/app_updater vendor/app_updater
            chmod -R u+w vendor/app_updater
            export HOME="$TMPDIR"
            export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
            export BLOOD_PKG_CACHE="$out"
            mkdir -p "$out"
            ${blood}/libexec/blood/blood pkg fetch
            rm -rf "$out/git" "$out/ffi-symbols"
          '';

          dontInstall = true;
          dontFixup = true;
        };

      mkBloodApp =
        {
          pkgs,
          blood,
          updaterDist,
        }:
        let
          deps = mkBloodDeps {
            inherit pkgs blood updaterDist;
          };
        in
        pkgs.stdenv.mkDerivation {
          pname = "macclean-bin";
          inherit version;
          src = bloodSrc pkgs;

          nativeBuildInputs = [
            pkgs.darwin.sigtool
            pkgs.python3
          ];

          # `pkgs.stdenv` supplies clang for the Objective-C FFI bridge and
          # sigtool supplies codesign. No Swift compiler or Swift runtime
          # belongs in the build closure.
          disallowedReferences = [
            pkgs.swift
            pkgs.swiftPackages.swift
          ];

          dontFixup = true;

          buildPhase = ''
            runHook preBuild
            mkdir -p vendor
            cp -R ${updaterDist}/share/app-updater/blood/app_updater vendor/app_updater
            chmod -R u+w vendor/app_updater
            export HOME="$TMPDIR"
            export BLOOD_CC="$(command -v clang)"
            export BLOOD_OFFLINE=1

            # Materialize the verified Blood packages from the fixed-output cache as local
            # workspace members inside the Nix sandbox so Blood's external-package FFI
            # header-prefix check does not reject /nix/store Apple SDK and clang headers.
            python3 - "${deps}" <<'PY'
            import os, re, shutil, sys

            deps_dir = sys.argv[1]
            lock = open("package.lock", "r", encoding="utf-8").read()
            entries = re.findall(
                r'LockedDep\s*\{[^}]*?name:\s*"([^"]+)"[^}]*?hash:\s*"blake3:([0-9a-f]+)"',
                lock,
                re.S,
            )
            assert entries, "No LockedDep entries found in package.lock"
            os.makedirs("vendor/nix-blood", exist_ok=True)
            member_paths = []
            for name, digest in entries:
                dst = os.path.join("vendor/nix-blood", name)
                shutil.copytree(os.path.join(deps_dir, digest), dst)
                member_paths.append(dst)

            # Rewrite direct .Blood deps in root package.blood to workspace member deps
            pkg = open("package.blood", "r", encoding="utf-8").read()
            pkg = re.sub(r',\s*source:\s*\.Blood', "", pkg)
            pkg = re.sub(r',\s*allow_callbacks:\s*\[[^\]]*\]', "", pkg)
            open("package.blood", "w", encoding="utf-8").write(pkg)

            # Add all materialized packages to workspace.blood
            members = ['"."', '"vendor/app_updater"'] + [f'"{p}"' for p in member_paths]
            open("workspace.blood", "w", encoding="utf-8").write(
                f"Workspace {{ members: [{', '.join(members)}] }}\n"
            )
            os.remove("package.lock")
            PY

            ${blood}/libexec/blood/blood build macclean.main -o MacClean
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            codesign --force --sign - MacClean
            install -Dm755 MacClean "$out/bin/MacClean"
            runHook postInstall
          '';
        };

      mkMacClean =
        {
          pkgs,
          blood,
          updaterDist,
        }:
        let
          appBin = mkBloodApp {
            inherit pkgs blood updaterDist;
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

            install -m755 ${appBin}/bin/MacClean "$appDir/Contents/MacOS/MacClean"
            ln -s "MacClean" "$appDir/Contents/MacOS/macclean-core"
            install -m755 ${updaterDist}/lib/libapp_updater.dylib "$appDir/Contents/Frameworks/libapp_updater.dylib"
            ln -s "../Applications/MacClean.app/Contents/MacOS/MacClean" "$out/bin/MacClean"
            ln -s "../Applications/MacClean.app/Contents/MacOS/MacClean" "$out/bin/macclean-core"

            install -m644 ${./update-ed25519.pub} "$appDir/Contents/Resources/update-ed25519.pub"
            install -m644 ${./Assets/AppIcon.icns} "$appDir/Contents/Resources/AppIcon.icns"

            substitute ${./packaging/macos/Info.plist.in} "$appDir/Contents/Info.plist" \
              --replace-fail "@APP_NAME@" "MacClean" \
              --replace-fail "@BUNDLE_ID@" "com.osbyrne.MacClean" \
              --replace-fail "@APP_VERSION@" "${version}"

            rcodesign sign "$appDir/Contents/Frameworks/libapp_updater.dylib"
            rcodesign sign "$appDir/Contents/MacOS/MacClean"
            rcodesign sign "$appDir"
          '';
    in
    {
      packages = forAllSystems (
        {
          pkgs,
          blood,
          updaterDist,
          ...
        }:
        let
          macclean = mkMacClean {
            inherit pkgs blood updaterDist;
          };
        in
        {
          inherit blood macclean;
          app-updater-dist = updaterDist;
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
          updaterDist,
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
                cp -R ${updaterDist}/share/app-updater/blood/app_updater blood/vendor/app_updater
                chmod -R u+w blood/vendor/app_updater
              fi
            '';
          };
        }
      );
    };
}
