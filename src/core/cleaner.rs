use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::config::{abbreviate_home, home_dir};
use super::models::{CleanMode, CleanupOutcome, DiskSpace, SystemCleanupItem, SystemCleanupKind};
use super::scanner::directory_size_info;

struct DirCacheSpec {
    id: SystemCleanupKind,
    title: &'static str,
    paths: Vec<PathBuf>,
    command_description: String,
    subtitle_hint: Option<String>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemCleaner;

impl SystemCleaner {
    pub fn new() -> Self {
        Self
    }

    pub fn detect_items(&self, nix_gc_days: u32) -> Vec<SystemCleanupItem> {
        let mut dir_specs: Vec<DirCacheSpec> = Vec::new();

        // Cross-platform directory caches
        if let Some(path) = bun_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::BunCache,
                title: "Bun Global Cache",
                paths: vec![path],
                command_description: if cfg!(target_os = "windows") {
                    "Remove %USERPROFILE%\\.bun\\install\\cache".into()
                } else {
                    "rm -rf ~/.bun/install/cache".into()
                },
                subtitle_hint: None,
            });
        }

        if let Some(path) = cargo_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::CargoCache,
                title: "Cargo Registry Cache",
                paths: vec![path],
                command_description: if cfg!(target_os = "windows") {
                    "Remove %USERPROFILE%\\.cargo\\registry\\cache".into()
                } else {
                    "rm -rf ~/.cargo/registry/cache".into()
                },
                subtitle_hint: None,
            });
        }

        let cargo_src_paths = cargo_sources_dirs();
        if !cargo_src_paths.is_empty() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::CargoSources,
                title: "Cargo Extracted Sources & Git Checkouts",
                paths: cargo_src_paths,
                command_description: if cfg!(target_os = "windows") {
                    "Remove %USERPROFILE%\\.cargo\\registry\\src & git\\checkouts".into()
                } else {
                    "rm -rf ~/.cargo/registry/src ~/.cargo/git/checkouts".into()
                },
                subtitle_hint: Some(
                    "Extracted crate sources and git checkouts (re-extracted on demand)".into(),
                ),
            });
        }

        if let Some(path) = npm_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::NpmCache,
                title: "npm Cache",
                paths: vec![path],
                command_description: if cfg!(target_os = "windows") {
                    "Remove %LOCALAPPDATA%\\npm-cache".into()
                } else {
                    "rm -rf ~/.npm/_cacache".into()
                },
                subtitle_hint: None,
            });
        }

        if let Some(path) = pnpm_store_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::PnpmStore,
                title: "pnpm Content-Addressable Store",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: None,
            });
        }

        if let Some(path) = yarn_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::YarnCache,
                title: "Yarn Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: None,
            });
        }

        if let Some(path) = gradle_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::GradleCache,
                title: "Gradle Global Cache",
                paths: vec![path],
                command_description: if cfg!(target_os = "windows") {
                    "Remove %USERPROFILE%\\.gradle\\caches".into()
                } else {
                    "rm -rf ~/.gradle/caches".into()
                },
                subtitle_hint: None,
            });
        }

        if let Some(path) = maven_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::MavenCache,
                title: "Maven Local Repository",
                paths: vec![path],
                command_description: if cfg!(target_os = "windows") {
                    "Remove %USERPROFILE%\\.m2\\repository".into()
                } else {
                    "rm -rf ~/.m2/repository".into()
                },
                subtitle_hint: Some(
                    "Downloaded Java/Kotlin Maven artifacts (re-downloaded on demand)".into(),
                ),
            });
        }

        if let Some(path) = uv_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::UvCache,
                title: "uv Python Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: None,
            });
        }

        if let Some(path) = pip_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::PipCache,
                title: "pip Wheel & HTTP Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: None,
            });
        }

        if let Some(path) = poetry_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::PoetryCache,
                title: "Poetry Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: Some("Cached Python wheels and artifacts from Poetry".into()),
            });
        }

        if let Some(path) = go_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::GoCache,
                title: "Go Build Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: None,
            });
        }

        if let Some(path) = go_mod_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::GoModCache,
                title: "Go Module Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: Some("Downloaded Go modules (re-downloaded on demand)".into()),
            });
        }

        if let Some(path) = playwright_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::PlaywrightCache,
                title: "Playwright Browser Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: Some(
                    "Downloaded browser binaries (re-installed via playwright install)".into(),
                ),
            });
        }

        if let Some(path) = huggingface_cache_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::HuggingFaceCache,
                title: "HuggingFace Model Cache",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: Some(
                    "Cached ML model weights and tokenizers (re-downloaded on demand)".into(),
                ),
            });
        }

        if let Some(path) = ollama_models_dir() {
            dir_specs.push(DirCacheSpec {
                id: SystemCleanupKind::OllamaModels,
                title: "Ollama Models",
                paths: vec![path.clone()],
                command_description: format!("Remove {}", abbreviate_home(&path.to_string_lossy())),
                subtitle_hint: Some(
                    "Downloaded local LLM weights (re-pull with ollama pull)".into(),
                ),
            });
        }

        #[cfg(target_os = "macos")]
        {
            if let Some(path) = xcode_derived_data_dir() {
                dir_specs.push(DirCacheSpec {
                    id: SystemCleanupKind::XcodeDerivedData,
                    title: "Xcode DerivedData",
                    paths: vec![path],
                    command_description: "rm -rf ~/Library/Developer/Xcode/DerivedData".into(),
                    subtitle_hint: None,
                });
            }
            if let Some(path) = xcode_archives_dir() {
                dir_specs.push(DirCacheSpec {
                    id: SystemCleanupKind::XcodeArchives,
                    title: "Xcode Archives",
                    paths: vec![path],
                    command_description: "rm -rf ~/Library/Developer/Xcode/Archives".into(),
                    subtitle_hint: Some("Old .xcarchive builds".into()),
                });
            }
            if let Some(path) = cocoapods_cache_dir() {
                dir_specs.push(DirCacheSpec {
                    id: SystemCleanupKind::CocoaPodsCache,
                    title: "CocoaPods Cache",
                    paths: vec![path],
                    command_description: "rm -rf ~/Library/Caches/CocoaPods".into(),
                    subtitle_hint: None,
                });
            }
        }

        // Measure all existing directory caches in parallel for fast detection.
        let mut items: Vec<SystemCleanupItem> = std::thread::scope(|scope| {
            let handles: Vec<_> = dir_specs
                .into_iter()
                .map(|spec| {
                    scope.spawn(move || {
                        let existing: Vec<PathBuf> =
                            spec.paths.into_iter().filter(|p| p.exists()).collect();
                        let (total_size, shared_clone_bytes) = if existing.is_empty() {
                            (None, 0)
                        } else {
                            let mut reclaimable = 0u64;
                            let mut shared = 0u64;
                            for p in &existing {
                                let info = directory_size_info(p);
                                reclaimable = reclaimable.saturating_add(info.reclaimable_bytes);
                                shared = shared.saturating_add(info.shared_clone_bytes());
                            }
                            (Some(reclaimable), shared)
                        };
                        let is_available = total_size.unwrap_or(0) > 0 || shared_clone_bytes > 0;
                        let subtitle = if let Some(hint) = spec.subtitle_hint
                            && is_available
                        {
                            hint
                        } else if !existing.is_empty() {
                            existing
                                .iter()
                                .map(|p| abbreviate_home(&p.to_string_lossy()))
                                .collect::<Vec<_>>()
                                .join(", ")
                        } else {
                            "Not found".into()
                        };
                        SystemCleanupItem {
                            id: spec.id,
                            title: spec.title.into(),
                            subtitle,
                            command_description: spec.command_description,
                            estimated_size_bytes: total_size,
                            shared_clone_bytes,
                            is_available,
                            is_selected: false,
                        }
                    })
                })
                .collect();

            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });

        // macOS Simulator caches & unavailable simulators
        #[cfg(target_os = "macos")]
        {
            let sim_cache = xcode_simulator_cache_dir();
            let sim_cache_exists = sim_cache.as_ref().is_some_and(|p| p.exists());
            let sim_info = sim_cache
                .as_ref()
                .filter(|_| sim_cache_exists)
                .map(|p| directory_size_info(p));
            let sim_size = sim_info.map(|i| i.reclaimable_bytes);
            let sim_shared = sim_info.map(|i| i.shared_clone_bytes()).unwrap_or(0);
            let has_xcrun = find_host_executable("xcrun", &["/usr/bin/xcrun"]).is_some();
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::XcodeSimulators,
                title: "Xcode Simulators & Caches".into(),
                subtitle: if has_xcrun || sim_cache_exists {
                    "Delete unavailable simulators and CoreSimulator caches".into()
                } else {
                    "Xcode command line tools not found".into()
                },
                command_description:
                    "xcrun simctl delete unavailable && rm -rf CoreSimulator/Caches".into(),
                estimated_size_bytes: sim_size.filter(|&b| b > 0),
                shared_clone_bytes: sim_shared,
                is_available: has_xcrun || sim_size.unwrap_or(0) > 0 || sim_shared > 0,
                is_selected: false,
            });
        }

        // Docker / OrbStack / Colima build cache & dangling images (all platforms)
        {
            let docker = find_docker_executable();
            items.push(SystemCleanupItem {
                id: SystemCleanupKind::DockerPrune,
                title: "Docker / OrbStack Prune".into(),
                subtitle: if docker.is_some() {
                    "Remove stopped containers, dangling images, and unused build cache".into()
                } else {
                    "Docker not installed".into()
                },
                command_description: "docker system prune -f".into(),
                estimated_size_bytes: None,
                shared_clone_bytes: 0,
                is_available: docker.is_some(),
                is_selected: false,
            });
        }

        // Homebrew Cleanup (macOS & Linux)
        #[cfg(not(target_os = "windows"))]
        {
            let brew = find_host_executable(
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
                shared_clone_bytes: 0,
                is_available: brew.is_some(),
                is_selected: false,
            });
        }

        // Nix Garbage Collection & Store Optimise (macOS & Linux)
        #[cfg(not(target_os = "windows"))]
        {
            let nix_gc = find_host_executable(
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
                shared_clone_bytes: 0,
                is_available: nix_gc.is_some(),
                is_selected: false,
            });

            let nix = find_host_executable(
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
                shared_clone_bytes: 0,
                is_available: nix.is_some(),
                is_selected: false,
            });
        }

        // Flatpak Unused Runtimes (Linux only)
        #[cfg(target_os = "linux")]
        {
            let flatpak = find_host_executable("flatpak", &["/usr/bin/flatpak"]);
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
                shared_clone_bytes: 0,
                is_available: flatpak.is_some(),
                is_selected: false,
            });
        }

        // Scoop Cache (Windows only)
        #[cfg(target_os = "windows")]
        {
            let scoop = find_host_executable("scoop", &[]);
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
                shared_clone_bytes: 0,
                is_available: scoop.is_some(),
                is_selected: false,
            });
        }

        let _ = nix_gc_days;

        // Sort available items first, largest caches at the top, CLI tasks after.
        items.sort_by(|lhs, rhs| {
            rhs.is_available
                .cmp(&lhs.is_available)
                .then_with(|| {
                    rhs.estimated_size_bytes
                        .unwrap_or(0)
                        .cmp(&lhs.estimated_size_bytes.unwrap_or(0))
                })
                .then_with(|| rhs.shared_clone_bytes.cmp(&lhs.shared_clone_bytes))
                .then_with(|| lhs.title.cmp(&rhs.title))
        });

        items
    }

    pub fn delete_directory(
        &self,
        path: &Path,
        mode: CleanMode,
        expected_size: u64,
    ) -> CleanupOutcome {
        let target = path.to_string_lossy().into_owned();
        match mode {
            CleanMode::MoveToTrash => match rune::trash_paths([path]) {
                Ok(()) => CleanupOutcome::with_trash_flag(
                    target,
                    Some(expected_size),
                    true,
                    true,
                    if cfg!(target_os = "windows") {
                        "Moved to Recycle Bin (empty Recycle Bin to reclaim space)"
                    } else {
                        "Moved to Trash (empty Trash to reclaim space)"
                    },
                ),
                Err(err) => CleanupOutcome::new(target, None, false, err.to_string()),
            },
            CleanMode::DeletePermanently => match remove_dir_all_force(path) {
                Ok(()) => {
                    CleanupOutcome::new(target, Some(expected_size), true, "Deleted permanently")
                }
                Err(err) => CleanupOutcome::new(target, None, false, err.to_string()),
            },
        }
    }

    fn delete_directories(
        &self,
        paths: &[PathBuf],
        title: &str,
        mode: CleanMode,
        expected_size: u64,
    ) -> CleanupOutcome {
        let existing: Vec<&PathBuf> = paths.iter().filter(|p| p.exists()).collect();
        if existing.is_empty() {
            return CleanupOutcome::new(title, Some(0), true, "Already clean");
        }
        if existing.len() == 1 {
            return self.delete_directory(existing[0], mode, expected_size);
        }

        match mode {
            CleanMode::MoveToTrash => {
                let refs: Vec<&Path> = existing.iter().map(|p| p.as_path()).collect();
                match rune::trash_paths(refs) {
                    Ok(()) => CleanupOutcome::with_trash_flag(
                        title,
                        Some(expected_size),
                        true,
                        true,
                        if cfg!(target_os = "windows") {
                            "Moved to Recycle Bin (empty Recycle Bin to reclaim space)"
                        } else {
                            "Moved to Trash (empty Trash to reclaim space)"
                        },
                    ),
                    Err(err) => CleanupOutcome::new(title, None, false, err.to_string()),
                }
            }
            CleanMode::DeletePermanently => {
                let mut errors = Vec::new();
                for path in existing {
                    if let Err(err) = remove_dir_all_force(path) {
                        errors.push(format!("{}: {err}", path.display()));
                    }
                }
                if errors.is_empty() {
                    CleanupOutcome::new(title, Some(expected_size), true, "Deleted permanently")
                } else {
                    CleanupOutcome::new(title, None, false, errors.join("; "))
                }
            }
        }
    }

    pub fn run_system_cleanup(
        &self,
        item: &SystemCleanupItem,
        mode: CleanMode,
        nix_gc_days: u32,
    ) -> CleanupOutcome {
        let expected = item.estimated_size_bytes.unwrap_or(0);
        match item.id {
            SystemCleanupKind::BunCache => match bun_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::CargoCache => match cargo_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::CargoSources => {
                let dirs = cargo_sources_dirs();
                self.delete_directories(&dirs, &item.title, mode, expected)
            }
            SystemCleanupKind::NpmCache => match npm_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::PnpmStore => match pnpm_store_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::YarnCache => match yarn_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::GradleCache => match gradle_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::MavenCache => match maven_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::UvCache => match uv_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::PipCache => match pip_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::PoetryCache => match poetry_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::GoCache => match go_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::GoModCache => match go_mod_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::PlaywrightCache => match playwright_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::HuggingFaceCache => match huggingface_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::OllamaModels => match ollama_models_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::XcodeDerivedData => match xcode_derived_data_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::XcodeArchives => match xcode_archives_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::CocoaPodsCache => match cocoapods_cache_dir() {
                Some(path) => self.delete_directory(&path, mode, expected),
                None => missing_dir_entry(&item.title),
            },
            SystemCleanupKind::XcodeSimulators => {
                let mut details = Vec::new();
                let mut all_ok = true;
                let mut trashed = false;
                if let Some(xcrun) = find_host_executable("xcrun", &["/usr/bin/xcrun"]) {
                    let cli_res =
                        run_host_process(&xcrun, &["simctl", "delete", "unavailable"], &item.title);
                    if !cli_res.succeeded {
                        all_ok = false;
                    }
                    details.push(cli_res.detail);
                }
                if let Some(cache) = xcode_simulator_cache_dir()
                    && cache.exists()
                {
                    let dir_res = self.delete_directory(&cache, mode, expected);
                    if !dir_res.succeeded {
                        all_ok = false;
                    }
                    trashed = dir_res.moved_to_trash;
                    details.push(dir_res.detail);
                }
                CleanupOutcome::with_trash_flag(
                    &item.title,
                    if all_ok && expected > 0 {
                        Some(expected)
                    } else {
                        None
                    },
                    trashed,
                    all_ok,
                    if details.is_empty() {
                        "Completed".into()
                    } else {
                        details.join("; ")
                    },
                )
            }
            SystemCleanupKind::DockerPrune => {
                let Some(docker) = find_docker_executable() else {
                    return CleanupOutcome::new(&item.title, None, false, "docker not found");
                };
                run_host_process(&docker, &["system", "prune", "-f"], &item.title)
            }
            SystemCleanupKind::Homebrew => {
                let Some(brew) = find_host_executable(
                    "brew",
                    &[
                        "/opt/homebrew/bin/brew",
                        "/usr/local/bin/brew",
                        "/home/linuxbrew/.linuxbrew/bin/brew",
                    ],
                ) else {
                    return CleanupOutcome::new(&item.title, None, false, "brew not found");
                };
                run_host_process(&brew, &["cleanup", "--prune=all"], &item.title)
            }
            SystemCleanupKind::NixGc => {
                let Some(nix_gc) = find_host_executable(
                    "nix-collect-garbage",
                    &[
                        "/nix/var/nix/profiles/default/bin/nix-collect-garbage",
                        "/run/current-system/sw/bin/nix-collect-garbage",
                    ],
                ) else {
                    return CleanupOutcome::new(
                        &item.title,
                        None,
                        false,
                        "nix-collect-garbage not found",
                    );
                };
                let age = format!("{nix_gc_days}d");
                run_host_process(&nix_gc, &["--delete-older-than", &age], &item.title)
            }
            SystemCleanupKind::NixOptimise => {
                let Some(nix) = find_host_executable(
                    "nix",
                    &[
                        "/nix/var/nix/profiles/default/bin/nix",
                        "/run/current-system/sw/bin/nix",
                    ],
                ) else {
                    return CleanupOutcome::new(&item.title, None, false, "nix not found");
                };
                run_host_process(&nix, &["store", "optimise"], &item.title)
            }
            SystemCleanupKind::FlatpakUnused => {
                let Some(flatpak) = find_host_executable("flatpak", &["/usr/bin/flatpak"]) else {
                    return CleanupOutcome::new(&item.title, None, false, "flatpak not found");
                };
                run_host_process(&flatpak, &["uninstall", "--unused", "-y"], &item.title)
            }
            SystemCleanupKind::ScoopCache => {
                let Some(scoop) = find_host_executable("scoop", &[]) else {
                    return CleanupOutcome::new(&item.title, None, false, "scoop not found");
                };
                run_host_process(&scoop, &["cache", "rm", "*"], &item.title)
            }
        }
    }
}

