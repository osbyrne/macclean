use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::config::home_dir;
use super::models::{CleanMode, CleanupLogEntry, SystemCleanupItem, SystemCleanupKind};
use super::scanner::directory_size;

static NEXT_LOG_ID: AtomicU64 = AtomicU64::new(1);

fn next_log_id() -> u64 {
    NEXT_LOG_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemCleaner;

impl SystemCleaner {
    pub fn new() -> Self {
        Self
    }

    pub fn detect_items(&self, nix_gc_days: u32) -> Vec<SystemCleanupItem> {
        let mut items = Vec::new();

        // 1. Bun Global Cache (macOS, Linux, Windows)
        let bun_cache = bun_cache_dir();
        let bun_exists = bun_cache.as_ref().is_some_and(|p| p.exists());
        let bun_size = bun_cache
            .as_ref()
            .filter(|_| bun_exists)
            .map(|p| directory_size(p));
        items.push(SystemCleanupItem {
            id: SystemCleanupKind::BunCache,
            title: "Bun Global Cache".into(),
            subtitle: bun_cache
                .as_ref()
                .filter(|_| bun_exists)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Not found".into()),
            command_description: if cfg!(target_os = "windows") {
                "Remove %USERPROFILE%\\.bun\\install\\cache".into()
            } else {
                "rm -rf ~/.bun/install/cache".into()
            },
            estimated_size_bytes: bun_size,
            is_available: bun_exists && bun_size.unwrap_or(0) > 0,
            is_selected: false,
        });

        // 2. Cargo Registry Cache (macOS, Linux, Windows)
        let cargo_cache = cargo_cache_dir();
        let cargo_exists = cargo_cache.as_ref().is_some_and(|p| p.exists());
        let cargo_size = cargo_cache
            .as_ref()
            .filter(|_| cargo_exists)
            .map(|p| directory_size(p));
        items.push(SystemCleanupItem {
            id: SystemCleanupKind::CargoCache,
            title: "Cargo Registry Cache".into(),
            subtitle: cargo_cache
                .as_ref()
                .filter(|_| cargo_exists)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Not found".into()),
            command_description: if cfg!(target_os = "windows") {
                "Remove %USERPROFILE%\\.cargo\\registry\\cache".into()
            } else {
                "rm -rf ~/.cargo/registry/cache".into()
            },
            estimated_size_bytes: cargo_size,
            is_available: cargo_exists && cargo_size.unwrap_or(0) > 0,
            is_selected: false,
        });

        // 3. npm Cache (macOS, Linux, Windows)
        let npm_cache = npm_cache_dir();
        let npm_exists = npm_cache.as_ref().is_some_and(|p| p.exists());
        let npm_size = npm_cache
            .as_ref()
            .filter(|_| npm_exists)
            .map(|p| directory_size(p));
        items.push(SystemCleanupItem {
            id: SystemCleanupKind::NpmCache,
            title: "npm Cache".into(),
            subtitle: npm_cache
                .as_ref()
                .filter(|_| npm_exists)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Not found".into()),
            command_description: if cfg!(target_os = "windows") {
                "Remove %LOCALAPPDATA%\\npm-cache".into()
            } else {
                "rm -rf ~/.npm/_cacache".into()
            },
            estimated_size_bytes: npm_size,
            is_available: npm_exists && npm_size.unwrap_or(0) > 0,
            is_selected: false,
        });

        // 4. Xcode DerivedData (macOS only)
        #[cfg(target_os = "macos")]
        {
            let derived = xcode_derived_data_dir();
            let exists = derived.as_ref().is_some_and(|p| p.exists());
            let size = derived
                .as_ref()
                .filter(|_| exists)
                .map(|p| directory_size(p));
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::XcodeDerivedData,
                title: "Xcode DerivedData".into(),
                subtitle: derived
                    .as_ref()
                    .filter(|_| exists)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Not found".into()),
                command_description: "rm -rf ~/Library/Developer/Xcode/DerivedData".into(),
                estimated_size_bytes: size,
                is_available: exists && size.unwrap_or(0) > 0,
                is_selected: false,
            });
        }

        // 5. Homebrew Cleanup (macOS & Linux)
        #[cfg(not(target_os = "windows"))]
        {
            let brew = find_executable(
                "brew",
                &[
                    "/opt/homebrew/bin/brew",
                    "/usr/local/bin/brew",
                    "/home/linuxbrew/.linuxbrew/bin/brew",
                ],
            );
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::Homebrew,
                title: "Homebrew Cleanup".into(),
                subtitle: if brew.is_some() {
                    "Remove old formula versions and downloads".into()
                } else {
                    "Homebrew not installed".into()
                },
                command_description: "brew cleanup --prune=all".into(),
                estimated_size_bytes: None,
                is_available: brew.is_some(),
                is_selected: false,
            });
        }

        // 6. Nix Garbage Collection & Store Optimise (macOS & Linux)
        #[cfg(not(target_os = "windows"))]
        {
            let nix_gc = find_executable(
                "nix-collect-garbage",
                &[
                    "/nix/var/nix/profiles/default/bin/nix-collect-garbage",
                    "/run/current-system/sw/bin/nix-collect-garbage",
                ],
            );
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::NixGc,
                title: "Nix Garbage Collection".into(),
                subtitle: if nix_gc.is_some() {
                    format!("Delete generations older than {nix_gc_days} days")
                } else {
                    "Nix not installed".into()
                },
                command_description: format!(
                    "nix-collect-garbage --delete-older-than {nix_gc_days}d"
                ),
                estimated_size_bytes: None,
                is_available: nix_gc.is_some(),
                is_selected: false,
            });

            let nix = find_executable(
                "nix",
                &[
                    "/nix/var/nix/profiles/default/bin/nix",
                    "/run/current-system/sw/bin/nix",
                ],
            );
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::NixOptimise,
                title: "Nix Store Optimise".into(),
                subtitle: if nix.is_some() {
                    "Hardlink identical files in /nix/store".into()
                } else {
                    "Nix not installed".into()
                },
                command_description: "nix store optimise".into(),
                estimated_size_bytes: None,
                is_available: nix.is_some(),
                is_selected: false,
            });
        }

        // 7. Flatpak Unused Runtimes (Linux only)
        #[cfg(target_os = "linux")]
        {
            let flatpak = find_executable("flatpak", &["/usr/bin/flatpak"]);
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::FlatpakUnused,
                title: "Flatpak Unused Runtimes".into(),
                subtitle: if flatpak.is_some() {
                    "Remove unused Flatpak runtimes and extensions".into()
                } else {
                    "Flatpak not installed".into()
                },
                command_description: "flatpak uninstall --unused -y".into(),
                estimated_size_bytes: None,
                is_available: flatpak.is_some(),
                is_selected: false,
            });
        }

        // 8. Scoop Cache (Windows only)
        #[cfg(target_os = "windows")]
        {
            let scoop = find_executable("scoop", &[]);
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::ScoopCache,
                title: "Scoop Download Cache".into(),
                subtitle: if scoop.is_some() {
                    "Clear cached installer downloads from Scoop".into()
                } else {
                    "Scoop not installed".into()
                },
                command_description: "scoop cache rm *".into(),
                estimated_size_bytes: None,
                is_available: scoop.is_some(),
                is_selected: false,
            });
        }

        let _ = nix_gc_days;
        items
    }

    pub fn delete_directory(
        &self,
        path: &Path,
        mode: CleanMode,
        expected_size: u64,
    ) -> CleanupLogEntry {
        let target = path.to_string_lossy().into_owned();
        match mode {
            CleanMode::MoveToTrash => match rune::trash_paths([path]) {
                Ok(()) => CleanupLogEntry::new(
                    next_log_id(),
                    target,
                    Some(expected_size),
                    true,
                    if cfg!(target_os = "windows") {
                        "Moved to Recycle Bin"
                    } else {
                        "Moved to Trash"
                    },
                ),
                Err(err) => {
                    CleanupLogEntry::new(next_log_id(), target, None, false, err.to_string())
                }
            },
            CleanMode::DeletePermanently => match remove_dir_all_force(path) {
                Ok(()) => CleanupLogEntry::new(
                    next_log_id(),
                    target,
                    Some(expected_size),
                    true,
                    "Deleted permanently",
                ),
                Err(err) => {
                    CleanupLogEntry::new(next_log_id(), target, None, false, err.to_string())
                }
            },
        }
    }

    pub fn run_system_cleanup(
        &self,
        item: &SystemCleanupItem,
        mode: CleanMode,
        nix_gc_days: u32,
    ) -> CleanupLogEntry {
        match item.id {
            SystemCleanupKind::BunCache => match bun_cache_dir() {
                Some(path) => {
                    self.delete_directory(&path, mode, item.estimated_size_bytes.unwrap_or(0))
                }
                None => CleanupLogEntry::new(
                    next_log_id(),
                    &item.title,
                    None,
                    false,
                    "Home directory not found",
                ),
            },
            SystemCleanupKind::CargoCache => match cargo_cache_dir() {
                Some(path) => {
                    self.delete_directory(&path, mode, item.estimated_size_bytes.unwrap_or(0))
                }
                None => CleanupLogEntry::new(
                    next_log_id(),
                    &item.title,
                    None,
                    false,
                    "Cargo cache directory not found",
                ),
            },
            SystemCleanupKind::NpmCache => match npm_cache_dir() {
                Some(path) => {
                    self.delete_directory(&path, mode, item.estimated_size_bytes.unwrap_or(0))
                }
                None => CleanupLogEntry::new(
                    next_log_id(),
                    &item.title,
                    None,
                    false,
                    "npm cache directory not found",
                ),
            },
            SystemCleanupKind::XcodeDerivedData => match xcode_derived_data_dir() {
                Some(path) => {
                    self.delete_directory(&path, mode, item.estimated_size_bytes.unwrap_or(0))
                }
                None => CleanupLogEntry::new(
                    next_log_id(),
                    &item.title,
                    None,
                    false,
                    "DerivedData directory not found",
                ),
            },
            SystemCleanupKind::Homebrew => {
                let Some(brew) = find_executable(
                    "brew",
                    &[
                        "/opt/homebrew/bin/brew",
                        "/usr/local/bin/brew",
                        "/home/linuxbrew/.linuxbrew/bin/brew",
                    ],
                ) else {
                    return CleanupLogEntry::new(
                        next_log_id(),
                        &item.title,
                        None,
                        false,
                        "brew not found",
                    );
                };
                run_process(&brew, &["cleanup", "--prune=all"], &item.title)
            }
            SystemCleanupKind::NixGc => {
                let Some(nix_gc) = find_executable(
                    "nix-collect-garbage",
                    &[
                        "/nix/var/nix/profiles/default/bin/nix-collect-garbage",
                        "/run/current-system/sw/bin/nix-collect-garbage",
                    ],
                ) else {
                    return CleanupLogEntry::new(
                        next_log_id(),
                        &item.title,
                        None,
                        false,
                        "nix-collect-garbage not found",
                    );
                };
                let age = format!("{nix_gc_days}d");
                run_process(&nix_gc, &["--delete-older-than", &age], &item.title)
            }
            SystemCleanupKind::NixOptimise => {
                let Some(nix) = find_executable(
                    "nix",
                    &[
                        "/nix/var/nix/profiles/default/bin/nix",
                        "/run/current-system/sw/bin/nix",
                    ],
                ) else {
                    return CleanupLogEntry::new(
                        next_log_id(),
                        &item.title,
                        None,
                        false,
                        "nix not found",
                    );
                };
                run_process(&nix, &["store", "optimise"], &item.title)
            }
            SystemCleanupKind::FlatpakUnused => {
                let Some(flatpak) = find_executable("flatpak", &["/usr/bin/flatpak"]) else {
                    return CleanupLogEntry::new(
                        next_log_id(),
                        &item.title,
                        None,
                        false,
                        "flatpak not found",
                    );
                };
                run_process(&flatpak, &["uninstall", "--unused", "-y"], &item.title)
            }
            SystemCleanupKind::ScoopCache => {
                let Some(scoop) = find_executable("scoop", &[]) else {
                    return CleanupLogEntry::new(
                        next_log_id(),
                        &item.title,
                        None,
                        false,
                        "scoop not found",
                    );
                };
                run_process(&scoop, &["cache", "rm", "*"], &item.title)
            }
        }
    }
}

