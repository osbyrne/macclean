use std::path::PathBuf;
use std::time::SystemTime;

use serde::Serialize;

use super::cleaner::{SystemCleaner, disk_space_for_path};
use super::config::{ConfigStore, abbreviate_home, home_dir};
use super::history::HistoryStore;
use super::models::{CleanMode, DiskSpace, RepoGroup, SystemCleanupItem, format_bytes};
use super::scanner::RepoScanner;
use super::scheduler::{CheckOutcome, NotifyStateStore, run_background_check};

#[derive(Debug, PartialEq, Eq)]
pub enum CliCommand {
    Help,
    Version,
    Scan {
        include_all: bool,
        json: bool,
        roots: Vec<PathBuf>,
    },
    Clean {
        include_all: bool,
        include_system: bool,
        permanent: bool,
        dry_run: bool,
        yes: bool,
        roots: Vec<PathBuf>,
    },
    Check {
        force: bool,
        dry_run: bool,
    },
}

/// Parses CLI subcommands if the first argument is a MacClean CLI command.
/// Returns `Ok(None)` when the binary should launch the GUI (including Rune flags like `--snap`).
pub fn parse_cli_args<I, S>(args: I) -> Result<Option<CliCommand>, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let items: Vec<String> = args.into_iter().map(Into::into).collect();
    let Some(cmd) = items.get(1).map(String::as_str) else {
        return Ok(None);
    };

    match cmd {
        "help" | "-h" | "--help" => Ok(Some(CliCommand::Help)),
        "-V" | "--version" => Ok(Some(CliCommand::Version)),
        "scan" => {
            let mut include_all = false;
            let mut json = false;
            let mut roots = Vec::new();
            let mut i = 2;
            while i < items.len() {
                match items[i].as_str() {
                    "--all" | "-a" => include_all = true,
                    "--json" => json = true,
                    "--root" | "-r" => {
                        i += 1;
                        let Some(dir) = items.get(i) else {
                            return Err("Missing directory path after --root".into());
                        };
                        roots.push(PathBuf::from(dir));
                    }
                    "-h" | "--help" => return Ok(Some(CliCommand::Help)),
                    other => return Err(format!("Unknown flag for scan: {other}")),
                }
                i += 1;
            }
            Ok(Some(CliCommand::Scan {
                include_all,
                json,
                roots,
            }))
        }
        "clean" => {
            let mut include_all = false;
            let mut include_system = false;
            let mut permanent = false;
            let mut dry_run = false;
            let mut yes = false;
            let mut roots = Vec::new();
            let mut i = 2;
            while i < items.len() {
                match items[i].as_str() {
                    "--all" | "-a" => include_all = true,
                    "--system" => include_system = true,
                    "--permanent" => permanent = true,
                    "--dry-run" | "-n" => dry_run = true,
                    "--yes" | "-y" => yes = true,
                    "--root" | "-r" => {
                        i += 1;
                        let Some(dir) = items.get(i) else {
                            return Err("Missing directory path after --root".into());
                        };
                        roots.push(PathBuf::from(dir));
                    }
                    "-h" | "--help" => return Ok(Some(CliCommand::Help)),
                    other => return Err(format!("Unknown flag for clean: {other}")),
                }
                i += 1;
            }
            Ok(Some(CliCommand::Clean {
                include_all,
                include_system,
                permanent,
                dry_run,
                yes,
                roots,
            }))
        }
        "check" => {
            let mut force = false;
            let mut dry_run = false;
            let mut i = 2;
            while i < items.len() {
                match items[i].as_str() {
                    "--force" | "-f" => force = true,
                    "--dry-run" | "-n" => dry_run = true,
                    "-h" | "--help" => return Ok(Some(CliCommand::Help)),
                    other => return Err(format!("Unknown flag for check: {other}")),
                }
                i += 1;
            }
            Ok(Some(CliCommand::Check { force, dry_run }))
        }
        _ => Ok(None),
    }
}

/// Runs the CLI if a subcommand was provided; returns `Some(exit_code)` if handled.
pub fn try_run_cli() -> Option<i32> {
    match parse_cli_args(std::env::args()) {
        Ok(None) => None,
        Ok(Some(cmd)) => Some(execute_cli(cmd, &ConfigStore::new(), &HistoryStore::new())),
        Err(err) => {
            eprintln!("error: {err}\nRun `MacClean --help` for usage.");
            Some(2)
        }
    }
}

