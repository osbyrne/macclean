use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use super::cleaner::advance_log_id_past;
use super::config::home_dir;
use super::models::CleanupLogEntry;

pub const MAX_HISTORY_ENTRIES: usize = 500;

#[derive(Clone, Debug)]
pub struct HistoryStore {
    history_path: PathBuf,
}

impl Default for HistoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryStore {
    pub fn new() -> Self {
        let history_path = ProjectDirs::from("com", "osbyrne", "MacClean")
            .map(|dirs| dirs.config_dir().join("history.json"))
            .unwrap_or_else(|| {
                home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".config")
                    .join("macclean")
                    .join("history.json")
            });
        Self { history_path }
    }

    pub fn with_path(history_path: PathBuf) -> Self {
        Self { history_path }
    }

    pub fn path(&self) -> &Path {
        &self.history_path
    }

    pub fn load(&self) -> Vec<CleanupLogEntry> {
        let Ok(bytes) = fs::read(&self.history_path) else {
            return Vec::new();
        };
        let Ok(mut entries) = serde_json::from_slice::<Vec<CleanupLogEntry>>(&bytes) else {
            return Vec::new();
        };
        entries.truncate(MAX_HISTORY_ENTRIES);
        if let Some(max_id) = entries.iter().map(|e| e.id).max() {
            advance_log_id_past(max_id);
        }
        entries
    }

    pub fn save(&self, entries: &[CleanupLogEntry]) -> io::Result<()> {
        if let Some(parent) = self.history_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let capped = &entries[..entries.len().min(MAX_HISTORY_ENTRIES)];
        let json = serde_json::to_vec_pretty(capped)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(&self.history_path, json)
    }

    pub fn prepend_and_save(&self, mut new_entries: Vec<CleanupLogEntry>) -> io::Result<()> {
        let mut existing = self.load();
        new_entries.append(&mut existing);
        new_entries.truncate(MAX_HISTORY_ENTRIES);
        self.save(&new_entries)
    }

    pub fn clear(&self) -> io::Result<()> {
        self.save(&[])
    }
}

/// Formats a UNIX timestamp relative to `now_secs` (e.g., "just now", "12m ago", "3h ago", "5d ago").
pub fn format_relative_timestamp(timestamp_secs: u64, now_secs: u64) -> String {
    let elapsed = now_secs.saturating_sub(timestamp_secs);
    if elapsed < 60 {
        "just now".into()
    } else if elapsed < 3_600 {
        format!("{}m ago", elapsed / 60)
    } else if elapsed < 86_400 {
        format!("{}h ago", elapsed / 3_600)
    } else {
        format!("{}d ago", elapsed / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_caps_history() {
        let tmp = tempfile::tempdir().unwrap();
        let store = HistoryStore::with_path(tmp.path().join("history.json"));

        let mut entries = Vec::new();
        for i in 1..=510u64 {
            entries.push(CleanupLogEntry::new(
                i,
                format!("/tmp/repo-{i}/node_modules"),
                Some(1_024),
                true,
                "Deleted permanently",
            ));
        }

        store.save(&entries).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(loaded[0].id, 1);

        store.clear().unwrap();
        assert!(store.load().is_empty());
    }

    #[test]
    fn formats_relative_timestamps() {
        assert_eq!(format_relative_timestamp(1_000, 1_020), "just now");
        assert_eq!(format_relative_timestamp(1_000, 1_360), "6m ago");
        assert_eq!(format_relative_timestamp(1_000, 8_200), "2h ago");
        assert_eq!(format_relative_timestamp(1_000, 260_200), "3d ago");
    }
}
