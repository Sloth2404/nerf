//! Development-only headless peer used to exercise Stage 2 between two
//! processes on one PC (and for UI end-to-end tests). Not part of the shipped
//! desktop application.
//!
//! Reads JSON-line commands from stdin and emits JSON-line events on stdout.
//! Run with:
//! `cargo run -p nerf-core --example lan_peer -- --name "Nerf Peer" --data-dir <dir> --downloads <dir>`

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use nerf_core::{
    CoreOptions, EngineSnapshot, NerfCore, SecretStore, SecretStoreError, TransferStatus,
};
use tokio::io::{AsyncBufReadExt, BufReader};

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

fn emit(value: serde_json::Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

fn status_key(status: TransferStatus) -> &'static str {
    match status {
        TransferStatus::Connecting => "connecting",
        TransferStatus::WaitingForApproval => "waitingForApproval",
        TransferStatus::Transferring => "transferring",
        TransferStatus::Paused => "paused",
        TransferStatus::Verifying => "verifying",
        TransferStatus::Completed => "completed",
        TransferStatus::Failed => "failed",
        TransferStatus::Rejected => "rejected",
        TransferStatus::Canceled => "canceled",
    }
}

fn emit_snapshot_delta(
    snapshot: &EngineSnapshot,
    seen_incoming: &mut HashSet<String>,
    seen_transfers: &mut HashMap<String, String>,
    seen_devices: &mut Vec<String>,
) {
    let device_ids: Vec<String> = snapshot
        .devices
        .iter()
        .map(|device| device.device_id.clone())
        .collect();
    if &device_ids != seen_devices {
        *seen_devices = device_ids;
        emit(serde_json::json!({
            "event": "devices",
            "devices": snapshot.devices.iter().map(|device| serde_json::json!({
                "deviceId": device.device_id,
                "name": device.name,
                "platform": device.platform,
                "methods": device.methods,
                "trusted": device.trusted,
            })).collect::<Vec<_>>(),
        }));
    }

    let current_incoming: HashSet<String> = snapshot
        .incoming_requests
        .iter()
        .map(|request| request.id.clone())
        .collect();
    seen_incoming.retain(|id| current_incoming.contains(id));
    for request in &snapshot.incoming_requests {
        if seen_incoming.insert(request.id.clone()) {
            emit(serde_json::json!({
                "event": "incoming",
                "id": request.id,
                "from": request.from.name,
                "fromPlatform": request.from.platform,
                "totalFiles": request.total_files,
                "folderCount": request.folder_count,
                "totalBytes": request.total_bytes,
                "items": request.items.iter().map(|item| item.name.clone()).collect::<Vec<_>>(),
            }));
        }
    }

    let current_transfers: HashSet<String> = snapshot
        .transfers
        .iter()
        .map(|transfer| transfer.id.clone())
        .collect();
    seen_transfers.retain(|id, _| current_transfers.contains(id));
    for transfer in &snapshot.transfers {
        let key = format!(
            "{}:{}",
            status_key(transfer.status),
            transfer
                .connection_method
                .map(|m| match m {
                    nerf_core::TransportMethod::Quic => "quic",
                    nerf_core::TransportMethod::Tcp => "tcp",
                })
                .unwrap_or("none")
        );
        if seen_transfers.get(&transfer.id) != Some(&key) {
            seen_transfers.insert(transfer.id.clone(), key);
            emit(serde_json::json!({
                "event": "transfer",
                "id": transfer.id,
                "direction": match transfer.direction {
                    nerf_core::TransferDirection::Send => "send",
                    nerf_core::TransferDirection::Receive => "receive",
                },
                "peer": transfer.peer.name,
                "status": status_key(transfer.status),
                "method": transfer.connection_method.map(|m| match m {
                    nerf_core::TransportMethod::Quic => "quic",
                    nerf_core::TransportMethod::Tcp => "tcp",
                }),
                "transferredBytes": transfer.transferred_bytes,
                "totalBytes": transfer.total_bytes,
                "message": transfer.message,
                "pausedBy": transfer.paused_by.map(|origin| match origin {
                    nerf_core::PauseOrigin::Local => "local",
                    nerf_core::PauseOrigin::Remote => "remote",
                }),
                "canResume": transfer.can_resume,
            }));
        }
    }
}

