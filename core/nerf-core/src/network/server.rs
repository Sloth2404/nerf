//! Incoming connection acceptance, pairing dispatch, approval, and the
//! resumable/pausable receiver side of a transfer.

use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, oneshot};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;

use super::progress::ProgressReporter;
use super::{
    NetworkShared, ReceiveSession, describe_wire_error, finish_transfer, insert_incoming,
    lock_state, mark_paused, mark_resumed, pairing, peer_is_trusted, publish_transfer,
    remove_history_record, remove_incoming, save_receive_sessions, upsert_transfer,
};
use crate::handshake::server_handshake;
use crate::models::{
    IncomingRequest, PauseOrigin, PeerRef, TransferDirection, TransferRoute, TransferStatus,
    TransferView,
};
use crate::protocol::{
    ACK_TIMEOUT_SECS, APPROVAL_TIMEOUT_SECS, CHUNK_HEADER_LEN, ControlMessage, FRAME_CHUNK,
    FRAME_CONTROL, HANDSHAKE_TIMEOUT_SECS, MAX_CHUNK_DATA, MAX_CONTROL_FRAME, MAX_REQUEST_FRAME,
    REQUEST_TIMEOUT_SECS, ResumeFileState, decode_chunk_payload,
};
use crate::storage::unix_time_ms;
use crate::sync::{CancelFlag, PauseFlag};
use crate::transfer::{ReceiveWorkspace, ValidatedManifest, validate_transfer_request};
use crate::wire::{self, Wire, WireError};

const CHECKPOINT_CHUNKS: u32 = 16;

pub(super) fn spawn_quic_accept(
    shared: Arc<NetworkShared>,
    permits: Arc<Semaphore>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let endpoint = shared.endpoint.clone();
        let cancel = shared.root_cancel.clone();
        loop {
            let incoming = tokio::select! {
                _ = cancel.cancelled() => break,
                incoming = endpoint.accept() => match incoming {
                    Some(incoming) => incoming,
                    None => break,
                },
            };
            let Ok(permit) = permits.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let shared = shared.clone();
            let remote = incoming.remote_address();
            tokio::spawn(async move {
                let _permit = permit;
                let Ok(connecting) = incoming.accept() else {
                    return;
                };
                let connection =
                    match timeout(Duration::from_secs(HANDSHAKE_TIMEOUT_SECS), connecting).await {
                        Ok(Ok(connection)) => connection,
                        _ => return,
                    };
                let Ok(Ok((send, recv))) = timeout(
                    Duration::from_secs(HANDSHAKE_TIMEOUT_SECS),
                    connection.accept_bi(),
                )
                .await
                else {
                    return;
                };
                let wire = Wire::from_quic(connection, send, recv);
                tracing::debug!(%remote, "Accepted QUIC LAN connection");
                handle_incoming(shared, wire, TransferRoute::Lan, None).await;
            });
        }
    })
}

pub(super) fn spawn_tcp_accept(
    shared: Arc<NetworkShared>,
    listener: TcpListener,
    acceptor: TlsAcceptor,
    permits: Arc<Semaphore>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let cancel = shared.root_cancel.clone();
        loop {
            let accepted = tokio::select! {
                _ = cancel.cancelled() => break,
                accepted = listener.accept() => accepted,
            };
            let (stream, remote) = match accepted {
                Ok(pair) => pair,
                Err(err) => {
                    tracing::debug!(error = %err, "TCP accept failed");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            let Ok(permit) = permits.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let shared = shared.clone();
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let tls = match timeout(
                    Duration::from_secs(HANDSHAKE_TIMEOUT_SECS),
                    acceptor.accept(stream),
                )
                .await
                {
                    Ok(Ok(stream)) => stream,
                    _ => return,
                };
                let wire = Wire::from_tcp(tls);
                tracing::debug!(%remote, "Accepted TCP fallback LAN connection");
                handle_incoming(shared, wire, TransferRoute::Lan, None).await;
            });
        }
    })
}

