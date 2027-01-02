#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="MacClean"
BUNDLE_ID="com.osbyrne.MacClean"
APP_VERSION="${VERSION:-0.15.0}"
APP_DIR="$ROOT_DIR/$APP_NAME.app"
INSTALL_DIR="/Applications/$APP_NAME.app"
BLOOD_VERSION="0.0.28"
BLOOD_MACOS_SHA256="67037f4b13d6e8eacfd9f320dac2a02f9f6fe393263bed06d02ba281db2d9ee1"
DO_INSTALL=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --install)
      DO_INSTALL=true
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ "$(uname -sm)" != "Darwin arm64" ]]; then
  echo "Error: MacClean macOS builds target Apple Silicon (Darwin arm64)." >&2
  exit 1
fi

cd "$ROOT_DIR"

# Locate pinned Blood compiler (PATH -> nix -> cached tarball)
BLOOD_BIN="$(command -v blood 2>/dev/null || true)"
if [[ -z "$BLOOD_BIN" ]]; then
  SDK_DIR="$ROOT_DIR/target/blood-$BLOOD_VERSION"
  if [[ ! -x "$SDK_DIR/blood" ]]; then
    mkdir -p "$ROOT_DIR/target"
    TMP_SDK="$(mktemp -d "$ROOT_DIR/target/blood.XXXXXX")"
    ARCHIVE="blood-$BLOOD_VERSION-macos-arm64.tar.gz"
    curl -fsSL "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/$ARCHIVE" -o "$TMP_SDK/$ARCHIVE"
    (cd "$TMP_SDK" && echo "$BLOOD_MACOS_SHA256  $ARCHIVE" | shasum -a 256 -c - && tar -xzf "$ARCHIVE" && rm -f "$ARCHIVE")
    mv "$TMP_SDK" "$SDK_DIR"
  fi
  BLOOD_BIN="$SDK_DIR/blood"
fi

echo "Building $APP_NAME $APP_VERSION (Apple Silicon arm64, Blood)..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Frameworks" "$APP_DIR/Contents/Resources"

cp "$ROOT_DIR/update-ed25519.pub" "$APP_DIR/Contents/Resources/"
if [[ -f "$ROOT_DIR/Assets/AppIcon.icns" ]]; then
  cp "$ROOT_DIR/Assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

# Obtain the versioned app-updater distribution (dylib + portable Blood package).
# Prefer the Nix flake output when Nix is available so MacClean consumes the
# prebuilt distribution contract instead of rebuilding app-updater from source.
# Fall back to scripts/sync-updater.sh + build-library.sh on non-Nix hosts.
if command -v nix >/dev/null 2>&1; then
  UPDATER_DIST="$(nix build --no-link --print-out-paths .#app-updater-dist)"
  UPDATER_MANIFEST="$UPDATER_DIST/share/app-updater/manifest.json"
  UPDATER_LIBRARY_REL="$(/usr/bin/plutil -extract artifacts.library.path raw -o - "$UPDATER_MANIFEST")"
  UPDATER_PORTABLE_REL="$(/usr/bin/plutil -extract artifacts.portable.path raw -o - "$UPDATER_MANIFEST")"
  for rel in "$UPDATER_LIBRARY_REL" "$UPDATER_PORTABLE_REL"; do
    if [[ -z "$rel" || "$rel" == /* || "$rel" == *..* ]]; then
      echo "Error: invalid app-updater manifest path: $rel" >&2
      exit 1
    fi
  done
  cp "$UPDATER_DIST/$UPDATER_LIBRARY_REL" "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"
  chmod u+w "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"
  mkdir -p "$ROOT_DIR/blood/vendor"
  rm -rf "$ROOT_DIR/blood/vendor/app_updater"
  cp -R "$UPDATER_DIST/$UPDATER_PORTABLE_REL" "$ROOT_DIR/blood/vendor/app_updater"
  chmod -R u+w "$ROOT_DIR/blood/vendor/app_updater"
else
  "$ROOT_DIR/scripts/sync-updater.sh"
  UPDATER_REV="$(awk '
    /"updater": \{/ { in_upd=1; next }
    in_upd && /"rev":/ { gsub(/.*"rev": "|".*/, ""); print; exit }
  ' "$ROOT_DIR/flake.lock")"
  UPDATER_DYLIB="$ROOT_DIR/target/libapp_updater-${UPDATER_REV:-local}.dylib"
  if [[ ! -f "$UPDATER_DYLIB" && -n "$UPDATER_REV" ]]; then
    UPDATER_SRC="$ROOT_DIR/target/app-updater-$UPDATER_REV"
    BLOOD_BIN="$BLOOD_BIN" "$UPDATER_SRC/build-library.sh" "$UPDATER_DYLIB"
  fi
  if [[ -f "$UPDATER_DYLIB" ]]; then
    cp "$UPDATER_DYLIB" "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"
    chmod u+w "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"
  fi
