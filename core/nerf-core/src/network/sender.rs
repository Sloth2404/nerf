//! Sender side of a direct LAN transfer with pause and resume support.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWrite, SeekFrom};
use tokio::time::timeout;

use super::internet::{self, InternetDial};
use super::progress::ProgressReporter;
use super::transport;
use super::{
    NetworkShared, SenderResume, describe_wire_error, finish_transfer, lock_state, mark_paused,
    mark_resumed, publish_transfer, save_sender_resumes,
};
use crate::discovery::DiscoveredPeer;
use crate::handshake::client_handshake;
use crate::models::{PauseOrigin, PeerRef, TransferDirection, TransferRoute, TransferStatus};
use crate::protocol::{
    ACK_TIMEOUT_SECS, APPROVAL_TIMEOUT_SECS, CHUNK_SIZE, ControlMessage, HANDSHAKE_TIMEOUT_SECS,
    MAX_CONTROL_FRAME, ManifestKind, REQUEST_TIMEOUT_SECS, RESULT_TIMEOUT_SECS, ResumeFileState,
};
use crate::storage::unix_time_ms;
use crate::sync::{CancelFlag, PauseFlag};
use crate::transfer::{ManifestPlan, hex_lower};
use crate::wire::{self, Wire, WireError, WireReader};

struct SendEnd {
    status: TransferStatus,
    message: Option<String>,
    resumable: bool,
}

fn clean_remote_message(message: Option<String>, fallback: &str) -> String {
    let Some(raw) = message else {
        return fallback.to_string();
    };
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).take(300).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn canceled(message: impl Into<String>) -> SendEnd {
    SendEnd {
        status: TransferStatus::Canceled,
        message: Some(message.into()),
        resumable: false,
    }
}

fn failed(message: impl Into<String>, resumable: bool) -> SendEnd {
    SendEnd {
        status: TransferStatus::Failed,
        message: Some(message.into()),
        resumable,
    }
}

fn wire_is_network(err: &WireError) -> bool {
    matches!(
        err,
        WireError::Closed | WireError::Timeout | WireError::Io(_)
    )
}

/// How a sender reaches its peer. LAN uses the shared mDNS endpoint; internet
/// transfers use a dedicated UDP socket that was STUN-mapped and punched.
pub(super) enum SendDial {
    Lan {
        peer: Box<DiscoveredPeer>,
        allow_tcp_fallback: bool,
    },
    Internet(InternetDial),
}

impl SendDial {
    fn route(&self) -> TransferRoute {
        match self {
            Self::Lan { .. } => TransferRoute::Lan,
            Self::Internet(_) => TransferRoute::Internet,
        }
    }
}

pub(super) async fn run_send(
    shared: Arc<NetworkShared>,
    transfer_id: String,
    peer: PeerRef,
    plan: ManifestPlan,
    cancel: CancelFlag,
    pause: PauseFlag,
    dial: SendDial,
) {
    let route = dial.route();
    let end = run_send_inner(&shared, &transfer_id, &peer, &plan, &cancel, &pause, &dial).await;
    let resumable = end.status == TransferStatus::Failed && end.resumable;

    if resumable {
        {
            let mut state = lock_state(&shared);
            state.sender_resumes.insert(
                transfer_id.clone(),
                SenderResume {
                    id: transfer_id.clone(),
                    peer: peer.clone(),
                    plan: plan.clone(),
                    created_at_unix_ms: unix_time_ms(),
                    route,
                },
            );
        }
        save_sender_resumes(&shared).await;
    } else {
        let removed = {
            let mut state = lock_state(&shared);
            state.sender_resumes.remove(&transfer_id).is_some()
        };
        if removed {
            save_sender_resumes(&shared).await;
        }
    }

    finish_transfer(&shared, &transfer_id, end.status, end.message, resumable).await;
}