fn missing_dir_entry(title: &str) -> CleanupOutcome {
    CleanupOutcome::new(title, None, false, "Cache directory not found")
}

fn existing_probe_dir(path: &Path) -> Option<&Path> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if let Ok(meta) = fs::metadata(candidate) {
            return if meta.is_dir() {
                Some(candidate)
            } else {
                candidate.parent()
            };
        }
        current = candidate.parent();
    }
    None
}

/// Queries available and total bytes on the filesystem hosting `path`.
pub fn disk_space_for_path(path: &Path) -> Option<DiskSpace> {
    let probe_dir = existing_probe_dir(path)?;

    #[cfg(unix)]
    {
        let output = Command::new("df").arg("-kP").arg(probe_dir).output().ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let data_line = stdout.lines().nth(1)?;
        let cols: Vec<&str> = data_line.split_whitespace().collect();
        if cols.len() < 4 {
            return None;
        }
        let total_kb: u64 = cols[1].parse().ok()?;
        let avail_kb: u64 = cols[3].parse().ok()?;
        Some(DiskSpace {
            available_bytes: avail_kb.saturating_mul(1024),
            total_bytes: total_kb.saturating_mul(1024),
        })
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }

        let mut wide: Vec<u16> = probe_dir.as_os_str().encode_wide().collect();
        if wide.is_empty() {
            return None;
        }
        if !matches!(wide.last().copied(), Some(0x005C | 0x002F)) {
            wide.push(b'\\' as u16);
        }
        wide.push(0);

        let mut avail = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        // SAFETY: `wide` is a NUL-terminated UTF-16 directory path and all output pointers
        // reference valid, aligned `u64` stack locals (`ULARGE_INTEGER`).
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut total_free) };
        if ok != 0 && total > 0 {
            Some(DiskSpace {
                available_bytes: avail,
                total_bytes: total,
            })
        } else {
            None
        }
    }
    #[cfg(all(not(unix), not(target_os = "windows")))]
    {
        let _ = probe_dir;
        None
    }
}

