use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::cleaner::{SystemCleaner, disk_space_for_path};
use super::config::{ConfigStore, home_dir};
use super::models::{DiskSpace, NotificationConfig, NotificationSchedule, format_bytes};
use super::scanner::RepoScanner;

pub const LAUNCHD_LABEL: &str = "com.osbyrne.macclean.check";
const LOW_DISK_COOLDOWN_SECS: u64 = 24 * 3600;
const DAILY_INTERVAL_SECS: u64 = 23 * 3600;
const WEEKLY_INTERVAL_SECS: u64 = 6 * 24 * 3600 + 23 * 3600;
const CUSTOM_CRON_COOLDOWN_SECS: u64 = 55 * 60;
#[cfg(target_os = "macos")]
const CHECK_INTERVAL_SECS: u32 = 900; // 15 minutes

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeParts {
    pub minute: u32,
    pub hour: u32,
    pub day: u32,
    pub month: u32,
    /// 0 = Sunday .. 6 = Saturday
    pub weekday: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CronField {
    allowed: Vec<bool>,
    min: u32,
}

impl CronField {
    fn parse(spec: &str, min: u32, max: u32, allow_seven_as_sunday: bool) -> Result<Self, String> {
        let len = (max - min + 1) as usize;
        let mut allowed = vec![false; len];
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("empty cron field".into());
        }

        for part in trimmed.split(',') {
            let part = part.trim();
            if part.is_empty() {
                return Err("empty list element in cron field".into());
            }
            let (range_part, step) = match part.split_once('/') {
                Some((lhs, rhs)) => {
                    let s: u32 = rhs
                        .parse()
                        .map_err(|_| format!("invalid cron step '{rhs}'"))?;
                    if s == 0 {
                        return Err("cron step must be >= 1".into());
                    }
                    (lhs, s)
                }
                None => (part, 1),
            };

            let (start, end) = if range_part == "*" {
                (min, max)
            } else if let Some((a, b)) = range_part.split_once('-') {
                let mut sa: u32 = a
                    .parse()
                    .map_err(|_| format!("invalid cron range start '{a}'"))?;
                let mut sb: u32 = b
                    .parse()
                    .map_err(|_| format!("invalid cron range end '{b}'"))?;
                if allow_seven_as_sunday {
                    if sa == 7 {
                        sa = 0;
                    }
                    if sb == 7 {
                        sb = 0;
                    }
                }
                if sa < min || sb > max || sa > sb {
                    return Err(format!(
                        "cron range '{range_part}' out of bounds {min}..={max}"
                    ));
                }
                (sa, sb)
            } else {
                let mut val: u32 = range_part
                    .parse()
                    .map_err(|_| format!("invalid cron value '{range_part}'"))?;
                if allow_seven_as_sunday && val == 7 {
                    val = 0;
                }
                if val < min || val > max {
                    return Err(format!("cron value '{val}' out of bounds {min}..={max}"));
                }
                if part.contains('/') {
                    (val, max)
                } else {
                    (val, val)
                }
            };

            let mut cur = start;
            while cur <= end {
                allowed[(cur - min) as usize] = true;
                match cur.checked_add(step) {
                    Some(next) => cur = next,
                    None => break,
                }
            }
        }

        if !allowed.iter().any(|&v| v) {
            return Err("cron field matches no values".into());
        }
        Ok(Self { allowed, min })
    }

    fn matches(&self, value: u32) -> bool {
        value
            .checked_sub(self.min)
            .and_then(|idx| self.allowed.get(idx as usize).copied())
            .unwrap_or(false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CronExpr {
    pub minute: CronField,
    pub hour: CronField,
    pub day: CronField,
    pub month: CronField,
    pub weekday: CronField,
}

impl CronExpr {
    pub fn parse(expr: &str) -> Result<Self, String> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(format!(
                "expected 5 cron fields (min hour day month weekday), got {}",
                fields.len()
            ));
        }
        Ok(Self {
            minute: CronField::parse(fields[0], 0, 59, false)?,
            hour: CronField::parse(fields[1], 0, 23, false)?,
            day: CronField::parse(fields[2], 1, 31, false)?,
            month: CronField::parse(fields[3], 1, 12, false)?,
            weekday: CronField::parse(fields[4], 0, 6, true)?,
        })
    }

    pub fn matches(&self, dt: DateTimeParts) -> bool {
        self.minute.matches(dt.minute)
            && self.hour.matches(dt.hour)
            && self.day.matches(dt.day)
            && self.month.matches(dt.month)
            && self.weekday.matches(dt.weekday)
    }

    /// Returns true if any minute in `[now - (window_minutes - 1) ..= now]` matched.
    pub fn matches_recent_window(&self, now_secs: u64, window_minutes: u32) -> bool {
        let count = window_minutes.max(1);
        for offset_min in 0..count {
            let sample = now_secs.saturating_sub(u64::from(offset_min) * 60);
            if self.matches(local_datetime_parts(sample)) {
                return true;
            }
        }
        false
    }
}

pub fn validate_cron(expr: &str) -> Result<(), String> {
    CronExpr::parse(expr).map(|_| ())
}

/// Converts a UNIX timestamp (seconds) into UTC civil date-time components.
pub fn utc_datetime_parts(unix_secs: u64) -> DateTimeParts {
    let secs_of_day = (unix_secs % 86_400) as u32;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;

    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    // 1970-01-01 was Thursday (4)
    let weekday = (((unix_secs / 86_400) + 4) % 7) as u32;

    DateTimeParts {
        minute,
        hour,
        day,
        month,
        weekday,
    }
}

/// Best-effort local time parts (falls back to UTC if unavailable).
pub fn local_datetime_parts(unix_secs: u64) -> DateTimeParts {
    #[cfg(unix)]
    {
        // Query local UTC offset once via `date +%z` (e.g. "+0200", "-0500").
        if let Ok(out) = Command::new("date").arg("+%z").output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(offset_secs) = parse_tz_offset(s.trim()) {
                let adjusted = (unix_secs as i64 + offset_secs).max(0) as u64;
                return utc_datetime_parts(adjusted);
            }
        }
    }
    utc_datetime_parts(unix_secs)
}

