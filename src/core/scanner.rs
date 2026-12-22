#[cfg(target_os = "macos")]
use std::collections::HashMap;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::models::{ArtifactItem, ArtifactKind, RepoGroup, ScanThresholds, days_between};

/// Disk usage breakdown for a directory, distinguishing immediately reclaimable bytes
/// from bytes shared with external files via APFS copy-on-write clones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectorySize {
    /// Bytes immediately freed if this directory alone is deleted.
    pub reclaimable_bytes: u64,
    /// Total allocated bytes on disk (deduplicated for hardlinks and intra-directory clones),
    /// including blocks shared with files outside this directory via APFS clones.
    pub logical_allocated_bytes: u64,
}

impl DirectorySize {
    pub fn shared_clone_bytes(self) -> u64 {
        self.logical_allocated_bytes
            .saturating_sub(self.reclaimable_bytes)
    }
}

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
    ".svelte-kit",
    ".vite",
    ".parcel-cache",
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

const JS_ARTIFACT_NAMES: &[&str] = &[
    "node_modules",
    ".next",
    ".turbo",
    ".nuxt",
    ".svelte-kit",
    ".vite",
    ".parcel-cache",
];
const ANDROID_ARTIFACT_NAMES: &[&str] = &[".gradle", "build", ".cxx"];
const PYTHON_ARTIFACT_NAMES: &[&str] = &[".venv", "venv", "__pycache__"];

const REPO_MARKERS: &[&str] = &[
    ".git",
    "package.json",
    "Cargo.toml",
    "Package.swift",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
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
        self.scan_with_progress(roots, thresholds, pinned_repo_paths, now, None, |_, _| {})
    }

    pub fn scan_with_progress<F>(
        &self,
        roots: &[PathBuf],
        thresholds: &ScanThresholds,
        pinned_repo_paths: &BTreeSet<String>,
        now: SystemTime,
        cancelled: Option<&AtomicBool>,
        on_progress: F,
    ) -> Vec<RepoGroup>
    where
        F: Fn(usize, usize) + Sync,
    {
        let mut discovered_repos = Vec::new();
        let mut seen_paths = HashSet::new();

        for root in roots {
            if cancelled.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Vec::new();
            }
            let normalized = normalize_path(root);
            find_repos(&normalized, 4, 0, &mut discovered_repos, &mut seen_paths);
        }

        let candidate_repos: Vec<PathBuf> = discovered_repos
            .into_iter()
            .filter(|repo| !has_no_clean_marker(repo))
            .collect();
        let total_repos = candidate_repos.len();
        on_progress(0, total_repos);

        // Work-stealing across available cores so one giant monorepo does not stall other workers.
        let mut groups: Vec<RepoGroup> = if total_repos <= 2 {
            let mut local = Vec::new();
            for (idx, repo) in candidate_repos.iter().enumerate() {
                if cancelled.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    break;
                }
                let is_pinned = pinned_repo_paths.contains(repo.to_string_lossy().as_ref());
                if let Some(group) = inspect_repo(repo, thresholds, is_pinned, now) {
                    local.push(group);
                }
                on_progress(idx + 1, total_repos);
            }
            local
        } else {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(4)
                .min(total_repos);
            let next_idx = AtomicUsize::new(0);
            let completed = AtomicUsize::new(0);
            let candidate_slice = candidate_repos.as_slice();
            let on_progress_ref = &on_progress;

            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(scope.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            if cancelled.is_some_and(|c| c.load(Ordering::Relaxed)) {
                                break;
                            }
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= candidate_slice.len() {
                                break;
                            }
                            let repo = &candidate_slice[idx];
                            let is_pinned =
                                pinned_repo_paths.contains(repo.to_string_lossy().as_ref());
                            if let Some(group) = inspect_repo(repo, thresholds, is_pinned, now) {
                                local.push(group);
                            }
                            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                            on_progress_ref(done, total_repos);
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
                    rhs.total_shared_clone_bytes()
                        .cmp(&lhs.total_shared_clone_bytes())
                })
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

    pub fn directory_size_info(&self, root: &Path) -> DirectorySize {
        directory_size_info(root)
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
        let size_info = directory_size_info(&path);
        if size_info.logical_allocated_bytes == 0 {
            continue;
        }
        let threshold = thresholds.max_age_days(kind);
        let is_stale = age_days >= threshold;
        let relative = path
            .strip_prefix(repo_path)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        items.push(
            ArtifactItem::new(
                path,
                relative,
                kind,
                size_info.reclaimable_bytes,
                is_stale,
                is_stale && !is_pinned,
            )
            .with_shared_clone_bytes(size_info.shared_clone_bytes()),
        );
    }

    if items.is_empty() {
        return None;
    }

    items.sort_by_key(|a| std::cmp::Reverse((a.size_bytes, a.shared_clone_bytes)));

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
    scan_artifacts_recursively(repo_path, 0, 6, false, &mut results, &mut seen);
    results
}

