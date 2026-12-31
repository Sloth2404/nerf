//! Stage 3 LAN engine: mDNS discovery, QUIC/TCP transfers, pause/resume,
//! interrupted-transfer recovery, pairing, trusted devices, and local history.

mod history;
mod internet;
mod pairing;
mod progress;
mod sender;
mod server;
mod transport;
mod trusted;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{RwLock, Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;

use crate::configuration::AppSettings;
use crate::device_identity::DeviceIdentity;
use crate::discovery::{self, DiscoveredPeer, DiscoveryConfig, DiscoveryUpdate};
use crate::error::{CoreError, CoreResult};
use crate::models::{
    EngineSnapshot, HistoryRecord, IncomingRequest, InternetInviteView, InternetSessionView,
    NearbyDevice, PairingInviteView, PauseOrigin, PeerRef, TransferDirection, TransferRoute,
    TransferStatus, TransferView, TrustedDevice,
};
use crate::protocol::{WirePeer, decode_public_key};
use crate::storage::{atomic_write, unix_time_ms};
use crate::sync::{CancelFlag, PauseFlag};
use crate::tls::TlsIdentity;
use crate::transfer::{ManifestPlan, ReceiveWorkspace, ValidatedManifest, build_manifest};
use crate::wire::WireError;

const MAX_INCOMING_HANDSHAKES: usize = 32;
const MAX_SESSION_TRANSFERS: usize = 80;

#[derive(Clone, Debug)]
pub(super) struct DeviceProfile {
    pub name: String,
    pub platform: String,
}

pub(super) struct TransferSlot {
    pub view: TransferView,
    pub cancel: Option<CancelFlag>,
    pub pause: Option<PauseFlag>,
    pub source_paths: Vec<String>,
}

pub(super) struct IncomingSlot {
    pub request: IncomingRequest,
    pub decision: oneshot::Sender<bool>,
}

/// Everything needed to retry a failed outgoing transfer (persisted locally).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct SenderResume {
    pub id: String,
    pub peer: PeerRef,
    pub plan: ManifestPlan,
    pub created_at_unix_ms: u64,
    /// LAN failures are retried via mDNS; internet failures need a fresh
    /// invitation code exchange through the internet flow.
    #[serde(default)]
    pub route: TransferRoute,
}

/// Receiver-side resumable workspace for an interrupted transfer (persisted).
#[derive(Serialize, Deserialize)]
pub(super) struct ReceiveSession {
    pub id: String,
    pub sender: PeerRef,
    pub manifest: ValidatedManifest,
    pub workspace: ReceiveWorkspace,
    pub created_at_unix_ms: u64,
    pub last_error: Option<String>,
}

pub(super) struct PairingInviteState {
    pub view: PairingInviteView,
    pub expires_at_unix_ms: u64,
    pub attempts: u8,
}

pub(super) struct NetworkState {
    pub discovery_enabled: bool,
    pub discovery_generation: u64,
    pub peers: HashMap<String, DiscoveredPeer>,
    pub incoming: HashMap<String, IncomingSlot>,
    pub transfers: HashMap<String, TransferSlot>,
    pub history: Vec<HistoryRecord>,
    pub trusted: Vec<TrustedDevice>,
    pub pairing_invite: Option<PairingInviteState>,
    pub sender_resumes: HashMap<String, SenderResume>,
    pub receive_sessions: HashMap<String, ReceiveSession>,
    pub internet_host: Option<internet::InternetHostPending>,
    pub internet_join: Option<internet::InternetJoinPending>,
}

/// State shared by the accept loops, transfer tasks, and command handlers.
pub(super) struct NetworkShared {
    pub identity: Arc<DeviceIdentity>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub profile: StdMutex<DeviceProfile>,
    pub state: StdMutex<NetworkState>,
    pub watch: watch::Sender<EngineSnapshot>,
    pub history_path: PathBuf,
    pub history_save_lock: tokio::sync::Mutex<()>,
    pub trusted_path: PathBuf,
    pub trusted_save_lock: tokio::sync::Mutex<()>,
    pub sender_resumes_path: PathBuf,
    pub sender_resumes_save_lock: tokio::sync::Mutex<()>,
    pub receive_sessions_path: PathBuf,
    pub receive_sessions_save_lock: tokio::sync::Mutex<()>,
    pub listen_port: u16,
    pub endpoint: quinn::Endpoint,
    pub root_cancel: CancelFlag,
    pub updates_tx: mpsc::UnboundedSender<DiscoveryUpdate>,
    pub stun_servers: Vec<String>,
}

