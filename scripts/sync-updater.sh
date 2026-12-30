#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
UPDATER_REV="$(awk '
  /"updater": \{/ { in_upd=1; next }
  in_upd && /"rev":/ { gsub(/.*"rev": "|".*/, ""); print; exit }
' "$ROOT_DIR/flake.lock")"

if [[ -z "$UPDATER_REV" ]]; then
  echo "Error: missing locked updater revision in flake.lock" >&2
  exit 1
fi

UPDATER_SRC="$ROOT_DIR/target/app-updater-$UPDATER_REV"
if [[ ! -f "$UPDATER_SRC/package.blood" ]]; then
  mkdir -p "$ROOT_DIR/target"
  TMP_UPD="$(mktemp -d "$ROOT_DIR/target/updater.XXXXXX")"
  trap 'rm -rf "$TMP_UPD"' EXIT
  curl -fsSL "https://github.com/osbyrne/app-updater/archive/$UPDATER_REV.tar.gz" -o "$TMP_UPD/updater.tar.gz"
  tar -xzf "$TMP_UPD/updater.tar.gz" -C "$TMP_UPD"
  rm -f "$TMP_UPD/updater.tar.gz"
  rm -rf "$UPDATER_SRC"
  mv "$TMP_UPD/app-updater-$UPDATER_REV" "$UPDATER_SRC"
  rmdir "$TMP_UPD"
  trap - EXIT
fi

VENDOR_DIR="$ROOT_DIR/blood/vendor/app_updater"
STAMP="$ROOT_DIR/blood/vendor/.updater-rev"
if [[ ! -f "$VENDOR_DIR/package.blood" || "$(cat "$STAMP" 2>/dev/null || true)" != "$UPDATER_REV" ]]; then
  mkdir -p "$ROOT_DIR/blood/vendor"
  rm -rf "$VENDOR_DIR"
  cp -R "$UPDATER_SRC/app_updater" "$VENDOR_DIR"
  printf '%s\n' "$UPDATER_REV" > "$STAMP"
fi
