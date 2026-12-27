# MacClean

A cross-platform desktop utility built on a shared headless **Blood** core with native platform UIs: **SwiftUI** on macOS (Apple Silicon), **Rust + GTK4 + libadwaita** on Linux, and **WinUI 3** on Windows. Review and clean stale developer build artifacts and package manager caches across **macOS**, **Windows**, and **Linux** (including **Flatpak** and **NixOS**) with full visibility before anything is deleted.

![MacClean Screenshot](Assets/screenshot.png)

## Architecture

- **Common Core (`blood/`, compiled as `macclean-core`)**: written in **Blood** with a minimal Objective-C ARC bridge on macOS (`blood/mac/macos_bridge.m`). Owns repository scanning, APFS copy-on-write clone sizing, direct deletion, opt-in Cargo auto-clean, system package cache detection, background scheduling (`launchd` / `systemd` / Task Scheduler), update checks, and CLI commands (`scan`, `clean`, `autoclean`, `check`, `--worker`).
- **macOS (`macos/`)**: native **SwiftUI + AppKit** desktop app communicating with sibling `macclean-core --worker` over NDJSON inside `MacClean.app/Contents/MacOS/`.
- **Linux (`linux/`)**: native **Rust + GTK4 + libadwaita** desktop app communicating with sibling `macclean-core --worker` over NDJSON.
- **Windows (`windows/`)**: native **WinUI 3** (Windows App SDK / .NET 8) desktop app communicating with sibling `macclean-core.exe --worker` over NDJSON.

## Features

- **Recursive dropdown tree**: Inspect and select at any level (all targets, category, repository, or individual artifact directory) with tri-state checkboxes.
- **Per-ecosystem age thresholds**: Automatically selects stale artifacts while leaving active projects untouched:
  - **JS / Bun**: `node_modules`, `.next`, `.turbo` (default: 7 days)
  - **Rust**: `target` (default: 30 days, measured from the newest activity inside `target/`)
  - **Blood** builds in `.blood/store-main` beside `package.blood` become stale after 14 days. Package downloads and project files stay in place.
  - **Android**: `.gradle`, `build`, `app/build`, `.cxx` (default: 14 days)
  - **Swift**: `.build` (default: 14 days)
  - **Python**: `.venv`, `venv`, `__pycache__` (default: 14 days)
- MacClean identifies **old Cargo builds** by checking Cargo’s cache tag, fingerprints and dependency folders when the parent manifest is gone. It lists `target/debug` and `target/release` separately and leaves other contents of `target` alone. These profiles are ineligible for automatic Cargo cleanup.
- The app and default `scan` also inspect linked **T3 and Codex worktrees** under `~/.t3/worktrees` and `~/.codex/worktrees`. Newly discovered worktree artifacts start unchecked. MacClean respects exclusions on the worktree and its main repository. Use `scan --all` to see recent artifacts. Explicit `--root` scans, command-line cleanup and scheduled cleanup stay within the specified or watched folders.
- **Opt-in automatic Cargo cleanup**: On a configurable interval (weekly by default), MacClean deletes only stale Cargo `target/` directories, never other ecosystems. Preview or run it manually with `MacClean autoclean --dry-run` / `MacClean autoclean --yes`.
- **Cross-platform system & package manager cleanup**:
  - **All platforms**: Bun global cache, Cargo registry cache & extracted sources, npm / pnpm / Yarn caches, Gradle & Maven caches, uv / pip / Poetry caches, Go build & module caches, Playwright browsers, HuggingFace model cache, Ollama models, and Docker / OrbStack prune.
  - **Developer caches** include Blood compiler objects in `~/.cache/blood/objs`, npm command packages in `~/.npm/_npx` on Unix, and the current macOS user's Clang module cache.
  - MacClean estimates **Nix store garbage** by measuring the paths listed by `nix-store --gc --print-dead`. Selecting this item runs `nix-store --gc`, which preserves profile generations. Generation pruning is a separate action. On macOS, the estimate excludes shared APFS extents and files with hard links outside each measured directory. Space reclaimed can differ if you remove several copies or other processes write to disk.
  - **macOS**: Xcode `DerivedData`, Simulators & caches, Archives, CocoaPods cache, Homebrew (`brew cleanup --prune=all`), Nix garbage collection, and `nix store optimise`.
  - **Linux**: Homebrew (Linuxbrew), Nix garbage collection, `nix store optimise`, and Flatpak unused runtimes.
  - **Windows**: Scoop download cache.