fn bun_cache_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(".bun").join("install").join("cache"))
}

fn cargo_cache_dir() -> Option<PathBuf> {
    if let Ok(cargo_home) = env::var("CARGO_HOME")
        && !cargo_home.is_empty()
    {
        return Some(PathBuf::from(cargo_home).join("registry").join("cache"));
    }
    Some(home_dir()?.join(".cargo").join("registry").join("cache"))
}

fn npm_cache_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = env::var("LOCALAPPDATA")
            && !local_app_data.is_empty()
        {
            return Some(PathBuf::from(local_app_data).join("npm-cache"));
        }
        Some(home_dir()?.join("AppData").join("Local").join("npm-cache"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(home_dir()?.join(".npm").join("_cacache"))
    }
}

fn xcode_derived_data_dir() -> Option<PathBuf> {
    Some(
        home_dir()?
            .join("Library")
            .join("Developer")
            .join("Xcode")
            .join("DerivedData"),
    )
}

fn remove_dir_all_force(path: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            // Clear read-only flags (common on Windows or immutable cache files) and retry once.
            clear_readonly_recursive(path);
            fs::remove_dir_all(path).map_err(|_| first_err)
        }
    }
}

fn make_owner_writable(path: &Path, meta: &fs::Metadata) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = meta.permissions();
        let mode = perms.mode();
        if mode & 0o200 == 0 {
            perms.set_mode(mode | 0o200);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let mut perms = meta.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn clear_readonly_recursive(root: &Path) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(meta) = fs::metadata(&dir) {
            make_owner_writable(&dir, &meta);
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = entry.metadata() {
                make_owner_writable(&path, &meta);
                if meta.is_dir() {
                    stack.push(path);
                }
            }
        }
    }
}

