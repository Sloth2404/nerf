use std::fs;
use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::configuration::AppSettings;
use crate::device_identity::DeviceIdentity;
use crate::models::{
    EngineSnapshot, NearbyDevice, PauseOrigin, TransferDirection, TransferStatus, TransportMethod,
};
use crate::secure_store::{SecretStore, SecretStoreError};

use super::*;

#[derive(Default)]
struct MemoryStore {
    entries: StdMutex<HashMap<String, Vec<u8>>>,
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

struct TestNode {
    engine: Arc<NetworkEngine>,
    identity: Arc<DeviceIdentity>,
    settings: Arc<RwLock<AppSettings>>,
    dir: PathBuf,
}

async fn start_node(name: &str, dir: &Path) -> TestNode {
    let store = MemoryStore::default();
    let identity = Arc::new(DeviceIdentity::load_or_create(&store, unix_time_ms()).unwrap());
    let mut settings = AppSettings::new(name, dir.join("Downloads"));
    settings.network.discovery_enabled = false;
    settings.network.tcp_fallback = true;
    fs::create_dir_all(dir.join("Downloads")).unwrap();
    let settings = Arc::new(RwLock::new(settings));
    let engine = NetworkEngine::start(identity.clone(), settings.clone(), dir.to_path_buf())
        .await
        .unwrap();
    TestNode {
        engine,
        identity,
        settings,
        dir: dir.to_path_buf(),
    }
}

async fn restart_node(node: &TestNode) -> Arc<NetworkEngine> {
    NetworkEngine::start(
        node.identity.clone(),
        node.settings.clone(),
        node.dir.clone(),
    )
    .await
    .unwrap()
}

fn inject_peer(
    sender: &Arc<NetworkEngine>,
    receiver_id: &str,
    receiver_key: [u8; 32],
    methods: Vec<TransportMethod>,
    port: u16,
) {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let peer = DiscoveredPeer {
        public: NearbyDevice {
            device_id: receiver_id.to_string(),
            name: "Receiver Node".into(),
            platform: "windows".into(),
            methods: methods.clone(),
            trusted: false,
        },
        public_key: receiver_key,
        quic_addresses: if methods.contains(&TransportMethod::Quic) {
            vec![addr]
        } else {
            Vec::new()
        },
        tcp_addresses: if methods.contains(&TransportMethod::Tcp) {
            vec![addr]
        } else {
            Vec::new()
        },
    };
    lock_state(&sender.shared)
        .peers
        .insert("test-peer".into(), peer);
    sender.shared.publish();
}

async fn wait_for(
    engine: &NetworkEngine,
    seconds: u64,
    label: &str,
    mut predicate: impl FnMut(&EngineSnapshot) -> bool,
) -> EngineSnapshot {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let snapshot = engine.snapshot();
        if predicate(&snapshot) {
            return snapshot;
        }
        if Instant::now() > deadline {
            panic!("timed out waiting for {label}: {snapshot:#?}");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

fn write_large_file(path: &Path, size: usize, fill: u8) {
    let mut file = fs::File::create(path).unwrap();
    let block = vec![fill; 1024 * 1024];
    let mut remaining = size;
    while remaining > 0 {
        let length = remaining.min(block.len());
        file.write_all(&block[..length]).unwrap();
        remaining -= length;
    }
    file.flush().unwrap();
}

fn transfer<'a>(snapshot: &'a EngineSnapshot, id: &str) -> &'a TransferView {
    snapshot
        .transfers
        .iter()
        .find(|transfer| transfer.id == id)
        .unwrap_or_else(|| panic!("transfer {id} missing"))
}

const BOTH: [TransportMethod; 2] = [TransportMethod::Quic, TransportMethod::Tcp];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tcp_fallback_completes_when_peer_only_advertises_tcp() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;