- **Full visibility before deletion**: Developer cleanup targets build artifacts and package caches, with a confirmation list before deleting directly. Pin a repo to prevent automatic selection, or choose **Never clean** to write an empty `.noclean` marker file at the repo root after confirmation.

## Mac cleanup

Open **Mac cleanup** in the macOS toolbar. Use the filter to find an app or category. **Review selection** shows the path and action for every item. The selection includes checked items hidden by a filter.

- **Review** covers browser and app caches, offline website data, opened Mail attachment copies, app leftovers, logs, installers, temporary files, downloaded wallpapers, and developer tools. Most additions start unchecked. Check possible leftovers carefully because an app on a disconnected drive can appear uninstalled.
- **Previous Codex versions** lists old CLI and app-server packages separately. MacClean checks the current link, update marker, installer lock, manifest and open files. These versions may be useful for rollback. Sessions, plugins and worktrees are outside this rule.
- **Exclusions** accepts files, folders and absolute paths with wildcards. For example, `~/Library/Caches/com.example.*` protects matching folders and their contents. An excluded child also protects a selected parent directory. A `.noclean` marker protects a folder and its descendants.
- **History** records the latest 500 results on this Mac, including paths and skipped items. Clear it from the History tab.
- **System** offers opt-in iCloud Drive download removal, simulator cleanup, Time Machine snapshot removal, emptying Trash and erasing unified logs. These actions have separate controls. Measuring managed storage leaves backups, live macOS installation data and other managed files in place.

MacClean checks selected items again before removal. You can quit a running app from its row and rescan. MacClean reopens apps it quit when cleanup finishes or the sheet closes. Save your work first. Active helpers, changing files and permissions can still prevent cleanup. The access indicator probes a protected location. It cannot guarantee access to every directory.

The default action moves files to Trash. Space may only become available after emptying Trash. **System** can enable permanent deletion for eligible user files. This preference persists. Sensitive review items and system files still use Trash. Finder may request authorization. Emptying a large log clears its contents permanently. Removing an iCloud download uses the macOS eviction API only after verifying upload and sync status.

The main developer cleanup still deletes directly. Mac cleanup exclusions and removal preferences apply only to this sheet. Scheduled cleanup and the CLI are unchanged.

Run the macOS fixtures with `swiftc macos/MacCleanup*.swift scripts/test-mac-cleanup.swift -o /tmp/macclean-fixtures && /tmp/macclean-fixtures`.

## Install

