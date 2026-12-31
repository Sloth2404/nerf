//! Stage 4: direct internet P2P over STUN + UDP hole punching with
//! manually exchanged, signed, metadata-only connection codes.
//!
//! No server is involved and no file bytes or file names ever appear in a
//! connection code or touch a third party. Two devices exchange an invitation
//! and a response through any channel the user already trusts, open pinholes in
//! their own NATs by sending UDP probes to each other's candidates, and then
//! run the normal Nerf QUIC/TLS protocol directly between themselves. If a
//! direct path cannot be established the transfer fails with a clear message;
//! there is no relay fallback.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;
use uuid::Uuid;

use super::sender::{self, SendDial};
use super::server;
use super::{NetworkShared, insert_transfer, lock_state, remove_history_record, upsert_transfer};
use crate::discovery::local_ipv4_addresses;
use crate::error::{CoreError, CoreResult};
use crate::models::{
    InternetInviteRole, InternetInviteView, PeerRef, TransferDirection, TransferRoute,
    TransferStatus, TransferView,
};
use crate::protocol::{
    CONNECT_TIMEOUT_SECS, HANDSHAKE_TIMEOUT_SECS, decode_public_key, device_id_matches_key,
    verify_signature,
};
use crate::storage::unix_time_ms;
use crate::sync::{CancelFlag, PauseFlag};
use crate::tls::{self, TlsIdentity};
use crate::transfer::ManifestPlan;
use crate::wire::{Wire, WireError};

/// How long an invitation or response code stays valid.
pub(super) const INVITE_TTL_MS: u64 = 10 * 60 * 1000;
/// How long a completed dial keeps trying candidate addresses.
const DIAL_TIMEOUT_SECS: u64 = 12;
const PUNCH_INTERVAL_MS: u64 = 120;
const MAX_CANDIDATES: usize = 8;
const MAX_CODE_LEN: usize = 8192;
const CODE_VERSION: u8 = 1;
const PREFIX_INVITE: &str = "NERF4-INVITE-1";
const PREFIX_RESPONSE: &str = "NERF4-RESPONSE-1";
const STUN_MAGIC_COOKIE: u32 = 0x2112_A442;
const STUN_BINDING_REQUEST: u16 = 0x0001;
const STUN_BINDING_SUCCESS: u16 = 0x0101;
const STUN_ATTR_MAPPED_ADDRESS: u16 = 0x0001;
const STUN_ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;
const STUN_TIMEOUT_MS: u64 = 1100;
const PUNCH_PAYLOAD: &[u8] = b"NERF-PUNCH-4";

/// Default public STUN servers used only when the user explicitly creates or
/// accepts an internet invitation. Override with `NERF_STUN_SERVERS`
/// (`host:port,host:port`) for self-hosted STUN or local testing.
pub(super) const DEFAULT_STUN_SERVERS: [&str; 2] =
    ["stun.l.google.com:19302", "stun.cloudflare.com:3478"];

