use std::collections::{BTreeSet, HashSet};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::models::{ArtifactItem, ArtifactKind, RepoGroup, ScanThresholds, days_between};

const SKIPPED_TRAVERSAL_NAMES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".gradle",
    "build",
    ".cxx",
    ".next",
    ".turbo",
    ".nuxt",
    ".venv",
    "venv",
    "__pycache__",
    "Pods",
    "DerivedData",
    ".build",
    ".swiftpm",
    "dist",
    "out",
];

const JS_ARTIFACT_NAMES: &[&str] = &["node_modules", ".next", ".turbo"];
const ANDROID_ARTIFACT_NAMES: &[&str] = &[".gradle", "build", ".cxx"];
const PYTHON_ARTIFACT_NAMES: &[&str] = &[".venv", "venv", "__pycache__"];

const REPO_MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "Package.swift",
    "pyproject.toml",
    "requirements.txt",
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct RepoScanner;

impl RepoScanner {
    pub fn new() -> Self {
        Self
    }

    pub fn scan(
        &self,
        roots: &[PathBuf],
        thresholds: &ScanThresholds,
        pinned_repo_paths: &BTreeSet<String>,
        now: SystemTime,
    ) -> Vec<RepoGroup> {
        let mut discovered_repos = Vec::new();
        let mut seen_paths = HashSet::new();

        for root in roots {
            let normalized = normalize_path(root);
            find_repos(&normalized, 4, 0, &mut discovered_repos, &mut seen_paths);
        }

        let candidate_repos: Vec<PathBuf> = discovered_repos
            .into_iter()
            .filter(|repo| !has_no_clean_marker(repo))
            .collect();

        // Inspect repositories in parallel across available cores for fast disk traversal.
        let mut groups: Vec<RepoGroup> = if candidate_repos.len() <= 2 {
            candidate_repos
                .iter()
                .filter_map(|repo| {
                    let is_pinned = pinned_repo_paths.contains(repo.to_string_lossy().as_ref());
                    inspect_repo(repo, thresholds, is_pinned, now)
                })
                .collect()
        } else {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(4)
                .min(candidate_repos.len());
            let chunk_size = candidate_repos.len().div_ceil(workers);

            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for chunk in candidate_repos.chunks(chunk_size) {
                    handles.push(scope.spawn(move || {
                        let mut local = Vec::new();
                        for repo in chunk {
                            let is_pinned =
                                pinned_repo_paths.contains(repo.to_string_lossy().as_ref());
                            if let Some(group) = inspect_repo(repo, thresholds, is_pinned, now) {
                                local.push(group);
                            }
                        }
                        local
                    }));
                }
                let mut all = Vec::new();
                for handle in handles {
                    if let Ok(part) = handle.join() {
                        all.extend(part);
                    }
                }
                all
            })
        };

        groups.sort_by(|lhs, rhs| {
            rhs.total_size_bytes()
                .cmp(&lhs.total_size_bytes())
                .then_with(|| {
                    lhs.display_name
                        .to_lowercase()
                        .cmp(&rhs.display_name.to_lowercase())
                })
        });

        groups
    }

    pub fn exclude_repo(&self, repo_path: &Path) -> io::Result<()> {
        if has_no_clean_marker(repo_path) {
            return Ok(());
        }
        let marker = repo_path.join(".noclean");
        match OpenOptions::new().write(true).create_new(true).open(marker) {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(err) => Err(err),
        }
    }

    pub fn directory_size(&self, root: &Path) -> u64 {
        directory_size(root)
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    // Prefer canonicalized path when possible so deduplication and display stay consistent,
    // without breaking Windows UNC prefixes if not needed.
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn find_repos(
    dir: &Path,
    max_depth: usize,
    current_depth: usize,
    results: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
) {
    if current_depth > max_depth {
        return;
    }

    if is_repo_root(dir) {
        if seen.insert(dir.to_path_buf()) {
            results.push(dir.to_path_buf());
        }
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with('.') || SKIPPED_TRAVERSAL_NAMES.contains(&name.as_ref()) {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() && !ft.is_symlink() {
            find_repos(&entry.path(), max_depth, current_depth + 1, results, seen);
        }
    }
}

fn is_repo_root(dir: &Path) -> bool {
    REPO_MARKERS.iter().any(|marker| dir.join(marker).exists())
}

fn has_no_clean_marker(repo_path: &Path) -> bool {
    repo_path.join(".noclean").exists()
}

fn inspect_repo(
    repo_path: &Path,
    thresholds: &ScanThresholds,
    is_pinned: bool,
    now: SystemTime,
) -> Option<RepoGroup> {
    let last_activity = compute_last_activity(repo_path, now);
    let artifact_paths = find_artifacts(repo_path);
    if artifact_paths.is_empty() {
        return None;
    }

    let age_days = days_between(last_activity, now);
    let mut items = Vec::new();

    for (path, kind) in artifact_paths {
        let size = directory_size(&path);
        if size == 0 {
            continue;
        }
        let threshold = thresholds.max_age_days(kind);
        let is_stale = age_days >= threshold;
        let relative = path
            .strip_prefix(repo_path)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        items.push(ArtifactItem::new(
            path,
            relative,
            kind,
            size,
            is_stale,
            is_stale && !is_pinned,
        ));
    }

    if items.is_empty() {
        return None;
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));

    let display_name = repo_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| repo_path.to_string_lossy().into_owned());
    let parent_path = repo_path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    Some(RepoGroup::new(
        repo_path.to_path_buf(),
        display_name,
        parent_path,
        last_activity,
        items,
        is_pinned,
    ))
}

