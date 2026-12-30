#!/usr/bin/env bash
# Verify MacClean's build and CI stay free of Swift and Xcode tooling.
set -euo pipefail

SCRIPT_PATH="${BASH_SOURCE[0]:-$0}"
ROOT_DIR="$(cd "$(dirname "$SCRIPT_PATH")/.." && pwd)"
cd "$ROOT_DIR"

fail() {
  echo "Blood-only check failed: $*" >&2
  exit 1
}

# No Swift/Xcode project or source files are part of the app.
while IFS= read -r path; do
  case "$path" in
    *.swift | *.xcodeproj | *.xcworkspace | *.xcassets | *.storyboard | *.xib | Package.swift | Package.resolved | project.pbxproj)
      fail "unexpected Swift/Xcode file: $path"
      ;;
  esac
done < <(git ls-files)

# Swift/Xcode references in build/CI config must never be required to build/run.
# Apple SDK paths (xcrun, SDKROOT) are fine: they're used for clang/ObjC only.
# Strip shell/Nix/YAML comments before scanning so the policy comments in
# these files can mention forbidden tools without tripping the guard.
scan_config() {
  sed -E 's/^[[:space:]]*#.*$//; s/[[:space:]]#.*$//' "$1"
}
for f in flake.nix nix/blood.nix .github/workflows/ci.yml .github/workflows/release.yml scripts/build-app.sh scripts/sync-updater.sh; do
  if scan_config "$f" | grep -n -i -E '(^|[^[:alnum:]_])(swiftc|xcodebuild|xcode-select|sourcekit|SwiftUI)([^[:alnum:]_]|$)|Xcode\.app|\.xcodeproj|\.xcworkspace'; then
    fail "Swift/Xcode build tooling referenced by $f"
  fi
done

# The app must be built only from Blood and the small Objective-C bridge.
if find blood -path 'blood/vendor' -prune -o -path 'blood/.blood' -prune -o \
  -type f \( -name '*.swift' -o -name '*.xcodeproj' -o -name '*.xcworkspace' \) -print | grep -q .; then
  fail "Swift/Xcode source found under blood/"
fi

# The UI must use Blood pkg/ui, not a Swift UI framework.
if ! grep -q 'name: "ui"' blood/package.blood; then
  fail "blood/package.blood does not depend on pkg/ui"
fi
if ! grep -q 'Dep { name: "ui\.app"' blood/package.blood; then
  fail "blood/package.blood does not depend on ui.app"
fi
if ! grep -q 'Dep { name: "ui\.desktop"' blood/package.blood; then
  fail "blood/package.blood does not depend on ui.desktop"
fi

# Runtime artifacts must not link libswift* or Xcode toolchain libraries.
if [[ -d MacClean.app ]]; then
  if otool -L MacClean.app/Contents/MacOS/MacClean | grep -E -i 'libswift|/Swift/|Xcode\.app|CommandLineTools'; then
    fail "MacClean binary links Swift or Xcode toolchain libraries"
  else
    :
  fi
fi

echo "Blood-only check passed: no Swift sources or Xcode build dependencies."
