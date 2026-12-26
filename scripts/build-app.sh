#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="MacClean"
BUNDLE_ID="com.osbyrne.MacClean"
APP_VERSION="${VERSION:-0.10.0}"
APP_DIR="$ROOT_DIR/$APP_NAME.app"
INSTALL_DIR="/Applications/$APP_NAME.app"
BLOOD_VERSION="0.0.22"
BLOOD_MACOS_SHA256="c25990eff1787df0a1be04a66173f5f46c32d0c9c90766ec3b28a70d6f17d5c4"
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

CARGO_BIN="$(command -v cargo 2>/dev/null || true)"

echo "Building $APP_NAME $APP_VERSION (Apple Silicon arm64, Blood core + SwiftUI)..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Frameworks" "$APP_DIR/Contents/Resources"

cp "$ROOT_DIR/update-ed25519.pub" "$APP_DIR/Contents/Resources/"
if [[ -f "$ROOT_DIR/Assets/AppIcon.icns" ]]; then
  cp "$ROOT_DIR/Assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

# Bundle libmac_app_updater.dylib when cargo is available (or reuse cached build)
UPDATER_REV="$(awk '
  /"updater": \{/ { in_upd=1; next }
  in_upd && /"rev":/ { gsub(/.*"rev": "|".*/, ""); print; exit }
' "$ROOT_DIR/flake.lock")"
UPDATER_DYLIB="$ROOT_DIR/target/libmac_app_updater-${UPDATER_REV:-local}.dylib"
if [[ ! -f "$UPDATER_DYLIB" && -n "$UPDATER_REV" && -n "$CARGO_BIN" ]]; then
  UPDATER_SRC="$ROOT_DIR/target/mac-app-updater-$UPDATER_REV"
  if [[ ! -f "$UPDATER_SRC/Cargo.toml" ]]; then
    mkdir -p "$ROOT_DIR/target"
    TMP_UPD="$(mktemp -d "$ROOT_DIR/target/updater.XXXXXX")"
    curl -fsSL "https://github.com/osbyrne/mac-app-updater/archive/$UPDATER_REV.tar.gz" -o "$TMP_UPD/updater.tar.gz"
    tar -xzf "$TMP_UPD/updater.tar.gz" -C "$TMP_UPD"
    rm -f "$TMP_UPD/updater.tar.gz"
    mv "$TMP_UPD/mac-app-updater-$UPDATER_REV" "$UPDATER_SRC"
    rmdir "$TMP_UPD"
  fi
  (cd "$UPDATER_SRC" && "$CARGO_BIN" build --locked --release --lib --target-dir "$ROOT_DIR/target/mac-app-updater-build")
  if [[ -f "$ROOT_DIR/target/mac-app-updater-build/release/libmac_app_updater.dylib" ]]; then
    cp "$ROOT_DIR/target/mac-app-updater-build/release/libmac_app_updater.dylib" "$UPDATER_DYLIB"
  fi
fi
if [[ -f "$UPDATER_DYLIB" ]]; then
  cp "$UPDATER_DYLIB" "$APP_DIR/Contents/Frameworks/libmac_app_updater.dylib"
  chmod u+w "$APP_DIR/Contents/Frameworks/libmac_app_updater.dylib"
fi

# Compile Blood core & SwiftUI shell against Apple SDK
(
  unset DEVELOPER_DIR SDKROOT CPATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH OBJC_INCLUDE_PATH LIBRARY_PATH NIX_CFLAGS_COMPILE NIX_LDFLAGS MACOSX_DEPLOYMENT_TARGET CC CXX
  export PATH="$(dirname "$BLOOD_BIN"):/usr/bin:/bin:/usr/sbin:/sbin:$PATH"
  export BLOOD_CC=/usr/bin/clang
  export SDKROOT="$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"

  (cd "$ROOT_DIR/blood" && "$BLOOD_BIN" build macclean.main -o "$APP_DIR/Contents/MacOS/macclean-core")

  /usr/bin/swiftc \
    -O \
    -whole-module-optimization \
    -parse-as-library \
    -target arm64-apple-macosx14.0 \
    -sdk "$SDKROOT" \
    -framework SwiftUI \
    -framework AppKit \
    -framework Foundation \
    "$ROOT_DIR"/macos/*.swift \
    -o "$APP_DIR/Contents/MacOS/$APP_NAME"
)

chmod +x "$APP_DIR/Contents/MacOS/macclean-core" "$APP_DIR/Contents/MacOS/$APP_NAME"

# Rewrite any accidental /nix/store libiconv references
for bin in \
  "$APP_DIR/Contents/MacOS/macclean-core" \
  "$APP_DIR/Contents/MacOS/$APP_NAME" \
  "$APP_DIR/Contents/Frameworks/libmac_app_updater.dylib"; do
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
if [[ -f "$APP_DIR/Contents/Frameworks/libmac_app_updater.dylib" ]]; then
  codesign "${sign_args[@]}" "$APP_DIR/Contents/Frameworks/libmac_app_updater.dylib"
fi
codesign "${sign_args[@]}" "$APP_DIR/Contents/MacOS/macclean-core"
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