/// Opens the system Trash / Recycle Bin folder so the user can review and empty it safely.
pub fn open_trash() -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let trash = home_dir()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "home not found"))?
            .join(".Trash");
        Command::new("open").arg(trash).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open").arg("trash:///").spawn()?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer.exe")
            .arg("shell:RecycleBinFolder")
            .spawn()?;
        Ok(())
    }
}

fn bun_cache_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(".bun").join("install").join("cache"))
}

fn cargo_home_dir() -> Option<PathBuf> {
    if let Ok(cargo_home) = env::var("CARGO_HOME")
        && !cargo_home.is_empty()
    {
        return Some(PathBuf::from(cargo_home));
    }
    Some(home_dir()?.join(".cargo"))
}

fn cargo_cache_dir() -> Option<PathBuf> {
    Some(cargo_home_dir()?.join("registry").join("cache"))
}

fn cargo_sources_dirs() -> Vec<PathBuf> {
    let Some(cargo_home) = cargo_home_dir() else {
        return Vec::new();
    };
    vec![
        cargo_home.join("registry").join("src"),
        cargo_home.join("git").join("checkouts"),
    ]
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

fn pnpm_store_dir() -> Option<PathBuf> {
    if let Ok(store) = env::var("PNPM_HOME")
        && !store.is_empty()
    {
        let p = PathBuf::from(store).join("store");
        if p.exists() {
            return Some(p);
        }
    }
    #[cfg(target_os = "macos")]
    {
        Some(home_dir()?.join("Library").join("pnpm").join("store"))
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = env::var("LOCALAPPDATA")
            && !local_app_data.is_empty()
        {
            return Some(PathBuf::from(local_app_data).join("pnpm").join("store"));
        }
        Some(
            home_dir()?
                .join("AppData")
                .join("Local")
                .join("pnpm")
                .join("store"),
        )
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Ok(xdg_data) = env::var("XDG_DATA_HOME")
            && !xdg_data.is_empty()
        {
            return Some(PathBuf::from(xdg_data).join("pnpm").join("store"));
        }
        Some(
            home_dir()?
                .join(".local")
                .join("share")
                .join("pnpm")
                .join("store"),
        )
    }
}

fn platform_cache_dir(mac_rel: &[&str], linux_rel: &[&str], win_rel: &[&str]) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let _ = (linux_rel, win_rel);
        let mut p = home_dir()?.join("Library").join("Caches");
        for seg in mac_rel {
            p.push(seg);
        }
        Some(p)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (mac_rel, linux_rel);
        let mut p = if let Ok(local) = env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            PathBuf::from(local)
        } else {
            home_dir()?.join("AppData").join("Local")
        };
        for seg in win_rel {
            p.push(seg);
        }
        Some(p)
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (mac_rel, win_rel);
        let mut p = if let Ok(xdg_cache) = env::var("XDG_CACHE_HOME")
            && !xdg_cache.is_empty()
        {
            PathBuf::from(xdg_cache)
        } else {
            home_dir()?.join(".cache")
        };
        for seg in linux_rel {
            p.push(seg);
        }
        Some(p)
    }
}

