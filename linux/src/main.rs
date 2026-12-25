#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod core_client;
mod models;
mod state;

#[cfg(target_os = "linux")]
mod app;
#[cfg(target_os = "linux")]
mod dialogs;
#[cfg(target_os = "linux")]
mod settings;

fn main() {
    if let Some(code) = core_client::try_passthrough_cli() {
        std::process::exit(code);
    }

    #[cfg(target_os = "linux")]
    {
        app::run();
    }

    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("macclean-linux GTK4 + libadwaita UI is only available on Linux.");
        std::process::exit(1);
    }
}
