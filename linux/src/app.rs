use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use libadwaita as adw;
use libadwaita::prelude::*;
use serde_json::{Value, json};

use crate::core_client::CoreClient;
use crate::dialogs;
use crate::models::{
    CheckUpdatesPayload, DiskSpace, NixUpdatePayload, WorkerCleanPayload, WorkerRepo,
    WorkerScanPayload, WorkerStatePayload, WorkerSystemItem, abbreviate_home, format_bytes,
};
use crate::settings;
use crate::state::{TriState, UiState, UpdateStatus};

pub enum BgEvent {
    BootstrapDone(Result<WorkerStatePayload, String>),
    ScanProgress(String),
    ScanDone {
        result: Result<(WorkerScanPayload, String), String>,
    },
    CleanProgress(String),
    CleanDone {
        result: Result<(WorkerCleanPayload, String), String>,
    },
    UpdateCheckDone {
        manual: bool,
        result: Result<CheckUpdatesPayload, String>,
    },
    NixUpdateLoaded(NixUpdatePayload),
    ExcludeDone {
        repo_id: String,
        display_name: String,
        result: Result<(), String>,
    },
    TestNotificationDone(Result<String, String>),
}

#[derive(Clone)]
pub struct AppController {
    pub core: Arc<CoreClient>,
    pub state: Rc<RefCell<UiState>>,
    pub window: adw::ApplicationWindow,
    pub window_title: adw::WindowTitle,
    pub update_btn: gtk4::Button,
    pub rescan_btn: gtk4::Button,
    pub cancel_btn: gtk4::Button,
    pub spinner: gtk4::Spinner,
    pub search_bar: gtk4::SearchBar,
    pub low_disk_banner: adw::Banner,
    pub content_box: gtk4::Box,
    pub summary_label: gtk4::Label,
    pub mode_btn: gtk4::Button,
    pub disk_label: gtk4::Label,
    pub schedule_label: gtk4::Label,
    pub open_trash_btn: gtk4::Button,
    pub clean_btn: gtk4::Button,
    pub tx: Sender<BgEvent>,
}

const APP_CSS: &str = r#"
.badge-pill {
    padding: 2px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background-color: alpha(@accent_bg_color, 0.14);
    color: @accent_color;
}
.badge-amber {
    padding: 2px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background-color: alpha(@warning_color, 0.16);
    color: @warning_color;
}
.badge-muted {
    padding: 2px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 500;
    background-color: alpha(currentColor, 0.10);
}
.mono {
    font-family: monospace;
}
.numeric {
    font-variant-numeric: tabular-nums;
}
"#;

pub fn run() {
    let app = adw::Application::builder()
        .application_id("com.osbyrne.MacClean")
        .build();

    app.connect_activate(|app| {
        if let Some(existing) = app.active_window() {
            existing.present();
            return;
        }
        build_ui(app);
    });

    app.run_with_args::<&str>(&[]);
}

