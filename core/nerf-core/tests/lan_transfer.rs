//! End-to-end Stage 2 tests over real sockets and real mDNS on this machine.
//!
//! These tests do not mock the network: they start two independent cores with
//! separate identities and data directories, let them discover each other via
//! mDNS, connect over QUIC/TLS, approve the request, stream files, and verify
//! SHA-256 integrity and history. Two physical PCs are still required for the
//! documented cross-device validation matrix.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nerf_core::{
    CoreError, CoreOptions, EngineSnapshot, NerfCore, SecretStore, SecretStoreError,
    TransferStatus, TransportMethod,
};
use sha2::{Digest, Sha256};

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
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn discovers_approves_and_transfers_files_and_folders_over_lan() {
    let root = tempfile::tempdir().unwrap();
    let receiver_dir = root.path().join("receiver");
    let sender_dir = root.path().join("sender");
    fs::create_dir_all(&receiver_dir).unwrap();
    fs::create_dir_all(&sender_dir).unwrap();

    let receiver = start_core("Receiver PC", &receiver_dir).await;
    let sender = start_core("Sender PC", &sender_dir).await;

    // mDNS discovery in both directions.
    let sender_view = wait_for(&sender, 12, "sender to discover receiver", |snapshot| {
        snapshot
            .devices
            .iter()
            .any(|device| device.name == "Receiver PC")
    })
    .await;
    let _receiver_view = wait_for(&receiver, 12, "receiver to discover sender", |snapshot| {
        snapshot
            .devices
            .iter()
            .any(|device| device.name == "Sender PC")
    })
    .await;

    let receiver_peer = sender_view
        .devices
        .iter()
        .find(|device| device.name == "Receiver PC")
        .unwrap()
        .clone();
    eprintln!(
        "discovered peer {} on methods {:?}, port {}",
        receiver_peer.name, receiver_peer.methods, sender_view.listen_port
    );

    // Build a small tree with multiple files, a nested folder, and an empty folder.
    let source = root.path().join("source");
    fs::create_dir_all(source.join("Album").join("Nested")).unwrap();
    fs::create_dir_all(source.join("Album").join("Empty")).unwrap();
    const NOTES_BYTES: &[u8] = b"notes from sender\n";
    const NESTED_BYTES: &[u8] = br#"{"hello":"nerf"}"#;
    let notes = source.join("notes.txt");
    fs::write(&notes, NOTES_BYTES).unwrap();
    let photo = source.join("Album").join("photo.bin");
    let photo_bytes: Vec<u8> = (0..3_500_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&photo, &photo_bytes).unwrap();
    let nested = source.join("Album").join("Nested").join("data.json");
    fs::write(&nested, NESTED_BYTES).unwrap();
    let expected_total =
        photo_bytes.len() as u64 + NOTES_BYTES.len() as u64 + NESTED_BYTES.len() as u64;

    let started = sender
        .send_files(
            receiver_peer.device_id.clone(),
            vec![
                notes.to_string_lossy().into_owned(),
                source.join("Album").to_string_lossy().into_owned(),
            ],
        )
        .await
        .expect("send should start");
    assert!(matches!(
        started.status,
        TransferStatus::Connecting | TransferStatus::WaitingForApproval
    ));

    let pending = wait_for(&receiver, 15, "incoming request", |snapshot| {
        !snapshot.incoming_requests.is_empty()
    })
    .await;
    let request = &pending.incoming_requests[0];
    assert_eq!(request.from.name, "Sender PC");
    assert_eq!(request.total_files, 3);
    assert_eq!(request.folder_count, 1);
    assert_eq!(request.total_bytes, expected_total);
    assert_eq!(request.items.len(), 2);
    assert!(request.items.iter().any(|item| item.name == "notes.txt"));
    assert!(request.items.iter().any(|item| item.name == "Album"));

    // Before approval nothing is written.
    let downloads = receiver_dir.join("Downloads");
    assert!(!downloads.join("notes.txt").exists());
    assert!(!downloads.join("Album").exists());

    receiver.respond_to_request(&request.id, true).unwrap();

    let sender_done = wait_for(&sender, 30, "sender transfer completion", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|transfer| transfer.id == started.id && transfer.status.is_terminal())
    })
    .await;
    let sent = sender_done
        .transfers
        .iter()
        .find(|transfer| transfer.id == started.id)
        .unwrap();
    eprintln!(
        "first transfer connection method: {:?}",
        sent.connection_method
    );
    assert_eq!(sent.status, TransferStatus::Completed, "{:?}", sent.message);
    assert_eq!(sent.connection_method, Some(TransportMethod::Quic));
    assert_eq!(sent.transferred_bytes, sent.total_bytes);
    assert_eq!(sent.completed_files, 3);

    let receiver_done = wait_for(&receiver, 15, "receiver transfer completion", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|transfer| transfer.id == started.id && transfer.status.is_terminal())
    })
    .await;
    let received = receiver_done
        .transfers
        .iter()
        .find(|transfer| transfer.id == started.id)
        .unwrap();
    assert_eq!(
        received.status,
        TransferStatus::Completed,
        "{:?}",
        received.message
    );
    assert_eq!(received.transferred_bytes, received.total_bytes);
    assert!(received.save_dir.is_some());

    // Exact bytes, nested folder, and empty folder all arrive.
    assert_eq!(
        fs::read(downloads.join("notes.txt")).unwrap(),
        b"notes from sender\n"
    );
    assert_eq!(
        fs::read(downloads.join("Album").join("photo.bin")).unwrap(),
        photo_bytes
    );
    assert_eq!(
        fs::read(downloads.join("Album").join("Nested").join("data.json")).unwrap(),
        br#"{"hello":"nerf"}"#
    );
    assert!(downloads.join("Album").join("Empty").is_dir());

    // Both sides persisted local history; the sent record retains source paths.
    let sender_history = receiver_history_check(&sender_done, &started.id, true);
    let _ = sender_history;
    let received_history = receiver_done
        .history
        .iter()
        .find(|record| record.id == started.id)
        .expect("receiver history");
    assert_eq!(received_history.status, TransferStatus::Completed);
    assert!(received_history.source_paths.is_empty());

    // A second transfer of the same names must not overwrite the first.
    fs::write(&notes, b"second copy\n").unwrap();
    let second = sender
        .send_files(
            receiver_peer.device_id.clone(),
            vec![notes.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    let pending2 = wait_for(&receiver, 15, "second incoming request", |snapshot| {
        snapshot
            .incoming_requests
            .iter()
            .any(|request| request.id == second.id)
    })
    .await;
    let request2 = pending2
        .incoming_requests
        .iter()
        .find(|request| request.id == second.id)
        .unwrap();
    receiver.respond_to_request(&request2.id, true).unwrap();
    wait_for(&sender, 20, "second sender completion", |snapshot| {
        snapshot.transfers.iter().any(|transfer| {
            transfer.id == second.id && transfer.status == TransferStatus::Completed
        })
    })
    .await;
    wait_for(&receiver, 15, "second receiver completion", |snapshot| {
        snapshot.transfers.iter().any(|transfer| {
            transfer.id == second.id && transfer.status == TransferStatus::Completed
        })
    })
    .await;
    assert_eq!(
        fs::read(downloads.join("notes.txt")).unwrap(),
        b"notes from sender\n"
    );
    assert_eq!(
        fs::read(downloads.join("notes (1).txt")).unwrap(),
        b"second copy\n"
    );

    // Rejection path: transfer ends Rejected and writes nothing.
    let reject_file = source.join("reject-me.txt");
    fs::write(&reject_file, b"no").unwrap();
    let third = sender
        .send_files(
            receiver_peer.device_id.clone(),
            vec![reject_file.to_string_lossy().into_owned()],
        )
        .await
        .unwrap();
    let pending3 = wait_for(&receiver, 15, "third incoming request", |snapshot| {
        snapshot
            .incoming_requests
            .iter()
            .any(|request| request.id == third.id)
    })
    .await;
    let request3 = pending3
        .incoming_requests
        .iter()
        .find(|request| request.id == third.id)
        .unwrap();
    receiver.respond_to_request(&request3.id, false).unwrap();
    let rejected = wait_for(&sender, 15, "rejected transfer", |snapshot| {
        snapshot
            .transfers
            .iter()
            .any(|transfer| transfer.id == third.id && transfer.status.is_terminal())
    })
    .await;
    assert_eq!(
        rejected
            .transfers
            .iter()
            .find(|transfer| transfer.id == third.id)
            .unwrap()
            .status,
        TransferStatus::Rejected
    );
    assert!(!downloads.join("reject-me.txt").exists());

    // Invalid path input surfaces as a validation error without a row.
    let err = sender
        .send_files(
            receiver_peer.device_id,
            vec!["Z:\\definitely-missing\\file.txt".into()],
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Validation(_)));

    sender.shutdown().await;
    receiver.shutdown().await;
}

fn receiver_history_check(snapshot: &EngineSnapshot, id: &str, expect_sources: bool) -> bool {
    let record = snapshot
        .history
        .iter()
        .find(|record| record.id == id)
        .expect("sender history record");
    assert_eq!(record.status, TransferStatus::Completed);
    assert_eq!(record.source_paths.is_empty(), !expect_sources);
    assert!(record.finished_at_unix_ms >= record.started_at_unix_ms);
    true
}

#[test]
fn sha256_baseline_matches_known_vector() {
    // Guard against accidental hashing regressions in the test environment.
    let digest = Sha256::digest(b"abc");
    assert_eq!(
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