#[tokio::main]
async fn main() {
    let mut name = "Nerf Peer".to_string();
    let mut data_dir = PathBuf::from("nerf-peer-data");
    let mut downloads = PathBuf::from("nerf-peer-downloads");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--name" => name = args.next().unwrap_or(name),
            "--data-dir" => data_dir = PathBuf::from(args.next().unwrap_or_default()),
            "--downloads" => downloads = PathBuf::from(args.next().unwrap_or_default()),
            _ => {}
        }
    }

    let core = NerfCore::initialize_with_store(
        CoreOptions {
            app_data_dir: data_dir,
            default_download_dir: downloads,
            default_device_name: name,
        },
        Arc::new(MemoryStore::default()),
    )
    .await
    .expect("peer core should start");

    let mut rx = core.subscribe_engine();
    let initial = core.engine_snapshot();
    emit(serde_json::json!({
        "event": "ready",
        "deviceId": core.identity_summary().device_id,
        "name": core.identity_summary().device_id, // overwritten below by snapshot name
        "port": initial.listen_port,
    }));
    // Re-emit with the friendly name from settings.
    emit(serde_json::json!({
        "event": "profile",
        "name": core.settings().await.device_name,
        "port": initial.listen_port,
    }));

    let mut seen_incoming = HashSet::new();
    let mut seen_transfers = HashMap::new();
    let mut seen_devices = Vec::new();
    emit_snapshot_delta(
        &initial,
        &mut seen_incoming,
        &mut seen_transfers,
        &mut seen_devices,
    );

    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();

    loop {
        tokio::select! {
            changed = rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let snapshot = rx.borrow_and_update().clone();
                emit_snapshot_delta(&snapshot, &mut seen_incoming, &mut seen_transfers, &mut seen_devices);
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(command) = serde_json::from_str::<serde_json::Value>(trimmed) else {
                    emit(serde_json::json!({"event":"error","message":"invalid JSON command"}));
                    continue;
                };
                let cmd = command.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                match cmd {
                    "send" => {
                        let to = command.get("to").and_then(|v| v.as_str()).unwrap_or("");
                        let paths: Vec<String> = command.get("paths")
                            .and_then(|v| v.as_array())
                            .map(|items| items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        let snapshot = core.engine_snapshot();
                        let Some(device) = snapshot.devices.iter().find(|d| d.name == to || d.device_id == to).cloned() else {
                            emit(serde_json::json!({"event":"error","message":format!("device not found: {to}")}));
                            continue;
                        };
                        match core.send_files(device.device_id, paths).await {
                            Ok(view) => emit(serde_json::json!({"event":"sendStarted","id":view.id,"to":device.name})),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "accept" | "reject" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let result = core.respond_to_request(id, cmd == "accept");
                        if let Err(err) = result {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "cancel" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if let Err(err) = core.cancel_transfer(id) {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "pause" | "resume" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let result = if cmd == "pause" {
                            core.pause_transfer(id)
                        } else {
                            core.resume_transfer(id)
                        };
                        if let Err(err) = result {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "retry" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        match core.retry_transfer(id).await {
                            Ok(view) => emit(serde_json::json!({"event":"retryStarted","id":view.id})),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "discard" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if let Err(err) = core.discard_partial(id).await {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "createInvite" => match core.create_pairing_invite().await {
                        Ok(invite) => emit(serde_json::json!({
                            "event": "pairingInvite",
                            "code": invite.code,
                            "uri": invite.uri,
                            "expiresAtUnixMs": invite.expires_at_unix_ms,
                        })),
                        Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                    },
                    "cancelInvite" => {
                        if let Err(err) = core.cancel_pairing_invite() {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "pair" => {
                        let device_id = command.get("deviceId").and_then(|v| v.as_str()).unwrap_or("");
                        let code = command.get("code").and_then(|v| v.as_str()).unwrap_or("");
                        match core.pair_with_device(device_id, code).await {
                            Ok(device) => emit(serde_json::json!({
                                "event": "paired",
                                "deviceId": device.device_id,
                                "name": device.name,
                            })),
                            Err(err) => {
                                let code = match &err {
                                    nerf_core::CoreError::Validation(_) => "validation",
                                    _ => "other",
                                };
                                emit(serde_json::json!({
                                    "event": "pairingFailed",
                                    "code": code,
                                    "message": err.to_string(),
                                }));
                            }
                        }
                    }
                    "removeTrusted" => {
                        let device_id = command.get("deviceId").and_then(|v| v.as_str()).unwrap_or("");
                        if let Err(err) = core.remove_trusted_device(device_id).await {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "createInternetInvite" => {
                        let paths: Vec<String> = command.get("paths")
                            .and_then(|v| v.as_array())
                            .map(|items| items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                            .unwrap_or_default();
                        match core.create_internet_invite(paths).await {
                            Ok(view) => emit(serde_json::json!({
                                "event": "internetInvite",
                                "invite": view,
                            })),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "createInternetResumeInvite" => {
                        let id = command.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        match core.create_internet_resume_invite(id).await {
                            Ok(view) => emit(serde_json::json!({
                                "event": "internetInvite",
                                "invite": view,
                            })),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "acceptInternetInvite" => {
                        let code = command.get("code").and_then(|v| v.as_str()).unwrap_or("");
                        match core.accept_internet_invite(code.to_string()).await {
                            Ok(view) => emit(serde_json::json!({
                                "event": "internetResponse",
                                "response": view,
                            })),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "completeInternetInvite" => {
                        let code = command.get("responseCode").and_then(|v| v.as_str()).unwrap_or("");
                        match core.complete_internet_invite(code.to_string()).await {
                            Ok(view) => emit(serde_json::json!({"event":"internetStarted","id":view.id})),
                            Err(err) => emit(serde_json::json!({"event":"error","message":err.to_string()})),
                        }
                    }
                    "cancelInternetInvite" => {
                        if let Err(err) = core.cancel_internet_invite() {
                            emit(serde_json::json!({"event":"error","message":err.to_string()}));
                        }
                    }
                    "snapshot" => {
                        let snapshot = core.engine_snapshot();
                        emit(serde_json::json!({"event":"snapshot","snapshot":snapshot}));
                    }
                    "quit" => break,
                    _ => emit(serde_json::json!({"event":"error","message":format!("unknown cmd: {cmd}")})),
                }
            }
        }
    }

    core.shutdown().await;
}