#[derive(Clone)]
struct SessionMeta {
    id: String,
    sender: PeerRef,
    manifest: ValidatedManifest,
    created_at_unix_ms: u64,
}

impl SessionMeta {
    fn session(&self, workspace: &ReceiveWorkspace, last_error: Option<String>) -> ReceiveSession {
        ReceiveSession {
            id: self.id.clone(),
            sender: self.sender.clone(),
            manifest: self.manifest.clone(),
            workspace: workspace.clone(),
            created_at_unix_ms: self.created_at_unix_ms,
            last_error,
        }
    }
}

async fn checkpoint_receive(
    shared: &Arc<NetworkShared>,
    meta: &SessionMeta,
    workspace: &ReceiveWorkspace,
    last_error: Option<String>,
) {
    {
        let mut state = lock_state(shared);
        state
            .receive_sessions
            .insert(meta.id.clone(), meta.session(workspace, last_error));
    }
    save_receive_sessions(shared).await;
}

fn drop_receive_session(shared: &NetworkShared, id: &str) {
    lock_state(shared).receive_sessions.remove(id);
}

enum ReceiveFailure {
    CanceledLocal,
    CanceledRemote,
    Network(String),
    Fatal(String),
}

impl ReceiveFailure {
    fn from_wire(context: &str, err: WireError) -> Self {
        let network = matches!(
            err,
            WireError::Closed | WireError::Timeout | WireError::Io(_)
        );
        let message = describe_wire_error(context, err);
        if network {
            Self::Network(message)
        } else {
            Self::Fatal(message)
        }
    }

    fn from_send(err: WireError) -> Self {
        let network = matches!(
            err,
            WireError::Closed | WireError::Timeout | WireError::Io(_)
        );
        let message = describe_wire_error("The connection was interrupted", err);
        if network {
            Self::Network(message)
        } else {
            Self::Fatal(message)
        }
    }
}

async fn drain_ack(wire: &mut Wire) {
    let _ = timeout(
        Duration::from_secs(ACK_TIMEOUT_SECS),
        wire::read_control(wire, MAX_CONTROL_FRAME),
    )
    .await;
    let _ = wire.finish().await;
}

async fn reject_request(wire: &mut Wire, reason: String) {
    let _ = wire::send_control(
        wire,
        &ControlMessage::RequestDecision {
            accepted: false,
            reason: Some(reason),
            resume: None,
        },
    )
    .await;
    drain_ack(wire).await;
}

enum ResumeLookup {
    Fresh,
    Resume(Box<ReceiveSession>),
    Conflict,
}

fn lookup_resume(
    shared: &NetworkShared,
    request_id: &str,
    client_device_id: &str,
    manifest: &ValidatedManifest,
) -> ResumeLookup {
    let mut state = lock_state(shared);
    let Some(existing) = state.receive_sessions.get(request_id) else {
        return ResumeLookup::Fresh;
    };
    if existing.sender.device_id != client_device_id
        || existing.manifest.entries != manifest.entries
        || existing.manifest.total_bytes != manifest.total_bytes
    {
        return ResumeLookup::Conflict;
    }
    match state.receive_sessions.remove(request_id) {
        Some(session) => ResumeLookup::Resume(Box::new(session)),
        None => ResumeLookup::Fresh,
    }
}

/// Handles one authenticated transfer connection. `expected_device_id` is set
/// for internet P2P listeners so the connection must come from the exact
/// device whose invitation was accepted.
pub(super) async fn handle_incoming(
    shared: Arc<NetworkShared>,
    wire: Wire,
    route: TransferRoute,
    expected_device_id: Option<String>,
) {
    handle_incoming_with(shared, wire, route, expected_device_id, None).await;
}

