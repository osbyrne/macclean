{
  stdenv,
  fetchurl,
}:
let
  version = "0.0.28";
in
stdenv.mkDerivation {
  pname = "blood";
  inherit version;

  src = fetchurl {
    url = "https://github.com/anomalyco/blood/releases/download/v${version}/blood-${version}-macos-arm64.tar.gz";
    sha256 = "67037f4b13d6e8eacfd9f320dac2a02f9f6fe393263bed06d02ba281db2d9ee1";
  };

  sourceRoot = ".";
  dontFixup = true;

  installPhase = ''
    runHook preInstall

    mkdir -p "$out/libexec/blood" "$out/bin"
    cp -R blood blood-dev share std-store "$out/libexec/blood/"
    chmod +x "$out/libexec/blood/blood" "$out/libexec/blood/blood-dev"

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
      # Use Command Line Tools, never a full Xcode.app, when both are installed.
      export DEVELOPER_DIR=/Library/Developer/CommandLineTools
      if [ -d /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk ]; then
        export SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk
      elif [ -x /usr/bin/xcrun ]; then
        export SDKROOT="\$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"
      fi
    fi
    exec "$out/libexec/blood/blood" "\$@"
    EOF
    chmod +x "$out/bin/blood"
    ln -s "$out/libexec/blood/blood-dev" "$out/bin/blood-dev"

    runHook postInstall
  '';

  meta = {
    description = "Blood compiler toolchain (pinned prebuilt release)";
    homepage = "https://github.com/anomalyco/blood";
    mainProgram = "blood";
    platforms = [ "aarch64-darwin" ];
  };
}
