use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::RwLock;

use crate::configuration::{
    AppSettings, ConfigStore, SettingsPatch, normalize_device_name, normalize_update_feed_url,
    validate_download_dir,
};
use crate::device_identity::{DeviceIdentity, IdentitySummary};
use crate::error::{CoreError, CoreResult};
use crate::models::{
    APP_NAME, AppInfo, BootstrapPayload, CoreCapabilities, EngineSnapshot, InternetInviteView,
    PairingInviteView, TransferView, TrustedDevice,
};
use crate::network::NetworkEngine;
use crate::secure_store::{SecretStore, platform_secret_store};
use crate::storage::unix_time_ms;

/// Paths and defaults supplied by the platform shell at startup, so the core
/// itself never depends on desktop-only path APIs.
#[derive(Clone, Debug)]
pub struct CoreOptions {
    /// Private application data directory (settings, encrypted identity).
    pub app_data_dir: PathBuf,
    /// Default folder for received files.
    pub default_download_dir: PathBuf,
    /// Friendly default device name (for example the Windows computer name).
    pub default_device_name: String,
}

/// Shared, UI-agnostic entry point to Nerf's engine.
///
/// Stage 2 owns settings, device identity, LAN discovery, authenticated direct
/// connections, transfer state, and local history. Platform shells only call
/// this boundary and subscribe to snapshots.
pub struct NerfCore {
    settings: Arc<RwLock<AppSettings>>,
    config_store: ConfigStore,
    identity: Arc<DeviceIdentity>,
    network: Arc<NetworkEngine>,
    app_data_dir: PathBuf,
}

impl NerfCore {
    /// Initializes the core using the current platform's protected secret
    /// store (Windows DPAPI today; Android Keystore adapter later).
    pub async fn initialize(options: CoreOptions) -> CoreResult<Self> {
        let store = platform_secret_store(&options.app_data_dir.join("security"))?;
        Self::initialize_with_store(options, store).await
    }

    /// Initializes the core with an injected `SecretStore`.
    ///
    /// Platform shells and tests use this to supply their own protected store;
    /// the rest of the identity logic is identical everywhere.
    pub async fn initialize_with_store(
        options: CoreOptions,
        secret_store: Arc<dyn SecretStore>,
    ) -> CoreResult<Self> {
        tokio::fs::create_dir_all(&options.app_data_dir)
            .await
            .map_err(|err| CoreError::io(&options.app_data_dir, err))?;

        let default_name = normalize_device_name(&options.default_device_name)
            .unwrap_or_else(|_| "Nerf Device".to_string());
        let default_download_dir = absolutize(&options.default_download_dir)?;
        let defaults = AppSettings::new(default_name, default_download_dir);

        let config_store = ConfigStore::new(options.app_data_dir.join("config.json"));
        let settings = config_store.load_or_create(defaults).await?;

        let now = unix_time_ms();
        let identity = tokio::task::spawn_blocking(move || {
            DeviceIdentity::load_or_create(secret_store.as_ref(), now)
        })
        .await
        .map_err(|err| CoreError::Task(err.to_string()))??;

        let settings = Arc::new(RwLock::new(settings));
        let identity = Arc::new(identity);
        let network = NetworkEngine::start(
            identity.clone(),
            settings.clone(),
            options.app_data_dir.clone(),
        )
        .await?;

        Ok(Self {
            settings,
            config_store,
            identity,
            network,
            app_data_dir: options.app_data_dir,
        })
    }

    /// Returns the complete state a shell needs to render its first frame.
    pub async fn bootstrap(&self) -> BootstrapPayload {
        let settings = self.settings.read().await.clone();
        BootstrapPayload {
            app: self.app_info(),
            identity: self.identity_summary(),
            settings,
            capabilities: CoreCapabilities::stage_six(),
            engine: self.network.snapshot(),
        }
    }

    pub fn app_info(&self) -> AppInfo {
        AppInfo {
            name: APP_NAME.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            stage: 6,
            stage_name: "Updates & Android".to_string(),
            platform: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
        }
    }