fn scan_artifacts_recursively(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    parent_is_python: bool,
    results: &mut Vec<(PathBuf, ArtifactKind)>,
    seen: &mut HashSet<PathBuf>,
) {
    if depth > max_depth {
        return;
    }

    let has_package_json = dir.join("package.json").exists();
    let has_cargo_toml = dir.join("Cargo.toml").exists();
    let has_package_swift = dir.join("Package.swift").exists();
    let is_python_project = parent_is_python
        || dir.join("pyproject.toml").exists()
        || dir.join("requirements.txt").exists()
        || dir.join("setup.py").exists()
        || dir.join("setup.cfg").exists()
        || dir.join("Pipfile").exists();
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

        if is_python_project && PYTHON_ARTIFACT_NAMES.contains(&name.as_ref()) {
            if seen.insert(child.clone()) {
                results.push((child, ArtifactKind::Python));
            }
            continue;
        }

        if SKIPPED_TRAVERSAL_NAMES.contains(&name.as_ref()) {
            continue;
        }

        // Recurse into monorepo packages / Android submodules / Python packages.
        scan_artifacts_recursively(
            &child,
            depth + 1,
            max_depth,
            is_python_project,
            results,
            seen,
        );
    }
}

fn resolve_git_dir(repo_path: &Path) -> Option<PathBuf> {
    let dot_git = repo_path.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    if dot_git.is_file()
        && let Ok(content) = fs::read_to_string(&dot_git)
        && let Some(rest) = content.trim().strip_prefix("gitdir:")
    {
        let raw = PathBuf::from(rest.trim());
        return Some(if raw.is_absolute() {
            raw
        } else {
            repo_path.join(raw)
        });
    }
    None
}

fn compute_last_activity(repo_path: &Path, now: SystemTime) -> SystemTime {
    let mut newest = fs::metadata(repo_path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH);

    if let Some(git_dir) = resolve_git_dir(repo_path) {
        for git_file in ["index", "logs/HEAD", "HEAD", "FETCH_HEAD"] {
            if let Ok(modified) = fs::metadata(git_dir.join(git_file)).and_then(|m| m.modified())
                && modified > newest
            {
                newest = modified;
            }
        }
        // Check the active branch ref pointed to by HEAD (updated on every commit).
        if let Ok(head) = fs::read_to_string(git_dir.join("HEAD"))
            && let Some(ref_path) = head.trim().strip_prefix("ref:")
        {
            let target = git_dir.join(ref_path.trim());
            if let Ok(modified) = fs::metadata(target).and_then(|m| m.modified())
                && modified > newest
            {
                newest = modified;
            }
        }
    }

    // Breadth-first walk ensures top-level and shallow source trees (e.g. src/) are always
    // inspected before deep fixture/asset directories can exhaust the entry budget.
    let mut inspected = 0usize;
    let max_inspected = 8_000usize;
    let mut queue = VecDeque::from([repo_path.to_path_buf()]);

    while let Some(dir) = queue.pop_front() {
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
                queue.push_back(entry.path());
            }
        }
    }

    if newest == UNIX_EPOCH { now } else { newest }
}

pub fn directory_size(root: &Path) -> u64 {
    directory_size_info(root).reclaimable_bytes
}

