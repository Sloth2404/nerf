# Stage 3 Validation — Advanced Transfer (v0.3.0)

## Scope

Stage 3 moves Nerf to **protocol v2** (`ALPN = nerf/2`, auth context `nerf-auth-v2`) and adds:

- **Pause / resume** from either device, between complete frames, with `Paused` / `Resumed` control messages and `pausedBy: local | remote` state. Only the device that paused can resume; cancel works while paused and cleans up.
- **Verified-chunk resume** after interruption: chunk frames carry `[entry index u32][offset u64][data len u32][SHA-256][data]`, the receiver journals progress in `receive_sessions.json`, the sender persists `sender_resumes.json`, and **Retry** reconnects with the same request ID. The receiver resumes only when the stored sender device ID and manifest match and returns per-file verified offsets; the sender sends only the remaining bytes. Files stay as hidden `.nerf-<uuid>.part` files until every file verifies, then finalize and commit together.
- **Pairing and trusted devices:** one-time 8-character code (40 bits, unambiguous 32-symbol alphabet) plus a real `nerf://pair?v=2&…` QR code, 5-minute expiry, 5-attempt lockout, constant-time code comparison, mutual trust persisted in `trusted_devices.json`, trusted auto-accept, removal in Settings.
- **Concurrency:** independent transfer tasks; per-transfer approval decisions; pause/cancel/retry work per row.
- **UI:** Pause/Resume/Cancel, Retry transfer, Discard partial files, paused status and pause origin, Trusted badges on Home/Send, Settings → Pairing (QR + code + join form), Settings → Trusted devices, History retry/discard.
- **Hardening:** resume state is bound to sender identity + manifest; per-chunk SHA-256 verification; whole-file SHA-256 + size before finalize; QUIC idle timeout raised to 1 hour with 10 s keepalive for paused transfers.

**Compatibility:** 0.3.0 is protocol v2 and does **not** interoperate with 0.2.0. Both PCs must run 0.3.0.

## Automated tests