fn yarn_cache_dir() -> Option<PathBuf> {
    platform_cache_dir(&["Yarn"], &["yarn"], &["Yarn", "Cache"])
}

fn gradle_cache_dir() -> Option<PathBuf> {
    if let Ok(gradle_home) = env::var("GRADLE_USER_HOME")
        && !gradle_home.is_empty()
    {
        return Some(PathBuf::from(gradle_home).join("caches"));
    }
    Some(home_dir()?.join(".gradle").join("caches"))
}

fn maven_cache_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(".m2").join("repository"))
}

fn uv_cache_dir() -> Option<PathBuf> {
    if let Ok(uv_cache) = env::var("UV_CACHE_DIR")
        && !uv_cache.is_empty()
    {
        return Some(PathBuf::from(uv_cache));
    }
    platform_cache_dir(&["uv"], &["uv"], &["uv", "cache"])
}

fn pip_cache_dir() -> Option<PathBuf> {
    platform_cache_dir(&["pip"], &["pip"], &["pip", "Cache"])
}

fn poetry_cache_dir() -> Option<PathBuf> {
    if let Ok(poetry_cache) = env::var("POETRY_CACHE_DIR")
        && !poetry_cache.is_empty()
    {
        return Some(PathBuf::from(poetry_cache));
    }
    platform_cache_dir(&["pypoetry"], &["pypoetry"], &["pypoetry", "Cache"])
}

