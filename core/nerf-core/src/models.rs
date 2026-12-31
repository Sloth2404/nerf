use serde::{Deserialize, Serialize};

use crate::configuration::AppSettings;
use crate::device_identity::IdentitySummary;

pub const APP_NAME: &str = "Nerf";

/// Build facts shown in About and the title bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub stage: u8,
    pub stage_name: String,
    pub platform: String,
    pub arch: String,
}

/// Honest feature switches driven by the core, never by hard-coded UI state.
///
/// Each flag turns on only when the stage that implements and tests it ships.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreCapabilities {
    pub nearby_discovery: bool,
    pub lan_transfer: bool,
    pub internet_p2p: bool,
    pub qr_pairing: bool,
    pub transfer_resume: bool,
}

impl CoreCapabilities {
    /// Stage 6 keeps the full Stage 4 capability set and adds signed software
    /// updates on Windows plus an Android/JNI shell (Android UI capabilities
    /// are reported by the Android shell, not by core flags). No relay or cloud
    /// content path for user files exists.
    pub const fn stage_six() -> Self {
        Self {
            nearby_discovery: true,
            lan_transfer: true,
            internet_p2p: true,
            qr_pairing: true,
            transfer_resume: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Engine view models (serialized to every shell and persisted for history)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerRef {
    pub device_id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportMethod {
    Quic,
    Tcp,
}

impl TransportMethod {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Quic => "QUIC",
            Self::Tcp => "TCP",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferItemKind {
    File,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferItemSummary {
    pub name: String,
    pub kind: TransferItemKind,
    /// File size, or total size for a top-level folder. Always populated for
    /// engine-created summaries; optional for forward compatibility.
    pub size_bytes: Option<u64>,
}

/// A device currently visible on the local network via mDNS.
///
/// Only public discovery data is exposed to shells. Socket addresses stay in
/// the core.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NearbyDevice {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub methods: Vec<TransportMethod>,
    /// True when this device ID + public key is in the local trusted store.
    #[serde(default)]
    pub trusted: bool,
}

/// A device the user has explicitly paired with this PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedDevice {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub public_key: String,
    pub trusted_at_unix_ms: u64,
}

/// A one-time pairing invite currently being shown on this PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInviteView {
    /// Eight characters from an unambiguous alphabet, shown as XXXX-XXXX.
    pub code: String,
    /// `nerf://pair?...` URI encoded in the QR code.
    pub uri: String,
    pub expires_at_unix_ms: u64,
}

/// A secure incoming request waiting for the local user's explicit decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingRequest {
    pub id: String,
    pub from: PeerRef,
    pub items: Vec<TransferItemSummary>,
    pub total_bytes: u64,
    pub total_files: u32,
    pub folder_count: u32,
    pub created_at_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferDirection {
    Send,
    Receive,
}

/// How a transfer reached its peer: on the local network or directly across
/// the internet using an exchanged P2P invitation. Neither route relays file
/// bytes through a server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferRoute {
    #[default]
    Lan,
    Internet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InternetInviteRole {
    /// Shown by the initiating device; the other device turns it into a response.
    Invite,
    /// Produced by the joining device and pasted back into the initiating device.
    Response,
}

/// A pending internet connection code (invite or response), shown in the UI
/// while the two devices are exchanging connection metadata out-of-band.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InternetInviteView {
    pub id: String,
    pub role: InternetInviteRole,
    /// Signed, copy-and-paste connection code. Carries only identity, candidate
    /// addresses, and timestamps - never file names or contents.
    pub code: String,
    pub expires_at_unix_ms: u64,
    /// Candidate socket addresses (reflexive first, then local LAN addresses).
    pub candidates: Vec<String>,
    /// Reflexive address discovered via STUN, when one was found.
    pub public_address: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InternetSessionView {
    /// Host waiting for the other device's response code.
    pub outgoing: Option<InternetInviteView>,
    /// Joiner waiting for the host to connect using the response code.
    pub joining: Option<InternetInviteView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferStatus {
    Connecting,
    WaitingForApproval,
    Transferring,
    Paused,
    Verifying,
    Completed,
    Failed,
    Rejected,
    Canceled,
}

/// Who paused a transfer, from the local shell's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PauseOrigin {
    Local,
    Remote,
}

impl TransferStatus {
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Rejected | Self::Canceled
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferView {
    pub id: String,
    pub direction: TransferDirection,
    pub peer: PeerRef,
    pub status: TransferStatus,
    pub message: Option<String>,
    pub connection_method: Option<TransportMethod>,
    pub items: Vec<TransferItemSummary>,
    pub total_bytes: u64,
    pub transferred_bytes: u64,
    pub total_files: u32,
    pub completed_files: u32,
    pub speed_bytes_per_sec: u64,
    pub created_at_unix_ms: u64,
    pub finished_at_unix_ms: Option<u64>,
    /// Destination folder for a received transfer.
    pub save_dir: Option<String>,
    /// Set while the transfer is paused.
    pub paused_by: Option<PauseOrigin>,
    /// True when a failed/interrupted send can be retried from verified chunks
    /// (or a failed receive is holding partial data for the sender to resume).
    pub can_resume: bool,
    /// LAN or direct internet transfer.
    #[serde(default)]
    pub route: TransferRoute,
}

impl TransferView {
    pub fn is_active(&self) -> bool {
        !self.status.is_terminal()
    }
}

/// Locally persisted record of a finished transfer. Used by the History screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: String,
    pub direction: TransferDirection,
    pub peer: PeerRef,
    pub items: Vec<TransferItemSummary>,
    pub total_bytes: u64,
    pub total_files: u32,
    pub status: TransferStatus,
    pub message: Option<String>,
    pub connection_method: Option<TransportMethod>,
    pub started_at_unix_ms: u64,
    pub finished_at_unix_ms: u64,
    /// Destination folder for a received transfer.
    pub save_dir: Option<String>,
    /// Original top-level paths for a sent transfer, so it can be staged again.
    pub source_paths: Vec<String>,
    /// True when a failed send has saved resume state or a failed receive is
    /// holding partial files for resume.
    #[serde(default)]
    pub can_resume: bool,
    /// LAN or direct internet transfer.
    #[serde(default)]
    pub route: TransferRoute,
}

/// Complete live view of Nerf's Stage 2 engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSnapshot {
    pub discovery_enabled: bool,
    pub listen_port: u16,
    pub devices: Vec<NearbyDevice>,
    pub incoming_requests: Vec<IncomingRequest>,
    pub transfers: Vec<TransferView>,
    pub history: Vec<HistoryRecord>,
    pub trusted_devices: Vec<TrustedDevice>,
    pub pairing_invite: Option<PairingInviteView>,
    #[serde(default)]
    pub internet: InternetSessionView,
}

impl EngineSnapshot {
    pub fn empty(discovery_enabled: bool, listen_port: u16) -> Self {
        Self {
            discovery_enabled,
            listen_port,
            devices: Vec::new(),
            incoming_requests: Vec::new(),
            transfers: Vec::new(),
            history: Vec::new(),
            trusted_devices: Vec::new(),
            pairing_invite: None,
            internet: InternetSessionView::default(),
        }
    }
}

/// Complete state delivered to a UI shell after startup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub app: AppInfo,
    pub identity: IdentitySummary,
    pub settings: AppSettings,
    pub capabilities: CoreCapabilities,
    pub engine: EngineSnapshot,
}
