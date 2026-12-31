use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;

use crate::error::{CoreError, CoreResult};
use crate::storage::{atomic_write, unix_time_ms};

pub const CONFIG_SCHEMA_VERSION: u32 = 3;
pub const MAX_DEVICE_NAME_CHARS: usize = 48;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Blue,
    Violet,
    Rose,
    Orange,
    Graphite,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub theme: Theme,
    pub accent: Accent,
    pub reduce_motion: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            accent: Accent::Blue,
            reduce_motion: false,
        }
    }
}

/// LAN discovery and transport preferences. Both default to on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkSettings {
    /// Advertise this device over mDNS and browse for nearby devices.
    pub discovery_enabled: bool,
    /// Allow direct TLS-over-TCP when QUIC/UDP is unavailable on the LAN.
    pub tcp_fallback: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            discovery_enabled: true,
            tcp_fallback: true,
        }
    }
}

/// Software-update feed preferences. The feed carries signed release metadata
/// and installer URLs only (never user files); Nerf verifies the updater
/// signature before running an installer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UpdateSettings {
    /// Static `latest.json` endpoint. `None` disables update checks.
    pub feed_url: Option<String>,
}

/// Validates a user-supplied update feed URL. HTTPS is required except for
/// loopback HTTP endpoints used by a local/self-hosted test feed.
pub fn normalize_update_feed_url(raw: &str) -> CoreResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(CoreError::Validation(
            "The update feed URL contains invalid characters.".into(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    let loopback_http = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|prefix| {
            lower.starts_with(prefix)
                && lower
                    .as_bytes()
                    .get(prefix.len())
                    .is_none_or(|next| *next == b':' || *next == b'/')
        });
    if !lower.starts_with("https://") && !loopback_http {
        return Err(CoreError::Validation(
            "Use an HTTPS URL for the update feed (plain HTTP is only allowed on this PC's loopback address for local testing)."
                .into(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn default_schema_version() -> u32 {
    CONFIG_SCHEMA_VERSION
}

/// Settings persisted by the core. This is the single source of truth shared
/// with every platform shell (Windows today, Android later).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub device_name: String,
    pub download_dir: PathBuf,
    #[serde(default)]
    pub appearance: AppearanceSettings,
    #[serde(default)]
    pub network: NetworkSettings,
    #[serde(default)]
    pub updates: UpdateSettings,
}

impl AppSettings {
    pub fn new(device_name: impl Into<String>, download_dir: impl Into<PathBuf>) -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            device_name: device_name.into(),
            download_dir: download_dir.into(),
            appearance: AppearanceSettings::default(),
            network: NetworkSettings::default(),
            updates: UpdateSettings::default(),
        }
    }
}

/// Partial update sent from a UI shell. Unknown fields are rejected so a
/// version mismatch fails loudly instead of silently dropping a preference.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SettingsPatch {
    pub device_name: Option<String>,
    pub download_dir: Option<PathBuf>,
    pub appearance: Option<AppearancePatch>,
    pub network: Option<NetworkPatch>,
    pub updates: Option<UpdatePatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct UpdatePatch {
    /// Empty string clears the configured feed.
    pub feed_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct NetworkPatch {
    pub discovery_enabled: Option<bool>,
    pub tcp_fallback: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct AppearancePatch {
    pub theme: Option<Theme>,
    pub accent: Option<Accent>,
    pub reduce_motion: Option<bool>,
}

/// Collapses whitespace and enforces the same device-name rules for default,
/// loaded, and user-edited names.
pub fn normalize_device_name(raw: &str) -> CoreResult<String> {
    if raw.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err(CoreError::Validation(
            "Device name can't contain control characters.".into(),
        ));
    }

    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return Err(CoreError::Validation("Device name can't be empty.".into()));
    }
    if normalized.chars().count() > MAX_DEVICE_NAME_CHARS {
        return Err(CoreError::Validation(format!(
            "Device name must be {MAX_DEVICE_NAME_CHARS} characters or fewer."
        )));
    }
    Ok(normalized)
}

/// Ensures the chosen folder is absolute, exists, is a directory, and is
/// actually writable by creating and removing a tiny probe file.
///
/// This is intentionally blocking filesystem work; async callers should run it
/// on a blocking thread.
pub fn validate_download_dir(path: &Path) -> CoreResult<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(CoreError::Validation(
            "Choose a folder for received files.".into(),
        ));
    }
    if !path.is_absolute() {
        return Err(CoreError::Validation(
            "Download folder must be a full folder path.".into(),
        ));
    }

    std::fs::create_dir_all(path).map_err(|err| {
        CoreError::Validation(format!(
            "Nerf couldn't create that folder: {}",
            friendly_io(&err)
        ))
    })?;

    let metadata = std::fs::metadata(path).map_err(|err| {
        CoreError::Validation(format!(
            "Nerf couldn't inspect that folder: {}",
            friendly_io(&err)
        ))
    })?;
    if !metadata.is_dir() {
        return Err(CoreError::Validation(
            "That location isn't a folder.".into(),
        ));
    }

    let probe = path.join(format!(
        ".nerf-write-check-{}-{}",
        std::process::id(),
        unix_time_ms()
    ));
    let probe_result = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut file| file.write_all(b"nerf"));
    let _ = std::fs::remove_file(&probe);

    probe_result.map_err(|err| {
        CoreError::Validation(format!(
            "Nerf can't write to that folder: {}",
            friendly_io(&err)
        ))
    })?;

    Ok(path.to_path_buf())
}