#[cfg(unix)]
fn parse_tz_offset(s: &str) -> Option<i64> {
    if s.len() != 5 {
        return None;
    }
    let sign = match &s[0..1] {
        "+" => 1i64,
        "-" => -1i64,
        _ => return None,
    };
    let hours: i64 = s[1..3].parse().ok()?;
    let mins: i64 = s[3..5].parse().ok()?;
    Some(sign * (hours * 3600 + mins * 60))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyState {
    pub last_checked_secs: Option<u64>,
    pub last_low_disk_notified_secs: Option<u64>,
    pub last_scheduled_notified_secs: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct NotifyStateStore {
    path: PathBuf,
}

impl NotifyStateStore {
    pub fn for_config_store(config_store: &ConfigStore) -> Self {
        let path = config_store
            .path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("notify_state.json");
        Self { path }
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> NotifyState {
        if let Ok(bytes) = fs::read(&self.path)
            && let Ok(state) = serde_json::from_slice::<NotifyState>(&bytes)
        {
            return state;
        }
        NotifyState::default()
    }

    pub fn save(&self, state: &NotifyState) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(state)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.path, json)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    LowDisk,
    Scheduled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationPayload {
    pub kind: TriggerKind,
    pub title: String,
    pub body: String,
}

pub fn decide_notification(
    cfg: &NotificationConfig,
    state: &NotifyState,
    disk_space: Option<DiskSpace>,
    reclaimable_bytes: u64,
    stale_repo_count: usize,
    now_secs: u64,
    force: bool,
) -> Option<NotificationPayload> {
    if !cfg.enabled && !force {
        return None;
    }

    // 1. Low disk space trigger takes priority.
    if let Some(ds) = disk_space
        && cfg.low_disk_threshold_gb > 0
        && ds.available_bytes < cfg.low_disk_threshold_bytes()
    {
        let cooled_down = force
            || state
                .last_low_disk_notified_secs
                .map(|last| now_secs.saturating_sub(last) >= LOW_DISK_COOLDOWN_SECS)
                .unwrap_or(true);
        if cooled_down {
            let body = if reclaimable_bytes > 0 {
                format!(
                    "Only {} free (below {} GB). {} of stale artifacts ready to clean across {} repo(s).",
                    format_bytes(ds.available_bytes),
                    cfg.low_disk_threshold_gb,
                    format_bytes(reclaimable_bytes),
                    stale_repo_count
                )
            } else {
                format!(
                    "Only {} free (below {} GB threshold). Open MacClean to inspect caches.",
                    format_bytes(ds.available_bytes),
                    cfg.low_disk_threshold_gb
                )
            };
            return Some(NotificationPayload {
                kind: TriggerKind::LowDisk,
                title: "MacClean: Low Disk Space".into(),
                body,
            });
        }
    }

    // 2. Periodic schedule trigger.
    let schedule_due = match cfg.schedule {
        NotificationSchedule::Off => false,
        NotificationSchedule::Daily => {
            force
                || state
                    .last_scheduled_notified_secs
                    .map(|last| now_secs.saturating_sub(last) >= DAILY_INTERVAL_SECS)
                    .unwrap_or(true)
        }
        NotificationSchedule::Weekly => {
            force
                || state
                    .last_scheduled_notified_secs
                    .map(|last| now_secs.saturating_sub(last) >= WEEKLY_INTERVAL_SECS)
                    .unwrap_or(true)
        }
        NotificationSchedule::Custom => {
            if force {
                true
            } else if let Ok(expr) = CronExpr::parse(&cfg.custom_cron) {
                let cooled_down = state
                    .last_scheduled_notified_secs
                    .map(|last| now_secs.saturating_sub(last) >= CUSTOM_CRON_COOLDOWN_SECS)
                    .unwrap_or(true);
                cooled_down && expr.matches_recent_window(now_secs, 15)
            } else {
                false
            }
        }
    };

    if schedule_due && (force || reclaimable_bytes >= cfg.min_reclaimable_bytes()) {
        let free_hint = disk_space
            .map(|ds| format!(" ({} free)", format_bytes(ds.available_bytes)))
            .unwrap_or_default();
        let body = if reclaimable_bytes > 0 {
            format!(
                "{} of stale build artifacts & caches ready to clean across {} repo(s){}.",
                format_bytes(reclaimable_bytes),
                stale_repo_count,
                free_hint
            )
        } else {
            format!("Everything looks clean{free_hint}.")
        };
        return Some(NotificationPayload {
            kind: TriggerKind::Scheduled,
            title: "MacClean: Scheduled Cleanup Reminder".into(),
            body,
        });
    }

    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    Disabled,
    NoNotification {
        available_bytes: Option<u64>,
        reclaimable_bytes: u64,
    },
    Notified(NotificationPayload),
    Error(String),
}

pub fn run_background_check(
    config_store: &ConfigStore,
    state_store: &NotifyStateStore,
    force: bool,
    dry_run: bool,
) -> CheckOutcome {
    let config = config_store.load();
    if !config.notifications.enabled && !force {
        return CheckOutcome::Disabled;
    }

    let now = SystemTime::now();
    let now_secs = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();

    let roots: Vec<PathBuf> = config.watched_folders.iter().map(PathBuf::from).collect();
    let disk_probe = roots.first().cloned().or_else(home_dir);
    let disk_space = disk_probe.as_deref().and_then(disk_space_for_path);

    let scanner = RepoScanner::new();
    let cleaner = SystemCleaner::new();
    let (repos, system_items) = std::thread::scope(|scope| {
        let sys_handle = scope.spawn(|| cleaner.detect_items(config.thresholds.nix_gc_days));
        let repos = scanner.scan(&roots, &config.thresholds, &config.pinned_repo_paths, now);
        let sys = sys_handle.join().unwrap_or_default();
        (repos, sys)
    });

    let stale_repos: Vec<_> = repos
        .iter()
        .filter(|r| !r.is_pinned && r.has_stale_artifacts())
        .collect();
    let repo_reclaimable: u64 = stale_repos
        .iter()
        .flat_map(|r| r.artifacts.iter())
        .filter(|a| a.is_stale)
        .map(|a| a.size_bytes)
        .sum();
    let sys_reclaimable: u64 = system_items
        .iter()
        .filter(|i| i.is_available && !i.id.is_cli_task())
        .filter_map(|i| i.estimated_size_bytes)
        .sum();
    let reclaimable_bytes = repo_reclaimable + sys_reclaimable;

    let mut state = state_store.load();
    let decision = decide_notification(
        &config.notifications,
        &state,
        disk_space,
        reclaimable_bytes,
        stale_repos.len(),
        now_secs,
        force,
    );

    if !dry_run {
        state.last_checked_secs = Some(now_secs);
    }

    match decision {
        Some(payload) => {
            if !dry_run {
                if let Err(err) = send_notification(&payload.title, &payload.body) {
                    let _ = state_store.save(&state);
                    return CheckOutcome::Error(err);
                }
                match payload.kind {
                    TriggerKind::LowDisk => state.last_low_disk_notified_secs = Some(now_secs),
                    TriggerKind::Scheduled => state.last_scheduled_notified_secs = Some(now_secs),
                }
                let _ = state_store.save(&state);
            }
            CheckOutcome::Notified(payload)
        }
        None => {
            if !dry_run {
                let _ = state_store.save(&state);
            }
            CheckOutcome::NoNotification {
                available_bytes: disk_space.map(|d| d.available_bytes),
                reclaimable_bytes,
            }
        }
    }
}

pub fn scheduler_backend_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "launchd"
    } else if cfg!(target_os = "linux") {
        "systemd"
    } else if cfg!(target_os = "windows") {
        "Task Scheduler"
    } else {
        "scheduler"
    }
}

pub fn is_scheduler_installed() -> bool {
    #[cfg(target_os = "macos")]
    {
        launchd_plist_path().map(|p| p.exists()).unwrap_or(false)
    }
    #[cfg(target_os = "linux")]
    {
        systemd_timer_path().map(|p| p.exists()).unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("schtasks")
            .args(["/Query", "/TN", "MacCleanCheck"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        false
    }
}

pub fn sync_scheduler(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not resolve MacClean executable path: {e}"))?;
        install_scheduler(&exe)
    } else {
        uninstall_scheduler()
    }
}

#[cfg(target_os = "macos")]
fn launchd_plist_path() -> Option<PathBuf> {
    Some(
        home_dir()?
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCHD_LABEL}.plist")),
    )
}

#[cfg(target_os = "macos")]
fn render_launchd_plist(exe_path: &Path) -> String {
    let exe_escaped = xml_escape(&exe_path.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LAUNCHD_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe_escaped}</string>
        <string>check</string>
    </array>
    <key>StartInterval</key>
    <integer>{CHECK_INTERVAL_SECS}</integer>
    <key>RunAtLoad</key>
    <false/>
    <key>ProcessType</key>
    <string>Background</string>
</dict>
</plist>
"#
    )
}

