use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use rune::{AppHandle, FileDialogOptions, FileDialogRequest, TextEdit, Tx};

use crate::core::cleaner::SystemCleaner;
use crate::core::config::ConfigStore;
use crate::core::models::{
    ArtifactItem, ArtifactKind, CleanMode, CleanupLogEntry, RepoGroup, SystemCleanupItem,
    SystemCleanupKind, format_bytes,
};
use crate::core::scanner::RepoScanner;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriState {
    Unchecked,
    Indeterminate,
    Checked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThresholdField {
    Js,
    Rust,
    Android,
    Swift,
    Python,
    NixGc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingExclude {
    pub repo_id: String,
    pub display_name: String,
    pub root_path: PathBuf,
}

pub struct AppState {
    pub config_store: ConfigStore,
    pub config: crate::core::config::AppConfig,
    pub repos: Vec<RepoGroup>,
    pub system_items: Vec<SystemCleanupItem>,
    pub log_entries: Vec<CleanupLogEntry>,

    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub has_initial_scan: bool,
    pub status_message: String,

    pub is_search_expanded: bool,
    pub search_edit: TextEdit,

    pub show_confirm_clean: bool,
    pub show_settings: bool,
    pub show_log_sheet: bool,
    pub pending_exclude: Option<PendingExclude>,
    pub exclude_error: Option<String>,

    pub collapsed_repo_ids: HashSet<String>,
    pub is_root_expanded: bool,
    pub is_repos_section_expanded: bool,
    pub is_system_section_expanded: bool,

    pub app_handle: Option<AppHandle<AppState>>,
    pub scan_generation: u64,
    pub now_override: Option<SystemTime>,
}

impl Default for AppState {
    fn default() -> Self {
        let config_store = ConfigStore::new();
        let config = config_store.load();
        Self {
            config_store,
            config,
            repos: Vec::new(),
            system_items: Vec::new(),
            log_entries: Vec::new(),
            is_scanning: false,
            is_cleaning: false,
            has_initial_scan: false,
            status_message: "Ready to scan".into(),
            is_search_expanded: false,
            search_edit: TextEdit::new(""),
            show_confirm_clean: false,
            show_settings: false,
            show_log_sheet: false,
            pending_exclude: None,
            exclude_error: None,
            collapsed_repo_ids: HashSet::new(),
            is_root_expanded: true,
            is_repos_section_expanded: true,
            is_system_section_expanded: true,
            app_handle: None,
            scan_generation: 0,
            now_override: None,
        }
    }
}

impl AppState {
    pub fn with_config_store(config_store: ConfigStore) -> Self {
        let config = config_store.load();
        Self {
            config_store,
            config,
            ..Self::default()
        }
    }

    pub fn now(&self) -> SystemTime {
        self.now_override.unwrap_or_else(SystemTime::now)
    }

    pub fn search_query(&self) -> &str {
        &self.search_edit.text
    }

    pub fn save_config(&self) {
        let _ = self.config_store.save(&self.config);
    }

    pub fn filtered_repos(&self) -> Vec<&RepoGroup> {
        let query = self.search_query().trim().to_lowercase();
        self.repos
            .iter()
            .filter(|repo| {
                if self.config.show_stale_only && !repo.has_stale_artifacts() {
                    return false;
                }
                if !query.is_empty() {
                    let matches_name = repo.display_name.to_lowercase().contains(&query);
                    let matches_path = repo
                        .root_path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query);
                    if !matches_name && !matches_path {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    pub fn filtered_repos_total_bytes(&self) -> u64 {
        self.filtered_repos()
            .into_iter()
            .map(RepoGroup::total_size_bytes)
            .sum()
    }

    pub fn system_total_bytes(&self) -> u64 {
        self.system_items
            .iter()
            .filter_map(|i| i.estimated_size_bytes)
            .sum()
    }

    pub fn selected_artifact_count(&self) -> usize {
        self.repos
            .iter()
            .map(|r| r.artifacts.iter().filter(|a| a.is_selected).count())
            .sum()
    }

    pub fn selected_system_count(&self) -> usize {
        self.system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .count()
    }

    pub fn selected_bytes(&self) -> u64 {
        let repo_bytes: u64 = self.repos.iter().map(RepoGroup::selected_size_bytes).sum();
        let sys_bytes: u64 = self
            .system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .filter_map(|i| i.estimated_size_bytes)
            .sum();
        repo_bytes + sys_bytes
    }

    pub fn has_selection(&self) -> bool {
        self.selected_artifact_count() > 0 || self.selected_system_count() > 0
    }

    pub fn root_checkbox_state(&self) -> TriState {
        let visible = self.filtered_repos();
        let artifact_total: usize = visible.iter().map(|r| r.artifacts.len()).sum();
        let available_sys: Vec<_> = self
            .system_items
            .iter()
            .filter(|i| i.is_available)
            .collect();
        let total = artifact_total + available_sys.len();
        if total == 0 {
            return TriState::Unchecked;
        }
        let selected_artifacts: usize = visible
            .iter()
            .map(|r| r.artifacts.iter().filter(|a| a.is_selected).count())
            .sum();
        let selected_sys = available_sys.iter().filter(|i| i.is_selected).count();
        let selected = selected_artifacts + selected_sys;
        if selected == 0 {
            TriState::Unchecked
        } else if selected == total {
            TriState::Checked
        } else {
            TriState::Indeterminate
        }
    }

    pub fn repositories_checkbox_state(&self) -> TriState {
        let visible = self.filtered_repos();
        let total: usize = visible.iter().map(|r| r.artifacts.len()).sum();
        if total == 0 {
            return TriState::Unchecked;
        }
        let selected: usize = visible
            .iter()
            .map(|r| r.artifacts.iter().filter(|a| a.is_selected).count())
            .sum();
        if selected == 0 {
            TriState::Unchecked
        } else if selected == total {
            TriState::Checked
        } else {
            TriState::Indeterminate
        }
    }

    pub fn system_checkbox_state(&self) -> TriState {
        let available: Vec<_> = self
            .system_items
            .iter()
            .filter(|i| i.is_available)
            .collect();
        if available.is_empty() {
            return TriState::Unchecked;
        }
        let selected = available.iter().filter(|i| i.is_selected).count();
        if selected == 0 {
            TriState::Unchecked
        } else if selected == available.len() {
            TriState::Checked
        } else {
            TriState::Indeterminate
        }
    }

    pub fn repo_checkbox_state(repo: &RepoGroup) -> TriState {
        let total = repo.artifacts.len();
        if total == 0 {
            return TriState::Unchecked;
        }
        let selected = repo.artifacts.iter().filter(|a| a.is_selected).count();
        if selected == 0 {
            TriState::Unchecked
        } else if selected == total {
            TriState::Checked
        } else {
            TriState::Indeterminate
        }
    }

    pub fn toggle_all_targets_selection(&mut self) {
        let visible_ids: HashSet<String> = self
            .filtered_repos()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        let should_select = self.root_checkbox_state() != TriState::Checked;

        for repo in &mut self.repos {
            if visible_ids.contains(&repo.id) {
                for art in &mut repo.artifacts {
                    art.is_selected = should_select;
                }
            }
        }
        for item in &mut self.system_items {
            if item.is_available {
                item.is_selected = should_select;
            }
        }
    }

    pub fn toggle_all_filtered_repos_selection(&mut self) {
        let visible_ids: HashSet<String> = self
            .filtered_repos()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        let should_select = self.repositories_checkbox_state() != TriState::Checked;
        for repo in &mut self.repos {
            if visible_ids.contains(&repo.id) {
                for art in &mut repo.artifacts {
                    art.is_selected = should_select;
                }
            }
        }
    }

    pub fn toggle_all_system_items_selection(&mut self) {
        let should_select = self.system_checkbox_state() != TriState::Checked;
        for item in &mut self.system_items {
            if item.is_available {
                item.is_selected = should_select;
            }
        }
    }

    pub fn toggle_repo_selection(&mut self, repo_id: &str) {
        if let Some(repo) = self.repos.iter_mut().find(|r| r.id == repo_id) {
            let all_selected = repo.artifacts.iter().all(|a| a.is_selected);
            for art in &mut repo.artifacts {
                art.is_selected = !all_selected;
            }
        }
    }

    pub fn toggle_artifact_selection(&mut self, repo_id: &str, artifact_id: &str) {
        if let Some(repo) = self.repos.iter_mut().find(|r| r.id == repo_id)
            && let Some(art) = repo.artifacts.iter_mut().find(|a| a.id == artifact_id)
        {
            art.is_selected = !art.is_selected;
        }
    }

    pub fn toggle_repo_expanded(&mut self, repo_id: &str) {
        if !self.collapsed_repo_ids.remove(repo_id) {
            self.collapsed_repo_ids.insert(repo_id.to_string());
        }
    }

    pub fn toggle_pin(&mut self, repo_id: &str) {
        if let Some(repo) = self.repos.iter_mut().find(|r| r.id == repo_id) {
            repo.is_pinned = !repo.is_pinned;
            if repo.is_pinned {
                self.config.pinned_repo_paths.insert(repo.id.clone());
                for art in &mut repo.artifacts {
                    art.is_selected = false;
                }
            } else {
                self.config.pinned_repo_paths.remove(&repo.id);
            }
            self.save_config();
        }
    }

    pub fn toggle_system_item(&mut self, kind: SystemCleanupKind) {
        if let Some(item) = self.system_items.iter_mut().find(|i| i.id == kind)
            && item.is_available
        {
            item.is_selected = !item.is_selected;
        }
    }

    pub fn select_all_stale(&mut self) {
        for repo in &mut self.repos {
            let pinned = repo.is_pinned;
            for art in &mut repo.artifacts {
                art.is_selected = !pinned && art.is_stale;
            }
        }
    }

    pub fn deselect_all(&mut self) {
        for repo in &mut self.repos {
            for art in &mut repo.artifacts {
                art.is_selected = false;
            }
        }
        for item in &mut self.system_items {
            item.is_selected = false;
        }
    }

    pub fn request_exclude_repo(&mut self, repo_id: &str) {
        if self.is_scanning || self.is_cleaning {
            return;
        }
        if let Some(repo) = self.repos.iter().find(|r| r.id == repo_id) {
            self.pending_exclude = Some(PendingExclude {
                repo_id: repo.id.clone(),
                display_name: repo.display_name.clone(),
                root_path: repo.root_path.clone(),
            });
            self.exclude_error = None;
        }
    }

    pub fn confirm_exclude_repo(&mut self) {
        let Some(pending) = self.pending_exclude.take() else {
            return;
        };
        match RepoScanner::new().exclude_repo(&pending.root_path) {
            Ok(()) => {
                self.repos.retain(|r| r.id != pending.repo_id);
                self.collapsed_repo_ids.remove(&pending.repo_id);
                self.status_message = format!("Excluded {} from cleanup", pending.display_name);
            }
            Err(err) => {
                self.exclude_error = Some(err.to_string());
            }
        }
    }

    pub fn add_watched_folder_dialog(&mut self, tx: &mut Tx) {
        let request = FileDialogRequest::open_folders(
            FileDialogOptions::new()
                .confirm_label("Add Folder")
                .message("Choose a root folder containing your repositories (e.g. ~/code)."),
        );
        tx.show_file_dialog(request, |s: &mut AppState, result, _tx| {
            if let Ok(Some(choice)) = result {
                let mut changed = false;
                for path in choice.paths {
                    let normalized = std::fs::canonicalize(&path).unwrap_or(path);
                    let path_str = normalized.to_string_lossy().into_owned();
                    if !s.config.watched_folders.contains(&path_str) {
                        s.config.watched_folders.push(path_str);
                        changed = true;
                    }
                }
                if changed {
                    s.save_config();
                    s.scan_now();
                }
            }
        });
    }

    pub fn remove_watched_folder(&mut self, folder: &str) {
        self.config.watched_folders.retain(|f| f != folder);
        self.save_config();
        self.scan_now();
    }

    pub fn adjust_threshold(&mut self, field: ThresholdField, delta: i32) {
        let target = match field {
            ThresholdField::Js => &mut self.config.thresholds.js_days,
            ThresholdField::Rust => &mut self.config.thresholds.rust_days,
            ThresholdField::Android => &mut self.config.thresholds.android_days,
            ThresholdField::Swift => &mut self.config.thresholds.swift_days,
            ThresholdField::Python => &mut self.config.thresholds.python_days,
            ThresholdField::NixGc => &mut self.config.thresholds.nix_gc_days,
        };
        let next = (*target as i32 + delta).clamp(1, 365) as u32;
        if next != *target {
            *target = next;
            self.save_config();
        }
    }

    pub fn set_clean_mode(&mut self, mode: CleanMode) {
        if self.config.clean_mode != mode {
            self.config.clean_mode = mode;
            self.save_config();
        }
    }

    pub fn toggle_show_stale_only(&mut self) {
        self.config.show_stale_only = !self.config.show_stale_only;
        self.save_config();
    }

    pub fn scan_now(&mut self) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        self.has_initial_scan = true;
        self.status_message = "Scanning repositories and caches...".into();
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let scan_gen = self.scan_generation;

        let roots: Vec<PathBuf> = self
            .config
            .watched_folders
            .iter()
            .map(PathBuf::from)
            .collect();
        let thresholds = self.config.thresholds.clone();
        let pinned = self.config.pinned_repo_paths.clone();
        let now = self.now();

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean scan", move || {
                let scanner = RepoScanner::new();
                let cleaner = SystemCleaner::new();
                let found_repos = scanner.scan(&roots, &thresholds, &pinned, now);
                let found_system = cleaner.detect_items(thresholds.nix_gc_days);

                handle.update(move |s, _| {
                    if s.scan_generation != scan_gen {
                        return;
                    }
                    s.apply_scan_results(found_repos, found_system);
                });
            });
        } else {
            // Headless / test fallback when running without an AppHandle.
            let found_repos = RepoScanner::new().scan(&roots, &thresholds, &pinned, now);
            let found_system = SystemCleaner::new().detect_items(thresholds.nix_gc_days);
            self.apply_scan_results(found_repos, found_system);
        }
    }

    fn apply_scan_results(
        &mut self,
        found_repos: Vec<RepoGroup>,
        found_system: Vec<SystemCleanupItem>,
    ) {
        let total_artifacts: usize = found_repos.iter().map(|r| r.artifacts.len()).sum();
        let repo_count = found_repos.len();
        self.repos = found_repos;
        self.system_items = found_system;
        self.is_scanning = false;
        self.status_message =
            format!("Found {total_artifacts} artifact folders across {repo_count} repos");
    }

    pub fn clean_selected(&mut self) {
        if self.is_cleaning || !self.has_selection() {
            return;
        }
        self.show_confirm_clean = false;
        self.is_cleaning = true;
        self.status_message = "Cleaning selected items...".into();

        let artifacts_to_delete: Vec<ArtifactItem> = self
            .repos
            .iter()
            .flat_map(|r| r.artifacts.iter().filter(|a| a.is_selected).cloned())
            .collect();
        let system_to_run: Vec<SystemCleanupItem> = self
            .system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .cloned()
            .collect();
        let mode = self.config.clean_mode;
        let nix_days = self.config.thresholds.nix_gc_days;

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean clean", move || {
                let cleaner = SystemCleaner::new();
                let mut new_entries = Vec::new();
                for art in &artifacts_to_delete {
                    new_entries.push(cleaner.delete_directory(&art.path, mode, art.size_bytes));
                }
                for item in &system_to_run {
                    new_entries.push(cleaner.run_system_cleanup(item, mode, nix_days));
                }

                handle.update(move |s, _| {
                    s.finish_cleanup(new_entries);
                });
            });
        } else {
            let cleaner = SystemCleaner::new();
            let mut new_entries = Vec::new();
            for art in &artifacts_to_delete {
                new_entries.push(cleaner.delete_directory(&art.path, mode, art.size_bytes));
            }
            for item in &system_to_run {
                new_entries.push(cleaner.run_system_cleanup(item, mode, nix_days));
            }
            self.finish_cleanup(new_entries);
        }
    }

    fn finish_cleanup(&mut self, new_entries: Vec<CleanupLogEntry>) {
        let count = new_entries.len();
        let freed: u64 = new_entries.iter().filter_map(|e| e.freed_bytes).sum();
        let failures = new_entries.iter().filter(|e| !e.succeeded).count();

        let mut updated = new_entries;
        updated.append(&mut self.log_entries);
        self.log_entries = updated;
        self.is_cleaning = false;

        if failures == 0 {
            self.status_message = format!("Cleaned {count} item(s), freed {}", format_bytes(freed));
        } else {
            self.status_message = format!("Finished with {failures} error(s). Check Activity Log.");
        }
        self.scan_now();
    }

    /// Populates realistic fixture data for headless `--snap` visual verification and UI tests.
    pub fn apply_demo_scene(&mut self) {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
        self.now_override = Some(now);
        self.has_initial_scan = true;
        self.is_scanning = false;
        self.is_cleaning = false;
        self.config.watched_folders = vec!["~/code".into(), "~/work/clients".into()];
        self.config.show_stale_only = false;

        let mk_time = |days_ago: u64| now - Duration::from_secs(days_ago * 86_400);

        self.repos = vec![
            RepoGroup::new(
                PathBuf::from("/Users/dev/code/acme-dashboard"),
                "acme-dashboard".into(),
                "/Users/dev/code".into(),
                mk_time(24),
                vec![
                    ArtifactItem::new(
                        PathBuf::from("/Users/dev/code/acme-dashboard/node_modules"),
                        "node_modules".into(),
                        ArtifactKind::Javascript,
                        842_000_000,
                        true,
                        true,
                    ),
                    ArtifactItem::new(
                        PathBuf::from("/Users/dev/code/acme-dashboard/.next"),
                        ".next".into(),
                        ArtifactKind::Javascript,
                        215_000_000,
                        true,
                        true,
                    ),
                ],
                false,
            ),
            RepoGroup::new(
                PathBuf::from("/Users/dev/code/photon-engine"),
                "photon-engine".into(),
                "/Users/dev/code".into(),
                mk_time(48),
                vec![ArtifactItem::new(
                    PathBuf::from("/Users/dev/code/photon-engine/target"),
                    "target".into(),
                    ArtifactKind::Rust,
                    3_420_000_000,
                    true,
                    true,
                )],
                false,
            ),
            RepoGroup::new(
                PathBuf::from("/Users/dev/code/mobile-wallet"),
                "mobile-wallet".into(),
                "/Users/dev/code".into(),
                mk_time(19),
                vec![
                    ArtifactItem::new(
                        PathBuf::from("/Users/dev/code/mobile-wallet/app/build"),
                        "app/build".into(),
                        ArtifactKind::Android,
                        690_000_000,
                        true,
                        true,
                    ),
                    ArtifactItem::new(
                        PathBuf::from("/Users/dev/code/mobile-wallet/.gradle"),
                        ".gradle".into(),
                        ArtifactKind::Android,
                        185_000_000,
                        true,
                        true,
                    ),
                ],
                false,
            ),
            RepoGroup::new(
                PathBuf::from("/Users/dev/code/active-api"),
                "active-api".into(),
                "/Users/dev/code".into(),
                mk_time(2),
                vec![ArtifactItem::new(
                    PathBuf::from("/Users/dev/code/active-api/.venv"),
                    ".venv".into(),
                    ArtifactKind::Python,
                    312_000_000,
                    false,
                    false,
                )],
                true,
            ),
        ];

        self.system_items = vec![
            SystemCleanupItem {
                id: SystemCleanupKind::BunCache,
                title: "Bun Global Cache".into(),
                subtitle: "~/.bun/install/cache".into(),
                command_description: "rm -rf ~/.bun/install/cache".into(),
                estimated_size_bytes: Some(418_000_000),
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::CargoCache,
                title: "Cargo Registry Cache".into(),
                subtitle: "~/.cargo/registry/cache".into(),
                command_description: "rm -rf ~/.cargo/registry/cache".into(),
                estimated_size_bytes: Some(1_120_000_000),
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::Homebrew,
                title: "Homebrew Cleanup".into(),
                subtitle: "Remove old formula versions and downloads".into(),
                command_description: "brew cleanup --prune=all".into(),
                estimated_size_bytes: None,
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::NixGc,
                title: "Nix Garbage Collection".into(),
                subtitle: "Delete generations older than 14 days".into(),
                command_description: "nix-collect-garbage --delete-older-than 14d".into(),
                estimated_size_bytes: None,
                is_available: true,
                is_selected: false,
            },
        ];

        self.log_entries = vec![
            CleanupLogEntry::new(
                1,
                "/Users/dev/code/legacy-site/node_modules",
                Some(640_000_000),
                true,
                "Moved to Trash",
            ),
            CleanupLogEntry::new(
                2,
                "Nix Garbage Collection",
                None,
                true,
                "124 store paths deleted, 2.14 GiB freed",
            ),
        ];

        self.status_message = "Found 6 artifact folders across 4 repos".into();
    }
}