fn initial_resume_states(
    plan: &ManifestPlan,
    resume: Option<Vec<ResumeFileState>>,
) -> Result<Vec<ResumeFileState>, String> {
    let file_sizes: Vec<u64> = plan
        .entries
        .iter()
        .filter(|entry| entry.kind == ManifestKind::File)
        .map(|entry| entry.size)
        .collect();
    let Some(states) = resume else {
        return Ok(vec![ResumeFileState::default(); file_sizes.len()]);
    };
    if states.len() != file_sizes.len() {
        return Err("The receiver returned an invalid resume state.".into());
    }
    for (state, size) in states.iter().zip(file_sizes.iter()) {
        if state.verified_bytes > *size || (state.verified && state.verified_bytes != *size) {
            return Err("The receiver returned an invalid resume state.".into());
        }
    }
    Ok(states)
}

async fn run_send_inner(
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
    peer: &PeerRef,
    plan: &ManifestPlan,
    cancel: &CancelFlag,
    local_pause: &PauseFlag,
    dial: &SendDial,
) -> SendEnd {
    let peer_name = peer.name.clone();

    let connected = match dial {
        SendDial::Lan {
            peer: lan_peer,
            allow_tcp_fallback,
        } => {
            tokio::select! {
                _ = cancel.cancelled() => return canceled("You canceled this transfer."),
                result = transport::connect_peer(&shared.endpoint, lan_peer, *allow_tcp_fallback) => result,
            }
        }
        SendDial::Internet(internet) => {
            tokio::select! {
                _ = cancel.cancelled() => return canceled("You canceled this transfer."),
                result = internet::dial_internet(internet) => result,
            }
        }
    };
    let mut wire: Wire = match connected {
        Ok(wire) => wire,
        Err(err) => {
            if cancel.is_cancelled() {
                return canceled("You canceled this transfer.");
            }
            let resumable = wire_is_network(&err);
            return failed(describe_wire_error("Couldn't connect", err), resumable);
        }
    };
    if cancel.is_cancelled() {
        let _ = wire.finish().await;
        return canceled("You canceled this transfer.");
    }

    let method = wire.method;
    publish_transfer(shared, transfer_id, |view| {
        view.status = TransferStatus::Connecting;
        view.connection_method = Some(method);
        view.message = None;
        view.paused_by = None;
        view.can_resume = false;
    });

    let profile = shared.profile();
    let (target_id, target_key) = match dial {
        SendDial::Lan { peer: lan_peer, .. } => {
            (lan_peer.public.device_id.clone(), lan_peer.public_key)
        }
        SendDial::Internet(internet) => (internet.device_id.clone(), internet.server_key),
    };
    let handshake = timeout(
        Duration::from_secs(HANDSHAKE_TIMEOUT_SECS),
        client_handshake(
            &mut wire,
            &shared.identity,
            &profile.name,
            &profile.platform,
            &target_id,
            target_key,
        ),
    )
    .await;
    let _server_peer = match handshake {
        Ok(Ok(server_peer)) => server_peer,
        Ok(Err(err)) => {
            let _ = wire.finish().await;
            return failed(
                format!(
                    "Couldn't verify \"{peer_name}\" securely. {}",
                    describe_wire_error("The connection wasn't trusted", err)
                ),
                false,
            );
        }
        Err(_) => {
            let _ = wire.finish().await;
            return failed(
                format!("\"{peer_name}\" didn't finish the secure handshake in time."),
                false,
            );
        }
    };

    let request = ControlMessage::TransferRequest {
        request_id: transfer_id.to_string(),
        entries: plan.entries.clone(),
        total_bytes: plan.total_bytes,
    };
    match timeout(
        Duration::from_secs(REQUEST_TIMEOUT_SECS),
        wire::send_request(&mut wire, &request),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            let resumable = wire_is_network(&err);
            let _ = wire.finish().await;
            return failed(
                describe_wire_error("Couldn't send the transfer request", err),
                resumable,
            );
        }
        Err(_) => {
            let _ = wire.finish().await;
            return failed("Sending the transfer request timed out.", true);
        }
    }

    publish_transfer(shared, transfer_id, |view| {
        view.status = TransferStatus::WaitingForApproval;
        view.message = None;
    });

    let decision_timeout = Duration::from_secs(APPROVAL_TIMEOUT_SECS + 15);
    let decision = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = wire::send_control(&mut wire, &ControlMessage::Cancel {
                reason: "The sender canceled the request.".into(),
            }).await;
            let _ = wire.finish().await;
            return canceled("You canceled this transfer.");
        }
        result = timeout(decision_timeout, wire::read_control(&mut wire, MAX_CONTROL_FRAME)) => result,
    };

    let resume_states = match decision {
        Ok(Ok(ControlMessage::RequestDecision {
            accepted: true,
            resume,
            ..
        })) => resume,
        Ok(Ok(ControlMessage::RequestDecision {
            accepted: false,
            reason,
            ..
        })) => {
            let _ = wire::send_control(&mut wire, &ControlMessage::Ack).await;
            let _ = wire.finish().await;
            return SendEnd {
                status: TransferStatus::Rejected,
                message: Some(clean_remote_message(
                    reason,
                    "The recipient declined this request.",
                )),
                resumable: false,
            };
        }
        Ok(Ok(ControlMessage::Cancel { .. })) => {
            let _ = wire.finish().await;
            return canceled("The recipient canceled the transfer.");
        }
        Ok(Ok(_)) => {
            let _ = wire.finish().await;
            return failed(
                "The recipient sent an unexpected response to the request.",
                false,
            );
        }
        Ok(Err(err)) => {
            let resumable = wire_is_network(&err);
            return failed(
                describe_wire_error("The connection ended while waiting for approval", err),
                resumable,
            );
        }
        Err(_) => {
            let _ = wire.finish().await;
            return failed(
                format!(
                    "\"{peer_name}\" didn't respond to the request in time. Make sure they approve it on their device."
                ),
                true,
            );
        }
    };

    let states = match initial_resume_states(plan, resume_states) {
        Ok(states) => states,
        Err(reason) => {
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::Cancel {
                    reason: reason.clone(),
                },
            )
            .await;
            let _ = wire.finish().await;
            return failed(reason, false);
        }
    };
    let base_bytes: u64 = states.iter().map(|state| state.verified_bytes).sum();
    let base_files = states.iter().filter(|state| state.verified).count() as u32;
    publish_transfer(shared, transfer_id, move |view| {
        view.status = TransferStatus::Transferring;
        view.connection_method = Some(method);
        view.message = None;
        view.paused_by = None;
        view.can_resume = false;
        view.transferred_bytes = base_bytes;
        view.completed_files = base_files;
        view.speed_bytes_per_sec = 0;
    });

    enum SendDataOutcome {
        Done,
        LocalCanceled,
        RemoteCanceled,
        Failed { message: String, resumable: bool },
    }

    let remote_paused = PauseFlag::new();
    let outcome = {
        let (reader, writer) = wire.split();
        let send_future = send_plan_data(
            writer,
            shared,
            transfer_id,
            plan,
            &states,
            cancel,
            local_pause,
            &remote_paused,
        );
        tokio::pin!(send_future);

        loop {
            tokio::select! {
                result = &mut send_future => {
                    let outcome = match result {
                        Ok(()) => SendDataOutcome::Done,
                        Err(SendDataError::Canceled) => SendDataOutcome::LocalCanceled,
                        Err(SendDataError::Resumable(message)) => SendDataOutcome::Failed {
                            message,
                            resumable: true,
                        },
                        Err(SendDataError::Fatal(message)) => SendDataOutcome::Failed {
                            message,
                            resumable: false,
                        },
                    };
                    // A cancel or pause can be queued on the read side just
                    // before the peer closes the stream. Give those controls a
                    // brief chance to win over the write-side error.
                    if matches!(outcome, SendDataOutcome::Failed { .. }) {
                        let mut outcome = outcome;
                        let _ = tokio::time::timeout(Duration::from_millis(350), async {
                            loop {
                                match read_remote_control(reader).await {
                                    RemoteControl::Cancel => {
                                        outcome = SendDataOutcome::RemoteCanceled;
                                        break;
                                    }
                                    RemoteControl::Paused
                                    | RemoteControl::Resumed
                                    | RemoteControl::Ignored => continue,
                                    RemoteControl::Error { .. } => break,
                                }
                            }
                        })
                        .await;
                        break outcome;
                    }
                    break outcome;
                }
                remote = read_remote_control(reader) => {
                    match remote {
                        RemoteControl::Cancel => break SendDataOutcome::RemoteCanceled,
                        RemoteControl::Paused => {
                            remote_paused.pause();
                            mark_paused(shared, transfer_id, PauseOrigin::Remote);
                        }
                        RemoteControl::Resumed => {
                            remote_paused.resume();
                            if !local_pause.is_paused() {
                                mark_resumed(shared, transfer_id);
                            }
                        }
                        RemoteControl::Ignored => {}
                        RemoteControl::Error { message, resumable } => {
                            break SendDataOutcome::Failed { message, resumable };
                        }
                    }
                }
            }
        }
    };

    match outcome {
        SendDataOutcome::Done => {}
        SendDataOutcome::LocalCanceled => {
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::Cancel {
                    reason: "The sender canceled the transfer.".into(),
                },
            )
            .await;
            let _ = wire.finish().await;
            let _ = timeout(
                Duration::from_millis(800),
                wire::read_control(&mut wire, MAX_CONTROL_FRAME),
            )
            .await;
            return canceled("You canceled this transfer.");
        }
        SendDataOutcome::RemoteCanceled => {
            let _ = wire::send_control(&mut wire, &ControlMessage::Ack).await;
            let _ = wire.finish().await;
            return canceled("The recipient canceled the transfer.");
        }
        SendDataOutcome::Failed { message, resumable } => {
            if resumable {
                let _ = wire.finish().await;
                return failed(message, true);
            }
            let _ = wire::send_control(
                &mut wire,
                &ControlMessage::Cancel {
                    reason: "The sender couldn't continue the transfer.".into(),
                },
            )
            .await;
            let _ = wire.finish().await;
            return failed(message, false);
        }
    }

    publish_transfer(shared, transfer_id, |view| {
        view.status = TransferStatus::Verifying;
        view.speed_bytes_per_sec = 0;
        view.paused_by = None;
        view.message = None;
    });

    let result = timeout(
        Duration::from_secs(RESULT_TIMEOUT_SECS + 15),
        wire::read_control(&mut wire, MAX_CONTROL_FRAME),
    )
    .await;

    match result {
        Ok(Ok(ControlMessage::TransferResult { ok: true, .. })) => {
            let _ = timeout(
                Duration::from_secs(ACK_TIMEOUT_SECS),
                wire::send_control(&mut wire, &ControlMessage::Ack),
            )
            .await;
            let _ = wire.finish().await;
            SendEnd {
                status: TransferStatus::Completed,
                message: None,
                resumable: false,
            }
        }
        Ok(Ok(ControlMessage::TransferResult {
            ok: false, error, ..
        })) => {
            let _ = timeout(
                Duration::from_secs(ACK_TIMEOUT_SECS),
                wire::send_control(&mut wire, &ControlMessage::Ack),
            )
            .await;
            let _ = wire.finish().await;
            failed(
                clean_remote_message(error, "The recipient couldn't save the files."),
                false,
            )
        }
        Ok(Ok(ControlMessage::Cancel { .. })) => {
            let _ = wire.finish().await;
            canceled("The recipient canceled the transfer.")
        }
        Ok(Ok(_)) => {
            let _ = wire.finish().await;
            failed(
                "The recipient sent an unexpected completion message.",
                false,
            )
        }
        Ok(Err(err)) => {
            let resumable = wire_is_network(&err);
            failed(
                describe_wire_error(
                    "The connection ended before the recipient confirmed the transfer",
                    err,
                ),
                resumable,
            )
        }
        Err(_) => {
            let _ = wire.finish().await;
            failed(
                format!("\"{peer_name}\" didn't confirm the transfer in time."),
                true,
            )
        }
    }
}

