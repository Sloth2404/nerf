//! Locally persisted trusted-device list created through explicit pairing.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::models::TrustedDevice;
use crate::protocol::{WirePeer, decode_public_key, device_id_matches_key};
use crate::storage::{atomic_write, unix_time_ms};

#[derive(Serialize, Deserialize)]
struct TrustedFile {
    version: u32,
    devices: Vec<TrustedDevice>,
}

pub(super) fn load_trusted(path: &Path) -> Vec<TrustedDevice> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            tracing::warn!(error = %err, "Could not read trusted devices; starting with none");
            return Vec::new();
        }
    };
    match serde_json::from_slice::<TrustedFile>(&bytes) {
        Ok(file) if file.version == 1 => file.devices,
        Ok(_) => {
            tracing::warn!("Trusted devices file has an unsupported version; ignoring it");
            Vec::new()
        }
        Err(err) => {
            let backup = path.with_file_name(format!("trusted.corrupt-{}.json", unix_time_ms()));
            let _ = std::fs::rename(path, &backup);
            tracing::warn!(error = %err, backup = %backup.display(), "Trusted devices file was unreadable; backed it up");
            Vec::new()
        }
    }
}

pub(super) async fn save_trusted(path: &Path, lock: &Mutex<()>, devices: &[TrustedDevice]) {
    let _guard = lock.lock().await;
    let file = TrustedFile {
        version: 1,
        devices: devices.to_vec(),
    };
    let mut bytes = match serde_json::to_vec_pretty(&file) {
        Ok(bytes) => bytes,
        Err(err) => {
            tracing::warn!(error = %err, "Could not encode trusted devices");
            return;
        }
    };
    bytes.push(b'\n');
    if let Err(err) = atomic_write(path, &bytes).await {
        tracing::warn!(error = %err, "Could not save trusted devices");
    }
}

/// A peer is trusted only when both its device ID and exact public key match a
/// persisted pairing record.
pub(super) fn peer_is_trusted(devices: &[TrustedDevice], peer: &WirePeer) -> bool {
    let Some(key) = decode_public_key(&peer.public_key) else {
        return false;
    };
    if !device_id_matches_key(&peer.device_id, &key) {
        return false;
    }
    devices.iter().any(|device| {
        device.device_id == peer.device_id && decode_public_key(&device.public_key) == Some(key)
    })
}

pub(super) fn trusted_from_peer(peer: &WirePeer) -> Option<TrustedDevice> {
    let key = decode_public_key(&peer.public_key)?;
    if !device_id_matches_key(&peer.device_id, &key) {
        return None;
    }
    Some(TrustedDevice {
        device_id: peer.device_id.clone(),
        name: peer.name.clone(),
        platform: peer.platform.clone(),
        public_key: peer.public_key.clone(),
        trusted_at_unix_ms: unix_time_ms(),
    })
}

pub(super) fn upsert_trusted(devices: &mut Vec<TrustedDevice>, device: TrustedDevice) {
    devices.retain(|existing| existing.device_id != device.device_id);
    devices.insert(0, device);
}
