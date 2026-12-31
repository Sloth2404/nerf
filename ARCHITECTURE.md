# Nerf Architecture — 1.0.0

This document describes the implemented architecture of Nerf **1.0.0**, the finished release for Windows and Android. It carries forward the Stage 6 architecture (signed Windows auto-updates and a native Android app with a Rust JNI bridge) on top of the Stage 4 protocol (unchanged, still v2), and adds the 1.0.0 finishing work: Devices / Internet / Pairing tabs and foreground-service keep-alive on Android, release signing, updated branding and icon, and the new release-candidate updater key. Earlier stage details remain valid unless explicitly superseded below. Historical records: [Stage 2](docs/stage-2-validation.md), [Stage 3](docs/stage-3-validation.md), [Stage 4](docs/stage-4-validation.md), [Stage 5](docs/stage-5-validation.md), [Stage 6 validation](docs/stage-6-validation.md); current: [1.0.0 release notes](docs/release-1.0.0.md), [update feed](docs/update-feed.md).

## 1. Principles

1. **Direct, private transport.** File bytes travel only over an authenticated, encrypted connection between the two devices. No cloud storage, uploads, TURN, or content relays.
2. **Truthful UI.** Every status, progress value, and button is driven by the Rust core. The frontend performs no networking.
3. **Fail closed.** Unreadable identity, unverifiable peer keys, malformed manifests, failed chunk hashes, and mismatched resume sessions stop the operation instead of silently falling back.
4. **Reusable core.** All protocol, security, resume, and pairing logic lives in `nerf-core` (no Tauri/Windows UI dependencies); DPAPI is behind `SecretStore` so Android/JNI can supply its own store.

## 2. System shape

```text
React + TypeScript (Tauri WebView2)                  <- presentation only
        │ typed invoke commands / snapshot events
Tauri 2 adapter (desktop/src-tauri)                   <- thin shell + native plugins
        │ NerfCore facade
nerf-core (Rust, Tokio)                               <- protocol, identity, trust, resume
  ├─ protocol.rs / wire.rs / transfer.rs
  ├─ network/ (engine, server, sender, pairing, trusted, progress, history)
  ├─ discovery.rs / transport.rs / tls.rs / handshake.rs
  └─ SecretStore (DPAPI on Windows; injectable for tests/Android)
        │ QUIC (quinn) + TLS 1.3, direct TCP/TLS fallback, mDNS
   Direct connection to the peer device
```

## 3. Rust core (`core/nerf-core`)

### 3.1 Module map

| Module | Responsibility |
| --- | --- |
| `engine.rs` | `NerfCore` facade: initialize, bootstrap, settings, send/respond/cancel/pause/resume/retry/discard, pairing/trust commands, snapshot subscription, shutdown. |
| `configuration.rs` | `AppSettings` schema 2 (device name, download folder, appearance, `NetworkSettings`); validated patches; atomic writes; corrupt-file backup. |
| `device_identity.rs` | Long-lived Ed25519 identity, device ID (first 128 bits of SHA-256 public key), fingerprint, signing, fail-closed loading. |
| `secure_store.rs` | `SecretStore` trait + Windows DPAPI current-user implementation. |
| `storage.rs` | Atomic writes (`temp + fsync + rename`), timestamps, history helpers. |
| `models.rs` | View models: `NearbyDevice.trusted`, `TransferView.pausedBy/canResume`, `HistoryRecord.canResume`, `TrustedDevice`, `PairingInviteView`, `EngineSnapshot.trustedDevices/pairingInvite`, `CoreCapabilities::stage_three()`. |
| `protocol.rs` | Protocol v2 constants (`ALPN nerf/2`, `nerf-auth-v2`), control messages (`Paused`, `Resumed`, `PairingRequest`, `PairingResponse`, `RequestDecision.resume`), chunk header encode/decode, pairing code generation/normalization. |
| `tls.rs` | Identity-derived Ed25519 X.509 certificate, pinned rustls verifier, QUIC (1 h idle timeout + 10 s keepalive) and TCP configs. |
| `handshake.rs` | Mutual nonce-signature authentication over TLS (`nerf-auth-v2`). |
| `wire.rs` | Length-prefixed framing, transport-neutral `Wire` with split reader/writer, `send_verified_chunk` (per-chunk SHA-256), frame size limits. |
| `discovery.rs` | mDNS advertise/browse, TXT validation, socket candidates; `trusted: false` default (snapshot derives trust from the trusted store). |
| `transfer.rs` | Manifest build/validate; resumable `ReceiveWorkspace`: unique naming, `.nerf-<uuid>.part` temp files, per-file `FileProgress { verified_bytes, verified }`, `open_file`/`write_chunk`/`verify_file_end`, all-files `finalize` + `commit`/`cleanup`, `restore_validate` for reloaded journals. |
| `network/mod.rs` | `NetworkShared`, state, snapshot publishing, persistence of history + `sender_resumes.json` + `receive_sessions.json` + `trusted_devices.json`, pause/resume/retry/discard API, pairing/trust commands. |
| `network/transport.rs` | Binds QUIC + TCP on one port (47474…+63); outbound QUIC then TCP fallback. |
| `network/server.rs` | Accept loops; handshake; first control is `PairingRequest` or `TransferRequest`; trusted auto-accept; resume lookup/auto-accept; approval; receive loop verifying every chunk; pause gates; checkpointing; finalize/commit; cancel/cleanup; failure classification (network → resumable, fatal → cleanup). |
| `network/sender.rs` | Connect, handshake, same-ID request; resume offsets from decision; pause gate between frames; per-chunk SHA-256; whole-file hash on resumed files; remote `Paused`/`Resumed`/`Cancel` handling; resumable failure classification; `SenderResume` persistence. |
| `network/pairing.rs` | Invite creation (code + QR URI), expiry/lockout checks, constant-time compare, incoming `PairingRequest` handling, outgoing `pair_with_device` over the authenticated channel. |
| `network/internet.rs` | Stage 4 internet P2P: RFC 5389 STUN client, signed `NERF4-INVITE-1` / `NERF4-RESPONSE-1` codec, dedicated UDP socket per invite/join, hole-punch probes, direct QUIC dial racing candidates, join listener with expected-device enforcement, expiry/cancel, resume-invite creation. |
| `network/trusted.rs` | Load/save `trusted_devices.json`, trust lookup by device ID + public key, `trusted_from_peer`. |
| `network/progress.rs` | ~10 Hz throttled progress with smoothed speed. |
| `network/history.rs` | Local `history.json` load/save, corrupt backup, cap 200. |
| `examples/lan_peer.rs` | Dev-only headless peer; supports pause/resume/retry/discard/pairing commands for multi-process and UI E2E tests. |
| `tests/lan_transfer.rs` | Real mDNS + real sockets integration test between two cores. |