#[cfg(target_os = "macos")]
fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "macos")]
fn current_uid() -> Option<String> {
    let out = Command::new("id").arg("-u").output().ok()?;
    if out.status.success() {
        let uid = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !uid.is_empty() {
            return Some(uid);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn install_scheduler(exe_path: &Path) -> Result<(), String> {
    let plist_path =
        launchd_plist_path().ok_or_else(|| "Could not determine home directory".to_string())?;
    if let Some(parent) = plist_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create LaunchAgents directory: {e}"))?;
    }
    let plist_body = render_launchd_plist(exe_path);
    fs::write(&plist_path, plist_body)
        .map_err(|e| format!("Failed to write launchd plist: {e}"))?;

    let plist_str = plist_path.to_string_lossy().into_owned();
    if let Some(uid) = current_uid() {
        let domain = format!("gui/{uid}");
        let _ = Command::new("launchctl")
            .args(["bootout", &domain, &plist_str])
            .output();
        let boot = Command::new("launchctl")
            .args(["bootstrap", &domain, &plist_str])
            .output();
        if let Ok(out) = boot
            && out.status.success()
        {
            return Ok(());
        }
    }
    // Fallback for environments where gui/<uid> bootstrap is unavailable.
    let _ = Command::new("launchctl")
        .args(["unload", &plist_str])
        .output();
    let load = Command::new("launchctl")
        .args(["load", "-w", &plist_str])
        .output()
        .map_err(|e| format!("Failed to invoke launchctl: {e}"))?;
    if load.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&load.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            "launchctl load failed".into()
        } else {
            stderr
        })
    }
}