fn go_cache_dir() -> Option<PathBuf> {
    if let Ok(go_cache) = env::var("GOCACHE")
        && !go_cache.is_empty()
        && go_cache != "off"
    {
        return Some(PathBuf::from(go_cache));
    }
    platform_cache_dir(&["go-build"], &["go-build"], &["go-build"])
}

fn go_mod_cache_dir() -> Option<PathBuf> {
    if let Ok(mod_cache) = env::var("GOMODCACHE")
        && !mod_cache.is_empty()
    {
        return Some(PathBuf::from(mod_cache));
    }
    if let Ok(gopath) = env::var("GOPATH")
        && !gopath.is_empty()
    {
        let first = env::split_paths(&gopath).next()?;
        return Some(first.join("pkg").join("mod"));
    }
    Some(home_dir()?.join("go").join("pkg").join("mod"))
}

fn playwright_cache_dir() -> Option<PathBuf> {
    if let Ok(pw_path) = env::var("PLAYWRIGHT_BROWSERS_PATH")
        && !pw_path.is_empty()
        && pw_path != "0"
    {
        return Some(PathBuf::from(pw_path));
    }
    platform_cache_dir(&["ms-playwright"], &["ms-playwright"], &["ms-playwright"])
}

fn huggingface_cache_dir() -> Option<PathBuf> {
    if let Ok(hub_cache) = env::var("HF_HUB_CACHE")
        && !hub_cache.is_empty()
    {
        return Some(PathBuf::from(hub_cache));
    }
    if let Ok(hf_home) = env::var("HF_HOME")
        && !hf_home.is_empty()
    {
        return Some(PathBuf::from(hf_home).join("hub"));
    }
    if let Ok(xdg_cache) = env::var("XDG_CACHE_HOME")
        && !xdg_cache.is_empty()
    {
        return Some(PathBuf::from(xdg_cache).join("huggingface").join("hub"));
    }
    Some(home_dir()?.join(".cache").join("huggingface").join("hub"))
}

