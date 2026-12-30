# Agent Guidelines

## Version Control (Jujutsu)

Use `jj` (Jujutsu) instead of `git` for all version control operations in this repository.

- Do not run `git` commands directly unless a tool strictly requires git plumbing with no `jj` equivalent.
- If `.jj/` is not yet present in a fresh clone, initialize a colocated workspace first with `jj git init --colocate`.
- Pass `--no-pager` (or set `PAGER=cat`) for non-interactive output when inspecting history or diffs.
- Common equivalents:
  - Inspect state and history: `jj status`, `jj diff`, `jj log`
  - Record work: `jj describe -m "<message>"`, `jj new`, `jj commit -m "<message>"`
  - Reorganize changes: `jj squash`, `jj rebase`, `jj split`, `jj undo`
  - Sync with remote: `jj git fetch`, `jj bookmark set <branch> -r <rev>`, `jj git push --bookmark <branch>`

## Post-Push CI & Release Verification

Whenever you push commits or release tags (`jj git push`), **do not end the task until the triggered GitHub Actions workflows complete green** (`CI`, `Release`, and `Deploy website` when applicable):

1. After pushing, find the newly triggered workflow runs for the pushed commit/tag using:
   ```sh
   GH_PAGER=cat gh run list --limit 10 --json databaseId,workflowName,headBranch,headSha,status,conclusion
   ```
2. Wait for the relevant runs to finish (for example via background `GH_PAGER=cat gh run watch <id>` or a scheduled check, never blocking shell `sleep` loops).
3. If any job fails:
   - Inspect the exact error with `GH_PAGER=cat gh run view <id> --log-failed`.
   - Fix the root cause locally, run the relevant local checks (`./scripts/check-blood-only.sh`, `blood check`, `blood test`, headless GUI render, `nix build .#macclean`, `docs/` checks), commit the fix, and push again.
   - If a release tag failed before publishing a GitHub Release, cut the next patch tag (e.g. `v0.6.1`) rather than force-moving an already-pushed tag, unless the user explicitly asks to re-tag.
4. Repeat up to 3 fix attempts per push. If a failure is external (missing secrets, runner outage, flaky third-party download) or still failing after 3 attempts, stop and report the exact failure logs to the user.

## Nix Source Hygiene

Keep local Cargo build output out of `/nix/store`:

- Use the normal git-based flake commands (`nix build`, `nix develop`, `nix flake check`). Do not use `path:` flake references such as `nix build path:.` from a working checkout.
- A `path:` reference copies the entire working directory—including an ignored `target/`, `.git`, and local app bundles—into `/nix/store` before the `cleanSourceWith` filter in `flake.nix` can run.
- If a new file must be visible to a flake evaluation, snapshot it with `jj` first (`jj status`) so it is tracked in the colocated index, then run the normal git-based command.
- Do not add a post-build `cargo clean`; it destroys incremental compilation. Let Cargo keep `target/` and let MacClean or Nix GC reclaim stale artifacts.
