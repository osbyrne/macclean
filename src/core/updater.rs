use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::cleaner::find_executable;

pub const GITHUB_REPO_URL: &str = "https://github.com/osbyrne/macclean";
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/osbyrne/macclean/releases/latest";
pub const RELEASES_LATEST_URL: &str = "https://github.com/osbyrne/macclean/releases/latest";
pub const NIX_UPDATE_COMMAND: &str = "nix flake update macclean";
pub const NIX_RUN_COMMAND: &str = "nix run github:osbyrne/macclean";
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 6 * 3_600;

/// How MacClean was installed, used to decide whether in-app self-updates are safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallChannel {
    /// Writable macOS `.app` bundle (for example `/Applications/MacClean.app`).
    MacOsApp,
    /// Windows installation upgraded via the signed/verified `.msi` installer.
    WindowsMsi,
    /// Immutable Nix store package; updated declaratively via Nix.
    Nix,
    /// Sandboxed Flatpak bundle; updated via Flatpak.
    Flatpak,
    /// Local Cargo build inside `target/debug` or `target/release`.
    Dev,
    /// Standalone binary, read-only volume, or another package manager.
    External,
}

impl InstallChannel {
    pub fn supports_in_app_install(self) -> bool {
        matches!(self, Self::MacOsApp | Self::WindowsMsi)
    }