fi

# Compile the single Blood binary against the macOS SDK. /usr/bin/clang and
# /usr/bin/xcrun come from Command Line Tools; full Xcode is not required.
# SDKROOT supplies Apple framework headers for the Objective-C FFI bridge
# only. Blood remains the sole application/UI compiler.
(
  unset DEVELOPER_DIR SDKROOT CPATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH OBJC_INCLUDE_PATH LIBRARY_PATH NIX_CFLAGS_COMPILE NIX_LDFLAGS MACOSX_DEPLOYMENT_TARGET CC CXX
  export PATH="$(dirname "$BLOOD_BIN"):/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
  export BLOOD_CC=/usr/bin/clang
  # Use Command Line Tools, never a full Xcode.app, when both are installed.
  export DEVELOPER_DIR=/Library/Developer/CommandLineTools
  CLT_SDK=/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk
  if [[ ! -d "$CLT_SDK" ]]; then
    echo "Error: Apple Command Line Tools SDK not found at $CLT_SDK" >&2
    echo "Install Apple Command Line Tools, then rerun this script." >&2
    exit 1
  fi
  export SDKROOT="$CLT_SDK"

  (cd "$ROOT_DIR/blood" && "$BLOOD_BIN" build macclean.main -o "$APP_DIR/Contents/MacOS/$APP_NAME")
)

chmod +x "$APP_DIR/Contents/MacOS/$APP_NAME"
ln -sf "$APP_NAME" "$APP_DIR/Contents/MacOS/macclean-core"

# Rewrite any accidental /nix/store libiconv references
for bin in \
  "$APP_DIR/Contents/MacOS/$APP_NAME" \
  "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"; do
  if [[ -f "$bin" ]]; then
    iconv="$(otool -L "$bin" | awk '/nix\/store.*libiconv\.2\.dylib/ {print $1}')"
    if [[ -n "$iconv" ]]; then
      install_name_tool -change "$iconv" /usr/lib/libiconv.2.dylib "$bin"
    fi
  fi
done

PLIST_TEMPLATE="$ROOT_DIR/packaging/macos/Info.plist.in"
sed \
  -e "s|@APP_NAME@|$APP_NAME|g" \
  -e "s|@BUNDLE_ID@|$BUNDLE_ID|g" \
  -e "s|@APP_VERSION@|$APP_VERSION|g" \
  "$PLIST_TEMPLATE" > "$APP_DIR/Contents/Info.plist"

SIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
sign_args=(--force --sign "$SIGN_IDENTITY")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  sign_args+=(--options runtime --timestamp)
fi
if [[ -f "$APP_DIR/Contents/Frameworks/libapp_updater.dylib" ]]; then
  codesign "${sign_args[@]}" "$APP_DIR/Contents/Frameworks/libapp_updater.dylib"
fi
codesign "${sign_args[@]}" "$APP_DIR/Contents/MacOS/$APP_NAME"
codesign "${sign_args[@]}" "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

if [[ "$DO_INSTALL" == "true" ]]; then
  echo "Installing to $INSTALL_DIR..."
  rm -rf "$INSTALL_DIR"
  cp -R "$APP_DIR" "$INSTALL_DIR"
  echo "Installed $INSTALL_DIR"
else
  echo "Built $APP_DIR (pass --install to copy to /Applications)"
fi