fn ollama_models_dir() -> Option<PathBuf> {
    if let Ok(models) = env::var("OLLAMA_MODELS")
        && !models.is_empty()
    {
        return Some(PathBuf::from(models));
    }
    Some(home_dir()?.join(".ollama").join("models"))
}

fn find_docker_executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        find_host_executable(
            "docker",
            &[r"C:\Program Files\Docker\Docker\resources\bin\docker.exe"],
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        find_host_executable(
            "docker",
            &[
                "/opt/homebrew/bin/docker",
                "/usr/local/bin/docker",
                "/usr/bin/docker",
                "/Applications/OrbStack.app/Contents/MacOS/xbin/docker",
            ],
        )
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

fn xcode_archives_dir() -> Option<PathBuf> {
    Some(
        home_dir()?
            .join("Library")
            .join("Developer")
            .join("Xcode")
            .join("Archives"),
    )
}

fn xcode_simulator_cache_dir() -> Option<PathBuf> {
    Some(
        home_dir()?
            .join("Library")
            .join("Developer")
            .join("CoreSimulator")
            .join("Caches"),
    )
}

fn cocoapods_cache_dir() -> Option<PathBuf> {
    Some(home_dir()?.join("Library").join("Caches").join("CocoaPods"))
}

fn remove_dir_all_force(path: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            clear_readonly_recursive(path);
            fs::remove_dir_all(path).map_err(|second_err| {
                if second_err.kind() == std::io::ErrorKind::NotFound {
                    first_err
                } else {
                    second_err
                }
            })
        }
    }
}

