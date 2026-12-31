# Stage 4 Validation — Online Direct P2P (v0.4.0)

## Scope

Stage 4 adds **direct internet peer-to-peer transfer** with no server, account, relay, or cloud content path:

- **Manual, metadata-only signalling:** the inviting PC produces a signed `NERF4-INVITE-1` code and the receiving PC returns a signed `NERF4-RESPONSE-1` code. Codes are exchanged by copy/paste through any channel the user already trusts (chat, email, USB, etc.). No Nerf signalling server exists or is contacted. Codes carry only protocol version, session ID, device ID, display name, platform, public key, candidate socket addresses, and timestamps — **never file names or contents**. Each code is Ed25519-signed and bound to its embedded device key; codes expire after 10 minutes; malformed, tampered, expired, wrong-kind, or wrong-session codes are rejected.
- **STUN:** a dedicated UDP socket per invitation/join is bound on an ephemeral port and queried against STUN servers (defaults: `stun.l.google.com:19302`, `stun.cloudflare.com:3478`; overridable with `NERF_STUN_SERVERS=host:port,...` for self-hosted STUN or local testing). A compact RFC 5389 Binding Request/XOR-MAPPED-ADDRESS client is implemented in `network/internet.rs` (no extra crates). If STUN fails, local LAN candidates for the same port are still used and the UI says so.
- **UDP hole punching + direct QUIC:** each side sends UDP punch probes from its dedicated P2P socket to every candidate address while the inviting side races pinned TLS 1.3 / QUIC (`nerf/2`, `nerf-auth-v2`) connections to all candidates. First established stream wins; the peer is verified against the public key in the response code, and the joiner additionally enforces that the authenticated client is the exact device from the invitation. The normal Nerf transfer protocol (approval, trusted auto-accept, per-chunk SHA-256, pause/resume, verified-chunk resume, finalize/commit, history) runs unchanged over the internet connection.
- **Trusted devices and pairing carry over:** if the receiving PC has paired with the inviting PC through Settings → Pairing, the internet transfer is auto-accepted; otherwise it appears on Receive for approval.
- **Network-change / interruption handling:** failed internet sends keep their verified-chunk resume row and partial receive workspace. **Resume via invitation** (Transfers, History, or the Internet page) creates a fresh invite/response exchange for the same request ID and manifest, so after a network change or NAT rebinding only the missing chunks are sent when the receiver still holds its session. There is no automatic silent reconnect and no relay fallback; if a direct path cannot be established, Nerf says so clearly.
- **UI:** new **Internet** sidebar page with host (stage files → create invitation → copy code → paste response → connect & send), joiner (paste invitation → copy response → wait; approval happens on Receive unless trusted), and a resume list for interrupted internet sends. Transfers and History show an **Internet** route badge; failed internet sends offer **Resume via invitation** while LAN failures keep **Retry transfer**.
- **Compatibility:** protocol remains v2 (`nerf/2`). Use the same 0.4.0 build on both PCs; older builds do not expose the internet flow.

## Automated tests