enum RemoteControl {
    Cancel,
    Paused,
    Resumed,
    Ignored,
    Error { message: String, resumable: bool },
}

async fn read_remote_control(reader: &mut WireReader) -> RemoteControl {
    match wire::read_control_from(reader, MAX_CONTROL_FRAME).await {
        Ok(ControlMessage::Cancel { .. }) => RemoteControl::Cancel,
        Ok(ControlMessage::Paused) => RemoteControl::Paused,
        Ok(ControlMessage::Resumed) => RemoteControl::Resumed,
        Ok(_) => RemoteControl::Ignored,
        Err(err) => {
            let resumable = wire_is_network(&err);
            RemoteControl::Error {
                message: describe_wire_error("The connection was interrupted", err),
                resumable,
            }
        }
    }
}

enum SendDataError {
    Canceled,
    Resumable(String),
    Fatal(String),
}

impl SendDataError {
    fn from_wire(err: WireError) -> Self {
        let resumable = wire_is_network(&err);
        let message = describe_wire_error("The connection was interrupted", err);
        if resumable {
            Self::Resumable(message)
        } else {
            Self::Fatal(message)
        }
    }
}

async fn wait_while_paused<W: AsyncWrite + Unpin + ?Sized>(
    writer: &mut W,
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
    local_pause: &PauseFlag,
    remote_paused: &PauseFlag,
    cancel: &CancelFlag,
) -> Result<(), SendDataError> {
    loop {
        if cancel.is_cancelled() {
            return Err(SendDataError::Canceled);
        }
        if local_pause.is_paused() {
            wire::send_control_to(writer, &ControlMessage::Paused)
                .await
                .map_err(SendDataError::from_wire)?;
            mark_paused(shared, transfer_id, PauseOrigin::Local);
            tokio::select! {
                _ = cancel.cancelled() => return Err(SendDataError::Canceled),
                _ = local_pause.wait_resumed() => {}
            }
            wire::send_control_to(writer, &ControlMessage::Resumed)
                .await
                .map_err(SendDataError::from_wire)?;
            if !remote_paused.is_paused() {
                mark_resumed(shared, transfer_id);
            }
            continue;
        }
        if remote_paused.is_paused() {
            tokio::select! {
                _ = cancel.cancelled() => return Err(SendDataError::Canceled),
                _ = remote_paused.wait_resumed() => {}
            }
            continue;
        }
        return Ok(());
    }
}