    pub fn is_nix(self) -> bool {
        self == Self::Nix
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MacOsApp => "macOS App",
            Self::WindowsMsi => "Windows Installer",
            Self::Nix => "Nix",
            Self::Flatpak => "Flatpak",
            Self::Dev => "Development Build",
            Self::External => "Standalone",
        }
    }

    /// Returns whether this channel is expected to have outbound network access.
    pub fn has_network_access(self) -> bool {
        if self != Self::Flatpak {
            return true;
        }
        flatpak_has_network_permission()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size: Option<u64>,
    pub sha256_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub body: String,
    pub published_at: Option<String>,
    pub asset: Option<ReleaseAssetInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { latest_version: String },
    UpdateAvailable(ReleaseInfo),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateProgress {
    Downloading {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying,
    Installing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    /// Detached updater helper was launched and the current app should exit so it can swap/upgrade.
    Restarting,
    /// Verified installer was opened externally because the current bundle path is read-only.
    OpenedInstaller(PathBuf),
}

/// Detects the active install channel using the compile-time tag first, then runtime heuristics.
pub fn detect_install_channel() -> InstallChannel {
    let exe = env::current_exe()
        .ok()
        .map(|p| fs::canonicalize(&p).unwrap_or(p));
    let is_flatpak = cfg!(target_os = "linux")
        && (Path::new("/.flatpak-info").exists() || env::var_os("FLATPAK_ID").is_some());
    detect_install_channel_from(
        option_env!("MACCLEAN_INSTALL_CHANNEL"),
        exe.as_deref(),
        is_flatpak,
        env::consts::OS,
    )
}

pub fn detect_install_channel_from(
    compile_tag: Option<&str>,
    exe_path: Option<&Path>,
    is_flatpak: bool,
    target_os: &str,
) -> InstallChannel {
    if let Some(tag) = compile_tag {
        match tag.trim().to_ascii_lowercase().as_str() {
            "nix" => return InstallChannel::Nix,
            "flatpak" => return InstallChannel::Flatpak,
            "macos-app" | "macos" => return InstallChannel::MacOsApp,
            "windows-msi" | "windows" => return InstallChannel::WindowsMsi,
            "dev" => return InstallChannel::Dev,
            "external" => return InstallChannel::External,
            _ => {}
        }
    }

    if let Some(exe) = exe_path {
        let normalized = exe.to_string_lossy().replace('\\', "/");
        if normalized.starts_with("/nix/store/") || normalized.contains("/nix/store/") {
            return InstallChannel::Nix;
        }
    }

    if is_flatpak {
        return InstallChannel::Flatpak;
    }

    if let Some(exe) = exe_path {
        let normalized = exe.to_string_lossy().replace('\\', "/");
        if normalized.contains("/target/debug/") || normalized.contains("/target/release/") {
            return InstallChannel::Dev;
        }

        if target_os == "macos" {
            if let Some(bundle) = macos_app_bundle_from_exe(exe) {
                let bundle_str = bundle.to_string_lossy();
                if bundle_str.starts_with("/Volumes/") {
                    return InstallChannel::External;
                }
                return InstallChannel::MacOsApp;
            }
            return InstallChannel::External;
        }

        if target_os == "windows" {
            if normalized.to_ascii_lowercase().ends_with(".exe") {
                return InstallChannel::WindowsMsi;
            }
            return InstallChannel::External;
        }
    }

    InstallChannel::External
}

/// Extracts `.../MacClean.app` from `.../MacClean.app/Contents/MacOS/MacClean`.
pub fn macos_app_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name().and_then(|s| s.to_str()) != Some("MacOS") {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name().and_then(|s| s.to_str()) != Some("Contents") {
        return None;
    }
    let bundle_dir = contents_dir.parent()?;
    let ext = bundle_dir.extension().and_then(|s| s.to_str())?;
    if ext.eq_ignore_ascii_case("app") {
        Some(bundle_dir.to_path_buf())
    } else {
        None
    }
}

fn flatpak_has_network_permission() -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(contents) = fs::read_to_string("/.flatpak-info") else {
            return false;
        };
        contents.lines().any(|line| {
            let trimmed = line.trim();
            trimmed
                .strip_prefix("shared=")
                .is_some_and(|vals| vals.split(';').any(|v| v.trim() == "network"))
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

pub fn should_auto_check(
    auto_check: bool,
    last_checked_secs: Option<u64>,
    now_secs: u64,
    channel: InstallChannel,
) -> bool {
    if !auto_check || !channel.has_network_access() {
        return false;
    }
    match last_checked_secs {
        None => true,
        Some(prev) => now_secs.saturating_sub(prev) >= AUTO_CHECK_INTERVAL_SECS,
    }
}

/// Parsed semantic version supporting optional leading `v`, pre-release identifiers, and build metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let without_v = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let without_build = without_v.split('+').next()?;
        let (core, pre) = match without_build.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            Some(_) => return None,
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next()?.parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ai), Some(bi)) => {
                let ord = match (ai.parse::<u64>(), bi.parse::<u64>()) {
                    (Ok(an), Ok(bn)) => an.cmp(&bn),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => ai.cmp(bi),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GitHubAssetPayload>,
}

#[derive(Debug, Deserialize)]
struct GitHubAssetPayload {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

pub fn parse_release_response(
    json: &str,
    channel: InstallChannel,
    current_ver: &str,
) -> Result<UpdateCheckResult, String> {
    parse_release_response_for_arch(json, channel, current_ver, env::consts::ARCH)
}

pub fn parse_release_response_for_arch(
    json: &str,
    channel: InstallChannel,
    current_ver: &str,
    arch: &str,
) -> Result<UpdateCheckResult, String> {
    let payload: GitHubReleasePayload =
        serde_json::from_str(json).map_err(|e| format!("Invalid release metadata: {e}"))?;

    if payload.draft {
        return Ok(UpdateCheckResult::UpToDate {
            latest_version: current_ver.to_string(),
        });
    }

    let tag = payload.tag_name.trim().to_string();
    let parsed = SemVer::parse(&tag).ok_or_else(|| format!("Unsupported release tag: {tag}"))?;
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_string();

    if !is_newer_version(current_ver, &version) {
        return Ok(UpdateCheckResult::UpToDate {
            latest_version: version,
        });
    }

    let html_url = if payload
        .html_url
        .starts_with(&format!("{GITHUB_REPO_URL}/releases/"))
    {
        payload.html_url
    } else {
        RELEASES_LATEST_URL.to_string()
    };

    let expected_prefix = format!("{GITHUB_REPO_URL}/releases/download/{tag}/");
    let asset = match_channel_asset(&payload.assets, &expected_prefix, &version, channel, arch);
    let body = format_release_notes(payload.body.as_deref().unwrap_or(""));

    let _ = parsed;
    Ok(UpdateCheckResult::UpdateAvailable(ReleaseInfo {
        version,
        tag,
        html_url,
        body,
        published_at: payload.published_at,
        asset,
    }))
}

fn match_channel_asset(
    assets: &[GitHubAssetPayload],
    expected_prefix: &str,
    version: &str,
    channel: InstallChannel,
    arch: &str,
) -> Option<ReleaseAssetInfo> {
    let (ext, preferred): (&str, Vec<String>) = match channel {
        InstallChannel::MacOsApp => {
            if arch == "x86_64" {
                (
                    ".dmg",
                    vec![
                        format!("MacClean-{version}-x86_64.dmg"),
                        format!("MacClean-{version}-intel.dmg"),
                    ],
                )
            } else {
                (
                    ".dmg",
                    vec![
                        format!("MacClean-{version}-aarch64.dmg"),
                        format!("MacClean-{version}-arm64.dmg"),
                        format!("MacClean-{version}.dmg"),
                    ],
                )
            }
        }
        InstallChannel::WindowsMsi => (
            ".msi",
            vec![
                format!("MacClean-{version}-x86_64.msi"),
                format!("MacClean-{version}.msi"),
            ],
        ),
        InstallChannel::Flatpak => (
            ".flatpak",
            vec![
                format!("MacClean-{version}-x86_64.flatpak"),
                format!("MacClean-{version}.flatpak"),
            ],
        ),
        InstallChannel::Nix | InstallChannel::Dev | InstallChannel::External => return None,
    };

    let candidates: Vec<&GitHubAssetPayload> = assets
        .iter()
        .filter(|a| a.name.ends_with(ext) && is_safe_asset_name(&a.name))
        .collect();

    let matched = preferred
        .iter()
        .find_map(|name| candidates.iter().copied().find(|a| a.name == *name))
        .or_else(|| {
            if candidates.len() == 1 {
                Some(candidates[0])
            } else {
                None
            }
        })?;

    if !is_valid_download_url(
        &matched.browser_download_url,
        expected_prefix,
        &matched.name,
    ) {
        return None;
    }

    let checksum_name = format!("{}.sha256", matched.name);
    let sha256_url = assets
        .iter()
        .find(|a| a.name == checksum_name)
        .filter(|a| is_valid_download_url(&a.browser_download_url, expected_prefix, &checksum_name))
        .map(|a| a.browser_download_url.clone());

    Some(ReleaseAssetInfo {
        name: matched.name.clone(),
        download_url: matched.browser_download_url.clone(),
        size: matched.size,
        sha256_url,
    })
}

fn is_safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

fn is_valid_download_url(url: &str, expected_prefix: &str, expected_name: &str) -> bool {
    url.strip_prefix(expected_prefix)
        .is_some_and(|rest| rest == expected_name)
}

/// Cleans GitHub release notes into concise plain lines for the update dialog.
pub fn format_release_notes(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut skipping_install_block = false;
    let mut in_code_fence = false;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("## ") {
            let h = heading.trim();
            if h.eq_ignore_ascii_case("install") {
                skipping_install_block = true;
                continue;
            }
            skipping_install_block = false;
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                lines.push(String::new());
            }
            lines.push(h.to_string());
            continue;
        }
        if skipping_install_block || in_code_fence {
            continue;
        }
        if trimmed.is_empty() {
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                lines.push(String::new());
            }
            continue;
        }
        let cleaned = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("# "))
            .unwrap_or(trimmed);
        let cleaned = if let Some(bullet) = cleaned
            .strip_prefix("* ")
            .or_else(|| cleaned.strip_prefix("- "))
        {
            format!("• {bullet}")
        } else {
            cleaned.to_string()
        };
        lines.push(cleaned);
    }

    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    let joined = lines.join("\n");
    if joined.is_empty() {
        "See the GitHub release page for the full changelog.".to_string()
    } else if joined.chars().count() > 1400 {
        let truncated: String = joined.chars().take(1380).collect();
        format!("{truncated}...")
    } else {
        joined
    }
}