impl NetworkShared {
    pub(super) fn profile(&self) -> DeviceProfile {
        self.profile
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(super) fn build_snapshot(&self, state: &NetworkState) -> EngineSnapshot {
        let mut devices_by_id: BTreeMap<String, NearbyDevice> = BTreeMap::new();
        for peer in state.peers.values() {
            let trusted = state.trusted.iter().any(|device| {
                device.device_id == peer.public.device_id
                    && decode_public_key(&device.public_key) == Some(peer.public_key)
            });
            devices_by_id
                .entry(peer.public.device_id.clone())
                .or_insert_with(|| {
                    let mut public = peer.public.clone();
                    public.trusted = trusted;
                    public
                });
        }
        let mut devices: Vec<NearbyDevice> = devices_by_id.into_values().collect();
        devices.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.device_id.cmp(&b.device_id))
        });

        let mut incoming: Vec<IncomingRequest> = state
            .incoming
            .values()
            .map(|slot| slot.request.clone())
            .collect();
        incoming.sort_by_key(|request| std::cmp::Reverse(request.created_at_unix_ms));

        let mut transfers: Vec<TransferView> = state
            .transfers
            .values()
            .map(|slot| slot.view.clone())
            .collect();
        transfers.sort_by(|a, b| {
            b.created_at_unix_ms
                .cmp(&a.created_at_unix_ms)
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut trusted_devices = state.trusted.clone();
        trusted_devices.sort_by_key(|device| device.name.to_lowercase());

        let now = unix_time_ms();
        let pairing_invite = state
            .pairing_invite
            .as_ref()
            .filter(|invite| invite.expires_at_unix_ms > now)
            .map(|invite| invite.view.clone());

        let internet = InternetSessionView {
            outgoing: state
                .internet_host
                .as_ref()
                .filter(|host| host.expires_at_unix_ms > now)
                .map(|host| host.view.clone()),
            joining: state
                .internet_join
                .as_ref()
                .filter(|join| join.expires_at_unix_ms > now)
                .map(|join| join.view.clone()),
        };

        EngineSnapshot {
            discovery_enabled: state.discovery_enabled,
            listen_port: self.listen_port,
            devices,
            incoming_requests: incoming,
            transfers,
            history: state.history.clone(),
            trusted_devices,
            pairing_invite,
            internet,
        }
    }

    pub(super) fn snapshot(&self) -> EngineSnapshot {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.build_snapshot(&state)
    }

    pub(super) fn publish(&self) {
        let snapshot = self.snapshot();
        self.watch.send_replace(snapshot);
    }
}