pub(super) fn configured_stun_servers() -> Vec<String> {
    if let Ok(raw) = std::env::var("NERF_STUN_SERVERS") {
        let servers: Vec<String> = raw
            .split(',')
            .map(|entry| entry.trim().to_string())
            .filter(|entry| !entry.is_empty())
            .collect();
        if !servers.is_empty() {
            return servers;
        }
    }
    DEFAULT_STUN_SERVERS
        .iter()
        .map(|server| server.to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// Connection code format
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum CodeKind {
    Invite,
    Response,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodePayload {
    v: u8,
    kind: CodeKind,
    invite_id: String,
    device_id: String,
    name: String,
    platform: String,
    public_key: String,
    candidates: Vec<String>,
    issued_at_unix_ms: u64,
    expires_at_unix_ms: u64,
}

struct ParsedCode {
    payload: CodePayload,
    public_key: [u8; 32],
    candidates: Vec<SocketAddr>,
}

fn code_prefix(kind: CodeKind) -> &'static str {
    match kind {
        CodeKind::Invite => PREFIX_INVITE,
        CodeKind::Response => PREFIX_RESPONSE,
    }
}

fn signing_input(kind: CodeKind, payload_b64: &str) -> String {
    let label = match kind {
        CodeKind::Invite => "invite",
        CodeKind::Response => "response",
    };
    format!("nerf-internet-v1|{label}|{payload_b64}")
}

fn sanitize_label(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect()
}

fn encode_code(
    identity: &crate::device_identity::DeviceIdentity,
    kind: CodeKind,
    payload: &CodePayload,
) -> CoreResult<String> {
    let bytes = serde_json::to_vec(payload).map_err(|err| {
        CoreError::Validation(format!("Couldn't create the connection code: {err}"))
    })?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(&bytes);
    let signature = identity.sign(signing_input(kind, &payload_b64).as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(signature);
    Ok(format!("{}.{}.{}", code_prefix(kind), payload_b64, sig_b64))
}

fn parse_code(raw: &str, expected: CodeKind, now: u64) -> Result<ParsedCode, String> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err("Paste the connection code first.".into());
    }
    if compact.len() > MAX_CODE_LEN {
        return Err("That connection code is too long to be a Nerf code.".into());
    }
    let mut parts = compact.split('.');
    let (Some(prefix), Some(payload_b64), Some(sig_b64), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("That doesn't look like a Nerf connection code. Paste the whole code.".into());
    };
    if prefix != code_prefix(expected) {
        return Err(match expected {
            CodeKind::Invite => {
                "That's a response code, not an invitation. Paste it on the PC that created the invitation.".into()
            }
            CodeKind::Response => {
                "That's an invitation code, not a response. Paste it on the PC that created the invitation.".into()
            }
        });
    }
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| "That connection code is damaged. Ask for a fresh copy.".to_string())?;
    if payload_bytes.len() > 4096 {
        return Err("That connection code is too large.".into());
    }
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| "That connection code is damaged. Ask for a fresh copy.".to_string())?;
    let signature: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "That connection code is damaged. Ask for a fresh copy.".to_string())?;
    let payload: CodePayload = serde_json::from_slice(&payload_bytes)
        .map_err(|_| "That connection code is damaged. Ask for a fresh copy.".to_string())?;
    if payload.v != CODE_VERSION {
        return Err("That connection code came from an unsupported Nerf version.".into());
    }
    if payload.kind != expected {
        return Err("That connection code has the wrong kind. Ask for a fresh copy.".into());
    }
    let public_key = decode_public_key(&payload.public_key)
        .ok_or_else(|| "The connection code's device key is invalid.".to_string())?;
    if !device_id_matches_key(&payload.device_id, &public_key) {
        return Err("The connection code's device identity doesn't match its key.".into());
    }
    if !verify_signature(
        &public_key,
        signing_input(expected, payload_b64).as_bytes(),
        &signature,
    ) {
        return Err(
            "The connection code's signature didn't verify. It may have been altered or truncated."
                .into(),
        );
    }
    if payload.invite_id.is_empty()
        || payload.invite_id.len() > 64
        || !payload
            .invite_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("The connection code has an invalid session ID.".into());
    }
    if payload.expires_at_unix_ms <= now {
        return Err("That connection code has expired. Create a new invitation.".into());
    }
    if payload.expires_at_unix_ms > now + 24 * 60 * 60 * 1000 {
        return Err("The connection code has an unreasonable expiry time.".into());
    }
    if payload.name.trim().is_empty() || payload.name.chars().count() > 64 {
        return Err("The connection code's device name is invalid.".into());
    }
    if payload.platform.chars().count() > 32 {
        return Err("The connection code's platform is invalid.".into());
    }
    if payload.candidates.is_empty() || payload.candidates.len() > MAX_CANDIDATES {
        return Err("The connection code has an invalid address list.".into());
    }
    let mut candidates = Vec::new();
    for raw_candidate in &payload.candidates {
        let addr: SocketAddr = raw_candidate
            .parse()
            .map_err(|_| "The connection code contains an invalid network address.".to_string())?;
        if !addr.is_ipv4() || addr.port() == 0 {
            return Err("The connection code contains an unsupported network address.".into());
        }
        if !candidates.contains(&addr) {
            candidates.push(addr);
        }
    }
    if candidates.is_empty() {
        return Err("The connection code has no usable network address.".into());
    }
    Ok(ParsedCode {
        payload,
        public_key,
        candidates,
    })
}

// ---------------------------------------------------------------------------
// STUN (RFC 5389 binding request over a dedicated UDP socket)
// ---------------------------------------------------------------------------

fn stun_request(transaction: &[u8; 12]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(20);
    packet.extend_from_slice(&STUN_BINDING_REQUEST.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    packet.extend_from_slice(transaction);
    packet
}

fn parse_stun_response(packet: &[u8], transaction: &[u8; 12]) -> Option<SocketAddr> {
    if packet.len() < 20 {
        return None;
    }
    if u16::from_be_bytes([packet[0], packet[1]]) != STUN_BINDING_SUCCESS {
        return None;
    }
    let msg_len = u16::from_be_bytes([packet[2], packet[3]]) as usize;
    if 20 + msg_len > packet.len() {
        return None;
    }
    if u32::from_be_bytes([packet[4], packet[5], packet[6], packet[7]]) != STUN_MAGIC_COOKIE {
        return None;
    }
    if &packet[8..20] != transaction {
        return None;
    }
    let mut pos = 20usize;
    let end = 20 + msg_len;
    let mut mapped = None;
    while pos + 4 <= end {
        let attr_type = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
        let attr_len = u16::from_be_bytes([packet[pos + 2], packet[pos + 3]]) as usize;
        let value_start = pos + 4;
        let value_end = value_start + attr_len;
        if value_end > end {
            break;
        }
        let value = &packet[value_start..value_end];
        if attr_type == STUN_ATTR_XOR_MAPPED_ADDRESS && value.len() >= 8 && value[1] == 0x01 {
            let cookie = STUN_MAGIC_COOKIE.to_be_bytes();
            let port = u16::from_be_bytes([value[2], value[3]]) ^ (STUN_MAGIC_COOKIE >> 16) as u16;
            let ip = Ipv4Addr::new(
                value[4] ^ cookie[0],
                value[5] ^ cookie[1],
                value[6] ^ cookie[2],
                value[7] ^ cookie[3],
            );
            mapped = Some(SocketAddr::new(IpAddr::V4(ip), port));
        } else if attr_type == STUN_ATTR_MAPPED_ADDRESS
            && mapped.is_none()
            && value.len() >= 8
            && value[1] == 0x01
        {
            let port = u16::from_be_bytes([value[2], value[3]]);
            let ip = Ipv4Addr::new(value[4], value[5], value[6], value[7]);
            mapped = Some(SocketAddr::new(IpAddr::V4(ip), port));
        }
        pos = value_start + ((attr_len + 3) & !3);
    }
    mapped
}

fn resolve_ipv4(server: &str) -> Option<SocketAddr> {
    server
        .to_socket_addrs()
        .ok()?
        .find(|addr| addr.is_ipv4() && addr.port() != 0)
}

/// Queries STUN servers from `socket` and returns the reflexive address a STUN
/// server observed for it. The socket must not be owned by Quinn yet.
fn discover_public_address(socket: &UdpSocket, servers: &[String]) -> Result<SocketAddr, String> {
    let _ = socket.set_read_timeout(Some(Duration::from_millis(STUN_TIMEOUT_MS)));
    let mut last_error = "no STUN servers configured".to_string();
    for server in servers {
        let Some(addr) = resolve_ipv4(server) else {
            last_error = format!("couldn't resolve {server}");
            continue;
        };
        let mut transaction = [0u8; 12];
        OsRng.fill_bytes(&mut transaction);
        if let Err(err) = socket.send_to(&stun_request(&transaction), addr) {
            last_error = format!("{server}: {err}");
            continue;
        }
        let started = Instant::now();
        loop {
            if started.elapsed() > Duration::from_millis(STUN_TIMEOUT_MS) {
                last_error = format!("{server} didn't answer");
                break;
            }
            let mut buffer = [0u8; 256];
            match socket.recv_from(&mut buffer) {
                Ok((length, from)) if from == addr => {
                    if let Some(mapped) = parse_stun_response(&buffer[..length], &transaction) {
                        let _ = socket.set_read_timeout(None);
                        return Ok(mapped);
                    }
                }
                Ok(_) => {}
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    last_error = format!("{server} didn't answer");
                    break;
                }
                Err(err) => {
                    last_error = format!("{server}: {err}");
                    break;
                }
            }
        }
    }
    let _ = socket.set_read_timeout(None);
    Err(last_error)
}

