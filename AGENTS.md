# Agent Guidelines

## Post-Push CI & Release Verification

Whenever you push commits or release tags (`git push`), **do not end the task until the triggered GitHub Actions workflows complete green** (`CI`, `Release`, and `Deploy website` when applicable):

1. After pushing, find the newly triggered workflow runs for the pushed commit/tag using:
   ```sh
   GH_PAGER=cat gh run list --limit 10 --json databaseId,workflowName,headBranch,headSha,status,conclusion
   ```
2. Wait for the relevant runs to finish (for example via background `GH_PAGER=cat gh run watch <id>` or a scheduled check, never blocking shell `sleep` loops).
3. If any job fails:
   - Inspect the exact error with `GH_PAGER=cat gh run view <id> --log-failed`.
   - Fix the root cause locally, run the relevant local checks (`cargo clippy`, `cargo fmt`, `cargo test`, `docs/` checks), commit the fix, and push again.
   - If a release tag failed before publishing a GitHub Release, cut the next patch tag (e.g. `v0.6.1`) rather than force-moving an already-pushed tag, unless the user explicitly asks to re-tag.
4. Repeat up to 3 fix attempts per push. If a failure is external (missing secrets, runner outage, flaky third-party download) or still failing after 3 attempts, stop and report the exact failure logs to the user.

## Nix Source Hygiene

Keep local Cargo build output out of `/nix/store`:

- Use the normal git-based flake commands (`nix build`, `nix develop`, `nix flake check`). Do not use `path:` flake references such as `nix build path:.` from a working checkout.
- A `path:` reference copies the entire working directory—including an ignored `target/`, `.git`, and local app bundles—into `/nix/store` before the `cleanSourceWith` filter in `flake.nix` can run.
- If a new file must be visible to a flake evaluation, stage or commit it first (`git add <file>`), then run the normal git-based command.
- Do not add a post-build `cargo clean`; it destroys incremental compilation. Let Cargo keep `target/` and let MacClean or Nix GC reclaim stale artifacts.

## Cross-Platform Hygiene

- This repository builds and runs `cargo clippy --all-targets --locked -- -D warnings` on **macOS, Linux, and Windows**.
- When adding `#[cfg(target_os = "...")]` or `#[cfg(unix)]` blocks, double-check that variables, imports, and lints stay warning-free on all three platforms.
