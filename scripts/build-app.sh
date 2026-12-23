#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="MacClean"
BUNDLE_ID="com.osbyrne.MacClean"
APP_VERSION="${VERSION:-0.6.2}"
APP_DIR="$ROOT_DIR/$APP_NAME.app"
INSTALL_DIR="/Applications/$APP_NAME.app"
TARGET_TRIPLE="${TARGET:-}"
DO_INSTALL=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --install)
      DO_INSTALL=true
      shift
      ;;
    --target)
      TARGET_TRIPLE="${2:?Missing target triple after --target}"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

echo "Building $APP_NAME (release${TARGET_TRIPLE:+, target=$TARGET_TRIPLE})..."
cd "$ROOT_DIR"

if [[ -n "${BIN_PATH:-}" && -x "${BIN_PATH}" ]]; then
  echo "Using prebuilt binary at $BIN_PATH"
elif [[ -n "$TARGET_TRIPLE" ]]; then
  cargo build --release --locked --target "$TARGET_TRIPLE"
  BIN_PATH="$ROOT_DIR/target/$TARGET_TRIPLE/release/$APP_NAME"
else
  cargo build --release --locked
  BIN_PATH="$ROOT_DIR/target/release/$APP_NAME"
fi

if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: built binary not found at $BIN_PATH" >&2
  exit 1
fi

echo "Creating $APP_DIR..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT_DIR/update-ed25519.pub" "$APP_DIR/Contents/Resources/"
cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/$APP_NAME"
chmod +x "$APP_DIR/Contents/MacOS/$APP_NAME"

if [[ -f "$ROOT_DIR/Assets/AppIcon.icns" ]]; then
  cp "$ROOT_DIR/Assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

PLIST_TEMPLATE="$ROOT_DIR/packaging/macos/Info.plist.in"
if [[ ! -f "$PLIST_TEMPLATE" ]]; then
  echo "Error: Info.plist template not found at $PLIST_TEMPLATE" >&2
  exit 1
fi

sed \
  -e "s|@APP_NAME@|$APP_NAME|g" \
  -e "s|@BUNDLE_ID@|$BUNDLE_ID|g" \
  -e "s|@APP_VERSION@|$APP_VERSION|g" \
  "$PLIST_TEMPLATE" > "$APP_DIR/Contents/Info.plist"

SIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  codesign --force --deep --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP_DIR"
else
  codesign --force --deep --sign "$SIGN_IDENTITY" "$APP_DIR"
fi

if [[ "$DO_INSTALL" == "true" ]]; then
  echo "Installing to $INSTALL_DIR..."
  rm -rf "$INSTALL_DIR"
  cp -R "$APP_DIR" "$INSTALL_DIR"
  echo "Installed $INSTALL_DIR"
else
  echo "Built $APP_DIR (pass --install to copy to /Applications)"
fi