Final run on 2026-12-31:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p nerf-core       # 49 unit + 3 integration tests
cargo test -p nerf-desktop --lib   # 3 Tauri adapter tests
```

Results: **55 tests pass, 0 failed**; fmt clean; clippy clean.

| Suite | Tests | Notes |
| --- | --- | --- |
| `nerf-core` unit tests | 49 | 44 Stage 3 tests unchanged + 5 new internet tests |
| `tests/internet_p2p.rs` | 1 | Real engine flow between two cores over direct QUIC using a mock STUN responder and manually exchanged signed codes |
| `tests/lan_transfer.rs` | 2 | Stage 2/3 mDNS + QUIC regression |
| `nerf-desktop` lib tests | 3 | Path selection |

New Stage 4 tests:

- `network::internet::tests::stun_client_discovers_reflexive_address` — mock RFC 5389 server echoes an XOR-MAPPED-ADDRESS; client parses the observed port/IP.
- `network::internet::tests::stun_client_reports_failure_when_no_server_answers` — silence produces an error instead of a hang or bogus address.
- `network::internet::tests::connection_codes_round_trip_and_reject_tampering_or_wrong_kind` — invite round-trip with whitespace tolerance, wrong role (response/invite), expiry, and tampered payload rejection.
- `network::internet::tests::connection_code_rejects_bad_candidates_and_identity_mismatch` — invalid candidate addresses, port 0, and device ID/public-key mismatch rejection.
- `network::internet::tests::puncher_probes_every_candidate_until_cancelled` — punch loop reaches every candidate with the probe payload and stops promptly on cancel.
- `tests/internet_p2p.rs::internet_p2p_invite_exchange_transfer_and_trusted_auto_accept` — two real `NerfCore`s:
  1. Host stages a 4 MiB+ file, receives reflexive + local candidates from the mock STUN responder, creates a signed invitation; self-accept is refused.
  2. Joiner accepts the invitation, returns a signed response, and starts listening/punching.
  3. Tampered response, wrong-kind code, and mismatched inviting code are refused while the invitation stays active.
  4. Valid response is applied; transfer row has `route: internet`, connects over direct QUIC (no mDNS used for the transfer), joiner sees an incoming request from the host (untrusted), approves, file arrives byte-identical; history records `route: internet`.
  5. The two cores pair over LAN, then a second internet invite/response transfer completes **without any incoming prompt** on the joiner; file hash matches.

## Release UI end-to-end run

Artifacts:

- `target/release/nerf-desktop.exe` — 17,253,376 bytes
- `target/release/examples/lan_peer.exe` — 7,001,088 bytes
- Script: `artifacts/e2e/stage4-e2e.js`; log: `artifacts/stage4-ui-e2e-release.log`; screenshots: `artifacts/stage4-shots/`

Environment: a local RFC 5389 STUN responder (UDP `127.0.0.1:39001`) that reflects the observed source address; both the release app and the separate release peer were started with `NERF_STUN_SERVERS=127.0.0.1:39001`. This lets the full code/punch/QUIC/transfer/UI path run on one PC without public internet. Public STUN servers and cross-NAT paths are listed as pending real-network validation below.

Verified in the run (**STAGE 4 E2E PASS**):

1. Internet page opens; garbage invitation text is rejected inline ("doesn't look like a Nerf connection code").
2. App stages two files (drag-and-drop), creates an invitation; the UI shows the signed `NERF4-INVITE-1` code, a reflexive candidate (`127.0.0.1:<port>` from STUN), and "Public address found via STUN".
3. Peer accepts the invitation and returns `NERF4-RESPONSE-1`; app pastes it and clicks **Connect & send**, navigates to Transfers, peer receives the request and accepts, transfer completes with **Internet** + **QUIC** badges, both files at the peer match SHA-256.
4. Reverse direction: peer creates an internet invitation with two files; app pastes it, shows the response code and "Waiting for the other PC to connect"; peer applies the response; app shows the request on Receive, approves, files arrive byte-identical with matching SHA-256; the joining state clears when the transfer finishes.
5. History lists the completed internet send with the **Internet** badge; no browser console/page errors; no horizontal overflow at 1180×820.

`artifacts/e2e/stage4-capture.js` captured `light-internet.png`, `light-internet-invite.png`, and `dark-internet.png` from the release build (mock STUN, invitation state, dark/violet theme) and restored system/blue defaults. Log: `artifacts/stage4-capture.log`.

### Issues found and fixed during validation

- **Stale joiner state after a transfer:** the internet listener kept showing "Waiting for the other PC to connect" after the transfer completed because it stayed open for reconnect attempts. The listener now retires after one authenticated host connection finishes its transfer attempt, and rejects/ignores stray devices without clearing the pending state.
- **E2E selectors / item titles:** tightened exact-label selectors for the read-only code box and used the first top-level item name when checking History cards (History intentionally summarizes multi-item transfers as "first item + N more").

## Real-network limitations and pending validation

The following were **not** exercised on this development PC and are required before claiming internet-wide success:

| Item | Status |
| --- | --- |
| Default/public STUN servers (Google/Cloudflare) from a real internet connection | Pending real-network test |
| Two physical PCs on **different networks** (e.g., home Wi-Fi vs. phone hotspot / another router) punching through home NATs and transferring | Pending owner test |
| Symmetric NAT / CGNAT / UDP-blocked networks | Expected to fail with a clear "Couldn't establish a direct internet connection…" message; no relay fallback. Validate message quality. |
| Internet interruption (Wi-Fi switch / hotspot change) then **Resume via invitation** from verified chunks | Implemented and shares the tested resume machinery, but the automated interruption proxy test runs on the LAN TCP path; needs a real-network run |
| Trusted auto-accept over internet | Covered by `internet_p2p.rs`; physical run pending |
| Pause/resume during an internet transfer | Shares the same protocol/wire path; not separately E2E-tested |

**Explicit non-claims:**

- Signalling is **manual copy/paste**; there is no automated rendezvous/signalling server, no QR/link exchange, and no background listening port on the internet. The joiner opens an ephemeral UDP socket only while an accepted invitation is waiting (10-minute window).
- No TURN or relay of any kind. If direct UDP is blocked on both sides, the transfer cannot proceed.
- Candidate exchange supports IPv4 UDP candidates (STUN reflexive + local interfaces). IPv6 candidates, ICE-style connectivity checks, port prediction, and symmetric-NAT port allocation tricks are not implemented.
- A connection code exchanged over a compromised channel could be swapped by an attacker who controls that channel; the TLS handshake pins the key inside the code and mutual signatures bind both identities, but out-of-band code comparison (SAS) remains a future enhancement.
- Interrupted internet transfers need a fresh invitation/response exchange; there is no automatic reconnect.

## Evidence files

- `artifacts/stage4-core-tests.log` — final core test run (49 unit + 3 integration).
- `artifacts/stage4-clippy.log` — final clippy run.
- `artifacts/stage4-ui-e2e-release.log` — final release UI E2E log.
- `artifacts/stage4-capture.log` — screenshot capture log.
- `artifacts/stage4-release-build.log`, `artifacts/stage4-peer-release.log` — release build logs.
- `artifacts/e2e/stage4-e2e.js`, `stage4-capture.js` — Playwright scripts.
- `docs/screenshots/light-internet.png`, `light-internet-invite.png`, `dark-internet.png`.