pub(super) fn lock_state(shared: &NetworkShared) -> std::sync::MutexGuard<'_, NetworkState> {
    shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn publish_transfer(
    shared: &NetworkShared,
    id: &str,
    update: impl FnOnce(&mut TransferView),
) {
    let snapshot = {
        let mut state = lock_state(shared);
        if let Some(slot) = state.transfers.get_mut(id) {
            update(&mut slot.view);
        }
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
}

pub(super) fn mark_paused(shared: &NetworkShared, id: &str, by: PauseOrigin) {
    publish_transfer(shared, id, |view| {
        if !view.status.is_terminal() {
            view.status = TransferStatus::Paused;
            view.paused_by = Some(by);
            view.speed_bytes_per_sec = 0;
        }
    });
}

pub(super) fn mark_resumed(shared: &NetworkShared, id: &str) {
    publish_transfer(shared, id, |view| {
        if view.status == TransferStatus::Paused {
            view.status = TransferStatus::Transferring;
            view.paused_by = None;
        }
    });
}

fn prune_transfers(state: &mut NetworkState) {
    if state.transfers.len() < MAX_SESSION_TRANSFERS {
        return;
    }
    let mut finished: Vec<(String, u64)> = state
        .transfers
        .values()
        .filter(|slot| slot.view.status.is_terminal())
        .map(|slot| (slot.view.id.clone(), slot.view.created_at_unix_ms))
        .collect();
    finished.sort_by_key(|(_, created)| *created);
    let remove_count = state.transfers.len() + 1 - MAX_SESSION_TRANSFERS;
    for (old_id, _) in finished.into_iter().take(remove_count) {
        state.transfers.remove(&old_id);
    }
}

/// Adds a transfer row. Returns false if the ID already exists.
pub(super) fn insert_transfer(
    shared: &NetworkShared,
    view: TransferView,
    cancel: CancelFlag,
    pause: PauseFlag,
    source_paths: Vec<String>,
) -> bool {
    let id = view.id.clone();
    let snapshot = {
        let mut state = lock_state(shared);
        if state.transfers.contains_key(&id) {
            return false;
        }
        prune_transfers(&mut state);
        state.transfers.insert(
            id,
            TransferSlot {
                view,
                cancel: Some(cancel),
                pause: Some(pause),
                source_paths,
            },
        );
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
    true
}

/// Inserts or replaces a transfer row; used for retry/resume attempts that
/// reuse an existing transfer ID.
pub(super) fn upsert_transfer(
    shared: &NetworkShared,
    view: TransferView,
    cancel: CancelFlag,
    pause: PauseFlag,
    source_paths: Vec<String>,
) {
    let id = view.id.clone();
    let snapshot = {
        let mut state = lock_state(shared);
        if let Some(slot) = state.transfers.get_mut(&id) {
            slot.view = view;
            slot.cancel = Some(cancel);
            slot.pause = Some(pause);
            slot.source_paths = source_paths;
        } else {
            prune_transfers(&mut state);
            state.transfers.insert(
                id,
                TransferSlot {
                    view,
                    cancel: Some(cancel),
                    pause: Some(pause),
                    source_paths,
                },
            );
        }
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
}

/// Marks a transfer terminal, updates the history list, publishes a snapshot,
/// and queues an atomic history write. Idempotent for already-terminal rows.
pub(super) async fn finish_transfer(
    shared: &Arc<NetworkShared>,
    id: &str,
    status: TransferStatus,
    message: Option<String>,
    can_resume: bool,
) {
    let outcome = {
        let mut state = lock_state(shared);
        let Some(slot) = state.transfers.get_mut(id) else {
            return;
        };
        if slot.view.status.is_terminal() {
            return;
        }
        let now = unix_time_ms();
        let view = &mut slot.view;
        view.status = status;
        view.message = message;
        view.finished_at_unix_ms = Some(now);
        view.speed_bytes_per_sec = 0;
        view.paused_by = None;
        view.can_resume = can_resume && status == TransferStatus::Failed;
        if status == TransferStatus::Completed {
            view.transferred_bytes = view.total_bytes;
            view.completed_files = view.total_files;
            view.can_resume = false;
        }
        if status == TransferStatus::Canceled || status == TransferStatus::Rejected {
            view.can_resume = false;
        }
        let record = HistoryRecord {
            id: view.id.clone(),
            direction: view.direction,
            peer: view.peer.clone(),
            items: view.items.clone(),
            total_bytes: view.total_bytes,
            total_files: view.total_files,
            status,
            message: view.message.clone(),
            connection_method: view.connection_method,
            started_at_unix_ms: view.created_at_unix_ms,
            finished_at_unix_ms: now,
            save_dir: view.save_dir.clone(),
            source_paths: slot.source_paths.clone(),
            can_resume: view.can_resume,
            route: view.route,
        };
        state.history.retain(|existing| existing.id != record.id);
        state.history.insert(0, record);
        state.history.truncate(history::MAX_HISTORY_RECORDS);
        let history_copy = state.history.clone();
        let snapshot = shared.build_snapshot(&state);
        (snapshot, history_copy)
    };

    shared.watch.send_replace(outcome.0);
    history::save_history(&shared.history_path, &shared.history_save_lock, &outcome.1).await;
}

/// Removes a history entry (for example when a failed transfer is resumed).
pub(super) async fn remove_history_record(
    shared: &Arc<NetworkShared>,
    id: &str,
) -> Option<HistoryRecord> {
    let outcome = {
        let mut state = lock_state(shared);
        let index = state.history.iter().position(|record| record.id == id)?;
        let removed = state.history.remove(index);
        let history_copy = state.history.clone();
        let snapshot = shared.build_snapshot(&state);
        (removed, history_copy, snapshot)
    };
    shared.watch.send_replace(outcome.2);
    history::save_history(&shared.history_path, &shared.history_save_lock, &outcome.1).await;
    Some(outcome.0)
}

pub(super) fn insert_incoming(
    shared: &NetworkShared,
    request: IncomingRequest,
    decision: oneshot::Sender<bool>,
) -> bool {
    let id = request.id.clone();
    let snapshot = {
        let mut state = lock_state(shared);
        if state.incoming.contains_key(&id) || state.transfers.contains_key(&id) {
            return false;
        }
        state
            .incoming
            .insert(id, IncomingSlot { request, decision });
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
    true
}

pub(super) fn remove_incoming(shared: &NetworkShared, id: &str) -> bool {
    let snapshot = {
        let mut state = lock_state(shared);
        if state.incoming.remove(id).is_none() {
            return false;
        }
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
    true
}

pub(super) fn peer_is_trusted(shared: &NetworkShared, peer: &WirePeer) -> bool {
    let state = lock_state(shared);
    trusted::peer_is_trusted(&state.trusted, peer)
}

/// Adds or updates a trusted device, publishes, and persists it.
pub(super) async fn trust_device(shared: &Arc<NetworkShared>, device: TrustedDevice) {
    let (snapshot, devices) = {
        let mut state = lock_state(shared);
        trusted::upsert_trusted(&mut state.trusted, device);
        let devices = state.trusted.clone();
        (shared.build_snapshot(&state), devices)
    };
    shared.watch.send_replace(snapshot);
    trusted::save_trusted(&shared.trusted_path, &shared.trusted_save_lock, &devices).await;
}

pub(super) async fn save_sender_resumes(shared: &NetworkShared) {
    let bytes = {
        let state = lock_state(shared);
        let mut values: Vec<&SenderResume> = state.sender_resumes.values().collect();
        values.sort_by(|a, b| a.id.cmp(&b.id));
        match serde_json::to_vec_pretty(&values) {
            Ok(bytes) => bytes,
            Err(err) => {
                tracing::warn!(error = %err, "Could not encode sender resume state");
                return;
            }
        }
    };
    let _guard = shared.sender_resumes_save_lock.lock().await;
    if let Err(err) = atomic_write(&shared.sender_resumes_path, &bytes).await {
        tracing::warn!(error = %err, "Could not save sender resume state");
    }
}

pub(super) async fn save_receive_sessions(shared: &NetworkShared) {
    let bytes = {
        let state = lock_state(shared);
        let mut values: Vec<&ReceiveSession> = state.receive_sessions.values().collect();
        values.sort_by(|a, b| a.id.cmp(&b.id));
        match serde_json::to_vec_pretty(&values) {
            Ok(bytes) => bytes,
            Err(err) => {
                tracing::warn!(error = %err, "Could not encode receiver resume state");
                return;
            }
        }
    };
    let _guard = shared.receive_sessions_save_lock.lock().await;
    if let Err(err) = atomic_write(&shared.receive_sessions_path, &bytes).await {
        tracing::warn!(error = %err, "Could not save receiver resume state");
    }
}

fn backup_corrupt(path: &Path, label: &str) {
    let backup = path.with_file_name(format!("{label}.corrupt-{}.json", unix_time_ms()));
    let _ = std::fs::rename(path, &backup);
    tracing::warn!(path = %path.display(), backup = %backup.display(), "Unreadable state file was backed up");
}

fn load_sender_resumes(path: &Path) -> HashMap<String, SenderResume> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(err) => {
            tracing::warn!(error = %err, "Could not read sender resume state");
            return HashMap::new();
        }
    };
    match serde_json::from_slice::<Vec<SenderResume>>(&bytes) {
        Ok(records) => records
            .into_iter()
            .map(|record| (record.id.clone(), record))
            .collect(),
        Err(err) => {
            tracing::warn!(error = %err, "Sender resume state was unreadable");
            backup_corrupt(path, "sender_resumes");
            HashMap::new()
        }
    }
}

fn load_receive_sessions(path: &Path) -> HashMap<String, ReceiveSession> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(err) => {
            tracing::warn!(error = %err, "Could not read receiver resume state");
            return HashMap::new();
        }
    };
    let sessions = match serde_json::from_slice::<Vec<ReceiveSession>>(&bytes) {
        Ok(sessions) => sessions,
        Err(err) => {
            tracing::warn!(error = %err, "Receiver resume state was unreadable");
            backup_corrupt(path, "receive_sessions");
            return HashMap::new();
        }
    };
    let mut map = HashMap::new();
    for mut session in sessions {
        if session.workspace.restore_validate() {
            map.insert(session.id.clone(), session);
        } else {
            tracing::warn!(id = %session.id, "Discarding invalid receiver resume state");
        }
    }
    map
}

pub(super) struct NetworkEngine {
    shared: Arc<NetworkShared>,
    discovery_ctl: StdMutex<Option<(CancelFlag, JoinHandle<()>, String)>>,
    tasks: StdMutex<Vec<JoinHandle<()>>>,
}

impl NetworkEngine {
    pub async fn start(
        identity: Arc<DeviceIdentity>,
        settings: Arc<RwLock<AppSettings>>,
        app_data_dir: PathBuf,
    ) -> CoreResult<Arc<Self>> {
        let initial_settings = settings.read().await.clone();
        let platform = std::env::consts::OS.to_string();

        let tls_identity = TlsIdentity::from_identity(&identity)?;
        let bound = transport::bind_network(&tls_identity).await?;

        let history_path = app_data_dir.join("history.json");
        let trusted_path = app_data_dir.join("trusted_devices.json");
        let sender_resumes_path = app_data_dir.join("sender_resumes.json");
        let receive_sessions_path = app_data_dir.join("receive_sessions.json");

        let history_records = history::load_history(&history_path);
        let trusted_devices = trusted::load_trusted(&trusted_path);
        let sender_resumes = load_sender_resumes(&sender_resumes_path);
        let receive_sessions = load_receive_sessions(&receive_sessions_path);

        let (watch_tx, _watch_rx) = watch::channel(EngineSnapshot::empty(false, bound.port));
        let (updates_tx, updates_rx) = mpsc::unbounded_channel();
        let root_cancel = CancelFlag::new();

        let shared = Arc::new(NetworkShared {
            identity,
            settings,
            profile: StdMutex::new(DeviceProfile {
                name: initial_settings.device_name.clone(),
                platform,
            }),
            state: StdMutex::new(NetworkState {
                discovery_enabled: false,
                discovery_generation: 0,
                peers: HashMap::new(),
                incoming: HashMap::new(),
                transfers: HashMap::new(),
                history: history_records,
                trusted: trusted_devices,
                pairing_invite: None,
                sender_resumes,
                receive_sessions,
                internet_host: None,
                internet_join: None,
            }),
            watch: watch_tx,
            history_path,
            history_save_lock: tokio::sync::Mutex::new(()),
            trusted_path,
            trusted_save_lock: tokio::sync::Mutex::new(()),
            sender_resumes_path,
            sender_resumes_save_lock: tokio::sync::Mutex::new(()),
            receive_sessions_path,
            receive_sessions_save_lock: tokio::sync::Mutex::new(()),
            listen_port: bound.port,
            endpoint: bound.endpoint,
            root_cancel: root_cancel.clone(),
            updates_tx,
            stun_servers: internet::configured_stun_servers(),
        });

        let incoming_permits = Arc::new(Semaphore::new(MAX_INCOMING_HANDSHAKES));
        let tasks = vec![
            spawn_update_consumer(shared.clone(), updates_rx, root_cancel.clone()),
            server::spawn_quic_accept(shared.clone(), incoming_permits.clone()),
            server::spawn_tcp_accept(
                shared.clone(),
                bound.tcp_listener,
                bound.tls_acceptor,
                incoming_permits,
            ),
        ];

        let engine = Arc::new(Self {
            shared,
            discovery_ctl: StdMutex::new(None),
            tasks: StdMutex::new(tasks),
        });
        engine.apply_settings(&initial_settings).await;
        Ok(engine)
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        self.shared.snapshot()
    }

    pub fn subscribe(&self) -> watch::Receiver<EngineSnapshot> {
        self.shared.watch.subscribe()
    }

    /// Applies discovery-related settings. The listener always stays up so an
    /// already-discovered peer can still reach the approval prompt.
    pub async fn apply_settings(&self, settings: &AppSettings) {
        {
            let mut profile = self
                .shared
                .profile
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            profile.name = settings.device_name.clone();
        }
        let (active, advertised_name) = {
            let ctl = self
                .discovery_ctl
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match ctl.as_ref() {
                Some((_, _, name)) => (true, Some(name.clone())),
                None => (false, None),
            }
        };
        let enabled = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .discovery_enabled;

        let want = settings.network.discovery_enabled;
        if want != enabled
            || (want && (!active || advertised_name.as_deref() != Some(&settings.device_name)))
        {
            self.restart_discovery(want, &settings.device_name);
        }
    }

    fn restart_discovery(&self, enabled: bool, name: &str) {
        let previous = {
            let mut ctl = self
                .discovery_ctl
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            ctl.take()
        };
        if let Some((cancel, handle, _)) = previous {
            cancel.cancel();
            tokio::spawn(async move {
                let _ = timeout(Duration::from_secs(2), handle).await;
            });
        }

        let (generation, snapshot) = {
            let mut state = lock_state(&self.shared);
            state.discovery_generation = state.discovery_generation.wrapping_add(1);
            state.discovery_enabled = enabled;
            state.peers.clear();
            let generation = state.discovery_generation;
            let snapshot = self.shared.build_snapshot(&state);
            (generation, snapshot)
        };
        self.shared.watch.send_replace(snapshot);

        if !enabled {
            return;
        }

        let profile = self.shared.profile();
        let config = DiscoveryConfig {
            device_id: self.shared.identity.summary().device_id.clone(),
            public_key: self.shared.identity.verifying_key_bytes(),
            name: name.to_string(),
            platform: profile.platform,
            quic_port: self.shared.listen_port,
            tcp_port: Some(self.shared.listen_port),
        };
        let cancel = CancelFlag::new();
        let handle = discovery::spawn_discovery(
            generation,
            config,
            cancel.clone(),
            self.shared.updates_tx.clone(),
        );
        let mut ctl = self
            .discovery_ctl
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *ctl = Some((cancel, handle, name.to_string()));
    }

    /// Starts a send to a currently discovered device. Validates/builds the
    /// manifest before returning so obvious input errors surface immediately.
    pub async fn send_files(
        self: &Arc<Self>,
        device_id: String,
        paths: Vec<String>,
    ) -> CoreResult<TransferView> {
        let peer = {
            let state = lock_state(&self.shared);
            state
                .peers
                .values()
                .find(|peer| peer.public.device_id == device_id)
                .cloned()
        };
        let Some(peer) = peer else {
            return Err(CoreError::Validation(
                "That device is no longer nearby. Make sure Nerf is open on it and both devices are on the same Wi-Fi network."
                    .into(),
            ));
        };

        let manifest = tokio::task::spawn_blocking(move || build_manifest(&paths))
            .await
            .map_err(|err| CoreError::Task(err.to_string()))?
            .map_err(CoreError::Validation)?;

        let settings = self.shared.settings.read().await.clone();
        let allow_tcp_fallback = settings.network.tcp_fallback;

        let id = Uuid::new_v4().to_string();
        let cancel = CancelFlag::new();
        let pause = PauseFlag::new();
        let now = unix_time_ms();
        let view = TransferView {
            id: id.clone(),
            direction: TransferDirection::Send,
            peer: PeerRef {
                device_id: peer.public.device_id.clone(),
                name: peer.public.name.clone(),
                platform: peer.public.platform.clone(),
            },
            status: TransferStatus::Connecting,
            message: None,
            connection_method: None,
            items: manifest.top_level.clone(),
            total_bytes: manifest.total_bytes,
            transferred_bytes: 0,
            total_files: manifest.total_files,
            completed_files: 0,
            speed_bytes_per_sec: 0,
            created_at_unix_ms: now,
            finished_at_unix_ms: None,
            save_dir: None,
            paused_by: None,
            can_resume: false,
            route: TransferRoute::Lan,
        };
        if !insert_transfer(
            &self.shared,
            view.clone(),
            cancel.clone(),
            pause.clone(),
            manifest.source_paths.clone(),
        ) {
            return Err(CoreError::Network(
                "Nerf couldn't allocate a transfer ID.".into(),
            ));
        }

        let shared = self.shared.clone();
        let transfer_id = id.clone();
        let peer_ref = view.peer.clone();
        tokio::spawn(async move {
            sender::run_send(
                shared,
                transfer_id,
                peer_ref,
                manifest,
                cancel,
                pause,
                sender::SendDial::Lan {
                    peer: Box::new(peer),
                    allow_tcp_fallback,
                },
            )
            .await;
        });

        Ok(view)
    }

    /// Accepts or declines a pending incoming request.
    pub fn respond_to_request(&self, request_id: &str, accept: bool) -> CoreResult<()> {
        let (decision, snapshot) = {
            let mut state = lock_state(&self.shared);
            let Some(slot) = state.incoming.remove(request_id) else {
                return Err(CoreError::Validation(
                    "That request is no longer available. It may have expired or already been answered."
                        .into(),
                ));
            };
            let snapshot = self.shared.build_snapshot(&state);
            (slot.decision, snapshot)
        };
        self.shared.watch.send_replace(snapshot);
        decision.send(accept).map_err(|_| {
            CoreError::Validation(
                "The sender disconnected before your response could be delivered.".into(),
            )
        })
    }

    /// Pauses an active transfer. The task confirms the state and tells the
    /// other side; the watch flag also wakes a task waiting on the peer.
    pub fn pause_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        let snapshot = {
            let mut state = lock_state(&self.shared);
            let Some(slot) = state.transfers.get_mut(transfer_id) else {
                return Err(CoreError::Validation(
                    "That transfer is no longer available.".into(),
                ));
            };
            if slot.view.status != TransferStatus::Transferring {
                return Err(CoreError::Validation(
                    "Only a transfer that is currently moving data can be paused.".into(),
                ));
            }
            let Some(pause) = &slot.pause else {
                return Err(CoreError::Validation(
                    "That transfer can't be paused right now.".into(),
                ));
            };
            pause.pause();
            slot.view.status = TransferStatus::Paused;
            slot.view.paused_by = Some(PauseOrigin::Local);
            slot.view.speed_bytes_per_sec = 0;
            self.shared.build_snapshot(&state)
        };
        self.shared.watch.send_replace(snapshot);
        Ok(())
    }

    /// Resumes a transfer paused by this device.
    pub fn resume_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        let snapshot = {
            let mut state = lock_state(&self.shared);
            let Some(slot) = state.transfers.get_mut(transfer_id) else {
                return Err(CoreError::Validation(
                    "That transfer is no longer available.".into(),
                ));
            };
            if slot.view.status != TransferStatus::Paused {
                return Err(CoreError::Validation("That transfer isn't paused.".into()));
            }
            if slot.view.paused_by == Some(PauseOrigin::Remote) {
                return Err(CoreError::Validation(
                    "This transfer was paused by the other device. Ask them to resume it.".into(),
                ));
            }
            let Some(pause) = &slot.pause else {
                return Err(CoreError::Validation(
                    "That transfer can't be resumed right now.".into(),
                ));
            };
            pause.resume();
            slot.view.status = TransferStatus::Transferring;
            slot.view.paused_by = None;
            self.shared.build_snapshot(&state)
        };
        self.shared.watch.send_replace(snapshot);
        Ok(())
    }

    /// Requests cancellation of an active or paused transfer.
    pub fn cancel_transfer(&self, transfer_id: &str) -> CoreResult<()> {
        let state = lock_state(&self.shared);
        let Some(slot) = state.transfers.get(transfer_id) else {
            return Err(CoreError::Validation(
                "That transfer is no longer available.".into(),
            ));
        };
        if slot.view.status.is_terminal() {
            return Err(CoreError::Validation(
                "That transfer has already finished.".into(),
            ));
        }
        match slot.view.status {
            TransferStatus::Connecting | TransferStatus::Transferring | TransferStatus::Paused => {
                if let Some(cancel) = &slot.cancel {
                    cancel.cancel();
                    return Ok(());
                }
                Err(CoreError::Validation(
                    "That transfer can't be canceled right now.".into(),
                ))
            }
            TransferStatus::WaitingForApproval => Err(CoreError::Validation(
                "Wait for the recipient to accept or decline this request.".into(),
            )),
            TransferStatus::Verifying => Err(CoreError::Validation(
                "Nerf is verifying the received files and can't cancel now.".into(),
            )),
            _ => Err(CoreError::Validation(
                "That transfer has already finished.".into(),
            )),
        }
    }

    /// Retries a failed outgoing transfer, resuming from the receiver's
    /// verified chunk offsets when it still has the partial workspace.
    pub async fn retry_transfer(self: &Arc<Self>, transfer_id: &str) -> CoreResult<TransferView> {
        let (resume, peer) = {
            let state = lock_state(&self.shared);
            let Some(resume) = state.sender_resumes.get(transfer_id).cloned() else {
                return Err(CoreError::Validation(
                    "That transfer can't be resumed. The saved resume state is no longer available."
                        .into(),
                ));
            };
            if let Some(slot) = state.transfers.get(transfer_id) {
                if slot.view.status != TransferStatus::Failed || !slot.view.can_resume {
                    return Err(CoreError::Validation(
                        "Only an interrupted or failed transfer can be retried.".into(),
                    ));
                }
            }
            if resume.route == TransferRoute::Internet {
                return Err(CoreError::Validation(
                    "That transfer ran over the internet. Open Internet transfer and resume it with a new invitation code."
                        .into(),
                ));
            }
            let Some(peer) = state
                .peers
                .values()
                .find(|peer| peer.public.device_id == resume.peer.device_id)
                .cloned()
            else {
                return Err(CoreError::Validation(format!(
                    "\"{}\" isn't nearby right now. Reconnect both devices to the same network and try again.",
                    resume.peer.name
                )));
            };
            (resume, peer)
        };

        let settings = self.shared.settings.read().await.clone();
        let allow_tcp_fallback = settings.network.tcp_fallback;
        let id = transfer_id.to_string();
        let cancel = CancelFlag::new();
        let pause = PauseFlag::new();
        let view = TransferView {
            id: id.clone(),
            direction: TransferDirection::Send,
            peer: resume.peer.clone(),
            status: TransferStatus::Connecting,
            message: None,
            connection_method: None,
            items: resume.plan.top_level.clone(),
            total_bytes: resume.plan.total_bytes,
            transferred_bytes: 0,
            total_files: resume.plan.total_files,
            completed_files: 0,
            speed_bytes_per_sec: 0,
            created_at_unix_ms: unix_time_ms(),
            finished_at_unix_ms: None,
            save_dir: None,
            paused_by: None,
            can_resume: false,
            route: TransferRoute::Lan,
        };
        upsert_transfer(
            &self.shared,
            view.clone(),
            cancel.clone(),
            pause.clone(),
            resume.plan.source_paths.clone(),
        );
        remove_history_record(&self.shared, &id).await;

        let shared = self.shared.clone();
        let plan = resume.plan.clone();
        let peer_ref = resume.peer.clone();
        tokio::spawn(async move {
            sender::run_send(
                shared,
                id,
                peer_ref,
                plan,
                cancel,
                pause,
                sender::SendDial::Lan {
                    peer: Box::new(peer),
                    allow_tcp_fallback,
                },
            )
            .await;
        });
        Ok(view)
    }

    /// Discards partial files held for a failed incoming transfer and clears
    /// its resume flag.
    pub async fn discard_partial(&self, transfer_id: &str) -> CoreResult<()> {
        let session = {
            let mut state = lock_state(&self.shared);
            state.receive_sessions.remove(transfer_id)
        };
        let Some(mut session) = session else {
            return Err(CoreError::Validation(
                "There are no saved partial files for that transfer.".into(),
            ));
        };
        session.workspace.cleanup().await;

        let (snapshot, history_copy) = {
            let mut state = lock_state(&self.shared);
            if let Some(slot) = state.transfers.get_mut(transfer_id) {
                slot.view.can_resume = false;
                slot.view.message = Some("Partial files were discarded.".into());
            }
            if let Some(record) = state
                .history
                .iter_mut()
                .find(|record| record.id == transfer_id)
            {
                record.can_resume = false;
                if record.status == TransferStatus::Failed {
                    record.message = Some("Partial files were discarded.".into());
                }
            }
            let history_copy = state.history.clone();
            (self.shared.build_snapshot(&state), history_copy)
        };
        self.shared.watch.send_replace(snapshot);
        history::save_history(
            &self.shared.history_path,
            &self.shared.history_save_lock,
            &history_copy,
        )
        .await;
        save_receive_sessions(&self.shared).await;
        Ok(())
    }

    pub async fn create_pairing_invite(&self) -> CoreResult<PairingInviteView> {
        pairing::create_invite(&self.shared)
    }

    pub fn cancel_pairing_invite(&self) -> CoreResult<()> {
        pairing::cancel_invite(&self.shared)
    }

    pub async fn pair_with_device(&self, device_id: &str, code: &str) -> CoreResult<TrustedDevice> {
        pairing::pair_with_device(&self.shared, device_id, code).await
    }

    pub async fn remove_trusted_device(&self, device_id: &str) -> CoreResult<()> {
        let (snapshot, devices) = {
            let mut state = lock_state(&self.shared);
            let before = state.trusted.len();
            state.trusted.retain(|device| device.device_id != device_id);
            if state.trusted.len() == before {
                return Err(CoreError::Validation(
                    "That device isn't in your trusted list.".into(),
                ));
            }
            let devices = state.trusted.clone();
            (self.shared.build_snapshot(&state), devices)
        };
        self.shared.watch.send_replace(snapshot);
        trusted::save_trusted(
            &self.shared.trusted_path,
            &self.shared.trusted_save_lock,
            &devices,
        )
        .await;
        Ok(())
    }

    /// Validates `paths` and creates a metadata-only internet invitation code.
    /// Nothing is sent until a response code from the other device is applied.
    pub async fn create_internet_invite(
        &self,
        paths: Vec<String>,
    ) -> CoreResult<InternetInviteView> {
        internet::create_internet_invite(&self.shared, paths).await
    }

    pub async fn create_internet_resume_invite(
        &self,
        transfer_id: &str,
    ) -> CoreResult<InternetInviteView> {
        internet::create_internet_resume_invite(&self.shared, transfer_id).await
    }

    pub async fn accept_internet_invite(
        &self,
        invitation_code: String,
    ) -> CoreResult<InternetInviteView> {
        internet::accept_internet_invite(&self.shared, invitation_code).await
    }

    pub async fn complete_internet_invite(
        &self,
        response_code: String,
    ) -> CoreResult<TransferView> {
        internet::complete_internet_invite(&self.shared, response_code).await
    }

    pub fn cancel_internet_invite(&self) -> CoreResult<()> {
        internet::cancel_internet(&self.shared)
    }

    pub async fn shutdown(&self) {
        let _ = internet::cancel_internet(&self.shared);
        self.shared.root_cancel.cancel();
        let previous = {
            let mut ctl = self
                .discovery_ctl
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            ctl.take()
        };
        if let Some((cancel, handle, _)) = previous {
            cancel.cancel();
            let _ = timeout(Duration::from_secs(2), handle).await;
        }
        let handles = {
            let mut tasks = self
                .tasks
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *tasks)
        };
        for handle in handles {
            handle.abort();
        }
        discovery::settle_shutdown().await;
    }
}