/// Fetches the latest GitHub Release metadata and compares it with `current_ver`.
pub fn check_for_updates(
    channel: InstallChannel,
    current_ver: &str,
) -> Result<UpdateCheckResult, String> {
    if !channel.has_network_access() {
        return Err("Flatpak sandbox does not allow network access".into());
    }

    let body = fetch_url_text(LATEST_RELEASE_API_URL, true)?;
    parse_release_response(&body, channel, current_ver)
}

/// Downloads the release asset, verifies its SHA-256 digest, and launches the platform installer.
pub fn download_and_install_update<F>(
    release: &ReleaseInfo,
    channel: InstallChannel,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<InstallOutcome, String>
where
    F: Fn(UpdateProgress),
{
    if !channel.supports_in_app_install() {
        return Err(format!(
            "In-app updates are disabled for {} installations",
            channel.display_name()
        ));
    }

    let asset = release
        .asset
        .as_ref()
        .ok_or_else(|| "No installer asset found for this platform in the release".to_string())?;
    let sha256_url = asset
        .sha256_url
        .as_ref()
        .ok_or_else(|| "Release is missing a SHA-256 checksum file; update manually".to_string())?;

    let staging_dir = create_staging_dir(&release.version)?;
    let installer_path = staging_dir.join(&asset.name);

    on_progress(UpdateProgress::Downloading {
        downloaded_bytes: 0,
        total_bytes: asset.size,
    });

    if let Err(err) = download_file_with_progress(
        &asset.download_url,
        &installer_path,
        asset.size,
        cancel,
        |downloaded, total| {
            on_progress(UpdateProgress::Downloading {
                downloaded_bytes: downloaded,
                total_bytes: total,
            });
        },
    ) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err("Update cancelled".into());
    }

    on_progress(UpdateProgress::Verifying);

    let expected_checksum_text = match fetch_url_text(sha256_url, false) {
        Ok(text) => text,
        Err(err) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("Failed to download checksum: {err}"));
        }
    };
    let expected_hash = match parse_sha256_checksum(&expected_checksum_text) {
        Some(hash) => hash,
        None => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err("Invalid SHA-256 checksum file format".into());
        }
    };

    let actual_hash = match sha256_file(&installer_path) {
        Ok(hash) => hash,
        Err(err) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("Failed to hash downloaded installer: {err}"));
        }
    };

    if actual_hash != expected_hash {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!(
            "SHA-256 checksum mismatch (expected {}, got {})",
            &expected_hash[..12],
            &actual_hash[..12]
        ));
    }

    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err("Update cancelled".into());
    }

    on_progress(UpdateProgress::Installing);

    match channel {
        InstallChannel::MacOsApp => install_macos_dmg(&installer_path, &staging_dir),
        InstallChannel::WindowsMsi => install_windows_msi(&installer_path, &staging_dir),
        _ => {
            let _ = fs::remove_dir_all(&staging_dir);
            Err("Unsupported install channel".into())
        }
    }
}