pub fn directory_size_info(root: &Path) -> DirectorySize {
    let mut reclaimable = 0u64;
    let mut logical_allocated = 0u64;
    let mut stack = vec![root.to_path_buf()];
    #[cfg(unix)]
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();
    #[cfg(target_os = "macos")]
    let mut clone_groups: HashMap<(u64, u64), ApfsCloneGroup> = HashMap::new();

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
                #[cfg(unix)]
                let _dev = {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() > 1 && !seen_inodes.insert((meta.dev(), meta.ino())) {
                        continue;
                    }
                    meta.dev()
                };

                let fallback_alloc = allocated_size(&meta);

                #[cfg(target_os = "macos")]
                {
                    let path = entry.path();
                    if let Some(apfs) = query_apfs_file_size(&path)
                        && apfs.alloc_size > 0
                    {
                        let alloc = apfs.alloc_size;
                        let private = apfs.private_size.min(alloc);

                        if private == alloc {
                            reclaimable = reclaimable.saturating_add(alloc);
                            logical_allocated = logical_allocated.saturating_add(alloc);
                        } else if apfs.clone_refcnt > 1 && apfs.clone_id != 0 {
                            let group =
                                clone_groups
                                    .entry((_dev, apfs.clone_id))
                                    .or_insert_with(|| {
                                        logical_allocated = logical_allocated.saturating_add(alloc);
                                        ApfsCloneGroup {
                                            seen_count: 0,
                                            refcnt: apfs.clone_refcnt,
                                            alloc_size: alloc,
                                        }
                                    });
                            group.seen_count = group.seen_count.saturating_add(1);
                            group.refcnt = group.refcnt.max(apfs.clone_refcnt);
                        } else {
                            // Partially modified clone or snapshot-pinned blocks: only `private`
                            // bytes are immediately freed if this file is deleted.
                            reclaimable = reclaimable.saturating_add(private);
                            logical_allocated = logical_allocated.saturating_add(alloc);
                        }
                        continue;
                    }
                }

                reclaimable = reclaimable.saturating_add(fallback_alloc);
                logical_allocated = logical_allocated.saturating_add(fallback_alloc);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        // If every clone of a data stream lives inside `root`, deleting `root` removes all
        // references and reclaims that clone's allocated blocks once.
        for group in clone_groups.into_values() {
            if group.seen_count >= group.refcnt {
                reclaimable = reclaimable.saturating_add(group.alloc_size);
            }
        }
    }

    DirectorySize {
        reclaimable_bytes: reclaimable,
        logical_allocated_bytes: logical_allocated.max(reclaimable),
    }
}

#[cfg(target_os = "macos")]
struct ApfsCloneGroup {
    seen_count: u32,
    refcnt: u32,
    alloc_size: u64,
}

#[cfg(target_os = "macos")]
struct ApfsFileSize {
    alloc_size: u64,
    private_size: u64,
    clone_id: u64,
    clone_refcnt: u32,
}

