use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Javascript,
    Rust,
    Android,
    Swift,
    Python,
}

impl ArtifactKind {
    pub const ALL: [ArtifactKind; 5] = [
        ArtifactKind::Javascript,
        ArtifactKind::Rust,
        ArtifactKind::Android,
        ArtifactKind::Swift,
        ArtifactKind::Python,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            ArtifactKind::Javascript => "JS / Bun",
            ArtifactKind::Rust => "Rust",
            ArtifactKind::Android => "Android",
            ArtifactKind::Swift => "Swift",
            ArtifactKind::Python => "Python",
        }
    }

    pub fn default_max_age_days(self) -> u32 {
        match self {
            ArtifactKind::Javascript => 7,
            ArtifactKind::Rust => 30,
            ArtifactKind::Android => 14,
            ArtifactKind::Swift => 14,
            ArtifactKind::Python => 14,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactItem {
    pub id: String,
    pub path: PathBuf,
    pub relative_path: String,
    pub kind: ArtifactKind,
    pub size_bytes: u64,
    pub shared_clone_bytes: u64,
    pub is_stale: bool,
    pub is_selected: bool,
}

impl ArtifactItem {
    pub fn new(
        path: PathBuf,
        relative_path: String,
        kind: ArtifactKind,
        size_bytes: u64,
        is_stale: bool,
        is_selected: bool,
    ) -> Self {
        let id = path.to_string_lossy().into_owned();
        Self {
            id,
            path,
            relative_path,
            kind,
            size_bytes,
            shared_clone_bytes: 0,
            is_stale,
            is_selected,
        }
    }

    pub fn with_shared_clone_bytes(mut self, shared_clone_bytes: u64) -> Self {
        self.shared_clone_bytes = shared_clone_bytes;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoGroup {
    pub id: String,
    pub root_path: PathBuf,
    pub display_name: String,
    pub parent_path: String,
    pub last_activity: SystemTime,
    pub artifacts: Vec<ArtifactItem>,
    pub is_pinned: bool,
}

impl RepoGroup {
    pub fn new(
        root_path: PathBuf,
        display_name: String,
        parent_path: String,
        last_activity: SystemTime,
        artifacts: Vec<ArtifactItem>,
        is_pinned: bool,
    ) -> Self {
        let id = root_path.to_string_lossy().into_owned();
        Self {
            id,
            root_path,
            display_name,
            parent_path,
            last_activity,
            artifacts,
            is_pinned,
        }
    }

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

    pub fn total_shared_clone_bytes(&self) -> u64 {
        self.artifacts.iter().map(|a| a.shared_clone_bytes).sum()
    }

    pub fn selected_shared_clone_bytes(&self) -> u64 {
        self.artifacts
            .iter()
            .filter(|a| a.is_selected)
            .map(|a| a.shared_clone_bytes)
            .sum()
    }

    pub fn has_stale_artifacts(&self) -> bool {
        self.artifacts.iter().any(|a| a.is_stale)
    }

    pub fn days_since_activity(&self, now: SystemTime) -> u32 {
        days_between(self.last_activity, now)
    }
}

pub fn days_between(earlier: SystemTime, later: SystemTime) -> u32 {
    match later.duration_since(earlier) {
        Ok(dur) => (dur.as_secs() / 86_400) as u32,
        Err(_) => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemCleanupKind {
    BunCache,
    CargoCache,
    CargoSources,
    NpmCache,
    PnpmStore,
    YarnCache,
    GradleCache,
    MavenCache,
    UvCache,
    PipCache,
    PoetryCache,
    GoCache,
    GoModCache,
    PlaywrightCache,
    HuggingFaceCache,
    OllamaModels,
    XcodeDerivedData,
    XcodeSimulators,
    XcodeArchives,
    CocoaPodsCache,
    DockerPrune,
    Homebrew,
    NixGc,
    NixOptimise,
    FlatpakUnused,
    ScoopCache,
}

impl SystemCleanupKind {
    pub fn id(self) -> &'static str {
        match self {
            SystemCleanupKind::BunCache => "bunCache",
            SystemCleanupKind::CargoCache => "cargoCache",
            SystemCleanupKind::CargoSources => "cargoSources",
            SystemCleanupKind::NpmCache => "npmCache",
            SystemCleanupKind::PnpmStore => "pnpmStore",
            SystemCleanupKind::YarnCache => "yarnCache",
            SystemCleanupKind::GradleCache => "gradleCache",
            SystemCleanupKind::MavenCache => "mavenCache",
            SystemCleanupKind::UvCache => "uvCache",
            SystemCleanupKind::PipCache => "pipCache",
            SystemCleanupKind::PoetryCache => "poetryCache",
            SystemCleanupKind::GoCache => "goCache",
            SystemCleanupKind::GoModCache => "goModCache",
            SystemCleanupKind::PlaywrightCache => "playwrightCache",
            SystemCleanupKind::HuggingFaceCache => "huggingFaceCache",
            SystemCleanupKind::OllamaModels => "ollamaModels",
            SystemCleanupKind::XcodeDerivedData => "xcodeDerivedData",
            SystemCleanupKind::XcodeSimulators => "xcodeSimulators",
            SystemCleanupKind::XcodeArchives => "xcodeArchives",
            SystemCleanupKind::CocoaPodsCache => "cocoapodsCache",
            SystemCleanupKind::DockerPrune => "dockerPrune",
            SystemCleanupKind::Homebrew => "homebrew",
            SystemCleanupKind::NixGc => "nixGC",
            SystemCleanupKind::NixOptimise => "nixOptimise",
            SystemCleanupKind::FlatpakUnused => "flatpakUnused",
            SystemCleanupKind::ScoopCache => "scoopCache",
        }
    }

    pub fn is_cli_task(self) -> bool {
        matches!(
            self,
            SystemCleanupKind::DockerPrune
                | SystemCleanupKind::Homebrew
                | SystemCleanupKind::NixGc
                | SystemCleanupKind::NixOptimise
                | SystemCleanupKind::FlatpakUnused
                | SystemCleanupKind::ScoopCache
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpace {
    pub available_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemCleanupItem {
    pub id: SystemCleanupKind,
    pub title: String,
    pub subtitle: String,
    pub command_description: String,
    pub estimated_size_bytes: Option<u64>,
    pub shared_clone_bytes: u64,
    pub is_available: bool,
    pub is_selected: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanMode {
    #[default]
    MoveToTrash,
    DeletePermanently,
}

impl CleanMode {
    pub const ALL: [CleanMode; 2] = [CleanMode::MoveToTrash, CleanMode::DeletePermanently];

    pub fn display_name(self) -> &'static str {
        match self {
            CleanMode::MoveToTrash => {
                if cfg!(target_os = "windows") {
                    "Move to Recycle Bin"
                } else {
                    "Move to Trash"
                }
            }
            CleanMode::DeletePermanently => "Delete Permanently",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupOutcome {
    pub target: String,
    pub freed_bytes: Option<u64>,
    pub moved_to_trash: bool,
    pub succeeded: bool,
    pub detail: String,
}

impl CleanupOutcome {
    pub fn new(
        target: impl Into<String>,
        freed_bytes: Option<u64>,
        succeeded: bool,
        detail: impl Into<String>,
    ) -> Self {
        Self::with_trash_flag(target, freed_bytes, false, succeeded, detail)
    }

    pub fn with_trash_flag(
        target: impl Into<String>,
        freed_bytes: Option<u64>,
        moved_to_trash: bool,
        succeeded: bool,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            target: target.into(),
            freed_bytes,
            moved_to_trash,
            succeeded,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationSchedule {
    Off,
    Daily,
    #[default]
    Weekly,
    Custom,
}

impl NotificationSchedule {
    pub const ALL: [NotificationSchedule; 4] = [
        NotificationSchedule::Off,
        NotificationSchedule::Daily,
        NotificationSchedule::Weekly,
        NotificationSchedule::Custom,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            NotificationSchedule::Off => "Off",
            NotificationSchedule::Daily => "Daily",
            NotificationSchedule::Weekly => "Weekly",
            NotificationSchedule::Custom => "Custom",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_low_disk_threshold_gb")]
    pub low_disk_threshold_gb: u32,
    #[serde(default)]
    pub schedule: NotificationSchedule,
    #[serde(default = "default_custom_cron")]
    pub custom_cron: String,
    #[serde(default = "default_min_reclaimable_gb")]
    pub min_reclaimable_gb: u32,
}

fn default_low_disk_threshold_gb() -> u32 {
    20
}

fn default_custom_cron() -> String {
    "0 9 * * 1".into()
}

fn default_min_reclaimable_gb() -> u32 {
    1
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            low_disk_threshold_gb: default_low_disk_threshold_gb(),
            schedule: NotificationSchedule::Weekly,
            custom_cron: default_custom_cron(),
            min_reclaimable_gb: default_min_reclaimable_gb(),
        }
    }
}

impl NotificationConfig {
    pub fn low_disk_threshold_bytes(&self) -> u64 {
        u64::from(self.low_disk_threshold_gb) * 1_000_000_000
    }

    pub fn min_reclaimable_bytes(&self) -> u64 {
        u64::from(self.min_reclaimable_gb) * 1_000_000_000
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConfig {
    #[serde(default = "default_auto_check_updates")]
    pub auto_check: bool,
    #[serde(default)]
    pub last_checked_secs: Option<u64>,
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn default_auto_check_updates() -> bool {
    true
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            auto_check: default_auto_check_updates(),
            last_checked_secs: None,
            skipped_version: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanThresholds {
    pub js_days: u32,
    pub rust_days: u32,
    pub android_days: u32,
    pub swift_days: u32,
    pub python_days: u32,
    #[serde(rename = "nixGCDays", alias = "nixGcDays")]
    pub nix_gc_days: u32,
}

impl Default for ScanThresholds {
    fn default() -> Self {
        Self {
            js_days: ArtifactKind::Javascript.default_max_age_days(),
            rust_days: ArtifactKind::Rust.default_max_age_days(),
            android_days: ArtifactKind::Android.default_max_age_days(),
            swift_days: ArtifactKind::Swift.default_max_age_days(),
            python_days: ArtifactKind::Python.default_max_age_days(),
            nix_gc_days: 14,
        }
    }
}

impl ScanThresholds {
    pub fn max_age_days(&self, kind: ArtifactKind) -> u32 {
        match kind {
            ArtifactKind::Javascript => self.js_days,
            ArtifactKind::Rust => self.rust_days,
            ArtifactKind::Android => self.android_days,
            ArtifactKind::Swift => self.swift_days,
            ArtifactKind::Python => self.python_days,
        }
    }
}

/// Formats a byte count using decimal SI units (KB, MB, GB, TB) to match
/// macOS Finder / `ByteCountFormatter(.file)` and modern file managers.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_sizes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1_500), "1.5 KB");
        assert_eq!(format_bytes(25_400_000), "25.4 MB");
        assert_eq!(format_bytes(1_250_000_000), "1.25 GB");
    }
}