fn build_ui(app: &adw::Application) {
    if let Some(display) = gtk4::gdk::Display::default() {
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(APP_CSS);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let (tx, rx): (Sender<BgEvent>, Receiver<BgEvent>) = mpsc::channel();
    let core = Arc::new(CoreClient::new());
    let state = Rc::new(RefCell::new(UiState::new()));

    let window_title = adw::WindowTitle::new("MacClean", "Ready to scan");
    let header_bar = adw::HeaderBar::new();
    header_bar.set_title_widget(Some(&window_title));

    let update_btn = gtk4::Button::builder()
        .visible(false)
        .css_classes(["suggested-action", "pill"])
        .build();

    let search_toggle = gtk4::ToggleButton::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("Filter repositories (Ctrl+F)")
        .build();

    let spinner = gtk4::Spinner::new();
    spinner.set_visible(false);

    let cancel_btn = gtk4::Button::builder()
        .label("Cancel")
        .visible(false)
        .build();

    let rescan_btn = gtk4::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Rescan watched folders (Ctrl+R)")
        .build();

    let settings_btn = gtk4::Button::builder()
        .icon_name("preferences-system-symbolic")
        .tooltip_text("Settings (Ctrl+,)")
        .build();

    header_bar.pack_end(&settings_btn);
    header_bar.pack_end(&rescan_btn);
    header_bar.pack_end(&cancel_btn);
    header_bar.pack_end(&spinner);
    header_bar.pack_end(&search_toggle);
    header_bar.pack_end(&update_btn);

    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text("Filter repositories...")
        .width_chars(32)
        .build();
    let search_bar = gtk4::SearchBar::builder()
        .child(&search_entry)
        .show_close_button(true)
        .build();
    search_bar.connect_entry(&search_entry);
    search_toggle
        .bind_property("active", &search_bar, "search-mode-enabled")
        .bidirectional()
        .sync_create()
        .build();

    let low_disk_banner = adw::Banner::new("");
    low_disk_banner.set_button_label(Some("Configure"));
    low_disk_banner.set_revealed(false);

    let content_box = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    content_box.set_margin_top(16);
    content_box.set_margin_bottom(24);
    content_box.set_margin_start(16);
    content_box.set_margin_end(16);

    let clamp = adw::Clamp::builder()
        .maximum_size(920)
        .tightening_threshold(640)
        .child(&content_box)
        .build();

    let scroller = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    let center_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    center_box.append(&low_disk_banner);
    center_box.append(&scroller);

    let footer = gtk4::ActionBar::new();

    let summary_label = gtk4::Label::builder()
        .label("0 B selected")
        .css_classes(["heading", "numeric"])
        .build();
    let mode_btn = gtk4::Button::builder()
        .label("Move to Trash")
        .tooltip_text("Click to toggle between Move to Trash and Delete Permanently")
        .css_classes(["flat", "badge-muted"])
        .build();
    let disk_label = gtk4::Label::builder()
        .css_classes(["dim-label", "caption", "numeric"])
        .build();
    let schedule_label = gtk4::Label::builder()
        .css_classes(["dim-label", "caption"])
        .build();

    let footer_left = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    footer_left.append(&summary_label);
    footer_left.append(&mode_btn);
    footer_left.append(&disk_label);
    footer_left.append(&schedule_label);

    let open_trash_btn = gtk4::Button::builder()
        .label("Open Trash")
        .visible(false)
        .build();

    let clean_btn = gtk4::Button::builder()
        .label("Clean Selected")
        .sensitive(false)
        .css_classes(["suggested-action"])
        .build();

    footer.pack_start(&footer_left);
    footer.pack_end(&clean_btn);
    footer.pack_end(&open_trash_btn);

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header_bar);
    toolbar_view.add_top_bar(&search_bar);
    toolbar_view.set_content(Some(&center_box));
    toolbar_view.add_bottom_bar(&footer);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("MacClean")
        .default_width(960)
        .default_height(660)
        .width_request(720)
        .height_request(500)
        .content(&toolbar_view)
        .build();

    let ctrl = AppController {
        core,
        state,
        window: window.clone(),
        window_title,
        update_btn,
        rescan_btn,
        cancel_btn,
        spinner,
        search_bar,
        low_disk_banner,
        content_box,
        summary_label,
        mode_btn,
        disk_label,
        schedule_label,
        open_trash_btn,
        clean_btn,
        tx,
    };

    {
        let c = ctrl.clone();
        search_entry.connect_search_changed(move |entry| {
            c.state.borrow_mut().search_query = entry.text().to_string();
            c.refresh();
        });
    }
    {
        let c = ctrl.clone();
        ctrl.rescan_btn.connect_clicked(move |_| c.scan_now());
    }
    {
        let c = ctrl.clone();
        ctrl.cancel_btn.connect_clicked(move |_| c.cancel_active());
    }
    {
        let c = ctrl.clone();
        settings_btn.connect_clicked(move |_| settings::present_settings(&c));
    }
    {
        let c = ctrl.clone();
        ctrl.low_disk_banner
            .connect_button_clicked(move |_| settings::present_settings(&c));
    }
    {
        let c = ctrl.clone();
        ctrl.update_btn
            .connect_clicked(move |_| dialogs::present_update_dialog(&c));
    }
    {
        let c = ctrl.clone();
        ctrl.mode_btn.connect_clicked(move |_| {
            c.state.borrow_mut().toggle_clean_mode();
            c.persist_config(false);
            c.refresh();
        });
    }
    {
        let c = ctrl.clone();
        ctrl.open_trash_btn.connect_clicked(move |_| {
            let core = Arc::clone(&c.core);
            std::thread::spawn(move || {
                let _ = core.call("open_trash", json!({}));
            });
        });
    }
    {
        let c = ctrl.clone();
        ctrl.clean_btn
            .connect_clicked(move |_| dialogs::present_confirm_clean(&c));
    }
    {
        let core_close = Arc::clone(&ctrl.core);
        window.connect_close_request(move |_| {
            core_close.shutdown();
            glib::Propagation::Proceed
        });
    }

    install_shortcuts(app, &ctrl);

    {
        let c = ctrl.clone();
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let mut dirty = false;
            while let Ok(ev) = rx.try_recv() {
                c.handle_bg_event(ev);
                dirty = true;
            }
            if dirty {
                c.refresh();
            }
            glib::ControlFlow::Continue
        });
    }

    ctrl.refresh();
    window.present();
    ctrl.bootstrap();
}

