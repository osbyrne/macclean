use std::sync::Arc;

use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde_json::json;

use crate::app::{AppController, BgEvent};
use crate::models::{abbreviate_home, format_bytes};

const RELEASES_LATEST_URL: &str = "https://github.com/osbyrne/macclean/releases/latest";

pub fn present_confirm_clean(ctrl: &AppController) {
    let (title, body, preview_lines, clean_mode_label) = {
        let s = ctrl.state.borrow();
        let home = s.home_dir.as_deref();
        let selected_artifacts: Vec<_> = s
            .filtered_repos()
            .into_iter()
            .flat_map(|r| r.artifacts.iter().filter(|a| a.is_selected))
            .collect();
        let selected_system: Vec<_> = s
            .system_items
            .iter()
            .filter(|i| i.is_available && i.is_selected)
            .collect();

        let title = format!(
            "Clean {} folder(s) and {} system task(s)?",
            selected_artifacts.len(),
            selected_system.len()
        );
        let note = if s.config.is_permanent() {
            "Permanent deletion cannot be undone."
        } else {
            "Folders and directory caches move to Trash (empty Trash to reclaim disk space). CLI tasks run immediately."
        };
        let body = format!(
            "Estimated size: {}. Mode: {}.\n\n{note}",
            format_bytes(s.selected_bytes()),
            s.config.clean_mode_display_name()
        );

        let mut lines = Vec::new();
        for art in selected_artifacts.iter().take(12) {
            lines.push(format!(
                "{}  ({})",
                abbreviate_home(&art.path, home),
                format_bytes(art.size_bytes)
            ));
        }
        if selected_artifacts.len() > 12 {
            lines.push(format!(
                "... and {} more folder(s)",
                selected_artifacts.len() - 12
            ));
        }
        for item in &selected_system {
            let label = if item.is_cli_task {
                format!("[CLI] {}", item.command_description)
            } else {
                format!(
                    "{}  ({})",
                    item.title,
                    item.estimated_size_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "CLI".into())
                )
            };
            lines.push(label);
        }

        (title, body, lines, s.config.clean_mode_display_name())
    };

    let dialog = adw::AlertDialog::new(Some(&title), Some(&body));

    if !preview_lines.is_empty() {
        let list_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        for line in preview_lines {
            let lbl = gtk4::Label::builder()
                .label(&line)
                .halign(gtk4::Align::Start)
                .ellipsize(gtk4::pango::EllipsizeMode::Middle)
                .css_classes(["mono", "caption"])
                .build();
            list_box.append(&lbl);
        }
        let frame = gtk4::Frame::new(None);
        list_box.set_margin_top(8);
        list_box.set_margin_bottom(8);
        list_box.set_margin_start(10);
        list_box.set_margin_end(10);
        frame.set_child(Some(&list_box));
        dialog.set_extra_child(Some(&frame));
    }

    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clean", clean_mode_label);
    dialog.set_response_appearance("clean", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let c = ctrl.clone();
    dialog.choose(Some(&ctrl.window), gio::Cancellable::NONE, move |resp| {
        if resp == "clean" {
            c.clean_selected();
        }
    });
}