### 3.2 Engine state and snapshot model

`NetworkShared` owns identity, settings, profile, paths (`history.json`, `trusted_devices.json`, `sender_resumes.json`, `receive_sessions.json` + save mutexes), a watch snapshot channel, the QUIC endpoint, listen port, and root cancel flag.

`NetworkState` holds discovery state, peers, incoming requests (with one-shot decisions), transfer slots (`view`, `cancel`, `pause`, `source_paths`), history, `sender_resumes`, `receive_sessions`, `trusted`, `pairing_invite`, plus `internet_host: Option<InternetHostPending>` and `internet_join: Option<InternetJoinPending>`. `NetworkShared` also carries the STUN server list (defaults, overridable with `NERF_STUN_SERVERS`).

Snapshots are immutable clones built under a brief state lock, then published with `watch.send_replace`. `EngineSnapshot` fields: `discoveryEnabled`, `listenPort`, `devices`, `incomingRequests`, `transfers`, `history`, `trustedDevices`, `pairingInvite`, and `internet: { outgoing, joining }` (pending internet invite/response views, filtered by expiry). `NearbyDevice.trusted` is derived in `build_snapshot` by matching device ID + public key against `trusted`. `TransferView` and `HistoryRecord` carry `route: lan | internet` (serde default `lan` for older history). `SenderResume` also stores its route.

`CoreCapabilities::stage_six()`: `nearbyDiscovery: true`, `lanTransfer: true`, `internetP2p: true`, `qrPairing: true`, `transferResume: true` (unchanged from Stage 4). App version `0.6.0`, stage 6 "Updates & Android".

### 3.3 Startup and shutdown

1. `NerfCore::initialize` loads config and identity (DPAPI), then `NetworkEngine::start(identity, settings, app_data_dir)`.
2. `NetworkEngine::start` loads `history.json`, `trusted_devices.json`, `sender_resumes.json`, and `receive_sessions.json` (each receive workspace is passed through `restore_validate`, which drops unverified tails/missing temp files and reconciles offsets), then binds QUIC + TCP and spawns accept loops.
3. Settings start mDNS discovery if enabled; discovery is restarted on interface changes in Stage 4.
4. `NerfCore::shutdown` cancels discovery, unregisters mDNS, aborts accept tasks, and settles.

## 4. Protocol v2

**Protocol version 2 is not wire-compatible with Stage 2.** ALPN `nerf/2`; auth context `nerf-auth-v2`; mDNS TXT advertises `v=2`.

### 4.1 Discovery

Same mDNS service (`_nerf._udp.local.`) and TXT shape as Stage 2 with `v=2`. TXT: `id`, `pk` (base64 Ed25519), `name`, `os`, `m=quic[,tcp]`, `tcp=<port>`. Addresses stay in the core. Discovery is a locator, not trust: TLS pinning + mutual handshake still run on every connection.

### 4.2 Framing and chunk verification