struct Gathered {
    socket: UdpSocket,
    candidates: Vec<SocketAddr>,
    public_address: Option<SocketAddr>,
}

/// Binds a dedicated UDP socket for one internet transfer and gathers
/// candidates: the STUN reflexive address first, then local LAN addresses for
/// the same port. Blocking; always call from `spawn_blocking`.
fn gather_candidates_blocking(servers: &[String]) -> Result<Gathered, String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|err| format!("Nerf couldn't open a direct connection socket: {err}"))?;
    let port = socket
        .local_addr()
        .map_err(|err| format!("Nerf couldn't read the connection socket: {err}"))?
        .port();
    let public_address = discover_public_address(&socket, servers).ok();
    let mut candidates = Vec::new();
    if let Some(addr) = public_address {
        candidates.push(addr);
    }
    for ip in local_ipv4_addresses() {
        let addr = SocketAddr::new(IpAddr::V4(ip), port);
        if !candidates.contains(&addr) {
            candidates.push(addr);
        }
    }
    if candidates.is_empty() {
        return Err(
            "Nerf couldn't find a usable network address. Connect to Wi-Fi or Ethernet and try again."
                .into(),
        );
    }
    candidates.truncate(MAX_CANDIDATES);
    let _ = socket.set_read_timeout(None);
    Ok(Gathered {
        socket,
        candidates,
        public_address,
    })
}

async fn gather_candidates(servers: Vec<String>) -> CoreResult<Gathered> {
    tokio::task::spawn_blocking(move || gather_candidates_blocking(&servers))
        .await
        .map_err(|err| CoreError::Task(err.to_string()))?
        .map_err(CoreError::Validation)
}

// ---------------------------------------------------------------------------
// UDP hole punching and dialing
// ---------------------------------------------------------------------------

fn spawn_puncher(
    socket: UdpSocket,
    targets: Vec<SocketAddr>,
    cancel: CancelFlag,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if cancel.is_cancelled() {
                break;
            }
            for target in &targets {
                let _ = socket.send_to(PUNCH_PAYLOAD, target);
            }
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_millis(PUNCH_INTERVAL_MS)) => {}
            }
        }
    })
}

/// A dedicated client-side P2P socket that stays alive for the send task.
pub(super) struct InternetDial {
    endpoint: quinn::Endpoint,
    punch_socket: UdpSocket,
    pub(super) device_id: String,
    pub(super) server_key: [u8; 32],
    candidates: Vec<SocketAddr>,
}

fn build_client_dial(
    socket: UdpSocket,
    candidates: Vec<SocketAddr>,
    device_id: String,
    server_key: [u8; 32],
) -> CoreResult<InternetDial> {
    let punch_socket = socket.try_clone().map_err(|err| {
        CoreError::Network(format!("Nerf couldn't prepare the P2P socket: {err}"))
    })?;
    let endpoint = quinn::Endpoint::new(
        quinn::EndpointConfig::default(),
        None,
        socket,
        Arc::new(quinn::TokioRuntime),
    )
    .map_err(|err| CoreError::Network(format!("Nerf couldn't open the P2P endpoint: {err}")))?;
    Ok(InternetDial {
        endpoint,
        punch_socket,
        device_id,
        server_key,
        candidates,
    })
}

