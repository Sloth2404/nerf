use std::sync::Arc;
use std::time::{Duration, Instant};

use nerf_core::{
    AppSettings, InternetInviteView, NerfCore, PairingInviteView, SettingsPatch, TransferView,
    TrustedDevice,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt as _;
use url::Url;

use crate::ipc::{DesktopBootstrap, DesktopRuntime, IpcError};
use crate::selection::{self, SelectedItem};

pub const EVENT_SETTINGS_CHANGED: &str = "nerf:settings-changed";
pub const EVENT_ENGINE_CHANGED: &str = "nerf:engine-changed";
pub const EVENT_UPDATE_PROGRESS: &str = "nerf:update-progress";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub version: String,
    pub notes: Option<String>,
    pub date_unix: Option<i64>,
    pub feed_url: String,
}

async fn configured_feed_url(state: &State<'_, AppState>) -> Result<String, IpcError> {
    let settings = state.core.settings().await;
    settings.updates.feed_url.ok_or_else(|| {
        IpcError::new(
            "update",
            "No update feed is configured. Add your Nerf feed URL under Settings → Updates first.",
        )
    })
}

fn build_updater(
    app: &AppHandle,
    feed_url: &str,
) -> Result<tauri_plugin_updater::Updater, IpcError> {
    let url = Url::parse(feed_url)
        .map_err(|_| IpcError::new("update", "The update feed URL isn't valid."))?;
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|err| IpcError::new("update", format!("Couldn't configure the updater: {err}")))?
        .build()
        .map_err(|err| {
            IpcError::new("update", format!("Couldn't initialize the updater: {err}"))
        })?;
    Ok(updater)
}

/// Checks the configured static update feed for a newer signed release.
#[tauri::command]
pub async fn check_for_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<UpdateInfo>, IpcError> {
    let feed_url = configured_feed_url(&state).await?;
    let updater = build_updater(&app, &feed_url)?;
    let update = updater
        .check()
        .await
        .map_err(|err| IpcError::new("update", format!("Couldn't check the update feed: {err}")))?;
    Ok(update.map(|update| UpdateInfo {
        current_version: update.current_version.clone(),
        version: update.version.clone(),
        notes: update.body.clone(),
        date_unix: update.date.map(|date| date.unix_timestamp()),
        feed_url: feed_url.clone(),
    }))
}

/// Downloads the newest release from the configured feed, verifies its
/// Ed25519/minisign signature, and hands it to the platform installer. On
/// Windows the updater launches the NSIS installer and exits this process; the
/// installer restarts Nerf in the updated version.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    let feed_url = configured_feed_url(&state).await?;
    let updater = build_updater(&app, &feed_url)?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|err| IpcError::new("update", format!("Couldn't check the update feed: {err}")))?
    else {
        return Err(IpcError::new(
            "update",
            "Nerf is already running the latest version available on this feed.",
        ));
    };
    let progress_app = app.clone();
    let mut last_emit: Option<Instant> = None;
    update
        .download_and_install(
            move |downloaded, total| {
                let now = Instant::now();
                let should_emit = last_emit
                    .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(120));
                if should_emit || total.is_some_and(|total| downloaded as u64 >= total) {
                    last_emit = Some(now);
                    let _ = progress_app.emit(
                        EVENT_UPDATE_PROGRESS,
                        UpdateProgress {
                            downloaded: downloaded as u64,
                            total,
                        },
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|err| {
            IpcError::new("update", format!("The update couldn't be installed: {err}"))
        })?;
    Ok(())
}

pub struct AppState {
    pub core: Arc<NerfCore>,
}

/// Returns everything the shell needs for its first frame, including the
/// real Windows autostart state.
#[tauri::command]
pub async fn bootstrap(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DesktopBootstrap, IpcError> {
    let core = state.core.clone();
    let payload = core.bootstrap().await;

    let launch_at_startup = match app.autolaunch().is_enabled() {
        Ok(enabled) => enabled,
        Err(err) => {
            tracing::warn!(error = %err, "Could not read launch-at-startup state");
            false
        }
    };

    Ok(DesktopBootstrap {
        core: payload,
        runtime: DesktopRuntime {
            launch_at_startup,
            data_dir: core.data_dir().to_string_lossy().into_owned(),
        },
    })
}

/// Validates, persists, and broadcasts a settings change.
#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<AppSettings, IpcError> {
    let core = state.core.clone();
    let settings = core.update_settings(patch).await.map_err(IpcError::from)?;

    if let Err(err) = app.emit(EVENT_SETTINGS_CHANGED, &settings) {
        tracing::warn!(error = %err, "Could not broadcast settings change");
    }
    Ok(settings)
}

/// Enables or disables Nerf's per-user Windows sign-in entry and returns the
/// actual state reported by the OS.
#[tauri::command]
pub fn set_launch_at_startup(app: AppHandle, enabled: bool) -> Result<bool, IpcError> {
    let autolaunch = app.autolaunch();
    let outcome = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    outcome.map_err(|err| {
        tracing::warn!(error = %err, enabled, "Could not update launch-at-startup entry");
        IpcError::new(
            "startup",
            format!("Windows couldn't update Nerf's startup entry: {err}"),
        )
    })?;
    autolaunch.is_enabled().map_err(|err| {
        IpcError::new(
            "startup",
            format!("Windows couldn't confirm Nerf's startup state: {err}"),
        )
    })
}

#[tauri::command]
pub async fn open_download_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), IpcError> {
    let core = state.core.clone();
    let path = core.settings().await.download_dir;
    std::fs::create_dir_all(&path).map_err(|err| {
        IpcError::new(
            "storage",
            format!("Nerf couldn't open the download folder: {err}"),
        )
    })?;
    open_folder(&app, &path)
}