Frames: `[kind: u8][length: u32 BE][payload]`. `kind=1` control JSON; `kind=2` chunk. Limits: control 64 KiB (handshake 16 KiB), request 4 MiB, chunk payload 1 MiB + 48-byte header. The receiver checks the limit before allocating.

Chunk payload (protocol v2):
`[entry_index u32 BE][offset u64 BE][data_len u32 BE][sha256 32 bytes][data]`.
Every chunk is verified against its embedded SHA-256 before it is written. `entry_index` and `offset` must match the manifest entry and the next expected offset; otherwise the transfer fails as non-resumable and partial data is cleaned up.

`ControlMessage` variants: `clientHello`, `serverHello`, `clientAuth`, `serverAuth`, `transferRequest`, `requestDecision { accepted, reason?, resume? }`, `fileEnd`, `transferComplete`, `transferResult`, `ack`, `cancel`, `paused`, `resumed`, `pairingRequest`, `pairingResponse`.

### 4.3 TLS and authentication

Unchanged from Stage 2 except protocol identifiers: pinned Ed25519 certificate, TLS 1.3 (ring), mutual nonce signature transcript `nerf-auth-v2|role|2|clientId|serverId|nonceC_b64|nonceS_b64`. Handshake timeout 8 s; 32 concurrent incoming handshakes; QUIC keep-alive 10 s and idle timeout 1 h so paused transfers can hold the connection open.

### 4.4 Connection flow

1. Client connects (QUIC preferred, TCP fallback if enabled and advertised) and both sides complete TLS + mutual handshake.
2. Client's first control is either `PairingRequest { code }` or `TransferRequest { requestId, entries, totalBytes }`.
3. `PairingRequest`: server validates the active invite (expiry, attempts, constant-time code compare), trusts the authenticated client on success, sends `PairingResponse { accepted, reason? }`, waits briefly for the joiner to close, then closes. The joiner trusts the server only after an accepted response pinned to the server's key. Invite is single-use.
4. `TransferRequest`: server validates manifest, computes `trusted = peer_is_trusted(device_id, public_key)`.
   - **Resume lookup first:** if `receive_sessions` has this `requestId` but sender device ID or manifest differs → reject. If it matches → remove session, ensure directories exist, auto-accept with `resume = Some(workspace.resume_states())`; no prompt, history row removed.
   - Otherwise, if trusted → auto-accept with `resume = None`.
   - Otherwise → insert `IncomingRequest` and wait up to 180 s for local approval; rejection sends `RequestDecision { accepted:false }` and waits for Ack.
5. On acceptance the receiver creates/loads its `ReceiveWorkspace`, upserts the receive `TransferView`, persists a checkpoint, and sends `RequestDecision { accepted:true, resume }`. The sender validates resume states (length, bounds) and starts at each file's verified offset; base bytes/files are reflected in progress.

### 4.5 Data phase, verification, finalize

- Sender iterates manifest entries. For each file it opens/seeks to the resume offset and sends 1 MiB verified chunks, pausing in the gate before each chunk (never mid-frame). It computes the whole-file SHA-256 while streaming when starting at offset 0; for resumed files it re-reads the source once at the end to compute the whole-file hash (`hash_file_whole`). It then sends `FileEnd { index, sha256, size }`. Files already marked verified by the receiver are skipped.
- Receiver, for each unverified file: pauses at the gate, reads frames, handles `Paused`/`Resumed`/`Cancel` controls, verifies `entry_index`, expected offset, and chunk SHA-256, opens the temp file at the verified offset (truncating unverified tails), writes the chunk. Every 16 chunks it checkpoints the workspace to `receive_sessions.json`. After all declared bytes, it waits for `FileEnd` (handling controls), re-hashes the full temp file after `sync_all`, compares size + SHA-256, marks the file verified, and checkpoints.
- After all files, sender sends `TransferComplete { files, totalBytes }`; receiver validates totals, marks `Verifying`; on `Ok` it calls `finalize()` (rename **all** verified temp files to final paths; fails without overwriting if a destination appeared) then `commit()` (cleanup becomes a no-op), removes the receive session, sends `TransferResult { ok:true }`, and waits for the sender's `Ack` before closing.
- The sender then records `Completed`. Any failure after files were renamed but before commit triggers `cleanup()`, which removes only tracked finalized files, temp files, and created empty directories.

### 4.6 Pause and resume controls

- `PauseFlag` is a watch-backed flag on each transfer slot; `CancelFlag` is sticky.
- **Sender pause:** in `wait_while_paused` before each chunk/`FileEnd`/`TransferComplete`, the sender sends `Paused`, marks its view `Paused/Local`, waits for resume or cancel, sends `Resumed`, and only resumes when both local and remote pause flags are clear.
- **Receiver pause:** at the top of each chunk wait and each control wait, the receiver sends `Paused` before blocking on its pause flag, marks its view `Paused/Local`, then on resume sends `Resumed`.
- A remote `Paused` sets `Paused/Remote` on the peer; remote `Resumed` clears it unless locally paused. `resume_transfer` is rejected with a clear message when `paused_by == Remote`.
- Pause takes effect between complete frames, so frame parsing is never interleaved with a paused state. Cancel during pause is handled by the same select/waits and cleans up.

