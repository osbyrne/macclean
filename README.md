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

The site also rebuilds after a successful Release DMG workflow or a manual
GitHub release change. The build reads GitHub’s latest published release and
embeds its tag and DMG URL together. The browser checks again on page load
and when the tab becomes visible. If that check fails, the built values
remain in place. If no suitable DMG exists, the button opens the latest
release page.
