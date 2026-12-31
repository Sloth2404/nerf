//! Wire protocol shared by the QUIC primary transport and TCP fallback.
//!
//! Every message is carried in a typed, length-prefixed frame:
//! `[kind: u8][length: u32 big-endian][payload]`.
//! Control payloads are JSON; chunk payloads are raw file bytes.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PROTOCOL_VERSION: u16 = 2;
pub const SERVICE_TYPE: &str = "_nerf._udp.local.";
pub const ALPN: &[u8] = b"nerf/2";
pub const DEFAULT_LISTEN_PORT: u16 = 47474;
pub const CHUNK_SIZE: usize = 1024 * 1024;
/// Chunk frame payload header: entry_index (u32) + offset (u64) +
/// data_len (u32) + SHA-256 of data (32 bytes).
pub const CHUNK_HEADER_LEN: usize = 4 + 8 + 4 + 32;
pub const MAX_CHUNK_DATA: usize = 2 * 1024 * 1024;
pub const PAIRING_CODE_LEN: usize = 8;
pub const PAIRING_INVITE_TTL_SECS: u64 = 300;
pub const PAIRING_MAX_ATTEMPTS: u8 = 5;

pub const FRAME_CONTROL: u8 = 1;
pub const FRAME_CHUNK: u8 = 2;

pub const MAX_HANDSHAKE_FRAME: usize = 16 * 1024;
pub const MAX_REQUEST_FRAME: usize = 4 * 1024 * 1024;
pub const MAX_CONTROL_FRAME: usize = 64 * 1024;

pub const MAX_MANIFEST_ENTRIES: usize = 10_000;
pub const MAX_MANIFEST_FILES: usize = 5_000;
pub const MAX_MANIFEST_TOP_LEVEL: usize = 512;
pub const MAX_PATH_BYTES: usize = 1024;
pub const MAX_PATH_DEPTH: usize = 32;

pub const CONNECT_TIMEOUT_SECS: u64 = 4;
pub const HANDSHAKE_TIMEOUT_SECS: u64 = 8;
pub const REQUEST_TIMEOUT_SECS: u64 = 15;
pub const APPROVAL_TIMEOUT_SECS: u64 = 180;
pub const RESULT_TIMEOUT_SECS: u64 = 45;
pub const ACK_TIMEOUT_SECS: u64 = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirePeer {
    pub device_id: String,
    pub public_key: String,
    pub name: String,
    pub platform: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestKind {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    /// Path relative to the transfer root using `/` separators. The first
    /// segment is always one of the top-level selected item names.
    pub path: String,
    pub kind: ManifestKind,
    /// File size in bytes; zero for directories.
    pub size: u64,
}

/// Verified progress for one manifest file, used to resume a transfer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeFileState {
    /// Contiguous bytes whose chunk hashes have been verified on the receiver.
    pub verified_bytes: u64,
    /// True once the whole-file SHA-256 and size have also been verified.
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ControlMessage {
    ClientHello {
        protocol: u16,
        target_device_id: String,
        client: WirePeer,
        nonce: String,
    },
    ServerHello {
        protocol: u16,
        server: WirePeer,
        client_nonce: String,
        server_nonce: String,
    },
    ClientAuth {
        signature: String,
    },
    ServerAuth {
        signature: String,
    },
    TransferRequest {
        request_id: String,
        entries: Vec<ManifestEntry>,
        total_bytes: u64,
    },
    RequestDecision {
        accepted: bool,
        reason: Option<String>,
        /// Present when resuming an interrupted transfer: per-file verified
        /// state in manifest file order. `None` starts every file at zero.
        #[serde(default)]
        resume: Option<Vec<ResumeFileState>>,
    },
    Paused,
    Resumed,
    PairingRequest {
        code: String,
    },
    PairingResponse {
        accepted: bool,
        reason: Option<String>,
    },
    FileEnd {
        index: u32,
        sha256: String,
        size: u64,
    },
    TransferComplete {
        files: u32,
        total_bytes: u64,
    },
    TransferResult {
        ok: bool,
        error: Option<String>,
    },
    Ack,
    Cancel {
        reason: String,
    },
}

pub fn random_nonce() -> [u8; 32] {
    let mut nonce = [0u8; 32];
    OsRng.fill_bytes(&mut nonce);
    nonce
}

pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn decode_public_key(encoded: &str) -> Option<[u8; 32]> {
    let decoded = STANDARD.decode(encoded).ok()?;
    decoded.try_into().ok()
}

pub fn decode_signature(encoded: &str) -> Option<[u8; 64]> {
    let decoded = STANDARD.decode(encoded).ok()?;
    decoded.try_into().ok()
}

/// Device ID derived from a raw Ed25519 public key: first 16 bytes of
/// SHA-256(public key), lowercase hex.
pub fn device_id_from_public_key(public_key: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key);
    let mut out = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Checks that `device_id` really is the identifier of `public_key`.
pub fn device_id_matches_key(device_id: &str, public_key: &[u8; 32]) -> bool {
    device_id_from_public_key(public_key) == device_id
}

/// Verifies an Ed25519 signature over `payload` using a raw public key.
pub fn verify_signature(public_key: &[u8; 32], payload: &[u8], signature: &[u8; 64]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(public_key) else {
        return false;
    };
    let signature = Signature::from_bytes(signature);
    key.verify(payload, &signature).is_ok()
}

/// Transcript signed by each peer during the application-level handshake.
/// Binding both nonces and both device IDs prevents replay and identity swaps.
pub fn auth_payload(
    role: &str,
    protocol: u16,
    client_device_id: &str,
    server_device_id: &str,
    client_nonce: &[u8; 32],
    server_nonce: &[u8; 32],
) -> Vec<u8> {
    format!(
        "nerf-auth-v2|{role}|{protocol}|{client_device_id}|{server_device_id}|{}|{}",
        encode_base64(client_nonce),
        encode_base64(server_nonce)
    )
    .into_bytes()
}

/// Header of a chunk frame. `data` is the bytes following the 48-byte header.
pub fn encode_chunk_payload(
    entry_index: u32,
    offset: u64,
    sha256: &[u8; 32],
    data: &[u8],
) -> Vec<u8> {
    let mut payload = Vec::with_capacity(CHUNK_HEADER_LEN + data.len());
    payload.extend_from_slice(&entry_index.to_be_bytes());
    payload.extend_from_slice(&offset.to_be_bytes());
    payload.extend_from_slice(&(data.len() as u32).to_be_bytes());
    payload.extend_from_slice(sha256);
    payload.extend_from_slice(data);
    payload
}

#[derive(Clone, Copy, Debug)]
pub struct ChunkView<'a> {
    pub entry_index: u32,
    pub offset: u64,
    pub sha256: [u8; 32],
    pub data: &'a [u8],
}