### 4.7 Interruption, checkpoints, and retry

- **Sender failure classification:** network-class wire errors (`Closed`, `Timeout`, `Io`) during connect/handshake/request/decision/data/result mark the transfer `Failed` with `can_resume: true`, save a `SenderResume { id, peer, plan, createdAt }` in `sender_resumes.json`, and finish. Non-network/protocol errors and local hash mismatches are non-resumable and remove any saved resume row. Before declaring a failure after a write error, the sender briefly drains the read side for a queued `Cancel` so receiver cancellation wins the race over connection teardown.
- **Receiver classification:** network errors checkpoint the current workspace + `last_error` into `receive_sessions.json` and mark `Failed` with `can_resume: true`; temp files and created directories are kept. Fatal errors (bad chunk hash/offset/order, invalid frame, finalize/hash failure) clean up and remove the session. Local/remote cancel cleans up and removes the session.
- **Retry:** `retry_transfer(id)` requires a `SenderResume` row and a current `Failed + can_resume` transfer row (or a restored row after restart), finds the peer in discovery, replaces the transfer row with a fresh `Connecting` view under the **same ID**, removes the old failed history record, and spawns `run_send` with the same `ManifestPlan`. The receiver's resume lookup auto-accepts and returns offsets; if the receiver no longer has the session (e.g., discarded), it falls back to normal approval with `resume: None`, which restarts from zero. On success the sender removes its `SenderResume` row; on failure the row stays up to date.
- **Discard:** `discard_partial(id)` removes the receive session, runs `workspace.cleanup()`, clears `can_resume` on the transfer row and history record, and persists both receive sessions and history.
- **Both-app restart:** sender and receiver load resume state at startup. `restore_validate` ensures paths are inside the save dir, temp names match `.nerf-*.part`, and the temp file contains at least the journaled bytes (truncating any extra unverified tail).

### 4.8 Pairing and trusted devices

- **Code:** 8 characters from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (40 bits) via `OsRng`; displayed as `XXXX-XXXX`; input normalization strips spaces/hyphens and uppercases.
- **Invite:** `create_invite` stores code + `expires_at = now + 5 min` + `attempts = 0` in `pairing_invite` and publishes a snapshot. URI: `nerf://pair?v=2&id=<deviceId>&pk=<base64url public key>&code=<code>&host=<first local IPv4>&port=<listenPort>`. The Windows UI renders the URI as an SVG QR locally.
- **Verification:** `handle_pairing_request` runs on the authenticated peer: no invite → reject; expired → clear invite + reject; wrong code → increment attempts, clear after 5, reject with message; correct → clear invite (single use), derive `TrustedDevice` from the authenticated handshake identity, upsert, save `trusted_devices.json`. Codes are compared in constant time over equal-length normalized strings.
- **Trust store:** `trusted_devices.json` holds `{ deviceId, name, platform, publicKey, trustedAtUnixMs }`. `upsert_trusted` replaces by device ID. Trust lookup requires both device ID and public key match. Corrupt store is backed up and treated as empty.
- **Pairing UI flow:** the joiner selects a nearby device and enters the code; `pair_with_device` connects, handshakes, sends `PairingRequest`, and on `PairingResponse { accepted:true }` stores the server peer (pinned key verified during TLS/handshake). Rejections and timeouts surface as validation errors.
- **Removal:** `remove_trusted_device` drops the entry and saves; subsequent transfers from that device require approval.

### 4.9 Concurrency

Each accepted connection and each send runs in its own Tokio task. The core permits 32 concurrent incoming handshakes and independent transfer slots. Each incoming request has its own decision channel; pause/cancel flags and resume sessions are per transfer ID. The suite runs three concurrent transfers with mixed approve/decline decisions.

### 4.10 Direct internet P2P (Stage 4)

**Signalling is manual and metadata-only.** There is no signalling server. Two signed text codes are exchanged out-of-band:

