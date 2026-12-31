//! Stage 4: direct internet P2P test through the real engine boundary.
//!
//! A local RFC 5389 STUN responder stands in for public STUN servers (selected
//! with `NERF_STUN_SERVERS`). Two independent cores then exchange signed,
//! metadata-only invitation/response codes, open QUIC directly between the
//! dedicated P2P sockets, and transfer files without mDNS or any relay. The
//! mock STUN server only reflects the observed UDP source address; all file
//! bytes still travel directly between the two cores.

use std::collections::HashMap;
use std::fs;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use nerf_core::{
    CoreError, CoreOptions, EngineSnapshot, InternetInviteRole, NerfCore, SecretStore,
    SecretStoreError, TransferRoute, TransferStatus,
};
use sha2::{Digest, Sha256};

const STUN_COOKIE: u32 = 0x2112_A442;

#[derive(Default)]
struct MemoryStore {
    entries: Mutex<HashMap<String, Vec<u8>>>,
}

impl SecretStore for MemoryStore {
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

fn stun_success(request: &[u8], from: SocketAddr) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    out.extend_from_slice(&0x0101u16.to_be_bytes());
    out.extend_from_slice(&12u16.to_be_bytes());
    out.extend_from_slice(&STUN_COOKIE.to_be_bytes());
    out.extend_from_slice(&request[8..20]);
    out.extend_from_slice(&0x0020u16.to_be_bytes()); // XOR-MAPPED-ADDRESS
    out.extend_from_slice(&8u16.to_be_bytes());
    out.push(0);
    out.push(1); // IPv4
    let SocketAddr::V4(v4) = from else {
        return out;
    };
    let port = v4.port() ^ (STUN_COOKIE >> 16) as u16;
    out.extend_from_slice(&port.to_be_bytes());
    let ip = u32::from(*v4.ip()) ^ STUN_COOKIE;
    out.extend_from_slice(&ip.to_be_bytes());
    out
}

/// Starts one STUN responder for the whole test binary and points the cores at it.
fn mock_stun() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    let port = *PORT.get_or_init(|| {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("bind mock STUN");
        let port = socket.local_addr().unwrap().port();
        thread::spawn(move || {
            loop {
                let mut buffer = [0u8; 256];
                let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                    break;
                };
                if length >= 20 && u16::from_be_bytes([buffer[0], buffer[1]]) == 0x0001 {
                    let reply = stun_success(&buffer[..length], from);
                    let _ = socket.send_to(&reply, from);
                }
            }
        });
        port
    });
    // SAFETY: this test binary has a single test; no other thread reads the
    // environment while it is set.
    unsafe {
        std::env::set_var("NERF_STUN_SERVERS", format!("127.0.0.1:{port}"));
    }
    port
}

async fn start_core(name: &str, dir: &Path) -> NerfCore {
    NerfCore::initialize_with_store(
        CoreOptions {
            app_data_dir: dir.join("appdata"),
            default_download_dir: dir.join("Downloads"),
            default_device_name: name.to_string(),
        },
        Arc::new(MemoryStore::default()),
    )
    .await
    .unwrap_or_else(|err| panic!("failed to start {name}: {err}"))
}

