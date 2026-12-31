//! # Nerf Core
//!
//! Platform-independent foundation for Nerf's file-transfer engine.
//!
//! Provides:
//! - persistent, validated application settings and network preferences;
//! - a long-lived Ed25519 device identity behind a platform `SecretStore`;
//! - mDNS discovery and direct LAN transfer over QUIC with TLS-over-TCP
//!   fallback (files never pass through a relay or cloud service);
//! - per-chunk SHA-256 verification, pause/resume, verified-chunk resume after
//!   interruption or restart, pairing codes and trusted devices;
//! - direct internet P2P over STUN + UDP hole punching with manually exchanged
//!   metadata-only connection codes and no relay fallback;
//! - live progress snapshots and local-only transfer history.

pub mod configuration;
pub mod device_identity;
pub mod engine;
pub mod error;
pub mod models;
pub mod secure_store;
pub mod storage;

mod discovery;
mod handshake;
mod network;
mod protocol;
mod sync;
mod tls;
mod transfer;
mod wire;

pub use configuration::{
    Accent, AppSettings, AppearancePatch, AppearanceSettings, NetworkPatch, NetworkSettings,
    SettingsPatch, Theme, UpdatePatch, UpdateSettings,
};
pub use device_identity::{DeviceIdentity, IdentitySummary};
pub use engine::{CoreOptions, NerfCore};
pub use error::{CoreError, CoreResult};
pub use models::{
    APP_NAME, AppInfo, BootstrapPayload, CoreCapabilities, EngineSnapshot, HistoryRecord,
    IncomingRequest, InternetInviteRole, InternetInviteView, InternetSessionView, NearbyDevice,
    PairingInviteView, PauseOrigin, PeerRef, TransferDirection, TransferItemKind,
    TransferItemSummary, TransferRoute, TransferStatus, TransferView, TransportMethod,
    TrustedDevice,
};
pub use secure_store::{SecretStore, SecretStoreError, platform_secret_store};