- Format: `NERF4-INVITE-1.<base64url(payload JSON)>.<base64url(Ed25519 signature)>` and `NERF4-RESPONSE-1.…`.
- Payload: `{ v: 1, kind: invite|response, inviteId, deviceId, name, platform, publicKey, candidates[], issuedAtUnixMs, expiresAtUnixMs }`. Validation enforces version, kind, signature over `nerf-internet-v1|invite|response|<payload_b64>`, `deviceId == first-128-bits(sha256(publicKey))`, bounds on ID/name/platform/code length, 1–8 IPv4 candidates with non-zero ports, and expiry within 10 minutes. Whitespace is ignored when pasting.
- Host flow: `create_internet_invite(paths)` builds the same `ManifestPlan` as a LAN send, binds a dedicated UDP socket on an ephemeral port, gathers candidates (STUN reflexive first, then local IPv4 addresses for that port), stores an `InternetHostPending` (plan, transfer ID, socket, invite ID, expiry), and returns the invitation view. `complete_internet_invite(response_code)` verifies the response matches the active invite ID and (for resume invites) the expected receiver device, consumes the invitation, builds a client-only Quinn endpoint on that same socket, inserts/upserts a `TransferView { route: internet }`, and spawns the normal sender with `SendDial::Internet`.
- Joiner flow: `accept_internet_invite(invitation_code)` verifies the invite (rejects self), binds its own UDP socket, gathers its candidates, returns the signed response code, and starts a join task: a Quinn server endpoint on the socket, a puncher sending probes to the inviter's candidates, and an accept loop. For each incoming connection the task spawns `handle_incoming_with(..., expected_device_id, accepted_tx)`. Handshake failures or connections from any other device are ignored without ending the wait; once the expected host authenticates (`accepted_tx` fires), the listener waits for that transfer attempt to finish and then retires (closing the endpoint and clearing `internet.joining`). Cancelling or expiry aborts the task; accept windows are 10 minutes.
- Punching and dialing: `spawn_puncher` sends a 14-byte probe every 120 ms to every candidate until cancelled or connected. `dial_internet` starts a puncher on the dedicated socket and races QUIC connections (`connect_with` with the response's pinned server key, 4 s connect / 4 s stream timeout each) to all candidates via a `JoinSet`; the first established `Wire` wins, remaining attempts are aborted. Overall dial timeout is 12 s. Every failure is mapped to a network-class `WireError::Io`, so the transfer is recorded as failed/resumable with a clear "Couldn't establish a direct internet connection… Nerf doesn't relay through a server" message.
- After the direct QUIC stream is established, the identical protocol v2 handshake, `TransferRequest`, approval/trusted auto-accept, chunk verification, pause/resume, resume-state, finalize/commit and history paths run; only the transport socket differs. The joiner's receiver row and history records get `route: internet`.
- **Network change / interruption recovery:** a failed internet send saves a `SenderResume { route: internet }`. `create_internet_resume_invite(transfer_id)` loads that plan and creates a fresh invite/response exchange for the same request ID; `complete_internet_invite` reuses the transfer ID and manifest, so the receiver's existing `receive_sessions` entry auto-accepts with resume offsets and only missing chunks are sent. If the receiver no longer has the session, it falls back to normal approval from zero. No automatic reconnection or relay fallback exists.
- **STUN client:** RFC 5389 Binding Request (type `0x0001`, 12-byte random transaction ID, magic cookie `0x2112A442`) over the same UDP socket before it is handed to Quinn. Responses are validated for transaction ID, success type and attributes; `XOR-MAPPED-ADDRESS` (`0x0020`) is preferred, `MAPPED-ADDRESS` (`0x0001`) is a fallback. Per-server timeout is 1.1 s; failures are non-fatal (local candidates still work, UI notes that no public address was found).

## 5. Tauri adapter and frontend

### 5.1 Commands and events

Stage 2 commands remain, with these changes/additions:

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `cancel_transfer` | `transferId` | — | Now also allowed while `Paused`. |
| `pause_transfer` | `transferId` | — | Sets local pause flag and immediately publishes `Paused/Local`. |
| `resume_transfer` | `transferId` | — | Only for locally paused transfers; remote pauses return a validation error. |
| `retry_transfer` | `transferId` | `TransferView` | Starts a resumed send with the same request ID. |
| `discard_partial` | `transferId` | — | Removes partial receive files and clears `canResume`. |
| `create_pairing_invite` | — | `PairingInviteView` | Code, `nerf://pair` URI, expiry timestamp. |
| `cancel_pairing_invite` | — | — | Clears the active invite. |
| `pair_with_device` | `deviceId`, `code` | `TrustedDevice` | Joins a device showing a code. |
| `remove_trusted_device` | `deviceId` | — | Removes trust; manual approval resumes. |
| `create_internet_invite` | `paths` | `InternetInviteView` | Stages files, gathers STUN/local candidates, returns signed invitation code. |
| `create_internet_resume_invite` | `transferId` | `InternetInviteView` | Fresh invitation for a failed internet send (same request ID/manifest). |
| `accept_internet_invite` | `code` | `InternetInviteView` | Joiner validates invite, starts punching listener, returns response code. |
| `complete_internet_invite` | `responseCode` | `TransferView` | Host validates response, consumes invite, starts direct P2P send. |
| `cancel_internet_invite` | — | — | Cancels a pending invite or join wait. |

Events: `nerf:settings-changed`, `nerf:engine-changed` (full snapshot including trusted devices and pairing invite). IPC errors `{ code, message }`.

### 5.2 Frontend

- `hooks/useApp.tsx` exposes bootstrap, settings, engine, and all commands; no networking logic. Invite creation updates `engine.pairingInvite` optimistically from the command result while snapshots keep it in sync.
- **Transfers:** Pause/Resume/Cancel while active/paused; Retry transfer for failed resumable sends; Discard partial files for failed resumable receives; pause copy distinguishes local vs remote pause; remote-paused transfers hide Resume.
- **History:** Resume transfer for failed sends and Discard partial files for failed receives in addition to Send again / Open folder.
- **Home / Send:** `TrustedBadge` next to paired devices; Send toast explains that trusted devices start without a prompt.
- **Receive:** copy explains that paired devices auto-save while unknown senders always require approval.
- **Settings:** new **Pairing** group (create code, QR SVG rendered locally with `uqr`, countdown, copy, cancel, join form with nearby PC select and code input, inline error), and **Trusted devices** group (list with platform, paired time, Remove). About/footer and title-bar stage pill read the real app version/stage from the core.
- **Internet (Stage 4):** new sidebar page with two side-by-side cards. **Send across the internet** stages files/folders (native picker or drag-drop), creates an invitation, shows the signed code with copy/countdown/STUN address note, and accepts the pasted response to connect. **Receive an invitation** accepts a pasted invitation, shows the response code with copy/countdown and a waiting state, and explains that approval happens on Receive unless trusted. A resume section lists failed resumable internet sends (from live transfers or history) with **Create resume invitation**. Transfers/History add an **Internet** route badge; failed internet sends show **Resume via invitation** (navigates to Internet with the transfer intent) instead of LAN Retry.
- `services/backend.ts` and `hooks/useApp.tsx` expose the five internet commands; `useApp` optimistically tracks `engine.internet.outgoing/joining` from command results while snapshots stay authoritative.

## 6. Security model (Stage 4)

- **Identity at rest:** Ed25519 private key only in memory + DPAPI blob; TLS material derived in memory.
- **Channel:** TLS 1.3 with pinned device key, mutual signatures bound to protocol v2 and both nonces. Every request, pairing attempt, and resume is inside this channel.
- **Approval:** unknown senders still require explicit Accept; requests expire at 180 s. Auto-accept happens only for devices whose device ID **and** public key are in the local trusted store, or for a resume session whose request ID, sender device ID, and manifest all match.
- **Pairing:** 40-bit one-time code, 5-minute expiry, 5-attempt lockout, single-use invite, constant-time comparison, invite cleared on success/expiry/lockout. The joiner trusts the host only after a pinned-key handshake and an accepted response.
- **Resume integrity:** each chunk independently SHA-256-checked against a sender-supplied hash embedded in the frame, in order at exact offsets; whole-file hash + size rechecked before `verified`; all files must verify before any rename. Resume offsets are bounded by declared file sizes on the sender. Temp paths in restored sessions are validated to stay inside the save dir with `.nerf-*.part` names. A different sender device or manifest cannot reuse a request ID.
- **Filesystem:** no overwrite of pre-existing files; finalize re-checks each destination and fails if a name appeared mid-transfer; cleanup only removes tracked paths; created directories removed only if empty.
- **Resource limits:** bounded control/chunk/manifest frames; manifest caps; 1 MiB chunk buffers; 32 concurrent incoming handshakes; 64 TCP/QUIC port attempts.
- **Privacy:** discovery advertises no file names/sizes; pairing codes never leave the two devices; history/trust/resume state stay local; no telemetry.
- **Internet signalling:** connection codes carry only identity, candidate addresses, and timestamps; no file names, sizes, or contents. Codes are signed, expire after 10 minutes, and are never persisted or sent to a Nerf server. STUN reveals the user's public address only to the configured STUN server and the peer. Internet joins bind an ephemeral UDP socket only while waiting, enforce the expected host device ID after authentication, and retire after that host's transfer attempt.
- **Desktop hardening:** unchanged from Stage 2 (CSP, capability-scoped window, no remote content, path inputs treated as untrusted metadata).

### Residual risks and limitations

- A LAN attacker who can spoof mDNS and convince a user to pair with an attacker's device would become trusted; the 8-character code is verified only against the device that shows it, so users should exchange the code out-of-band (read it from the other PC's screen). A numeric SAS comparison in both UIs is not implemented.
- No per-device rate limiting beyond pairing lockout and handshake concurrency caps.
- Pending request cards can remain until the 180 s timeout if the sender process is killed mid-wait.
- A sender killed abruptly mid-transfer may not have written `sender_resumes.json`; after relaunch a new send is required (receiver partial data can be discarded). Graceful interruption + restart is tested.
- ring provider deprecation, IPv4-only advertisement, and lack of live interface-change refresh remain as in Stage 2.
- Startup cleanup of orphaned `.nerf-*.part` files from an OS crash is not implemented; sessions that fail `restore_validate` are dropped from the journal but unrelated temp files are left untouched.
- **Internet P2P limits:** signalling is manual copy/paste (no rendezvous server); IPv4 UDP candidates only; no ICE/TURN, no port prediction, no automatic reconnect after a network change (use a resume invitation). If direct UDP is blocked on either network the transfer fails with a clear message. A code pasted through a compromised channel could be replaced by an attacker controlling that channel; there is no out-of-band SAS comparison.
- **Internet test coverage:** automated tests use a mock STUN responder on loopback; public STUN, NAT traversal across two real networks, and internet interruption/resume still require physical validation (see [Stage 4 validation](docs/stage-4-validation.md)).