async fn hash_file_whole(
    path: &std::path::Path,
    expected_size: u64,
) -> Result<String, SendDataError> {
    let mut file = tokio::fs::File::open(path).await.map_err(|err| {
        SendDataError::Fatal(format!(
            "Nerf couldn't open \"{}\" to verify what it is sending: {err}",
            path.display()
        ))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer).await.map_err(|err| {
            SendDataError::Fatal(format!(
                "Nerf couldn't read \"{}\" while sending it: {err}",
                path.display()
            ))
        })?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > expected_size {
            return Err(SendDataError::Fatal(format!(
                "\"{}\" grew while it was being sent. Try again.",
                path.display()
            )));
        }
        hasher.update(&buffer[..read]);
    }
    if total != expected_size {
        return Err(SendDataError::Fatal(format!(
            "\"{}\" changed while it was being sent. Try again.",
            path.display()
        )));
    }
    Ok(hex_lower(&hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
async fn send_plan_data<W: AsyncWrite + Unpin + ?Sized>(
    writer: &mut W,
    shared: &Arc<NetworkShared>,
    transfer_id: &str,
    plan: &ManifestPlan,
    states: &[ResumeFileState],
    cancel: &CancelFlag,
    local_pause: &PauseFlag,
    remote_paused: &PauseFlag,
) -> Result<(), SendDataError> {
    let mut source_roots: HashMap<String, PathBuf> = HashMap::new();
    let roots = plan
        .entries
        .iter()
        .filter(|entry| !entry.path.contains('/'));
    for (root, raw) in roots.zip(plan.source_paths.iter()) {
        source_roots.insert(root.path.to_lowercase(), PathBuf::from(raw));
    }

    let base_bytes: u64 = states.iter().map(|state| state.verified_bytes).sum();
    let mut transferred = base_bytes;
    let mut completed_files = states.iter().filter(|state| state.verified).count() as u32;
    let mut reporter = ProgressReporter::new();
    let mut buffer = vec![0u8; CHUNK_SIZE];
    let mut file_ordinal = 0usize;

    for (entry_index, entry) in plan.entries.iter().enumerate() {
        if entry.kind != ManifestKind::File {
            continue;
        }
        let state = states.get(file_ordinal).copied().unwrap_or_default();
        file_ordinal += 1;
        if state.verified {
            continue;
        }

        let (root, rest) = match entry.path.split_once('/') {
            Some((root, rest)) => (root, Some(rest)),
            None => (entry.path.as_str(), None),
        };
        let mut source = source_roots
            .get(&root.to_lowercase())
            .cloned()
            .ok_or_else(|| {
                SendDataError::Fatal("Nerf lost track of one of the selected files.".into())
            })?;
        if let Some(rest) = rest {
            for segment in rest.split('/') {
                source.push(segment);
            }
        }

        let start = state.verified_bytes;
        let digest = if start < entry.size {
            let mut file = tokio::fs::File::open(&source).await.map_err(|err| {
                SendDataError::Fatal(format!(
                    "Nerf couldn't open \"{}\" to send it: {err}",
                    entry.path
                ))
            })?;
            let is_file = file
                .metadata()
                .await
                .map(|meta| meta.is_file())
                .unwrap_or(false);
            if !is_file {
                return Err(SendDataError::Fatal(format!(
                    "\"{}\" changed while Nerf was preparing to send it.",
                    entry.path
                )));
            }
            file.seek(SeekFrom::Start(start)).await.map_err(|err| {
                SendDataError::Fatal(format!(
                    "Nerf couldn't seek in \"{}\" to resume sending: {err}",
                    entry.path
                ))
            })?;

            let mut whole_hasher = if start == 0 {
                Some(Sha256::new())
            } else {
                None
            };
            let mut sent_this_file = start;
            loop {
                wait_while_paused(
                    writer,
                    shared,
                    transfer_id,
                    local_pause,
                    remote_paused,
                    cancel,
                )
                .await?;
                if cancel.is_cancelled() {
                    return Err(SendDataError::Canceled);
                }
                let read = file.read(&mut buffer).await.map_err(|err| {
                    SendDataError::Fatal(format!(
                        "Nerf couldn't read \"{}\" to send it: {err}",
                        entry.path
                    ))
                })?;
                if read == 0 {
                    break;
                }
                if sent_this_file + read as u64 > entry.size {
                    return Err(SendDataError::Fatal(format!(
                        "\"{}\" changed while it was being sent. Try again.",
                        entry.path
                    )));
                }
                wire::send_verified_chunk(
                    writer,
                    entry_index as u32,
                    sent_this_file,
                    &buffer[..read],
                )
                .await
                .map_err(SendDataError::from_wire)?;
                if let Some(hasher) = whole_hasher.as_mut() {
                    hasher.update(&buffer[..read]);
                }
                sent_this_file += read as u64;
                transferred = transferred.saturating_add(read as u64);
                reporter.update(shared, transfer_id, transferred, completed_files, false);
            }
            if sent_this_file != entry.size {
                return Err(SendDataError::Fatal(format!(
                    "\"{}\" changed while it was being sent. Try again.",
                    entry.path
                )));
            }
            match whole_hasher {
                Some(hasher) => hex_lower(&hasher.finalize()),
                None => hash_file_whole(&source, entry.size).await?,
            }
        } else {
            // All bytes were already verified chunk-by-chunk before a
            // disconnect; only the whole-file FileEnd confirmation is missing.
            hash_file_whole(&source, entry.size).await?
        };

        wait_while_paused(
            writer,
            shared,
            transfer_id,
            local_pause,
            remote_paused,
            cancel,
        )
        .await?;
        if cancel.is_cancelled() {
            return Err(SendDataError::Canceled);
        }
        let file_end = ControlMessage::FileEnd {
            index: entry_index as u32,
            sha256: digest,
            size: entry.size,
        };
        wire::send_control_to(writer, &file_end)
            .await
            .map_err(SendDataError::from_wire)?;
        completed_files = completed_files.saturating_add(1);
        reporter.update(shared, transfer_id, transferred, completed_files, false);
    }

    wait_while_paused(
        writer,
        shared,
        transfer_id,
        local_pause,
        remote_paused,
        cancel,
    )
    .await?;
    if cancel.is_cancelled() {
        return Err(SendDataError::Canceled);
    }
    wire::send_control_to(
        writer,
        &ControlMessage::TransferComplete {
            files: plan.total_files,
            total_bytes: plan.total_bytes,
        },
    )
    .await
    .map_err(SendDataError::from_wire)?;
    reporter.update(
        shared,
        transfer_id,
        plan.total_bytes,
        plan.total_files,
        true,
    );
    Ok(())
}

#[allow(dead_code)]
fn _transfer_direction_in_scope(_: TransferDirection) {}