#[cfg(target_os = "macos")]
pub fn uninstall_scheduler() -> Result<(), String> {
    let Some(plist_path) = launchd_plist_path() else {
        return Ok(());
    };
    if plist_path.exists() {
        let plist_str = plist_path.to_string_lossy().into_owned();
        if let Some(uid) = current_uid() {
            let domain = format!("gui/{uid}");
            let _ = Command::new("launchctl")
                .args(["bootout", &domain, &plist_str])
                .output();
        }
        let _ = Command::new("launchctl")
            .args(["unload", "-w", &plist_str])
            .output();
        fs::remove_file(&plist_path).map_err(|e| format!("Failed to remove launchd plist: {e}"))?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn systemd_dir() -> Option<PathBuf> {
    Some(home_dir()?.join(".config").join("systemd").join("user"))
}

#[cfg(target_os = "linux")]
fn systemd_timer_path() -> Option<PathBuf> {
    Some(systemd_dir()?.join("macclean-check.timer"))
}

#[cfg(target_os = "linux")]
pub fn install_scheduler(exe_path: &Path) -> Result<(), String> {
    let dir = systemd_dir().ok_or_else(|| "Could not determine home directory".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create systemd user dir: {e}"))?;
    let service = format!(
        "[Unit]\nDescription=MacClean proactive disk check\n\n[Service]\nType=oneshot\nExecStart=\"{}\" check\n",
        exe_path.to_string_lossy()
    );
    let timer = "[Unit]\nDescription=Run MacClean disk check every 15 minutes\n\n[Timer]\nOnCalendar=*:0/15\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n";
    fs::write(dir.join("macclean-check.service"), service)
        .map_err(|e| format!("Failed to write systemd service: {e}"))?;
    fs::write(dir.join("macclean-check.timer"), timer)
        .map_err(|e| format!("Failed to write systemd timer: {e}"))?;
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    let out = Command::new("systemctl")
        .args(["--user", "enable", "--now", "macclean-check.timer"])
        .output()
        .map_err(|e| format!("Failed to invoke systemctl: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(target_os = "linux")]
pub fn uninstall_scheduler() -> Result<(), String> {
    let _ = Command::new("systemctl")
        .args(["--user", "disable", "--now", "macclean-check.timer"])
        .output();
    if let Some(dir) = systemd_dir() {
        let _ = fs::remove_file(dir.join("macclean-check.timer"));
        let _ = fs::remove_file(dir.join("macclean-check.service"));
    }
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn install_scheduler(exe_path: &Path) -> Result<(), String> {
    let task_cmd = format!("\"{}\" check", exe_path.to_string_lossy());
    let out = Command::new("schtasks")
        .args([
            "/Create",
            "/F",
            "/SC",
            "MINUTE",
            "/MO",
            "15",
            "/TN",
            "MacCleanCheck",
            "/TR",
            &task_cmd,
        ])
        .output()
        .map_err(|e| format!("Failed to invoke schtasks: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(target_os = "windows")]
pub fn uninstall_scheduler() -> Result<(), String> {
    let _ = Command::new("schtasks")
        .args(["/Delete", "/F", "/TN", "MacCleanCheck"])
        .output();
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn install_scheduler(_exe_path: &Path) -> Result<(), String> {
    Err("Background scheduler is not supported on this platform".into())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn uninstall_scheduler() -> Result<(), String> {
    Ok(())
}

pub fn send_notification(title: &str, body: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display notification \"{}\" with title \"{}\" sound name \"default\"",
            escape(body),
            escape(title)
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Failed to run osascript: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                "osascript notification failed".into()
            } else {
                err
            })
        }
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("notify-send")
            .args(["--app-name=MacClean", "--", title, body])
            .output()
            .map_err(|e| format!("Failed to run notify-send: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        let escape = |s: &str| s.replace('\'', "''");
        let ps = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
             $template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
             $texts = $template.GetElementsByTagName('text'); \
             $texts.Item(0).AppendChild($template.CreateTextNode('{}')) | Out-Null; \
             $texts.Item(1).AppendChild($template.CreateTextNode('{}')) | Out-Null; \
             $toast = [Windows.UI.Notifications.ToastNotification]::new($template); \
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('MacClean').Show($toast);",
            escape(title),
            escape(body)
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
            .map_err(|e| format!("Failed to send Windows notification: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, body);
        Err("Native notifications are not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_matches_cron_expressions() {
        let expr = CronExpr::parse("0 9 * * 1").unwrap();
        assert!(expr.matches(DateTimeParts {
            minute: 0,
            hour: 9,
            day: 15,
            month: 6,
            weekday: 1,
        }));
        assert!(!expr.matches(DateTimeParts {
            minute: 5,
            hour: 9,
            day: 15,
            month: 6,
            weekday: 1,
        }));

        let step = CronExpr::parse("*/15 8-18 * * 1-5").unwrap();
        assert!(step.matches(DateTimeParts {
            minute: 30,
            hour: 10,
            day: 3,
            month: 4,
            weekday: 3,
        }));
        assert!(!step.matches(DateTimeParts {
            minute: 30,
            hour: 10,
            day: 3,
            month: 4,
            weekday: 0,
        }));

        // Sunday as 7
        let sun = CronExpr::parse("0 12 * * 7").unwrap();
        assert!(sun.matches(DateTimeParts {
            minute: 0,
            hour: 12,
            day: 1,
            month: 1,
            weekday: 0,
        }));

        assert!(CronExpr::parse("invalid").is_err());
        assert!(CronExpr::parse("60 9 * * 1").is_err());
        assert!(CronExpr::parse("0/0 9 * * 1").is_err());
    }

    #[test]
    fn decides_low_disk_and_respects_cooldown() {
        let cfg = NotificationConfig {
            enabled: true,
            low_disk_threshold_gb: 20,
            schedule: NotificationSchedule::Off,
            custom_cron: "0 9 * * 1".into(),
            min_reclaimable_gb: 1,
        };
        let ds = Some(DiskSpace {
            available_bytes: 14_000_000_000,
            total_bytes: 500_000_000_000,
        });

        let payload = decide_notification(
            &cfg,
            &NotifyState::default(),
            ds,
            5_350_000_000,
            4,
            100_000,
            false,
        )
        .expect("should alert on low disk");
        assert_eq!(payload.kind, TriggerKind::LowDisk);
        assert!(payload.body.contains("14.00 GB"));
        assert!(payload.body.contains("5.35 GB"));

        // Within 24h cooldown -> suppressed
        let recent = NotifyState {
            last_low_disk_notified_secs: Some(100_000),
            ..Default::default()
        };
        assert!(
            decide_notification(&cfg, &recent, ds, 5_350_000_000, 4, 100_000 + 3600, false)
                .is_none()
        );

        // After 24h cooldown -> fires again
        assert!(
            decide_notification(&cfg, &recent, ds, 5_350_000_000, 4, 100_000 + 86_400, false)
                .is_some()
        );
    }

    #[test]
    fn decides_weekly_and_respects_min_reclaimable() {
        let cfg = NotificationConfig {
            enabled: true,
            low_disk_threshold_gb: 20,
            schedule: NotificationSchedule::Weekly,
            custom_cron: "0 9 * * 1".into(),
            min_reclaimable_gb: 1,
        };
        let ds = Some(DiskSpace {
            available_bytes: 120_000_000_000,
            total_bytes: 500_000_000_000,
        });

        // Below 1 GB reclaimable -> skipped
        assert!(
            decide_notification(
                &cfg,
                &NotifyState::default(),
                ds,
                400_000_000,
                1,
                1_000_000,
                false
            )
            .is_none()
        );

        // Above 1 GB reclaimable -> fires
        let payload = decide_notification(
            &cfg,
            &NotifyState::default(),
            ds,
            2_500_000_000,
            3,
            1_000_000,
            false,
        )
        .expect("should fire weekly reminder");
        assert_eq!(payload.kind, TriggerKind::Scheduled);
        assert!(payload.body.contains("2.50 GB"));
    }
}