## 6.1 Stage 5 packaging, accessibility, and readiness

- **Installer:** `npx tauri build` (Tauri 2 stable) produces the optimized `nerf-desktop.exe` plus Windows installers under `target/release/bundle/` using the existing `tauri.conf.json` bundle configuration: NSIS (per-user `currentUser` install mode, WebView2 bootstrapper embedded) and MSI (WiX). No protocol code changes. No code-signing certificate is configured; installers are unsigned and the build does not claim otherwise.
- **Accessibility:** theme tokens were adjusted for WCAG 2.1 AA text contrast in both themes (secondary/tertiary text, and a dedicated `--accent-solid` filled-control token so white button text meets 4.5:1 for every accent). An unlayered `button { color: inherit }` base rule that overrode Tailwind color utilities (including `text-white` on primary buttons) was removed; color inheritance is left to Tailwind's base preflight. Focus-visible rings remain on interactive controls; reduced motion continues through `MotionConfig` and the Settings toggle. The audit uses axe-core injected through the CDP runtime (the production CSP blocks inline script injection).
- **Performance:** measured on the release build; see [docs/stage-5-validation.md](docs/stage-5-validation.md) for idle CPU/memory and loopback transfer readings.
- **Android/JNI readiness:** documented in [docs/android-jni-readiness.md](docs/android-jni-readiness.md). Core networking/protocol/identity logic is platform-neutral and `SecretStore` is injectable; DPAPI, Tauri commands, path-based save flow, and mDNS multicast locks are the shell-specific gaps. No Android code exists.
- **Still pending owner inputs:** code-signing certificate/credentials, physical two-PC LAN and cross-network internet validation, auto-update feed.

