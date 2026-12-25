{
  lib,
  stdenv,
  fetchurl,
  autoPatchelfHook ? null,
  zlib ? null,
}:
let
  version = "0.0.22";
  system = stdenv.hostPlatform.system;
  sources = {
    "aarch64-darwin" = {
      archive = "blood-${version}-macos-arm64.tar.gz";
      sha256 = "c25990eff1787df0a1be04a66173f5f46c32d0c9c90766ec3b28a70d6f17d5c4";
    };
    "x86_64-linux" = {
      archive = "blood-${version}-linux-x86_64.tar.gz";
      sha256 = "f2189452575967f00d754e8a9c67dc6a915f9d8e8110b65514dcf52547e20b7b";
    };
    "aarch64-linux" = {
      archive = "blood-${version}-linux-arm64.tar.gz";
      sha256 = "2a40114ff137097ea3910351f8859762712af567d5d4387ccf92ed15071da468";
    };
  };
  spec = sources.${system} or (throw "Unsupported system for blood toolchain: ${system}");
in
stdenv.mkDerivation {
  pname = "blood";
  inherit version;

  src = fetchurl {
    url = "https://github.com/anomalyco/blood/releases/download/v${version}/${spec.archive}";
    inherit (spec) sha256;
  };

  sourceRoot = ".";
  nativeBuildInputs = lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];
  buildInputs = lib.optionals stdenv.hostPlatform.isLinux [
    stdenv.cc.cc.lib
    zlib
  ];
  dontFixup = stdenv.hostPlatform.isDarwin;

  installPhase = ''
    runHook preInstall

    mkdir -p "$out/libexec/blood" "$out/bin"
    cp -R blood blood-dev share std-store "$out/libexec/blood/"
    chmod +x "$out/libexec/blood/blood" "$out/libexec/blood/blood-dev"
  ''
  + lib.optionalString stdenv.hostPlatform.isDarwin ''
    # Blood's external-package FFI compiler rejects Nix store headers when
    # Nix devShells export SDKROOT/DEVELOPER_DIR. Clean those variables outside
    # Nix sandboxes so `blood test` and `blood build` work directly in direnv.
    cat > "$out/bin/blood" <<EOF
    #!/bin/sh
    set -eu
    if [ -z "\''${IN_NIX_BUILD:-}" ] && [ -z "\''${BLOOD_USE_NIX_CC:-}" ]; then
      unset DEVELOPER_DIR SDKROOT CPATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH OBJC_INCLUDE_PATH LIBRARY_PATH NIX_CFLAGS_COMPILE NIX_LDFLAGS MACOSX_DEPLOYMENT_TARGET CC CXX
      export PATH="/usr/bin:/bin:/usr/sbin:/sbin:\$PATH"
      export BLOOD_CC="/usr/bin/clang"
      if [ -x /usr/bin/xcrun ]; then
        export SDKROOT="\$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"
      fi
    fi
    exec "$out/libexec/blood/blood" "\$@"
    EOF
    chmod +x "$out/bin/blood"
  ''
  + lib.optionalString stdenv.hostPlatform.isLinux ''
    ln -s "$out/libexec/blood/blood" "$out/bin/blood"
  ''
  + ''
    ln -s "$out/libexec/blood/blood-dev" "$out/bin/blood-dev"

    runHook postInstall
  '';

  meta = {
    description = "Blood compiler toolchain (pinned prebuilt release)";
    homepage = "https://github.com/anomalyco/blood";
    mainProgram = "blood";
    platforms = [
      "aarch64-darwin"
      "x86_64-linux"
      "aarch64-linux"
    ];
  };
}