fn create_staging_dir(version: &str) -> Result<PathBuf, String> {
    let safe_ver: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dir = env::temp_dir().join(format!(
        "macclean-update-{safe_ver}-{}-{}",
        std::process::id(),
        current_unix_secs()
    ));
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create staging directory: {e}"))?;
    Ok(dir)
}

fn curl_executable() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        if let Some(found) = find_executable("curl.exe", &[r"C:\Windows\System32\curl.exe"]) {
            return Ok(found);
        }
        Err("curl.exe was not found on this system".into())
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(found) = find_executable(
            "curl",
            &[
                "/usr/bin/curl",
                "/opt/homebrew/bin/curl",
                "/usr/local/bin/curl",
            ],
        ) {
            return Ok(found);
        }
        Err("curl was not found on this system".into())
    }
}

fn configure_background_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

fn fetch_url_text(url: &str, github_api: bool) -> Result<String, String> {
    let curl = curl_executable()?;
    let mut cmd = Command::new(curl);
    configure_background_command(&mut cmd);
    cmd.args([
        "--fail",
        "--location",
        "--silent",
        "--show-error",
        "--connect-timeout",
        "10",
        "--max-time",
        "20",
        "--header",
        &format!("User-Agent: MacClean/{}", current_version()),
    ]);
    if github_api {
        cmd.args([
            "--header",
            "Accept: application/vnd.github+json",
            "--header",
            "X-GitHub-Api-Version: 2022-11-28",
        ]);
    }
    cmd.arg(url);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to run curl: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            return Err(format!(
                "Request failed with status {}",
                output.status.code().unwrap_or(-1)
            ));
        }
        return Err(stderr);
    }
    String::from_utf8(output.stdout).map_err(|e| format!("Response was not valid UTF-8: {e}"))
}

fn download_file_with_progress<F>(
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(u64, Option<u64>),
{
    let curl = curl_executable()?;
    let mut cmd = Command::new(curl);
    configure_background_command(&mut cmd);
    cmd.args([
        "--fail",
        "--location",
        "--silent",
        "--show-error",
        "--connect-timeout",
        "15",
        "--max-time",
        "600",
        "--header",
        &format!("User-Agent: MacClean/{}", current_version()),
        "--output",
    ])
    .arg(dest)
    .arg(url)
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start download: {e}"))?;

    let mut last_reported = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Update cancelled".into());
        }

        if let Ok(meta) = fs::metadata(dest) {
            let len = meta.len();
            if len != last_reported {
                last_reported = len;
                on_progress(len, expected_size);
            }
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                if let Ok(meta) = fs::metadata(dest) {
                    on_progress(meta.len(), expected_size.or(Some(meta.len())));
                }
                if status.success() {
                    return Ok(());
                }
                let mut err_buf = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err_buf);
                }
                let trimmed = err_buf.trim();
                return Err(if trimmed.is_empty() {
                    format!(
                        "Download failed with exit code {}",
                        status.code().unwrap_or(-1)
                    )
                } else {
                    trimmed.to_string()
                });
            }
            Ok(None) => thread::sleep(Duration::from_millis(120)),
            Err(err) => {
                let _ = child.kill();
                return Err(format!("Download monitor failed: {err}"));
            }
        }
    }
}