Prebuilt releases are published on [GitHub Releases](https://github.com/osbyrne/macclean/releases/latest):

- **macOS (Apple Silicon)**: Download `MacClean-<version>.dmg` and drag **MacClean** to Applications.
- **Windows**: Download and run `MacClean-<version>-x86_64.msi`.
- **Linux (Flatpak)**: Download `MacClean-<version>-x86_64.flatpak` and install:
  ```sh
  flatpak install --user MacClean-<version>-x86_64.flatpak
  ```
- **Nix App Store on macOS**: The store prefers `default-bin`, which downloads the signed GitHub release for your architecture and verifies its SHA-256 digest. Run it directly with `nix run github:osbyrne/macclean#default-bin`. The `macclean` output remains available for source builds.
- **NixOS / Nix**: Run directly or add this flake to your NixOS configuration:
  ```sh
  nix run github:osbyrne/macclean
  ```
  Or in your NixOS `flake.nix`:
  ```nix
  inputs.macclean.url = "github:osbyrne/macclean";
  # Then add `inputs.macclean.packages.${pkgs.system}.default` to `environment.systemPackages`,
  # or use `inputs.macclean.overlays.default` for `pkgs.macclean`.
  ```

### Updating MacClean

The Blood core uses the portable [app_updater](https://github.com/osbyrne/app-updater) package. For offline builds, copy its `app_updater/` directory into `blood/vendor/app_updater/` from the exact updater revision in `flake.lock`. Pin the release signing action to that revision too.

The GUI sends its process ID and the approved release version. On macOS the bundled library verifies a signed DMG and waits for the GUI to quit before swapping and reopening the app. Windows checks the MSI signature, upgrade code, version and GitHub asset digest and starts a user-session waiter. It reopens MacClean only on Windows Installer success. Flatpak and Nix keep control of their installations.

### Updating MacClean with Nix

MacClean leaves installation to Nix. The update dialog checks the running executable against Nix App Store links and active profile entries. It also checks direct GitHub inputs in the lock files under `/etc/nix-darwin`, `/etc/nixos`, and the user’s `nix-darwin` and `home-manager` configuration directories.

- Choose **Open Nix App Store** in the update dialog, check for updates and click Update next to MacClean.
- For a profile, use the installed entry name, for example `nix profile upgrade default-bin`. Launching through a custom profile path lets MacClean include `--profile`.
- For a declarative flake, run `nix flake update macclean` in the configuration directory, substituting your input name, then rebuild and switch.

If the same store output belongs to multiple installations or the configuration lives elsewhere, MacClean can show general guidance without a copyable command.

## Development

The Blood toolchain, Rust toolchain (for the Linux GTK4 UI), and platform dependencies are pinned with Nix in `flake.nix`, `nix/blood.nix`, and `flake.lock`.

```bash
# Enter the pinned dev shell
nix develop

# Check and test the shared Blood core
(cd blood && blood check && blood test)

# Build the macOS Apple Silicon .app bundle (Blood core + SwiftUI + libmac_app_updater.dylib)
./scripts/build-app.sh
open --env MACCLEAN_INSTALL_CHANNEL=dev ./MacClean.app

# Use ./scripts/build-app.sh --install only for a standalone copy in /Applications.

# Lint, test, and run the Linux Rust GTK4 + libadwaita UI
(cd linux && cargo fmt --all -- --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked)

# Build the Windows WinUI 3 UI (on Windows with Blood + .NET 8 SDK)
(cd blood && blood build macclean.main -o ../target/macclean-core.exe)
dotnet build windows/MacClean.WinUI.csproj -c Release -p:Platform=x64

# Verify the Nix flake build
nix flake check
```

## Website

The landing page uses Bun, TypeScript, Effect and StyleX. From the repository root, run

```sh
cd docs
bun install --frozen-lockfile
bun run dev
```

Open the URL printed by Bun. Run `bun test` to check selection behavior and
`bun run build` to type-check and bundle the site. Serve `docs/dist/` as the
static web root in production.

Edit `docs/styles.ts` for styles and `docs/template.html` for markup. Run
`bun generate.ts` from `docs/` after changes while the dev server is running.
StyleX generates the stylesheet and class names before the page is served.

### Production deployment

Every push to `trunk` runs [Deploy website](.github/workflows/website.yml).
The workflow tests and builds the site, deploys the static assets with
[Alchemy](docs/alchemy.run.ts), then compares the published files at
https://macclean.osbyrne.workers.dev with the build. To retry, run the workflow
manually on `trunk`.

The [credentials stack](docs/stacks/github.ts) provisions the Actions secret
`CLOUDFLARE_API_TOKEN` and variable `CLOUDFLARE_ACCOUNT_ID`. The token has
Workers Scripts Write across the account. Only deploy trusted changes.
Each CI runner uses local state and adopts the named Worker. The credentials
stack and local deployments use Cloudflare state.

To provision credentials from a trusted machine with the personal Alchemy
profile and GitHub CLI signed in, run from `docs/`

```sh
GITHUB_TOKEN="$(gh auth token)" bun alchemy deploy --config stacks/github.ts --profile osbyrne --stage prod --yes
```

For manual recovery from `docs/`, run `bun run deploy --profile osbyrne --adopt`
and then `bun verify.ts`.

The site also rebuilds after a successful Release workflow or a manual
GitHub release change. The build reads GitHub's latest published release and
embeds its tag, platform installer URLs (macOS `.dmg`, Windows `.msi`, and
Linux `.flatpak`), and SHA-256 checksum links together. The browser auto-detects
the visitor's OS, checks again on page load and when the tab becomes visible,
and links to all platforms (macOS, Windows, Linux Flatpak, and Nix). If
that check fails, the built values remain in place. If a platform installer is
missing, its button opens the latest release page.


### Updating the prebuilt macOS package

The release workflow downloads both published DMGs, checks them against the build checksums, and commits the version and hashes to `packaging/macos/prebuilt.nix` on trunk. Nix App Store picks up the new version on its next update check. To retry locally, download both images and their checksum files and run `python3 scripts/pin-macos-release.py vX.Y.Z <download-directory>` with Python 3.11 or newer.