fn execute_cli(cmd: CliCommand, config_store: &ConfigStore, history_store: &HistoryStore) -> i32 {
    match cmd {
        CliCommand::Help => {
            print_help();
            0
        }
        CliCommand::Version => {
            println!("MacClean {}", env!("CARGO_PKG_VERSION"));
            0
        }
        CliCommand::Scan {
            include_all,
            json,
            roots,
        } => run_scan(config_store, include_all, json, roots),
        CliCommand::Clean {
            include_all,
            include_system,
            permanent,
            dry_run,
            yes,
            roots,
        } => run_clean(
            config_store,
            history_store,
            include_all,
            include_system,
            permanent,
            dry_run,
            yes,
            roots,
        ),
        CliCommand::Check { force, dry_run } => run_check(config_store, force, dry_run),
    }
}

fn run_check(config_store: &ConfigStore, force: bool, dry_run: bool) -> i32 {
    let state_store = NotifyStateStore::for_config_store(config_store);
    match run_background_check(config_store, &state_store, force, dry_run) {
        CheckOutcome::Disabled => {
            println!("Proactive background checks are disabled (pass --force to run anyway).");
            0
        }
        CheckOutcome::NoNotification {
            available_bytes,
            reclaimable_bytes,
        } => {
            let free = available_bytes
                .map(format_bytes)
                .unwrap_or_else(|| "unknown".into());
            println!(
                "Check complete: no notification needed ({free} free, {} reclaimable).",
                format_bytes(reclaimable_bytes)
            );
            0
        }
        CheckOutcome::Notified(payload) => {
            if dry_run {
                println!(
                    "[dry-run] Would notify: {} - {}",
                    payload.title, payload.body
                );
            } else {
                println!("Notification sent: {} - {}", payload.title, payload.body);
            }
            0
        }
        CheckOutcome::Error(err) => {
            eprintln!("error sending notification: {err}");
            1
        }
    }
}

fn print_help() {
    println!(
        "MacClean {} - Developer build artifact & package cache cleaner

USAGE:
    MacClean                          Launch the native GUI
    MacClean scan [OPTIONS]           Scan repositories and package caches
    MacClean clean [OPTIONS]          Clean stale artifacts (dry-run unless --yes)
    MacClean check [OPTIONS]          Evaluate proactive alert rules & notify

SCAN OPTIONS:
    -a, --all                         Include fresh/non-stale repositories
        --json                        Output machine-readable JSON
    -r, --root <DIR>                  Scan specific root folder(s) (repeatable)

CLEAN OPTIONS:
    -n, --dry-run                     Preview what would be cleaned without deleting
    -y, --yes                         Execute the cleanup (required to delete/trash)
    -a, --all                         Include fresh/non-stale artifacts (non-pinned)
        --system                      Also clean detected system package caches
        --permanent                   Delete permanently instead of moving to Trash
    -r, --root <DIR>                  Scan specific root folder(s) (repeatable)

CHECK OPTIONS:
    -f, --force                       Run check even if disabled or within cooldown
    -n, --dry-run                     Evaluate rules without sending a notification

OTHER:
    -h, --help                        Show this help message
    -V, --version                     Show version",
        env!("CARGO_PKG_VERSION")
    );
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonArtifact<'a> {
    path: String,
    relative_path: &'a str,
    kind: &'a str,
    size_bytes: u64,
    shared_clone_bytes: u64,
    is_stale: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonRepo<'a> {
    name: &'a str,
    root_path: String,
    days_since_activity: u32,
    is_pinned: bool,
    total_size_bytes: u64,
    total_shared_clone_bytes: u64,
    artifacts: Vec<JsonArtifact<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonSystemItem<'a> {
    id: &'a str,
    title: &'a str,
    command: &'a str,
    estimated_size_bytes: Option<u64>,
    shared_clone_bytes: u64,
    is_available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonScanReport<'a> {
    repos: Vec<JsonRepo<'a>>,
    system_items: Vec<JsonSystemItem<'a>>,
    total_repo_bytes: u64,
    total_system_bytes: u64,
    disk_space: Option<DiskSpace>,
}

