//! Mutual authentication handshake layered over the TLS 1.3 channel.
//!
//! - The client already pinned the server's TLS certificate to the expected
//!   Ed25519 public key.
//! - The server learns the client's public key from `ClientHello` and checks
//!   that its device ID is derived from that key.
//! - Both sides sign a transcript containing both nonces and both device IDs.
//!   Neither peer is trusted until its signature verifies.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::device_identity::DeviceIdentity;
use crate::protocol::{
    ControlMessage, HANDSHAKE_TIMEOUT_SECS, MAX_HANDSHAKE_FRAME, PROTOCOL_VERSION, WirePeer,
    auth_payload, decode_public_key, decode_signature, device_id_matches_key, encode_base64,
    random_nonce, verify_signature,
};
use crate::wire::{Wire, WireError, read_control, send_control, with_timeout};

fn local_peer(identity: &DeviceIdentity, name: &str, platform: &str) -> WirePeer {
    WirePeer {
        device_id: identity.summary().device_id.clone(),
        public_key: encode_base64(&identity.verifying_key_bytes()),
        name: sanitize_display(name, 48, "Nerf Device"),
        platform: sanitize_platform(platform),
    }
}

fn sanitize_display(raw: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed: String = cleaned.chars().take(max_chars).collect();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

fn sanitize_platform(raw: &str) -> String {
    let lowered = raw.trim().to_ascii_lowercase();
    if lowered.is_empty() || lowered.len() > 16 {
        "unknown".to_string()
    } else {
        lowered
    }
}

fn decode_nonce(encoded: &str) -> Result<[u8; 32], WireError> {
    let bytes = STANDARD.decode(encoded).map_err(|_| WireError::Protocol)?;
    bytes.try_into().map_err(|_| WireError::Protocol)
}

fn read_public_key(peer: &WirePeer) -> Result<[u8; 32], WireError> {
    let key = decode_public_key(&peer.public_key).ok_or(WireError::Protocol)?;
    if !device_id_matches_key(&peer.device_id, &key) {
        return Err(WireError::Protocol);
    }
    Ok(key)
}

/// Client side of the handshake. `target_device_id` and `target_public_key`
/// come from discovery. Returns the authenticated server peer.
pub async fn client_handshake(
    wire: &mut Wire,
    identity: &DeviceIdentity,
    name: &str,
    platform: &str,
    target_device_id: &str,
    target_public_key: [u8; 32],
) -> Result<WirePeer, WireError> {
    let client = local_peer(identity, name, platform);
    let client_nonce = random_nonce();

    with_timeout(Duration::from_secs(HANDSHAKE_TIMEOUT_SECS), async {
        send_control(
            wire,
            &ControlMessage::ClientHello {
                protocol: PROTOCOL_VERSION,
                target_device_id: target_device_id.to_string(),
                client: client.clone(),
                nonce: encode_base64(&client_nonce),
            },
        )
        .await?;

        let server_hello = read_control(wire, MAX_HANDSHAKE_FRAME).await?;
        let ControlMessage::ServerHello {
            protocol,
            server,
            client_nonce: echoed_nonce,
            server_nonce,
        } = server_hello
        else {
            return Err(WireError::Protocol);
        };

        if protocol != PROTOCOL_VERSION || echoed_nonce != encode_base64(&client_nonce) {
            return Err(WireError::Protocol);
        }
        if server.device_id != target_device_id {
            return Err(WireError::Protocol);
        }
        let server_key = read_public_key(&server)?;
        if server_key != target_public_key {
            return Err(WireError::Protocol);
        }
        let server_nonce_bytes = decode_nonce(&server_nonce)?;

        let signature = identity.sign(&auth_payload(
            "client",
            PROTOCOL_VERSION,
            &client.device_id,
            &server.device_id,
            &client_nonce,
            &server_nonce_bytes,
        ));
        send_control(
            wire,
            &ControlMessage::ClientAuth {
                signature: encode_base64(&signature),
            },
        )
        .await?;

        let server_auth = read_control(wire, MAX_HANDSHAKE_FRAME).await?;
        let ControlMessage::ServerAuth { signature } = server_auth else {
            return Err(WireError::Protocol);
        };
        let signature = decode_signature(&signature).ok_or(WireError::Protocol)?;
        if !verify_signature(
            &target_public_key,
            &auth_payload(
                "server",
                PROTOCOL_VERSION,
                &client.device_id,
                &server.device_id,
                &client_nonce,
                &server_nonce_bytes,
            ),
            &signature,
        ) {
            return Err(WireError::Protocol);
        }

        Ok(WirePeer {
            device_id: server.device_id,
            public_key: server.public_key,
            name: sanitize_display(&server.name, 48, "Nerf Device"),
            platform: sanitize_platform(&server.platform),
        })
    })
    .await
}

/// Server side of the handshake. Returns the authenticated client peer.
pub async fn server_handshake(
    wire: &mut Wire,
    identity: &DeviceIdentity,
    name: &str,
    platform: &str,
) -> Result<WirePeer, WireError> {
    let server = local_peer(identity, name, platform);
    let server_nonce = random_nonce();

    with_timeout(Duration::from_secs(HANDSHAKE_TIMEOUT_SECS), async {
        let hello = read_control(wire, MAX_HANDSHAKE_FRAME).await?;
        let ControlMessage::ClientHello {
            protocol,
            target_device_id,
            client,
            nonce,
        } = hello
        else {
            return Err(WireError::Protocol);
        };

        if protocol != PROTOCOL_VERSION || target_device_id != server.device_id {
            return Err(WireError::Protocol);
        }
        let client_key = read_public_key(&client)?;
        let client_nonce = decode_nonce(&nonce)?;

        send_control(
            wire,
            &ControlMessage::ServerHello {
                protocol: PROTOCOL_VERSION,
                server: server.clone(),
                client_nonce: nonce.clone(),
                server_nonce: encode_base64(&server_nonce),
            },
        )
        .await?;

        let client_auth = read_control(wire, MAX_HANDSHAKE_FRAME).await?;
        let ControlMessage::ClientAuth { signature } = client_auth else {
            return Err(WireError::Protocol);
        };
        let signature = decode_signature(&signature).ok_or(WireError::Protocol)?;
        if !verify_signature(
            &client_key,
            &auth_payload(
                "client",
                PROTOCOL_VERSION,
                &client.device_id,
                &server.device_id,
                &client_nonce,
                &server_nonce,
            ),
            &signature,
        ) {
            return Err(WireError::Protocol);
        }

        let server_signature = identity.sign(&auth_payload(
            "server",
            PROTOCOL_VERSION,
            &client.device_id,
            &server.device_id,
            &client_nonce,
            &server_nonce,
        ));
        send_control(
            wire,
            &ControlMessage::ServerAuth {
                signature: encode_base64(&server_signature),
            },
        )
        .await?;

        Ok(WirePeer {
            device_id: client.device_id,
            public_key: client.public_key,
            name: sanitize_display(&client.name, 48, "Nerf Device"),
            platform: sanitize_platform(&client.platform),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secure_store::{SecretStore, SecretStoreError};

    struct NullStore;
    impl SecretStore for NullStore {
        fn store(&self, _: &str, _: &[u8]) -> Result<(), SecretStoreError> {
            Ok(())
        }
        fn load(&self, _: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            Ok(None)
        }
        fn delete(&self, _: &str) -> Result<(), SecretStoreError> {
            Ok(())
        }
    }

    fn identity(created: u64) -> DeviceIdentity {
        DeviceIdentity::load_or_create(&NullStore, created).unwrap()
    }

    #[tokio::test]
    async fn mutually_authenticates_over_a_duplex_stream() {
        let client_id = identity(1);
        let server_id = identity(2);
        let expected_server_id = server_id.summary().device_id.clone();
        let target = expected_server_id.clone();
        let server_key = server_id.verifying_key_bytes();

        let (client_stream, server_stream) = tokio::io::duplex(32 * 1024);
        let mut client_wire = Wire::from_tcp(client_stream);
        let mut server_wire = Wire::from_tcp(server_stream);

        let server_task = tokio::spawn(async move {
            server_handshake(&mut server_wire, &server_id, "Server", "windows").await
        });
        let server_peer = client_handshake(
            &mut client_wire,
            &client_id,
            "Client",
            "windows",
            &target,
            server_key,
        )
        .await
        .unwrap();
        let client_peer = server_task.await.unwrap().unwrap();

        assert_eq!(server_peer.device_id, expected_server_id);
        assert_eq!(client_peer.device_id, client_id.summary().device_id);
        assert_eq!(client_peer.name, "Client");
    }

    #[tokio::test]
    async fn rejected_when_server_pins_a_different_key() {
        let client_id = identity(1);
        let server_id = identity(2);
        let target = server_id.summary().device_id.clone();

        let (client_stream, server_stream) = tokio::io::duplex(32 * 1024);
        let mut client_wire = Wire::from_tcp(client_stream);
        let mut server_wire = Wire::from_tcp(server_stream);

        let server_task = tokio::spawn(async move {
            let _ = server_handshake(&mut server_wire, &server_id, "Server", "windows").await;
        });
        let result = client_handshake(
            &mut client_wire,
            &client_id,
            "Client",
            "windows",
            &target,
            [7u8; 32], // not the server's real key
        )
        .await;
        assert!(result.is_err());
        let _ = server_task.await;
    }
}
