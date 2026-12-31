//! One-time pairing invites and trusted-device pairing over the authenticated
//! Nerf LAN channel.
//!
//! Pairing is mutual: the device that shows a code (host) accepts a matching
//! code from an authenticated peer and stores it as trusted; the peer that
//! enters the code stores the host only after the host confirms acceptance.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tokio::time::timeout;

use super::{
    NetworkShared, PairingInviteState, describe_wire_error, lock_state, transport, trusted,
};
use crate::discovery::local_ipv4_addresses;
use crate::error::{CoreError, CoreResult};
use crate::handshake::client_handshake;
use crate::models::{PairingInviteView, TrustedDevice};
use crate::protocol::{
    ControlMessage, MAX_CONTROL_FRAME, PAIRING_INVITE_TTL_SECS, PAIRING_MAX_ATTEMPTS, WirePeer,
    generate_pairing_code, normalize_pairing_code,
};
use crate::storage::unix_time_ms;
use crate::wire;

const PAIRING_RESPONSE_TIMEOUT_SECS: u64 = 12;

fn codes_equal(expected: &str, supplied: &str) -> bool {
    let a = expected.as_bytes();
    let b = supplied.as_bytes();
    let mut diff = a.len() ^ b.len();
    for index in 0..a.len().max(b.len()) {
        let x = *a.get(index).unwrap_or(&0);
        let y = *b.get(index).unwrap_or(&0);
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

fn invite_uri(shared: &NetworkShared, code: &str) -> String {
    let host = local_ipv4_addresses()
        .into_iter()
        .next()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let public_key = URL_SAFE_NO_PAD.encode(shared.identity.verifying_key_bytes());
    format!(
        "nerf://pair?v=2&id={}&pk={}&code={}&host={}&port={}",
        shared.identity.summary().device_id,
        public_key,
        code,
        host,
        shared.listen_port
    )
}

pub(super) fn create_invite(shared: &Arc<NetworkShared>) -> CoreResult<PairingInviteView> {
    let code = generate_pairing_code();
    let now = unix_time_ms();
    let expires_at_unix_ms = now + PAIRING_INVITE_TTL_SECS * 1000;
    let view = PairingInviteView {
        code: code.clone(),
        uri: invite_uri(shared, &code),
        expires_at_unix_ms,
    };
    let snapshot = {
        let mut state = lock_state(shared);
        state.pairing_invite = Some(PairingInviteState {
            view: view.clone(),
            expires_at_unix_ms,
            attempts: 0,
        });
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
    Ok(view)
}

pub(super) fn cancel_invite(shared: &Arc<NetworkShared>) -> CoreResult<()> {
    let snapshot = {
        let mut state = lock_state(shared);
        state.pairing_invite = None;
        shared.build_snapshot(&state)
    };
    shared.watch.send_replace(snapshot);
    Ok(())
}

enum InviteCheck {
    Accepted(TrustedDevice),
    Rejected(String),
}

fn check_invite(shared: &Arc<NetworkShared>, client: &WirePeer, normalized: &str) -> InviteCheck {
    let (outcome, snapshot) = {
        let mut state = lock_state(shared);
        let now = unix_time_ms();
        let outcome = match state.pairing_invite.as_mut() {
            None => InviteCheck::Rejected(
                "No pairing code is active on this PC. It may have expired or already been used."
                    .into(),
            ),
            Some(invite) if invite.expires_at_unix_ms <= now => {
                state.pairing_invite = None;
                InviteCheck::Rejected(
                    "That pairing code has expired. Create a new code on the other PC.".into(),
                )
            }
            Some(invite) if !codes_equal(&invite.view.code, normalized) => {
                invite.attempts = invite.attempts.saturating_add(1);
                if invite.attempts >= PAIRING_MAX_ATTEMPTS {
                    state.pairing_invite = None;
                    InviteCheck::Rejected(
                        "Too many incorrect pairing attempts. Create a new code on the other PC."
                            .into(),
                    )
                } else {
                    InviteCheck::Rejected(
                        "The pairing code didn't match. Check the code on the other PC.".into(),
                    )
                }
            }
            Some(_) => {
                state.pairing_invite = None;
                match trusted::trusted_from_peer(client) {
                    Some(device) => {
                        trusted::upsert_trusted(&mut state.trusted, device.clone());
                        InviteCheck::Accepted(device)
                    }
                    None => InviteCheck::Rejected(
                        "The other device's identity couldn't be verified.".into(),
                    ),
                }
            }
        };
        (outcome, shared.build_snapshot(&state))
    };
    shared.watch.send_replace(snapshot);
    outcome
}

/// Handles an incoming `PairingRequest` from an already authenticated peer.
/// Returns the accepted flag and optional rejection reason for the response.
pub(super) async fn handle_pairing_request(
    shared: &Arc<NetworkShared>,
    client: &WirePeer,
    raw_code: &str,
) -> (bool, Option<String>) {
    let Some(normalized) = normalize_pairing_code(raw_code) else {
        return (
            false,
            Some("Enter the 8-character pairing code shown on the other PC.".into()),
        );
    };
    match check_invite(shared, client, &normalized) {
        InviteCheck::Accepted(device) => {
            let devices = {
                let state = lock_state(shared);
                state.trusted.clone()
            };
            trusted::save_trusted(&shared.trusted_path, &shared.trusted_save_lock, &devices).await;
            tracing::info!(device = %device.name, device_id = %device.device_id, "Device paired and trusted");
            (true, None)
        }
        InviteCheck::Rejected(reason) => (false, Some(reason)),
    }
}

/// Pairs this device with a nearby device that is displaying a pairing code.
pub(super) async fn pair_with_device(
    shared: &Arc<NetworkShared>,
    device_id: &str,
    raw_code: &str,
) -> CoreResult<TrustedDevice> {
    let Some(code) = normalize_pairing_code(raw_code) else {
        return Err(CoreError::Validation(
            "Enter the 8-character pairing code shown on the other PC (for example ABCD-EFGH)."
                .into(),
        ));
    };

    let peer = {
        let state = lock_state(shared);
        state
            .peers
            .values()
            .find(|peer| peer.public.device_id == device_id)
            .cloned()
    };
    let Some(peer) = peer else {
        return Err(CoreError::Validation(
            "That device is no longer nearby. Make sure Nerf is open on it and both PCs are on the same Wi-Fi."
                .into(),
        ));
    };

    let allow_tcp_fallback = shared.settings.read().await.network.tcp_fallback;
    let mut wire = transport::connect_peer(&shared.endpoint, &peer, allow_tcp_fallback)
        .await
        .map_err(|err| {
            CoreError::Validation(describe_wire_error("Couldn't connect for pairing", err))
        })?;

    let profile = shared.profile();
    let handshake = timeout(
        Duration::from_secs(crate::protocol::HANDSHAKE_TIMEOUT_SECS),
        client_handshake(
            &mut wire,
            &shared.identity,
            &profile.name,
            &profile.platform,
            &peer.public.device_id,
            peer.public_key,
        ),
    )
    .await;
    let server_peer = match handshake {
        Ok(Ok(peer)) => peer,
        Ok(Err(err)) => {
            let _ = wire.finish().await;
            return Err(CoreError::Validation(format!(
                "Couldn't verify \"{}\" securely. {}",
                peer.public.name,
                describe_wire_error("The connection wasn't trusted", err)
            )));
        }
        Err(_) => {
            let _ = wire.finish().await;
            return Err(CoreError::Validation(format!(
                "\"{}\" didn't finish the secure handshake in time.",
                peer.public.name
            )));
        }
    };

    wire::send_control(&mut wire, &ControlMessage::PairingRequest { code })
        .await
        .map_err(|err| {
            CoreError::Validation(describe_wire_error(
                "Couldn't send the pairing request",
                err,
            ))
        })?;

    let response = timeout(
        Duration::from_secs(PAIRING_RESPONSE_TIMEOUT_SECS),
        wire::read_control(&mut wire, MAX_CONTROL_FRAME),
    )
    .await;
    let _ = wire.finish().await;

    match response {
        Ok(Ok(ControlMessage::PairingResponse { accepted: true, .. })) => {
            let Some(device) = trusted::trusted_from_peer(&server_peer) else {
                return Err(CoreError::Validation(
                    "The other device's identity couldn't be verified.".into(),
                ));
            };
            super::trust_device(shared, device.clone()).await;
            tracing::info!(device = %device.name, device_id = %device.device_id, "Paired with nearby device");
            Ok(device)
        }
        Ok(Ok(ControlMessage::PairingResponse {
            accepted: false,
            reason,
        })) => Err(CoreError::Validation(
            reason
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| "Pairing was declined by the other device.".into()),
        )),
        Ok(Ok(_)) => Err(CoreError::Validation(
            "The other device sent an unexpected pairing response.".into(),
        )),
        Ok(Err(err)) => Err(CoreError::Validation(describe_wire_error(
            "The pairing connection ended",
            err,
        ))),
        Err(_) => Err(CoreError::Validation(format!(
            "\"{}\" didn't respond to the pairing request in time.",
            peer.public.name
        ))),
    }
}