#[cfg(target_os = "macos")]
struct DmgMountGuard {
    mount_dir: PathBuf,
}

#[cfg(target_os = "macos")]
impl Drop for DmgMountGuard {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.mount_dir)
            .status();
    }
}

#[cfg(target_os = "macos")]
fn install_macos_dmg(dmg_path: &Path, staging_dir: &Path) -> Result<InstallOutcome, String> {
    let exe = env::current_exe().map_err(|e| format!("Cannot resolve current executable: {e}"))?;
    let canonical_exe = fs::canonicalize(&exe).unwrap_or(exe);
    let target_app = macos_app_bundle_from_exe(&canonical_exe)
        .ok_or_else(|| "Current process is not running from a macOS .app bundle".to_string())?;
    let target_parent = target_app
        .parent()
        .ok_or_else(|| "Cannot determine parent folder of MacClean.app".to_string())?;

    // If the install location is not writable (for example a root-owned /Applications for a
    // non-admin user), open the verified DMG in Finder instead of failing mid-swap.
    if !is_dir_writable(target_parent) || !is_dir_writable(&target_app) {
        Command::new("/usr/bin/open")
            .arg(dmg_path)
            .spawn()
            .map_err(|e| format!("Failed to open verified DMG: {e}"))?;
        return Ok(InstallOutcome::OpenedInstaller(dmg_path.to_path_buf()));
    }

    let mount_dir = staging_dir.join("mnt");
    fs::create_dir_all(&mount_dir).map_err(|e| format!("Failed to create DMG mount point: {e}"))?;

    let attach = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount_dir)
        .arg(dmg_path)
        .output()
        .map_err(|e| format!("Failed to run hdiutil: {e}"))?;
    if !attach.status.success() {
        let stderr = String::from_utf8_lossy(&attach.stderr).trim().to_string();
        return Err(format!("Failed to mount DMG: {stderr}"));
    }

    let _mount_guard = DmgMountGuard {
        mount_dir: mount_dir.clone(),
    };

    let source_app = mount_dir.join("MacClean.app");
    let source_bin = source_app.join("Contents/MacOS/MacClean");
    if !source_bin.is_file() {
        return Err("Mounted DMG does not contain a valid MacClean.app bundle".into());
    }

    let staged_app = staging_dir.join("MacClean.app");
    let ditto = Command::new("/usr/bin/ditto")
        .arg(&source_app)
        .arg(&staged_app)
        .output()
        .map_err(|e| format!("Failed to copy app bundle from DMG: {e}"))?;
    if !ditto.status.success() {
        let stderr = String::from_utf8_lossy(&ditto.stderr).trim().to_string();
        return Err(format!("Failed to extract MacClean.app: {stderr}"));
    }

    // Explicitly unmount before spawning the detached swap helper.
    drop(_mount_guard);

    let script_path = staging_dir.join("apply-update.sh");
    fs::write(&script_path, macos_swap_script())
        .map_err(|e| format!("Failed to write macOS update helper: {e}"))?;

    let pid = std::process::id().to_string();
    Command::new("/bin/sh")
        .arg(&script_path)
        .arg(&pid)
        .arg(&staged_app)
        .arg(&target_app)
        .arg(staging_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch update helper: {e}"))?;

    Ok(InstallOutcome::Restarting)
}

#[cfg(not(target_os = "macos"))]
fn install_macos_dmg(_dmg_path: &Path, _staging_dir: &Path) -> Result<InstallOutcome, String> {
    Err("macOS DMG install is only supported on macOS".into())
}

#[cfg(any(target_os = "macos", test))]
fn macos_swap_script() -> &'static str {
    r#"#!/bin/sh
set -u
PID="$1"
STAGED_APP="$2"
TARGET_APP="$3"
STAGING_DIR="$4"
BACKUP_APP="$STAGING_DIR/MacClean.previous.app"

i=0
while kill -0 "$PID" 2>/dev/null; do
  i=$((i + 1))
  if [ "$i" -ge 150 ]; then
    break
  fi
  sleep 0.1