## 6.2 Stage 6: auto-updates and Android/JNI

- **Settings schema 3:** `AppSettings.updates.feedUrl: Option<String>` (default empty). `normalize_update_feed_url` requires HTTPS except loopback HTTP (`127.0.0.1`, `localhost`, `[::1]`) for local test feeds. The URL is local config; no default feed is baked in.
- **Updater (Windows):** `tauri-plugin-updater` is initialized in `desktop/src-tauri/src/lib.rs`. Our commands `check_for_update` and `install_update` read the feed URL from core settings, build an updater with `updater_builder().endpoints(vec![feedUrl])`, and use the plugin to fetch `latest.json`, compare versions, download, verify the minisign signature against `plugins.updater.pubkey`, and run the NSIS installer (`installMode: passive`). `install_update` emits `nerf:update-progress` `{downloaded,total}` (throttled ~120 ms). On Windows the plugin launches the installer (`/UPDATER`) and exits; the installer restarts Nerf. `createUpdaterArtifacts: true` makes `tauri build --bundles nsis` emit `Nerf_<ver>_x64-setup.exe.sig`. Signing uses `TAURI_SIGNING_PRIVATE_KEY`/`_PASSWORD`; the current public key belongs to a **development** key under `artifacts/updater/` and must be rotated for production. `dangerousInsecureTransportProtocol` is enabled in the plugin config solely because core validation already limits HTTP to loopback; remote feeds must be HTTPS. See [docs/update-feed.md](docs/update-feed.md).
- **Android/JNI crate (`android/nerf-android`):** `cdylib` exporting `Java_com_nerf_transfer_NativeCore_bootstrap` and `..._invoke`. A process-wide `AndroidApp { tokio::runtime::Runtime, Arc<NerfCore> }` lives behind a mutex. `bootstrap(appDataDir, downloadDir, deviceName, store)` initializes `NerfCore::initialize_with_store` with `AndroidSecretStore`, which implements `nerf_core::SecretStore` by attaching to the JVM and calling the Kotlin `KeystoreSecretStore.store/load/delete(label, bytes)` methods via JNI. `invoke(method, argsJson)` returns a JSON envelope `{ok, value|error}` and dispatches the same core API as the Tauri commands (snapshot, settings, send/respond/cancel/pause/resume/retry/discard, pairing/trusted, internet invite/response/resume, shutdown). The Kotlin `NativeCore` object loads `libnerf_android.so` (`jniLibs/x86_64` and `arm64-v8a`). The core is unchanged; Android is just another shell.
- **Android UI (`android/app`):** Kotlin + Jetpack Compose (Gradle 9.1, AGP 8.9.1, Kotlin 2.0.20) with a shell that mirrors the Windows design (`NerfTheme`, `NerfIcons`, `NerfComponents`, `NerfShell` and the screen files): a slide-out navigation drawer (Home, Send, Internet, Receive, Transfers, History, Settings), top bar with the Translucent Glass Portal mark and version pill, hero/cards/pills/code panels, light/dark themes and five accent colours driven by the shared `settings.appearance`, pairing code + nearby pairing dialog, trusted devices, Send staging with original file names and a Quick share row (media picker, text editor + clipboard paste, installed-app APK picker, folder picker, one-tap clipboard paste), Internet invitations/resume, Receive requests/saved files, Transfers filters/actions and History with Send again. `KeystoreSecretStore` creates a non-exportable AndroidKeyStore AES-256-GCM key (`nerf.identity.master`), encrypts each secret with a fresh 12-byte IV, and stores only IV+ciphertext in private SharedPreferences. `MainActivity` bootstraps the core, polls `snapshot` every 500 ms and forwards actions through `NativeCore`; receives are saved to `getExternalFilesDir(null)/Downloads/Nerf`. A foreground service (`NerfForegroundService`) keeps the core alive while Nerf is open/backgrounded. Manifest permissions include INTERNET, network/Wi-Fi/multicast, foreground service data-sync and notifications, with a network-security-config allowing cleartext only to `10.0.2.2`/localhost for the local test bridge (peer traffic is QUIC/TLS). Settings → Updates accepts the static `latest.json` feed URL, downloads the Android APK with progress, and verifies size, SHA-256, package id, versionName and signing certificate against the installed app before opening Android's system installer via a `FileProvider` (permission `REQUEST_INSTALL_PACKAGES`, one-time “Install unknown apps” toggle). Still not implemented: QR camera scanner, SAF shared-Downloads writer. See [docs/android-ui.md](docs/android-ui.md).
- **Android build inputs:** prebuilt `libnerf_android.so` (x86_64 + arm64-v8a) are checked into `android/app/src/main/jniLibs`; rebuild with the NDK 27 clang env shown in README. Instrumented test `NativeCoreTest` covers bootstrap/Keystore/settings/error envelopes and (when `artifacts/e2e/android-host-bridge.js` runs on the host) an Android-emulator → Windows release-peer internet-P2P QUIC transfer.