async fn connect_candidate(
    endpoint: quinn::Endpoint,
    server_key: [u8; 32],
    addr: SocketAddr,
) -> Result<Wire, String> {
    let config = tls::quic_client_config(server_key).map_err(|err| err.to_string())?;
    let connecting = endpoint
        .connect_with(config, addr, "nerf.local")
        .map_err(|err| err.to_string())?;
    let connection = timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS), connecting)
        .await
        .map_err(|_| "timed out".to_string())?
        .map_err(|err| err.to_string())?;
    let (send, recv) = timeout(
        Duration::from_secs(CONNECT_TIMEOUT_SECS),
        connection.open_bi(),
    )
    .await
    .map_err(|_| "stream timed out".to_string())?
    .map_err(|err| err.to_string())?;
    Ok(Wire::from_quic(connection, send, recv))
}

/// Punches toward every candidate and races QUIC connections to them from the
/// prepared P2P socket. Returns the first established stream or a network-class
/// error (so a failed attempt can be resumed with a fresh invitation).
pub(super) async fn dial_internet(dial: &InternetDial) -> Result<Wire, WireError> {
    let punch_socket = dial
        .punch_socket
        .try_clone()
        .map_err(|err| WireError::Io(format!("Nerf couldn't prepare the P2P socket: {err}")))?;
    let punch_cancel = CancelFlag::new();
    let puncher = spawn_puncher(punch_socket, dial.candidates.clone(), punch_cancel.clone());

    let mut attempts = JoinSet::new();
    for addr in &dial.candidates {
        let endpoint = dial.endpoint.clone();
        let server_key = dial.server_key;
        let addr = *addr;
        attempts.spawn(async move { connect_candidate(endpoint, server_key, addr).await });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(DIAL_TIMEOUT_SECS);
    let mut last_error = String::new();
    let outcome = loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break Err(());
        }
        match timeout(remaining, attempts.join_next()).await {
            Ok(Some(Ok(Ok(wire)))) => break Ok(wire),
            Ok(Some(Ok(Err(detail)))) => {
                last_error = detail;
            }
            Ok(Some(Err(err))) => {
                last_error = err.to_string();
            }
            Ok(None) => break Err(()),
            Err(_) => break Err(()),
        }
    };

    punch_cancel.cancel();
    puncher.abort();
    attempts.abort_all();
    outcome.map_err(|_| {
        let detail = if last_error.is_empty() {
            String::new()
        } else {
            format!(" ({last_error})")
        };
        WireError::Io(format!(
            "Couldn't establish a direct internet connection{detail}. One or both networks may block direct UDP (strict NAT or firewall); Nerf doesn't relay through a server. Create a new invitation to try again."
        ))
    })
}

// ---------------------------------------------------------------------------
// Engine state and public core operations
// ---------------------------------------------------------------------------

pub(crate) struct InternetHostPending {
    pub view: InternetInviteView,
    pub invite_id: String,
    pub plan: ManifestPlan,
    pub transfer_id: String,
    pub resume: bool,
    pub peer_hint: Option<PeerRef>,
    pub socket: Option<UdpSocket>,
    pub expires_at_unix_ms: u64,
}

pub(crate) struct InternetJoinPending {
    pub view: InternetInviteView,
    pub invite_id: String,
    pub cancel: CancelFlag,
    pub task: JoinHandle<()>,
    pub expires_at_unix_ms: u64,
}

async fn clear_join(shared: &NetworkShared, invite_id: &str) {
    let snapshot = {
        let mut state = lock_state(shared);
        if state
            .internet_join
            .as_ref()
            .is_some_and(|join| join.invite_id == invite_id)
        {
            state.internet_join = None;
            Some(shared.build_snapshot(&state))
        } else {
            None
        }
    };
    if let Some(snapshot) = snapshot {
        shared.watch.send_replace(snapshot);
    }
}

/// Cancels any pending internet invitation or join wait. Active internet
/// transfers are managed from the Transfers screen like any other transfer.
pub(super) fn cancel_internet(shared: &Arc<NetworkShared>) -> CoreResult<()> {
    let (host, join, snapshot) = {
        let mut state = lock_state(shared);
        let host = state.internet_host.take();
        let join = state.internet_join.take();
        let snapshot = shared.build_snapshot(&state);
        (host, join, snapshot)
    };
    if let Some(join) = join {
        join.cancel.cancel();
        join.task.abort();
    }
    drop(host);
    shared.watch.send_replace(snapshot);
    Ok(())
}