done

rm -rf "$BACKUP_APP"
if [ -e "$TARGET_APP" ]; then
  if ! mv "$TARGET_APP" "$BACKUP_APP"; then
    rm -rf "$STAGING_DIR"
    exit 1
  fi
fi

if ! mv "$STAGED_APP" "$TARGET_APP" 2>/dev/null; then
  if ! /usr/bin/ditto "$STAGED_APP" "$TARGET_APP"; then
    rm -rf "$TARGET_APP"
    if [ -e "$BACKUP_APP" ]; then
      mv "$BACKUP_APP" "$TARGET_APP" || true
    fi
    rm -rf "$STAGING_DIR"
    exit 1
  fi
fi

/usr/bin/xattr -dr com.apple.quarantine "$TARGET_APP" 2>/dev/null || true
/usr/bin/open -n "$TARGET_APP" >/dev/null 2>&1 || true
rm -rf "$STAGING_DIR"
"#
}

#[cfg(target_os = "macos")]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".macclean-update-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "windows")]
fn install_windows_msi(msi_path: &Path, staging_dir: &Path) -> Result<InstallOutcome, String> {
    use std::os::windows::process::CommandExt;

    let exe = env::current_exe().map_err(|e| format!("Cannot resolve current executable: {e}"))?;
    let script_path = staging_dir.join("apply-update.cmd");
    let script = windows_msi_script(std::process::id(), msi_path, &exe, staging_dir);
    fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write Windows update helper: {e}"))?;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    Command::new("cmd.exe")
        .args(["/C"])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch Windows installer: {e}"))?;

    Ok(InstallOutcome::Restarting)
}

#[cfg(not(target_os = "windows"))]
fn install_windows_msi(_msi_path: &Path, _staging_dir: &Path) -> Result<InstallOutcome, String> {
    Err("Windows MSI install is only supported on Windows".into())
}

#[cfg(any(target_os = "windows", test))]
fn windows_msi_script(pid: u32, msi_path: &Path, exe_path: &Path, staging_dir: &Path) -> String {
    let escape = |p: &Path| p.to_string_lossy().replace('%', "%%");
    let msi = escape(msi_path);
    let exe = escape(exe_path);
    let staging = escape(staging_dir);
    format!(
        "@echo off\r\n\
setlocal\r\n\
set /a tries=0\r\n\
:wait_exit\r\n\
tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n\
if not errorlevel 1 (\r\n\
  set /a tries+=1\r\n\
  if %tries% LSS 30 (\r\n\
    timeout /t 1 /nobreak >NUL\r\n\
    goto wait_exit\r\n\
  )\r\n\
)\r\n\
msiexec /i \"{msi}\" /qb\r\n\
if not errorlevel 1 (\r\n\
  if exist \"{exe}\" start \"\" \"{exe}\"\r\n\
)\r\n\
rd /s /q \"{staging}\" 2>NUL\r\n"
    )
}

/// Parses standard `<64-hex>  filename` or bare `<64-hex>` checksum files.
pub fn parse_sha256_checksum(contents: &str) -> Option<String> {
    let first_line = contents.lines().find(|l| !l.trim().is_empty())?;
    let token = first_line.split_whitespace().next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

/// Computes the lowercase hexadecimal SHA-256 digest of a file in streaming chunks.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

/// Computes the lowercase hexadecimal SHA-256 digest of an in-memory byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
}