impl Drop for NetworkEngine {
    fn drop(&mut self) {
        self.shared.root_cancel.cancel();
        let ctl = self
            .discovery_ctl
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some((cancel, handle, _)) = ctl {
            cancel.cancel();
            handle.abort();
        }
        if let Ok(mut tasks) = self.tasks.lock() {
            for handle in tasks.drain(..) {
                handle.abort();
            }
        }
    }
}

fn spawn_update_consumer(
    shared: Arc<NetworkShared>,
    mut updates: mpsc::UnboundedReceiver<DiscoveryUpdate>,
    cancel: CancelFlag,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                update = updates.recv() => {
                    let Some(update) = update else { break };
                    apply_discovery_update(&shared, update);
                }
            }
        }
    })
}

fn apply_discovery_update(shared: &NetworkShared, update: DiscoveryUpdate) {
    let changed = {
        let mut state = lock_state(shared);
        let generation = state.discovery_generation;
        let enabled = state.discovery_enabled;
        if !enabled {
            return;
        }
        match update {
            DiscoveryUpdate::Resolved {
                generation: update_generation,
                fullname,
                peer,
            } => {
                if update_generation != generation {
                    return;
                }
                let changed = state
                    .peers
                    .get(&fullname)
                    .map(|existing| existing.public != peer.public)
                    .unwrap_or(true);
                state.peers.insert(fullname, peer);
                changed
            }
            DiscoveryUpdate::Removed {
                generation: update_generation,
                fullname,
            } => {
                if update_generation != generation {
                    return;
                }
                state.peers.remove(&fullname).is_some()
            }
        }
    };
    if changed {
        shared.publish();
    }
}

pub(super) fn describe_wire_error(context: &str, err: WireError) -> String {
    match err {
        WireError::Closed => "The connection was interrupted.".to_string(),
        WireError::Timeout => "The other device stopped responding.".to_string(),
        WireError::Protocol => "The other device sent an unexpected message.".to_string(),
        WireError::TooLarge => "The other device sent more data than Nerf accepts.".to_string(),
        WireError::Io(detail) => format!("{context}: {detail}"),
        WireError::Message(message) => message,
    }
}

#[cfg(test)]
mod tests;