fn make_owner_writable(path: &Path, meta: &fs::Metadata) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = meta.permissions();
        let mode = perms.mode();
        let needed = if meta.is_dir() { 0o700 } else { 0o200 };
        if mode & needed != needed {
            perms.set_mode(mode | needed);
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

fn is_running_in_flatpak() -> bool {
    cfg!(target_os = "linux") && Path::new("/.flatpak-info").exists()
}

fn find_host_executable(name: &str, extra_paths: &[&str]) -> Option<PathBuf> {
    if is_running_in_flatpak() {
        let mut candidates = vec![name.to_string()];
        candidates.extend(extra_paths.iter().map(|s| (*s).to_string()));
        for candidate in candidates {
            let check = Command::new("flatpak-spawn")
                .args(["--host", "sh", "-c", "command -v \"$1\"", "_", &candidate])
                .output();
            if let Ok(output) = check
                && output.status.success()
            {
                let resolved = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !resolved.is_empty() {
                    return Some(PathBuf::from(resolved));
                }
            }
        }
        return None;
    }
    find_executable(name, extra_paths)
}

fn run_host_process(executable: &Path, arguments: &[&str], title: &str) -> CleanupOutcome {
    let result = if is_running_in_flatpak() {
        Command::new("flatpak-spawn")
            .arg("--host")
            .arg(executable)
            .args(arguments)
            .output()
    } else {
        Command::new(executable).args(arguments).output()
    };

    match result {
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
            let parsed_freed = if succeeded {
                parse_freed_bytes_from_output(trimmed)
            } else {
                None
            };
            let detail = if trimmed.is_empty() {
                if succeeded {
                    "Completed".to_string()
                } else {
                    format!("Exited with code {}", output.status.code().unwrap_or(-1))
                }
            } else {
                tail_chars(trimmed, 240)
            };
            CleanupOutcome::new(title, parsed_freed, succeeded, detail)
        }
        Err(err) => CleanupOutcome::new(title, None, false, err.to_string()),
    }
}