fn find_artifacts(repo_path: &Path) -> Vec<(PathBuf, ArtifactKind)> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    scan_artifacts_recursively(repo_path, 0, 4, &mut results, &mut seen);
    results
}

fn scan_artifacts_recursively(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    results: &mut Vec<(PathBuf, ArtifactKind)>,
    seen: &mut HashSet<PathBuf>,
) {
    if depth > max_depth {
        return;
    }

    let has_package_json = dir.join("package.json").exists();
    let has_cargo_toml = dir.join("Cargo.toml").exists();
    let has_package_swift = dir.join("Package.swift").exists();
    let has_python = dir.join("pyproject.toml").exists()
        || dir.join("requirements.txt").exists()
        || dir.join("setup.py").exists();
    let has_gradle = dir.join("build.gradle").exists()
        || dir.join("build.gradle.kts").exists()
        || dir.join("settings.gradle").exists()
        || dir.join("settings.gradle.kts").exists();

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }

        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name == ".git" {
            continue;
        }

        let child = entry.path();

        if has_package_json && JS_ARTIFACT_NAMES.contains(&name.as_ref()) {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Javascript));
            }
            continue;
        }

        if has_cargo_toml && name == "target" {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Rust));
            }
            continue;
        }

        if has_gradle && ANDROID_ARTIFACT_NAMES.contains(&name.as_ref()) {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Android));
            }
            continue;
        }

        if has_package_swift && name == ".build" {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Swift));
            }
            continue;
        }

        if has_python && PYTHON_ARTIFACT_NAMES.contains(&name.as_ref()) {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Python));
            }
            continue;
        }

        if SKIPPED_TRAVERSAL_NAMES.contains(&name.as_ref()) {
            continue;
        }

        // Recurse into monorepo packages / Android submodules (e.g. app/, packages/web/)
        scan_artifacts_recursively(&child, depth + 1, max_depth, results, seen);
    }
}

fn compute_last_activity(repo_path: &Path, now: SystemTime) -> SystemTime {
    let mut newest = fs::metadata(repo_path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH);

    for git_file in [".git/index", ".git/HEAD"] {
        if let Ok(modified) = fs::metadata(repo_path.join(git_file)).and_then(|m| m.modified())
            && modified > newest
        {
            newest = modified;
        }
    }

    let mut inspected = 0usize;
    let max_inspected = 4_000usize;
    let mut stack = vec![repo_path.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if SKIPPED_TRAVERSAL_NAMES.contains(&name.as_ref()) {
                continue;
            }

            inspected += 1;
            if inspected > max_inspected {
                return if newest == UNIX_EPOCH { now } else { newest };
            }

            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }

            if let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && modified > newest
            {
                newest = modified;
            }

            if ft.is_dir() {
                stack.push(entry.path());
            }
        }
    }

    if newest == UNIX_EPOCH { now } else { newest }
}

pub fn directory_size(root: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file()
                && let Ok(meta) = entry.metadata()
            {
                total = total.saturating_add(allocated_size(&meta));
            }
        }
    }

    total
}

#[cfg(unix)]
fn allocated_size(meta: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    let blocks_bytes = meta.blocks().saturating_mul(512);
    if blocks_bytes > 0 {
        blocks_bytes
    } else {
        meta.len()
    }
}