#[cfg(target_os = "macos")]
fn query_apfs_file_size(path: &Path) -> Option<ApfsFileSize> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct AttrList {
        bitmapcount: u16,
        reserved: u16,
        commonattr: u32,
        volattr: u32,
        dirattr: u32,
        fileattr: u32,
        forkattr: u32,
    }

    unsafe extern "C" {
        fn getattrlist(
            path: *const std::ffi::c_char,
            attr_list: *mut AttrList,
            attr_buf: *mut std::ffi::c_void,
            attr_buf_size: usize,
            options: u32,
        ) -> i32;
    }

    const ATTR_BIT_MAP_COUNT: u16 = 5;
    const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
    const ATTR_FILE_ALLOCSIZE: u32 = 0x0000_0004;
    const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x0000_0008;
    const ATTR_CMNEXT_CLONEID: u32 = 0x0000_0100;
    const ATTR_CMNEXT_CLONE_REFCNT: u32 = 0x0000_1000;
    const FSOPT_NOFOLLOW: u32 = 0x0000_0001;
    const FSOPT_ATTR_CMN_EXTENDED: u32 = 0x0000_0020;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut attr_list = AttrList {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: ATTR_CMN_RETURNED_ATTRS,
        volattr: 0,
        dirattr: 0,
        fileattr: ATTR_FILE_ALLOCSIZE,
        forkattr: ATTR_CMNEXT_PRIVATESIZE | ATTR_CMNEXT_CLONEID | ATTR_CMNEXT_CLONE_REFCNT,
    };

    // Max packed size: u32 length (4) + attribute_set_t (20) + off_t (8) + off_t (8) + u64 (8) + u32 (4) = 52 bytes.
    let mut buf = [0u8; 64];
    // SAFETY: `c_path` is NUL-terminated, `attr_list` matches macOS `struct attrlist`,
    // and `buf` is large enough for all requested fixed-size attributes.
    let rc = unsafe {
        getattrlist(
            c_path.as_ptr(),
            &mut attr_list,
            buf.as_mut_ptr().cast(),
            buf.len(),
            FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED,
        )
    };
    if rc != 0 {
        return None;
    }

    let total_len = u32::from_ne_bytes(buf[0..4].try_into().ok()?) as usize;
    if total_len < 24 || total_len > buf.len() {
        return None;
    }

    // `attribute_set_t` sits at bytes 4..24: [common, vol, dir, file, fork].
    let ret_file = u32::from_ne_bytes(buf[16..20].try_into().ok()?);
    let ret_fork = u32::from_ne_bytes(buf[20..24].try_into().ok()?);
    if ret_fork & ATTR_CMNEXT_PRIVATESIZE == 0 {
        return None;
    }

    let mut off = 24usize;
    let alloc_size = if ret_file & ATTR_FILE_ALLOCSIZE != 0 {
        if off + 8 > total_len {
            return None;
        }
        let v = i64::from_ne_bytes(buf[off..off + 8].try_into().ok()?);
        off += 8;
        v.max(0) as u64
    } else {
        0
    };

    if off + 8 > total_len {
        return None;
    }
    let private_size = i64::from_ne_bytes(buf[off..off + 8].try_into().ok()?).max(0) as u64;
    off += 8;

    let clone_id = if ret_fork & ATTR_CMNEXT_CLONEID != 0 {
        if off + 8 > total_len {
            return None;
        }
        let v = u64::from_ne_bytes(buf[off..off + 8].try_into().ok()?);
        off += 8;
        v
    } else {
        0
    };

    let clone_refcnt = if ret_fork & ATTR_CMNEXT_CLONE_REFCNT != 0 {
        if off + 4 > total_len {
            return None;
        }
        u32::from_ne_bytes(buf[off..off + 4].try_into().ok()?)
    } else {
        1
    };

    Some(ApfsFileSize {
        alloc_size,
        private_size,
        clone_id,
        clone_refcnt,
    })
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

    #[test]
    fn detects_nested_pycache_and_modern_js_caches() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let now = SystemTime::now();
        let old = now - Duration::from_secs(20 * 86_400);

        let py_repo = root.join("py-service");
        fs::create_dir_all(py_repo.join("src/pkg/sub/__pycache__")).unwrap();
        fs::write(py_repo.join("pyproject.toml"), "[project]\nname = \"svc\"").unwrap();
        fs::write(
            py_repo.join("src/pkg/sub/__pycache__/mod.cpython-312.pyc"),
            vec![1u8; 4096],
        )
        .unwrap();
        set_tree_mtime(&py_repo, old);

        let js_repo = root.join("svelte-site");
        fs::create_dir_all(js_repo.join(".svelte-kit")).unwrap();
        fs::create_dir_all(js_repo.join(".vite")).unwrap();
        fs::write(js_repo.join("package.json"), "{}").unwrap();
        fs::write(js_repo.join(".svelte-kit/output.js"), vec![1u8; 2048]).unwrap();
        fs::write(js_repo.join(".vite/deps.js"), vec![1u8; 2048]).unwrap();
        set_tree_mtime(&js_repo, old);

        let scanner = RepoScanner::new();
        let results = scanner.scan(
            &[root.to_path_buf()],
            &ScanThresholds::default(),
            &BTreeSet::new(),
            now,
        );

        let py = results
            .iter()
            .find(|r| r.display_name == "py-service")
            .expect("python repo found");
        assert_eq!(py.artifacts.len(), 1);
        assert_eq!(py.artifacts[0].kind, ArtifactKind::Python);
        assert_eq!(py.artifacts[0].relative_path, "src/pkg/sub/__pycache__");

        let js = results
            .iter()
            .find(|r| r.display_name == "svelte-site")
            .expect("svelte repo found");
        let rels: HashSet<&str> = js
            .artifacts
            .iter()
            .map(|a| a.relative_path.as_str())
            .collect();
        assert!(rels.contains(".svelte-kit"));
        assert!(rels.contains(".vite"));
    }

    #[test]
    fn git_branch_ref_updates_last_activity_even_when_head_is_old() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("active-git");
        let now = SystemTime::now();
        let old = now - Duration::from_secs(30 * 86_400);
        let fresh = now - Duration::from_secs(3600);

        fs::create_dir_all(repo.join(".git/refs/heads")).unwrap();
        fs::create_dir_all(repo.join("node_modules")).unwrap();
        fs::write(repo.join("package.json"), "{}").unwrap();
        fs::write(repo.join("node_modules/a.js"), vec![1u8; 4096]).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(repo.join(".git/refs/heads/main"), "deadbeef\n").unwrap();
        set_tree_mtime(&repo, old);

        // Simulate a recent commit updating refs/heads/main while HEAD itself stays untouched.
        fs::File::options()
            .write(true)
            .open(repo.join(".git/refs/heads/main"))
            .unwrap()
            .set_modified(fresh)
            .unwrap();

        let scanner = RepoScanner::new();
        let results = scanner.scan(
            &[tmp.path().to_path_buf()],
            &ScanThresholds::default(),
            &BTreeSet::new(),
            now,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].days_since_activity(now), 0);
        assert!(!results[0].artifacts[0].is_stale);
    }

    #[cfg(unix)]
    #[test]
    fn directory_size_deduplicates_hardlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.bin");
        let b = tmp.path().join("b.bin");
        let payload = vec![42u8; 65_536];
        fs::write(&a, &payload).unwrap();
        let single_size = directory_size(tmp.path());

        fs::hard_link(&a, &b).unwrap();
        let linked_size = directory_size(tmp.path());
        assert_eq!(
            linked_size, single_size,
            "hardlinked duplicate should not double-count allocated blocks"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn directory_size_handles_apfs_cow_clones() {
        use std::io::Write;
        use std::process::Command;

        let tmp = tempfile::tempdir().unwrap();
        let cache_dir = tmp.path().join("bun-cache");
        let repo_dir = tmp.path().join("web-app");
        let nm_dir = repo_dir.join("node_modules");
        fs::create_dir_all(&cache_dir).unwrap();
        fs::create_dir_all(&nm_dir).unwrap();
        fs::write(repo_dir.join("package.json"), "{}").unwrap();

        let write_synced = |p: &Path, byte: u8| {
            let mut f = fs::File::create(p).unwrap();
            f.write_all(&vec![byte; 65_536]).unwrap();
            f.sync_all().unwrap();
        };

        let source = cache_dir.join("pkg.js");
        write_synced(&source, 7);
        let single = directory_size_info(&cache_dir);
        assert!(single.reclaimable_bytes >= 65_536);
        assert_eq!(single.shared_clone_bytes(), 0);

        // 1. Clone from external cache into node_modules (like `bun install` on APFS).
        let cloned = nm_dir.join("pkg.js");
        let status = Command::new("/bin/cp")
            .arg("-c")
            .arg(&source)
            .arg(&cloned)
            .status()
            .unwrap();
        if !status.success() {
            // Skip cleanly if temp dir is not on an APFS volume.
            return;
        }

        let nm_info = directory_size_info(&nm_dir);
        assert_eq!(
            nm_info.reclaimable_bytes, 0,
            "deleting a clone while external copy exists frees 0 bytes"
        );
        assert_eq!(nm_info.shared_clone_bytes(), single.logical_allocated_bytes);

        // RepoScanner must still surface 100%-cloned node_modules with honest size + shared bytes.
        let scanner = RepoScanner::new();
        let groups = scanner.scan(
            std::slice::from_ref(&repo_dir),
            &ScanThresholds::default(),
            &BTreeSet::new(),
            SystemTime::now(),
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].artifacts.len(), 1);
        assert_eq!(groups[0].artifacts[0].size_bytes, 0);
        assert_eq!(
            groups[0].artifacts[0].shared_clone_bytes,
            single.logical_allocated_bytes
        );

        // 2. Two pure clones living inside the same directory (no external copy) should count once.
        let intra_dir = tmp.path().join("intra");
        fs::create_dir_all(&intra_dir).unwrap();
        let intra_a = intra_dir.join("a.bin");
        let intra_b = intra_dir.join("b.bin");
        write_synced(&intra_a, 9);
        assert!(
            Command::new("/bin/cp")
                .arg("-c")
                .arg(&intra_a)
                .arg(&intra_b)
                .status()
                .unwrap()
                .success()
        );
        let intra_info = directory_size_info(&intra_dir);
        assert_eq!(
            intra_info.reclaimable_bytes, single.logical_allocated_bytes,
            "deleting a directory containing all clones of a file frees its blocks once"
        );
        assert_eq!(intra_info.shared_clone_bytes(), 0);

        // 3. Partially mutating an external clone makes only the mutated block(s) reclaimable.
        {
            let mut f = fs::OpenOptions::new().write(true).open(&cloned).unwrap();
            f.write_all(&[1u8; 4096]).unwrap();
            f.sync_all().unwrap();
        }
        let partial = directory_size_info(&nm_dir);
        assert!(partial.reclaimable_bytes > 0);
        assert!(partial.reclaimable_bytes < partial.logical_allocated_bytes);
        assert!(partial.shared_clone_bytes() > 0);
    }
}
