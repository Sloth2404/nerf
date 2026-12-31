mod commands;
mod ipc;
mod selection;

use std::sync::Arc;

use nerf_core::{CoreOptions, NerfCore};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::MacosLauncher;
use tracing_subscriber::EnvFilter;

use crate::commands::{AppState, EVENT_ENGINE_CHANGED};

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new("nerf_core=info,nerf_desktop_lib=info,tauri=warn,wry=warn")
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .try_init();
}

fn default_device_name() -> String {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "Nerf Device".to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let handle = app.handle();
            let options = CoreOptions {
                app_data_dir: handle.path().app_data_dir()?,
                default_download_dir: handle.path().download_dir()?.join("Nerf"),
                default_device_name: default_device_name(),
            };

            let core = Arc::new(tauri::async_runtime::block_on(NerfCore::initialize(
                options,
            ))?);
            let snapshot = core.engine_snapshot();
            tracing::info!(
                device_id = %core.identity_summary().device_id,
                data_dir = %core.data_dir().display(),
                listen_port = snapshot.listen_port,
                discovery = snapshot.discovery_enabled,
                "Nerf Stage 6 core initialized"
            );

            // Forward coalesced engine snapshots to the webview. Progress is
            // already throttled in the core; this task only relays latest state.
            let mut engine_rx = core.subscribe_engine();
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while engine_rx.changed().await.is_ok() {
                    let snapshot = engine_rx.borrow_and_update().clone();
                    if let Err(err) = app_handle.emit(EVENT_ENGINE_CHANGED, &snapshot) {
                        tracing::debug!(error = %err, "Could not emit engine snapshot");
                    }
                }
            });

            app.manage(AppState { core });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::update_settings,
            commands::set_launch_at_startup,
            commands::open_download_folder,
            commands::open_data_folder,
            commands::inspect_paths,
            commands::send_files,
            commands::respond_to_request,
            commands::cancel_transfer,
            commands::pause_transfer,
            commands::resume_transfer,
            commands::retry_transfer,
            commands::discard_partial,
            commands::create_pairing_invite,
            commands::cancel_pairing_invite,
            commands::pair_with_device,
            commands::remove_trusted_device,
            commands::create_internet_invite,
            commands::create_internet_resume_invite,
            commands::accept_internet_invite,
            commands::complete_internet_invite,
            commands::cancel_internet_invite,
            commands::check_for_update,
            commands::install_update,
            commands::open_history_location,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Nerf");
}
