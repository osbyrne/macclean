use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use rune::{AppHandle, FileDialogOptions, FileDialogRequest, TextEdit, Tx};

use crate::core::cleaner::{SystemCleaner, disk_space_for_path};
use crate::core::config::{ConfigStore, home_dir};
use crate::core::history::HistoryStore;
use crate::core::models::{
    ArtifactItem, ArtifactKind, CleanMode, CleanupLogEntry, DiskSpace, NotificationSchedule,
    RepoGroup, SystemCleanupItem, SystemCleanupKind, format_bytes,
};
use crate::core::scanner::RepoScanner;
use crate::core::scheduler::{send_notification, sync_scheduler, validate_cron};
use crate::core::updater::{
    InstallChannel, InstallOutcome, ReleaseAssetInfo, ReleaseInfo, UpdateCheckResult,
    UpdateProgress, check_for_updates, current_unix_secs, current_version, detect_install_channel,
    download_and_install_update, should_auto_check,
};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepoSort {
    #[default]
    SizeDesc,
    AgeDesc,
    NameAsc,
}

impl RepoSort {
    pub fn label(self) -> &'static str {
        match self {
            RepoSort::SizeDesc => "Largest",
            RepoSort::AgeDesc => "Oldest",
            RepoSort::NameAsc => "Name",
        }
    }

    pub fn next(self) -> Self {
        match self {
            RepoSort::SizeDesc => RepoSort::AgeDesc,
            RepoSort::AgeDesc => RepoSort::NameAsc,
            RepoSort::NameAsc => RepoSort::SizeDesc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingExclude {
    pub repo_id: String,
    pub display_name: String,
    pub root_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveModal {
    ConfirmClean,
    Settings,
    Update,
    ExcludeConfirm(PendingExclude),
    ExcludeError(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_version: String,
    },
    Available(ReleaseInfo),
    Downloading {
        release: ReleaseInfo,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying(ReleaseInfo),
    Installing(ReleaseInfo),
    OpenedInstaller {
        release: ReleaseInfo,
        installer_path: PathBuf,
    },
    Error {
        release: Option<ReleaseInfo>,
        message: String,
    },
}

pub struct AppState {
    pub config_store: ConfigStore,
    pub history_store: HistoryStore,
    pub config: crate::core::config::AppConfig,
    pub repos: Vec<RepoGroup>,
    pub system_items: Vec<SystemCleanupItem>,
    pub log_entries: Vec<CleanupLogEntry>,

    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub has_initial_scan: bool,
    pub last_cleanup_trashed: bool,
    pub status_message: String,
    pub disk_space: Option<DiskSpace>,

    pub is_search_expanded: bool,
    pub search_edit: TextEdit,

    pub cron_edit: TextEdit,
    pub low_disk_banner_dismissed: bool,
    pub notification_feedback: Option<(String, bool)>,

    pub active_modal: Option<ActiveModal>,

    pub install_channel: InstallChannel,
    pub update_status: UpdateStatus,
    pub update_cancel: Option<Arc<AtomicBool>>,
    pub update_copied_command: bool,

    pub repo_sort: RepoSort,
    pub focused_repo_id: Option<String>,
    pub expanded_repo_ids: HashSet<String>,
    pub is_root_expanded: bool,
    pub is_repos_section_expanded: bool,
    pub is_system_section_expanded: bool,

    pub app_handle: Option<AppHandle<AppState>>,
    pub scan_generation: u64,
    pub active_cancel: Option<Arc<AtomicBool>>,
    pub now_override: Option<SystemTime>,
}

impl Default for AppState {
    fn default() -> Self {
        let config_store = ConfigStore::new();
        let history_store = HistoryStore::new();
        let config = config_store.load();
        let log_entries = history_store.load();
        let cron_edit = TextEdit::new(&config.notifications.custom_cron);
        Self {
            config_store,
            history_store,
            config,
            repos: Vec::new(),
            system_items: Vec::new(),
            log_entries,
            is_scanning: false,
            is_cleaning: false,
            has_initial_scan: false,
            last_cleanup_trashed: false,
            status_message: "Ready to scan".into(),
            disk_space: None,
            is_search_expanded: false,
            search_edit: TextEdit::new(""),
            cron_edit,
            low_disk_banner_dismissed: false,
            notification_feedback: None,
            active_modal: None,
            install_channel: detect_install_channel(),
            update_status: UpdateStatus::Idle,
            update_cancel: None,
            update_copied_command: false,
            repo_sort: RepoSort::default(),
            focused_repo_id: None,
            expanded_repo_ids: HashSet::new(),
            is_root_expanded: true,
            is_repos_section_expanded: true,
            is_system_section_expanded: true,
            app_handle: None,
            scan_generation: 0,
            active_cancel: None,
            now_override: None,
        }
    }
}

impl AppState {
    pub fn with_config_store(config_store: ConfigStore) -> Self {
        let history_path = config_store
            .path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("history.json");
        let history_store = HistoryStore::with_path(history_path);
        let config = config_store.load();
        let log_entries = history_store.load();
        let cron_edit = TextEdit::new(&config.notifications.custom_cron);
        Self {
            config_store,
            history_store,
            config,
            repos: Vec::new(),
            system_items: Vec::new(),
            log_entries,
            is_scanning: false,
            is_cleaning: false,
            has_initial_scan: false,
            last_cleanup_trashed: false,
            status_message: "Ready to scan".into(),
            disk_space: None,
            is_search_expanded: false,
            search_edit: TextEdit::new(""),
            cron_edit,
            low_disk_banner_dismissed: false,
            notification_feedback: None,
            active_modal: None,
            install_channel: detect_install_channel(),
            update_status: UpdateStatus::Idle,
            update_cancel: None,
            update_copied_command: false,
            repo_sort: RepoSort::default(),
            focused_repo_id: None,
            expanded_repo_ids: HashSet::new(),
            is_root_expanded: true,
            is_repos_section_expanded: true,
            is_system_section_expanded: true,
            app_handle: None,
            scan_generation: 0,
            active_cancel: None,
            now_override: None,
        }
    }

    pub fn clear_log(&mut self) {
        self.log_entries.clear();
        if self.now_override.is_none() {
            let _ = self.history_store.clear();
        }
    }

    pub fn lifetime_cleaned_bytes(&self) -> u64 {
        self.log_entries
            .iter()
            .filter(|e| e.succeeded)
            .filter_map(|e| e.freed_bytes)
            .sum()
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
        let now = self.now();
        let mut list: Vec<&RepoGroup> = self
            .repos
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
            .collect();

        match self.repo_sort {
            RepoSort::SizeDesc => list.sort_by(|a, b| {
                b.total_size_bytes()
                    .cmp(&a.total_size_bytes())
                    .then_with(|| {
                        b.total_shared_clone_bytes()
                            .cmp(&a.total_shared_clone_bytes())
                    })
                    .then_with(|| {
                        a.display_name
                            .to_lowercase()
                            .cmp(&b.display_name.to_lowercase())
                    })
            }),
            RepoSort::AgeDesc => list.sort_by(|a, b| {
                b.days_since_activity(now)
                    .cmp(&a.days_since_activity(now))
                    .then_with(|| b.total_size_bytes().cmp(&a.total_size_bytes()))
            }),
            RepoSort::NameAsc => list.sort_by(|a, b| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            }),
        }

        list
    }

    pub fn cycle_repo_sort(&mut self) {
        self.repo_sort = self.repo_sort.next();
    }

    pub fn move_focus(&mut self, delta: isize) {
        let ids: Vec<String> = self
            .filtered_repos()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        if ids.is_empty() {
            self.focused_repo_id = None;
            return;
        }
        let next_idx = match self
            .focused_repo_id
            .as_deref()
            .and_then(|cur| ids.iter().position(|id| id == cur))
        {
            Some(idx) => {
                let target = idx as isize + delta;
                target.clamp(0, ids.len().saturating_sub(1) as isize) as usize
            }
            None => {
                if delta >= 0 {
                    0
                } else {
                    ids.len() - 1
                }
            }
        };
        self.focused_repo_id = Some(ids[next_idx].clone());
    }

    pub fn toggle_focused_repo_selection(&mut self) {
        if let Some(id) = self.focused_repo_id.clone() {
            self.toggle_repo_selection(&id);
        }
    }

    pub fn set_focused_repo_expanded(&mut self, expanded: bool) {
        if let Some(id) = self.focused_repo_id.clone() {
            if expanded {
                self.expanded_repo_ids.insert(id);
            } else {
                self.expanded_repo_ids.remove(&id);
            }
        }
    }

    pub fn add_watched_folder_path(&mut self, path: String) {
        if !self.config.watched_folders.contains(&path) {
            self.config.watched_folders.push(path);
            self.save_config();
            self.scan_now();
        }
    }

    pub fn cancel_active_operation(&mut self) {
        if let Some(flag) = &self.active_cancel {
            flag.store(true, Ordering::Relaxed);
            self.status_message = "Cancelling...".into();
        }
    }

    pub fn available_system_items(&self) -> Vec<&SystemCleanupItem> {
        self.system_items
            .iter()
            .filter(|i| i.is_available)
            .collect()
    }

    pub fn is_repo_expanded(&self, repo_id: &str) -> bool {
        self.expanded_repo_ids.contains(repo_id)
    }

    pub fn are_all_filtered_repos_expanded(&self) -> bool {
        let filtered = self.filtered_repos();
        !filtered.is_empty()
            && filtered
                .iter()
                .all(|r| self.expanded_repo_ids.contains(&r.id))
    }

    pub fn toggle_expand_all_repos(&mut self) {
        let ids: Vec<String> = self
            .filtered_repos()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        if self.are_all_filtered_repos_expanded() {
            for id in ids {
                self.expanded_repo_ids.remove(&id);
            }
        } else {
            for id in ids {
                self.expanded_repo_ids.insert(id);
            }
        }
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
        self.filtered_repos()
            .into_iter()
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
        let repo_bytes: u64 = self
            .filtered_repos()
            .into_iter()
            .map(RepoGroup::selected_size_bytes)
            .sum();
        let sys_bytes: u64 = self
            .system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .filter_map(|i| i.estimated_size_bytes)
            .sum();
        repo_bytes + sys_bytes
    }

    pub fn selected_shared_clone_bytes(&self) -> u64 {
        let repo_shared: u64 = self
            .filtered_repos()
            .into_iter()
            .map(RepoGroup::selected_shared_clone_bytes)
            .sum();
        let sys_shared: u64 = self
            .system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .map(|i| i.shared_clone_bytes)
            .sum();
        repo_shared + sys_shared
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
        if !self.expanded_repo_ids.remove(repo_id) {
            self.expanded_repo_ids.insert(repo_id.to_string());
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
        let visible_ids: HashSet<String> = self
            .filtered_repos()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        for repo in &mut self.repos {
            if !visible_ids.contains(&repo.id) {
                continue;
            }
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
            self.active_modal = Some(ActiveModal::ExcludeConfirm(PendingExclude {
                repo_id: repo.id.clone(),
                display_name: repo.display_name.clone(),
                root_path: repo.root_path.clone(),
            }));
        }
    }

    pub fn confirm_exclude_repo(&mut self) {
        let Some(ActiveModal::ExcludeConfirm(pending)) = self.active_modal.take() else {
            return;
        };
        match RepoScanner::new().exclude_repo(&pending.root_path) {
            Ok(()) => {
                self.repos.retain(|r| r.id != pending.repo_id);
                self.expanded_repo_ids.remove(&pending.repo_id);
                self.status_message = format!("Excluded {} from cleanup", pending.display_name);
            }
            Err(err) => {
                self.active_modal = Some(ActiveModal::ExcludeError(err.to_string()));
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
        let current = match field {
            ThresholdField::Js => self.config.thresholds.js_days,
            ThresholdField::Rust => self.config.thresholds.rust_days,
            ThresholdField::Android => self.config.thresholds.android_days,
            ThresholdField::Swift => self.config.thresholds.swift_days,
            ThresholdField::Python => self.config.thresholds.python_days,
            ThresholdField::NixGc => self.config.thresholds.nix_gc_days,
        };
        let next = (current as i32 + delta).clamp(1, 365) as u32;
        self.set_threshold(field, next);
    }

    pub fn set_threshold(&mut self, field: ThresholdField, days: u32) {
        let clamped = days.clamp(1, 365);
        let target = match field {
            ThresholdField::Js => &mut self.config.thresholds.js_days,
            ThresholdField::Rust => &mut self.config.thresholds.rust_days,
            ThresholdField::Android => &mut self.config.thresholds.android_days,
            ThresholdField::Swift => &mut self.config.thresholds.swift_days,
            ThresholdField::Python => &mut self.config.thresholds.python_days,
            ThresholdField::NixGc => &mut self.config.thresholds.nix_gc_days,
        };
        if clamped != *target {
            *target = clamped;
            self.recompute_staleness();
            self.save_config();
        }
    }

    pub fn recompute_staleness(&mut self) {
        let now = self.now();
        for repo in &mut self.repos {
            let age_days = repo.days_since_activity(now);
            for art in &mut repo.artifacts {
                art.is_stale = age_days >= self.config.thresholds.max_age_days(art.kind);
            }
        }
        let nix_days = self.config.thresholds.nix_gc_days;
        for item in &mut self.system_items {
            if item.id == SystemCleanupKind::NixGc {
                if item.is_available {
                    item.subtitle = format!("Delete generations older than {nix_days} days");
                }
                item.command_description =
                    format!("nix-collect-garbage --delete-older-than {nix_days}d");
            }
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

    pub fn is_disk_space_low(&self) -> bool {
        let notif = &self.config.notifications;
        if !notif.enabled || notif.low_disk_threshold_gb == 0 {
            return false;
        }
        self.disk_space
            .map(|ds| ds.available_bytes < notif.low_disk_threshold_bytes())
            .unwrap_or(false)
    }

    pub fn total_reclaimable_stale_bytes(&self) -> u64 {
        let repo_bytes: u64 = self
            .repos
            .iter()
            .filter(|r| !r.is_pinned)
            .flat_map(|r| r.artifacts.iter())
            .filter(|a| a.is_stale)
            .map(|a| a.size_bytes)
            .sum();
        let sys_bytes: u64 = self
            .system_items
            .iter()
            .filter(|i| i.is_available && !i.id.is_cli_task())
            .filter_map(|i| i.estimated_size_bytes)
            .sum();
        repo_bytes + sys_bytes
    }

    pub fn toggle_notifications_enabled(&mut self) {
        self.sync_custom_cron();
        let next = !self.config.notifications.enabled;
        self.config.notifications.enabled = next;
        self.low_disk_banner_dismissed = false;
        self.notification_feedback = None;
        self.save_config();

        if self.now_override.is_none() {
            if let Err(err) = sync_scheduler(next) {
                self.notification_feedback = Some((format!("Scheduler error: {err}"), true));
            } else {
                self.notification_feedback = Some((
                    if next {
                        "Background checks enabled".into()
                    } else {
                        "Background checks paused".into()
                    },
                    false,
                ));
            }
        }
    }

    pub fn set_low_disk_threshold_gb(&mut self, gb: u32) {
        let clamped = gb.clamp(5, 500);
        if self.config.notifications.low_disk_threshold_gb != clamped {
            self.config.notifications.low_disk_threshold_gb = clamped;
            self.low_disk_banner_dismissed = false;
            self.save_config();
        }
    }

    pub fn adjust_low_disk_threshold_gb(&mut self, delta: i32) {
        let current = self.config.notifications.low_disk_threshold_gb as i32;
        let next = (current + delta).clamp(5, 500) as u32;
        self.set_low_disk_threshold_gb(next);
    }

    pub fn set_notification_schedule(&mut self, schedule: NotificationSchedule) {
        if self.config.notifications.schedule != schedule {
            self.config.notifications.schedule = schedule;
            self.save_config();
        }
    }

    pub fn set_min_reclaimable_gb(&mut self, gb: u32) {
        if self.config.notifications.min_reclaimable_gb != gb {
            self.config.notifications.min_reclaimable_gb = gb;
            self.save_config();
        }
    }

    pub fn sync_custom_cron(&mut self) {
        let trimmed = self.cron_edit.text.trim().to_string();
        if !trimmed.is_empty() && trimmed != self.config.notifications.custom_cron {
            self.config.notifications.custom_cron = trimmed;
            self.save_config();
        }
    }

    pub fn close_settings(&mut self) {
        self.sync_custom_cron();
        self.notification_feedback = None;
        self.active_modal = None;
    }

    pub fn close_update_modal(&mut self) {
        self.update_copied_command = false;
        self.active_modal = None;
    }

    pub fn toggle_auto_check_updates(&mut self) {
        self.config.updates.auto_check = !self.config.updates.auto_check;
        self.save_config();
    }

    pub fn update_release(&self) -> Option<&ReleaseInfo> {
        match &self.update_status {
            UpdateStatus::Available(r)
            | UpdateStatus::Downloading { release: r, .. }
            | UpdateStatus::Verifying(r)
            | UpdateStatus::Installing(r)
            | UpdateStatus::OpenedInstaller { release: r, .. } => Some(r),
            UpdateStatus::Error { release, .. } => release.as_ref(),
            UpdateStatus::Idle | UpdateStatus::Checking | UpdateStatus::UpToDate { .. } => None,
        }
    }

    pub fn is_update_busy(&self) -> bool {
        matches!(
            self.update_status,
            UpdateStatus::Checking
                | UpdateStatus::Downloading { .. }
                | UpdateStatus::Verifying(_)
                | UpdateStatus::Installing(_)
        )
    }

    pub fn should_show_toolbar_update_button(&self) -> bool {
        match &self.update_status {
            UpdateStatus::Available(r) => {
                self.config.updates.skipped_version.as_deref() != Some(r.version.as_str())
            }
            UpdateStatus::Downloading { .. }
            | UpdateStatus::Verifying(_)
            | UpdateStatus::Installing(_)
            | UpdateStatus::OpenedInstaller { .. } => true,
            UpdateStatus::Idle
            | UpdateStatus::Checking
            | UpdateStatus::UpToDate { .. }
            | UpdateStatus::Error { .. } => false,
        }
    }

    pub fn can_self_install_update(&self) -> bool {
        self.install_channel.supports_in_app_install()
            && self
                .update_release()
                .and_then(|r| r.asset.as_ref())
                .is_some_and(|a| a.sha256_url.is_some())
    }

    pub fn maybe_check_for_updates_on_startup(&mut self) {
        if should_auto_check(
            self.config.updates.auto_check,
            self.config.updates.last_checked_secs,
            current_unix_secs(),
            self.install_channel,
        ) {
            self.check_for_updates(false);
        }
    }

    pub fn check_for_updates(&mut self, manual: bool) {
        if self.is_update_busy() {
            return;
        }
        if manual && self.config.updates.skipped_version.is_some() {
            self.config.updates.skipped_version = None;
            if self.now_override.is_none() {
                self.save_config();
            }
        }

        if self.now_override.is_some() {
            if manual && self.update_release().is_none() {
                self.update_status = UpdateStatus::UpToDate {
                    latest_version: current_version().into(),
                };
            }
            return;
        }

        let channel = self.install_channel;
        self.update_status = UpdateStatus::Checking;

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean update check", move || {
                let result = check_for_updates(channel, current_version());
                let checked_at = current_unix_secs();
                handle.update(move |s, _| {
                    s.config.updates.last_checked_secs = Some(checked_at);
                    if s.now_override.is_none() {
                        s.save_config();
                    }
                    match result {
                        Ok(UpdateCheckResult::UpdateAvailable(info)) => {
                            s.update_status = UpdateStatus::Available(info);
                        }
                        Ok(UpdateCheckResult::UpToDate { latest_version }) => {
                            s.update_status = UpdateStatus::UpToDate { latest_version };
                        }
                        Err(message) => {
                            if manual {
                                s.update_status = UpdateStatus::Error {
                                    release: None,
                                    message,
                                };
                            } else {
                                s.update_status = UpdateStatus::Idle;
                            }
                        }
                    }
                });
            });
        } else {
            match check_for_updates(channel, current_version()) {
                Ok(UpdateCheckResult::UpdateAvailable(info)) => {
                    self.update_status = UpdateStatus::Available(info);
                }
                Ok(UpdateCheckResult::UpToDate { latest_version }) => {
                    self.update_status = UpdateStatus::UpToDate { latest_version };
                }
                Err(message) => {
                    if manual {
                        self.update_status = UpdateStatus::Error {
                            release: None,
                            message,
                        };
                    } else {
                        self.update_status = UpdateStatus::Idle;
                    }
                }
            }
        }
    }

    pub fn start_update_install(&mut self) {
        if self.is_update_busy() || !self.can_self_install_update() {
            return;
        }
        let Some(release) = self.update_release().cloned() else {
            return;
        };

        if self.now_override.is_some() {
            let total = release.asset.as_ref().and_then(|a| a.size);
            self.update_status = UpdateStatus::Downloading {
                release,
                downloaded_bytes: total.map(|t| t / 3).unwrap_or(4_200_000),
                total_bytes: total,
            };
            return;
        }

        let channel = self.install_channel;
        let cancel = Arc::new(AtomicBool::new(false));
        self.update_cancel = Some(cancel.clone());
        let total = release.asset.as_ref().and_then(|a| a.size);
        self.update_status = UpdateStatus::Downloading {
            release: release.clone(),
            downloaded_bytes: 0,
            total_bytes: total,
        };

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean update install", move || {
                let progress_handle = handle.clone();
                let progress_release = release.clone();
                let res = download_and_install_update(&release, channel, &cancel, |progress| {
                    let rel = progress_release.clone();
                    progress_handle.update(move |s, _| match progress {
                        UpdateProgress::Downloading {
                            downloaded_bytes,
                            total_bytes,
                        } => {
                            s.update_status = UpdateStatus::Downloading {
                                release: rel,
                                downloaded_bytes,
                                total_bytes,
                            };
                        }
                        UpdateProgress::Verifying => {
                            s.update_status = UpdateStatus::Verifying(rel);
                        }
                        UpdateProgress::Installing => {
                            s.update_status = UpdateStatus::Installing(rel);
                        }
                    });
                });

                let was_cancelled = cancel.load(Ordering::Relaxed);
                handle.update(move |s, tx| {
                    s.update_cancel = None;
                    match res {
                        Ok(InstallOutcome::Restarting) => {
                            s.status_message = "Installing update and restarting...".into();
                            tx.quit();
                        }
                        Ok(InstallOutcome::OpenedInstaller(installer_path)) => {
                            s.update_status = UpdateStatus::OpenedInstaller {
                                release,
                                installer_path,
                            };
                        }
                        Err(message) => {
                            if was_cancelled {
                                s.update_status = UpdateStatus::Available(release);
                            } else {
                                s.update_status = UpdateStatus::Error {
                                    release: Some(release),
                                    message,
                                };
                            }
                        }
                    }
                });
            });
        }
    }

    pub fn cancel_update_install(&mut self) {
        if let Some(cancel) = &self.update_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        if self.now_override.is_some()
            && let Some(release) = self.update_release().cloned()
        {
            self.update_status = UpdateStatus::Available(release);
        }
    }

    pub fn skip_available_update(&mut self) {
        if let Some(release) = self.update_release() {
            self.config.updates.skipped_version = Some(release.version.clone());
            if self.now_override.is_none() {
                self.save_config();
            }
        }
        self.close_update_modal();
    }

    pub fn is_custom_cron_valid(&self) -> bool {
        validate_cron(&self.cron_edit.text).is_ok()
    }

    pub fn send_test_notification(&mut self) {
        self.sync_custom_cron();
        let reclaimable = self.total_reclaimable_stale_bytes();
        let free = self
            .disk_space
            .map(|ds| format!("{} free", format_bytes(ds.available_bytes)))
            .unwrap_or_else(|| "disk space monitored".into());
        let body = format!(
            "Proactive alerts are working ({free}, {} reclaimable).",
            format_bytes(reclaimable)
        );

        if self.now_override.is_some() {
            self.notification_feedback = Some(("Test notification sent".into(), false));
            return;
        }

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean test notify", move || {
                let res = send_notification("MacClean", &body);
                handle.update(move |s, _| match res {
                    Ok(()) => {
                        s.notification_feedback = Some(("Test notification sent".into(), false));
                    }
                    Err(err) => {
                        s.notification_feedback =
                            Some((format!("Notification failed: {err}"), true));
                    }
                });
            });
        } else {
            match send_notification("MacClean", &body) {
                Ok(()) => {
                    self.notification_feedback = Some(("Test notification sent".into(), false));
                }
                Err(err) => {
                    self.notification_feedback =
                        Some((format!("Notification failed: {err}"), true));
                }
            }
        }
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
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_cancel = Some(cancel.clone());

        let roots: Vec<PathBuf> = self
            .config
            .watched_folders
            .iter()
            .map(PathBuf::from)
            .collect();
        let disk_probe = roots.first().cloned().or_else(home_dir);
        let thresholds = self.config.thresholds.clone();
        let pinned = self.config.pinned_repo_paths.clone();
        let now = self.now();

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean scan", move || {
                let scanner = RepoScanner::new();
                let cleaner = SystemCleaner::new();
                let progress_handle = handle.clone();
                let (found_repos, found_system, disk_space) = std::thread::scope(|scope| {
                    let sys_handle = scope.spawn(|| cleaner.detect_items(thresholds.nix_gc_days));
                    let disk_handle =
                        scope.spawn(|| disk_probe.as_deref().and_then(disk_space_for_path));
                    let repos = scanner.scan_with_progress(
                        &roots,
                        &thresholds,
                        &pinned,
                        now,
                        Some(&cancel),
                        |done, total| {
                            if total > 0 && (done == 0 || done == total || done % 3 == 0) {
                                progress_handle.update(move |s, _| {
                                    if s.scan_generation == scan_gen && s.is_scanning {
                                        s.status_message =
                                            format!("Scanning repositories ({done}/{total})...");
                                    }
                                });
                            }
                        },
                    );
                    let system = sys_handle.join().unwrap_or_default();
                    let space = disk_handle.join().ok().flatten();
                    (repos, system, space)
                });

                let was_cancelled = cancel.load(Ordering::Relaxed);
                handle.update(move |s, _| {
                    if s.scan_generation != scan_gen {
                        return;
                    }
                    s.active_cancel = None;
                    s.disk_space = disk_space;
                    if was_cancelled {
                        s.is_scanning = false;
                        s.status_message = "Scan cancelled".into();
                    } else {
                        s.apply_scan_results(found_repos, found_system);
                    }
                });
            });
        } else {
            // Headless / test fallback when running without an AppHandle.
            let found_repos = RepoScanner::new().scan(&roots, &thresholds, &pinned, now);
            let found_system = SystemCleaner::new().detect_items(thresholds.nix_gc_days);
            self.disk_space = disk_probe.as_deref().and_then(disk_space_for_path);
            self.active_cancel = None;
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
        self.active_modal = None;
        self.is_cleaning = true;
        self.last_cleanup_trashed = false;
        self.status_message = "Cleaning selected items...".into();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_cancel = Some(cancel.clone());

        let artifacts_to_delete: Vec<ArtifactItem> = self
            .filtered_repos()
            .into_iter()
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
        let total_items = artifacts_to_delete.len() + system_to_run.len();

        if let Some(handle) = self.app_handle.clone() {
            let _ = rune::task::spawn("macclean clean", move || {
                let cleaner = SystemCleaner::new();
                let mut new_entries = Vec::new();
                let mut completed = 0usize;

                for art in &artifacts_to_delete {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    completed += 1;
                    let label = art.relative_path.clone();
                    handle.update(move |s, _| {
                        s.status_message =
                            format!("Cleaning ({completed}/{total_items}): {label}...");
                    });
                    new_entries.push(cleaner.delete_directory(&art.path, mode, art.size_bytes));
                }
                for item in &system_to_run {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    completed += 1;
                    let label = item.title.clone();
                    handle.update(move |s, _| {
                        s.status_message =
                            format!("Running ({completed}/{total_items}): {label}...");
                    });
                    new_entries.push(cleaner.run_system_cleanup(item, mode, nix_days));
                }

                let was_cancelled = cancel.load(Ordering::Relaxed);
                handle.update(move |s, _| {
                    s.active_cancel = None;
                    s.finish_cleanup(new_entries, was_cancelled);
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
            self.active_cancel = None;
            self.finish_cleanup(new_entries, false);
        }
    }

    fn finish_cleanup(&mut self, new_entries: Vec<CleanupLogEntry>, cancelled: bool) {
        let count = new_entries.len();
        let freed: u64 = new_entries.iter().filter_map(|e| e.freed_bytes).sum();
        let failures = new_entries.iter().filter(|e| !e.succeeded).count();
        let any_trashed = new_entries.iter().any(|e| e.succeeded && e.moved_to_trash);
        self.last_cleanup_trashed = any_trashed;

        let mut updated = new_entries;
        updated.append(&mut self.log_entries);
        updated.truncate(crate::core::history::MAX_HISTORY_ENTRIES);
        self.log_entries = updated;
        if self.now_override.is_none() {
            let _ = self.history_store.save(&self.log_entries);
        }
        self.is_cleaning = false;

        if cancelled {
            self.status_message = format!("Cancelled after {count} item(s)");
        } else if failures == 0 {
            let trashed_bytes: u64 = self
                .log_entries
                .iter()
                .take(count)
                .filter(|e| e.succeeded && e.moved_to_trash)
                .filter_map(|e| e.freed_bytes)
                .sum();
            let permanently_freed: u64 = self
                .log_entries
                .iter()
                .take(count)
                .filter(|e| e.succeeded && !e.moved_to_trash)
                .filter_map(|e| e.freed_bytes)
                .sum();
            self.status_message = match (trashed_bytes > 0, permanently_freed > 0) {
                (true, true) => format!(
                    "Cleaned {count} item(s): freed {}, moved {} to Trash",
                    format_bytes(permanently_freed),
                    format_bytes(trashed_bytes),
                ),
                (true, false) => format!(
                    "Moved {count} item(s) ({}) to Trash (empty Trash to reclaim space)",
                    format_bytes(trashed_bytes),
                ),
                (false, _) => format!("Cleaned {count} item(s), freed {}", format_bytes(freed),),
            };
        } else {
            self.status_message = format!("Finished with {failures} error(s)");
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
        self.disk_space = Some(DiskSpace {
            available_bytes: 48_200_000_000,
            total_bytes: 500_000_000_000,
        });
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
                shared_clone_bytes: 0,
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::CargoCache,
                title: "Cargo Registry Cache".into(),
                subtitle: "~/.cargo/registry/cache".into(),
                command_description: "rm -rf ~/.cargo/registry/cache".into(),
                estimated_size_bytes: Some(1_120_000_000),
                shared_clone_bytes: 0,
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::Homebrew,
                title: "Homebrew Cleanup".into(),
                subtitle: "Remove old formula versions and downloads".into(),
                command_description: "brew cleanup --prune=all".into(),
                estimated_size_bytes: None,
                shared_clone_bytes: 0,
                is_available: true,
                is_selected: false,
            },
            SystemCleanupItem {
                id: SystemCleanupKind::NixGc,
                title: "Nix Garbage Collection".into(),
                subtitle: "Delete generations older than 14 days".into(),
                command_description: "nix-collect-garbage --delete-older-than 14d".into(),
                estimated_size_bytes: None,
                shared_clone_bytes: 0,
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

        self.expanded_repo_ids.clear();
        self.expanded_repo_ids
            .insert("/Users/dev/code/acme-dashboard".into());
        self.status_message = "Found 6 artifact folders across 4 repos".into();
    }

    /// Populates the demo scene with a mock v0.6.0 release for visual and headless UI tests.
    pub fn apply_demo_update_scene(&mut self, channel: InstallChannel) {
        self.apply_demo_scene();
        self.install_channel = channel;
        let asset = match channel {
            InstallChannel::MacOsApp => Some(ReleaseAssetInfo {
                name: "MacClean-0.6.0.dmg".into(),
                download_url:
                    "https://github.com/osbyrne/macclean/releases/download/v0.6.0/MacClean-0.6.0.dmg"
                        .into(),
                size: Some(12_800_000),
                sha256_url: Some(
                    "https://github.com/osbyrne/macclean/releases/download/v0.6.0/MacClean-0.6.0.dmg.sha256"
                        .into(),
                ),
            }),
            InstallChannel::WindowsMsi => Some(ReleaseAssetInfo {
                name: "MacClean-0.6.0-x86_64.msi".into(),
                download_url:
                    "https://github.com/osbyrne/macclean/releases/download/v0.6.0/MacClean-0.6.0-x86_64.msi"
                        .into(),
                size: Some(9_400_000),
                sha256_url: Some(
                    "https://github.com/osbyrne/macclean/releases/download/v0.6.0/MacClean-0.6.0-x86_64.msi.sha256"
                        .into(),
                ),
            }),
            _ => None,
        };

        self.update_status = UpdateStatus::Available(ReleaseInfo {
            version: "0.6.0".into(),
            tag: "v0.6.0".into(),
            html_url: "https://github.com/osbyrne/macclean/releases/tag/v0.6.0".into(),
            body: "What's Changed\n• In-app updater with SHA-256 verification on macOS and Windows\n• Nix-aware update notifications that respect /nix/store immutability\n• Faster parallel cache sizing across watched folders".into(),
            published_at: Some("2026-12-21T20:00:00Z".into()),
            asset,
        });
        self.active_modal = Some(ActiveModal::Update);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn filtered_selection_is_wysiwyg_and_never_deletes_hidden_repos() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.config.clean_mode = CleanMode::DeletePermanently;
        state.config.show_stale_only = false;

        let visible_art = tmp.path().join("acme/node_modules");
        let hidden_art = tmp.path().join("other/node_modules");
        fs::create_dir_all(&visible_art).unwrap();
        fs::create_dir_all(&hidden_art).unwrap();
        fs::write(visible_art.join("a.js"), b"hello").unwrap();
        fs::write(hidden_art.join("b.js"), b"world").unwrap();

        let now = SystemTime::now();
        let old = now - Duration::from_secs(20 * 86_400);
        state.now_override = Some(now);
        state.repos = vec![
            RepoGroup::new(
                tmp.path().join("acme"),
                "acme".into(),
                tmp.path().to_string_lossy().into_owned(),
                old,
                vec![ArtifactItem::new(
                    visible_art.clone(),
                    "node_modules".into(),
                    ArtifactKind::Javascript,
                    1_000,
                    true,
                    true,
                )],
                false,
            ),
            RepoGroup::new(
                tmp.path().join("other"),
                "other".into(),
                tmp.path().to_string_lossy().into_owned(),
                old,
                vec![ArtifactItem::new(
                    hidden_art.clone(),
                    "node_modules".into(),
                    ArtifactKind::Javascript,
                    5_000,
                    true,
                    true,
                )],
                false,
            ),
        ];

        assert_eq!(state.selected_artifact_count(), 2);
        assert_eq!(state.selected_bytes(), 6_000);

        state.search_edit = TextEdit::new("acme");
        assert_eq!(state.selected_artifact_count(), 1);
        assert_eq!(state.selected_bytes(), 1_000);

        state.clean_selected();
        assert!(!visible_art.exists(), "visible artifact should be cleaned");
        assert!(
            hidden_art.exists(),
            "hidden artifact must NOT be deleted when filtered out"
        );
    }

    #[test]
    fn adjust_threshold_recomputes_staleness_and_nix_command_immediately() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_scene();

        // acme-dashboard is 24d old (JS threshold default 7d -> stale).
        assert!(state.repos[0].artifacts[0].is_stale);

        // Increase JS threshold by +20d -> 27d, so 24d repo is no longer stale.
        state.adjust_threshold(ThresholdField::Js, 20);
        assert_eq!(state.config.thresholds.js_days, 27);
        assert!(!state.repos[0].artifacts[0].is_stale);

        // Adjust Nix GC threshold from 14d -> 21d.
        state.adjust_threshold(ThresholdField::NixGc, 7);
        let nix = state
            .system_items
            .iter()
            .find(|i| i.id == SystemCleanupKind::NixGc)
            .unwrap();
        assert_eq!(
            nix.command_description,
            "nix-collect-garbage --delete-older-than 21d"
        );
        assert!(nix.subtitle.contains("21 days"));
    }
}