/// Pure-Rust FIPS 180-4 SHA-256 streaming hasher (zero external dependencies).
struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const INIT: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    fn new() -> Self {
        Self {
            state: Self::INIT,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut input: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((input.len() as u64) * 8);

        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(input.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&input[..take]);
            self.buffer_len += take;
            input = &input[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while input.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[..64]);
            self.compress(&block);
            input = &input[64..];
        }

        if !input.is_empty() {
            self.buffer[..input.len()].copy_from_slice(input);
            self.buffer_len = input.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (&k, &word) in Self::K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn finalize_hex(mut self) -> String {
        let total_bits = self.total_bits;
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        if self.buffer_len > 56 {
            self.buffer[self.buffer_len..64].fill(0);
            let block = self.buffer;
            self.compress(&block);
            self.buffer_len = 0;
        }
        self.buffer[self.buffer_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert!(is_newer_version("0.4.0", "0.5.0"));
        assert!(is_newer_version("0.4.0", "v0.4.1"));
        assert!(is_newer_version("0.4.0", "1.0.0"));
        assert!(is_newer_version("0.5.0-rc.1", "0.5.0"));
        assert!(is_newer_version("0.5.0-rc.1", "0.5.0-rc.2"));
        assert!(is_newer_version("0.5.0-rc.2", "0.5.0-rc.10"));

        assert!(!is_newer_version("0.4.0", "0.4.0"));
        assert!(!is_newer_version("0.4.0", "v0.4.0"));
        assert!(!is_newer_version("0.5.0", "0.4.9"));
        assert!(!is_newer_version("0.5.0", "0.5.0-rc.1"));
        assert!(!is_newer_version("0.4.0", "not-a-version"));
    }

    #[test]
    fn detects_install_channels_for_nix_and_all_platforms() {
        // Compile-time Nix tag takes precedence even if exe path looks like something else.
        assert_eq!(
            detect_install_channel_from(
                Some("nix"),
                Some(Path::new(
                    "/Applications/MacClean.app/Contents/MacOS/MacClean"
                )),
                false,
                "macos",
            ),
            InstallChannel::Nix
        );

        // Runtime /nix/store fallback works even without compile-time tag.
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(
                    "/nix/store/abcdef12345-macclean-0.4.0/bin/MacClean"
                )),
                false,
                "linux",
            ),
            InstallChannel::Nix
        );
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(
                    "/nix/store/abcdef12345-macclean-0.4.0/bin/MacClean"
                )),
                false,
                "macos",
            ),
            InstallChannel::Nix
        );

        // Flatpak detection.
        assert_eq!(
            detect_install_channel_from(None, Some(Path::new("/app/bin/MacClean")), true, "linux"),
            InstallChannel::Flatpak
        );

        // macOS .app bundle vs mounted DMG vs cargo dev build.
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(
                    "/Applications/MacClean.app/Contents/MacOS/MacClean"
                )),
                false,
                "macos",
            ),
            InstallChannel::MacOsApp
        );
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(
                    "/Volumes/MacClean/MacClean.app/Contents/MacOS/MacClean"
                )),
                false,
                "macos",
            ),
            InstallChannel::External
        );
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new("/Users/dev/macclean/target/release/MacClean")),
                false,
                "macos",
            ),
            InstallChannel::Dev
        );

        // Windows installed exe vs dev build.
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(r"C:\Program Files\MacClean\MacClean.exe")),
                false,
                "windows",
            ),
            InstallChannel::WindowsMsi
        );
        assert_eq!(
            detect_install_channel_from(
                None,
                Some(Path::new(r"C:\src\macclean\target\debug\MacClean.exe")),
                false,
                "windows",
            ),
            InstallChannel::Dev
        );

        assert!(InstallChannel::MacOsApp.supports_in_app_install());
        assert!(InstallChannel::WindowsMsi.supports_in_app_install());
        assert!(!InstallChannel::Nix.supports_in_app_install());
        assert!(!InstallChannel::Flatpak.supports_in_app_install());
        assert!(!InstallChannel::Dev.supports_in_app_install());
    }

    #[test]
    fn parses_github_release_and_matches_platform_assets() {
        let sample = r###"{
            "tag_name": "v0.5.0",
            "html_url": "https://github.com/osbyrne/macclean/releases/tag/v0.5.0",
            "body": "## Install\n\n- macOS stuff\n\n## What's Changed\n* Added updater\n* Fixed scan bug",
            "published_at": "2026-12-21T20:00:00Z",
            "draft": false,
            "assets": [
                {
                    "name": "MacClean-0.5.0.dmg",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0.dmg",
                    "size": 12345678
                },
                {
                    "name": "MacClean-0.5.0.dmg.sha256",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0.dmg.sha256",
                    "size": 90
                },
                {
                    "name": "MacClean-0.5.0-x86_64.dmg",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0-x86_64.dmg",
                    "size": 12456789
                },
                {
                    "name": "MacClean-0.5.0-x86_64.dmg.sha256",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0-x86_64.dmg.sha256",
                    "size": 97
                },
                {
                    "name": "MacClean-0.5.0-x86_64.msi",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0-x86_64.msi",
                    "size": 9876543
                },
                {
                    "name": "MacClean-0.5.0-x86_64.msi.sha256",
                    "browser_download_url": "https://github.com/osbyrne/macclean/releases/download/v0.5.0/MacClean-0.5.0-x86_64.msi.sha256",
                    "size": 96
                }
            ]
        }"###;

        let mac =
            parse_release_response_for_arch(sample, InstallChannel::MacOsApp, "0.4.0", "aarch64")
                .unwrap();
        let UpdateCheckResult::UpdateAvailable(info) = mac else {
            panic!("expected update available");
        };
        assert_eq!(info.version, "0.5.0");
        assert_eq!(info.tag, "v0.5.0");
        assert!(info.body.contains("What's Changed"));
        assert!(info.body.contains("• Added updater"));
        assert!(!info.body.contains("macOS stuff"));
        let asset = info.asset.expect("macOS arm64 DMG asset");
        assert_eq!(asset.name, "MacClean-0.5.0.dmg");
        assert_eq!(asset.size, Some(12_345_678));
        assert!(asset.sha256_url.is_some());

        let mac_x64 =
            parse_release_response_for_arch(sample, InstallChannel::MacOsApp, "0.4.0", "x86_64")
                .unwrap();
        let UpdateCheckResult::UpdateAvailable(x64_info) = mac_x64 else {
            panic!("expected x86_64 update available");
        };
        let x64_asset = x64_info.asset.expect("macOS x86_64 DMG asset");
        assert_eq!(x64_asset.name, "MacClean-0.5.0-x86_64.dmg");
        assert!(
            x64_asset
                .sha256_url
                .as_deref()
                .is_some_and(|u| u.ends_with("MacClean-0.5.0-x86_64.dmg.sha256"))
        );

        let win = parse_release_response(sample, InstallChannel::WindowsMsi, "0.4.0").unwrap();
        let UpdateCheckResult::UpdateAvailable(win_info) = win else {
            panic!("expected update available");
        };
        assert_eq!(win_info.asset.unwrap().name, "MacClean-0.5.0-x86_64.msi");

        let nix = parse_release_response(sample, InstallChannel::Nix, "0.4.0").unwrap();
        let UpdateCheckResult::UpdateAvailable(nix_info) = nix else {
            panic!("expected update available on Nix");
        };
        assert!(nix_info.asset.is_none());

        let same = parse_release_response(sample, InstallChannel::MacOsApp, "0.5.0").unwrap();
        assert_eq!(
            same,
            UpdateCheckResult::UpToDate {
                latest_version: "0.5.0".into()
            }
        );
    }

    #[test]
    fn rejects_untrusted_asset_urls() {
        let evil = r#"{
            "tag_name": "v0.5.0",
            "html_url": "https://evil.example/release",
            "draft": false,
            "assets": [
                {
                    "name": "MacClean-0.5.0.dmg",
                    "browser_download_url": "https://evil.example/MacClean-0.5.0.dmg"
                }
            ]
        }"#;
        let res = parse_release_response(evil, InstallChannel::MacOsApp, "0.4.0").unwrap();
        let UpdateCheckResult::UpdateAvailable(info) = res else {
            panic!("expected update available");
        };
        assert_eq!(info.html_url, RELEASES_LATEST_URL);
        assert!(info.asset.is_none());
    }

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.bin");
        fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parses_sha256_checksum_files() {
        let valid = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  MacClean-0.5.0.dmg\n";
        assert_eq!(
            parse_sha256_checksum(valid).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(parse_sha256_checksum("not-a-hash  file.dmg").is_none());
        assert!(parse_sha256_checksum("").is_none());
    }

    #[test]
    fn auto_check_throttle_respects_interval_and_toggle() {
        assert!(!should_auto_check(
            false,
            None,
            100_000,
            InstallChannel::MacOsApp
        ));
        assert!(should_auto_check(
            true,
            None,
            100_000,
            InstallChannel::MacOsApp
        ));
        assert!(!should_auto_check(
            true,
            Some(100_000),
            100_000 + AUTO_CHECK_INTERVAL_SECS - 1,
            InstallChannel::Nix
        ));
        assert!(should_auto_check(
            true,
            Some(100_000),
            100_000 + AUTO_CHECK_INTERVAL_SECS,
            InstallChannel::Nix
        ));
    }

    #[test]
    fn swap_scripts_are_well_formed() {
        assert!(macos_swap_script().contains("com.apple.quarantine"));
        assert!(macos_swap_script().contains("/usr/bin/open -n"));
        let win = windows_msi_script(
            4242,
            Path::new(r"C:\Temp\MacClean-0.5.0-x86_64.msi"),
            Path::new(r"C:\Program Files\MacClean\MacClean.exe"),
            Path::new(r"C:\Temp\staging"),
        );
        assert!(win.contains("PID eq 4242"));
        assert!(win.contains("msiexec /i"));
    }
}
