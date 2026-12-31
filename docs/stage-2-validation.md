# Stage 2 Validation Record

- **Date:** 2026-12-30
- **Build under test:** Nerf 0.2.0, Stage 2 — Offline Transfer
- **Host:** Windows 11 Pro build 26300, AMD Ryzen 5 5500GT, 13.9 GB RAM, 1920×1080 display
- **Network:** Ethernet 192.168.1.6/24 (network profile `Home_2.4g` is **Public** on this PC) and a Tailscale interface 100.121.58.0/32
- **Toolchain:** Rust 1.101.0 (`stable-x86_64-pc-windows-msvc`), Node 26.13.0, npm 11.20.0, WebView2 149.0.4022.80
- **Scope:** Stage 2 LAN discovery and transfer only. No internet P2P, pairing codes, trusted devices, or resume are claimed.

## 1. Build and static checks

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | Pass |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | Pass, no warnings |
| Rust tests | `cargo test --workspace` | **37 passed, 0 failed** |
| TypeScript | `npm run typecheck` | Pass |
| Frontend production build | `npm run build` | Pass — JS 490.32 kB (150.37 kB gzip), CSS 36.15 kB (7.67 kB gzip) |
| Debug desktop build | `npx tauri build --debug --no-bundle` | Pass |
| Release desktop build | `npx tauri build --no-bundle` | Pass — `target/release/nerf-desktop.exe`, **15.2 MB**, 3m24s build |
| Release headless peer | `cargo build -p nerf-core --release --example lan_peer` | Pass — 5.7 MB dev test harness |

The workspace remains on the Tauri 2 stable line (2.13.1).

## 2. Rust test coverage (37 tests)

### Core unit tests (32)

- Stage 1 foundation tests remain: identity/DPAPI, settings validation/atomic persistence/corrupt backup/newer-schema refusal, selection metadata, DPAPI tamper rejection.
- **Settings migration:** a schema-1 config loads with default network preferences and is upgraded to schema 2 on save.
- **Protocol:** control message JSON round-trip; auth transcripts separate roles/nonces; method parsing.
- **TLS:** generated certificate SPKI equals the device Ed25519 public key; QUIC/TCP client and server configs build for TLS 1.3; DPAPI tests unchanged.
- **Handshake:** mutual authentication over a duplex stream succeeds; a client pinning the wrong server key is rejected.
- **Wire framing:** frames round-trip; oversized lengths are rejected before allocation.
- **Manifest/transfer workspace:** folder expansion totals; traversal/reserved-name/duplicate/file-under-file/manifest-total validation; streaming + SHA-256 verification; cleanup on bad hash with no overwrite; duplicate-root naming `notes (1).txt`, `Album (1)` preserves existing files.
- **Network engine tests (real sockets, injected loopback peer):**
  - `tcp_fallback_completes_when_peer_only_advertises_tcp`: 1.4 MB file arrives intact over TLS/TCP when QUIC is unavailable; sender and receiver report `Tcp`; history persisted.
  - `wrong_pinned_key_fails_before_a_request_becomes_visible`: a peer advertising a mismatched public key causes failure; receiver sees no request, no transfer, and no file.
  - `cancels_active_transfers_from_either_side_and_cleans_up`: 64 MiB transfers canceled mid-flight from receiver and then from sender; both sides finish `Canceled`; temp/partial files removed; history records canceled. Repeated 6× consecutively after the cancel-acknowledgement fix; all passed.

### Real mDNS + QUIC integration tests (2 in `tests/lan_transfer.rs`)

One comprehensive test plus a SHA-256 baseline. The test starts **two independent `NerfCore` instances** with separate memory-backed identities, data folders, and download folders in one process, with mDNS enabled on both.