    /// Creates a receiver that is notified whenever engine state changes.
    pub fn subscribe_engine(&self) -> tokio::sync::watch::Receiver<EngineSnapshot> {
        self.network.subscribe()
    }

    pub fn engine_snapshot(&self) -> EngineSnapshot {
        self.network.snapshot()
    }

    /// Stages a real send to a device currently visible via mDNS. Returns the
    /// new transfer row immediately; progress and completion arrive through
    /// the engine snapshot stream.
    pub async fn send_files(
        &self,
        device_id: String,
        paths: Vec<String>,
    ) -> CoreResult<TransferView> {
        self.network.send_files(device_id, paths).await
    }

    /// Approves or declines an incoming transfer request. Unknown senders are
    /// never accepted automatically.
    pub fn respond_to_request(&self, request_id: &str, accept: bool) -> CoreResult<()> {
        self.network.respond_to_request(request_id, accept)
    }

    /// Requests cancellation of an in-progress or paused send or receive.
    pub fn cancel_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        self.network.cancel_transfer(transfer_id)
    }

    pub fn pause_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        self.network.pause_transfer(transfer_id)
    }

    pub fn resume_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        self.network.resume_transfer(transfer_id)
    }

    /// Retries a failed outgoing transfer from the receiver's last verified
    /// chunk. Requires the receiver's resumable workspace or falls back to a
    /// fresh approval when none exists.
    pub async fn retry_transfer(&self, transfer_id: &str) -> CoreResult<TransferView> {
        self.network.retry_transfer(transfer_id).await
    }

    /// Discards partial files held by a failed incoming transfer.
    pub async fn discard_partial(&self, transfer_id: &str) -> CoreResult<()> {
        self.network.discard_partial(transfer_id).await
    }

    pub async fn create_pairing_invite(&self) -> CoreResult<PairingInviteView> {
        self.network.create_pairing_invite().await
    }

    pub fn cancel_pairing_invite(&self) -> CoreResult<()> {
        self.network.cancel_pairing_invite()
    }

    pub async fn pair_with_device(&self, device_id: &str, code: &str) -> CoreResult<TrustedDevice> {
        self.network.pair_with_device(device_id, code).await
    }

    pub async fn remove_trusted_device(&self, device_id: &str) -> CoreResult<()> {
        self.network.remove_trusted_device(device_id).await
    }

    /// Validates and stages `paths`, then returns a metadata-only internet
    /// invitation code. The transfer starts only after the other device's
    /// response code is applied with [`Self::complete_internet_invite`].
    pub async fn create_internet_invite(
        &self,
        paths: Vec<String>,
    ) -> CoreResult<InternetInviteView> {
        self.network.create_internet_invite(paths).await
    }

    /// Creates a fresh internet invitation that resumes a failed internet send
    /// from the receiver's last verified chunk (same request ID and manifest).
    pub async fn create_internet_resume_invite(
        &self,
        transfer_id: &str,
    ) -> CoreResult<InternetInviteView> {
        self.network
            .create_internet_resume_invite(transfer_id)
            .await
    }

    /// Accepts an invitation code on the receiving device and starts a
    /// hole-punching listener. Returns the response code to paste back on the
    /// inviting device.
    pub async fn accept_internet_invite(
        &self,
        invitation_code: String,
    ) -> CoreResult<InternetInviteView> {
        self.network.accept_internet_invite(invitation_code).await
    }

    /// Applies the other device's response code and starts the direct transfer.
    pub async fn complete_internet_invite(
        &self,
        response_code: String,
    ) -> CoreResult<TransferView> {
        self.network.complete_internet_invite(response_code).await
    }

    /// Cancels a pending internet invitation or join wait.
    pub fn cancel_internet_invite(&self) -> CoreResult<()> {
        self.network.cancel_internet_invite()
    }

    /// Stops discovery/listeners and background tasks. Used on app exit and in
    /// integration tests that start multiple cores in one process.
    pub async fn shutdown(&self) {
        self.network.shutdown().await;
    }

    pub fn identity_summary(&self) -> IdentitySummary {
        self.identity.summary().clone()
    }

    pub async fn settings(&self) -> AppSettings {
        self.settings.read().await.clone()
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.app_data_dir
    }

    /// Applies a partial settings update atomically: validate, persist, then
    /// publish in memory. On any failure the previous settings remain active.
    pub async fn update_settings(&self, patch: SettingsPatch) -> CoreResult<AppSettings> {
        let mut guard = self.settings.write().await;
        let current = guard.clone();
        let mut candidate = current.clone();

        if let Some(raw_name) = patch.device_name.as_deref() {
            candidate.device_name = normalize_device_name(raw_name)?;
        }

        if let Some(path) = patch.download_dir.as_ref() {
            let path = path.clone();
            candidate.download_dir =
                tokio::task::spawn_blocking(move || validate_download_dir(&path))
                    .await
                    .map_err(|err| CoreError::Task(err.to_string()))??;
        }

        if let Some(appearance) = patch.appearance {
            if let Some(theme) = appearance.theme {
                candidate.appearance.theme = theme;
            }
            if let Some(accent) = appearance.accent {
                candidate.appearance.accent = accent;
            }
            if let Some(reduce_motion) = appearance.reduce_motion {
                candidate.appearance.reduce_motion = reduce_motion;
            }
        }

        if let Some(network) = patch.network {
            if let Some(discovery_enabled) = network.discovery_enabled {
                candidate.network.discovery_enabled = discovery_enabled;
            }
            if let Some(tcp_fallback) = network.tcp_fallback {
                candidate.network.tcp_fallback = tcp_fallback;
            }
        }

        if let Some(updates) = patch.updates {
            if let Some(raw) = updates.feed_url.as_deref() {
                candidate.updates.feed_url = normalize_update_feed_url(raw)?;
            }
        }

        if candidate == current {
            return Ok(current);
        }

        self.config_store.save(&candidate).await?;
        *guard = candidate.clone();
        self.network.apply_settings(&candidate).await;
        Ok(candidate)
    }
}