## 7. Stage 4+ structure (planned)

```text
signalling/        metadata-only rendezvous (no file bytes), explicit consent, signed offers
nat/               STUN, UDP hole punching, direct QUIC between networks; clear unavailable result; no TURN
connection/        network-change handling, interface refresh, path migration
android/           Kotlin/JNI shell using nerf-core with Android SecretStore
```

## 8. Android reuse plan (not started)

`nerf-core` has no Tauri or Windows UI dependencies; DPAPI is behind `SecretStore`; discovery English/mDNS and socket transport are platform-neutral. An Android app would supply a Keystore-backed `SecretStore`, a foreground service owning `NerfCore`, and a Compose UI. The pairing QR URI is already stable (`nerf://pair?...`) for a future scanner. No Android code exists yet.

## 9. Stage gates

1. **Foundation** — done.
2. **Offline transfer** — done and owner-verified between two physical PCs on the same Wi-Fi (v0.2.0).
3. **Advanced transfer** — implemented, automated core/integration/release UI E2E passed on one PC with two real cores/processes; physical two-PC Stage 3 checklist in `docs/two-machine-testing.md` pending owner run.
4. **Online direct P2P** — implemented in 0.4.0 with signed manual signalling codes, STUN, UDP hole punching, direct QUIC, and resume-via-new-invitation. Core/integration/release UI E2E passed with a mock STUN responder; real public-STUN and cross-network physical validation is pending owner run as listed in [Stage 4 validation](docs/stage-4-validation.md). No TURN or content relay.
5. **Polish** — 0.5.0 built unsigned NSIS/MSI installers, completed a WCAG AA contrast/keyboard audit, measured release performance, and documented Android/JNI readiness. Code signing, auto-update, physical device matrix, and actual Android/JNI implementation remain open.

## 10. Decision records

- [ADR 0001 — Transport and discovery direction](docs/adr/0001-transport-and-discovery-direction.md)
- Stage 3 decisions recorded here: protocol bump to v2 for per-chunk verification and pairing; QR rendered locally in the UI with a pure-ESM library; resume state persisted as JSON with all-files-verify-before-rename; trust bound to device ID + public key.
- Stage 4 decisions recorded here: manual signed invite/response codes instead of a hosted signalling service (strict no-server default); dedicated per-invite UDP socket for STUN/punch/QUIC; concurrent candidate dialing; join listener bound to the invite's device ID and retired after one transfer; internet resume via a fresh invitation reusing the same request ID; no relay fallback.
