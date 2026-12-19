# MacClean

A native macOS SwiftUI utility for reviewing and cleaning stale build artifacts (`node_modules`, `.next`, `.turbo`, Rust `target/`, Android `build/`, `.gradle/`, `.cxx/`) alongside Bun cache, Homebrew cleanup, and Nix garbage collection.

## Run

```bash
swift run
```

## Test

```bash
swift test
```

## Defaults
- **JS / Bun**: stale after 7 days
- **Rust**: stale after 30 days
- **Android**: stale after 14 days
- **Nix GC**: deletes generations older than 14 days
- **Clean mode**: Move to Trash (can be switched to Delete Permanently in the bottom bar)
- **Pinning**: Pin any repo in the UI or add a `.noclean` file in the repo root to prevent auto-selection.
