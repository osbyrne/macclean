use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

use super::models::{CleanMode, NotificationConfig, ScanThresholds, UpdateConfig};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub watched_folders: Vec<String>,
    pub thresholds: ScanThresholds,
    pub pinned_repo_paths: BTreeSet<String>,
    pub clean_mode: CleanMode,
    pub show_stale_only: bool,
    #[serde(default)]
    pub notifications: NotificationConfig,
    #[serde(default)]
    pub updates: UpdateConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            watched_folders: Self::default_watched_folders(),
            thresholds: ScanThresholds::default(),
            pinned_repo_paths: BTreeSet::new(),
            clean_mode: CleanMode::MoveToTrash,
            show_stale_only: true,
            notifications: NotificationConfig::default(),
            updates: UpdateConfig::default(),
        }
    }
}

const COMMON_CODE_DIRS: &[&str] = &[
    "code",
    "Developer",
    "Projects",
    "dev",
    "src",
    "workspace",
    "repos",
];

impl AppConfig {
    pub fn default_watched_folders() -> Vec<String> {
        suggested_watched_folders()
    }
}

pub fn suggested_watched_folders() -> Vec<String> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for name in COMMON_CODE_DIRS {
        let candidate = home.join(name);
        if candidate.is_dir() {
            let canonical = fs::canonicalize(&candidate).unwrap_or(candidate);
            let path_str = canonical.to_string_lossy().into_owned();
            if seen.insert(path_str.clone()) {
                found.push(path_str);
            }
        }
    }
    found
}

pub fn home_dir() -> Option<PathBuf> {
    UserDirs::new().map(|u| u.home_dir().to_path_buf())
}

pub fn abbreviate_home(path: &str) -> String {
    if let Some(home) = home_dir() {
        let home_str = home.to_string_lossy();
        if let Some(rest) = path.strip_prefix(home_str.as_ref()) {
            if rest.is_empty() {
                return "~".to_string();
            }
            if rest.starts_with('/') || rest.starts_with('\\') {
                return format!("~{rest}");
            }
        }
    }
    path.to_string()
}

#[derive(Clone, Debug)]
pub struct ConfigStore {
    config_path: PathBuf,
}

impl Default for ConfigStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigStore {
    pub fn new() -> Self {
        let config_path = ProjectDirs::from("com", "osbyrne", "MacClean")
            .map(|dirs| dirs.config_dir().join("config.json"))
            .unwrap_or_else(|| {
                home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".config")
                    .join("macclean")
                    .join("config.json")
            });
        Self { config_path }
    }

    pub fn with_path(config_path: PathBuf) -> Self {
        Self { config_path }
    }

    pub fn path(&self) -> &Path {
        &self.config_path
    }

    pub fn load(&self) -> AppConfig {
        if let Ok(bytes) = fs::read(&self.config_path)
            && let Ok(cfg) = serde_json::from_slice::<AppConfig>(&bytes)
        {
            return cfg;
        }

        // One-time best-effort migration from legacy macOS UserDefaults config.
        #[cfg(target_os = "macos")]
        if let Some(migrated) = load_legacy_macos_defaults() {
            let _ = self.save(&migrated);
            return migrated;
        }

        AppConfig::default()
    }

    pub fn save(&self, config: &AppConfig) -> std::io::Result<()> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(config)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.config_path, json)
    }
}

#[cfg(target_os = "macos")]
fn load_legacy_macos_defaults() -> Option<AppConfig> {
    let plist = home_dir()?
        .join("Library")
        .join("Preferences")
        .join("com.osbyrne.macclean.plist");
    if !plist.exists() {
        return None;
    }
    let output = std::process::Command::new("defaults")
        .args([
            "read",
            "com.osbyrne.macclean",
            "com.osbyrne.macclean.config.v1",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    // `defaults read` formats Data values as `<7b227761 ...>` hex pairs.
    let raw = String::from_utf8_lossy(&output.stdout);
    let hex_only: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex_only.is_empty() || !hex_only.len().is_multiple_of(2) {
        return None;
    }
    let mut bytes = Vec::with_capacity(hex_only.len() / 2);
    for pair in hex_only.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).ok()?;
        let byte = u8::from_str_radix(s, 16).ok()?;
        bytes.push(byte);
    }
    serde_json::from_slice::<AppConfig>(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_config_file() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ConfigStore::with_path(tmp.path().join("config.json"));

        let mut cfg = AppConfig {
            watched_folders: vec!["/tmp/code".into()],
            thresholds: ScanThresholds {
                js_days: 5,
                rust_days: 20,
                android_days: 10,
                swift_days: 12,
                python_days: 15,
                nix_gc_days: 30,
            },
            pinned_repo_paths: BTreeSet::from(["/tmp/code/pinned".into()]),
            clean_mode: CleanMode::DeletePermanently,
            show_stale_only: false,
            notifications: NotificationConfig::default(),
            updates: UpdateConfig {
                auto_check: false,
                last_checked_secs: Some(1_790_000_000),
                skipped_version: Some("0.5.0".into()),
            },
        };
        store.save(&cfg).unwrap();
        let loaded = store.load();
        assert_eq!(loaded, cfg);

        cfg.show_stale_only = true;
        store.save(&cfg).unwrap();
        assert!(store.load().show_stale_only);
    }

    #[test]
    fn deserializes_legacy_config_without_notifications_field() {
        let legacy_json = r#"{
            "watchedFolders": ["/tmp/code"],
            "thresholds": {
                "jsDays": 7,
                "rustDays": 30,
                "androidDays": 14,
                "swiftDays": 14,
                "pythonDays": 14,
                "nixGCDays": 14
            },
            "pinnedRepoPaths": [],
            "cleanMode": "moveToTrash",
            "showStaleOnly": true
        }"#;
        let cfg: AppConfig = serde_json::from_str(legacy_json).unwrap();
        assert!(!cfg.notifications.enabled);
        assert_eq!(cfg.notifications.low_disk_threshold_gb, 20);
        assert_eq!(cfg.notifications.min_reclaimable_gb, 1);
        assert!(cfg.updates.auto_check);
        assert_eq!(cfg.updates.last_checked_secs, None);
        assert_eq!(cfg.updates.skipped_version, None);
    }
}