/// Best-effort parser for CLI tool summaries like `124 store paths deleted, 2.14 GiB freed`,
/// `This operation has freed approximately 312.4MB of disk space.`, or
/// `Total reclaimed space: 14.2GB` (Docker).
fn parse_freed_bytes_from_output(output: &str) -> Option<u64> {
    for line in output.lines().rev() {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("freed") && !lower.contains("reclaimed") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for i in 0..tokens.len() {
            let tok = tokens[i].trim_matches(|c: char| matches!(c, ',' | '.' | '(' | ')'));
            // Handle attached unit like "312.4MB" or "1.2GB"
            if let Some(bytes) = parse_size_token(tok) {
                return Some(bytes);
            }
            // Handle separated unit like "2.14" "GiB"
            if i + 1 < tokens.len() {
                let unit = tokens[i + 1].trim_matches(|c: char| matches!(c, ',' | '.' | '(' | ')'));
                if let Ok(num) = tok.parse::<f64>()
                    && let Some(mult) = unit_multiplier(unit)
                {
                    return Some((num * mult) as u64);
                }
            }
        }
    }
    None
}

fn parse_size_token(tok: &str) -> Option<u64> {
    let split = tok.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    if split == 0 {
        return None;
    }
    let num: f64 = tok[..split].parse().ok()?;
    let mult = unit_multiplier(&tok[split..])?;
    Some((num * mult) as u64)
}

fn unit_multiplier(unit: &str) -> Option<f64> {
    match unit.to_ascii_lowercase().as_str() {
        "b" | "bytes" => Some(1.0),
        "kb" => Some(1_000.0),
        "kib" => Some(1_024.0),
        "mb" => Some(1_000_000.0),
        "mib" => Some(1_048_576.0),
        "gb" => Some(1_000_000_000.0),
        "gib" => Some(1_073_741_824.0),
        "tb" => Some(1_000_000_000_000.0),
        "tib" => Some(1_099_511_627_776.0),
        _ => None,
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
        assert!(!entry.moved_to_trash);
        assert_eq!(entry.freed_bytes, Some(5));
        assert!(!target.exists());
    }

    #[test]
    fn parses_cli_freed_bytes_summaries() {
        let nix_out = "124 store paths deleted, 2.00 GiB freed";
        assert_eq!(
            parse_freed_bytes_from_output(nix_out),
            Some(2 * 1_073_741_824)
        );

        let brew_out = "==> This operation has freed approximately 312.5MB of disk space.";
        assert_eq!(parse_freed_bytes_from_output(brew_out), Some(312_500_000));

        let docker_out = "Deleted build cache objects:\nabc123\n\nTotal reclaimed space: 14.2GB\n";
        assert_eq!(
            parse_freed_bytes_from_output(docker_out),
            Some(14_200_000_000)
        );

        assert_eq!(parse_freed_bytes_from_output("Nothing to do"), None);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn queries_disk_space_for_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let space = disk_space_for_path(tmp.path()).expect("disk space query succeeds");
        assert!(space.total_bytes > 0);
        assert!(space.available_bytes <= space.total_bytes);

        let nested_missing = tmp.path().join("missing-folder").join("nested");
        let ancestor_space =
            disk_space_for_path(&nested_missing).expect("falls back to existing ancestor");
        assert_eq!(ancestor_space.total_bytes, space.total_bytes);
    }
}