fn absolutize(path: &std::path::Path) -> CoreResult<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|err| {
        CoreError::Validation(format!("Couldn't resolve the default folder: {err}"))
    })?;
    Ok(cwd.join(path))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use crate::configuration::{Accent, AppearancePatch, Theme};
    use crate::secure_store::SecretStoreError;

    use super::*;

    #[derive(Default)]
    struct MemorySecretStore {
        entries: Mutex<HashMap<String, Vec<u8>>>,
    }

    impl SecretStore for MemorySecretStore {
        fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
            self.entries
                .lock()
                .unwrap()
                .insert(label.to_string(), secret.to_vec());
            Ok(())
        }

        fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            Ok(self.entries.lock().unwrap().get(label).cloned())
        }

        fn delete(&self, label: &str) -> Result<(), SecretStoreError> {
            self.entries.lock().unwrap().remove(label);
            Ok(())
        }
    }

    fn options(dir: &std::path::Path) -> CoreOptions {
        CoreOptions {
            app_data_dir: dir.join("data"),
            default_download_dir: dir.join("Downloads").join("Nerf"),
            default_device_name: "  Studio   PC  ".into(),
        }
    }

    async fn core_in(dir: &std::path::Path) -> NerfCore {
        NerfCore::initialize_with_store(options(dir), Arc::new(MemorySecretStore::default()))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn bootstrap_reports_truthful_stage_six_state() {
        let dir = tempfile::tempdir().unwrap();
        let core = core_in(dir.path()).await;
        let payload = core.bootstrap().await;

        assert_eq!(payload.app.name, "Nerf");
        assert_eq!(payload.app.stage, 6);
        assert_eq!(payload.app.stage_name, "Updates & Android");
        assert_eq!(payload.settings.device_name, "Studio PC");
        assert_eq!(
            payload.settings.download_dir,
            dir.path().join("Downloads").join("Nerf")
        );
        assert!(payload.settings.network.discovery_enabled);
        assert!(payload.settings.network.tcp_fallback);
        assert_eq!(payload.identity, core.identity_summary());
        assert_eq!(payload.capabilities, CoreCapabilities::stage_six());
        assert!(payload.capabilities.nearby_discovery);
        assert!(payload.capabilities.lan_transfer);
        assert!(payload.capabilities.internet_p2p);
        assert!(payload.engine.listen_port >= 47474);
        assert!(payload.engine.discovery_enabled);
        assert!(payload.engine.transfers.is_empty());
        core.shutdown().await;
    }

    #[tokio::test]
    async fn settings_patch_persists_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let core = core_in(dir.path()).await;

        let custom_downloads = dir.path().join("Inbox");
        let updated = core
            .update_settings(SettingsPatch {
                device_name: Some("  Kshitij's   PC ".into()),
                download_dir: Some(custom_downloads.clone()),
                appearance: Some(AppearancePatch {
                    theme: Some(Theme::Dark),
                    accent: Some(Accent::Violet),
                    reduce_motion: Some(true),
                }),
                network: Some(crate::configuration::NetworkPatch {
                    discovery_enabled: Some(false),
                    tcp_fallback: Some(false),
                }),
                updates: Some(crate::configuration::UpdatePatch {
                    feed_url: Some("https://updates.example.test/nerf/latest.json".into()),
                }),
            })
            .await
            .unwrap();

        assert_eq!(updated.device_name, "Kshitij's PC");
        assert_eq!(updated.download_dir, custom_downloads);
        assert_eq!(updated.appearance.theme, Theme::Dark);
        assert_eq!(updated.appearance.accent, Accent::Violet);
        assert!(updated.appearance.reduce_motion);
        assert!(!updated.network.discovery_enabled);
        assert!(!updated.network.tcp_fallback);
        assert_eq!(
            updated.updates.feed_url.as_deref(),
            Some("https://updates.example.test/nerf/latest.json")
        );
        assert!(custom_downloads.is_dir());
        let engine = core.engine_snapshot();
        assert!(!engine.discovery_enabled);
        core.shutdown().await;

        // A second initialization (with the same durable identity store) sees
        // the persisted settings. Use a fresh memory store only because the
        // test double is intentionally not shared across temp directories.
        drop(core);
        let reloaded = core_in(dir.path()).await;
        let settings = reloaded.settings().await;
        assert_eq!(settings.device_name, "Kshitij's PC");
        assert_eq!(settings.download_dir, custom_downloads);
        assert_eq!(settings.appearance, updated.appearance);
        assert_eq!(settings.network, updated.network);
        reloaded.shutdown().await;
    }

    #[tokio::test]
    async fn invalid_update_leaves_previous_settings_intact() {
        let dir = tempfile::tempdir().unwrap();
        let core = core_in(dir.path()).await;
        let before = core.settings().await;

        let err = core
            .update_settings(SettingsPatch {
                device_name: Some("   ".into()),
                appearance: Some(AppearancePatch {
                    theme: Some(Theme::Light),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(matches!(err, CoreError::Validation(_)));
        assert_eq!(core.settings().await, before);

        let bad_dir = dir.path().join("file-not-folder");
        std::fs::write(&bad_dir, b"x").unwrap();
        let err = core
            .update_settings(SettingsPatch {
                download_dir: Some(bad_dir),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(matches!(err, CoreError::Validation(_)));
        assert_eq!(core.settings().await, before);
        core.shutdown().await;
    }

    #[tokio::test]
    async fn identity_is_stable_across_core_restarts_with_shared_store() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemorySecretStore::default());

        let first = NerfCore::initialize_with_store(options(dir.path()), store.clone())
            .await
            .unwrap();
        let first_id = first.identity_summary();
        first.shutdown().await;
        drop(first);

        let second = NerfCore::initialize_with_store(options(dir.path()), store)
            .await
            .unwrap();
        assert_eq!(second.identity_summary(), first_id);
        second.shutdown().await;
    }
}
