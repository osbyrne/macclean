#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rune::{App, AppSpec, ColorScheme, MacWindowOptions};

use macclean::core::updater::InstallChannel;
use macclean::ui::state::{ActiveModal, AppState};
use macclean::ui::view::{handle_key, view};

fn scene_demo(s: &mut AppState) {
    s.apply_demo_scene();
}

fn scene_settings(s: &mut AppState) {
    s.apply_demo_scene();
    s.active_modal = Some(ActiveModal::Settings);
}

fn scene_confirm(s: &mut AppState) {
    s.apply_demo_scene();
    s.active_modal = Some(ActiveModal::ConfirmClean);
}

fn scene_update(s: &mut AppState) {
    s.apply_demo_update_scene(InstallChannel::MacOsApp);
}

fn scene_update_nix(s: &mut AppState) {
    s.apply_demo_update_scene(InstallChannel::Nix);
}

fn main() {
    if let Some(code) = macclean::core::cli::try_run_cli() {
        std::process::exit(code);
    }

    rune::set_app_id("com.osbyrne.MacClean");

    let spec = AppSpec::<AppState> {
        min_size: Some((760.0, 520.0)),
        scenes: &[
            ("demo", scene_demo),
            ("settings", scene_settings),
            ("confirm", scene_confirm),
            ("update", scene_update),
            ("update-nix", scene_update_nix),
        ],
        on_key: Some(handle_key),
        ..AppSpec::new("MacClean", (960.0, 640.0), AppState::default, view)
    };

    let app = App::new(spec)
        .color_scheme(ColorScheme::System)
        .macos_window(MacWindowOptions::default());

    let handle = app.handle();
    let ready_handle = handle.clone();
    app.init(move || AppState {
        app_handle: Some(handle),
        ..AppState::default()
    })
    .on_ready(move |_| {
        if rune::is_headless() {
            return;
        }
        ready_handle.update(|s, _| {
            if !s.has_initial_scan && !s.config.watched_folders.is_empty() {
                s.scan_now();
            }
            s.maybe_check_for_updates_on_startup();
        });
    })
    .run();
}
