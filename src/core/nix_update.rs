use serde_json::Value;
use std::{env, fs, path::Path};

#[derive(Debug, Default, PartialEq, Eq)]
pub enum NixUpdate {
    Store,
    Profile(String),
    Flake(String),
    #[default]
    Unknown,
}

impl NixUpdate {
    pub fn detect() -> Self {
        let (Ok(exe), Some(home)) = (
            env::current_exe().and_then(fs::canonicalize),
            env::home_dir(),
        ) else {
            return Self::Unknown;
        };
        let launch = env::args_os().next().unwrap_or_default();
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let state = env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".local/state"));
        detect(
            &exe,
            Path::new(&launch),
            &home,
            &state,
            &[
                Path::new("/etc/nix-darwin"),
                Path::new("/etc/nixos"),
                &config.join("nix-darwin"),
                &config.join("home-manager"),
            ],
        )
    }

    pub fn instructions(&self) -> (&'static str, &'static str, Option<String>) {
        match self {
            Self::Store => (
                "Managed by Nix App Store",
                "Open Updates in Nix App Store, click Check Now, then click Update next to MacClean. Reopen MacClean when the update finishes.",
                None,
            ),
            Self::Profile(cmd) => (
                "Managed by a Nix profile",
                "Run this command in Terminal, then reopen MacClean.",
                Some(cmd.clone()),
            ),
            Self::Flake(input) => (
                "Managed by a Nix flake",
                "Run this in your configuration’s flake directory, then rebuild and switch to the new configuration.",
                Some(format!("nix flake update {input}")),
            ),
            Self::Unknown => (
                "Managed by Nix",
                "For Nix App Store, open Updates. For a profile, use nix profile list to find the entry, then run nix profile upgrade with its name. For a flake, run nix flake update with your input name and rebuild.",
                None,
            ),
        }
    }
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn safe_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn profile_command(profile: &Path, exe: &Path, custom: bool) -> Option<String> {
    let manifest = json(&profile.join("manifest.json"))?;
    let mut matches = manifest["elements"]
        .as_object()?
        .iter()
        .filter(|(_, entry)| {
            entry["active"] == true
                && entry["storePaths"].as_array().is_some_and(|paths| {
                    paths
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|p| exe.starts_with(p))
                })
        });
    let (name, entry) = matches.next()?;
    if matches.next().is_some() || !safe_name(name) || !entry["originalUrl"].is_string() {
        return None;
    }
    let flag = if custom {
        let path = std::path::absolute(profile).ok()?;
        format!(" --profile '{}'", path.to_str()?.replace('\'', "'\\''"))
    } else {
        String::new()
    };
    Some(format!("nix profile upgrade{flag} {name}"))
}

fn flake_input(dir: &Path) -> Option<String> {
    let lock = json(&dir.join("flake.lock"))?;
    let nodes = &lock["nodes"];
    let inputs = nodes[lock["root"].as_str()?]["inputs"].as_object()?;
    let mut names = inputs.iter().filter_map(|(name, key)| {
        let source = &nodes[key.as_str()?]["locked"];
        (source["type"] == "github"
            && source["owner"] == "osbyrne"
            && source["repo"] == "macclean"
            && safe_name(name))
        .then_some(name.clone())
    });
    let name = names.next()?;
    names.next().is_none().then_some(name)
}

fn store_manages_flake(dir: &Path) -> bool {
    let Some(input) = flake_input(dir) else {
        return false;
    };
    let Some(manifest) = json(&dir.join("apps.json")) else {
        return false;
    };
    manifest["apps"].as_array().is_some_and(|apps| {
        apps.iter()
            .any(|app| app["kind"] == "flake" && app["inputName"] == input)
    })
}