fn resolve_roots(config_store: &ConfigStore, override_roots: Vec<PathBuf>) -> Vec<PathBuf> {
    if !override_roots.is_empty() {
        return override_roots;
    }
    config_store
        .load()
        .watched_folders
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn scan_all(
    roots: &[PathBuf],
    config_store: &ConfigStore,
    now: SystemTime,
) -> (Vec<RepoGroup>, Vec<SystemCleanupItem>) {
    let config = config_store.load();
    let scanner = RepoScanner::new();
    let cleaner = SystemCleaner::new();
    std::thread::scope(|scope| {
        let sys_handle = scope.spawn(|| cleaner.detect_items(config.thresholds.nix_gc_days));
        let repos = scanner.scan(roots, &config.thresholds, &config.pinned_repo_paths, now);
        let sys = sys_handle.join().unwrap_or_default();
        (repos, sys)
    })
}

fn run_scan(
    config_store: &ConfigStore,
    include_all: bool,
    json: bool,
    override_roots: Vec<PathBuf>,
) -> i32 {
    let roots = resolve_roots(config_store, override_roots);
    let now = SystemTime::now();
    let (repos, system_items) = scan_all(&roots, config_store, now);

    let visible_repos: Vec<&RepoGroup> = repos
        .iter()
        .filter(|r| include_all || r.has_stale_artifacts())
        .collect();
    let available_sys: Vec<&SystemCleanupItem> =
        system_items.iter().filter(|i| i.is_available).collect();

    let total_repo_bytes: u64 = visible_repos.iter().map(|r| r.total_size_bytes()).sum();
    let total_system_bytes: u64 = available_sys
        .iter()
        .filter_map(|i| i.estimated_size_bytes)
        .sum();
    let disk_space = roots
        .first()
        .cloned()
        .or_else(home_dir)
        .and_then(|p| disk_space_for_path(&p));

    if json {
        let report = JsonScanReport {
            repos: visible_repos
                .iter()
                .map(|r| JsonRepo {
                    name: &r.display_name,
                    root_path: r.root_path.to_string_lossy().into_owned(),
                    days_since_activity: r.days_since_activity(now),
                    is_pinned: r.is_pinned,
                    total_size_bytes: r.total_size_bytes(),
                    total_shared_clone_bytes: r.total_shared_clone_bytes(),
                    artifacts: r
                        .artifacts
                        .iter()
                        .map(|a| JsonArtifact {
                            path: a.path.to_string_lossy().into_owned(),
                            relative_path: &a.relative_path,
                            kind: a.kind.display_name(),
                            size_bytes: a.size_bytes,
                            shared_clone_bytes: a.shared_clone_bytes,
                            is_stale: a.is_stale,
                        })
                        .collect(),
                })
                .collect(),
            system_items: available_sys
                .iter()
                .map(|i| JsonSystemItem {
                    id: i.id.id(),
                    title: &i.title,
                    command: &i.command_description,
                    estimated_size_bytes: i.estimated_size_bytes,
                    shared_clone_bytes: i.shared_clone_bytes,
                    is_available: i.is_available,
                })
                .collect(),
            total_repo_bytes,
            total_system_bytes,
            disk_space,
        };
        match serde_json::to_string_pretty(&report) {
            Ok(out) => {
                println!("{out}");
                0
            }
            Err(err) => {
                eprintln!("error serializing scan report: {err}");
                1
            }
        }
    } else {
        if visible_repos.is_empty() {
            println!("No matching repositories found.");
        } else {
            println!("Repositories ({}):", visible_repos.len());
            for repo in &visible_repos {
                let pin_tag = if repo.is_pinned { " [pinned]" } else { "" };
                println!(
                    "  {:>10}  {:>4}d  {}{} ({})",
                    format_bytes(repo.total_size_bytes()),
                    repo.days_since_activity(now),
                    repo.display_name,
                    pin_tag,
                    abbreviate_home(&repo.parent_path)
                );
                for art in &repo.artifacts {
                    let state = if art.is_stale { "stale" } else { "recent" };
                    let clone_note = if art.shared_clone_bytes > 0 {
                        format!(" (+{} APFS cloned)", format_bytes(art.shared_clone_bytes))
                    } else {
                        String::new()
                    };
                    println!(
                        "              {:>10}  {} [{} / {}]{}",
                        format_bytes(art.size_bytes),
                        art.relative_path,
                        art.kind.display_name(),
                        state,
                        clone_note
                    );
                }
            }
        }

        if !available_sys.is_empty() {
            println!("\nSystem & Package Managers ({}):", available_sys.len());
            for item in &available_sys {
                let size = item
                    .estimated_size_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "CLI task".into());
                let clone_note = if item.shared_clone_bytes > 0 {
                    format!(" (+{} APFS cloned)", format_bytes(item.shared_clone_bytes))
                } else {
                    String::new()
                };
                println!(
                    "  {:>10}  {} ({}){}",
                    size, item.title, item.command_description, clone_note
                );
            }
        }

        println!(
            "\nTotal reclaimable estimate: {} (repos: {}, caches: {})",
            format_bytes(total_repo_bytes + total_system_bytes),
            format_bytes(total_repo_bytes),
            format_bytes(total_system_bytes)
        );
        if let Some(ds) = disk_space {
            println!(
                "Disk space: {} available of {}",
                format_bytes(ds.available_bytes),
                format_bytes(ds.total_bytes)
            );
        }
        0
    }
}