/// Variant used by the internet listener: `accepted` fires once the peer has
/// passed authentication and matches the expected device, so the listener can
/// distinguish a genuine host connection from a stray one.
pub(super) async fn handle_incoming_with(
    shared: Arc<NetworkShared>,
    mut wire: Wire,
    route: TransferRoute,
    expected_device_id: Option<String>,
    accepted: Option<oneshot::Sender<()>>,
) {
    let method = wire.method;
    let profile = shared.profile();

    let client_peer = match server_handshake(
        &mut wire,
        &shared.identity,
        &profile.name,
        &profile.platform,
    )
    .await
    {
        Ok(peer) => peer,
        Err(err) => {
            tracing::debug!(error = %err, "Incoming connection failed authentication");
            return;
        }
    };
    if let Some(expected) = expected_device_id.as_deref() {
        if client_peer.device_id != expected {
            tracing::warn!(
                peer = %client_peer.name,
                "Rejected internet connection from an unexpected device"
            );
            let _ = wire.finish().await;
            return;
        }
    }
    if let Some(accepted) = accepted {
        let _ = accepted.send(());
    }

    let first_message = match timeout(
        Duration::from_secs(REQUEST_TIMEOUT_SECS),
        wire::read_control(&mut wire, MAX_REQUEST_FRAME),
    )
    .await
    {
        Ok(Ok(message)) => message,
        Ok(Err(err)) => {
            tracing::debug!(error = %err, peer = %client_peer.name, "Incoming request could not be read");
            return;
        }
        Err(_) => return,
    };

    let (request_id, entries, total_bytes) = match first_message {
        ControlMessage::PairingRequest { code } => {
            let (accepted, reason) =
                pairing::handle_pairing_request(&shared, &client_peer, &code).await;
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::PairingResponse { accepted, reason },
            )
            .await;
            // Let the joiner read the response and close first; dropping the
            // QUIC connection immediately could discard the response frame.
            let _ = timeout(
                Duration::from_secs(2),
                wire::read_control(&mut wire, MAX_CONTROL_FRAME),
            )
            .await;
            let _ = wire.finish().await;
            return;
        }
        ControlMessage::TransferRequest {
            request_id,
            entries,
            total_bytes,
        } => (request_id, entries, total_bytes),
        _ => {
            let _ = wire.finish().await;
            return;
        }
    };

    let manifest = match validate_transfer_request(&request_id, &entries, total_bytes) {
        Ok(manifest) => manifest,
        Err(reason) => {
            reject_request(&mut wire, reason).await;
            return;
        }
    };

    let from = PeerRef {
        device_id: client_peer.device_id.clone(),
        name: client_peer.name.clone(),
        platform: client_peer.platform.clone(),
    };
    let trusted = peer_is_trusted(&shared, &client_peer);

    tracing::info!(
        peer = %client_peer.name,
        bytes = manifest.total_bytes,
        files = manifest.total_files,
        trusted,
        "Incoming transfer request"
    );

    let mut session: ReceiveSession;
    let resume_states: Option<Vec<ResumeFileState>>;
    let meta: SessionMeta;

    match lookup_resume(&shared, &request_id, &client_peer.device_id, &manifest) {
        ResumeLookup::Conflict => {
            reject_request(
                &mut wire,
                "That request ID conflicts with a different transfer. Start a new send.".into(),
            )
            .await;
            return;
        }
        ResumeLookup::Resume(existing) => {
            session = *existing;
            if let Err(reason) = session.workspace.create_directories().await {
                session.workspace.cleanup().await;
                save_receive_sessions(&shared).await;
                reject_request(&mut wire, reason).await;
                return;
            }
            resume_states = Some(session.workspace.resume_states());
            meta = SessionMeta {
                id: request_id.clone(),
                sender: from.clone(),
                manifest: manifest.clone(),
                created_at_unix_ms: session.created_at_unix_ms,
            };
            remove_history_record(&shared, &request_id).await;
            tracing::info!(peer = %client_peer.name, "Resuming accepted transfer from verified chunks");
        }
        ResumeLookup::Fresh => {
            let accepted = if trusted {
                true
            } else {
                let incoming = IncomingRequest {
                    id: request_id.clone(),
                    from: from.clone(),
                    items: manifest.top_level.clone(),
                    total_bytes: manifest.total_bytes,
                    total_files: manifest.total_files,
                    folder_count: manifest.folder_count,
                    created_at_unix_ms: unix_time_ms(),
                };
                let (decision_tx, decision_rx) = oneshot::channel();
                if !insert_incoming(&shared, incoming, decision_tx) {
                    reject_request(
                        &mut wire,
                        "A request with this ID is already pending.".into(),
                    )
                    .await;
                    return;
                }
                let accepted =
                    match timeout(Duration::from_secs(APPROVAL_TIMEOUT_SECS), decision_rx).await {
                        Ok(Ok(decision)) => decision,
                        _ => {
                            remove_incoming(&shared, &request_id);
                            reject_request(&mut wire, "The request expired.".into()).await;
                            return;
                        }
                    };
                if !accepted {
                    let _ = wire::send_control(
                        &mut wire,
                        &ControlMessage::RequestDecision {
                            accepted: false,
                            reason: None,
                            resume: None,
                        },
                    )
                    .await;
                    drain_ack(&mut wire).await;
                    return;
                }
                true
            };
            let _ = accepted;

            let download_dir = shared.settings.read().await.download_dir.clone();
            let manifest_for_plan = manifest.clone();
            let prepared = tokio::task::spawn_blocking(move || {
                ReceiveWorkspace::prepare(&download_dir, &manifest_for_plan)
            })
            .await;
            let mut workspace = match prepared {
                Ok(Ok(workspace)) => workspace,
                Ok(Err(reason)) => {
                    reject_request(&mut wire, reason).await;
                    return;
                }
                Err(err) => {
                    tracing::error!(error = %err, "Download preparation task failed");
                    reject_request(
                        &mut wire,
                        "Nerf couldn't prepare the download folder.".into(),
                    )
                    .await;
                    return;
                }
            };
            if let Err(reason) = workspace.create_directories().await {
                workspace.cleanup().await;
                reject_request(&mut wire, reason).await;
                return;
            }
            let now = unix_time_ms();
            meta = SessionMeta {
                id: request_id.clone(),
                sender: from.clone(),
                manifest: manifest.clone(),
                created_at_unix_ms: now,
            };
            session = ReceiveSession {
                id: request_id.clone(),
                sender: from.clone(),
                manifest: manifest.clone(),
                workspace,
                created_at_unix_ms: now,
                last_error: None,
            };
            resume_states = None;
        }
    }

    let cancel = CancelFlag::new();
    let pause = PauseFlag::new();
    let (initial_bytes, initial_files) = session.workspace.verified_totals();
    let view = TransferView {
        id: request_id.clone(),
        direction: TransferDirection::Receive,
        peer: from.clone(),
        status: TransferStatus::Transferring,
        message: None,
        connection_method: Some(method),
        items: manifest.top_level.clone(),
        total_bytes: manifest.total_bytes,
        transferred_bytes: initial_bytes,
        total_files: manifest.total_files,
        completed_files: initial_files,
        speed_bytes_per_sec: 0,
        created_at_unix_ms: unix_time_ms(),
        finished_at_unix_ms: None,
        save_dir: Some(session.workspace.save_dir.to_string_lossy().into_owned()),
        paused_by: None,
        can_resume: false,
        route,
    };

    checkpoint_receive(&shared, &meta, &session.workspace, None).await;
    upsert_transfer(&shared, view, cancel.clone(), pause.clone(), Vec::new());

    if let Err(err) = wire::send_control(
        &mut wire,
        &ControlMessage::RequestDecision {
            accepted: true,
            reason: None,
            resume: resume_states,
        },
    )
    .await
    {
        finish_transfer(
            &shared,
            &request_id,
            TransferStatus::Failed,
            Some(format!(
                "{} The sender can retry to resume this transfer.",
                describe_wire_error(
                    "The connection was interrupted before the transfer started",
                    err
                )
            )),
            true,
        )
        .await;
        return;
    }

    let mut workspace = session.workspace;
    let result = receive_files(
        &shared,
        &request_id,
        &mut wire,
        &mut workspace,
        &meta,
        &cancel,
        &pause,
    )
    .await;

    match result {
        Ok(()) => {
            drop_receive_session(&shared, &request_id);
            if let Err(reason) = workspace.finalize().await {
                workspace.cleanup().await;
                let _ = wire::send_control(
                    &mut wire,
                    &ControlMessage::TransferResult {
                        ok: false,
                        error: Some(reason.clone()),
                    },
                )
                .await;
                drain_ack(&mut wire).await;
                save_receive_sessions(&shared).await;
                finish_transfer(
                    &shared,
                    &request_id,
                    TransferStatus::Failed,
                    Some(reason),
                    false,
                )
                .await;
                return;
            }
            workspace.commit();
            save_receive_sessions(&shared).await;
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::TransferResult {
                    ok: true,
                    error: None,
                },
            )
            .await;
            drain_ack(&mut wire).await;
            tracing::info!(
                peer = %from.name,
                files = manifest.total_files,
                bytes = manifest.total_bytes,
                "Incoming transfer completed and verified"
            );
            finish_transfer(&shared, &request_id, TransferStatus::Completed, None, false).await;
        }
        Err(ReceiveFailure::CanceledLocal) => {
            drop_receive_session(&shared, &request_id);
            workspace.cleanup().await;
            save_receive_sessions(&shared).await;
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::Cancel {
                    reason: "The recipient canceled the transfer.".into(),
                },
            )
            .await;
            // Wait for the sender's Ack before closing so the cancel message
            // is not lost when the connection is torn down immediately.
            let _ = timeout(
                Duration::from_secs(1),
                wire::read_control(&mut wire, MAX_CONTROL_FRAME),
            )
            .await;
            let _ = wire.finish().await;
            finish_transfer(
                &shared,
                &request_id,
                TransferStatus::Canceled,
                Some("You canceled this transfer.".into()),
                false,
            )
            .await;
        }
        Err(ReceiveFailure::CanceledRemote) => {
            drop_receive_session(&shared, &request_id);
            workspace.cleanup().await;
            save_receive_sessions(&shared).await;
            finish_transfer(
                &shared,
                &request_id,
                TransferStatus::Canceled,
                Some("The sender canceled the transfer.".into()),
                false,
            )
            .await;
        }
        Err(ReceiveFailure::Network(reason)) => {
            // Keep the workspace and its verified offsets for a later retry.
            checkpoint_receive(&shared, &meta, &workspace, Some(reason.clone())).await;
            finish_transfer(
                &shared,
                &request_id,
                TransferStatus::Failed,
                Some(format!(
                    "{reason} The sender can retry to resume from the last verified chunk."
                )),
                true,
            )
            .await;
        }
        Err(ReceiveFailure::Fatal(reason)) => {
            drop_receive_session(&shared, &request_id);
            workspace.cleanup().await;
            save_receive_sessions(&shared).await;
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::TransferResult {
                    ok: false,
                    error: Some(reason.clone()),
                },
            )
            .await;
            drain_ack(&mut wire).await;
            tracing::warn!(peer = %from.name, error = %reason, "Incoming transfer failed");
            finish_transfer(
                &shared,
                &request_id,
                TransferStatus::Failed,
                Some(reason),
                false,
            )
            .await;
        }
    }
}