pub fn present_exclude_confirm(
    ctrl: &AppController,
    repo_id: String,
    display_name: String,
    root_path: String,
) {
    let body = format!(
        "MacClean will add an empty .noclean file to {root_path}. Git may show it as untracked. MacClean will skip this repo until you remove the file and scan again."
    );
    let dialog = adw::AlertDialog::new(Some("Never clean this repo?"), Some(&body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("exclude", "Add .noclean");
    dialog.set_response_appearance("exclude", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let c = ctrl.clone();
    dialog.choose(Some(&ctrl.window), gio::Cancellable::NONE, move |resp| {
        if resp == "exclude" {
            let core = Arc::clone(&c.core);
            let tx = c.tx.clone();
            let rid = repo_id.clone();
            let dname = display_name.clone();
            let rp = root_path.clone();
            std::thread::spawn(move || {
                let result = core
                    .call("exclude_repo", json!({ "rootPath": rp }))
                    .map(|_| ());
                let _ = tx.send(BgEvent::ExcludeDone {
                    repo_id: rid,
                    display_name: dname,
                    result,
                });
            });
        }
    });
}

pub fn present_update_dialog(ctrl: &AppController) {
    let (version, release, channel, channel_display, nix_info) = {
        let s = ctrl.state.borrow();
        (
            s.app_version.clone(),
            s.update_release().cloned(),
            s.install_channel.clone(),
            s.install_channel_display_name.clone(),
            s.nix_update.clone(),
        )
    };

    let title = release
        .as_ref()
        .map(|r| format!("MacClean v{} is available", r.version))
        .unwrap_or_else(|| "Software Update".into());
    let release_url = release
        .as_ref()
        .map(|r| r.html_url.clone())
        .unwrap_or_else(|| RELEASES_LATEST_URL.into());

    let mut body_parts = Vec::new();
    if let Some(rel) = &release {
        body_parts.push(format!(
            "v{version} -> v{} ({channel_display})",
            rel.version
        ));
        if !rel.body.trim().is_empty() {
            body_parts.push(rel.body.clone());
        }
    }

    let copyable_cmd: Option<String> = if channel == "nix" {
        if let Some(info) = nix_info {
            body_parts.push(format!("{}\n{}", info.heading, info.instructions));
            info.command
        } else {
            body_parts.push(
                "Managed by Nix\nUpdate MacClean through your Nix profile or flake configuration."
                    .into(),
            );
            None
        }
    } else if channel == "flatpak" {
        let bundle = release
            .as_ref()
            .and_then(|r| r.asset.as_ref().map(|a| a.name.clone()))
            .or_else(|| {
                release
                    .as_ref()
                    .map(|r| format!("MacClean-{}-x86_64.flatpak", r.version))
            })
            .unwrap_or_else(|| "MacClean.flatpak".into());
        body_parts.push(
            "Managed by Flatpak\nDownload the latest .flatpak bundle from GitHub Releases and install it with:".into(),
        );
        Some(format!("flatpak install --user {bundle}"))
    } else {
        None
    };

    let dialog = adw::AlertDialog::new(Some(&title), Some(&body_parts.join("\n\n")));

    if let Some(cmd) = copyable_cmd {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let lbl = gtk4::Label::builder()
            .label(&cmd)
            .hexpand(true)
            .halign(gtk4::Align::Start)
            .selectable(true)
            .css_classes(["mono"])
            .build();
        let copy_btn = gtk4::Button::builder().label("Copy").build();
        let cmd_copy = cmd.clone();
        copy_btn.connect_clicked(move |btn| {
            if let Some(display) = gtk4::gdk::Display::default() {
                display.clipboard().set_text(&cmd_copy);
                btn.set_label("Copied");
            }
        });
        row.append(&lbl);
        row.append(&copy_btn);
        dialog.set_extra_child(Some(&row));
    }

    dialog.add_response("skip", "Skip Version");
    dialog.add_response("close", "Close");
    dialog.add_response("open", "Open Release Page");
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("close");

    let c = ctrl.clone();
    dialog.choose(Some(&ctrl.window), gio::Cancellable::NONE, move |resp| {
        if resp == "open" {
            let core = Arc::clone(&c.core);
            let url = release_url.clone();
            std::thread::spawn(move || {
                let _ = core.call("open_url", json!({ "url": url }));
            });
        } else if resp == "skip" {
            {
                let mut st = c.state.borrow_mut();
                if let Some(rel) = st.update_release().cloned() {
                    st.config.updates.skipped_version = Some(rel.version);
                }
            }
            c.persist_config(false);
            c.refresh();
        }
    });
}