fn detect(exe: &Path, launch: &Path, home: &Path, state: &Path, flakes: &[&Path]) -> NixUpdate {
    let store = home.join("Applications/Nix App Store Apps");
    let system = Path::new("/Applications/Nix Apps");
    let bundle = "MacClean.app/Contents/MacOS/MacClean";
    let points_here = |path: &Path| path.canonicalize().is_ok_and(|p| p == exe);
    let managed_system = points_here(&system.join(bundle))
        && [
            Path::new("/etc/nix-darwin"),
            &home.join(".config/nix-app-store"),
        ]
        .iter()
        .any(|dir| store_manages_flake(dir));
    let in_store = points_here(&store.join("Applications").join(bundle)) || managed_system;
    let profiles = [
        home.join(".nix-profile"),
        state.join("nix/profiles/profile"),
    ];
    if in_store && (launch.starts_with(&store) || (managed_system && launch.starts_with(system))) {
        return NixUpdate::Store;
    }
    // A profile and a system generation can share a store output. Prefer an explicit launch path.
    if let Some(root) = launch
        .ancestors()
        .find(|p| p.join("bin/MacClean") == launch || p.join("Applications").join(bundle) == launch)
        && let Some(cmd) = profile_command(root, exe, !profiles.iter().any(|p| p == root))
    {
        return NixUpdate::Profile(cmd);
    }
    let profile = profiles.iter().find_map(|p| profile_command(p, exe, false));
    let mut inputs = flakes.iter().filter_map(|dir| flake_input(dir));
    let flake = inputs.next();
    match (in_store, profile, flake) {
        (true, None, _) => NixUpdate::Store,
        (false, Some(cmd), None) => NixUpdate::Profile(cmd),
        (false, None, Some(name)) if inputs.next().is_none() => NixUpdate::Flake(name),
        _ => NixUpdate::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn profile_uses_active_store_path_and_real_entry_name() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let profile = home.join(".nix-profile");
        fs::create_dir(&profile).unwrap();
        let exe = Path::new("/nix/store/hash-macclean/bin/MacClean");
        let entry = json!({"active":true,"originalUrl":"github:osbyrne/macclean","storePaths":["/nix/store/hash-macclean"]});
        let manifest = profile.join("manifest.json");
        for name in ["default-bin", "my-cleaner", "--all", "bad;command"] {
            fs::write(&manifest, json!({"elements":{(name):entry}}).to_string()).unwrap();
            let result = detect(exe, exe, home, home, &[]);
            if name == "default-bin" || name == "my-cleaner" {
                assert_eq!(
                    result.instructions().2,
                    Some(format!("nix profile upgrade {name}"))
                );
            } else {
                assert_eq!(result, NixUpdate::Unknown);
            }
        }
        fs::write(manifest,json!({"elements":{"cleaner":{"active":false,"storePaths":["/nix/store/hash-macclean"],"originalUrl":"github:osbyrne/macclean"}}}).to_string()).unwrap();
        assert_eq!(detect(exe, exe, home, home, &[]), NixUpdate::Unknown);
    }

    #[test]
    fn uses_root_flake_alias_only() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let exe = Path::new("/nix/store/hash-macclean/bin/MacClean");
        let lock = home.join("flake.lock");
        fs::write(&lock,json!({"root":"root","nodes":{"root":{"inputs":{"cleanup":"macclean_2"}},"macclean_2":{"locked":{"type":"github","owner":"osbyrne","repo":"macclean"}}}}).to_string()).unwrap();
        assert_eq!(
            detect(exe, exe, home, home, &[home])
                .instructions()
                .2
                .as_deref(),
            Some("nix flake update cleanup")
        );
        assert!(!store_manages_flake(home));
        fs::write(
            home.join("apps.json"),
            json!({"apps":[{"kind":"flake","inputName":"cleanup"}]}).to_string(),
        )
        .unwrap();
        assert!(store_manages_flake(home));
        fs::write(lock, "malformed").unwrap();
        assert_eq!(detect(exe, exe, home, home, &[home]), NixUpdate::Unknown);
    }

    #[cfg(unix)]
    #[test]
    fn shared_output_prefers_explicit_launcher() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let output = home.join("output");
        let exe = output.join("bin/MacClean");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "").unwrap();
        let exe = exe.canonicalize().unwrap();
        let store = home.join(
            "Applications/Nix App Store Apps/Applications/MacClean.app/Contents/MacOS/MacClean",
        );
        fs::create_dir_all(store.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&exe, &store).unwrap();
        assert_eq!(detect(&exe, &exe, home, home, &[]), NixUpdate::Store);
        let profile = home.join(".nix-profile");
        fs::create_dir(&profile).unwrap();
        fs::write(profile.join("manifest.json"),json!({"elements":{"cleaner":{"active":true,"originalUrl":"github:osbyrne/macclean","storePaths":[output.canonicalize().unwrap()]}}}).to_string()).unwrap();
        assert_eq!(detect(&exe, &store, home, home, &[]), NixUpdate::Store);
        assert!(matches!(
            detect(&exe, &profile.join("bin/MacClean"), home, home, &[]),
            NixUpdate::Profile(_)
        ));
        assert_eq!(detect(&exe, &exe, home, home, &[]), NixUpdate::Unknown);
    }
}