async fn wait_for(
    core: &NerfCore,
    seconds: u64,
    label: &str,
    mut predicate: impl FnMut(&EngineSnapshot) -> bool,
) -> EngineSnapshot {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let snapshot = core.engine_snapshot();
        if predicate(&snapshot) {
            return snapshot;
        }
        if Instant::now() > deadline {
            panic!("timed out waiting for {label}; snapshot: {snapshot:#?}");
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

fn write_pattern(path: &Path, size: usize, seed: u8) {
    let block: Vec<u8> = (0..size)
        .map(|index| (index as u8).wrapping_mul(31) ^ seed)
        .collect();
    fs::write(path, block).unwrap();
}

fn sha256(path: &Path) -> [u8; 32] {
    Sha256::digest(fs::read(path).unwrap()).into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn internet_p2p_invite_exchange_transfer_and_trusted_auto_accept() {
    mock_stun();
    let root = tempfile::tempdir().unwrap();
    let host_dir = root.path().join("host");
    let join_dir = root.path().join("join");
    fs::create_dir_all(&host_dir).unwrap();
    fs::create_dir_all(&join_dir).unwrap();
    let host = start_core("Host PC", &host_dir).await;
    let joiner = start_core("Joiner PC", &join_dir).await;

    // ---------- First internet transfer: untrusted, needs approval ----------
    let source = host_dir.join("over-the-internet.bin");
    write_pattern(&source, 4 * 1024 * 1024 + 123, 0x2a);
    let invite = host
        .create_internet_invite(vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    assert_eq!(invite.role, InternetInviteRole::Invite);
    assert!(invite.code.starts_with("NERF4-INVITE-1."));
    assert!(
        invite.public_address.is_some(),
        "mock STUN should return a reflexive address"
    );
    assert!(
        invite
            .candidates
            .iter()
            .any(|candidate| candidate.starts_with("127.0.0.1:"))
    );
    assert!(host.engine_snapshot().internet.outgoing.is_some());

    // A response from the same device is refused.
    let self_invite = host
        .create_internet_invite(vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    assert!(matches!(
        host.accept_internet_invite(self_invite.code.clone()).await,
        Err(CoreError::Validation(_))
    ));
    drop(self_invite);
    // Re-create the real invitation after the self-accept check.
    let invite = host
        .create_internet_invite(vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();

    let response = joiner
        .accept_internet_invite(invite.code.clone())
        .await
        .unwrap();
    assert_eq!(response.role, InternetInviteRole::Response);
    assert!(response.code.starts_with("NERF4-RESPONSE-1."));
    let joiner_snapshot = joiner.engine_snapshot();
    assert_eq!(
        joiner_snapshot
            .internet
            .joining
            .as_ref()
            .map(|j| j.id.clone()),
        Some(invite.id.clone())
    );

    // Tampered / mismatched responses leave the invitation active.
    let bad = format!("{}x", &response.code[..response.code.len() - 1]);
    assert!(matches!(
        host.complete_internet_invite(bad).await,
        Err(CoreError::Validation(_))
    ));
    assert!(host.engine_snapshot().internet.outgoing.is_some());
    assert!(matches!(
        host.complete_internet_invite(invite.code.clone()).await,
        Err(CoreError::Validation(_))
    ));
    assert!(host.engine_snapshot().internet.outgoing.is_some());

    let started = host
        .complete_internet_invite(response.code.clone())
        .await
        .unwrap();
    assert_eq!(started.route, TransferRoute::Internet);
    assert_eq!(started.peer.name, "Joiner PC");
    assert!(host.engine_snapshot().internet.outgoing.is_none());

    let pending = wait_for(&joiner, 15, "incoming internet request", |snapshot| {
        snapshot
            .incoming_requests
            .iter()
            .any(|request| request.id == started.id)
    })
    .await;
    assert_eq!(pending.incoming_requests[0].from.name, "Host PC");
    joiner.respond_to_request(&started.id, true).unwrap();

    let host_done = wait_for(&host, 30, "host internet completion", |snapshot| {
        snapshot.transfers.iter().any(|transfer| {
            transfer.id == started.id && transfer.status == TransferStatus::Completed
        })
    })
    .await;
    let host_row = host_done
        .transfers
        .iter()
        .find(|transfer| transfer.id == started.id)
        .unwrap();
    assert_eq!(host_row.route, TransferRoute::Internet);
    assert_eq!(
        host_row.connection_method,
        Some(nerf_core::TransportMethod::Quic)
    );
    let joiner_done = wait_for(&joiner, 20, "joiner internet completion", |snapshot| {
        snapshot.transfers.iter().any(|transfer| {
            transfer.id == started.id && transfer.status == TransferStatus::Completed
        })
    })
    .await;
    let joiner_row = joiner_done
        .transfers
        .iter()
        .find(|transfer| transfer.id == started.id)
        .unwrap();
    assert_eq!(joiner_row.route, TransferRoute::Internet);
    let received = join_dir.join("Downloads").join("over-the-internet.bin");
    assert_eq!(sha256(&received), sha256(&source));
    let joiner_history = joiner_done
        .history
        .iter()
        .find(|record| record.id == started.id)
        .unwrap();
    assert_eq!(joiner_history.route, TransferRoute::Internet);

    // ---------- Pair over LAN, then repeat over the internet without a prompt ----------
    wait_for(&host, 15, "mock mDNS discovery for pairing", |snapshot| {
        snapshot
            .devices
            .iter()
            .any(|device| device.name == "Joiner PC")
    })
    .await;
    let joiner_id = joiner.identity_summary().device_id;
    let pairing = joiner.create_pairing_invite().await.unwrap();
    host.pair_with_device(&joiner_id, &pairing.code)
        .await
        .unwrap();

    let trusted_source = host_dir.join("trusted-internet.bin");
    write_pattern(&trusted_source, 512 * 1024, 0x51);
    let invite = host
        .create_internet_invite(vec![trusted_source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    let response = joiner.accept_internet_invite(invite.code).await.unwrap();
    let started = host.complete_internet_invite(response.code).await.unwrap();
    wait_for(&host, 30, "trusted internet completion", |snapshot| {
        snapshot.transfers.iter().any(|transfer| {
            transfer.id == started.id && transfer.status == TransferStatus::Completed
        })
    })
    .await;
    let joiner_done = wait_for(
        &joiner,
        20,
        "trusted internet receiver completion",
        |snapshot| {
            snapshot.transfers.iter().any(|transfer| {
                transfer.id == started.id && transfer.status == TransferStatus::Completed
            })
        },
    )
    .await;
    assert!(joiner_done.incoming_requests.is_empty());
    assert_eq!(
        sha256(&join_dir.join("Downloads").join("trusted-internet.bin")),
        sha256(&trusted_source)
    );

    host.shutdown().await;
    joiner.shutdown().await;
}