#[tauri::command]
pub async fn open_data_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), IpcError> {
    let core = state.core.clone();
    let path = core.data_dir().to_path_buf();
    open_folder(&app, &path)
}

fn open_folder(app: &AppHandle, path: &std::path::Path) -> Result<(), IpcError> {
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|err| {
            tracing::warn!(error = %err, path = %path.display(), "Could not open folder");
            IpcError::new(
                "opener",
                format!("Windows couldn't open that folder: {err}"),
            )
        })
}

/// Starts a direct LAN transfer to a discovered device. The manifest is
/// validated before this returns; progress arrives via `nerf:engine-changed`.
#[tauri::command]
pub async fn send_files(
    state: State<'_, AppState>,
    device_id: String,
    paths: Vec<String>,
) -> Result<TransferView, IpcError> {
    let core = state.core.clone();
    core.send_files(device_id, paths)
        .await
        .map_err(IpcError::from)
}

/// Approves or declines an incoming request. Unknown senders are never
/// accepted without this explicit user decision.
#[tauri::command]
pub fn respond_to_request(
    state: State<'_, AppState>,
    request_id: String,
    accept: bool,
) -> Result<(), IpcError> {
    state
        .core
        .respond_to_request(&request_id, accept)
        .map_err(IpcError::from)
}

/// Requests cancellation of a connecting or transferring item.
#[tauri::command]
pub fn cancel_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), IpcError> {
    state
        .core
        .cancel_transfer(&transfer_id)
        .map_err(IpcError::from)
}

/// Pauses an active transfer between complete frames on both devices.
#[tauri::command]
pub fn pause_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), IpcError> {
    state
        .core
        .pause_transfer(&transfer_id)
        .map_err(IpcError::from)
}

/// Resumes a transfer this device paused.
#[tauri::command]
pub fn resume_transfer(state: State<'_, AppState>, transfer_id: String) -> Result<(), IpcError> {
    state
        .core
        .resume_transfer(&transfer_id)
        .map_err(IpcError::from)
}

/// Retries an interrupted outgoing transfer from the receiver's verified chunks.
#[tauri::command]
pub async fn retry_transfer(
    state: State<'_, AppState>,
    transfer_id: String,
) -> Result<TransferView, IpcError> {
    let core = state.core.clone();
    core.retry_transfer(&transfer_id)
        .await
        .map_err(IpcError::from)
}

/// Removes partial files kept for a failed incoming transfer.
#[tauri::command]
pub async fn discard_partial(
    state: State<'_, AppState>,
    transfer_id: String,
) -> Result<(), IpcError> {
    let core = state.core.clone();
    core.discard_partial(&transfer_id)
        .await
        .map_err(IpcError::from)
}