async fn local_pause_gate(
    wire: &mut Wire,
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
    pause: &PauseFlag,
    cancel: &CancelFlag,
) -> Result<(), ReceiveFailure> {
    if cancel.is_cancelled() {
        return Err(ReceiveFailure::CanceledLocal);
    }
    if !pause.is_paused() {
        return Ok(());
    }
    wire::send_control(wire, &ControlMessage::Paused)
        .await
        .map_err(ReceiveFailure::from_send)?;
    mark_paused(shared, transfer_id, PauseOrigin::Local);
    tokio::select! {
        _ = cancel.cancelled() => return Err(ReceiveFailure::CanceledLocal),
        _ = pause.wait_resumed() => {}
    }
    wire::send_control(wire, &ControlMessage::Resumed)
        .await
        .map_err(ReceiveFailure::from_send)?;
    mark_resumed(shared, transfer_id);
    Ok(())
}

fn apply_sender_control(
    message: ControlMessage,
    shared: &NetworkShared,
    transfer_id: &str,
) -> Result<(), ReceiveFailure> {
    match message {
        ControlMessage::Paused => {
            mark_paused(shared, transfer_id, PauseOrigin::Remote);
            Ok(())
        }
        ControlMessage::Resumed => {
            mark_resumed(shared, transfer_id);
            Ok(())
        }
        ControlMessage::Cancel { .. } => Err(ReceiveFailure::CanceledRemote),
        _ => Err(ReceiveFailure::Fatal(
            "The sender sent an unexpected control message during the transfer.".into(),
        )),
    }
}