fn friendly_io(err: &std::io::Error) -> String {
    match err.kind() {
        std::io::ErrorKind::PermissionDenied => "permission was denied".into(),
        std::io::ErrorKind::NotFound => "the location doesn't exist".into(),
        _ => err.to_string(),
    }
}

/// File-backed settings store with atomic writes and corrupt-file recovery.
pub struct ConfigStore {
    path: PathBuf,
    backup_dir: PathBuf,
}

enum LoadProblem {
    Newer(u32),
    Invalid(String),
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        let backup_dir = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        Self { path, backup_dir }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads settings, creating defaults on first run. A damaged file is moved
    /// aside (never deleted) and defaults are written in its place.
    pub async fn load_or_create(&self, defaults: AppSettings) -> CoreResult<AppSettings> {
        let mut bytes = Vec::new();
        match tokio::fs::File::open(&self.path).await {
            Ok(mut file) => {
                file.read_to_end(&mut bytes)
                    .await
                    .map_err(|err| CoreError::io(&self.path, err))?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.save(&defaults).await?;
                return Ok(defaults);
            }
            Err(err) => return Err(CoreError::io(&self.path, err)),
        }

        match Self::parse(&bytes) {
            Ok(settings) => Ok(settings),
            Err(LoadProblem::Newer(version)) => Err(CoreError::Settings(format!(
                "these settings were saved by a newer Nerf version (format {version}); update Nerf to open them"
            ))),
            Err(LoadProblem::Invalid(reason)) => {
                let backup = self
                    .backup_dir
                    .join(format!("config.corrupt-{}.json", unix_time_ms()));
                tokio::fs::rename(&self.path, &backup)
                    .await
                    .map_err(|err| CoreError::io(&backup, err))?;
                tracing::warn!(
                    reason = %reason,
                    backup = %backup.display(),
                    "Saved settings were unreadable; backed up the file and restored defaults"
                );
                self.save(&defaults).await?;
                Ok(defaults)
            }
        }
    }

    fn parse(bytes: &[u8]) -> Result<AppSettings, LoadProblem> {
        let parsed: AppSettings =
            serde_json::from_slice(bytes).map_err(|err| LoadProblem::Invalid(err.to_string()))?;

        if parsed.schema_version > CONFIG_SCHEMA_VERSION {
            return Err(LoadProblem::Newer(parsed.schema_version));
        }
        if parsed.schema_version == 0 {
            return Err(LoadProblem::Invalid(
                "missing settings format version".into(),
            ));
        }

        let device_name = normalize_device_name(&parsed.device_name)
            .map_err(|err| LoadProblem::Invalid(err.to_string()))?;
        if parsed.download_dir.as_os_str().is_empty() || !parsed.download_dir.is_absolute() {
            return Err(LoadProblem::Invalid(
                "download folder must be an absolute path".into(),
            ));
        }

        Ok(AppSettings {
            schema_version: CONFIG_SCHEMA_VERSION,
            device_name,
            ..parsed
        })
    }

