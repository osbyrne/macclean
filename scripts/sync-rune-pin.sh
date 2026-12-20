#!/usr/bin/env bash
# Syncs the pinned anomalyco/rune revision from flake.lock into Cargo.toml and Cargo.lock.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

REV="$(jq -r '.nodes.rune.locked.rev' flake.lock)"
if [[ -z "$REV" || "$REV" == "null" ]]; then
  echo "Error: could not read nodes.rune.locked.rev from flake.lock" >&2
  exit 1
fi

echo "Pinning Cargo.toml to Nix-locked Rune rev: $REV"
python3 - "$REV" <<'PY'
import re, sys
rev = sys.argv[1]
with open("Cargo.toml", "r", encoding="utf-8") as f:
    text = f.read()
updated = re.sub(
    r'(git\s*=\s*"https://github\.com/anomalyco/rune",\s*rev\s*=\s*")[0-9a-f]{40}(")',
    rf'\g<1>{rev}\g<2>',
    text,
)
with open("Cargo.toml", "w", encoding="utf-8") as f:
    f.write(updated)
PY

echo "Refreshing Cargo.lock..."
cargo update -p rune -p rune-kit
echo "Done. Cargo.toml and Cargo.lock now match flake.lock ($REV)."