async fn create_host_invite(
    shared: &Arc<NetworkShared>,
    plan: ManifestPlan,
    transfer_id: String,
    resume: bool,
    peer_hint: Option<PeerRef>,
) -> CoreResult<InternetInviteView> {
    let now = unix_time_ms();
    let expires_at_unix_ms = now + INVITE_TTL_MS;
    let gathered = gather_candidates(shared.stun_servers.clone()).await?;
    let profile = shared.profile();
    let identity = &shared.identity;
    let invite_id = Uuid::new_v4().simple().to_string();
    let candidate_strings: Vec<String> = gathered
        .candidates
        .iter()
        .map(ToString::to_string)
        .collect();
    let payload = CodePayload {
        v: CODE_VERSION,
        kind: CodeKind::Invite,
        invite_id: invite_id.clone(),
        device_id: identity.summary().device_id.clone(),
        name: sanitize_label(&profile.name, 64),
        platform: sanitize_label(&profile.platform, 32),
        public_key: identity.summary().public_key.clone(),
        candidates: candidate_strings.clone(),
        issued_at_unix_ms: now,
        expires_at_unix_ms,
    };
    let code = encode_code(identity, CodeKind::Invite, &payload)?;
    let view = InternetInviteView {
        id: invite_id.clone(),
        role: InternetInviteRole::Invite,
        code,
        expires_at_unix_ms,
        candidates: candidate_strings,
        public_address: gathered.public_address.map(|addr| addr.to_string()),
    };

    let (previous, snapshot) = {
        let mut state = lock_state(shared);
        let previous = state.internet_host.replace(InternetHostPending {
            view: view.clone(),
            invite_id: invite_id.clone(),
            plan,
            transfer_id,
            resume,
            peer_hint,
            socket: Some(gathered.socket),
            expires_at_unix_ms,
        });
        let snapshot = shared.build_snapshot(&state);
        (previous, snapshot)
    };
    drop(previous);
    shared.watch.send_replace(snapshot);

    // Expire the invitation on time even if nobody pastes a response.
    let shared_for_expiry = shared.clone();
    let id_for_expiry = invite_id.clone();
    tokio::spawn(async move {
        let wait = Duration::from_millis(INVITE_TTL_MS.saturating_add(80));
        tokio::time::sleep(wait).await;
        let snapshot = {
            let mut state = lock_state(&shared_for_expiry);
            if state
                .internet_host
                .as_ref()
                .is_some_and(|host| host.invite_id == id_for_expiry)
            {
                state.internet_host = None;
                Some(shared_for_expiry.build_snapshot(&state))
            } else {
                None
            }
        };
        if let Some(snapshot) = snapshot {
            shared_for_expiry.watch.send_replace(snapshot);
        }
    });

    Ok(view)
}

/// Creates an invitation for a fresh internet transfer. `paths` are validated
/// and staged into a manifest exactly like a LAN send; nothing is sent until
/// the user pastes the other device's response code.
pub(super) async fn create_internet_invite(
    shared: &Arc<NetworkShared>,
    paths: Vec<String>,
) -> CoreResult<InternetInviteView> {
    let plan = tokio::task::spawn_blocking(move || crate::transfer::build_manifest(&paths))
        .await
        .map_err(|err| CoreError::Task(err.to_string()))?
        .map_err(CoreError::Validation)?;
    let transfer_id = Uuid::new_v4().to_string();
    create_host_invite(shared, plan, transfer_id, false, None).await
}

/// Creates a fresh invitation to resume a failed internet transfer from the
/// receiver's last verified chunk. Uses the same request ID and manifest.
pub(super) async fn create_internet_resume_invite(
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
) -> CoreResult<InternetInviteView> {
    let resume = {
        let state = lock_state(shared);
        let Some(resume) = state.sender_resumes.get(transfer_id).cloned() else {
            return Err(CoreError::Validation(
                "That transfer has no saved resume state.".into(),
            ));
        };
        if resume.route != TransferRoute::Internet {
            return Err(CoreError::Validation(
                "That transfer ran on the local network. Use Retry transfer instead.".into(),
            ));
        }
        if let Some(slot) = state.transfers.get(transfer_id) {
            if slot.view.status != TransferStatus::Failed || !slot.view.can_resume {
                return Err(CoreError::Validation(
                    "Only an interrupted internet transfer can be resumed.".into(),
                ));
            }
        }
        resume
    };
    create_host_invite(
        shared,
        resume.plan,
        resume.id.clone(),
        true,
        Some(resume.peer),
    )
    .await
}

fn clear_expired_host(shared: &NetworkShared) {
    let snapshot = {
        let mut state = lock_state(shared);
        let expired = state
            .internet_host
            .as_ref()
            .is_some_and(|host| host.expires_at_unix_ms <= unix_time_ms());
        if expired {
            state.internet_host = None;
            Some(shared.build_snapshot(&state))
        } else {
            None
        }
    };
    if let Some(snapshot) = snapshot {
        shared.watch.send_replace(snapshot);
    }
}