1. Both cores discover each other through real `_nerf._udp.local.` mDNS using their LAN IPv4 address.
2. Sender sends `notes.txt` and an `Album` tree: nested `photo.bin` (3.5 MB), nested `data.json`, and an empty folder.
3. Receiver gets an incoming request with sender name, 3 files, 1 folder, exact total bytes, and top-level names. Nothing is written before approval.
4. Receiver approves. Sender reports `Completed` with **Quic**, 3/3 files, all bytes transferred; receiver reports `Completed`.
5. Exact bytes and empty directory verified on disk.
6. Both sides record local history; the sent record retains source paths, the received record does not.
7. Sending the same `notes.txt` again does not overwrite: first file unchanged, second saved as `notes (1).txt`.
8. A declined request ends `Rejected` and writes nothing.
9. An invalid source path returns a validation error without creating a transfer row.

### Tauri adapter tests (3)

- `inspect_paths` metadata-only inspection, duplicate/missing handling, 512-item batch limit (from Stage 1; still passing).

## 3. Live UI end-to-end validation (release app + separate release peer)

The optimized release `nerf-desktop.exe` was launched with WebView2 remote debugging and driven with Playwright. A separate OS process, the release `lan_peer` example, ran a second real `NerfCore` with its own memory-backed identity, download folder, and mDNS advertisement. Both processes used real mDNS, TLS, QUIC, framing, manifests, SHA-256, and the file system; no core calls were mocked. The run logs are in `artifacts/stage2-ui-e2e-release.log`.

| Scenario | Observed result |
| --- | --- |
| Discovery | App and peer see each other via mDNS. Home shows "Nerf Peer", Available, Windows, QUIC + TCP, "1 device on your network"; peer reports PANDORA. |
| Network settings | Turning **Discover nearby devices** off removes PANDORA from the peer's list (mDNS unregistered); turning it on restores discovery on both. **Allow TCP fallback** toggles off/on and persists. |
| Send → peer declines | App stages `Nerf-Stage2-notes.txt` + `Nerf-Stage2-Pack` (contains a 64 MiB `Bulk.bin`, nested files, empty folder). Peer receives the request with 3 files/1 folder/67,108,910 B. App shows **Awaiting approval**; peer rejects; app card shows **Declined** with the recipient-declined message; peer downloads contains nothing. |
| Send → peer accepts | Peer accepts. Live progress state was observed: **Sending**, 29.0 MB of 64.0 MB, **142 MB/s**, ETA 1 s, 1 of 3 files, 45%, QUIC. Completion card: 64.0 MB of 64.0 MB, 3 of 3 files, 100%, "Delivered and verified by the recipient." SHA-256 and byte comparisons on the peer's files passed, including nested files and the empty directory. |
| History → Send again | App history records the completed send. **Send again** navigates to Send and re-stages both top-level items from the stored source paths; Clear all works. |
| Peer sends → app declines | Peer sends `Nerf-Stage2-reject.txt`. App's Receive page shows a Transfer request card with sender Nerf Peer, Windows, file name/size, destination, and Accept/Decline. Decline removes the request, shows a toast, and the peer's transfer becomes Declined; no file is written. |
| Peer sends → app accepts | Peer sends `Nerf-Stage2-from-peer.txt` + `Nerf-Stage2-peer-pack` (12 MiB photo, nested `day1/notes.md`, empty folder). Before approval neither path exists in Downloads. Accept navigates to Transfers; receive completes with **Open folder**; SHA-256 and byte comparisons passed; empty directory exists. |
| History → Open folder | History shows All 3 / Sent 2 / Received 1 (including the declined send). Clicking **Open folder** on the received row opened a real Explorer window "Nerf - File Explorer" for `C:\Users\kshit\Downloads\Nerf`; closed by the test harness. |
| Cleanup | Test files removed from Downloads; history removed after the app closed; config restored to defaults (schema 2, discovery on, TCP fallback on, System/Blue). No `Nerf` startup registry entry. |
| Console/UI errors | None (no console errors, no page errors; no horizontal overflow). |

A second clean run with friendly fixture names (Trip Notes / Design Drafts / Packing List / Harbor Photos) produced the documentation screenshots. The app was closed through its title bar; process exited.

### 3.1 Screenshots

Documentation screenshots in `docs/screenshots/` were captured from the release app with the release peer active:

