# MacClean

A native macOS SwiftUI utility for reviewing and cleaning stale developer build artifacts and package manager caches with full visibility before anything is deleted.

![MacClean Screenshot](Assets/screenshot.png)

## Features

- **Recursive dropdown tree**: Inspect and select at any level (all targets, category, repository, or individual artifact directory) with tri-state checkboxes.
- **Per-ecosystem age thresholds**: Automatically selects stale artifacts while leaving active projects untouched:
  - **JS / Bun**: `node_modules`, `.next`, `.turbo` (default: 7 days)
  - **Rust**: `target` (default: 30 days)
  - **Android**: `.gradle`, `build`, `app/build`, `.cxx` (default: 14 days)
  - **Swift**: `.build` (default: 14 days)
  - **Python**: `.venv`, `venv`, `__pycache__` (default: 14 days)
- **System & package managers**: Clean Bun global cache (`~/.bun/install/cache`), Xcode `DerivedData`, Homebrew (`brew cleanup --prune=all`), Nix garbage collection (`nix-collect-garbage`), and `nix store optimise`.
- **Safe by default**: Uses **Move to Trash** by default (with an option for permanent deletion), and logs every cleanup. Pin a repo to prevent automatic selection. Hover over a repo and choose **Never clean this repo** to add an empty `.noclean` file at its root after confirmation. Scans skip marked repos until you remove the file and rescan.

## Build & Install

```bash
# Run in development
swift run

# Run unit tests
swift test

# Build release .app bundle and install to /Applications/MacClean.app
./scripts/build-app.sh --install
```

## Website

The landing page uses Bun, TypeScript and Effect. From the repository root, run

```sh
cd docs
bun install --frozen-lockfile
bun run dev
```

Open the URL printed by Bun. Run `bun test` to check selection behavior and
`bun run build` to type-check and bundle the site. Serve `docs/dist/` as the
static web root in production.