async fn receive_files(
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
    wire: &mut Wire,
    workspace: &mut ReceiveWorkspace,
    meta: &SessionMeta,
    cancel: &CancelFlag,
    pause: &PauseFlag,
) -> Result<(), ReceiveFailure> {
    let manifest = &meta.manifest;
    let mut transferred = workspace.verified_totals().0;
    let mut completed_files = workspace.verified_totals().1;
    let mut reporter = ProgressReporter::new();
    let mut chunks_since_checkpoint = 0u32;
    let targets = workspace.files.clone();

    for target in &targets {
        let ordinal = target.ordinal;
        if workspace.progress[ordinal].verified {
            continue;
        }
        let mut opened = false;

        while workspace.progress[ordinal].verified_bytes < target.size {
            local_pause_gate(wire, shared, transfer_id, pause, cancel).await?;
            let frame = tokio::select! {
                _ = cancel.cancelled() => return Err(ReceiveFailure::CanceledLocal),
                frame = wire::read_frame(wire, CHUNK_HEADER_LEN + MAX_CHUNK_DATA) => {
                    frame.map_err(|err| ReceiveFailure::from_wire("The connection was interrupted", err))?
                }
            };
            match frame.kind {
                FRAME_CHUNK => {
                    let chunk = decode_chunk_payload(&frame.payload).ok_or_else(|| {
                        ReceiveFailure::Fatal("The sender sent an invalid chunk frame.".into())
                    })?;
                    if chunk.entry_index as usize != target.entry_index {
                        return Err(ReceiveFailure::Fatal(
                            "The sender sent data for a different file than expected.".into(),
                        ));
                    }
                    let expected_offset = workspace.progress[ordinal].verified_bytes;
                    if chunk.offset != expected_offset {
                        return Err(ReceiveFailure::Fatal(
                            "The sender sent a chunk at an unexpected file offset.".into(),
                        ));
                    }
                    let digest: [u8; 32] = Sha256::digest(chunk.data).into();
                    if digest != chunk.sha256 {
                        return Err(ReceiveFailure::Fatal(format!(
                            "A received chunk of \"{}\" failed its SHA-256 check.",
                            target.name
                        )));
                    }
                    if !opened {
                        workspace
                            .open_file(ordinal)
                            .await
                            .map_err(ReceiveFailure::Fatal)?;
                        opened = true;
                    }
                    let length = chunk.data.len() as u64;
                    workspace
                        .write_chunk(ordinal, expected_offset, chunk.data)
                        .await
                        .map_err(ReceiveFailure::Fatal)?;
                    transferred = transferred.saturating_add(length);
                    reporter.update(shared, transfer_id, transferred, completed_files, false);
                    chunks_since_checkpoint += 1;
                    if chunks_since_checkpoint >= CHECKPOINT_CHUNKS {
                        checkpoint_receive(shared, meta, workspace, None).await;
                        chunks_since_checkpoint = 0;
                    }
                }
                FRAME_CONTROL => {
                    let message: ControlMessage =
                        serde_json::from_slice(&frame.payload).map_err(|_| {
                            ReceiveFailure::Fatal(
                                "The sender sent an invalid control message.".into(),
                            )
                        })?;
                    apply_sender_control(message, shared, transfer_id)?;
                }
                _ => {
                    return Err(ReceiveFailure::Fatal(
                        "The sender sent an invalid frame.".into(),
                    ));
                }
            }
        }

        // All declared bytes are present; wait for FileEnd (or pause/cancel).
        loop {
            local_pause_gate(wire, shared, transfer_id, pause, cancel).await?;
            let frame = tokio::select! {
                _ = cancel.cancelled() => return Err(ReceiveFailure::CanceledLocal),
                frame = wire::read_frame(wire, MAX_CONTROL_FRAME) => {
                    frame.map_err(|err| ReceiveFailure::from_wire("The connection was interrupted", err))?
                }
            };
            if frame.kind != FRAME_CONTROL {
                return Err(ReceiveFailure::Fatal(
                    "The sender sent more file data than expected.".into(),
                ));
            }
            let message: ControlMessage = serde_json::from_slice(&frame.payload).map_err(|_| {
                ReceiveFailure::Fatal("The sender sent an invalid control message.".into())
            })?;
            match message {
                ControlMessage::FileEnd {
                    index,
                    sha256,
                    size,
                } => {
                    if index as usize != target.entry_index {
                        return Err(ReceiveFailure::Fatal(
                            "The sender finished a different file than expected.".into(),
                        ));
                    }
                    workspace
                        .verify_file_end(ordinal, &sha256, size)
                        .await
                        .map_err(ReceiveFailure::Fatal)?;
                    completed_files = completed_files.saturating_add(1);
                    reporter.update(shared, transfer_id, transferred, completed_files, false);
                    checkpoint_receive(shared, meta, workspace, None).await;
                    chunks_since_checkpoint = 0;
                    break;
                }
                ControlMessage::Paused => {
                    mark_paused(shared, transfer_id, PauseOrigin::Remote);
                }
                ControlMessage::Resumed => {
                    mark_resumed(shared, transfer_id);
                }
                ControlMessage::Cancel { .. } => return Err(ReceiveFailure::CanceledRemote),
                _ => {
                    return Err(ReceiveFailure::Fatal(
                        "The sender sent an unexpected message after a file.".into(),
                    ));
                }
            }
        }
    }

    // All files verified; wait for TransferComplete (or pause/cancel).
    loop {
        local_pause_gate(wire, shared, transfer_id, pause, cancel).await?;
        let frame = tokio::select! {
            _ = cancel.cancelled() => return Err(ReceiveFailure::CanceledLocal),
            frame = wire::read_frame(wire, MAX_CONTROL_FRAME) => {
                frame.map_err(|err| ReceiveFailure::from_wire("The connection was interrupted", err))?
            }
        };
        if frame.kind != FRAME_CONTROL {
            return Err(ReceiveFailure::Fatal(
                "The sender sent unexpected extra data.".into(),
            ));
        }
        let message: ControlMessage = serde_json::from_slice(&frame.payload).map_err(|_| {
            ReceiveFailure::Fatal("The sender sent an invalid control message.".into())
        })?;
        match message {
            ControlMessage::TransferComplete { files, total_bytes } => {
                if files != manifest.total_files || total_bytes != manifest.total_bytes {
                    return Err(ReceiveFailure::Fatal(
                        "The sender's completion summary didn't match the request.".into(),
                    ));
                }
                reporter.update(
                    shared,
                    transfer_id,
                    manifest.total_bytes,
                    manifest.total_files,
                    true,
                );
                publish_transfer(shared, transfer_id, |view| {
                    view.status = TransferStatus::Verifying;
                    view.paused_by = None;
                    view.speed_bytes_per_sec = 0;
                });
                return Ok(());
            }
            ControlMessage::Paused => {
                mark_paused(shared, transfer_id, PauseOrigin::Remote);
            }
            ControlMessage::Resumed => {
                mark_resumed(shared, transfer_id);
            }
            ControlMessage::Cancel { .. } => return Err(ReceiveFailure::CanceledRemote),
            _ => {
                return Err(ReceiveFailure::Fatal(
                    "The sender sent an unexpected completion message.".into(),
                ));
            }
        }
    }
}