- `light-home.png`, `light-home-recent.png`, `dark-home.png`, `dark-home-recent.png`
- `light-send-staged.png`, `dark-send.png`
- `light-receive.png`, `dark-receive.png`
- `light-transfers.png`, `dark-transfers.png`
- `light-history.png`, `dark-history.png`
- `light-settings-top.png`, `light-settings-network.png`, `dark-settings-top.png`, `dark-settings-network.png`

Additional raw test captures (active transfer, awaiting approval, declined, incoming request, history with records) remain under the git-ignored `artifacts/stage2-shots/`.

## 4. Observed performance (release build)

| Metric | Observation |
| --- | --- |
| Launch to page ready (local warm harness) | ≈0.4 s from process start to CDP page ready in the last smoke launch; earlier measurement loop overhead gave 0.94 s. Not a formal cold-start benchmark. |
| Transfer (local loopback, release app ↔ release peer) | Live UI read 142 MB/s at 45% of a 64 MiB file, with 1 s ETA. This is a loopback sanity reading, not a 1 Gbps LAN benchmark. |
| Idle after transfers, Home settled, discovery on (8 s sample) | Total CPU ≈0.78% of one core across Nerf + six WebView2 processes (mDNS timers/browsing account for the small non-zero value). Private bytes 256.7 MB total; working set 94.7 MB at the sample after memory trimming. Main native process: 3.2 MB working set / 6.3 MB private. |
| Release executable | 15.2 MB |

The Stage 1 finding about continuous idle animation still holds: no continuous animations are used. The measurable idle work now comes from the mDNS daemon and network listeners.

## 5. Not yet validated / deliberate Stage 2 boundaries

- **Physical two-PC LAN testing (partially confirmed).** The project owner reported on **2026-12-31** that file transfer works between two physical PCs on the same Wi-Fi. Exact details (Windows versions, direction(s), transport shown, file size, firewall method, throughput) were not yet recorded. The remaining matrix in [networking-requirements.md](networking-requirements.md) §6 — explicit firewall denial, TCP fallback on hardware, offline WAN-unplug, AP isolation, multi-GB files, interruption, and throughput — is still useful to capture on the two test machines. Earlier automation used two independent processes on one PC over LAN-routed addresses.
- **Wi-Fi Direct / hotspot auto-establishment** is not implemented on Windows. Hotspot use is via the normal LAN path.
- **Cross-host firewall prompt/allow/deny** was not exercised. This PC's active Wi-Fi profile is Public, which typically blocks inbound host traffic unless allowed.
- **Resume after interruption, pause/resume, retry button, pairing QR/manual codes, SAS verification, trusted-device auto-approval, and rate limiting** are Stage 3.
- **Pending-request staleness:** killing a sender while its request is awaiting approval leaves the receiver's request card until the 180 s expiry. Active-transfer disconnects are detected and cleaned up.
- **Cancel button UI click** was not automated in the UI E2E (the active state and Cancel button were rendered); both sender-initiated and receiver-initiated cancellation are covered by passing core tests, and the UI button calls the same `cancel_transfer` command.
- **Crash-left `.nerf-*.part` cleanup**, IPv6, interface-change refresh, mDNS spoofing/SAS hardening, rustls post-quantum provider review, installer bundling, code signing, formal accessibility audit, and Android/JNI work remain future stages.
- **Sustained large-file/multi-GB and concurrent-transfer stress tests** were not run; the automated set covers 64 MiB and smaller multi-file trees.
- A formal `cargo audit`/`cargo deny` advisory scan has not been wired into CI.

## 6. Reproduce

```powershell
# Repository root
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# desktop/
cd desktop
npm ci
npm run typecheck
npm run build
npx tauri build --no-bundle
```

Headless peer harness (development only):

```powershell
cargo build -p nerf-core --example lan_peer
.\target\debug\examples\lan_peer.exe --name "Nerf Peer" --data-dir .\peer-data --downloads .\peer-downloads
```

The UI E2E and clean-screenshot drivers are preserved under the local `artifacts/e2e/` directory (git-ignored) with raw logs and PNGs under `artifacts/`.