fn install_shortcuts(app: &adw::Application, ctrl: &AppController) {
    let act_rescan = gio::SimpleAction::new("rescan", None);
    {
        let c = ctrl.clone();
        act_rescan.connect_activate(move |_, _| {
            let can = {
                let s = c.state.borrow();
                !s.is_scanning && !s.is_cleaning && !s.config.watched_folders.is_empty()
            };
            if can {
                c.scan_now();
            }
        });
    }
    app.add_action(&act_rescan);
    app.set_accels_for_action("app.rescan", &["<Primary>r"]);

    let act_search = gio::SimpleAction::new("search", None);
    {
        let c = ctrl.clone();
        act_search.connect_activate(move |_, _| {
            c.search_bar.set_search_mode(true);
        });
    }
    app.add_action(&act_search);
    app.set_accels_for_action("app.search", &["<Primary>f"]);

    let act_settings = gio::SimpleAction::new("settings", None);
    {
        let c = ctrl.clone();
        act_settings.connect_activate(move |_, _| {
            settings::present_settings(&c);
        });
    }
    app.add_action(&act_settings);
    app.set_accels_for_action("app.settings", &["<Primary>comma"]);
}

impl AppController {
    fn bootstrap(&self) {
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = core
                .call_decoded::<WorkerStatePayload>("get_state", json!({}))
                .map(|(state, _)| state);
            let _ = tx.send(BgEvent::BootstrapDone(res));
        });
    }

    pub fn persist_config(&self, sync_scheduler: bool) {
        let cfg = self.state.borrow().config.clone();
        let core = Arc::clone(&self.core);
        std::thread::spawn(move || {
            let _ = core.call(
                "save_config",
                json!({
                    "config": cfg,
                    "syncScheduler": sync_scheduler,
                }),
            );
        });
    }

    fn handle_bg_event(&self, event: BgEvent) {
        match event {
            BgEvent::BootstrapDone(res) => match res {
                Ok(payload) => {
                    let should_scan = !payload.config.watched_folders.is_empty();
                    let should_check = payload.should_auto_check_updates;
                    let is_nix = payload.install_channel == "nix";
                    self.state.borrow_mut().apply_worker_state(payload);
                    if is_nix {
                        let core = Arc::clone(&self.core);
                        let tx = self.tx.clone();
                        std::thread::spawn(move || {
                            if let Ok((info, _)) =
                                core.call_decoded::<NixUpdatePayload>("get_nix_update", json!({}))
                            {
                                let _ = tx.send(BgEvent::NixUpdateLoaded(info));
                            }
                        });
                    }
                    if should_scan {
                        self.scan_now();
                    }
                    if should_check {
                        self.check_for_updates(false);
                    }
                }
                Err(err) => {
                    self.state.borrow_mut().status_message = format!("Core error: {err}");
                }
            },
            BgEvent::ScanProgress(msg) | BgEvent::CleanProgress(msg) => {
                self.state.borrow_mut().status_message = msg;
            }
            BgEvent::ScanDone { result } => {
                let mut s = self.state.borrow_mut();
                s.is_scanning = false;
                match result {
                    Ok((payload, msg)) => {
                        s.disk_space = payload.disk_space;
                        if payload.cancelled {
                            s.status_message = "Scan cancelled".into();
                        } else {
                            s.repos = payload.repos;
                            s.system_items = payload.system_items;
                            s.status_message = msg;
                        }
                    }
                    Err(err) => {
                        s.status_message = format!("Scan failed: {err}");
                    }
                }
            }
            BgEvent::CleanDone { result } => {
                let should_rescan = {
                    let mut s = self.state.borrow_mut();
                    s.is_cleaning = false;
                    match result {
                        Ok((payload, msg)) => {
                            s.last_cleanup_trashed = payload.any_trashed;
                            s.status_message = msg;
                            true
                        }
                        Err(err) => {
                            s.status_message = format!("Cleanup failed: {err}");
                            false
                        }
                    }
                };
                if should_rescan {
                    self.scan_now();
                }
            }
            BgEvent::UpdateCheckDone { manual, result } => {
                let mut s = self.state.borrow_mut();
                match result {
                    Ok(payload) => {
                        if payload.status == "available"
                            && let Some(rel) = payload.release
                        {
                            s.update_status = UpdateStatus::Available(rel);
                        } else {
                            let ver = payload
                                .latest_version
                                .unwrap_or_else(|| s.app_version.clone());
                            s.update_status = UpdateStatus::UpToDate {
                                latest_version: ver,
                            };
                        }
                    }
                    Err(message) => {
                        if manual {
                            s.update_status = UpdateStatus::Error {
                                release: None,
                                message,
                            };
                        } else {
                            s.update_status = UpdateStatus::Idle;
                        }
                    }
                }
            }
            BgEvent::NixUpdateLoaded(info) => {
                self.state.borrow_mut().nix_update = Some(info);
            }
            BgEvent::ExcludeDone {
                repo_id,
                display_name,
                result,
            } => match result {
                Ok(()) => {
                    let mut s = self.state.borrow_mut();
                    s.repos.retain(|r| r.id != repo_id);
                    s.expanded_repo_ids.remove(&repo_id);
                    s.status_message = format!("Excluded {display_name} from cleanup");
                }
                Err(err) => {
                    let err_dialog =
                        adw::AlertDialog::new(Some("Couldn't add .noclean"), Some(&err));
                    err_dialog.add_response("ok", "OK");
                    err_dialog.present(Some(&self.window));
                }
            },
            BgEvent::TestNotificationDone(res) => {
                let mut s = self.state.borrow_mut();
                match res {
                    Ok(msg) => s.notification_feedback = Some((msg, false)),
                    Err(err) => s.notification_feedback = Some((err, true)),
                }
            }
        }
    }

    pub fn scan_now(&self) {
        {
            let mut s = self.state.borrow_mut();
            if s.is_scanning {
                return;
            }
            s.is_scanning = true;
            s.status_message = "Scanning repositories and caches...".into();
        }
        self.refresh();

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let result = core.call_decoded_progress::<WorkerScanPayload, _>(
                "scan",
                json!({}),
                move |data| {
                    if let Some(msg) = data.get("message").and_then(Value::as_str) {
                        let _ = tx_prog.send(BgEvent::ScanProgress(msg.to_string()));
                    }
                },
            );
            let _ = tx.send(BgEvent::ScanDone { result });
        });
    }

    pub fn cancel_active(&self) {
        self.state.borrow_mut().status_message = "Cancelling...".into();
        self.refresh();
        let core = Arc::clone(&self.core);
        std::thread::spawn(move || {
            let _ = core.call("cancel", json!({ "target": "active" }));
        });
    }

    pub fn clean_selected(&self) {
        let (artifacts, sys_ids, clean_mode) = {
            let mut s = self.state.borrow_mut();
            if s.is_cleaning || !s.has_selection() {
                return;
            }
            s.is_cleaning = true;
            s.last_cleanup_trashed = false;
            s.status_message = "Cleaning selected items...".into();

            let artifacts: Vec<Value> = s
                .filtered_repos()
                .into_iter()
                .flat_map(|r| r.artifacts.iter().filter(|a| a.is_selected))
                .map(|a| {
                    json!({
                        "path": a.path,
                        "relativePath": a.relative_path,
                        "sizeBytes": a.size_bytes,
                    })
                })
                .collect();
            let sys_ids: Vec<String> = s
                .system_items
                .iter()
                .filter(|i| i.is_available && i.is_selected)
                .map(|i| i.id.clone())
                .collect();
            (artifacts, sys_ids, s.config.clean_mode.clone())
        };
        self.refresh();

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let result = core.call_decoded_progress::<WorkerCleanPayload, _>(
                "clean",
                json!({
                    "artifacts": artifacts,
                    "systemIds": sys_ids,
                    "cleanMode": clean_mode,
                }),
                move |data| {
                    if let Some(msg) = data.get("message").and_then(Value::as_str) {
                        let _ = tx_prog.send(BgEvent::CleanProgress(msg.to_string()));
                    }
                },
            );
            let _ = tx.send(BgEvent::CleanDone { result });
        });
    }

    pub fn check_for_updates(&self, manual: bool) {
        {
            let mut s = self.state.borrow_mut();
            if matches!(s.update_status, UpdateStatus::Checking) {
                return;
            }
            if manual && s.config.updates.skipped_version.is_some() {
                s.config.updates.skipped_version = None;
            }
            s.update_status = UpdateStatus::Checking;
        }
        self.refresh();

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = core
                .call_decoded::<CheckUpdatesPayload>("check_updates", json!({ "manual": manual }))
                .map(|(p, _)| p);
            let _ = tx.send(BgEvent::UpdateCheckDone { manual, result });
        });
    }

    pub fn pick_watched_folder(&self, on_added: Option<Rc<dyn Fn()>>) {
        let dialog = gtk4::FileDialog::builder()
            .title("Add Watched Folder")
            .build();
        let ctrl = self.clone();
        dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(path) = file.path()
                && ctrl.state.borrow_mut().add_watched_folder(path)
            {
                ctrl.persist_config(false);
                if let Some(cb) = &on_added {
                    cb();
                }
                ctrl.scan_now();
            }
        });
    }

    pub fn refresh(&self) {
        let s = self.state.borrow();
        let home = s.home_dir.as_deref();

        self.window_title.set_subtitle(&s.status_message);
        let busy = s.is_scanning || s.is_cleaning;
        self.spinner.set_visible(busy);
        self.spinner.set_spinning(busy);
        self.cancel_btn.set_visible(busy);
        self.rescan_btn.set_visible(!busy);
        self.rescan_btn
            .set_sensitive(!s.config.watched_folders.is_empty());

        if s.should_show_header_update_button()
            && let Some(rel) = s.update_release()
        {
            self.update_btn
                .set_label(&format!("v{} available", rel.version));
            self.update_btn.set_visible(true);
        } else {
            self.update_btn.set_visible(false);
        }

        if s.is_disk_space_low() && !s.low_disk_banner_dismissed {
            let free = s
                .disk_space
                .map(|ds: DiskSpace| format_bytes(ds.available_bytes))
                .unwrap_or_default();
            let thresh = s.config.notifications.low_disk_threshold_gb;
            let reclaimable = s.total_reclaimable_stale_bytes();
            let msg = if reclaimable > 0 {
                format!(
                    "Low disk space: {free} free (below {thresh} GB). {} stale ready to clean.",
                    format_bytes(reclaimable)
                )
            } else {
                format!("Low disk space: {free} free (below {thresh} GB).")
            };
            self.low_disk_banner.set_title(&msg);
            self.low_disk_banner.set_revealed(true);
        } else {
            self.low_disk_banner.set_revealed(false);
        }

        let selected_count = s.selected_artifact_count() + s.selected_system_count();
        let selected_bytes = s.selected_bytes();
        let summary_text = if selected_count > 0 {
            format!(
                "{} selected ({} item{})",
                format_bytes(selected_bytes),
                selected_count,
                if selected_count == 1 { "" } else { "s" }
            )
        } else {
            format!("{} selected", format_bytes(0))
        };
        self.summary_label.set_label(&summary_text);

        self.mode_btn.set_label(s.config.clean_mode_display_name());
        if s.config.is_permanent() {
            self.mode_btn.remove_css_class("badge-muted");
            self.mode_btn.add_css_class("badge-amber");
            self.clean_btn.remove_css_class("suggested-action");
            self.clean_btn.add_css_class("destructive-action");
        } else {
            self.mode_btn.remove_css_class("badge-amber");
            self.mode_btn.add_css_class("badge-muted");
            self.clean_btn.remove_css_class("destructive-action");
            self.clean_btn.add_css_class("suggested-action");
        }

        if let Some(ds) = s.disk_space {
            let disk_text = if s.config.is_permanent() && selected_bytes > 0 {
                format!(
                    "{} -> {} free",
                    format_bytes(ds.available_bytes),
                    format_bytes(ds.available_bytes.saturating_add(selected_bytes))
                )
            } else {
                format!("{} free", format_bytes(ds.available_bytes))
            };
            self.disk_label.set_label(&disk_text);
            self.disk_label.set_visible(true);
        } else {
            self.disk_label.set_visible(false);
        }

        if let Some(hint) = s.schedule_hint() {
            self.schedule_label.set_label(&format!("· {hint}"));
            self.schedule_label.set_visible(true);
        } else {
            self.schedule_label.set_visible(false);
        }

        self.open_trash_btn
            .set_visible(s.last_cleanup_trashed && !s.is_cleaning);
        self.clean_btn.set_label(if s.is_cleaning {
            "Cleaning..."
        } else {
            "Clean Selected"
        });
        self.clean_btn
            .set_sensitive(s.has_selection() && !s.is_cleaning && !s.is_scanning);

        while let Some(child) = self.content_box.first_child() {
            self.content_box.remove(&child);
        }

        let filtered = s.filtered_repos();
        let filtered_total = s.filtered_repos_total_bytes();
        let sys_total = s.system_total_bytes();
        let available_sys = s.available_system_items();

        let root_group = adw::PreferencesGroup::new();
        let root_row = adw::ActionRow::builder()
            .title("All Cleanup Targets")
            .subtitle(&format!(
                "{} repositories · {} system tasks",
                filtered.len(),
                available_sys.len()
            ))
            .build();
        let root_cb = make_tri_checkbox(
            s.root_checkbox_state(),
            filtered.is_empty() && available_sys.is_empty(),
            {
                let c = self.clone();
                move || {
                    c.state.borrow_mut().toggle_all_targets();
                    c.refresh();
                }
            },
        );
        root_row.add_prefix(&root_cb);
        let root_total_lbl = gtk4::Label::builder()
            .label(format_bytes(filtered_total + sys_total))
            .css_classes(["heading", "numeric"])
            .build();
        root_row.add_suffix(&root_total_lbl);
        root_group.add(&root_row);
        self.content_box.append(&root_group);

        let repos_group = adw::PreferencesGroup::builder()
            .title(&format!("Repositories ({})", filtered.len()))
            .build();

        let repos_header_suffix = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        repos_header_suffix.set_valign(gtk4::Align::Center);

        let repos_cb = make_tri_checkbox(s.repositories_checkbox_state(), filtered.is_empty(), {
            let c = self.clone();
            move || {
                c.state.borrow_mut().toggle_all_filtered_repos();
                c.refresh();
            }
        });
        repos_header_suffix.append(&repos_cb);

        let stale_toggle = gtk4::ToggleButton::builder()
            .label(if s.config.show_stale_only {
                "Stale"
            } else {
                "All"
            })
            .active(s.config.show_stale_only)
            .tooltip_text("Toggle showing stale repositories only vs all repositories")
            .css_classes(["flat"])
            .build();
        {
            let c = self.clone();
            stale_toggle.connect_toggled(move |btn| {
                c.state.borrow_mut().config.show_stale_only = btn.is_active();
                c.persist_config(false);
                c.refresh();
            });
        }
        repos_header_suffix.append(&stale_toggle);

        let sort_btn = gtk4::Button::builder()
            .label(s.repo_sort.label())
            .tooltip_text("Cycle repository sort order (Largest / Oldest / Name)")
            .css_classes(["flat"])
            .build();
        {
            let c = self.clone();
            sort_btn.connect_clicked(move |_| {
                let next = c.state.borrow().repo_sort.next();
                c.state.borrow_mut().repo_sort = next;
                c.refresh();
            });
        }
        repos_header_suffix.append(&sort_btn);

        let expand_btn = gtk4::Button::builder()
            .label(if s.are_all_filtered_repos_expanded() {
                "Collapse"
            } else {
                "Expand"
            })
            .sensitive(!filtered.is_empty())
            .css_classes(["flat"])
            .build();
        {
            let c = self.clone();
            expand_btn.connect_clicked(move |_| {
                c.state.borrow_mut().toggle_expand_all_repos();
                c.refresh();
            });
        }
        repos_header_suffix.append(&expand_btn);

        let repos_total_lbl = gtk4::Label::builder()
            .label(format_bytes(filtered_total))
            .css_classes(["dim-label", "numeric"])
            .margin_start(6)
            .build();
        repos_header_suffix.append(&repos_total_lbl);

        repos_group.set_header_suffix(Some(&repos_header_suffix));

        if filtered.is_empty() {
            repos_group.add(&self.build_empty_repos_widget(&s));
        } else {
            for repo in &filtered {
                let is_expanded = s.expanded_repo_ids.contains(&repo.id);
                let row = self.build_repo_row(repo, home, is_expanded, busy);
                repos_group.add(&row);
            }
        }
        self.content_box.append(&repos_group);

        let sys_group = adw::PreferencesGroup::builder()
            .title(&format!(
                "System & Package Managers ({})",
                available_sys.len()
            ))
            .build();

        let sys_header_suffix = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        sys_header_suffix.set_valign(gtk4::Align::Center);
        let sys_cb = make_tri_checkbox(s.system_checkbox_state(), available_sys.is_empty(), {
            let c = self.clone();
            move || {
                c.state.borrow_mut().toggle_all_system_items();
                c.refresh();
            }
        });
        sys_header_suffix.append(&sys_cb);
        if sys_total > 0 {
            let lbl = gtk4::Label::builder()
                .label(format_bytes(sys_total))
                .css_classes(["dim-label", "numeric"])
                .build();
            sys_header_suffix.append(&lbl);
        }
        sys_group.set_header_suffix(Some(&sys_header_suffix));

        if available_sys.is_empty() {
            let empty_row = adw::ActionRow::builder()
                .title(if s.is_scanning {
                    "Checking package manager caches..."
                } else {
                    "No package manager caches or cleanup tools detected."
                })
                .build();
            sys_group.add(&empty_row);
        } else {
            for item in &available_sys {
                sys_group.add(&self.build_system_item_row(item));
            }
        }
        self.content_box.append(&sys_group);
    }

    fn build_repo_row(
        &self,
        repo: &WorkerRepo,
        home: Option<&str>,
        is_expanded: bool,
        busy: bool,
    ) -> adw::ExpanderRow {
        let total = repo.total_size_bytes();
        let selected = repo.selected_size_bytes();
        let has_stale = repo.has_stale_artifacts();

        let mut subtitle_parts = vec![abbreviate_home(&repo.parent_path, home)];
        let mut kinds = Vec::new();
        for art in &repo.artifacts {
            if !kinds.contains(&art.kind_display_name) {
                kinds.push(art.kind_display_name.clone());
            }
        }
        if !kinds.is_empty() {
            subtitle_parts.push(kinds.join(", "));
        }
        if repo.is_pinned {
            subtitle_parts.push("Pinned".into());
        }

        let expander = adw::ExpanderRow::builder()
            .title(&glib::markup_escape_text(&repo.display_name))
            .subtitle(&glib::markup_escape_text(&subtitle_parts.join(" · ")))
            .expanded(is_expanded)
            .build();

        let repo_id_expand = repo.id.clone();
        {
            let c = self.clone();
            expander.connect_expanded_notify(move |row| {
                let mut st = c.state.borrow_mut();
                if row.is_expanded() {
                    st.expanded_repo_ids.insert(repo_id_expand.clone());
                } else {
                    st.expanded_repo_ids.remove(&repo_id_expand);
                }
            });
        }

        let repo_id_cb = repo.id.clone();
        let cb = make_tri_checkbox(UiState::repo_checkbox_state(repo), false, {
            let c = self.clone();
            move || {
                c.state.borrow_mut().toggle_repo_selection(&repo_id_cb);
                c.refresh();
            }
        });
        expander.add_prefix(&cb);

        let age_lbl = gtk4::Label::builder()
            .label(format!("{}d ago", repo.days_since_activity))
            .valign(gtk4::Align::Center)
            .css_classes([if has_stale {
                "badge-amber"
            } else {
                "badge-muted"
            }])
            .build();
        expander.add_suffix(&age_lbl);

        let size_text = if selected > 0 && selected < total {
            format!("{} / {}", format_bytes(selected), format_bytes(total))
        } else {
            format_bytes(total)
        };
        let size_lbl = gtk4::Label::builder()
            .label(size_text)
            .valign(gtk4::Align::Center)
            .css_classes(["numeric"])
            .margin_start(6)
            .margin_end(4)
            .build();
        expander.add_suffix(&size_lbl);

        let exclude_btn = gtk4::Button::builder()
            .icon_name("view-conceal-symbolic")
            .tooltip_text("Never clean (add .noclean file)")
            .valign(gtk4::Align::Center)
            .sensitive(!busy)
            .css_classes(["flat", "circular"])
            .build();
        {
            let c = self.clone();
            let repo_id = repo.id.clone();
            let display_name = repo.display_name.clone();
            let root_path = repo.root_path.clone();
            exclude_btn.connect_clicked(move |_| {
                dialogs::present_exclude_confirm(
                    &c,
                    repo_id.clone(),
                    display_name.clone(),
                    root_path.clone(),
                );
            });
        }
        expander.add_suffix(&exclude_btn);

        let pin_btn = gtk4::ToggleButton::builder()
            .icon_name("view-pin-symbolic")
            .active(repo.is_pinned)
            .tooltip_text(if repo.is_pinned {
                "Unpin repo"
            } else {
                "Pin repo (never auto-select)"
            })
            .valign(gtk4::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        {
            let c = self.clone();
            let repo_id = repo.id.clone();
            pin_btn.connect_toggled(move |_| {
                c.state.borrow_mut().toggle_pin(&repo_id);
                c.persist_config(false);
                c.refresh();
            });
        }
        expander.add_suffix(&pin_btn);

        for art in &repo.artifacts {
            let mut art_sub = vec![art.kind_display_name.clone()];
            if !art.is_stale {
                art_sub.push("Recent".into());
            }
            if art.shared_clone_bytes > 0 {
                art_sub.push(format!("+{} cloned", format_bytes(art.shared_clone_bytes)));
            }

            let art_row = adw::ActionRow::builder()
                .title(&glib::markup_escape_text(&art.relative_path))
                .subtitle(&glib::markup_escape_text(&art_sub.join(" · ")))
                .activatable(true)
                .build();

            let art_cb = gtk4::CheckButton::builder()
                .active(art.is_selected)
                .valign(gtk4::Align::Center)
                .build();
            {
                let c = self.clone();
                let rid = repo.id.clone();
                let aid = art.id.clone();
                art_cb.connect_toggled(move |_| {
                    c.state.borrow_mut().toggle_artifact_selection(&rid, &aid);
                    c.refresh();
                });
            }
            art_row.add_prefix(&art_cb);
            art_row.set_activatable_widget(Some(&art_cb));

            let art_size = gtk4::Label::builder()
                .label(format_bytes(art.size_bytes))
                .valign(gtk4::Align::Center)
                .css_classes(["dim-label", "numeric"])
                .build();
            art_row.add_suffix(&art_size);

            let reveal_btn = gtk4::Button::builder()
                .icon_name("folder-open-symbolic")
                .tooltip_text("Reveal in File Manager")
                .valign(gtk4::Align::Center)
                .css_classes(["flat", "circular"])
                .build();
            let core_rev = Arc::clone(&self.core);
            let reveal_target = art.path.clone();
            reveal_btn.connect_clicked(move |_| {
                let core = Arc::clone(&core_rev);
                let p = reveal_target.clone();
                std::thread::spawn(move || {
                    let _ = core.call("reveal_path", json!({ "path": p }));
                });
            });
            art_row.add_suffix(&reveal_btn);

            expander.add_row(&art_row);
        }

        expander
    }

    fn build_system_item_row(&self, item: &WorkerSystemItem) -> adw::ActionRow {
        let subtitle = if !item.subtitle.is_empty()
            && !item.command_description.contains(item.subtitle.as_str())
        {
            format!("{} · {}", item.subtitle, item.command_description)
        } else {
            item.command_description.clone()
        };

        let row = adw::ActionRow::builder()
            .title(&glib::markup_escape_text(&item.title))
            .subtitle(&glib::markup_escape_text(&subtitle))
            .activatable(item.is_available)
            .build();

        let cb = gtk4::CheckButton::builder()
            .active(item.is_selected)
            .sensitive(item.is_available)
            .valign(gtk4::Align::Center)
            .build();
        {
            let c = self.clone();
            let id = item.id.clone();
            cb.connect_toggled(move |_| {
                c.state.borrow_mut().toggle_system_item(&id);
                c.refresh();
            });
        }
        row.add_prefix(&cb);
        row.set_activatable_widget(Some(&cb));

        if item.is_cli_task {
            let cli_badge = gtk4::Label::builder()
                .label("CLI")
                .valign(gtk4::Align::Center)
                .css_classes(["badge-amber"])
                .build();
            row.add_suffix(&cli_badge);
        }

        let size_lbl = gtk4::Label::builder()
            .label(
                item.estimated_size_bytes
                    .map(format_bytes)
                    .unwrap_or_else(|| "CLI task".into()),
            )
            .valign(gtk4::Align::Center)
            .css_classes(["numeric"])
            .build();
        row.add_suffix(&size_lbl);

        row
    }

    fn build_empty_repos_widget(&self, s: &UiState) -> gtk4::Widget {
        let (title, description) = if s.is_scanning {
            ("Scanning...", "Inspecting repositories and caches...")
        } else if s.config.watched_folders.is_empty() {
            (
                "Choose folders to scan",
                "Pick a parent folder containing your repositories to start.",
            )
        } else if !s.search_query.trim().is_empty() {
            (
                "No repositories match your filter",
                "Try clearing the search query.",
            )
        } else if s.config.show_stale_only && !s.repos.is_empty() {
            (
                "All repositories are active",
                "Switch to All to inspect recently active repositories.",
            )
        } else {
            (
                "No matching build artifacts found",
                "Try adding another watched folder or rescanning.",
            )
        };

        let status = adw::StatusPage::builder()
            .icon_name(if s.is_scanning {
                "system-search-symbolic"
            } else {
                "emblem-ok-symbolic"
            })
            .title(title)
            .description(description)
            .css_classes(["compact"])
            .build();

        if !s.is_scanning {
            let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
            actions.set_halign(gtk4::Align::Center);

            if s.config.watched_folders.is_empty() {
                let add_btn = gtk4::Button::builder()
                    .label("Add Folder...")
                    .css_classes(["suggested-action", "pill"])
                    .build();
                {
                    let c = self.clone();
                    add_btn.connect_clicked(move |_| c.pick_watched_folder(None));
                }
                actions.append(&add_btn);

                for folder in s.suggested_folders.iter().take(3) {
                    let btn = gtk4::Button::builder()
                        .label(format!(
                            "+ {}",
                            abbreviate_home(folder, s.home_dir.as_deref())
                        ))
                        .css_classes(["pill"])
                        .build();
                    let c = self.clone();
                    let path = PathBuf::from(folder);
                    btn.connect_clicked(move |_| {
                        if c.state.borrow_mut().add_watched_folder(path.clone()) {
                            c.persist_config(false);
                            c.scan_now();
                        }
                    });
                    actions.append(&btn);
                }
                status.set_child(Some(&actions));
            } else if !s.search_query.trim().is_empty() {
                let btn = gtk4::Button::builder()
                    .label("Clear filter")
                    .css_classes(["pill"])
                    .build();
                let c = self.clone();
                btn.connect_clicked(move |_| {
                    c.state.borrow_mut().search_query.clear();
                    c.search_bar.set_search_mode(false);
                    c.refresh();
                });
                actions.append(&btn);
                status.set_child(Some(&actions));
            } else if s.config.show_stale_only && !s.repos.is_empty() {
                let btn = gtk4::Button::builder()
                    .label(format!("Show all repositories ({})", s.repos.len()))
                    .css_classes(["pill"])
                    .build();
                let c = self.clone();
                btn.connect_clicked(move |_| {
                    c.state.borrow_mut().config.show_stale_only = false;
                    c.persist_config(false);
                    c.refresh();
                });
                actions.append(&btn);
                status.set_child(Some(&actions));
            }
        }

        status.upcast()
    }
}

fn make_tri_checkbox<F: Fn() + 'static>(
    state: TriState,
    disabled: bool,
    on_toggle: F,
) -> gtk4::CheckButton {
    let cb = gtk4::CheckButton::builder()
        .active(state == TriState::Checked)
        .inconsistent(state == TriState::Indeterminate)
        .sensitive(!disabled)
        .valign(gtk4::Align::Center)
        .build();
    cb.connect_toggled(move |_| {
        on_toggle();
    });
    cb
}
