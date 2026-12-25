use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanThresholds {
    #[serde(default = "default_7")]
    pub js_days: u32,
    #[serde(default = "default_30")]
    pub rust_days: u32,
    #[serde(default = "default_14")]
    pub android_days: u32,
    #[serde(default = "default_14")]
    pub swift_days: u32,
    #[serde(default = "default_14")]
    pub python_days: u32,
    #[serde(rename = "nixGCDays", alias = "nixGcDays", default = "default_14")]
    pub nix_gc_days: u32,
}

fn default_7() -> u32 {
    7
}
fn default_14() -> u32 {
    14
}
fn default_30() -> u32 {
    30
}

impl Default for ScanThresholds {
    fn default() -> Self {
        Self {
            js_days: 7,
            rust_days: 30,
            android_days: 14,
            swift_days: 14,
            python_days: 14,
            nix_gc_days: 14,
        }
    }
}

impl ScanThresholds {
    pub fn max_age_days(&self, kind: &str) -> u32 {
        match kind {
            "javascript" => self.js_days,
            "rust" => self.rust_days,
            "android" => self.android_days,
            "swift" => self.swift_days,
            "python" => self.python_days,
            _ => 14,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_20")]
    pub low_disk_threshold_gb: u32,
    #[serde(default = "default_weekly")]
    pub schedule: String,
    #[serde(default = "default_cron")]
    pub custom_cron: String,
    #[serde(default = "default_1")]
    pub min_reclaimable_gb: u32,
}

fn default_1() -> u32 {
    1
}
fn default_20() -> u32 {
    20
}
fn default_weekly() -> String {
    "weekly".into()
}
fn default_cron() -> String {
    "0 9 * * 1".into()
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            low_disk_threshold_gb: 20,
            schedule: "weekly".into(),
            custom_cron: "0 9 * * 1".into(),
            min_reclaimable_gb: 1,
        }
    }
}

impl NotificationConfig {
    pub fn low_disk_threshold_bytes(&self) -> u64 {
        u64::from(self.low_disk_threshold_gb) * 1_000_000_000
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCleanConfig {
    #[serde(default)]
    pub cargo_enabled: bool,
    #[serde(default = "default_7")]
    pub cargo_interval_days: u32,
}

impl Default for AutoCleanConfig {
    fn default() -> Self {
        Self {
            cargo_enabled: false,
            cargo_interval_days: 7,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConfig {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default)]
    pub last_checked_secs: Option<u64>,
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            auto_check: true,
            last_checked_secs: None,
            skipped_version: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub watched_folders: Vec<String>,
    #[serde(default)]
    pub thresholds: ScanThresholds,
    #[serde(default)]
    pub pinned_repo_paths: Vec<String>,
    #[serde(default = "default_trash_mode")]
    pub clean_mode: String,
    #[serde(default = "default_true")]
    pub show_stale_only: bool,
    #[serde(default)]
    pub notifications: NotificationConfig,
    #[serde(default)]
    pub auto_clean: AutoCleanConfig,
    #[serde(default)]
    pub updates: UpdateConfig,
}

fn default_trash_mode() -> String {
    "moveToTrash".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            watched_folders: Vec::new(),
            thresholds: ScanThresholds::default(),
            pinned_repo_paths: Vec::new(),
            clean_mode: "moveToTrash".into(),
            show_stale_only: true,
            notifications: NotificationConfig::default(),
            auto_clean: AutoCleanConfig::default(),
            updates: UpdateConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn is_permanent(&self) -> bool {
        self.clean_mode == "deletePermanently"
    }

    pub fn clean_mode_display_name(&self) -> &'static str {
        if self.is_permanent() {
            "Delete Permanently"
        } else {
            "Move to Trash"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpace {
    pub available_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerArtifact {
    pub id: String,
    pub path: String,
    pub relative_path: String,
    pub kind: String,
    pub kind_display_name: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub shared_clone_bytes: u64,
    #[serde(default)]
    pub age_days: u32,
    pub is_stale: bool,
    pub is_selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerRepo {
    pub id: String,
    pub root_path: String,
    pub display_name: String,
    pub parent_path: String,
    #[serde(default)]
    pub days_since_activity: u32,
    pub is_pinned: bool,
    pub artifacts: Vec<WorkerArtifact>,
}

impl WorkerRepo {
    pub fn total_size_bytes(&self) -> u64 {
        self.artifacts.iter().map(|a| a.size_bytes).sum()
    }

    pub fn selected_size_bytes(&self) -> u64 {
        self.artifacts
            .iter()
            .filter(|a| a.is_selected)
            .map(|a| a.size_bytes)
            .sum()
    }

    pub fn has_stale_artifacts(&self) -> bool {
        self.artifacts.iter().any(|a| a.is_stale)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerSystemItem {
    pub id: String,
    #[serde(default)]
    pub id_str: String,
    pub title: String,
    pub subtitle: String,
    pub command_description: String,
    #[serde(default)]
    pub estimated_size_bytes: Option<u64>,
    #[serde(default)]
    pub shared_clone_bytes: u64,
    pub is_available: bool,
    pub is_selected: bool,
    pub is_cli_task: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerStatePayload {
    pub config: AppConfig,
    #[serde(default)]
    pub suggested_folders: Vec<String>,
    pub app_version: String,
    pub install_channel: String,
    pub install_channel_display_name: String,
    #[serde(default)]
    pub should_auto_check_updates: bool,
    pub scheduler_backend: String,
    #[serde(default)]
    pub home_dir: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerScanPayload {
    pub repos: Vec<WorkerRepo>,
    pub system_items: Vec<WorkerSystemItem>,
    pub disk_space: Option<DiskSpace>,
    #[serde(default)]
    pub cancelled: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerCleanPayload {
    #[serde(default)]
    pub any_trashed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub body: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub asset: Option<ReleaseAssetInfo>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckUpdatesPayload {
    pub status: String,
    #[serde(default)]
    pub latest_version: Option<String>,
    #[serde(default)]
    pub release: Option<ReleaseInfo>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NixUpdatePayload {
    pub heading: String,
    pub instructions: String,
    #[serde(default)]
    pub command: Option<String>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;
    const TB: f64 = 1_000_000_000_000.0;
    let b = bytes as f64;
    if bytes < 1_000 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

pub fn abbreviate_home(path: &str, home_dir: Option<&str>) -> String {
    if let Some(home) = home_dir
        && !home.is_empty()
    {
        if path == home {
            return "~".into();
        }
        if let Some(rest) = path.strip_prefix(home)
            && rest.starts_with('/')
        {
            return format!("~{rest}");
        }
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_home() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1_500), "1.5 KB");
        assert_eq!(format_bytes(1_250_000_000), "1.25 GB");
        assert_eq!(
            abbreviate_home("/home/dev/code", Some("/home/dev")),
            "~/code"
        );
    }
}