    pub async fn save(&self, settings: &AppSettings) -> CoreResult<()> {
        let mut bytes = serde_json::to_vec_pretty(settings)
            .map_err(|err| CoreError::Settings(err.to_string()))?;
        bytes.push(b'\n');
        atomic_write(&self.path, &bytes)
            .await
            .map_err(|err| CoreError::io(&self.path, err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_settings(dir: &Path) -> AppSettings {
        AppSettings::new("Studio PC", dir.join("downloads"))
    }

    #[test]
    fn device_name_is_trimmed_and_whitespace_collapsed() {
        assert_eq!(
            normalize_device_name("  Kshitij's   PC \t").unwrap(),
            "Kshitij's PC"
        );
        assert!(normalize_device_name("   ").is_err());
        assert!(normalize_device_name("bad\u{0007}name").is_err());
        assert!(normalize_device_name(&"a".repeat(MAX_DEVICE_NAME_CHARS + 1)).is_err());
        assert_eq!(
            normalize_device_name(&"é".repeat(MAX_DEVICE_NAME_CHARS)).unwrap(),
            "é".repeat(MAX_DEVICE_NAME_CHARS)
        );
    }

    #[test]
    fn download_dir_must_be_absolute_writable_and_a_directory() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("Received").join("Nerf");
        assert_eq!(validate_download_dir(&nested).unwrap(), nested);
        assert!(nested.is_dir());

        assert!(validate_download_dir(Path::new("relative/path")).is_err());

        let file = dir.path().join("not-a-folder.txt");
        std::fs::write(&file, b"x").unwrap();
        assert!(validate_download_dir(&file).is_err());
    }

    #[tokio::test]
    async fn first_run_creates_settings_and_subsequent_loads_read_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let store = ConfigStore::new(path.clone());
        let defaults = valid_settings(dir.path());

        let created = store.load_or_create(defaults.clone()).await.unwrap();
        assert_eq!(created, defaults);
        assert!(path.exists());

        let mut changed = defaults.clone();
        changed.device_name = "Living Room PC".into();
        changed.appearance.theme = Theme::Dark;
        changed.appearance.accent = Accent::Violet;
        changed.appearance.reduce_motion = true;
        store.save(&changed).await.unwrap();

        let reloaded = ConfigStore::new(path)
            .load_or_create(valid_settings(dir.path()))
            .await
            .unwrap();
        assert_eq!(reloaded, changed);
    }

    #[tokio::test]
    async fn version_one_settings_gain_network_defaults_and_upgrade_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let downloads = dir.path().join("downloads");
        let legacy = serde_json::json!({
            "schemaVersion": 1,
            "deviceName": "Legacy PC",
            "downloadDir": downloads,
            "appearance": { "theme": "dark", "accent": "violet", "reduceMotion": true }
        });
        std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let store = ConfigStore::new(path.clone());
        let loaded = store
            .load_or_create(valid_settings(dir.path()))
            .await
            .unwrap();
        assert_eq!(loaded.device_name, "Legacy PC");
        assert_eq!(loaded.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(loaded.network, NetworkSettings::default());
        assert_eq!(loaded.appearance.theme, Theme::Dark);

        store.save(&loaded).await.unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["schemaVersion"], CONFIG_SCHEMA_VERSION);
        assert_eq!(saved["network"]["discoveryEnabled"], true);
        assert_eq!(saved["network"]["tcpFallback"], true);
    }

    #[tokio::test]
    async fn corrupt_settings_are_backed_up_and_replaced_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, b"{ this is not valid json").unwrap();

        let defaults = valid_settings(dir.path());
        let loaded = ConfigStore::new(path.clone())
            .load_or_create(defaults.clone())
            .await
            .unwrap();
        assert_eq!(loaded, defaults);

        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("config.corrupt-"))
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1, "corrupt file must be preserved");
        assert!(std::fs::read_to_string(&path).unwrap().lines().count() > 1);
    }

    #[tokio::test]
    async fn newer_settings_format_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut future = valid_settings(dir.path());
        future.schema_version = CONFIG_SCHEMA_VERSION + 1;
        std::fs::write(&path, serde_json::to_vec(&future).unwrap()).unwrap();

        let err = ConfigStore::new(path.clone())
            .load_or_create(valid_settings(dir.path()))
            .await
            .unwrap_err();
        assert!(matches!(err, CoreError::Settings(_)));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("\"schemaVersion\"")
        );
    }
}
