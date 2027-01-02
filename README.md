# MacClean

A native **macOS (Apple Silicon)** desktop utility written entirely in **Blood** (using Blood's GPU-rendered `pkg/ui`, `ui.app`, and `ui.desktop` packages). Review and clean stale developer build artifacts, package manager caches, and Mac caches with full visibility before anything is deleted.

![MacClean Screenshot](Assets/screenshot.png)

## Architecture

- **Single Blood binary (`blood/`, compiled as `MacClean`)**: written in **Blood** (`v0.0.28`) with a small Objective-C ARC bridge (`blood/mac/macos_bridge.m`). Owns the native macOS desktop GUI (`pkg/ui` + `ui.app` + `ui.desktop`), repository scanning, APFS copy-on-write clone sizing, Mac Cleanup scanning and maintenance, direct permanent deletion, opt-in Cargo auto-clean, system package cache detection, background scheduling (`launchd`), update checks, and CLI commands (`scan`, `clean`, `autoclean`, `check`). The GUI calls core services directly in-process; there is no JSON-RPC worker subprocess. A `macclean-core` symlink inside `MacClean.app/Contents/MacOS/` preserves compatibility with existing `launchd` plists.
- **No Xcode or Swift toolchain**: the app has no Swift sources, `.xcodeproj`, `Package.swift`, or SwiftUI code. Building only needs the Blood compiler plus Apple Command Line Tools (`clang` and the macOS SDK). CI verifies that the standalone and Nix app binaries have no Swift/Xcode runtime dependencies.

![MacClean Architecture](Assets/architecture.svg)

<details>
<summary>Diagram source (Mermaid / Pele)</summary>

```mermaid
flowchart TB
    subgraph Entry["Entrypoints"]
        main["main.blood<br/>(MacClean binary)"]
        launchd["launchd<br/>(macclean-core symlink)"]
    end

    subgraph Interface["Interface Layer"]
        gui["GUI Runner · ui_app.blood<br/>event loop + worker channels"]
        views["Views · pkg/ui<br/>ui_main · ui_dialogs<br/>ui_settings"]
        state["State & Jobs · ui_state.blood<br/>UiState · UiMsg<br/>BgJob / BgResult"]
        cli["CLI · cli.blood<br/>scan · clean<br/>autoclean · check"]
    end

    subgraph Core["Core Engine"]
        mac["Mac Cleanup<br/>mac_cleanup · rules<br/>safety · maintenance"]
        upd["Updates<br/>updater · nix_update"]
        repos["Repo & Cache Engine<br/>scanner · cleaner<br/>autoclean"]
        cfg["Config & Models<br/>config · models<br/>encoding"]
        sched["Scheduler · scheduler.blood<br/>cron + launchctl sync"]
    end

    subgraph Platform["macOS Integration"]
        plat["platform.blood<br/>MacBridgeSys · MacAppSys"]
        bridge["mac/macos_bridge.m<br/>Obj-C ARC FFI (mc_mac_*)"]
        fw["macOS Frameworks<br/>Foundation · AppKit<br/>UserNotifications"]
        dylib["libapp_updater.dylib<br/>dlopen · signed DMG swap"]
        ext["External CLIs<br/>nix-store · brew · docker<br/>git · xcrun · tmutil"]
    end

    main --> gui
    main --> cli
    launchd -.-> cli

    gui <--> views
    gui <--> state

    state --> mac
    state --> upd
    state --> repos
    state --> cfg
    state --> sched

    cli --> repos
    cli --> cfg
    cli --> sched
    cli --> plat

    mac --> plat
    upd --> plat
    repos --> plat

    mac --> ext
    upd --> ext
    repos --> ext
    sched --> ext

    plat --> bridge
    bridge --> fw
    bridge --> dylib
```

</details>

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
- **System & package manager cleanup**:
  - **Package & runtime caches**: Bun global cache, Cargo registry cache & extracted sources, npm / pnpm / Yarn caches, Gradle & Maven caches, uv / pip / Poetry caches, Go build & module caches, Playwright browsers, HuggingFace model cache, Ollama models, and Docker / OrbStack prune.
  - **Developer caches** include Blood compiler objects in `~/.cache/blood/objs`, npm command packages in `~/.npm/_npx`, and the current macOS user's Clang module cache.
  - MacClean estimates **Nix store garbage** by measuring the paths listed by `nix-store --gc --print-dead`. Selecting this item runs `nix-store --gc`, which preserves profile generations. Generation pruning is a separate action. The estimate excludes shared APFS extents and files with hard links outside each measured directory. Space reclaimed can differ if you remove several copies or other processes write to disk.
  - **macOS tools**: Xcode `DerivedData`, Simulators & caches, Archives, CocoaPods cache, Homebrew (`brew cleanup --prune=all`), Nix garbage collection, and `nix store optimise`.
- **Full visibility before deletion**: Developer cleanup targets build artifacts and package caches, with a confirmation list before deleting directly. Pin a repo to prevent automatic selection, or choose **Never clean** to write an empty `.noclean` marker file at the repo root after confirmation.

## Mac cleanup

**Mac Cleanup** lives directly inside **All Cleanup Targets** on the main screen alongside **Repositories** and **System & Package Managers**, with tri-state checkboxes on the section, every category dropdown, and every item. Use the toolbar search (`⌘F`) to filter across repositories and Mac Cleanup items together.

- **Categories** cover browser and app caches, offline website data, opened Mail attachment copies, app leftovers, logs, installers, temporary files, downloaded wallpapers, and developer tools.
- **Previous Codex versions** lists old CLI and app-server packages separately. MacClean checks the current link, update marker, installer lock, manifest and open files. These versions may be useful for rollback. Sessions, plugins and worktrees are outside this rule.
- **System Maintenance** offers simulator cleanup, Time Machine snapshot removal, emptying Trash, and erasing unified logs.
- **Settings** holds **Mac Cleanup Options** (opt-in iCloud Drive download scanning, Full Disk Access, macOS Storage Settings and managed storage measurement), **Mac Cleanup Exclusions** (files, folders, and wildcard patterns such as `~/Library/Caches/com.example.*`), and **Mac Cleanup History** (latest 500 entries).

MacClean checks selected items again before removal and deletes selected items directly. You can quit a running app from its row and rescan; MacClean reopens apps it quit when cleanup finishes. Emptying a large log clears its contents permanently, and removing an iCloud download uses the macOS eviction API only after verifying upload and sync status.

Run all core, Mac Cleanup fixture, and headless UI tests with `(cd blood && blood check && blood test)`.

## Install

Prebuilt releases are published on [GitHub Releases](https://github.com/osbyrne/macclean/releases/latest):

- **macOS (Apple Silicon)**: Download `MacClean-<version>.dmg` and drag **MacClean** to Applications.
- **Nix App Store on macOS**: The store prefers `default-bin`, which downloads the signed GitHub release for Apple Silicon and verifies its SHA-256 digest. Run it directly with `nix run github:osbyrne/macclean#default-bin`. The `macclean` output remains available for source builds.
- **Nix (nix-darwin / home-manager)**: Run directly or add this flake to your configuration:
  ```sh
  nix run github:osbyrne/macclean
  ```
  Or in your `flake.nix`:
  ```nix
  inputs.macclean.url = "github:osbyrne/macclean";
  # Then add `inputs.macclean.packages.aarch64-darwin.default` to `environment.systemPackages`,
  # or use `inputs.macclean.overlays.default` for `pkgs.macclean`.
  ```

### Updating MacClean

The Blood app and macOS bundle consume the versioned [app-updater](https://github.com/osbyrne/app-updater) `app-updater-dist` distribution locked in `flake.lock`. `nix build`, `nix develop`, and `./scripts/build-app.sh` (when Nix is installed) take `libapp_updater.dylib` and the portable `app_updater` Blood package directly from `app-updater-dist` without rebuilding updater sources or patching install names. On non-Nix hosts, `./scripts/sync-updater.sh` and `./scripts/build-app.sh` fall back to fetching the locked revision into the gitignored `blood/vendor/app_updater/` directory.

The GUI sends its process ID and the approved release version. On macOS the bundled library verifies a signed DMG and waits for the GUI to quit before swapping and reopening the app. Windows checks the MSI signature, upgrade code, version and GitHub asset digest and starts a user-session waiter. It reopens MacClean only on Windows Installer success. Flatpak and Nix keep control of their installations.

### Updating MacClean with Nix

MacClean leaves installation to Nix. The update dialog checks the running executable against Nix App Store links and active profile entries. It also checks direct GitHub inputs in the lock files under `/etc/nix-darwin` and the user’s `nix-darwin` and `home-manager` configuration directories.

- Choose **Open Nix App Store** in the update dialog, check for updates and click Update next to MacClean.
- For a profile, use the installed entry name, for example `nix profile upgrade default-bin`. Launching through a custom profile path lets MacClean include `--profile`.
- For a declarative flake, run `nix flake update macclean` in the configuration directory, substituting your input name, then rebuild and switch.

If the same store output belongs to multiple installations or the configuration lives elsewhere, MacClean can show general guidance without a copyable command.

## Development

The Blood toolchain and platform dependencies are pinned with Nix in `flake.nix`, `nix/blood.nix`, and `flake.lock`. No Xcode installation or Swift compiler is needed; the Objective-C bridge only needs Command Line Tools.

```bash
# Enter the pinned dev shell
nix develop

# Check and test MacClean (core, Mac Cleanup fixtures, and headless UI tests)
(cd blood && blood check && blood test)

# Build the macOS Apple Silicon .app bundle (single Blood binary + libapp_updater.dylib)
./scripts/build-app.sh
open --env MACCLEAN_INSTALL_CHANNEL=dev ./MacClean.app

# Use ./scripts/build-app.sh --install only for a standalone copy in /Applications.

# Verify the Nix integration
nix flake check
nix build .#macclean --no-link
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
https://osbyrne.me/macclean/ with the build. To retry, run the workflow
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
embeds its tag, macOS `.dmg` installer URL, and SHA-256 checksum link together.
The browser checks again on page load and when the tab becomes visible, and
links to macOS and Nix. If that check fails, the built values remain in place.
If the installer is missing, its button opens the latest release page.


### Updating the prebuilt macOS package

The release workflow downloads both published DMGs, checks them against the build checksums, and commits the version and hashes to `packaging/macos/prebuilt.nix` on trunk. Nix App Store picks up the new version on its next update check. To retry locally, download both images and their checksum files and run `python3 scripts/pin-macos-release.py vX.Y.Z <download-directory>` with Python 3.11 or newer.