Run from the repository root on 2026-12-31:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p nerf-core        # 44 unit + 2 integration + doc-tests
cargo test -p nerf-desktop --lib   # 3 Tauri adapter tests
```

Final results: **49 tests pass, 0 failed**; `cargo fmt --check` clean; `cargo clippy ... -D warnings` clean.

| Suite | Tests | Notes |
| --- | --- | --- |
| `nerf-core` unit tests | 44 | Includes protocol v2 chunk framing, pairing-code normalization, resumable workspace, pause/resume, interruption resume, restart persistence, pairing/trust, lockout, expiry, concurrency, cancel-while-paused, discard |
| `tests/lan_transfer.rs` | 2 | Real mDNS + QUIC discovery, approval, nested/empty folders, duplicate names, rejection, invalid input, SHA-256 baseline |
| `nerf-desktop` lib tests | 3 | Path selection metadata/validation |

### Stage 3 core tests worth calling out

- `network::tests::pause_and_resume_from_either_side_completes` — QUIC sender pause and receiver pause, verified byte progress freezes while paused, remote side cannot resume a pause it did not initiate, both directions complete with correct sizes.
- `network::tests::cancel_while_paused_releases_both_sides_and_cleans_up` — cancel while paused leaves no `.nerf-*` files or created folders and clears the receive session.
- `network::tests::resume_after_connection_drop_continues_from_verified_chunks` — a TCP proxy deterministically severs the first connection after 8 MiB; both sides fail with `canResume`; **Retry** completes; the second connection forwards materially fewer bytes than the file size (only the remaining data); receiver session and sender resume state are empty afterwards.
- `network::tests::resume_after_both_devices_restart_uses_persisted_state` — after the drop, both engines shut down and restart from disk (`sender_resumes.json`, `receive_sessions.json`); Retry completes with byte-identical content.
- `network::tests::pending_receive_transfer_can_be_discarded` — Discard removes partial temp data, created directories, and the resume flag/session.
- `network::tests::pairing_trusts_devices_and_trusted_sender_is_auto_accepted` — wrong code rejected without trust; formatted code accepted; invite consumed; trusted send completes with no incoming request; removing trust restores manual approval and rejection.
- `network::tests::pairing_invite_locks_out_after_repeated_wrong_codes` — after five wrong attempts the invite is cleared and even the correct code is refused.
- `network::tests::pairing_trust_survives_restart_and_expired_invites_are_rejected` — expired invites are refused; trust is reloaded after restart.
- `network::tests::concurrent_transfers_complete_independently` — three simultaneous sends; one approved, one declined, one approved; all end in the expected state with correct bytes and no file for the declined transfer.
- `network::tests::tcp_fallback_completes_when_peer_only_advertises_tcp`, `wrong_pinned_key_fails_before_a_request_becomes_visible`, `cancels_active_transfers_from_either_side_and_cleans_up` — Stage 2 guarantees preserved on v2.

## Release UI end-to-end run

Built artifacts:

- `target/release/nerf-desktop.exe` — 16,600,576 bytes (optimized Tauri app, frontend embedded).
- `target/release/examples/lan_peer.exe` — 6,448,128 bytes; dev-only headless peer running a separate `NerfCore` process with its own mDNS advertiser, memory-backed identity, data directory, and download folder.

The Playwright script (`artifacts/e2e/stage3-e2e.js`) drove the release app over WebView2 CDP (port 9222) against the separate release peer over real mDNS, TLS 1.3, and QUIC on the same PC. No core calls were mocked. Full log: `artifacts/stage3-ui-e2e-release.log`.

Verified in the run (**STAGE 3 E2E PASS**):

1. mDNS discovery between the release app and the peer.
2. Peer creates a pairing invite; app sees the invite code, enters a **wrong code** first and gets the "didn't match" inline error with no trust created on either side.
3. Entering the formatted correct code pairs both sides, consumes the peer's invite, adds each device to the other's trusted list, shows **Nerf Peer** under Settings → Trusted devices with a Paired timestamp, and shows the **Trusted** badge on Home and in the Send recipient list.
4. Peer sends three files to the app: because the peer is trusted, the app shows **no approval request**, saves all three files with matching SHA-256, and marks the receive Completed.
5. App sends two files including a **400 MiB** file to the trusted peer: the peer never emits an approval prompt. During the transfer:
   - App **Pause** → both sides show Paused; the peer reports `pausedBy: remote`; transferred bytes are unchanged after 700 ms.
   - App **Resume** → peer returns to transferring.
   - Peer **pause** (`lan_peer` command) → app shows Paused, `pausedBy: remote`, copy "Paused by Nerf Peer", and no Resume button.
   - Peer resume → transfer completes; SHA-256 of both files at the peer matches the source (including the 400 MiB file).
6. History lists both completed transfers and the Transfers screen shows paused/resumed and completed states.
7. No browser console errors or page errors; no horizontal overflow at 1180×780.

`stage3-clean-capture.js` then ran against the release build with fresh state and regenerated all clean screenshots in `docs/screenshots/` (light and dark, including pairing QR, trusted devices, and a real paused 423 MB transfer). Log: `artifacts/stage3-clean-capture.log`.

### Issues found and fixed during Stage 3 validation

- **QR library runtime failure:** the initial `qrcode` npm package crashed at startup in the bundled WebView (`Cannot assign to read only property 'toString'`). Replaced with the pure-ESM `uqr` renderer, which produces the SVG locally; verified in the release app and in both light/dark screenshots.
- **QUIC close race on short responses:** the pairing responder dropped its QUIC connection immediately after sending `PairingResponse`, sometimes losing the response and surfacing "connection lost" instead of the real rejection reason. The responder now waits briefly for the joiner to close before finishing. The same ordering issue was fixed for receiver-initiated cancel: the receiver now waits for the sender's Ack before closing, and the sender drains queued controls briefly when a write fails, so a Cancel that races with connection teardown is still honoured.
- **Cancel test flake under load:** the core cancellation test now fails deterministically on the QUIC race above; fixed in the protocol ordering and sender drain logic.
- **Decorative/incorrect UI strings:** title bar still said "Stage 2 · Offline Transfer" and the Send toast told users to approve even for trusted devices; both now reflect the real stage and device trust.

## Two-PC manual validation (Stage 3)

The owner previously confirmed Stage 2 working between two physical PCs on the same Wi-Fi (2026-12-31, v0.2.0). Stage 3 physical two-PC validation is **pending** and requires both PCs to install the **0.3.0** build (v0.2.0 cannot connect to v0.3.0). The updated checklist is in [two-machine-testing.md](two-machine-testing.md); the Stage 3 items to record are:

| Item | Expected result | Status |
| --- | --- | --- |
| Pair two physical PCs with the 8-character code | Both list each other under Trusted devices; invite disappears; cards show Trusted | Pending owner |
| Wrong code ×1 and ×5 | Clear rejection; after five wrong attempts the invite is cleared | Automated on one PC; physical pending |
| Trusted send device A → B | No approval prompt on B; files verify and appear in B's download folder | Automated on one PC; physical pending |
| Pause from sender, wait, resume | Progress freezes on both; only the pausing device can resume | Automated on one PC; physical pending |
| Pause from receiver, resume from receiver | Sender shows "Paused by <device>" with no Resume button; resumes when receiver resumes | Automated on one PC; physical pending |
| Interrupt a large transfer (Wi-Fi toggle) then Retry | Fails with Resume available; Retry continues from verified bytes and finishes with matching hash; partial `.nerf-*.part` removed | Automated with proxy + restart; physical pending |
| Discard partial files | Receiver's partial data removed, Retry no longer offered on receiver | Automated on one PC; physical pending |
| Remove trusted device | Next send from that PC requires manual approval | Automated on one PC; physical pending |

## Limitations and explicit non-claims

- **No camera QR scanner** in the Windows app. The QR code is real and carries the same invite for a future scanner; Windows-to-Windows pairing uses the 8-character code.
- **Crash safety nuance:** the restart test closes both apps after the failed transfer has been recorded (the normal interruption path). If the sender process is killed mid-transfer while bytes are still moving and never records the failure, the receiver keeps its journaled partial data, but the sender has no saved resume row to retry after relaunch; starting a fresh send is the safe path. Smoke tests cover graceful interruption, not arbitrary kill-9 timing.
- **Paused state is in-memory:** pausing holds the live connection (1 h QUIC idle timeout with keepalive). If the connection drops anyway, use Retry; the paused flag itself is not persisted across app restarts.
- **SAS numeric comparison** was not added; pairing security relies on the one-time 40-bit code verified inside the authenticated channel, 5-minute expiry, and 5-attempt lockout.
- Internet P2P remains Stage 4 and is not implemented.

## Evidence files

- `artifacts/stage3-core-tests.log` — final core test run.
- `artifacts/stage3-clippy.log` — final clippy run.
- `artifacts/stage3-ui-e2e-release.log` — final release UI E2E log.
- `artifacts/stage3-clean-capture.log` — clean screenshot capture log.
- `artifacts/stage3-release-build.log` — optimized build log.
- `artifacts/e2e/stage3-e2e.js`, `stage3-clean-capture.js` — Playwright scripts (local, git-ignored artifacts).
- `docs/screenshots/` — refreshed light/dark screenshots from the release app.