/// Validates the pasted response code, consumes the active invitation, and
/// starts the direct internet send. On a bad response the invitation is kept
/// so the code can be corrected.
pub(super) async fn complete_internet_invite(
    shared: &Arc<NetworkShared>,
    response_code: String,
) -> CoreResult<TransferView> {
    let now = unix_time_ms();
    clear_expired_host(shared);
    let response =
        parse_code(&response_code, CodeKind::Response, now).map_err(CoreError::Validation)?;
    let self_id = shared.identity.summary().device_id.clone();
    if response.payload.device_id == self_id {
        return Err(CoreError::Validation(
            "That response code came from this same PC. Paste the code from the other device."
                .into(),
        ));
    }

    let host = {
        let mut state = lock_state(shared);
        let Some(host) = state.internet_host.as_ref() else {
            return Err(CoreError::Validation(
                "Create an invitation first, then paste the other device's response code.".into(),
            ));
        };
        if host.invite_id != response.payload.invite_id {
            return Err(CoreError::Validation(
                "That response is for a different invitation. Create a new invitation and ask for a fresh response.".into(),
            ));
        }
        if let Some(hint) = &host.peer_hint {
            if hint.device_id != response.payload.device_id {
                return Err(CoreError::Validation(format!(
                    "\"{}\" is the device that was receiving this interrupted transfer. Paste its response code.",
                    hint.name
                )));
            }
        }
        state.internet_host.take()
    };
    let Some(host) = host else {
        return Err(CoreError::Validation(
            "The invitation is no longer active.".into(),
        ));
    };
    let Some(socket) = host.socket else {
        return Err(CoreError::Validation(
            "The invitation's socket is no longer available. Create a new invitation.".into(),
        ));
    };

    let device_id = response.payload.device_id.clone();
    let name = sanitize_label(&response.payload.name, 64);
    let platform = sanitize_label(&response.payload.platform, 32);
    let dial = build_client_dial(
        socket,
        response.candidates.clone(),
        device_id.clone(),
        response.public_key,
    )?;

    let cancel = CancelFlag::new();
    let pause = PauseFlag::new();
    let view = TransferView {
        id: host.transfer_id.clone(),
        direction: TransferDirection::Send,
        peer: PeerRef {
            device_id: device_id.clone(),
            name: name.clone(),
            platform: platform.clone(),
        },
        status: TransferStatus::Connecting,
        message: None,
        connection_method: None,
        items: host.plan.top_level.clone(),
        total_bytes: host.plan.total_bytes,
        transferred_bytes: 0,
        total_files: host.plan.total_files,
        completed_files: 0,
        speed_bytes_per_sec: 0,
        created_at_unix_ms: now,
        finished_at_unix_ms: None,
        save_dir: None,
        paused_by: None,
        can_resume: false,
        route: TransferRoute::Internet,
    };

    if host.resume {
        upsert_transfer(
            shared,
            view.clone(),
            cancel.clone(),
            pause.clone(),
            host.plan.source_paths.clone(),
        );
        remove_history_record(shared, &host.transfer_id).await;
    } else if !insert_transfer(
        shared,
        view.clone(),
        cancel.clone(),
        pause.clone(),
        host.plan.source_paths.clone(),
    ) {
        return Err(CoreError::Network(
            "Nerf couldn't allocate a transfer ID.".into(),
        ));
    }

    let shared_for_send = shared.clone();
    let transfer_id = host.transfer_id.clone();
    let peer = PeerRef {
        device_id,
        name,
        platform,
    };
    tokio::spawn(async move {
        sender::run_send(
            shared_for_send,
            transfer_id,
            peer,
            host.plan,
            cancel,
            pause,
            SendDial::Internet(dial),
        )
        .await;
    });

    Ok(view)
}

#[allow(clippy::too_many_arguments)]
async fn join_loop(
    shared: Arc<NetworkShared>,
    endpoint: quinn::Endpoint,
    punch_socket: UdpSocket,
    cancel: CancelFlag,
    inviter_candidates: Vec<SocketAddr>,
    expected_device_id: String,
    invite_id: String,
    expires_at_unix_ms: u64,
) {
    let deadline_unix = expires_at_unix_ms;
    let punch_cancel = CancelFlag::new();
    let puncher = spawn_puncher(punch_socket, inviter_candidates, punch_cancel.clone());

    loop {
        if cancel.is_cancelled() || unix_time_ms() >= deadline_unix {
            break;
        }
        let remaining = Duration::from_millis(deadline_unix.saturating_sub(unix_time_ms()));
        let incoming = tokio::select! {
            _ = cancel.cancelled() => break,
            incoming = timeout(remaining, endpoint.accept()) => match incoming {
                Ok(Some(incoming)) => incoming,
                _ => break,
            },
        };
        let Ok(connecting) = incoming.accept() else {
            continue;
        };
        let connection =
            match timeout(Duration::from_secs(HANDSHAKE_TIMEOUT_SECS), connecting).await {
                Ok(Ok(connection)) => connection,
                _ => continue,
            };
        let Ok(Ok((send, recv))) = timeout(
            Duration::from_secs(HANDSHAKE_TIMEOUT_SECS),
            connection.accept_bi(),
        )
        .await
        else {
            continue;
        };
        punch_cancel.cancel();
        let wire = Wire::from_quic(connection, send, recv);
        let (accepted_tx, accepted_rx) = tokio::sync::oneshot::channel();
        let shared_for_connection = shared.clone();
        let expected = expected_device_id.clone();
        let mut handler = tokio::spawn(async move {
            server::handle_incoming_with(
                shared_for_connection,
                wire,
                TransferRoute::Internet,
                Some(expected),
                Some(accepted_tx),
            )
            .await;
        });
        // A wrong device or failed handshake is ignored and we keep waiting.
        // Once the expected host is authenticated, wait for its transfer
        // attempt to finish, then retire this one-invitation listener.
        let matched = tokio::select! {
            _ = cancel.cancelled() => {
                handler.abort();
                false
            }
            result = accepted_rx => result.is_ok(),
            _ = &mut handler => false,
        };
        if matched {
            tokio::select! {
                _ = cancel.cancelled() => handler.abort(),
                _ = &mut handler => {}
            }
            break;
        }
    }

    punch_cancel.cancel();
    puncher.abort();
    endpoint.close(0u32.into(), b"internet invitation ended");
    clear_join(&shared, &invite_id).await;
}