/// Creates a one-time pairing invite (8-character code and QR URI).
#[tauri::command]
pub async fn create_pairing_invite(
    state: State<'_, AppState>,
) -> Result<PairingInviteView, IpcError> {
    let core = state.core.clone();
    core.create_pairing_invite().await.map_err(IpcError::from)
}

#[tauri::command]
pub fn cancel_pairing_invite(state: State<'_, AppState>) -> Result<(), IpcError> {
    state.core.cancel_pairing_invite().map_err(IpcError::from)
}

/// Pairs with a nearby device that is showing a matching pairing code.
#[tauri::command]
pub async fn pair_with_device(
    state: State<'_, AppState>,
    device_id: String,
    code: String,
) -> Result<TrustedDevice, IpcError> {
    let core = state.core.clone();
    core.pair_with_device(&device_id, &code)
        .await
        .map_err(IpcError::from)
}

#[tauri::command]
pub async fn remove_trusted_device(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<(), IpcError> {
    let core = state.core.clone();
    core.remove_trusted_device(&device_id)
        .await
        .map_err(IpcError::from)
}

/// Validates files and returns a metadata-only internet invitation code.
#[tauri::command]
pub async fn create_internet_invite(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<InternetInviteView, IpcError> {
    let core = state.core.clone();
    core.create_internet_invite(paths)
        .await
        .map_err(IpcError::from)
}

/// Creates a new invitation that resumes a failed internet send.
#[tauri::command]
pub async fn create_internet_resume_invite(
    state: State<'_, AppState>,
    transfer_id: String,
) -> Result<InternetInviteView, IpcError> {
    let core = state.core.clone();
    core.create_internet_resume_invite(&transfer_id)
        .await
        .map_err(IpcError::from)
}

/// Accepts an invitation on the receiving PC and returns the response code.
#[tauri::command]
pub async fn accept_internet_invite(
    state: State<'_, AppState>,
    code: String,
) -> Result<InternetInviteView, IpcError> {
    let core = state.core.clone();
    core.accept_internet_invite(code)
        .await
        .map_err(IpcError::from)
}

/// Applies the receiving PC's response code and starts the direct P2P send.
#[tauri::command]
pub async fn complete_internet_invite(
    state: State<'_, AppState>,
    response_code: String,
) -> Result<TransferView, IpcError> {
    let core = state.core.clone();
    core.complete_internet_invite(response_code)
        .await
        .map_err(IpcError::from)
}

#[tauri::command]
pub fn cancel_internet_invite(state: State<'_, AppState>) -> Result<(), IpcError> {
    state.core.cancel_internet_invite().map_err(IpcError::from)
}

/// Opens the local destination folder of a completed received transfer. The
/// path comes from Nerf's own history store, never from a frontend argument.
#[tauri::command]
pub fn open_history_location(
    app: AppHandle,
    state: State<'_, AppState>,
    record_id: String,
) -> Result<(), IpcError> {
    let snapshot = state.core.engine_snapshot();
    let record = snapshot
        .history
        .iter()
        .find(|record| record.id == record_id)
        .ok_or_else(|| IpcError::new("history", "That transfer is no longer in history."))?;
    let folder = record.save_dir.as_deref().ok_or_else(|| {
        IpcError::new(
            "history",
            "That transfer wasn't received into a local folder.",
        )
    })?;
    let path = std::path::PathBuf::from(folder);
    if !path.is_dir() {
        return Err(IpcError::new(
            "history",
            "That folder is no longer available on this PC.",
        ));
    }
    open_folder(&app, &path)
}

/// Reads metadata for files/folders chosen in the Send screen, off the UI
/// thread so large selections do not stall the webview.
#[tauri::command]
pub async fn inspect_paths(paths: Vec<String>) -> Result<Vec<SelectedItem>, IpcError> {
    let result =
        tauri::async_runtime::spawn_blocking(move || selection::inspect_paths_blocking(&paths))
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "inspect_paths worker failed");
                IpcError::new(
                    "internal",
                    "Nerf couldn't read those items. Please try again.",
                )
            })?;

    result.map_err(|err| IpcError::new("selection", err.to_string()))
}