#[cfg(not(unix))]
fn allocated_size(meta: &fs::Metadata) -> u64 {
    meta.len()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn set_dir_mtime(dir: &Path, time: SystemTime) {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_WRITE_ATTRIBUTES: u32 = 0x0000_0100;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            let f = fs::File::options()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(dir)
                .unwrap();
            f.set_modified(time).unwrap();
        }
        #[cfg(not(windows))]
        {
            let f = fs::File::open(dir).unwrap();
            f.set_modified(time).unwrap();
        }
    }

    fn set_tree_mtime(root: &Path, time: SystemTime) {
        let mut dirs = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            dirs.push(dir.clone());
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if let Ok(f) = fs::File::options().write(true).open(&path) {
                        let _ = f.set_modified(time);
                    }
                }
            }
        }
        // Set directory mtimes deepest-first so updating children doesn't overwrite them.
        for dir in dirs.into_iter().rev() {
            set_dir_mtime(&dir, time);
        }
    }

    #[test]
    fn excludes_repo_with_noclean_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::write(root.join("node_modules/file"), [1u8; 64]).unwrap();

        let scanner = RepoScanner::new();
        let now = SystemTime::now();
        let first = scanner.scan(
            &[root.to_path_buf()],
            &ScanThresholds::default(),
            &BTreeSet::new(),
            now,
        );
        assert_eq!(first.len(), 1);

        let marker = root.join(".noclean");
        assert!(!marker.exists());
        scanner.exclude_repo(root).unwrap();
        assert!(marker.exists());
        assert!(fs::read(&marker).unwrap().is_empty());

        let after_exclude = scanner.scan(
            &[root.to_path_buf()],
            &ScanThresholds::default(),
            &BTreeSet::new(),
            now,
        );
        assert!(after_exclude.is_empty());

        // Existing marker contents are preserved.
        fs::write(&marker, b"keep").unwrap();
        scanner.exclude_repo(root).unwrap();
        assert_eq!(fs::read(&marker).unwrap(), b"keep");

        fs::remove_file(&marker).unwrap();
        let after_remove = scanner.scan(
            &[root.to_path_buf()],
            &ScanThresholds::default(),
            &BTreeSet::new(),
            now,
        );
        assert_eq!(after_remove.len(), 1);
    }

    #[test]
    fn detects_js_rust_and_android_artifacts_with_thresholds() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let now = SystemTime::now();
        let ten_days_ago = now - Duration::from_secs(10 * 86_400);
        let forty_days_ago = now - Duration::from_secs(40 * 86_400);

        // 1. JS repo (10 days old -> stale for 7d threshold)
        let js_repo = root.join("web-app");
        fs::create_dir_all(js_repo.join("node_modules/pkg")).unwrap();
        fs::write(js_repo.join("package.json"), "{}").unwrap();
        fs::write(js_repo.join("node_modules/pkg/index.js"), vec![1u8; 4096]).unwrap();
        set_tree_mtime(&js_repo, ten_days_ago);

        // 2. Rust repo (10 days old -> NOT stale for 30d threshold)
        let rust_repo = root.join("rust-cli");
        fs::create_dir_all(rust_repo.join("target/debug")).unwrap();
        fs::write(rust_repo.join("Cargo.toml"), "[package]\nname = \"x\"").unwrap();
        fs::write(rust_repo.join("target/debug/bin"), vec![2u8; 8192]).unwrap();
        set_tree_mtime(&rust_repo, ten_days_ago);

        // 3. Android repo (40 days old -> stale for 14d threshold)
        let android_repo = root.join("android-app");
        fs::create_dir_all(android_repo.join("app/build")).unwrap();
        fs::write(android_repo.join("settings.gradle.kts"), "plugins {}").unwrap();
        fs::write(android_repo.join("app/build.gradle.kts"), "android {}").unwrap();
        fs::write(android_repo.join("app/build/app.apk"), vec![3u8; 4096]).unwrap();
        set_tree_mtime(&android_repo, forty_days_ago);

        let scanner = RepoScanner::new();
        let results = scanner.scan(
            &[root.to_path_buf()],
            &ScanThresholds {
                js_days: 7,
                rust_days: 30,
                android_days: 14,
                swift_days: 14,
                python_days: 14,
                nix_gc_days: 14,
            },
            &BTreeSet::new(),
            now,
        );

        assert_eq!(results.len(), 3);

        let js = results
            .iter()
            .find(|r| r.display_name == "web-app")
            .unwrap();
        assert_eq!(js.artifacts.len(), 1);
        assert_eq!(js.artifacts[0].kind, ArtifactKind::Javascript);
        assert!(js.artifacts[0].is_stale);
        assert!(js.artifacts[0].is_selected);

        let rust = results
            .iter()
            .find(|r| r.display_name == "rust-cli")
            .unwrap();
        assert_eq!(rust.artifacts.len(), 1);
        assert_eq!(rust.artifacts[0].kind, ArtifactKind::Rust);
        assert!(!rust.artifacts[0].is_stale);
        assert!(!rust.artifacts[0].is_selected);

        let android = results
            .iter()
            .find(|r| r.display_name == "android-app")
            .unwrap();
        assert_eq!(android.artifacts.len(), 1);
        assert_eq!(android.artifacts[0].kind, ArtifactKind::Android);
        assert_eq!(android.artifacts[0].relative_path, "app/build");
        assert!(android.artifacts[0].is_stale);
        assert!(android.artifacts[0].is_selected);
    }
}