/// Accepts an invitation code on the receiving device. Returns the response
/// view (whose `code` is pasted back on the inviting device) and starts a
/// hole-punching listener for the inviting device only.
pub(super) async fn accept_internet_invite(
    shared: &Arc<NetworkShared>,
    invitation_code: String,
) -> CoreResult<InternetInviteView> {
    let now = unix_time_ms();
    let invite =
        parse_code(&invitation_code, CodeKind::Invite, now).map_err(CoreError::Validation)?;
    let self_id = shared.identity.summary().device_id.clone();
    if invite.payload.device_id == self_id {
        return Err(CoreError::Validation(
            "That invitation came from this same PC. Paste it on the other device.".into(),
        ));
    }

    let gathered = gather_candidates(shared.stun_servers.clone()).await?;
    let profile = shared.profile();
    let expires_at_unix_ms = now + INVITE_TTL_MS;
    let candidate_strings: Vec<String> = gathered
        .candidates
        .iter()
        .map(ToString::to_string)
        .collect();
    let payload = CodePayload {
        v: CODE_VERSION,
        kind: CodeKind::Response,
        invite_id: invite.payload.invite_id.clone(),
        device_id: self_id,
        name: sanitize_label(&profile.name, 64),
        platform: sanitize_label(&profile.platform, 32),
        public_key: shared.identity.summary().public_key.clone(),
        candidates: candidate_strings.clone(),
        issued_at_unix_ms: now,
        expires_at_unix_ms,
    };
    let response_code = encode_code(&shared.identity, CodeKind::Response, &payload)?;
    let view = InternetInviteView {
        id: invite.payload.invite_id.clone(),
        role: InternetInviteRole::Response,
        code: response_code,
        expires_at_unix_ms,
        candidates: candidate_strings,
        public_address: gathered.public_address.map(|addr| addr.to_string()),
    };

    let server_config = tls::quic_server_config(&TlsIdentity::from_identity(&shared.identity)?)?;
    let punch_socket = gathered.socket.try_clone().map_err(|err| {
        CoreError::Network(format!("Nerf couldn't prepare the P2P socket: {err}"))
    })?;
    let endpoint = quinn::Endpoint::new(
        quinn::EndpointConfig::default(),
        Some(server_config),
        gathered.socket,
        Arc::new(quinn::TokioRuntime),
    )
    .map_err(|err| CoreError::Network(format!("Nerf couldn't open the P2P endpoint: {err}")))?;

    let cancel = CancelFlag::new();
    let inviter_candidates = invite.candidates;
    let expected_device_id = invite.payload.device_id.clone();
    let invite_id = invite.payload.invite_id.clone();

    let (previous, snapshot) = {
        let mut state = lock_state(shared);
        let previous = state.internet_join.take();
        let placeholder = tokio::spawn(async {});
        state.internet_join = Some(InternetJoinPending {
            view: view.clone(),
            invite_id: invite_id.clone(),
            cancel: cancel.clone(),
            task: placeholder,
            expires_at_unix_ms,
        });
        let snapshot = shared.build_snapshot(&state);
        (previous, snapshot)
    };
    if let Some(previous) = previous {
        previous.cancel.cancel();
        previous.task.abort();
    }

    let shared_for_task = shared.clone();
    let cancel_for_task = cancel.clone();
    let invite_id_for_task = invite_id.clone();
    let task = tokio::spawn(async move {
        join_loop(
            shared_for_task,
            endpoint,
            punch_socket,
            cancel_for_task,
            inviter_candidates,
            expected_device_id,
            invite_id_for_task,
            expires_at_unix_ms,
        )
        .await;
    });
    {
        let mut state = lock_state(shared);
        if let Some(join) = state.internet_join.as_mut() {
            if join.invite_id == invite_id {
                join.task = task;
            } else {
                task.abort();
            }
        } else {
            task.abort();
        }
    }
    shared.watch.send_replace(snapshot);
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_identity::DeviceIdentity;
    use crate::secure_store::{SecretStore, SecretStoreError};
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    fn test_identity(name: &str) -> DeviceIdentity {
        struct MemoryStore(StdMutex<HashMap<String, Vec<u8>>>);
        impl SecretStore for MemoryStore {
            fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
                self.0
                    .lock()
                    .unwrap()
                    .insert(label.to_string(), secret.to_vec());
                Ok(())
            }
            fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
                Ok(self.0.lock().unwrap().get(label).cloned())
            }
            fn delete(&self, label: &str) -> Result<(), SecretStoreError> {
                self.0.lock().unwrap().remove(label);
                Ok(())
            }
        }
        let store = MemoryStore(StdMutex::new(HashMap::new()));
        let _ = name;
        DeviceIdentity::load_or_create(&store, 1_000).unwrap()
    }

    #[cfg(test)]
    fn stun_success(request: &[u8], from: SocketAddr) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        out.extend_from_slice(&STUN_BINDING_SUCCESS.to_be_bytes());
        out.extend_from_slice(&12u16.to_be_bytes());
        out.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
        out.extend_from_slice(&request[8..20]);
        out.extend_from_slice(&STUN_ATTR_XOR_MAPPED_ADDRESS.to_be_bytes());
        out.extend_from_slice(&8u16.to_be_bytes());
        out.push(0);
        out.push(1);
        let SocketAddr::V4(v4) = from else {
            unreachable!()
        };
        let port = v4.port() ^ (STUN_MAGIC_COOKIE >> 16) as u16;
        out.extend_from_slice(&port.to_be_bytes());
        let ip = u32::from(*v4.ip()) ^ STUN_MAGIC_COOKIE;
        out.extend_from_slice(&ip.to_be_bytes());
        out
    }

    #[test]
    fn stun_client_discovers_reflexive_address() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let server_addr = server.local_addr().unwrap();
        let responder = std::thread::spawn(move || {
            let mut buf = [0u8; 128];
            let (len, from) = server.recv_from(&mut buf).unwrap();
            let reply = stun_success(&buf[..len], from);
            server.send_to(&reply, from).unwrap();
        });
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        let expected_port = client.local_addr().unwrap().port();
        let mapped = discover_public_address(&client, &[server_addr.to_string()]).unwrap();
        assert_eq!(mapped.port(), expected_port);
        assert_eq!(mapped.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        responder.join().unwrap();
    }

    #[test]
    fn stun_client_reports_failure_when_no_server_answers() {
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        let unused = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = unused.local_addr().unwrap();
        drop(unused);
        assert!(discover_public_address(&client, &[addr.to_string()]).is_err());
    }

    #[test]
    fn connection_codes_round_trip_and_reject_tampering_or_wrong_kind() {
        let identity = test_identity("Test");
        let payload = CodePayload {
            v: CODE_VERSION,
            kind: CodeKind::Invite,
            invite_id: "abc123".into(),
            device_id: identity.summary().device_id.clone(),
            name: "Test PC".into(),
            platform: "windows".into(),
            public_key: identity.summary().public_key.clone(),
            candidates: vec!["203.0.113.5:51234".into(), "192.168.1.8:51234".into()],
            issued_at_unix_ms: 100,
            expires_at_unix_ms: 100 + INVITE_TTL_MS,
        };
        let code = encode_code(&identity, CodeKind::Invite, &payload).unwrap();
        let parsed = parse_code(&format!("  {code}\n"), CodeKind::Invite, 500).unwrap();
        assert_eq!(parsed.payload.invite_id, "abc123");
        assert_eq!(parsed.candidates.len(), 2);
        assert_eq!(parsed.public_key, identity.verifying_key_bytes());
        // Wrong role is refused.
        assert!(parse_code(&code, CodeKind::Response, 500).is_err());
        // Expired codes are refused.
        assert!(parse_code(&code, CodeKind::Invite, 100 + INVITE_TTL_MS).is_err());
        // A tampered payload fails signature verification.
        let parts: Vec<&str> = code.split('.').collect();
        let mut bytes = URL_SAFE_NO_PAD.decode(parts[1]).unwrap();
        bytes.push(b' ');
        let tampered = format!(
            "{}.{}.{}",
            parts[0],
            URL_SAFE_NO_PAD.encode(bytes),
            parts[2]
        );
        assert!(parse_code(&tampered, CodeKind::Invite, 500).is_err());
    }

    #[test]
    fn connection_code_rejects_bad_candidates_and_identity_mismatch() {
        let identity = test_identity("Test");
        let mut payload = CodePayload {
            v: CODE_VERSION,
            kind: CodeKind::Invite,
            invite_id: "abc123".into(),
            device_id: identity.summary().device_id.clone(),
            name: "Test PC".into(),
            platform: "windows".into(),
            public_key: identity.summary().public_key.clone(),
            candidates: vec!["not-an-address".into()],
            issued_at_unix_ms: 100,
            expires_at_unix_ms: 100 + INVITE_TTL_MS,
        };
        let _ = &mut payload;
        let code = encode_code(&identity, CodeKind::Invite, &payload).unwrap();
        assert!(parse_code(&code, CodeKind::Invite, 500).is_err());
        payload.candidates = vec!["192.168.1.8:0".into()];
        let code = encode_code(&identity, CodeKind::Invite, &payload).unwrap();
        assert!(parse_code(&code, CodeKind::Invite, 500).is_err());
        payload.candidates = vec!["192.168.1.8:51234".into()];
        payload.device_id = "00000000000000000000000000000000".into();
        let code = encode_code(&identity, CodeKind::Invite, &payload).unwrap();
        assert!(parse_code(&code, CodeKind::Invite, 500).is_err());
    }

    #[tokio::test]
    async fn puncher_probes_every_candidate_until_cancelled() {
        let target_a = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let target_b = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr_a = target_a.local_addr().unwrap();
        let addr_b = target_b.local_addr().unwrap();
        let source = UdpSocket::bind("127.0.0.1:0").unwrap();
        source.set_nonblocking(true).unwrap();
        let cancel = CancelFlag::new();
        let puncher = spawn_puncher(source, vec![addr_a, addr_b], cancel.clone());

        let probe_a = tokio::spawn(async move {
            let mut buffer = [0u8; 64];
            let (length, _) = target_a.recv_from(&mut buffer).await.unwrap();
            buffer[..length].to_vec()
        });
        let probe_b = tokio::spawn(async move {
            let mut buffer = [0u8; 64];
            let (length, _) = target_b.recv_from(&mut buffer).await.unwrap();
            buffer[..length].to_vec()
        });
        let (payload_a, payload_b) = tokio::time::timeout(Duration::from_secs(2), async {
            (probe_a.await.unwrap(), probe_b.await.unwrap())
        })
        .await
        .expect("puncher should reach every candidate");
        assert_eq!(payload_a, PUNCH_PAYLOAD);
        assert_eq!(payload_b, PUNCH_PAYLOAD);
        cancel.cancel();
        tokio::time::timeout(Duration::from_secs(1), puncher)
            .await
            .expect("puncher should stop promptly after cancel")
            .unwrap();
    }
}