    let payload: Vec<u8> = (0..1_400_000u32).map(|i| (i % 239) as u8).collect();
    let source = sender.dir.join("tcp-fallback.bin");
    fs::write(&source, &payload).unwrap();

    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        receiver.engine.shared.listen_port,
    );

    let started = sender
        .engine
        .send_files(receiver_id, vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "incoming TCP request", |snapshot| {
        snapshot
            .incoming_requests
            .iter()
            .any(|request| request.id == started.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&started.id, true)
        .unwrap();

    let done = wait_for(&sender.engine, 20, "TCP sender completion", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|transfer| transfer.id == started.id && transfer.status.is_terminal())
    })
    .await;
    let sent = transfer(&done, &started.id);
    assert_eq!(sent.connection_method, Some(TransportMethod::Tcp));
    assert_eq!(sent.status, TransferStatus::Completed, "{:?}", sent.message);
    assert_eq!(sent.direction, TransferDirection::Send);

    let received = wait_for(
        &receiver.engine,
        10,
        "TCP receiver completion",
        |snapshot| {
            snapshot
                .transfers
                .iter()
                .any(|transfer| transfer.id == started.id && transfer.status.is_terminal())
        },
    )
    .await;
    assert_eq!(
        transfer(&received, &started.id).status,
        TransferStatus::Completed
    );
    assert_eq!(
        fs::read(receiver.dir.join("Downloads").join("tcp-fallback.bin")).unwrap(),
        payload
    );
    assert_eq!(received.history.len(), 1);
    assert!(received.history[0].save_dir.is_some());

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrong_pinned_key_fails_before_a_request_becomes_visible() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;

    let source = sender.dir.join("secret.txt");
    fs::write(&source, b"must not be sent to an unverified peer").unwrap();

    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        [7u8; 32],
        BOTH.to_vec(),
        receiver.engine.shared.listen_port,
    );
    let started = sender
        .engine
        .send_files(receiver_id, vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    let done = wait_for(&sender.engine, 15, "pinned-key failure", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|transfer| transfer.id == started.id && transfer.status.is_terminal())
    })
    .await;
    let row = transfer(&done, &started.id);
    assert_eq!(row.status, TransferStatus::Failed);
    let message = row.message.clone().unwrap_or_default();
    assert!(
        message.contains("Couldn't reach") || message.contains("verify"),
        "unexpected message: {message}"
    );
    let receiver_snapshot = receiver.engine.snapshot();
    assert!(receiver_snapshot.incoming_requests.is_empty());
    assert!(receiver_snapshot.transfers.is_empty());
    assert!(!receiver.dir.join("Downloads").join("secret.txt").exists());

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancels_active_transfers_from_either_side_and_cleans_up() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        BOTH.to_vec(),
        receiver.engine.shared.listen_port,
    );
    let downloads = receiver.dir.join("Downloads");

    // Receiver cancels while bytes are in flight.
    let big1 = sender.dir.join("cancel-from-receiver.bin");
    write_large_file(&big1, 64 * 1024 * 1024, 0x5a);
    let first = sender
        .engine
        .send_files(
            receiver_id.clone(),
            vec![big1.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "first incoming", |snapshot| {
        snapshot.incoming_requests.iter().any(|r| r.id == first.id)
    })
    .await;
    receiver.engine.respond_to_request(&first.id, true).unwrap();
    wait_for(&receiver.engine, 10, "first receive row", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|row| row.id == first.id && row.status == TransferStatus::Transferring)
    })
    .await;
    receiver.engine.cancel_transfer(&first.id).unwrap();
    let receiver_end = wait_for(&receiver.engine, 15, "receiver cancel", |snapshot| {
        transfer(snapshot, &first.id).status.is_terminal()
    })
    .await;
    assert_eq!(
        transfer(&receiver_end, &first.id).status,
        TransferStatus::Canceled
    );
    wait_for(
        &sender.engine,
        15,
        "sender sees remote cancel",
        |snapshot| transfer(snapshot, &first.id).status == TransferStatus::Canceled,
    )
    .await;
    assert!(!downloads.join("cancel-from-receiver.bin").exists());
    let leftovers: Vec<_> = fs::read_dir(&downloads)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        leftovers.is_empty(),
        "partial files must be removed: {leftovers:?}"
    );

    // Sender cancels while bytes are in flight.
    let big2 = sender.dir.join("cancel-from-sender.bin");
    write_large_file(&big2, 64 * 1024 * 1024, 0xa5);
    let second = sender
        .engine
        .send_files(receiver_id, vec![big2.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "second incoming", |snapshot| {
        snapshot.incoming_requests.iter().any(|r| r.id == second.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&second.id, true)
        .unwrap();
    wait_for(&sender.engine, 10, "sender transferring", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|row| row.id == second.id && row.status == TransferStatus::Transferring)
    })
    .await;
    sender.engine.cancel_transfer(&second.id).unwrap();
    let sender_end = wait_for(&sender.engine, 15, "sender cancel", |snapshot| {
        transfer(snapshot, &second.id).status.is_terminal()
    })
    .await;
    assert_eq!(
        transfer(&sender_end, &second.id).status,
        TransferStatus::Canceled
    );
    let receiver_end = wait_for(
        &receiver.engine,
        15,
        "receiver sees remote cancel",
        |snapshot| transfer(snapshot, &second.id).status == TransferStatus::Canceled,
    )
    .await;
    assert!(!downloads.join("cancel-from-sender.bin").exists());
    assert!(
        receiver_end
            .history
            .iter()
            .any(|record| record.id == second.id && record.status == TransferStatus::Canceled)
    );

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_and_resume_from_either_side_completes() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Quic],
        receiver.engine.shared.listen_port,
    );
    let downloads = receiver.dir.join("Downloads");

    // Sender pauses, waits, resumes.
    let file1 = sender.dir.join("sender-pause.bin");
    write_large_file(&file1, 96 * 1024 * 1024, 0x3c);
    let first = sender
        .engine
        .send_files(
            receiver_id.clone(),
            vec![file1.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "first incoming", |s| {
        s.incoming_requests.iter().any(|r| r.id == first.id)
    })
    .await;
    receiver.engine.respond_to_request(&first.id, true).unwrap();
    let progressed = wait_for(&sender.engine, 15, "first transfer progress", |s| {
        let row = transfer(s, &first.id);
        row.status == TransferStatus::Transferring && row.transferred_bytes > 2 * 1024 * 1024
    })
    .await;
    assert!(
        transfer(&progressed, &first.id).transferred_bytes
            < transfer(&progressed, &first.id).total_bytes
    );
    sender.engine.pause_transfer(&first.id).unwrap();
    let paused = wait_for(&sender.engine, 10, "sender local pause", |s| {
        let row = transfer(s, &first.id);
        row.status == TransferStatus::Paused && row.paused_by == Some(PauseOrigin::Local)
    })
    .await;
    assert_eq!(transfer(&paused, &first.id).status, TransferStatus::Paused);
    wait_for(&receiver.engine, 10, "receiver sees sender pause", |s| {
        let row = transfer(s, &first.id);
        row.status == TransferStatus::Paused && row.paused_by == Some(PauseOrigin::Remote)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let at_pause = receiver.engine.snapshot();
    let bytes_at_pause = transfer(&at_pause, &first.id).transferred_bytes;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let still_paused = receiver.engine.snapshot();
    assert_eq!(
        transfer(&still_paused, &first.id).status,
        TransferStatus::Paused
    );
    assert_eq!(
        transfer(&still_paused, &first.id).transferred_bytes,
        bytes_at_pause
    );
    sender.engine.resume_transfer(&first.id).unwrap();
    wait_for(&sender.engine, 30, "first completion", |s| {
        transfer(s, &first.id).status == TransferStatus::Completed
    })
    .await;
    wait_for(&receiver.engine, 20, "first receive completion", |s| {
        transfer(s, &first.id).status == TransferStatus::Completed
    })
    .await;
    assert_eq!(
        fs::read(downloads.join("sender-pause.bin")).unwrap().len(),
        96 * 1024 * 1024
    );

    // Receiver pauses, waits, resumes.
    let file2 = sender.dir.join("receiver-pause.bin");
    write_large_file(&file2, 96 * 1024 * 1024, 0xc3);
    let second = sender
        .engine
        .send_files(receiver_id, vec![file2.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "second incoming", |s| {
        s.incoming_requests.iter().any(|r| r.id == second.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&second.id, true)
        .unwrap();
    wait_for(&receiver.engine, 15, "second transfer progress", |s| {
        s.transfers.iter().any(|row| {
            row.id == second.id
                && row.status == TransferStatus::Transferring
                && row.transferred_bytes > 2 * 1024 * 1024
        })
    })
    .await;
    receiver.engine.pause_transfer(&second.id).unwrap();
    wait_for(&receiver.engine, 10, "receiver local pause", |s| {
        let row = transfer(s, &second.id);
        row.status == TransferStatus::Paused && row.paused_by == Some(PauseOrigin::Local)
    })
    .await;
    wait_for(&sender.engine, 10, "sender sees receiver pause", |s| {
        let row = transfer(s, &second.id);
        row.status == TransferStatus::Paused && row.paused_by == Some(PauseOrigin::Remote)
    })
    .await;
    // The remote side cannot resume a pause it did not initiate.
    assert!(sender.engine.resume_transfer(&second.id).is_err());
    receiver.engine.resume_transfer(&second.id).unwrap();
    wait_for(&sender.engine, 30, "second completion", |s| {
        transfer(s, &second.id).status == TransferStatus::Completed
    })
    .await;
    wait_for(&receiver.engine, 20, "second receive completion", |s| {
        transfer(s, &second.id).status == TransferStatus::Completed
    })
    .await;
    assert_eq!(
        fs::read(downloads.join("receiver-pause.bin"))
            .unwrap()
            .len(),
        96 * 1024 * 1024
    );

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

struct CuttingProxy {
    port: u16,
    sent_per_connection: Arc<StdMutex<Vec<u64>>>,
    task: JoinHandle<()>,
}

/// TCP proxy that severs the first forwarded connection after `cut_bytes`
/// have been sent upstream so tests can simulate a real network interruption
/// deterministically, then forwards retries normally.
async fn start_cutting_proxy(target_port: u16, cut_bytes: u64) -> CuttingProxy {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let sent_per_connection = Arc::new(StdMutex::new(Vec::<u64>::new()));
    let counters = sent_per_connection.clone();
    let task = tokio::spawn(async move {
        let mut first = true;
        loop {
            let Ok((client, _)) = listener.accept().await else {
                break;
            };
            let cut = first;
            first = false;
            let counters = counters.clone();
            tokio::spawn(async move {
                let Ok(upstream) = TcpStream::connect((Ipv4Addr::LOCALHOST, target_port)).await
                else {
                    return;
                };
                let _ = client.set_nodelay(true);
                let _ = upstream.set_nodelay(true);
                let (mut client_read, mut client_write) = client.into_split();
                let (mut upstream_read, mut upstream_write) = upstream.into_split();
                let mut up_task = tokio::spawn(async move {
                    let mut buffer = vec![0u8; 64 * 1024];
                    let mut sent = 0u64;
                    loop {
                        let read = match client_read.read(&mut buffer).await {
                            Ok(0) | Err(_) => break,
                            Ok(read) => read,
                        };
                        if upstream_write.write_all(&buffer[..read]).await.is_err() {
                            break;
                        }
                        sent += read as u64;
                        if cut && sent >= cut_bytes {
                            break;
                        }
                    }
                    sent
                });
                let down_task = tokio::spawn(async move {
                    let mut buffer = vec![0u8; 64 * 1024];
                    loop {
                        let read = match upstream_read.read(&mut buffer).await {
                            Ok(0) | Err(_) => break,
                            Ok(read) => read,
                        };
                        if client_write.write_all(&buffer[..read]).await.is_err() {
                            break;
                        }
                    }
                });
                if cut {
                    let sent = (&mut up_task).await.unwrap_or(0);
                    down_task.abort();
                    counters.lock().unwrap().push(sent);
                } else {
                    let sent = up_task.await.unwrap_or(0);
                    down_task.abort();
                    counters.lock().unwrap().push(sent);
                }
            });
        }
    });
    CuttingProxy {
        port,
        sent_per_connection,
        task,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn resume_after_connection_drop_continues_from_verified_chunks() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    let proxy = start_cutting_proxy(receiver.engine.shared.listen_port, 8 * 1024 * 1024).await;
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        proxy.port,
    );

    let size = 96 * 1024 * 1024usize;
    let source = sender.dir.join("resume-me.bin");
    write_large_file(&source, size, 0x77);
    let started = sender
        .engine
        .send_files(receiver_id, vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "incoming before drop", |s| {
        s.incoming_requests.iter().any(|r| r.id == started.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&started.id, true)
        .unwrap();

    let sender_failed = wait_for(&sender.engine, 20, "sender network failure", |s| {
        transfer(s, &started.id).status.is_terminal()
    })
    .await;
    let sender_row = transfer(&sender_failed, &started.id);
    assert_eq!(sender_row.status, TransferStatus::Failed);
    assert!(
        sender_row.can_resume,
        "sender failure should be resumable: {:?}",
        sender_row.message
    );
    let receiver_failed = wait_for(&receiver.engine, 20, "receiver network failure", |s| {
        transfer(s, &started.id).status.is_terminal()
    })
    .await;
    let receiver_row = transfer(&receiver_failed, &started.id);
    assert_eq!(receiver_row.status, TransferStatus::Failed);
    assert!(
        receiver_row.can_resume,
        "receiver failure should keep partial data: {:?}",
        receiver_row.message
    );
    assert!(receiver_row.transferred_bytes > 0);
    assert!(receiver_row.transferred_bytes < receiver_row.total_bytes);
    assert!(
        receiver_failed
            .history
            .iter()
            .any(|record| record.id == started.id && record.can_resume)
    );
    assert!(receiver_failed.incoming_requests.is_empty());
    let downloads = receiver.dir.join("Downloads");
    assert!(
        !downloads.join("resume-me.bin").exists(),
        "final file must not exist before completion"
    );

    let view = sender.engine.retry_transfer(&started.id).await.unwrap();
    assert_eq!(view.id, started.id);
    let sender_done = wait_for(&sender.engine, 40, "sender resumed completion", |s| {
        transfer(s, &started.id).status == TransferStatus::Completed
    })
    .await;
    assert!(!transfer(&sender_done, &started.id).can_resume);
    let receiver_done = wait_for(&receiver.engine, 20, "receiver resumed completion", |s| {
        transfer(s, &started.id).status == TransferStatus::Completed
    })
    .await;
    let received = fs::read(downloads.join("resume-me.bin")).unwrap();
    assert_eq!(received.len(), size);
    assert!(received.iter().all(|byte| *byte == 0x77));
    assert!(
        receiver_done
            .history
            .iter()
            .any(|record| record.id == started.id && record.status == TransferStatus::Completed)
    );
    assert!(
        !receiver_done
            .history
            .iter()
            .any(|record| record.id == started.id && record.status == TransferStatus::Failed)
    );
    assert!(
        lock_state(&receiver.engine.shared)
            .receive_sessions
            .is_empty()
    );
    assert!(lock_state(&sender.engine.shared).sender_resumes.is_empty());

    let counters = proxy.sent_per_connection.lock().unwrap().clone();
    assert!(counters.len() >= 2, "proxy connections: {counters:?}");
    let resumed_bytes = counters[1];
    assert!(
        resumed_bytes > 0 && (resumed_bytes as usize) < size,
        "retry should send only the remaining data: sent {resumed_bytes} of {size}"
    );

    proxy.task.abort();
    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pairing_trusts_devices_and_trusted_sender_is_auto_accepted() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    let sender_id = sender.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        receiver.engine.shared.listen_port,
    );

    let invite = receiver.engine.create_pairing_invite().await.unwrap();
    assert_eq!(invite.code.len(), 8);
    assert!(invite.uri.starts_with("nerf://pair?v=2&"));
    assert!(receiver.engine.snapshot().pairing_invite.is_some());

    // A wrong code is rejected and does not trust the device.
    let wrong = if invite.code.starts_with("AAAA") {
        "BBBBBBBB"
    } else {
        "AAAAAAAA"
    };
    let err = sender
        .engine
        .pair_with_device(&receiver_id, wrong)
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Validation(_)), "{err}");
    assert!(sender.engine.snapshot().trusted_devices.is_empty());
    assert!(receiver.engine.snapshot().trusted_devices.is_empty());

    // The formatted code is accepted, trusts both sides, and consumes the invite.
    let formatted = format!("{}-{}", &invite.code[..4], &invite.code[4..]);
    let paired = sender
        .engine
        .pair_with_device(&receiver_id, &formatted)
        .await
        .unwrap();
    assert_eq!(paired.device_id, receiver_id);
    assert!(
        sender
            .engine
            .snapshot()
            .trusted_devices
            .iter()
            .any(|device| device.device_id == receiver_id)
    );
    let receiver_after_pairing = receiver.engine.snapshot();
    assert!(receiver_after_pairing.pairing_invite.is_none());
    assert!(
        receiver_after_pairing
            .trusted_devices
            .iter()
            .any(|device| device.device_id == sender_id)
    );

    // A trusted sender is accepted without an approval prompt.
    let trusted_file = sender.dir.join("trusted.bin");
    fs::write(&trusted_file, b"trusted devices skip the prompt").unwrap();
    let trusted_transfer = sender
        .engine
        .send_files(
            receiver_id.clone(),
            vec![trusted_file.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    let receiver_done = wait_for(
        &receiver.engine,
        20,
        "trusted auto-accepted transfer",
        |s| {
            s.transfers
                .iter()
                .any(|t| t.id == trusted_transfer.id && t.status == TransferStatus::Completed)
        },
    )
    .await;
    assert!(receiver_done.incoming_requests.is_empty());
    assert_eq!(
        fs::read(receiver.dir.join("Downloads").join("trusted.bin")).unwrap(),
        b"trusted devices skip the prompt"
    );

    // Removing trust restores manual approval.
    let receiver_trusts_sender = receiver
        .engine
        .snapshot()
        .trusted_devices
        .iter()
        .any(|d| d.device_id == sender_id);
    assert!(receiver_trusts_sender);
    receiver
        .engine
        .remove_trusted_device(&sender_id)
        .await
        .unwrap();
    let untrusted_file = sender.dir.join("untrusted.txt");
    fs::write(&untrusted_file, b"ask first").unwrap();
    let untrusted_transfer = sender
        .engine
        .send_files(
            receiver_id,
            vec![untrusted_file.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    wait_for(
        &receiver.engine,
        15,
        "manual request after trust removal",
        |s| {
            s.incoming_requests
                .iter()
                .any(|r| r.id == untrusted_transfer.id)
        },
    )
    .await;
    receiver
        .engine
        .respond_to_request(&untrusted_transfer.id, false)
        .unwrap();
    let rejected = wait_for(&sender.engine, 15, "rejected after trust removal", |s| {
        s.transfers
            .iter()
            .any(|t| t.id == untrusted_transfer.id && t.status.is_terminal())
    })
    .await;
    assert_eq!(
        transfer(&rejected, &untrusted_transfer.id).status,
        TransferStatus::Rejected
    );

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pairing_invite_locks_out_after_repeated_wrong_codes() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        receiver.engine.shared.listen_port,
    );
    let invite = receiver.engine.create_pairing_invite().await.unwrap();
    let wrong = if invite.code.starts_with("AAAA") {
        "BBBBBBBB"
    } else {
        "AAAAAAAA"
    };
    for _ in 0..5 {
        assert!(
            sender
                .engine
                .pair_with_device(&receiver_id, wrong)
                .await
                .is_err()
        );
    }
    assert!(receiver.engine.snapshot().pairing_invite.is_none());
    let formatted = format!("{}-{}", &invite.code[..4], &invite.code[4..]);
    assert!(
        sender
            .engine
            .pair_with_device(&receiver_id, &formatted)
            .await
            .is_err()
    );
    assert!(receiver.engine.snapshot().trusted_devices.is_empty());
    assert!(sender.engine.snapshot().trusted_devices.is_empty());

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pending_receive_transfer_can_be_discarded() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    let proxy = start_cutting_proxy(receiver.engine.shared.listen_port, 4 * 1024 * 1024).await;
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        proxy.port,
    );
    let source = sender.dir.join("discard-me.bin");
    write_large_file(&source, 64 * 1024 * 1024, 0x11);
    let started = sender
        .engine
        .send_files(receiver_id, vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "incoming before discard", |s| {
        s.incoming_requests.iter().any(|r| r.id == started.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&started.id, true)
        .unwrap();
    wait_for(&receiver.engine, 20, "failed receive before discard", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started.id && row.status == TransferStatus::Failed)
    })
    .await;
    let downloads = receiver.dir.join("Downloads");
    assert!(
        fs::read_dir(&downloads).unwrap().next().is_some(),
        "temp data should exist before discard"
    );
    receiver.engine.discard_partial(&started.id).await.unwrap();
    let after = receiver.engine.snapshot();
    assert!(!transfer(&after, &started.id).can_resume);
    assert!(
        lock_state(&receiver.engine.shared)
            .receive_sessions
            .is_empty()
    );
    let leftovers: Vec<_> = fs::read_dir(&downloads)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert!(
        leftovers.is_empty(),
        "discard should remove partial files and created folders"
    );

    proxy.task.abort();
    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn resume_after_both_devices_restart_uses_persisted_state() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    let proxy = start_cutting_proxy(receiver.engine.shared.listen_port, 6 * 1024 * 1024).await;
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        proxy.port,
    );

    let size = 48 * 1024 * 1024usize;
    let source = sender.dir.join("restart-resume.bin");
    write_large_file(&source, size, 0x42);
    let started = sender
        .engine
        .send_files(
            receiver_id.clone(),
            vec![source.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "incoming before restart", |s| {
        s.incoming_requests.iter().any(|r| r.id == started.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&started.id, true)
        .unwrap();
    wait_for(&sender.engine, 20, "sender failure before restart", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started.id && row.status == TransferStatus::Failed)
    })
    .await;
    wait_for(
        &receiver.engine,
        20,
        "receiver failure before restart",
        |s| {
            s.transfers
                .iter()
                .any(|row| row.id == started.id && row.status == TransferStatus::Failed)
        },
    )
    .await;

    // Simulate closing both apps: memory state disappears, only JSON remains.
    proxy.task.abort();
    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;

    let sender_engine = restart_node(&sender).await;
    let receiver_engine = restart_node(&receiver).await;
    assert_eq!(
        lock_state(&receiver_engine.shared).receive_sessions.len(),
        1
    );
    assert_eq!(lock_state(&sender_engine.shared).sender_resumes.len(), 1);
    inject_peer(
        &sender_engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        receiver_engine.shared.listen_port,
    );

    sender_engine.retry_transfer(&started.id).await.unwrap();
    let receiver_done = wait_for(
        &receiver_engine,
        40,
        "receiver completion after restart",
        |s| {
            s.transfers
                .iter()
                .any(|row| row.id == started.id && row.status == TransferStatus::Completed)
        },
    )
    .await;
    wait_for(&sender_engine, 20, "sender completion after restart", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started.id && row.status == TransferStatus::Completed)
    })
    .await;
    assert!(receiver_done.incoming_requests.is_empty());
    let received = fs::read(receiver.dir.join("Downloads").join("restart-resume.bin")).unwrap();
    assert_eq!(received.len(), size);
    assert!(received.iter().all(|byte| *byte == 0x42));
    assert!(
        lock_state(&receiver_engine.shared)
            .receive_sessions
            .is_empty()
    );
    assert!(lock_state(&sender_engine.shared).sender_resumes.is_empty());

    sender_engine.shutdown().await;
    receiver_engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn concurrent_transfers_complete_independently() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        BOTH.to_vec(),
        receiver.engine.shared.listen_port,
    );

    let mut started = Vec::new();
    for index in 0u8..3 {
        let source = sender.dir.join(format!("parallel-{index}.bin"));
        write_large_file(&source, 3 * 1024 * 1024, 0x30 + index);
        let view = sender
            .engine
            .send_files(
                receiver_id.clone(),
                vec![source.to_string_lossy().into_owned()],
            )
            .await
            .unwrap();
        started.push(view.id);
    }
    wait_for(&receiver.engine, 10, "all incoming requests", |s| {
        started
            .iter()
            .all(|id| s.incoming_requests.iter().any(|r| &r.id == id))
    })
    .await;
    // Approve one while rejecting another to prove decisions are per-transfer.
    receiver
        .engine
        .respond_to_request(&started[0], true)
        .unwrap();
    receiver
        .engine
        .respond_to_request(&started[1], false)
        .unwrap();
    receiver
        .engine
        .respond_to_request(&started[2], true)
        .unwrap();

    for id in [&started[0], &started[2]] {
        wait_for(&sender.engine, 25, "parallel sender completion", |s| {
            s.transfers
                .iter()
                .any(|row| &row.id == id && row.status == TransferStatus::Completed)
        })
        .await;
        wait_for(&receiver.engine, 20, "parallel receiver completion", |s| {
            s.transfers
                .iter()
                .any(|row| &row.id == id && row.status == TransferStatus::Completed)
        })
        .await;
    }
    let rejected = wait_for(&sender.engine, 15, "parallel rejection", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started[1] && row.status == TransferStatus::Rejected)
    })
    .await;
    assert_eq!(
        transfer(&rejected, &started[1]).status,
        TransferStatus::Rejected
    );
    let downloads = receiver.dir.join("Downloads");
    for (index, id) in [0usize, 2].into_iter().zip([&started[0], &started[2]]) {
        let bytes = fs::read(downloads.join(format!("parallel-{index}.bin"))).unwrap();
        assert_eq!(bytes.len(), 3 * 1024 * 1024);
        assert!(bytes.iter().all(|byte| *byte == 0x30 + index as u8));
        assert!(
            receiver
                .engine
                .snapshot()
                .transfers
                .iter()
                .any(|row| &row.id == id && row.status == TransferStatus::Completed)
        );
    }
    assert!(!downloads.join("parallel-1.bin").exists());

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_while_paused_releases_both_sides_and_cleans_up() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Quic],
        receiver.engine.shared.listen_port,
    );
    let source = sender.dir.join("paused-cancel.bin");
    write_large_file(&source, 64 * 1024 * 1024, 0x6b);
    let started = sender
        .engine
        .send_files(receiver_id, vec![source.to_string_lossy().into_owned()])
        .await
        .unwrap();
    wait_for(&receiver.engine, 10, "incoming before pause", |s| {
        s.incoming_requests.iter().any(|r| r.id == started.id)
    })
    .await;
    receiver
        .engine
        .respond_to_request(&started.id, true)
        .unwrap();
    wait_for(&receiver.engine, 15, "progress before pause", |s| {
        s.transfers.iter().any(|row| {
            row.id == started.id
                && row.status == TransferStatus::Transferring
                && row.transferred_bytes > 1024 * 1024
        })
    })
    .await;
    receiver.engine.pause_transfer(&started.id).unwrap();
    wait_for(&receiver.engine, 10, "receiver paused", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started.id && row.status == TransferStatus::Paused)
    })
    .await;
    wait_for(&sender.engine, 10, "sender remote paused", |s| {
        s.transfers.iter().any(|row| {
            row.id == started.id
                && row.status == TransferStatus::Paused
                && row.paused_by == Some(PauseOrigin::Remote)
        })
    })
    .await;
    receiver.engine.cancel_transfer(&started.id).unwrap();
    wait_for(
        &receiver.engine,
        15,
        "receiver canceled while paused",
        |s| {
            s.transfers
                .iter()
                .any(|row| row.id == started.id && row.status == TransferStatus::Canceled)
        },
    )
    .await;
    wait_for(&sender.engine, 15, "sender sees cancel while paused", |s| {
        s.transfers
            .iter()
            .any(|row| row.id == started.id && row.status == TransferStatus::Canceled)
    })
    .await;
    let downloads = receiver.dir.join("Downloads");
    let leftovers: Vec<_> = fs::read_dir(&downloads)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert!(
        leftovers.is_empty(),
        "cancel while paused must remove partial files"
    );
    assert!(
        lock_state(&receiver.engine.shared)
            .receive_sessions
            .is_empty()
    );

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pairing_trust_survives_restart_and_expired_invites_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let receiver = start_node("Receiver", &root.path().join("receiver")).await;
    let sender = start_node("Sender", &root.path().join("sender")).await;
    let receiver_id = receiver.identity.summary().device_id.clone();
    let sender_id = sender.identity.summary().device_id.clone();
    inject_peer(
        &sender.engine,
        &receiver_id,
        receiver.identity.verifying_key_bytes(),
        vec![TransportMethod::Tcp],
        receiver.engine.shared.listen_port,
    );

    let invite = receiver.engine.create_pairing_invite().await.unwrap();
    let formatted = format!("{}-{}", &invite.code[..4], &invite.code[4..]);
    sender
        .engine
        .pair_with_device(&receiver_id, &formatted)
        .await
        .unwrap();

    // Expire a fresh invite without waiting five minutes.
    let expired = receiver.engine.create_pairing_invite().await.unwrap();
    {
        let mut state = lock_state(&receiver.engine.shared);
        state.pairing_invite.as_mut().unwrap().expires_at_unix_ms = 0;
    }
    let err = sender
        .engine
        .pair_with_device(&receiver_id, &expired.code)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("expired"), "{err}");
    assert!(receiver.engine.snapshot().pairing_invite.is_none());

    sender.engine.shutdown().await;
    receiver.engine.shutdown().await;
    let sender_engine = restart_node(&sender).await;
    let receiver_engine = restart_node(&receiver).await;
    assert!(
        sender_engine
            .snapshot()
            .trusted_devices
            .iter()
            .any(|device| device.device_id == receiver_id)
    );
    assert!(
        receiver_engine
            .snapshot()
            .trusted_devices
            .iter()
            .any(|device| device.device_id == sender_id)
    );

    sender_engine.shutdown().await;
    receiver_engine.shutdown().await;
}