#[allow(clippy::too_many_arguments)]
fn run_clean(
    config_store: &ConfigStore,
    history_store: &HistoryStore,
    include_all: bool,
    include_system: bool,
    permanent: bool,
    dry_run: bool,
    yes: bool,
    override_roots: Vec<PathBuf>,
) -> i32 {
    let config = config_store.load();
    let roots = resolve_roots(config_store, override_roots);
    let now = SystemTime::now();
    let (repos, system_items) = scan_all(&roots, config_store, now);

    let mode = if permanent {
        CleanMode::DeletePermanently
    } else {
        CleanMode::MoveToTrash
    };

    let targets: Vec<_> = repos
        .iter()
        .filter(|r| !r.is_pinned)
        .flat_map(|r| r.artifacts.iter())
        .filter(|a| include_all || a.is_stale)
        .cloned()
        .collect();

    let sys_targets: Vec<_> = if include_system {
        system_items
            .into_iter()
            .filter(|i| i.is_available && !i.id.is_cli_task())
            .collect()
    } else {
        Vec::new()
    };

    if targets.is_empty() && sys_targets.is_empty() {
        println!("Nothing to clean.");
        return 0;
    }

    let total_bytes: u64 = targets.iter().map(|a| a.size_bytes).sum::<u64>()
        + sys_targets
            .iter()
            .filter_map(|i| i.estimated_size_bytes)
            .sum::<u64>();

    let preview_only = dry_run || !yes;
    if preview_only {
        println!(
            "Dry run ({}, {} target(s), {}):",
            mode.display_name(),
            targets.len() + sys_targets.len(),
            format_bytes(total_bytes)
        );
        for art in &targets {
            println!(
                "  {:>10}  {}",
                format_bytes(art.size_bytes),
                abbreviate_home(&art.path.to_string_lossy())
            );
        }
        for item in &sys_targets {
            println!(
                "  {:>10}  {} ({})",
                format_bytes(item.estimated_size_bytes.unwrap_or(0)),
                item.title,
                item.command_description
            );
        }
        if !dry_run && !yes {
            println!("\nPass --yes to execute this cleanup.");
        }
        return 0;
    }

    let cleaner = SystemCleaner::new();
    let mut entries = Vec::new();
    for art in &targets {
        let entry = cleaner.delete_directory(&art.path, mode, art.size_bytes);
        println!(
            "  [{}] {} - {}",
            if entry.succeeded { "ok" } else { "err" },
            abbreviate_home(&entry.target),
            entry.detail
        );
        entries.push(entry);
    }
    for item in &sys_targets {
        let entry = cleaner.run_system_cleanup(item, mode, config.thresholds.nix_gc_days);
        println!(
            "  [{}] {} - {}",
            if entry.succeeded { "ok" } else { "err" },
            entry.target,
            entry.detail
        );
        entries.push(entry);
    }

    let failures = entries.iter().filter(|e| !e.succeeded).count();
    let _ = history_store.prepend_and_save(entries);
    if failures > 0 { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_rune_flags_and_parses_cli_commands() {
        assert_eq!(parse_cli_args(["MacClean"]).unwrap(), None);
        assert_eq!(
            parse_cli_args(["MacClean", "--snap", "out.png", "--scene", "demo"]).unwrap(),
            None
        );

        assert_eq!(
            parse_cli_args(["MacClean", "scan", "--all", "--json", "--root", "/tmp/a"]).unwrap(),
            Some(CliCommand::Scan {
                include_all: true,
                json: true,
                roots: vec![PathBuf::from("/tmp/a")],
            })
        );

        assert_eq!(
            parse_cli_args(["MacClean", "clean", "--dry-run", "--permanent", "--system"]).unwrap(),
            Some(CliCommand::Clean {
                include_all: false,
                include_system: true,
                permanent: true,
                dry_run: true,
                yes: false,
                roots: Vec::new(),
            })
        );

        assert_eq!(
            parse_cli_args(["MacClean", "check", "--force", "--dry-run"]).unwrap(),
            Some(CliCommand::Check {
                force: true,
                dry_run: true,
            })
        );
    }
}