/// Parses and bounds-checks a chunk frame payload.
pub fn decode_chunk_payload(payload: &[u8]) -> Option<ChunkView<'_>> {
    if payload.len() < CHUNK_HEADER_LEN {
        return None;
    }
    let entry_index = u32::from_be_bytes(payload[0..4].try_into().ok()?);
    let offset = u64::from_be_bytes(payload[4..12].try_into().ok()?);
    let data_len = u32::from_be_bytes(payload[12..16].try_into().ok()?) as usize;
    if data_len == 0 || data_len > MAX_CHUNK_DATA || payload.len() != CHUNK_HEADER_LEN + data_len {
        return None;
    }
    let sha256: [u8; 32] = payload[16..48].try_into().ok()?;
    let data = &payload[CHUNK_HEADER_LEN..];
    Some(ChunkView {
        entry_index,
        offset,
        sha256,
        data,
    })
}

/// Normalizes a pairing code by removing spaces/hyphens and uppercasing it.
pub fn normalize_pairing_code(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() != PAIRING_CODE_LEN
        || !cleaned
            .bytes()
            .all(|b| b.is_ascii_uppercase() || (b'2'..=b'9').contains(&b))
    {
        return None;
    }
    Some(cleaned)
}

/// Generates an 8-character code from a 32-symbol alphabet (40 bits).
pub fn generate_pairing_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; PAIRING_CODE_LEN];
    OsRng.fill_bytes(&mut bytes);
    bytes
        .iter()
        .map(|byte| ALPHABET[(*byte as usize) % ALPHABET.len()] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_messages_round_trip_through_tagged_json() {
        let message = ControlMessage::TransferRequest {
            request_id: "abc".into(),
            entries: vec![
                ManifestEntry {
                    path: "Album".into(),
                    kind: ManifestKind::Directory,
                    size: 0,
                },
                ManifestEntry {
                    path: "Album/photo.jpg".into(),
                    kind: ManifestKind::File,
                    size: 42,
                },
            ],
            total_bytes: 42,
        };
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.contains("\"type\":\"transferRequest\""));
        let decoded: ControlMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, message);
    }

    #[test]
    fn pairing_codes_are_normalized_and_generated_from_clear_alphabet() {
        assert_eq!(normalize_pairing_code(" abcd-efgh ").unwrap(), "ABCDEFGH");
        assert!(normalize_pairing_code("ABCD-EFG").is_none());
        assert!(normalize_pairing_code("ABCD-EFG0").is_none());
        for _ in 0..64 {
            let code = generate_pairing_code();
            assert_eq!(code.len(), PAIRING_CODE_LEN);
            assert!(
                code.bytes()
                    .all(|b| !matches!(b, b'I' | b'O' | b'0' | b'1'))
            );
            assert_eq!(normalize_pairing_code(&code).unwrap(), code);
        }
    }

    #[test]
    fn auth_payloads_distinguish_roles_and_nonces() {
        let c = [1u8; 32];
        let s = [2u8; 32];
        let client = auth_payload("client", 1, "a", "b", &c, &s);
        let server = auth_payload("server", 1, "a", "b", &c, &s);
        assert_ne!(client, server);
        assert_ne!(client, auth_payload("client", 1, "a", "b", &c, &[3u8; 32]));
    }
}
