use std::collections::HashSet;
use std::path::PathBuf;

use crate::models::{
    AppConfig, DiskSpace, NixUpdatePayload, ReleaseInfo, WorkerRepo, WorkerStatePayload,
    WorkerSystemItem,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriState {
    Unchecked,
    Indeterminate,
    Checked,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_version: String,
    },
    Available(ReleaseInfo),
    Error {
        release: Option<ReleaseInfo>,
        message: String,
    },
}

#[allow(dead_code)]
pub struct UiState {
    pub config: AppConfig,
    pub suggested_folders: Vec<String>,
    pub app_version: String,
    pub install_channel: String,
    pub install_channel_display_name: String,
    pub scheduler_backend: String,
    pub home_dir: Option<String>,

    pub repos: Vec<WorkerRepo>,
    pub system_items: Vec<WorkerSystemItem>,
    pub disk_space: Option<DiskSpace>,

    pub is_scanning: bool,
    pub is_cleaning: bool,
    pub last_cleanup_trashed: bool,
    pub status_message: String,

    pub search_query: String,
    pub repo_sort: RepoSort,
    pub expanded_repo_ids: HashSet<String>,
    pub low_disk_banner_dismissed: bool,
    pub notification_feedback: Option<(String, bool)>,

    pub update_status: UpdateStatus,
    pub nix_update: Option<NixUpdatePayload>,
}

#[allow(dead_code)]
impl UiState {
    pub fn new() -> Self {
        Self {
            config: AppConfig::default(),
            suggested_folders: Vec::new(),
            app_version: "0.8.1".into(),
            install_channel: "external".into(),
            install_channel_display_name: "Standalone".into(),
            scheduler_backend: "systemd".into(),
            home_dir: std::env::var("HOME").ok(),
            repos: Vec::new(),
            system_items: Vec::new(),
            disk_space: None,
            is_scanning: false,
            is_cleaning: false,
            last_cleanup_trashed: false,
            status_message: "Ready to scan".into(),
            search_query: String::new(),
            repo_sort: RepoSort::default(),
            expanded_repo_ids: HashSet::new(),
            low_disk_banner_dismissed: false,
            notification_feedback: None,
            update_status: UpdateStatus::Idle,
            nix_update: None,
        }
    }

    pub fn apply_worker_state(&mut self, payload: WorkerStatePayload) {
        self.config = payload.config;
        self.suggested_folders = payload.suggested_folders;
        self.app_version = payload.app_version;
        self.install_channel = payload.install_channel;
        self.install_channel_display_name = payload.install_channel_display_name;
        self.scheduler_backend = payload.scheduler_backend;
        self.home_dir = payload.home_dir;
    }

    pub fn filtered_repos(&self) -> Vec<&WorkerRepo> {
        let query = self.search_query.trim().to_lowercase();
        let mut list: Vec<&WorkerRepo> = self
            .repos
            .iter()
            .filter(|repo| {
                if self.config.show_stale_only && !repo.has_stale_artifacts() {
                    return false;
                }
                if !query.is_empty() {
                    let matches_name = repo.display_name.to_lowercase().contains(&query);
                    let matches_path = repo.root_path.to_lowercase().contains(&query);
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
                        a.display_name
                            .to_lowercase()
                            .cmp(&b.display_name.to_lowercase())
                    })
            }),
            RepoSort::AgeDesc => list.sort_by(|a, b| {
                b.days_since_activity
                    .cmp(&a.days_since_activity)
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

    pub fn available_system_items(&self) -> Vec<&WorkerSystemItem> {
        self.system_items
            .iter()
            .filter(|i| i.is_available)
            .collect()
    }

    pub fn filtered_repos_total_bytes(&self) -> u64 {
        self.filtered_repos()
            .into_iter()
            .map(WorkerRepo::total_size_bytes)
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
            .map(WorkerRepo::selected_size_bytes)
            .sum();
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
        let available_sys = self.available_system_items();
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
        let available = self.available_system_items();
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

    pub fn repo_checkbox_state(repo: &WorkerRepo) -> TriState {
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

    pub fn toggle_all_targets(&mut self) {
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

    pub fn toggle_all_filtered_repos(&mut self) {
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

    pub fn toggle_all_system_items(&mut self) {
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

    pub fn toggle_pin(&mut self, repo_id: &str) {
        if let Some(repo) = self.repos.iter_mut().find(|r| r.id == repo_id) {
            repo.is_pinned = !repo.is_pinned;
            if repo.is_pinned {
                if !self.config.pinned_repo_paths.contains(&repo.id) {
                    self.config.pinned_repo_paths.push(repo.id.clone());
                }
                for art in &mut repo.artifacts {
                    art.is_selected = false;
                }
            } else {
                self.config.pinned_repo_paths.retain(|p| p != &repo.id);
            }
        }
    }

    pub fn toggle_system_item(&mut self, id: &str) {
        if let Some(item) = self.system_items.iter_mut().find(|i| i.id == id)
            && item.is_available
        {
            item.is_selected = !item.is_selected;
        }
    }

    pub fn recompute_staleness(&mut self) {
        for repo in &mut self.repos {
            for art in &mut repo.artifacts {
                art.is_stale = art.age_days >= self.config.thresholds.max_age_days(&art.kind);
            }
        }
        let nix_days = self.config.thresholds.nix_gc_days;
        for item in &mut self.system_items {
            if item.id == "nixGc" {
                if item.is_available {
                    item.subtitle = format!("Delete generations older than {nix_days} days");
                }
                item.command_description =
                    format!("nix-collect-garbage --delete-older-than {nix_days}d");
            }
        }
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
            .filter(|i| i.is_available && !i.is_cli_task)
            .filter_map(|i| i.estimated_size_bytes)
            .sum();
        repo_bytes + sys_bytes
    }

    pub fn update_release(&self) -> Option<&ReleaseInfo> {
        match &self.update_status {
            UpdateStatus::Available(r) => Some(r),
            UpdateStatus::Error { release, .. } => release.as_ref(),
            UpdateStatus::Idle | UpdateStatus::Checking | UpdateStatus::UpToDate { .. } => None,
        }
    }

    pub fn should_show_header_update_button(&self) -> bool {
        match &self.update_status {
            UpdateStatus::Available(r) => {
                self.config.updates.skipped_version.as_deref() != Some(r.version.as_str())
            }
            _ => false,
        }
    }

    pub fn schedule_hint(&self) -> Option<&'static str> {
        if !self.config.notifications.enabled {
            return None;
        }
        Some(match self.config.notifications.schedule.as_str() {
            "off" => "Low-disk alerts active",
            "daily" => "Daily check active",
            "weekly" => "Weekly check active",
            _ => "Custom cron active",
        })
    }

    pub fn add_watched_folder(&mut self, path: PathBuf) -> bool {
        let normalized = std::fs::canonicalize(&path).unwrap_or(path);
        let path_str = normalized.to_string_lossy().into_owned();
        if self.config.watched_folders.contains(&path_str) {
            return false;
        }
        self.config.watched_folders.push(path_str);
        true
    }

    pub fn toggle_clean_mode(&mut self) {
        self.config.clean_mode = if self.config.is_permanent() {
            "moveToTrash".into()
        } else {
            "deletePermanently".into()
        };
    }
}
