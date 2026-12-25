use std::rc::Rc;
use std::sync::Arc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use serde_json::{Value, json};

use crate::app::{AppController, BgEvent};
use crate::dialogs;
use crate::models::abbreviate_home;
use crate::state::UpdateStatus;

pub fn present_settings(ctrl: &AppController) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Settings");

    // Page 1: General
    let general_page = adw::PreferencesPage::builder()
        .title("General")
        .icon_name("preferences-system-symbolic")
        .build();

    let folders_group = adw::PreferencesGroup::builder()
        .title("Watched Folders")
        .description("Root directories scanned for developer repositories")
        .build();

    let folders_list_box = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    folders_group.add(&folders_list_box);

    let rebuild_folders: Rc<dyn Fn()> = {
        let c = ctrl.clone();
        let list = folders_list_box.clone();
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let (folders, home) = {
                let s = c.state.borrow();
                (s.config.watched_folders.clone(), s.home_dir.clone())
            };
            if folders.is_empty() {
                let row = adw::ActionRow::builder()
                    .title("No folders selected")
                    .build();
                list.append(&row);
            } else {
                for folder in folders {
                    let row = adw::ActionRow::builder()
                        .title(&glib::markup_escape_text(&abbreviate_home(
                            &folder,
                            home.as_deref(),
                        )))
                        .build();
                    let rm_btn = gtk4::Button::builder()
                        .icon_name("user-trash-symbolic")
                        .tooltip_text("Remove folder")
                        .valign(gtk4::Align::Center)
                        .css_classes(["flat", "circular"])
                        .build();
                    let c_rm = c.clone();
                    let list_rm = list.clone();
                    let row_rm = row.clone();
                    let folder_rm = folder.clone();
                    rm_btn.connect_clicked(move |_| {
                        let empty = {
                            let mut st = c_rm.state.borrow_mut();
                            st.config.watched_folders.retain(|f| f != &folder_rm);
                            st.config.watched_folders.is_empty()
                        };
                        c_rm.persist_config(false);
                        list_rm.remove(&row_rm);
                        if empty {
                            let empty_row = adw::ActionRow::builder()
                                .title("No folders selected")
                                .build();
                            list_rm.append(&empty_row);
                        }
                        c_rm.scan_now();
                    });
                    row.add_suffix(&rm_btn);
                    list.append(&row);
                }
            }
        })
    };
    rebuild_folders();

    let add_folder_btn = gtk4::Button::builder()
        .label("Add Folder...")
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    {
        let c = ctrl.clone();
        let rf = Rc::clone(&rebuild_folders);
        add_folder_btn.connect_clicked(move |_| {
            c.pick_watched_folder(Some(Rc::clone(&rf)));
        });
    }
    folders_group.set_header_suffix(Some(&add_folder_btn));
    general_page.add(&folders_group);

    // 1.2 Age Thresholds
    let thresholds_group = adw::PreferencesGroup::builder()
        .title("Age Thresholds (Days)")
        .description("Artifacts older than these thresholds are automatically selected as stale")
        .build();

    let t = ctrl.state.borrow().config.thresholds.clone();
    thresholds_group.add(&make_threshold_spin(ctrl, "JS / Bun", t.js_days, |s, v| {
        s.config.thresholds.js_days = v;
    }));
    thresholds_group.add(&make_threshold_spin(ctrl, "Rust", t.rust_days, |s, v| {
        s.config.thresholds.rust_days = v;
    }));
    thresholds_group.add(&make_threshold_spin(
        ctrl,
        "Android",
        t.android_days,
        |s, v| {
            s.config.thresholds.android_days = v;
        },
    ));
    thresholds_group.add(&make_threshold_spin(ctrl, "Swift", t.swift_days, |s, v| {
        s.config.thresholds.swift_days = v;
    }));
    thresholds_group.add(&make_threshold_spin(
        ctrl,
        "Python",
        t.python_days,
        |s, v| {
            s.config.thresholds.python_days = v;
        },
    ));
    thresholds_group.add(&make_threshold_spin(
        ctrl,
        "Nix GC",
        t.nix_gc_days,
        |s, v| {
            s.config.thresholds.nix_gc_days = v;
        },
    ));
    general_page.add(&thresholds_group);

    // 1.3 Cleanup Behavior
    let cleanup_group = adw::PreferencesGroup::builder().title("Cleanup").build();

    let mode_model = gtk4::StringList::new(&["Move to Trash", "Delete Permanently"]);
    let mode_row = adw::ComboRow::builder()
        .title("Cleanup mode")
        .model(&mode_model)
        .selected(if ctrl.state.borrow().config.is_permanent() {
            1
        } else {
            0
        })
        .build();
    {
        let c = ctrl.clone();
        mode_row.connect_selected_notify(move |row| {
            c.state.borrow_mut().config.clean_mode = if row.selected() == 1 {
                "deletePermanently".into()
            } else {
                "moveToTrash".into()
            };
            c.persist_config(false);
            c.refresh();
        });
    }
    cleanup_group.add(&mode_row);

    let stale_row = adw::SwitchRow::builder()
        .title("Stale repos only")
        .subtitle("Hide repositories with no stale artifacts")
        .active(ctrl.state.borrow().config.show_stale_only)
        .build();
    {
        let c = ctrl.clone();
        stale_row.connect_active_notify(move |row| {
            c.state.borrow_mut().config.show_stale_only = row.is_active();
            c.persist_config(false);
            c.refresh();
        });
    }
    cleanup_group.add(&stale_row);

    let auto_cargo_enabled = ctrl.state.borrow().config.auto_clean.cargo_enabled;
    let auto_cargo_days = ctrl.state.borrow().config.auto_clean.cargo_interval_days;
    let cargo_interval_row = adw::SpinRow::with_range(1.0, 90.0, 1.0);
    cargo_interval_row.set_title("Cargo cleanup interval (days)");
    cargo_interval_row.set_value(f64::from(auto_cargo_days));
    cargo_interval_row.set_sensitive(auto_cargo_enabled);

    let auto_cargo_row = adw::SwitchRow::builder()
        .title("Automatically clean Cargo builds")
        .subtitle("Only stale target/ folders; always moves to Trash")
        .active(auto_cargo_enabled)
        .build();
    {
        let c = ctrl.clone();
        let interval_ref = cargo_interval_row.clone();
        auto_cargo_row.connect_active_notify(move |row| {
            let active = row.is_active();
            interval_ref.set_sensitive(active);
            c.state.borrow_mut().config.auto_clean.cargo_enabled = active;
            c.persist_config(true);
            c.refresh();
        });
    }
    {
        let c = ctrl.clone();
        cargo_interval_row.connect_value_notify(move |row| {
            c.state.borrow_mut().config.auto_clean.cargo_interval_days =
                (row.value() as u32).clamp(1, 90);
            c.persist_config(false);
        });
    }
    cleanup_group.add(&auto_cargo_row);
    cleanup_group.add(&cargo_interval_row);

    general_page.add(&cleanup_group);
    dialog.add(&general_page);

    // Page 2: Proactive Alerts
    let alerts_page = adw::PreferencesPage::builder()
        .title("Alerts")
        .icon_name("preferences-system-notifications-symbolic")
        .build();

    let (notif, backend) = {
        let s = ctrl.state.borrow();
        (s.config.notifications.clone(), s.scheduler_backend.clone())
    };
    let monitoring_group = adw::PreferencesGroup::builder()
        .title("Background Monitoring")
        .description(&format!("Scheduler backend: {backend}"))
        .build();

    let triggers_group = adw::PreferencesGroup::builder()
        .title("Triggers")
        .sensitive(notif.enabled)
        .build();

    let monitor_switch = adw::SwitchRow::builder()
        .title("Enable background checks")
        .subtitle("Runs a lightweight background check and sends native notifications")
        .active(notif.enabled)
        .build();
    {
        let c = ctrl.clone();
        let tg = triggers_group.clone();
        monitor_switch.connect_active_notify(move |row| {
            let active = row.is_active();
            tg.set_sensitive(active);
            {
                let mut st = c.state.borrow_mut();
                st.config.notifications.enabled = active;
                st.low_disk_banner_dismissed = false;
            }
            c.persist_config(true);
            c.refresh();
        });
    }
    monitoring_group.add(&monitor_switch);

    let test_row = adw::ActionRow::builder()
        .title("Test Notification")
        .subtitle("Send a sample desktop notification now")
        .build();
    let test_btn = gtk4::Button::builder()
        .label("Send Test")
        .valign(gtk4::Align::Center)
        .build();
    {
        let c = ctrl.clone();
        test_btn.connect_clicked(move |_| {
            let (reclaimable, avail) = {
                let st = c.state.borrow();
                (
                    st.total_reclaimable_stale_bytes(),
                    st.disk_space.map(|d| d.available_bytes),
                )
            };
            let core = Arc::clone(&c.core);
            let tx = c.tx.clone();
            std::thread::spawn(move || {
                let mut params = json!({ "reclaimableBytes": reclaimable });
                if let Some(a) = avail {
                    params["availableBytes"] = json!(a);
                }
                let res = core
                    .call("send_test_notification", params)
                    .map(|(_, msg)| msg);
                let _ = tx.send(BgEvent::TestNotificationDone(res));
            });
        });
    }
    test_row.add_suffix(&test_btn);
    monitoring_group.add(&test_row);
    alerts_page.add(&monitoring_group);

    let low_disk_spin = adw::SpinRow::with_range(5.0, 500.0, 5.0);
    low_disk_spin.set_title("Low disk space alert (GB)");
    low_disk_spin.set_subtitle("Notify when free space drops below threshold");
    low_disk_spin.set_value(f64::from(notif.low_disk_threshold_gb));
    {
        let c = ctrl.clone();
        low_disk_spin.connect_value_notify(move |row| {
            {
                let mut st = c.state.borrow_mut();
                st.config.notifications.low_disk_threshold_gb = (row.value() as u32).clamp(5, 500);
                st.low_disk_banner_dismissed = false;
            }
            c.persist_config(false);
            c.refresh();
        });
    }
    triggers_group.add(&low_disk_spin);

    let cron_row = adw::EntryRow::builder()
        .title("Custom cron (min hour day month weekday)")
        .text(&notif.custom_cron)
        .visible(notif.schedule == "custom")
        .build();
    {
        let c = ctrl.clone();
        cron_row.connect_changed(move |entry| {
            let expr = entry.text().trim().to_string();
            let valid = c
                .core
                .call("validate_cron", json!({ "expr": expr }))
                .ok()
                .and_then(|(v, _)| v.get("valid").and_then(Value::as_bool))
                .unwrap_or(false);
            if valid {
                entry.remove_css_class("error");
                c.state.borrow_mut().config.notifications.custom_cron = expr;
                c.persist_config(false);
            } else {
                entry.add_css_class("error");
            }
        });
    }

    let sched_model = gtk4::StringList::new(&["Off", "Daily", "Weekly", "Custom"]);
    let sched_row = adw::ComboRow::builder()
        .title("Periodic reminder")
        .subtitle("Scheduled cleanup check frequency")
        .model(&sched_model)
        .selected(match notif.schedule.as_str() {
            "off" => 0,
            "daily" => 1,
            "weekly" => 2,
            _ => 3,
        })
        .build();
    {
        let c = ctrl.clone();
        let cr = cron_row.clone();
        sched_row.connect_selected_notify(move |row| {
            let next = match row.selected() {
                0 => "off",
                1 => "daily",
                2 => "weekly",
                _ => "custom",
            };
            cr.set_visible(next == "custom");
            c.state.borrow_mut().config.notifications.schedule = next.into();
            c.persist_config(false);
            c.refresh();
        });
    }
    triggers_group.add(&sched_row);
    triggers_group.add(&cron_row);

    let min_model = gtk4::StringList::new(&["Any", "1 GB", "5 GB"]);
    let min_row = adw::ComboRow::builder()
        .title("Ignore small cleanups")
        .subtitle("Only send scheduled reminders above this size")
        .model(&min_model)
        .selected(match notif.min_reclaimable_gb {
            0 => 0,
            1 => 1,
            _ => 2,
        })
        .build();
    {
        let c = ctrl.clone();
        min_row.connect_selected_notify(move |row| {
            let gb = match row.selected() {
                0 => 0,
                1 => 1,
                _ => 5,
            };
            c.state.borrow_mut().config.notifications.min_reclaimable_gb = gb;
            c.persist_config(false);
        });
    }
    triggers_group.add(&min_row);
    alerts_page.add(&triggers_group);
    dialog.add(&alerts_page);

    // Page 3: Updates
    let updates_page = adw::PreferencesPage::builder()
        .title("Updates")
        .icon_name("software-update-available-symbolic")
        .build();

    let (version, channel, channel_display, auto_check, status_text, has_release) = {
        let s = ctrl.state.borrow();
        let status = match &s.update_status {
            UpdateStatus::Idle => format!("Current version: v{}", s.app_version),
            UpdateStatus::Checking => "Checking GitHub Releases...".into(),
            UpdateStatus::UpToDate { latest_version } => {
                format!("Up to date (v{latest_version})")
            }
            UpdateStatus::Available(r) => format!("MacClean v{} is available", r.version),
            UpdateStatus::Error { message, .. } => format!("Update check failed: {message}"),
        };
        (
            s.app_version.clone(),
            s.install_channel.clone(),
            s.install_channel_display_name.clone(),
            s.config.updates.auto_check,
            status,
            s.update_release().is_some(),
        )
    };

    let updates_group = adw::PreferencesGroup::builder()
        .title("Software Updates")
        .description(&format!("v{version} · {channel_display}"))
        .build();

    let auto_sub = if channel == "nix" {
        "Notify when a new GitHub release is available (never modifies /nix/store)"
    } else {
        "Notify when a new GitHub release is available"
    };
    let auto_row = adw::SwitchRow::builder()
        .title("Check for updates automatically")
        .subtitle(auto_sub)
        .active(auto_check)
        .build();
    {
        let c = ctrl.clone();
        auto_row.connect_active_notify(move |row| {
            c.state.borrow_mut().config.updates.auto_check = row.is_active();
            c.persist_config(false);
        });
    }
    updates_group.add(&auto_row);

    let status_row = adw::ActionRow::builder()
        .title("Release status")
        .subtitle(&glib::markup_escape_text(&status_text))
        .build();
    if has_release {
        let view_btn = gtk4::Button::builder()
            .label("View Update")
            .valign(gtk4::Align::Center)
            .css_classes(["suggested-action"])
            .build();
        let c = ctrl.clone();
        let d = dialog.clone();
        view_btn.connect_clicked(move |_| {
            d.close();
            dialogs::present_update_dialog(&c);
        });
        status_row.add_suffix(&view_btn);
    }
    let check_btn = gtk4::Button::builder()
        .label("Check Now")
        .valign(gtk4::Align::Center)
        .build();
    {
        let c = ctrl.clone();
        check_btn.connect_clicked(move |_| {
            c.check_for_updates(true);
        });
    }
    status_row.add_suffix(&check_btn);
    updates_group.add(&status_row);

    updates_page.add(&updates_group);
    dialog.add(&updates_page);

    dialog.present(Some(&ctrl.window));
}

fn make_threshold_spin<F: Fn(&mut crate::state::UiState, u32) + 'static>(
    ctrl: &AppController,
    title: &str,
    initial: u32,
    apply: F,
) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(1.0, 365.0, 1.0);
    row.set_title(title);
    row.set_value(f64::from(initial));
    let c = ctrl.clone();
    row.connect_value_notify(move |spin| {
        let val = (spin.value() as u32).clamp(1, 365);
        {
            let mut st = c.state.borrow_mut();
            apply(&mut st, val);
            st.recompute_staleness();
        }
        c.persist_config(false);
        c.refresh();
    });
    row
}