fn run_process(executable: &Path, arguments: &[&str], title: &str) -> CleanupLogEntry {
    match Command::new(executable).args(arguments).output() {
        Ok(output) => {
            let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.trim().is_empty() {
                if !combined.is_empty() {
                    combined.push('\n');
                }
                combined.push_str(stderr.trim());
            }
            let trimmed = combined.trim();
            let succeeded = output.status.success();
            let detail = if trimmed.is_empty() {
                if succeeded {
                    "Completed".to_string()
                } else {
                    format!("Exited with code {}", output.status.code().unwrap_or(-1))
                }
            } else {
                tail_chars(trimmed, 240)
            };
            CleanupLogEntry::new(next_log_id(), title, None, succeeded, detail)
        }
        Err(err) => CleanupLogEntry::new(next_log_id(), title, None, false, err.to_string()),
    }
}

fn tail_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        s.chars().skip(count - max_chars).collect()
    }
}

pub fn find_executable(name: &str, extra_paths: &[&str]) -> Option<PathBuf> {
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            if let Some(found) = check_executable_in_dir(&dir, name) {
                return Some(found);
            }
        }
    }
    for extra in extra_paths {
        let p = PathBuf::from(extra);
        if is_executable(&p) {
            return Some(p);
        }
    }
    None
}

fn check_executable_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if is_executable(&direct) {
        return Some(direct);
    }
    #[cfg(target_os = "windows")]
    {
        for ext in [".exe", ".cmd", ".bat", ".ps1"] {
            let candidate = dir.join(format!("{name}{ext}"));
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permanent_deletion_removes_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("node_modules");
        fs::create_dir_all(target.join("pkg")).unwrap();
        fs::write(target.join("pkg/a.js"), b"hello").unwrap();

        let cleaner = SystemCleaner::new();
        let entry = cleaner.delete_directory(&target, CleanMode::DeletePermanently, 5);
        assert!(entry.succeeded);
        assert_eq!(entry.freed_bytes, Some(5));
        assert!(!target.exists());
    }
}
